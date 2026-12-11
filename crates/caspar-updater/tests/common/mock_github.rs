#![allow(dead_code)]
//! Just enough of the GitHub Git Data API to push against, ported from
//! tools/mock-github.php: the same routes, the same tokens, the same refusals
//! (a read token cannot write; a branch move that is not a fast forward is
//! refused), and nothing reaches the "repository" until the branch moves.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use caspar_common::git_blob_sha::git_blob_sha_of as git_blob_sha;
use caspar_updater::http::{Http, Request, Response};
use futures_util::future::BoxFuture;
use futures_util::StreamExt;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};

pub const TOKEN: &str = "a-github-token-for-testing";
pub const WRITE_TOKEN: &str = "a-github-write-token-for-testing";

#[derive(Default)]
pub struct State {
    /// The repository: path -> bytes.
    pub repo: BTreeMap<String, Vec<u8>>,
    pub blobs: BTreeMap<String, Vec<u8>>,
    pub trees: BTreeMap<String, Value>,
    pub commits: BTreeMap<String, Value>,
    pub last_commit: Option<Value>,
    pub requests: Vec<Request>,
}

#[derive(Clone, Default)]
pub struct MockGitHub {
    pub state: Arc<Mutex<State>>,
}

fn sha1_hex(text: &str) -> String {
    hex::encode(Sha1::digest(text.as_bytes()))
}

impl MockGitHub {
    pub fn write(&self, path: &str, content: &[u8]) {
        self.state
            .lock()
            .unwrap()
            .repo
            .insert(path.into(), content.into());
    }

    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.state.lock().unwrap().repo.get(path).cloned()
    }

    /// A head that changes whenever the content does.
    fn head_sha(state: &State) -> String {
        let listing: Vec<String> = state
            .repo
            .iter()
            .map(|(p, c)| format!("{p}={}", git_blob_sha(c)))
            .collect();
        sha1_hex(&format!("head {}", listing.join("\n")))
    }

    fn answer(&self, request: &Request) -> (u16, Value) {
        let mut state = self.state.lock().unwrap();
        state.requests.push(request.clone());

        let given = request.header_value("Authorization").unwrap_or("");
        if given != format!("Bearer {TOKEN}") && given != format!("Bearer {WRITE_TOKEN}") {
            return (404, json!({"message": "Not Found"}));
        }
        if request.method != "GET" && given != format!("Bearer {WRITE_TOKEN}") {
            return (
                403,
                json!({"message": "Resource not accessible by personal access token"}),
            );
        }
        if request.header_value("User-Agent").unwrap_or("").is_empty() {
            return (
                403,
                json!({"message": "Request forbidden by administrative rules"}),
            );
        }

        let url = request
            .url
            .split_once("://")
            .map(|x| x.1)
            .unwrap_or(&request.url);
        let path_and_query = url.find('/').map(|i| &url[i..]).unwrap_or("/");
        let path = path_and_query.split('?').next().unwrap_or("");
        let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        // repos / owner / repo / ...
        let rest: Vec<&str> = parts.iter().skip(3).copied().collect();
        let body: Value = serde_json::from_slice(&request.body).unwrap_or(json!({}));
        let method = request.method.as_str();

        match (method, rest.as_slice()) {
            ("GET", []) => (
                200,
                json!({"full_name": "mock/templates", "default_branch": "main", "private": true}),
            ),
            ("GET", ["git", "ref", "heads", branch]) => (
                200,
                json!({"ref": format!("refs/heads/{branch}"), "object": {"type": "commit", "sha": Self::head_sha(&state)}}),
            ),
            ("POST", ["git", "blobs"]) => {
                use base64::Engine;
                let content = if body["encoding"] == "base64" {
                    base64::engine::general_purpose::STANDARD
                        .decode(body["content"].as_str().unwrap_or(""))
                        .unwrap_or_default()
                } else {
                    body["content"].as_str().unwrap_or("").as_bytes().to_vec()
                };
                let sha = git_blob_sha(&content);
                state.blobs.insert(sha.clone(), content);
                (201, json!({"sha": sha}))
            }
            ("POST", ["git", "trees"]) => {
                let entries = body["tree"].as_array().cloned().unwrap_or_default();
                for entry in &entries {
                    let named = entry["sha"].as_str().unwrap_or("");
                    if !state.blobs.contains_key(named) {
                        return (
                            422,
                            json!({"message": "tree.sha does not name a blob that was created"}),
                        );
                    }
                }
                let sha = sha1_hex(&format!("tree {}", Value::Array(entries.clone())));
                state.trees.insert(sha.clone(), Value::Array(entries));
                (201, json!({"sha": sha}))
            }
            ("POST", ["git", "commits"]) => {
                let sha = sha1_hex(&format!("commit-object {body}"));
                state.commits.insert(sha.clone(), body);
                (201, json!({"sha": sha}))
            }
            ("PATCH", ["git", "refs", "heads", branch]) => {
                let named = body["sha"].as_str().unwrap_or("").to_string();
                let Some(commit) = state.commits.get(&named).cloned() else {
                    return (422, json!({"message": "Object does not exist"}));
                };
                let parents = commit["parents"].as_array().cloned().unwrap_or_default();
                if parents.len() != 1 || parents[0] != Value::String(Self::head_sha(&state)) {
                    return (422, json!({"message": "Update is not a fast forward"}));
                }
                let Some(tree) = state
                    .trees
                    .get(commit["tree"].as_str().unwrap_or(""))
                    .cloned()
                else {
                    return (
                        422,
                        json!({"message": "The commit names no tree that was created"}),
                    );
                };
                for entry in tree.as_array().unwrap() {
                    let content = state.blobs[entry["sha"].as_str().unwrap()].clone();
                    state
                        .repo
                        .insert(entry["path"].as_str().unwrap().to_string(), content);
                }
                state.last_commit = Some(commit);
                (
                    200,
                    json!({"ref": format!("refs/heads/{branch}"), "object": {"type": "commit", "sha": named}}),
                )
            }
            ("GET", ["git", "trees", ..]) => {
                let tree: Vec<Value> = state
                    .repo
                    .iter()
                    .map(|(p, c)| json!({"path": p, "mode": "100644", "type": "blob", "sha": git_blob_sha(c), "size": c.len()}))
                    .collect();
                (
                    200,
                    json!({"sha": sha1_hex(&format!("tree-of {}", Self::head_sha(&state))), "truncated": false, "tree": tree}),
                )
            }
            _ => (404, json!({"message": "Not Found"})),
        }
    }
}

impl Http for MockGitHub {
    fn send(&self, request: Request) -> BoxFuture<'static, Result<Response, String>> {
        let (status, body) = self.answer(&request);
        let bytes = serde_json::to_vec(&body).unwrap();
        Box::pin(async move {
            Ok(Response {
                status,
                reason: reqwest::StatusCode::from_u16(status)
                    .ok()
                    .and_then(|s| s.canonical_reason())
                    .unwrap_or("")
                    .to_string(),
                content_length: Some(bytes.len() as u64),
                url: None,
                body: futures_util::stream::iter(vec![Ok(bytes)]).boxed(),
            })
        })
    }
}
