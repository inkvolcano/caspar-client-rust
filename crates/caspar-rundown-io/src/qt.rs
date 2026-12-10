//! Qt behaviour file handling depends on that `qtcompat` does not have yet.
//! These belong in `qtcompat` (noted in the pull request).

use md5::{Digest, Md5};

/// `QString(QCryptographicHash::hash(bytes, Md5).toHex())`.
pub fn md5_hex(bytes: &[u8]) -> String {
    let digest = Md5::digest(bytes);
    let mut hex = String::with_capacity(32);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

/// What `QIODevice::readAll` gives for a file opened with `QIODevice::Text`:
/// every carriage return is dropped, on every platform, whether or not a line
/// feed follows it.
pub fn read_text_mode(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().copied().filter(|&b| b != b'\r').collect()
}

/// `QFileInfo(path).absolutePath()`: the folder of the path made absolute
/// (against the current directory when it is relative) and cleaned.
pub fn absolute_path(path: &str) -> String {
    let path = if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.to_string()
    };
    let absolute = if is_absolute(&path) {
        path
    } else {
        let current = std::env::current_dir()
            .map(|dir| dir.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        format!("{}/{}", current.trim_end_matches('/'), path)
    };
    let clean = qtcompat::file_info::clean_path(&absolute).replace('\\', "/");
    match clean.rfind('/') {
        // "/Show.xml" is in "/", "C:/Show.xml" in "C:/".
        Some(0) => "/".to_string(),
        Some(at) if clean[..at].ends_with(':') => clean[..=at].to_string(),
        Some(at) => clean[..at].to_string(),
        None => clean,
    }
}

fn is_absolute(path: &str) -> bool {
    if path.starts_with('/') {
        return true;
    }
    let bytes = path.as_bytes();
    cfg!(windows)
        && bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && bytes[2] == b'/'
}

/// `QDir::toNativeSeparators`.
pub fn to_native_separators(path: &str) -> String {
    if cfg!(windows) {
        path.replace('/', "\\")
    } else {
        path.to_string()
    }
}

/// `QString::operator<` on file names: by UTF-16 code unit, which is what
/// `QDir::Name` sorts by when neither `IgnoreCase` nor `LocaleAware` is set.
pub fn utf16_order(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `QDir::entryList(filters, QDir::Files)` for name filters of the form
/// `*<suffix>`: plain files (and links to them), not hidden ones, whose name
/// ends in one of the suffixes whatever its case. Unsorted.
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

    // difference: rundown-io/opening-file-drops-every-carriage-return
    #[test]
    fn text_mode_drops_every_carriage_return() {
        assert_eq!(read_text_mode(b"a\r\nb\rc\r\r\n"), b"a\nbc\n");
    }

    #[test]
    fn md5_of_nothing() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
    }

    #[cfg(not(windows))]
    #[test]
    fn absolute_path_is_the_cleaned_folder() {
        assert_eq!(absolute_path("/shows/deep/../Show.xml"), "/shows");
        assert_eq!(absolute_path("/Show.xml"), "/");
        assert_eq!(absolute_path("/shows//er/./Show.xml"), "/shows/er");
    }

    #[test]
    fn names_sort_by_code_unit() {
        let mut names = vec!["b", "a b", "ä", "Z", "a", "_", "10", "9", "A"];
        names.sort_by(|a, b| utf16_order(a, b));
        assert_eq!(names, ["10", "9", "A", "Z", "_", "a", "a b", "b", "ä"]);
    }
}
