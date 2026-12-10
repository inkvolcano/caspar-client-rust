//! `Common/TemplateScan.h`: whether a template file is read and scanned on
//! selection, and a memory of what the scan found so a file is read once, not
//! on every click.
//!
//! The Inspector's Invoke section learns a template's functions by reading its
//! HTML and running three regular expressions over it. A self-contained page
//! with its media embedded - 18 to 28 MB - took twenty seconds per click in
//! the original until three rules, all here:
//!
//! - the file is read in one go ([`read_text`]);
//! - a file over the limit is not scanned on selection; the operator presses
//!   Discover Functions to scan it on purpose, and is told why it was skipped;
//! - a file that has been scanned is not read again while its size and
//!   modification time are unchanged.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::SystemTime;

/// `QString::fromUtf8` of the bytes, without a leading byte-order mark.
fn decode(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text.into_owned(),
    }
}

/// The whole file as text. Line endings are kept as they are: every reader of
/// these files matches on `\s`, which takes a `\r`. A UTF-8 byte-order mark is
/// dropped.
pub fn read_text(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|bytes| decode(&bytes))
}

fn is_base64(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'+' || c == b'/' || c == b'='
}

/// The file's bytes with every base64 payload taken out: from `base64,` up to
/// the first byte that cannot be part of base64 (`[A-Za-z0-9+/=]`). What is
/// left is the template's own markup and script.
///
/// A declaration needs spaces, parentheses, braces or quotes, and a payload
/// holds none, so no match of the name scans can start, end or cross inside
/// one. Only for scans that look for names and declarations: anything that
/// reads a value out of the template must read the whole file.
pub fn without_base64_payloads(bytes: &[u8]) -> Vec<u8> {
    const MARKER: &[u8] = b"base64,";
    let mut out: Vec<u8> = Vec::new();
    let mut from = 0;
    loop {
        let Some(found) = find(&bytes[from..], MARKER) else {
            out.extend_from_slice(&bytes[from..]);
            return out;
        };
        let at = from + found + MARKER.len();
        out.extend_from_slice(&bytes[from..at]);
        let mut end = at;
        while end < bytes.len() && is_base64(bytes[end]) {
            end += 1;
        }
        from = end;
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// A file's size and modification time, as `QFileInfo` reports them: a file
/// that is not there has size 0 and no time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    /// Size.
    pub size: i64,
    /// Modification time, when the file system gives one.
    pub modified: Option<SystemTime>,
}

impl FileStamp {
    /// The stamp of the file at `path`; zero when it cannot be read.
    pub fn of(path: &Path) -> FileStamp {
        match std::fs::metadata(path) {
            Ok(meta) => FileStamp {
                size: meta.len() as i64,
                modified: meta.modified().ok(),
            },
            Err(_) => FileStamp {
                size: 0,
                modified: None,
            },
        }
    }
}

struct Held {
    stamp: FileStamp,
    text: String,
}

static HELD: Mutex<Option<HashMap<String, Held>>> = Mutex::new(None);

/// [`read_text`] with the base64 payloads left out before decoding - for the
/// scans that only look for names and declarations. Remembered per file while
/// its size and modification time are unchanged, for at most 64 files.
pub fn read_scannable(path: &Path) -> Option<String> {
    if !path.exists() {
        return None;
    }
    let key = path.to_string_lossy().to_string();
    let stamp = FileStamp::of(path);

    let mut guard = HELD.lock().unwrap_or_else(|e| e.into_inner());
    let held = guard.get_or_insert_with(HashMap::new);
    if let Some(found) = held.get(&key) {
        if found.stamp == stamp {
            return Some(found.text.clone());
        }
    }

    let bytes = std::fs::read(path).ok()?;
    let text = decode(&without_base64_payloads(&bytes));

    if held.len() >= 64 && !held.contains_key(&key) {
        held.clear();
    }
    held.insert(
        key,
        Held {
            stamp,
            text: text.clone(),
        },
    );
    Some(text)
}

/// Above this a template is not scanned when it is merely selected.
pub const SCAN_ON_SELECTION_LIMIT: i64 = 64 * 1024 * 1024;

/// Whether a template of `file_size` bytes is scanned as soon as it is selected.
pub fn scan_on_selection(file_size: i64) -> bool {
    file_size <= SCAN_ON_SELECTION_LIMIT
}

/// What to tell the operator when a selection skipped the scan.
pub fn skipped_notice(file_size: i64) -> String {
    format!(
        "This template is {} MB, so its functions were not scanned on selection. \
         Press Discover Functions to scan it.",
        crate::qt_extra::fmt_f(file_size as f64 / (1024.0 * 1024.0), 1)
    )
}

/// One scanned file. Fresh while the file on disk has the same size and time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Size and time of the file when it was scanned.
    pub stamp: FileStamp,
    /// Functions found in it.
    pub functions: Vec<String>,
}

/// Scan results by path, reused while a file is unchanged.
#[derive(Debug, Clone, Default)]
pub struct Cache {
    entries: HashMap<String, Entry>,
}

impl Cache {
    /// Creates a `Cache` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The functions found before for this file, if it has not changed since.
    pub fn lookup(&self, path: &str, info: &FileStamp) -> Option<&[String]> {
        let entry = self.entries.get(path)?;
        (entry.stamp == *info).then_some(entry.functions.as_slice())
    }

    /// Stores the functions found in `path`, stamped with `info`.
    pub fn remember(&mut self, path: &str, info: &FileStamp, functions: Vec<String>) {
        self.entries.insert(
            path.to_string(),
            Entry {
                stamp: *info,
                functions,
            },
        );
    }

    /// The count.
    pub fn count(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests;
