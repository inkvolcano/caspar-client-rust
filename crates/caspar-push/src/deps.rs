//! Stand-ins for two `src/Common` headers the push tool shares with the client.
//!
//! `TemplateRoot.h` and `GitBlobSha.h` belong to `caspar-common`. They are not
//! ported there yet, so they live here until they are, and move at merge: the
//! push tool then uses `caspar_common::template_root` and
//! `caspar_common::git_blob_sha` instead, unchanged.

/// `Common/GitBlobSha.h`: how Git names a file's contents, sha1 of
/// `"blob <length>\0"` then the bytes.
///
/// The client hashes a pack's files this way and the push tool hashes the files
/// it is about to send. Both compare against the sha a GitHub tree listing gives.
pub fn git_blob_sha(content: &[u8]) -> String {
    let mut hash = sha1_smol::Sha1::new();
    hash.update(format!("blob {}\0", content.len()).as_bytes());
    hash.update(content);
    hash.digest().to_string()
}

/// Plain sha1 as lowercase hex, `QCryptographicHash::hash(..., Sha1).toHex()`.
pub fn sha1_hex(content: &[u8]) -> String {
    sha1_smol::Sha1::from(content).digest().to_string()
}

/// `QDir::cleanPath`: separators made `/`, repeated separators collapsed, `.`
/// and `..` resolved where they can be, and no trailing separator except on a
/// root.
pub fn clean_path(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }

    let path = if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.to_string()
    };

    // A UNC path keeps its leading pair.
    let (prefix, rest) = if cfg!(windows) && path.starts_with("//") {
        ("//", &path[2..])
    } else if let Some(stripped) = path.strip_prefix('/') {
        ("/", stripped)
    } else {
        ("", path.as_str())
    };

    let absolute = !prefix.is_empty();
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|last| *last != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
                // An absolute path cannot climb above its root: Qt drops it.
            }
            other => parts.push(other),
        }
    }

    let joined = parts.join("/");
    if absolute {
        format!("{prefix}{joined}")
    } else if joined.is_empty() {
        ".".to_string()
    } else {
        joined
    }
}

/// `Common/TemplateRoot.h`: what the push tool is pointed at, and whether it is
/// pointed at anything.
///
/// An empty field used to be `QDir("")`, which Qt resolves to the working
/// directory and reports as existing, so the tool offered its own runtime
/// folders as packs. The root is therefore a question with three answers: set
/// and usable, set and wrong, or not set.
pub mod template_root {
    use super::clean_path;
    use std::path::Path;

    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct Root {
        pub usable: bool,
        /// Absolute, with `/` separators, when usable.
        pub path: String,
        /// What to tell the operator, when not.
        pub problem: String,
    }

    pub fn resolve(typed: &str) -> Root {
        let mut root = Root::default();
        let trimmed = typed.trim();

        if trimmed.is_empty() {
            root.problem = "No templates folder is set. Use Browse to pick one.".to_string();
            return root;
        }

        // A relative path resolves against wherever the tool was started from,
        // which is never what somebody typing a templates folder meant.
        if !Path::new(trimmed).is_absolute() {
            root.problem =
                format!("\"{trimmed}\" is a relative path. Give the full path to the folder.");
            return root;
        }

        let metadata = match std::fs::metadata(trimmed) {
            Ok(metadata) => metadata,
            Err(_) => {
                root.problem = format!("\"{trimmed}\" does not exist.");
                return root;
            }
        };

        if !metadata.is_dir() {
            root.problem = format!("\"{trimmed}\" is a file, not a folder.");
            return root;
        }

        root.usable = true;
        root.path = clean_path(trimmed);
        root
    }

