//! Pushes a master client's own template edits to the GitHub source. Ported
//! from src/Widgets/RepoPublisher.{h,cpp}.
//!
//! Deliberately narrow: only from a button, never on its own; only with a
//! second token that can write; never a deletion; never project.js or
//! extensions.json; only the packs this client follows; and only after showing
//! what will go and taking a commit message. One commit through the Git Data
//! API: blobs, a tree on the current one, a commit on the current head, and
//! the branch moved to it without force. No git on the machine.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Map, Value};

use crate::host::{Settings, TemplateSource};
use crate::http::{self, Http, Request};
use crate::json::{json_bool, json_str};
use crate::platform;
use caspar_ops::template_installer as template_rules;

/// A handful of small JSON calls and one blob per file: a stall this long is
/// a fault, not a slow link.
pub const TRANSFER_TIMEOUT: Duration = Duration::from_millis(60_000);

/// How many of the files are named in a "pull first" refusal.
pub const NAMED_IN_REFUSAL: usize = 3;

/// `QJsonDocument(object).toJson(QJsonDocument::Compact)`: keys in order, no
/// spaces, control characters as lower-case `\u00XX`, everything else as
/// UTF-8. serde_json's compact writer with its default (sorted) map writes
/// exactly that; the oracle checks it.
pub fn qt_compact_json(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

/// Whether this client publishes templates to the repository (`RelayMaster`).
pub fn is_master(settings: &dyn Settings) -> bool {
    settings.get("RelayMaster") == "true"
}

/// The token used to publish (`RelayPushToken`).
pub fn push_token(settings: &dyn Settings) -> String {
    settings.get("RelayPushToken").trim().to_string()
}

/// One file that would go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// The pack the file is in.
    pub pack: String,
    /// Relative to the pack, forward slashes.
    pub path: String,
    /// Git blob sha of the local bytes.
    pub sha: String,
    /// Whether the repository does not have the file yet.
    pub is_new: bool,
}

impl Change {
    /// The file's path in the repository: `pack/path`.
    pub fn repo_path(&self) -> String {
        format!("{}/{}", self.pack, self.path)
    }
}

/// What differs, for one pack: files here that are new or changed there.
/// Never a deletion, never a protected file. A file only the repository has
/// is reported in `missing_locally`, so the push can refuse.
pub fn plan(
    pack: &str,
    local: &BTreeMap<String, String>,
    remote: &BTreeMap<String, String>,
    missing_locally: Option<&mut Vec<String>>,
) -> Vec<Change> {
    let mut changes = Vec::new();

    for (key, sha) in local {
        let path = key.replace('\\', "/");
        if template_rules::is_protected(&path) {
            continue;
        }
        if !template_rules::is_safe_relative_path(&path) {
            continue;
        }
        let known = remote.contains_key(&path);
        if known && remote.get(&path) == Some(sha) {
            continue;
        }
        changes.push(Change {
            pack: pack.to_string(),
            path,
            sha: sha.clone(),
            is_new: !known,
        });
    }

    if let Some(missing) = missing_locally {
        for key in remote.keys() {
            if !local.contains_key(key) && !template_rules::is_protected(key) {
                missing.push(format!("{pack}/{key}"));
            }
        }
    }

    changes
}

/// Publishes changed template files to the GitHub template repository in one commit (`RepoPublisher`).
pub struct RepoPublisher {
    settings: Arc<dyn Settings>,
    source: Arc<dyn TemplateSource>,
    http: Arc<dyn Http>,
    /// The progress signal: one line per step.
    progress: Box<dyn Fn(&str) + Send + Sync>,

    busy: bool,
    branch: String,
    head_sha: String,
    base_tree_sha: String,
    changes: Vec<Change>,
    tree_entries: Vec<Value>,
}

/// `planned(files, problem)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Planned {
    /// The repository paths that would change.
    pub files: Vec<String>,
    /// Why nothing can be published, or empty.
    pub problem: String,
}

/// `pushed(ok, summary)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pushed {
    /// Whether the commit landed.
    pub ok: bool,
    /// What happened, for the log.
    pub summary: String,
}

