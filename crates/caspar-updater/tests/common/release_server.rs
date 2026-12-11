#![allow(dead_code)]
//! GitHub's releases API on a real socket, for the updater end to end.
//!
//! tools/mock-github.php's rules, reimplemented: a private repository answers
//! 404 "Not Found" to a request without the right token (what GitHub does for
//! a repository a token cannot see), and a request without a User-Agent is
//! refused with 403. On top of those, the release routes the updater uses, in
//! the shapes github.com answers with:
//!
//! - `GET /repos/{owner}/{repo}/releases?per_page=N` lists releases, newest
//!   first, each asset with an API `url`;
//! - `GET` on an asset's `url` with `Accept: application/octet-stream` answers
//!   302 to a signed URL on a second host (the CDN). The CDN refuses a request
//!   that still carries an `Authorization` header with 400, as S3 refuses two
//!   auth mechanisms, so a client that forwarded the token across the redirect
//!   would fail here as it would against github.com.
//!
//! Every request is recorded with its headers, for the test to read back.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

pub const TOKEN: &str = "a-github-token-for-testing";

/// One asset of a release.
#[derive(Clone, Debug)]
pub struct Asset {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// One release.
#[derive(Clone, Debug)]
pub struct Release {
    pub tag: String,
    pub body: String,
    pub draft: bool,
    pub prerelease: bool,
    pub assets: Vec<Asset>,
}

/// How the CDN serves one asset, for the failure cases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Serve {
    /// The bytes as published.
    Intact,
    /// One byte changed in transit (or on the server): the checksum must catch it.
    Tampered,
    /// The connection drops halfway through the body.
    Dropped,
}

/// A request as it arrived.
#[derive(Clone, Debug)]
pub struct Seen {
    /// "api" or "cdn".
    pub host: &'static str,
    pub method: String,
    pub target: String,
    pub headers: BTreeMap<String, String>,
}

impl Seen {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
    }
}

#[derive(Default)]
struct State {
    /// owner/repo -> releases, newest first.
    repos: BTreeMap<String, Vec<Release>>,
    private: bool,
    serve: BTreeMap<String, Serve>,
    seen: Vec<Seen>,
}

#[derive(Clone)]
pub struct ReleaseServer {
    state: Arc<Mutex<State>>,
    pub api: SocketAddr,
    pub cdn: SocketAddr,
}

/// A response to write.
struct Reply {
    status: u16,
    reason: &'static str,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    /// Send only this many bytes of the body, then close.
    cut_at: Option<usize>,
}

impl Reply {
    fn json(status: u16, reason: &'static str, value: Value) -> Self {
        Reply {
            status,
            reason,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: serde_json::to_vec(&value).unwrap(),
            cut_at: None,
        }
    }
}

impl ReleaseServer {
    /// Two listeners on 127.0.0.1: the API and the CDN, different ports so
    /// the redirect crosses origins as it does on github.com.
    pub async fn start() -> Self {
        let api_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let cdn_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = ReleaseServer {
            state: Arc::default(),
            api: api_listener.local_addr().unwrap(),
            cdn: cdn_listener.local_addr().unwrap(),
        };
        for (listener, host) in [(api_listener, "api"), (cdn_listener, "cdn")] {
            let server = server.clone();
            tokio::spawn(async move {
                loop {
                    let Ok((stream, _)) = listener.accept().await else {
                        return;
                    };
                    let server = server.clone();
                    tokio::spawn(async move { server.serve_connection(stream, host).await });
                }
            });
        }
        server
    }

    /// What the updater's `RelayGitHubApi` setting is set to.
    pub fn api_base(&self) -> String {
        format!("http://{}", self.api)
    }

    pub fn publish(&self, repo: &str, release: Release) {
        let mut state = self.state.lock().unwrap();
        state
            .repos
            .entry(repo.to_string())
            .or_default()
            .insert(0, release);
    }

    /// Every repository answers 404 without the token from now on.
    pub fn make_private(&self) {
        self.state.lock().unwrap().private = true;
    }

    pub fn serve(&self, asset_name: &str, how: Serve) {
        self.state
            .lock()
            .unwrap()
            .serve
            .insert(asset_name.to_string(), how);
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.state.lock().unwrap().seen.clone()
    }

