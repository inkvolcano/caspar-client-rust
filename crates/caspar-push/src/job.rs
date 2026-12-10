//! `PushJob` and the small rules around it from `src/Push/PushWindow.cpp`.

use crate::target::PushTarget;
use caspar_common::git_blob_sha::git_blob_sha_of as git_blob_sha;
use caspar_common::template_root;
use std::cmp::Ordering;
use std::path::Path;

/// What comparing one file found, and later what happened to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The file is not at the far end yet.
    New,
    /// The far end has a different copy.
    Changed,
    /// The far end has the same copy.
    Unchanged,
    /// The far end holds a file this pack no longer has: a rename or a deletion
    /// that never travelled, because neither a push nor a pull deletes.
    Extra,
    /// Pushed successfully.
    Sent,
    /// The push failed after every attempt.
    Failed,
    /// Deleted at the far end by Clear.
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// One file to compare and maybe push to one target.
pub struct PushJob {
    /// Where the file goes.
    pub target: PushTarget,
    /// The pack (top-level template folder) it belongs to.
    pub pack: String,
    /// Its path inside the templates folder, with `/` separators.
    pub relative_path: String,
    /// Its path on this machine; empty for a file only the far end has.
    pub absolute_path: String,
    /// Its size in bytes.
    pub bytes: u64,
    /// What comparing found, then what pushing did.
    pub state: State,
    /// How many times it has been sent.
    pub attempts: u32,
    /// What the far end calls the copy it already has. GitHub needs this to
    /// replace or delete a file.
    pub remote_id: String,
}

impl PushJob {
    /// A new job for `relative_path` in `pack`, going to `target`.
    pub fn new(target: PushTarget, pack: &str, relative_path: &str) -> Self {
        Self {
            target,
            pack: pack.to_string(),
            relative_path: relative_path.to_string(),
            absolute_path: String::new(),
            bytes: 0,
            state: State::New,
            attempts: 0,
            remote_id: String::new(),
        }
    }

    /// The state as the file list's state column words it.
    pub fn state_text(&self) -> &'static str {
        match self.state {
            State::New => "new",
            State::Changed => "changed",
            State::Unchanged => "unchanged",
            State::Extra => "only there",
            State::Sent => "sent",
            State::Removed => "removed",
            State::Failed => "failed",
        }
    }
}

/// project.js and extensions.json at a pack's top level are never offered. They
/// belong to the machine being pushed to. The same rule the client enforces.
pub fn is_protected(relative_path: &str) -> bool {
    if relative_path.contains('/') {
        return false;
    }
    relative_path.eq_ignore_ascii_case("project.js")
        || relative_path.eq_ignore_ascii_case("extensions.json")
}

/// `humanBytes`
pub fn human_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        return format!(
            "{} MB",
            qtcompat::fmt_f(bytes as f64 / (1024.0 * 1024.0), 1)
        );
    }
    if bytes >= 1024 {
        return format!("{} KB", bytes / 1024);
    }
    format!("{bytes} B")
}

/// Plain sha1 as lowercase hex, `QCryptographicHash::hash(..., Sha1).toHex()`.
pub fn sha1_hex(content: &[u8]) -> String {
    sha1_smol::Sha1::from(content).digest().to_string()
}

/// Ordered as a `QMap<QString, ...>` orders its keys.
pub fn sort_qt(items: &mut [String]) {
    items.sort_by(|a, b| qtcompat::compare_utf16(a, b));
}

/// Qt's string order (`QString::compare`, UTF-16 code units).
pub fn qt_cmp(a: &str, b: &str) -> Ordering {
    qtcompat::compare_utf16(a, b)
}

/// Every file of a pack, by relative path, with its digest: Git blob hashes when
/// `git_style` (what a GitHub tree gives back), plain sha1 otherwise. Sorted as
/// the original's `QMap`. Protected files are left out.
pub fn local_files(source: &str, pack: &str, git_style: bool) -> Vec<(String, String)> {
    let pack_root = template_root::pack_path(&template_root::resolve(source), pack);
    if pack_root.is_empty() || !Path::new(&pack_root).is_dir() {
        return Vec::new();
    }

    let mut found = Vec::new();
    walk(Path::new(&pack_root), "", &mut found);

    let mut files: Vec<(String, String)> = Vec::new();
    for (relative, absolute) in found {
        if is_protected(&relative) {
            continue;
        }
        let Ok(content) = std::fs::read(&absolute) else {
            continue;
        };
        let digest = if git_style {
            git_blob_sha(&content)
        } else {
            sha1_hex(&content)
        };
        files.push((relative, digest));
    }

    files.sort_by(|a, b| qt_cmp(&a.0, &b.0));
    files.dedup_by(|a, b| a.0 == b.0);
    files
}