fn refused(problem: &str) -> Planned {
    Planned {
        files: Vec::new(),
        problem: problem.to_string(),
    }
}

impl RepoPublisher {
    /// A publisher reporting each step to `progress`.
    pub fn new(
        settings: Arc<dyn Settings>,
        source: Arc<dyn TemplateSource>,
        http: Arc<dyn Http>,
        progress: impl Fn(&str) + Send + Sync + 'static,
    ) -> Self {
        RepoPublisher {
            settings,
            source,
            http,
            progress: Box::new(progress),
            busy: false,
            branch: String::new(),
            head_sha: String::new(),
            base_tree_sha: String::new(),
            changes: Vec::new(),
            tree_entries: Vec::new(),
        }
    }

    /// Whether a plan or push is running.
    pub fn is_busy(&self) -> bool {
        self.busy
    }

    /// The repository paths the last plan found.
    pub fn planned_files(&self) -> Vec<String> {
        self.changes.iter().map(Change::repo_path).collect()
    }

    fn say(&self, line: &str) {
        (self.progress)(line);
    }

    /// One call to the API with the write token. `path` follows
    /// /repos/{owner}/{repo}. Returns the status (0 for no response) and the
    /// body as an object (empty when it is not one).
    async fn call(&self, verb: &str, path: &str, body: Option<Value>) -> (u16, Map<String, Value>) {
        let mut request = Request {
            method: verb.to_string(),
            url: format!(
                "{}/repos/{}{}",
                self.source.github_api(),
                self.source.github_owner_repo(),
                path
            ),
            ..Request::default()
        }
        .header(
            "Authorization",
            format!("Bearer {}", push_token(self.settings.as_ref())),
        )
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", "CasparCG-Client")
        .header("Content-Type", "application/json");
        request.transfer_timeout = Some(TRANSFER_TIMEOUT);

        // QJsonDocument::Compact: keys in order, no spaces.
        if let Some(body) = body.filter(|b| b.as_object().is_some_and(|o| !o.is_empty())) {
            request.body = qt_compact_json(&body).into_bytes();
        }

        let reply = http::fetch(self.http.as_ref(), request).await;
        let object = serde_json::from_slice::<Value>(&reply.body)
            .ok()
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        (reply.status, object)
    }

    fn fail_planning(&mut self, why: &str) -> Planned {
        self.busy = false;
        self.say(&format!("GitHub: {why}"));
        self.changes.clear();
        refused(why)
    }

    fn fail_pushing(&mut self, why: &str) -> Pushed {
        self.busy = false;
        self.say(&format!("GitHub: {why}"));
        Pushed {
            ok: false,
            summary: why.to_string(),
        }
    }

    /// Step one: read the repository and work out what would go. Sends nothing.
    pub async fn prepare(&mut self) -> Planned {
        if self.busy {
            return refused("a push is already in progress");
        }
        if !is_master(self.settings.as_ref()) {
            return refused("this client is not a master");
        }
        if !self.source.is_github() {
            return refused("the source is a relay; a client pushes to GitHub only");
        }
        if push_token(self.settings.as_ref()).is_empty() {
            return refused("no write token - the pull token cannot write, and must not");
        }
        if self.source.templates_root().is_empty() {
            return refused("no template folder is configured on this machine");
        }

        self.busy = true;
        self.changes.clear();
        self.tree_entries.clear();
        self.head_sha.clear();
        self.base_tree_sha.clear();
        self.branch = self.source.github_branch();

        self.say("GitHub: reading the repository");

        if self.branch.is_empty() {
            // The address named no branch: the repository says which.
            let (status, body) = self.call("GET", "", None).await;
            if status != 200 {
                return self.fail_planning(&format!("could not reach the repository ({status})"));
            }
            self.branch = body
                .get("default_branch")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if self.branch.is_empty() {
                return self.fail_planning("the repository names no default branch");
            }
        }

        self.read_tree().await
    }