    /// The folder a pack lives in, or empty when it would not be inside the root.
    ///
    /// Pack names also come back from a saved setting, and a name that climbed
    /// out of the root would have the tool comparing and uploading something
    /// nobody chose.
    pub fn pack_path(root: &Root, pack: &str) -> String {
        if !root.usable {
            return String::new();
        }

        let name = pack.trim();
        if name.is_empty() || name == "." || name == ".." {
            return String::new();
        }

        if name.contains('/') || name.contains('\\') || name.contains(':') {
            return String::new();
        }

        // QDir(root).filePath(name)
        let candidate = if root.path.ends_with('/') {
            format!("{}{}", root.path, name)
        } else {
            format!("{}/{}", root.path, name)
        };

        let cleaned = clean_path(&candidate);
        let base = clean_path(&root.path);

        // Kept as the original has it: a root of "/" gives a base of "//" here
        // and so refuses every pack. Nobody keeps templates at a filesystem root.
        if !cleaned.starts_with(&format!("{base}/")) && cleaned != base {
            return String::new();
        }

        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::template_root::{pack_path, resolve};
    use super::*;

    #[test]
    fn git_blob_sha_matches_git_hash_object() {
        // `git hash-object` of the empty file, and of "hello\n".
        assert_eq!(
            git_blob_sha(b""),
            "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391"
        );
        assert_eq!(
            git_blob_sha(b"hello\n"),
            "ce013625030ba8dba906f756967f9e9ca394464a"
        );
    }

    #[test]
    fn clean_path_is_qdir_clean_path() {
        assert_eq!(clean_path("/a//b/./c/../d/"), "/a/b/d");
        assert_eq!(clean_path("/.."), "/");
        assert_eq!(clean_path("/"), "/");
        assert_eq!(clean_path("a/../../b"), "../b");
        assert_eq!(clean_path("./"), ".");
    }

    // ---- tools/test-templateroot.cpp ----

    fn real_folder() -> String {
        std::env::temp_dir().to_string_lossy().into_owned()
    }

    #[test]
    fn nothing_set_is_not_the_folder_we_happen_to_be_in() {
        let root = resolve("");
        assert!(!root.usable, "an empty field is not a folder");
        assert!(!root.problem.is_empty(), "and says so");
        assert!(root.path.is_empty(), "and offers no path");

        assert!(!resolve("   ").usable, "and neither is one of only spaces");
        assert!(!resolve("\t\n").usable, "or of only whitespace");
    }

    #[test]
    fn a_relative_path_is_the_same_trap() {
        assert!(!resolve("templates").usable, "a bare name is refused");
        assert!(
            !resolve("./templates").usable,
            "and so is an explicit relative path"
        );
        assert!(!resolve("../templates").usable, "and one that climbs");
        assert!(
            resolve("templates").problem.contains("relative"),
            "and the message says why"
        );
    }

    #[test]
    fn a_real_folder_is_accepted() {
        let root = resolve(&real_folder());
        assert!(root.usable, "a real absolute folder is usable");
        assert!(root.problem.is_empty(), "with nothing to complain about");
        assert!(!root.path.is_empty(), "and a path to use");

        assert!(
            resolve(&format!("  {}  ", real_folder())).usable,
            "a pasted path with spaces around it still works"
        );
    }

    #[test]
    fn a_folder_that_is_not_there_says_so() {
        let missing = format!(
            "{}/no-such-templates-folder-xyz",
            clean_path(&real_folder())
        );
        let root = resolve(&missing);
        assert!(!root.usable, "a folder that does not exist is refused");
        assert!(
            root.problem.contains("does not exist"),
            "and the message says which way it is wrong"
        );
    }

    #[test]
    fn every_pack_path_stays_inside_the_root() {
        let root = resolve(&real_folder());
        assert!(root.usable, "the root under test is usable");

        let ok = pack_path(&root, "SEVILLE");
        assert!(!ok.is_empty(), "an ordinary pack name resolves");
        assert!(ok.starts_with(&clean_path(&root.path)), "inside the root");

        for pack in [
            "..",
            ".",
            "",
            "   ",
            "../evil",
            "../../evil",
            "sub/evil",
            "sub\\evil",
            "C:/windows",
            "/etc",
        ] {
            assert!(
                pack_path(&root, pack).is_empty(),
                "pack \"{pack}\" is refused"
            );
        }
    }

    #[test]
    fn an_unusable_root_yields_no_pack_path_at_all() {
        let empty = resolve("");
        assert!(
            pack_path(&empty, "platforms").is_empty(),
            "no root means no pack path, even for a plausible name"
        );
        assert!(
            pack_path(&empty, "SEVILLE").is_empty(),
            "and not for a real one either"
        );

        let relative = resolve("templates");
        assert!(
            pack_path(&relative, "SEVILLE").is_empty(),
            "and a relative root gives none"
        );
    }

    #[test]
    fn the_qt_runtime_case_specifically() {
        let none = resolve("");
        for folder in [
            "generic",
            "iconengines",
            "imageformats",
            "multimedia",
            "networkinformation",
            "platforminputcontexts",
            "platforms",
            "plugins",
            "position",
            "qml",
            "qmltooling",
            "resources",
        ] {
            assert!(
                pack_path(&none, folder).is_empty(),
                "\"{folder}\" cannot be pushed from an unset root"
            );
        }
    }

    #[test]
    fn a_pack_path_is_cleaned_rather_than_left_odd() {
        let root = resolve(&real_folder());
        let path = pack_path(&root, "SEVILLE");
        assert_eq!(
            path,
            clean_path(&format!("{}/SEVILLE", root.path)),
            "the pack path is the cleaned join of root and name"
        );
    }
}
