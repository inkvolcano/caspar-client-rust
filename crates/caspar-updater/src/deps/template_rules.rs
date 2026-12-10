//! Stand-in for TemplateInstaller's path rules (src/Widgets/TemplateInstaller.cpp)
//! and GitBlobSha (src/Common/GitBlobSha.h), which caspar-ops (wave-2 item 22)
//! and caspar-common (item 3) port. Reconciled at merge.

use std::collections::BTreeMap;
use std::path::Path;

use sha1::{Digest, Sha1};

/// project.js and extensions.json at the root of a pack: each client owns them.
pub fn is_protected(relative_path: &str) -> bool {
    let normalised = relative_path.replace('\\', "/");
    if normalised.contains('/') {
        return false;
    }
    normalised.eq_ignore_ascii_case("project.js")
        || normalised.eq_ignore_ascii_case("extensions.json")
}

const DEVICES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Whether one path segment is safe to write on every platform: not empty, `.`, `..`, a reserved device name, or containing separators or forbidden characters.
pub fn is_safe_segment(segment: &str) -> bool {
    if segment.is_empty() || segment == "." || segment == ".." {
        return false;
    }

    // QChar::isLetterOrNumber is per UTF-16 unit; for characters in the basic
    // plane that is char::is_alphanumeric. A character beyond it is a surrogate
    // pair in Qt, and a surrogate is neither: refused there, refused here.
    for c in segment.chars() {
        if (c as u32) < 0x10000 && c.is_alphanumeric() {
            continue;
        }
        if matches!(c, '.' | '-' | '_' | ' ' | '(' | ')' | '+') {
            continue;
        }
        return false;
    }

    if segment.ends_with('.') || segment.ends_with(' ') {
        return false;
    }

    let stem = segment.split('.').next().unwrap_or("").to_uppercase();
    !DEVICES.contains(&stem.as_str())
}

/// Whether every segment of `relative_path` is safe.
pub fn is_safe_relative_path(relative_path: &str) -> bool {
    let normalised = relative_path.replace('\\', "/");
    if normalised.is_empty() || normalised.starts_with('/') {
        return false;
    }
    let segments: Vec<&str> = normalised.split('/').collect();
    if segments.len() > 8 {
        return false;
    }
    segments.iter().all(|s| is_safe_segment(s))
}

/// `RelayClient::packOfTreePath`.
pub fn pack_of_tree_path(path: &str) -> String {
    let slash = match path.find('/') {
        Some(i) if i > 0 => i,
        _ => return String::new(),
    };
    let pack = &path[..slash];
    if pack.starts_with('.') || !is_safe_segment(pack) {
        return String::new();
    }
    pack.to_string()
}

/// sha1 of `"blob <length>\0"` and the bytes: how Git names a file's contents.
pub fn git_blob_sha(content: &[u8]) -> String {
    let mut hash = Sha1::new();
    hash.update(format!("blob {}\0", content.len()).as_bytes());
    hash.update(content);
    hex::encode(hash.finalize())
}

/// `TemplateInstaller::packDigests(pack, true)`: every file of a pack, keyed by
/// its path inside the pack with forward slashes, valued by its Git blob hash.
///
/// Like QDirIterator with QDir::Files, hidden files (a leading dot) are not
/// listed, and folders are followed.
pub fn pack_digests(root: &str, pack: &str) -> BTreeMap<String, String> {
    let mut digests = BTreeMap::new();
    if root.is_empty() || !is_safe_segment(pack) {
        return digests;
    }
    let pack_dir = Path::new(root).join(pack);
    if !pack_dir.is_dir() {
        return digests;
    }

    fn walk(dir: &Path, prefix: &str, out: &mut BTreeMap<String, String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let relative = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            if path.is_dir() {
                walk(&path, &relative, out);
            } else if let Ok(content) = std::fs::read(&path) {
                out.insert(relative, git_blob_sha(&content));
            }
        }
    }

    walk(&pack_dir, "", &mut digests);
    digests
}