    async fn read_tree(&mut self) -> Planned {
        let reference = crate::server_download::percent_encode(&self.branch);

        // The head first: the new commit names it as parent, and the branch move
        // is refused if it has moved since.
        let (status, body) = self
            .call("GET", &format!("/git/ref/heads/{reference}"), None)
            .await;
        if status != 200 {
            let why = format!("could not read branch {} ({status})", self.branch);
            return self.fail_planning(&why);
        }
        self.head_sha = body
            .get("object")
            .map(|o| json_str(o, "sha").to_string())
            .unwrap_or_default();
        if self.head_sha.is_empty() {
            let why = format!("branch {} has no head commit", self.branch);
            return self.fail_planning(&why);
        }

        let (status, tree) = self
            .call("GET", &format!("/git/trees/{reference}?recursive=1"), None)
            .await;
        if status != 200 {
            return self.fail_planning(&format!("could not read the tree ({status})"));
        }
        let tree = Value::Object(tree);
        if json_bool(&tree, "truncated") {
            return self.fail_planning(
                "the repository is too large for one tree listing, so this cannot tell what differs",
            );
        }
        self.base_tree_sha = json_str(&tree, "sha").to_string();
        self.plan_from_tree(&tree)
    }

    fn plan_from_tree(&mut self, tree: &Value) -> Planned {
        let mut remote_by_pack: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for entry in tree
            .get("tree")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[])
        {
            if json_str(entry, "type") != "blob" {
                continue;
            }
            let full = json_str(entry, "path");
            let pack = self.source.pack_of_tree_path(full);
            if pack.is_empty() {
                continue;
            }
            remote_by_pack.entry(pack.clone()).or_default().insert(
                full[pack.len() + 1..].to_string(),
                json_str(entry, "sha").to_string(),
            );
        }

        // Which packs: the ones followed; following everything means every pack
        // here that the repository also has.
        let root = self.source.templates_root();
        let mut packs = self.source.pack_filter();
        if packs.is_empty() {
            let mut names: Vec<String> = std::fs::read_dir(&root)
                .map(|entries| {
                    entries
                        .flatten()
                        .filter(|e| e.path().is_dir())
                        .map(|e| e.file_name().to_string_lossy().to_string())
                        .filter(|n| !n.starts_with('.'))
                        .collect()
                })
                .unwrap_or_default();
            // QDir::Name: case-insensitive on Windows, by code unit elsewhere.
            if cfg!(windows) {
                names.sort_by(|a, b| qtcompat::compare_case_insensitive(a, b));
            } else {
                names.sort_by(|a, b| qtcompat::compare_utf16(a, b));
            }
            packs = names
                .into_iter()
                .filter(|n| remote_by_pack.contains_key(n))
                .collect();
        }

        let mut missing: Vec<String> = Vec::new();
        let empty = BTreeMap::new();
        for pack in &packs {
            if !template_rules::is_safe_segment(pack) {
                continue;
            }
            let local = template_rules::pack_digests(&root, pack, true);
            if local.is_empty() {
                continue;
            }
            let remote = remote_by_pack.get(pack).unwrap_or(&empty);
            let planned = plan(pack, &local, remote, Some(&mut missing));
            self.changes.extend(planned);
        }

        self.busy = false;

        if !missing.is_empty() {
            let named: Vec<String> = missing.iter().take(NAMED_IN_REFUSAL).cloned().collect();
            let problem = format!(
                "the repository holds {} file(s) this machine has not pulled ({}{}). Pull first, then push.",
                missing.len(),
                named.join(", "),
                if missing.len() > NAMED_IN_REFUSAL { ", ..." } else { "" }
            );
            self.say(&format!("GitHub: {problem}"));
            self.changes.clear();
            return refused(&problem);
        }

