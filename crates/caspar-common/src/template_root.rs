//! `Common/TemplateRoot.h`: what the push tool is pointed at, and whether it
//! is pointed at anything.
//!
//! The templates folder is a text field. Left empty, the old code did
//! `QDir("")`, which Qt resolves to the working directory - and the tool
//! listed Qt's own runtime folders as template packs, and would have pushed
//! them. So the root is not a string: it is set and usable, set and wrong, or
//! not set, and nothing downstream proceeds without one.

use std::path::Path;

use qtcompat::file_info::clean_path;
use qtcompat::string::trimmed;

/// The templates folder, resolved.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Root {
    /// Whether the folder can be used.
    pub usable: bool,
    /// Absolute, when usable.
    pub path: String,
    /// What to tell the operator, when not.
    pub problem: String,
}

fn problem(text: String) -> Root {
    Root {
        problem: text,
        ..Root::default()
    }
}

/// Resolves the templates folder the operator typed.
pub fn resolve(typed: &str) -> Root {
    let typed = trimmed(typed);
    if typed.is_empty() {
        return problem("No templates folder is set. Use Browse to pick one.".into());
    }

    // A relative path resolves against wherever the tool happens to have been
    // started from, which is never what somebody typing a templates folder
    // meant.
    let info = Path::new(typed);
    if !info.is_absolute() {
        return problem(format!(
            "\"{typed}\" is a relative path. Give the full path to the folder."
        ));
    }
    if !info.exists() {
        return problem(format!("\"{typed}\" does not exist."));
    }
    if !info.is_dir() {
        return problem(format!("\"{typed}\" is a file, not a folder."));
    }

    Root {
        usable: true,
        // QDir(path).absolutePath() of an absolute path: the cleaned path.
        path: clean_path(typed),
        problem: String::new(),
    }
}

/// The folder a pack lives in, or empty when it would not be inside the root.
/// Pack names also come back from a saved setting, and a name that climbed
/// out of the root would have the tool comparing - and uploading - something
/// nobody chose.
pub fn pack_path(root: &Root, pack: &str) -> String {
    if !root.usable {
        return String::new();
    }
    let name = trimmed(pack);
    if name.is_empty() || name == "." || name == ".." {
        return String::new();
    }
    if name.contains('/') || name.contains('\\') || name.contains(':') {
        return String::new();
    }

    // QDir(root.path).filePath(name)
    let candidate = if root.path.ends_with('/') {
        format!("{}{name}", root.path)
    } else {
        format!("{}/{name}", root.path)
    };

    // Belt and braces: inside the root even after cleaning.
    let cleaned = clean_path(&candidate);
    let base = clean_path(&root.path);
    if !cleaned.starts_with(&format!("{base}/")) && cleaned != base {
        return String::new();
    }
    cleaned
}

#[cfg(test)]
mod tests;
