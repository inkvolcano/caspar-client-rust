//! `QDir` as the client uses it: listing a folder's files by suffix, and
//! native separators.

/// `QDir::toNativeSeparators`: `/` becomes `\\` on Windows; elsewhere the
/// path is unchanged.
pub fn to_native_separators(path: &str) -> String {
    if cfg!(windows) {
        path.replace('/', "\\")
    } else {
        path.to_string()
    }
}

/// `QDir(directory).entryList(filters, QDir::Files)` for name filters of the
/// form `*<suffix>` (given as the lower-case suffixes): plain files (and links
/// to them), not hidden ones, whose name ends in one of the suffixes whatever
/// its case. Unsorted; a folder that cannot be read lists nothing.
pub fn entry_list(directory: &str, suffixes: &[&str]) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let Ok(metadata) = std::fs::metadata(entry.path()) else {
            continue;
        };
        if !metadata.is_file() || is_hidden(&name, &metadata) {
            continue;
        }
        let lower = name.to_lowercase();
        if suffixes.iter().any(|suffix| lower.ends_with(suffix)) {
            names.push(name);
        }
    }
    names
}

#[cfg(windows)]
fn is_hidden(_name: &str, metadata: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    metadata.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0
}

#[cfg(not(windows))]
fn is_hidden(name: &str, _metadata: &std::fs::Metadata) -> bool {
    name.starts_with('.')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_files_by_suffix_whatever_the_case() {
        let dir = std::env::temp_dir().join(format!("qtcompat-dir-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub.xml")).unwrap();
        for name in ["a.xml", "B.XML", ".hidden.xml", "c.txt", "d.xml.part"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let mut names = entry_list(dir.to_str().unwrap(), &[".xml"]);
        let part = entry_list(dir.to_str().unwrap(), &[".xml.part"]);
        std::fs::remove_dir_all(dir).unwrap();
        names.sort();
        // Hidden is a leading dot on Unix; on Windows it is the hidden
        // attribute, which std::fs::write does not set.
        if cfg!(windows) {
            assert_eq!(names, [".hidden.xml", "B.XML", "a.xml"]);
        } else {
            assert_eq!(names, ["B.XML", "a.xml"]);
        }
        assert_eq!(part, ["d.xml.part"]);
        assert!(entry_list("/no/such/folder", &[".xml"]).is_empty());
    }
}