    pub fn forget_seen(&self) {
        self.state.lock().unwrap().seen.clear();
    }

    async fn serve_connection(&self, mut stream: TcpStream, host: &'static str) {
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            match stream.read(&mut byte).await {
                Ok(1) => head.push(byte[0]),
                _ => return,
            }
            if head.len() > 64 * 1024 {
                return;
            }
        }
        let text = String::from_utf8_lossy(&head).to_string();
        let mut lines = text.split("\r\n");
        let mut request_line = lines.next().unwrap_or("").split(' ');
        let method = request_line.next().unwrap_or("").to_string();
        let target = request_line.next().unwrap_or("").to_string();
        let mut headers = BTreeMap::new();
        for line in lines {
            if let Some((name, value)) = line.split_once(':') {
                headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
            }
        }
        let seen = Seen {
            host,
            method,
            target,
            headers,
        };
        self.state.lock().unwrap().seen.push(seen.clone());

        let reply = if host == "api" {
            self.answer_api(&seen)
        } else {
            self.answer_cdn(&seen)
        };
        let _ = write_reply(&mut stream, reply).await;
    }

    fn answer_api(&self, seen: &Seen) -> Reply {
        let state = self.state.lock().unwrap();

        // mock-github.php's checks, in its order.
        if state.private && seen.header("authorization") != Some(&format!("Bearer {TOKEN}")) {
            return Reply::json(404, "Not Found", json!({"message": "Not Found"}));
        }
        if seen.header("user-agent").unwrap_or("").is_empty() {
            return Reply::json(
                403,
                "Forbidden",
                json!({"message": "Request forbidden by administrative rules"}),
            );
        }
        if seen.method != "GET" {
            return Reply::json(404, "Not Found", json!({"message": "Not Found"}));
        }

        let (path, query) = seen.target.split_once('?').unwrap_or((&seen.target, ""));
        let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        let not_found = || Reply::json(404, "Not Found", json!({"message": "Not Found"}));

        match parts.as_slice() {
            ["repos", owner, repo, "releases"] => {
                let Some(releases) = state.repos.get(&format!("{owner}/{repo}")) else {
                    return not_found();
                };
                let per_page: usize = query
                    .split('&')
                    .find_map(|kv| kv.strip_prefix("per_page="))
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(30);
                let listed: Vec<Value> = releases
                    .iter()
                    .take(per_page)
                    .enumerate()
                    .map(|(r, release)| self.release_json(owner, repo, r, release))
                    .collect();
                Reply::json(200, "OK", Value::Array(listed))
            }
            ["repos", owner, repo, "releases", "assets", id] => {
                let Some(releases) = state.repos.get(&format!("{owner}/{repo}")) else {
                    return not_found();
                };
                let Some((release_index, asset_index)) = parse_asset_id(id) else {
                    return not_found();
                };
                let Some(asset) = releases
                    .get(release_index)
                    .and_then(|r| r.assets.get(asset_index))
                else {
                    return not_found();
                };
                if seen.header("accept") == Some("application/octet-stream") {
                    // A signed URL, valid without any other credentials.
                    Reply {
                        status: 302,
                        reason: "Found",
                        headers: vec![(
                            "Location".into(),
                            format!(
                                "http://{}/{owner}/{repo}/{id}/{}?X-Amz-Signature=signed",
                                self.cdn, asset.name
                            ),
                        )],
                        body: Vec::new(),
                        cut_at: None,
                    }
                } else {
                    Reply::json(
                        200,
                        "OK",
                        self.asset_json(owner, repo, release_index, asset_index, asset),
                    )
                }
            }
            _ => not_found(),
        }
    }

    fn answer_cdn(&self, seen: &Seen) -> Reply {
        let state = self.state.lock().unwrap();
        if seen.header("authorization").is_some() {
            return Reply {
                status: 400,
                reason: "Bad Request",
                headers: vec![("Content-Type".into(), "application/xml".into())],
                body: b"<Error><Code>InvalidArgument</Code><Message>Only one auth mechanism allowed</Message></Error>".to_vec(),
                cut_at: None,
            };
        }
        let path = seen.target.split('?').next().unwrap_or("");
        let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        let [owner, repo, id, _name] = parts.as_slice() else {
            return Reply::json(404, "Not Found", json!({}));
        };
        let asset = state
            .repos
            .get(&format!("{owner}/{repo}"))
            .zip(parse_asset_id(id))
            .and_then(|(releases, (r, a))| releases.get(r).and_then(|r| r.assets.get(a)));
        let Some(asset) = asset else {
            return Reply::json(404, "Not Found", json!({}));
        };
        let how = state
            .serve
            .get(&asset.name)
            .copied()
            .unwrap_or(Serve::Intact);
        let mut body = asset.bytes.clone();
        let mut cut_at = None;
        match how {
            Serve::Intact => {}
            Serve::Tampered => {
                let middle = body.len() / 2;
                if let Some(b) = body.get_mut(middle) {
                    *b ^= 0x01;
                }
            }
            Serve::Dropped => cut_at = Some(body.len() / 2),
        }
        Reply {
            status: 200,
            reason: "OK",
            headers: vec![("Content-Type".into(), "application/octet-stream".into())],
            body,
            cut_at,
        }
    }

    fn asset_json(
        &self,
        owner: &str,
        repo: &str,
        release_index: usize,
        asset_index: usize,
        asset: &Asset,
    ) -> Value {
        let id = asset_id(release_index, asset_index);
        json!({
            "id": id,
            "name": asset.name,
            "url": format!("http://{}/repos/{owner}/{repo}/releases/assets/{id}", self.api),
            "browser_download_url": format!("http://{}/{owner}/{repo}/{id}/{}", self.cdn, asset.name),
            "size": asset.bytes.len(),
            "state": "uploaded",
            "content_type": "application/octet-stream",
        })
    }

    fn release_json(&self, owner: &str, repo: &str, index: usize, release: &Release) -> Value {
        json!({
            "id": index + 1,
            "tag_name": release.tag,
            "name": release.tag,
            "draft": release.draft,
            "prerelease": release.prerelease,
            "body": release.body,
            "assets": release
                .assets
                .iter()
                .enumerate()
                .map(|(a, asset)| self.asset_json(owner, repo, index, a, asset))
                .collect::<Vec<_>>(),
        })
    }
}