        self.say(&format!(
            "GitHub: {} file(s) differ from the repository",
            self.changes.len()
        ));
        Planned {
            files: self.planned_files(),
            problem: String::new(),
        }
    }

    /// Step two: send what prepare found, as one commit with this message.
    pub async fn push(&mut self, message: &str) -> Pushed {
        if self.busy {
            return Pushed {
                ok: false,
                summary: "a push is already in progress".to_string(),
            };
        }
        if self.changes.is_empty() || self.head_sha.is_empty() {
            return Pushed {
                ok: false,
                summary: "nothing is prepared - press the button again".to_string(),
            };
        }
        if message.trim().is_empty() {
            return Pushed {
                ok: false,
                summary: "a commit message is needed".to_string(),
            };
        }

        self.busy = true;
        let message = message.trim().to_string();
        self.tree_entries.clear();
        self.say(&format!("GitHub: sending {} file(s)", self.changes.len()));

        let root = self.source.templates_root();
        for change in self.changes.clone() {
            let file = platform::file_path(&platform::file_path(&root, &change.pack), &change.path);
            let Ok(content) = std::fs::read(&file) else {
                return self.fail_pushing(&format!("could not read {}", change.repo_path()));
            };

            // The bytes have to be the bytes prepare listed.
            if template_rules::git_blob_sha(&content) != change.sha {
                return self.fail_pushing(&format!(
                    "{} changed since it was listed; press the button again",
                    change.repo_path()
                ));
            }

            use base64::Engine;
            let body = json!({
                "content": base64::engine::general_purpose::STANDARD.encode(&content),
                "encoding": "base64",
            });
            let (status, answer) = self.call("POST", "/git/blobs", Some(body)).await;
            if status != 201 && status != 200 {
                return self.fail_pushing(&format!(
                    "could not upload {} ({status})",
                    change.repo_path()
                ));
            }

            // GitHub names a blob the way this machine did; a different answer
            // means the bytes did not arrive whole.
            let sha = answer
                .get("sha")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if sha != change.sha {
                return self.fail_pushing(&format!(
                    "{} arrived changed (sent {}, stored {})",
                    change.repo_path(),
                    &change.sha[..change.sha.len().min(7)],
                    &sha[..sha.len().min(7)]
                ));
            }

            self.tree_entries.push(json!({
                "path": change.repo_path(),
                "mode": "100644",
                "type": "blob",
                "sha": sha,
            }));
            self.say(&format!(
                "  {} {}",
                if change.is_new { "new" } else { "changed" },
                change.repo_path()
            ));
        }

        // The tree.
        let body = json!({
            "base_tree": self.base_tree_sha,
            "tree": Value::Array(self.tree_entries.clone()),
        });
        let (status, answer) = self.call("POST", "/git/trees", Some(body)).await;
        if status != 201 && status != 200 {
            return self.fail_pushing(&format!("could not build the tree ({status})"));
        }
        let tree_sha = answer
            .get("sha")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if tree_sha.is_empty() {
            return self.fail_pushing("GitHub returned no tree");
        }

        // The commit, authored as the machine.
        let host = gethostname::gethostname().to_string_lossy().to_string();
        let body = json!({
            "message": message,
            "tree": tree_sha,
            "parents": [self.head_sha],
            "author": {
                "name": format!("{host} (CasparCG Client)"),
                "email": format!("{}@casparcg-client.invalid", host.to_lowercase()),
            },
        });
        let (status, answer) = self.call("POST", "/git/commits", Some(body)).await;
        if status != 201 && status != 200 {
            return self.fail_pushing(&format!("could not create the commit ({status})"));
        }
        let commit_sha = answer
            .get("sha")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if commit_sha.is_empty() {
            return self.fail_pushing("GitHub returned no commit");
        }

        // The branch, without force.
        let reference = crate::server_download::percent_encode(&self.branch);
        let (status, _) = self
            .call(
                "PATCH",
                &format!("/git/refs/heads/{reference}"),
                Some(json!({ "sha": commit_sha })),
            )
            .await;
        if status != 200 {
            let why = format!(
                "could not move {} ({status}) - the repository may have moved on; pull, then push again",
                self.branch
            );
            return self.fail_pushing(&why);
        }

        let count = self.changes.len();
        self.busy = false;
        self.changes.clear();
        self.head_sha.clear();

        let summary = format!(
            "{count} file(s) pushed as {}",
            &commit_sha[..commit_sha.len().min(7)]
        );
        self.say(&format!("GitHub: {summary}"));
        Pushed { ok: true, summary }
    }
}
