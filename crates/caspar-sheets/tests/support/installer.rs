//! A test double for `TemplateInstaller` (item 22, caspar-ops), written to the
//! original's rules so the server and relay tests see the same answers. Settings
//! are read from the same `Settings` the code under test uses.

use caspar_sheets::deps::{self, Settings, TemplatePacks};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub struct FsInstaller {
    pub settings: Arc<dyn Settings>,
    attempts: Mutex<HashMap<String, (i32, i64)>>,
}

impl FsInstaller {
    pub fn new(settings: Arc<dyn Settings>) -> Self {
        Self {
            settings,
            attempts: Mutex::new(HashMap::new()),
        }
    }

    fn files(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let Ok(entries) = std::fs::read_dir(dir) else {
            return out;
        };
        let mut entries: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                out.extend(Self::files(&path));
            } else {
                out.push(path);
            }
        }
        out
    }

    fn sha1(bytes: &[u8]) -> String {
        hex::encode(Sha1::digest(bytes))
    }
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

impl TemplatePacks for FsInstaller {
    fn is_enabled(&self) -> bool {
        self.settings.get("TemplatePushEnabled") == "true"
    }

    fn token(&self) -> String {
        self.settings.get("TemplatePushToken").trim().to_string()
    }

    fn templates_root(&self) -> String {
        let configured = self.settings.get("TemplatePushPath").trim().to_string();
        if !configured.is_empty() {
            return configured;
        }
        self.settings
            .devices()
            .into_iter()
            .map(|d| d.template_path.trim().to_string())
            .find(|p| !p.is_empty())
            .unwrap_or_default()
    }

    fn identify(&self) -> Value {
        json!({
            "application": "CasparCG Client",
            "host": deps::machine_host_name(),
            "os": deps::pretty_product_name(),
            "templatesRoot": self.templates_root(),
            "pushEnabled": self.is_enabled(),
            "packs": self.list_packs()["packs"].as_array().map(|a| a.len()).unwrap_or(0),
            "at": chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        })
    }

    fn is_throttled(&self, peer: &str) -> bool {
        self.attempts
            .lock()
            .unwrap()
            .get(peer)
            .is_some_and(|(_, until)| *until > now_ms())
    }

    fn note_bad_token(&self, peer: &str) {
        let mut attempts = self.attempts.lock().unwrap();
        let entry = attempts.entry(peer.to_string()).or_insert((0, 0));
        entry.0 += 1;
        if entry.0 >= 5 {
            entry.1 = now_ms() + 5 * 60 * 1000;
            entry.0 = 0;
        }
    }

    fn note_good_token(&self, peer: &str) {
        self.attempts.lock().unwrap().remove(peer);
    }

    fn pack_digests(&self, pack: &str, git_style: bool) -> BTreeMap<String, String> {
        let mut digests = BTreeMap::new();
        let root = self.templates_root();
        if root.is_empty() || !deps::is_safe_segment(pack) {
            return digests;
        }
        let dir = Path::new(&root).join(pack);
        for file in Self::files(&dir) {
            let Ok(content) = std::fs::read(&file) else {
                continue;
            };
            let relative = file
                .strip_prefix(&dir)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            digests.insert(
                relative,
                if git_style {
                    deps::git_blob_sha(&content)
                } else {
                    Self::sha1(&content)
                },
            );
        }
        digests
    }

    fn list_packs(&self) -> Value {
        let root = self.templates_root();
        let mut packs = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&root) {
            let mut names: Vec<String> = entries
                .filter_map(Result::ok)
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| !n.starts_with('.'))
                .collect();
            names.sort();
            for name in names {
                let files = Self::files(&Path::new(&root).join(&name));
                let bytes: u64 = files
                    .iter()
                    .map(|f| std::fs::metadata(f).map(|m| m.len()).unwrap_or(0))
                    .sum();
                packs.push(
                    json!({ "name": name, "files": files.len(), "bytes": bytes, "newest": "set" }),
                );
            }
        }
        json!({ "root": root, "packs": packs })
    }

    fn describe_pack(&self, pack: &str) -> (Value, bool) {
        let root = self.templates_root();
        let dir = Path::new(&root).join(pack);
        if root.is_empty() || !deps::is_safe_segment(pack) || !dir.is_dir() {
            return (json!({ "name": pack }), false);
        }
        let files: Vec<Value> = Self::files(&dir)
            .into_iter()
            .map(|f| {
                let relative = f
                    .strip_prefix(&dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                let content = std::fs::read(&f).unwrap_or_default();
                json!({
                    "path": relative,
                    "bytes": content.len(),
                    "protected": deps::is_protected(&relative),
                    "sha1": Self::sha1(&content),
                })
            })
            .collect();
        (json!({ "name": pack, "files": files }), true)
    }

    fn install_file(
        &self,
        pack: &str,
        relative: &str,
        body: &[u8],
        expected_sha1: &str,
    ) -> (u16, String) {
        if !expected_sha1.is_empty() && !Self::sha1(body).eq_ignore_ascii_case(expected_sha1.trim())
        {
            return (
                422,
                "The body does not match the digest the sender claimed".into(),
            );
        }
        let root = self.templates_root();
        if root.is_empty() {
            return (
                500,
                "No template path is configured and no device has one".into(),
            );
        }
        if !deps::is_safe_segment(pack) {
            return (400, format!("'{pack}' is not a usable pack name"));
        }
        if !deps::is_safe_relative_path(relative) {
            return (
                400,
                format!("'{relative}' is not a usable path inside a pack"),
            );
        }
        if deps::is_protected(relative) {
            return (
                409,
                format!("{relative} belongs to this machine and is never written by a push"),
            );
        }
        let destination = Path::new(&root)
            .join(pack)
            .join(relative.replace('\\', "/"));
        if std::fs::create_dir_all(destination.parent().unwrap()).is_err() {
            return (500, "Cannot create the folder".into());
        }
        match std::fs::write(&destination, body) {
            Ok(()) => (200, String::new()),
            Err(e) => (500, format!("Cannot write {}: {e}", destination.display())),
        }
    }
}