fn is_hidden(name: &str) -> bool {
    name.starts_with('.')
}

/// `QDirIterator(dir, QDir::Files, QDirIterator::Subdirectories)`: files, not
/// hidden ones, and no descending into hidden or symlinked folders.
fn walk(dir: &Path, prefix: &str, out: &mut Vec<(String, std::path::PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_hidden(&name) {
            continue;
        }
        let path = entry.path();
        let relative = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let Ok(link) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            if !link.file_type().is_symlink() {
                walk(&path, &relative, out);
            }
        } else if meta.is_file() {
            out.push((relative, path));
        }
    }
}

/// The packs in a templates folder: its folders by name, hidden ones left out.
pub fn list_packs(root_path: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root_path) else {
        return Vec::new();
    };
    let mut packs: Vec<String> = entries
        .flatten()
        .filter(|entry| std::fs::metadata(entry.path()).is_ok_and(|m| m.is_dir()))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !is_hidden(name))
        .collect();
    sort_qt(&mut packs);
    packs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_files_skip_hidden_and_protected_files() {
        let root =
            std::env::temp_dir().join(format!("caspar-push-local-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let pack = root.join("PACK");
        std::fs::create_dir_all(pack.join("js")).unwrap();
        std::fs::create_dir_all(pack.join(".git")).unwrap();
        std::fs::write(pack.join("a.html"), b"a").unwrap();
        std::fs::write(pack.join(".hidden"), b"h").unwrap();
        std::fs::write(pack.join(".git/config"), b"g").unwrap();
        std::fs::write(pack.join("project.js"), b"p").unwrap();
        std::fs::write(pack.join("js/project.js"), b"j").unwrap();
        let source = root.to_string_lossy().into_owned();
        let files = local_files(&source, "PACK", false);
        let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, vec!["a.html", "js/project.js"]);
        assert_eq!(files[0].1, sha1_hex(b"a"));
        assert_eq!(local_files(&source, "PACK", true)[0].1, git_blob_sha(b"a"));
        assert!(local_files(&source, "MISSING", false).is_empty());
        std::fs::write(root.join("FILE"), b"x").unwrap();
        assert!(
            local_files(&source, "FILE", false).is_empty(),
            "a file is not a pack"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn protected_files_are_only_at_the_top() {
        assert!(is_protected("project.js"));
        assert!(is_protected("Project.JS"));
        assert!(is_protected("extensions.json"));
        assert!(!is_protected("js/project.js"));
        assert!(!is_protected("calendar.html"));
    }

    #[test]
    fn human_bytes_as_the_original() {
        assert_eq!(human_bytes(0), "0 B");
        assert_eq!(human_bytes(1023), "1023 B");
        assert_eq!(human_bytes(1024), "1 KB");
        assert_eq!(human_bytes(1024 * 1024 - 1), "1023 KB");
        assert_eq!(human_bytes(1024 * 1024), "1.0 MB");
        assert_eq!(human_bytes(1_572_864), "1.5 MB");
        // An exact tie: Qt rounds it away from zero, Rust's `{:.1}` to even.
        assert_eq!(human_bytes(1_310_720), "1.3 MB");
        assert_eq!(human_bytes(3_407_872), "3.3 MB");
    }

    #[test]
    fn state_text() {
        let mut job = PushJob::new(PushTarget::default(), "P", "a");
        for (state, text) in [
            (State::New, "new"),
            (State::Changed, "changed"),
            (State::Unchanged, "unchanged"),
            (State::Extra, "only there"),
            (State::Sent, "sent"),
            (State::Failed, "failed"),
            (State::Removed, "removed"),
        ] {
            job.state = state;
            assert_eq!(job.state_text(), text);
        }
    }
}