/// Asset ids are release * 1000 + asset + 1, so they are unique and readable.
fn asset_id(release_index: usize, asset_index: usize) -> usize {
    1_000_000 + release_index * 1000 + asset_index + 1
}

fn parse_asset_id(id: &str) -> Option<(usize, usize)> {
    let n: usize = id.parse().ok()?;
    let n = n.checked_sub(1_000_001)?;
    Some((n / 1000, n % 1000))
}

async fn write_reply(stream: &mut TcpStream, reply: Reply) -> std::io::Result<()> {
    let mut head = format!("HTTP/1.1 {} {}\r\n", reply.status, reply.reason);
    for (name, value) in &reply.headers {
        head += &format!("{name}: {value}\r\n");
    }
    head += &format!("Content-Length: {}\r\n", reply.body.len());
    head += "Connection: close\r\n\r\n";
    stream.write_all(head.as_bytes()).await?;
    let sent = reply.cut_at.unwrap_or(reply.body.len());
    // In pieces, so a client sees progress on a large package.
    for chunk in reply.body[..sent].chunks(64 * 1024) {
        stream.write_all(chunk).await?;
    }
    stream.flush().await?;
    stream.shutdown().await
}

/// SHA256SUMS.txt as release.yml writes it: `sha256sum *`, two spaces, one
/// line per asset, sorted by name.
pub fn sha256sums(assets: &[Asset]) -> Asset {
    use sha2::{Digest, Sha256};
    let mut names: Vec<&Asset> = assets.iter().collect();
    names.sort_by(|a, b| a.name.cmp(&b.name));
    let text: String = names
        .iter()
        .map(|a| format!("{}  {}\n", hex::encode(Sha256::digest(&a.bytes)), a.name))
        .collect();
    Asset {
        name: "SHA256SUMS.txt".into(),
        bytes: text.into_bytes(),
    }
}
