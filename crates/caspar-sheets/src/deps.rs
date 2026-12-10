//! Stand-ins for crates this one will use once they are merged.
//!
//! Each item names the crate and the C++ it stands in for. They are interfaces
//! (traits) where the real thing has state, and small local copies where the real
//! thing is a pure rule from `src/Common`; the copies are swapped for the real
//! crate at merge and are deliberately minimal.

use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::RwLock;

// ---------------------------------------------------------------------------
// caspar-db (wave 1, item 7): DatabaseManager's settings and devices.
// ---------------------------------------------------------------------------

/// A device as far as the sheets code cares: its name and its template folder.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub name: String,
    pub template_path: String,
}

/// `DatabaseManager::getConfigurationByName` / `updateConfiguration` / `getDevice`.
/// A missing setting reads as empty, as it does in the original.
pub trait Settings: Send + Sync {
    fn get(&self, name: &str) -> String;
    fn set(&self, name: &str, value: &str);
    fn devices(&self) -> Vec<Device>;

    /// `getDeviceByName`: an empty device when there is none.
    fn device_by_name(&self, name: &str) -> Device {
        self.devices()
            .into_iter()
            .find(|d| d.name == name)
            .unwrap_or_default()
    }
}

/// Settings held in memory, for tests, the example and anything without a database.
#[derive(Default)]
pub struct MemorySettings {
    values: RwLock<HashMap<String, String>>,
    devices: RwLock<Vec<Device>>,
}

impl MemorySettings {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(self, name: &str, value: &str) -> Self {
        self.set(name, value);
        self
    }

    pub fn set_devices(&self, devices: Vec<Device>) {
        *self.devices.write().unwrap() = devices;
    }
}

impl Settings for MemorySettings {
    fn get(&self, name: &str) -> String {
        self.values
            .read()
            .unwrap()
            .get(name)
            .cloned()
            .unwrap_or_default()
    }

    fn set(&self, name: &str, value: &str) {
        self.values
            .write()
            .unwrap()
            .insert(name.to_string(), value.to_string());
    }

    fn devices(&self) -> Vec<Device> {
        self.devices.read().unwrap().clone()
    }
}

// ---------------------------------------------------------------------------
// caspar-ops (wave 2, item 22): TemplateInstaller.
// ---------------------------------------------------------------------------

/// `TemplateInstaller`, the receiving half of a template push. The cache server
/// routes `/templates` to it and the relay client installs through it.
pub trait TemplatePacks: Send + Sync {
    fn is_enabled(&self) -> bool;
    fn token(&self) -> String;
    fn templates_root(&self) -> String;
    fn identify(&self) -> Value;
    fn is_throttled(&self, peer: &str) -> bool;
    fn note_bad_token(&self, peer: &str);
    fn note_good_token(&self, peer: &str);
    /// Relative path -> digest; Git blob digests when `git_style`.
    fn pack_digests(&self, pack: &str, git_style: bool) -> BTreeMap<String, String>;
    fn list_packs(&self) -> Value;
    /// The description and whether the pack was found.
    fn describe_pack(&self, pack: &str) -> (Value, bool);
    /// The HTTP status to answer with, and the reason when it is not 200.
    fn install_file(
        &self,
        pack: &str,
        relative_path: &str,
        body: &[u8],
        expected_sha1: &str,
    ) -> (u16, String);
}

/// `TemplateInstaller::isProtected`.
pub fn is_protected(relative_path: &str) -> bool {
    let normalised = relative_path.replace('\\', "/");
    if normalised.contains('/') {
        return false;
    }
    normalised.eq_ignore_ascii_case("project.js")
        || normalised.eq_ignore_ascii_case("extensions.json")
}

/// `TemplateInstaller::isSafeSegment`.
pub fn is_safe_segment(segment: &str) -> bool {
    if segment.is_empty() || segment == "." || segment == ".." {
        return false;
    }
    for c in segment.chars() {
        if c.is_alphanumeric() {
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
    const DEVICES: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let stem = segment.split('.').next().unwrap_or("").to_uppercase();
    !DEVICES.contains(&stem.as_str())
}

/// `TemplateInstaller::isSafeRelativePath`.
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

// ---------------------------------------------------------------------------
// caspar-common (wave 1, items 2-3, not merged yet): GitBlobSha and TemplateScan.
// ---------------------------------------------------------------------------

/// `Common/GitBlobSha.h`.
pub fn git_blob_sha(content: &[u8]) -> String {
    use sha1::{Digest, Sha1};
    let mut hash = Sha1::new();
    hash.update(format!("blob {}\0", content.len()).as_bytes());
    hash.update(content);
    hex::encode(hash.finalize())
}

/// `Common/TemplateScan.h`, the two readers the sheets code uses.
pub mod template_scan {
    use std::path::Path;

    /// `readText`: the file as UTF-8, a byte-order mark dropped.
    pub fn read_text(path: &Path) -> Option<String> {
        let bytes = std::fs::read(path).ok()?;
        Some(decode(&bytes))
    }

    /// `readScannable`: `readText` with every base64 payload left out first.
    /// (The original also remembers files by size and time; that is a speed-up
    /// and is left to caspar-common.)
    pub fn read_scannable(path: &Path) -> Option<String> {
        if !path.exists() {
            return None;
        }
        let bytes = std::fs::read(path).ok()?;
        Some(decode(&without_base64_payloads(&bytes)))
    }

    fn decode(bytes: &[u8]) -> String {
        let text = String::from_utf8_lossy(bytes).into_owned();
        match text.strip_prefix('\u{feff}') {
            Some(rest) => rest.to_string(),
            None => text,
        }
    }

    /// `withoutBase64Payloads`: from "base64," up to the first byte that cannot
    /// be part of base64.
    pub fn without_base64_payloads(bytes: &[u8]) -> Vec<u8> {
        const MARKER: &[u8] = b"base64,";
        let mut out = Vec::new();
        let mut from = 0;
        loop {
            let found = bytes[from..]
                .windows(MARKER.len())
                .position(|w| w == MARKER);
            let Some(offset) = found else {
                out.extend_from_slice(&bytes[from..]);
                return out;
            };
            let at = from + offset + MARKER.len();
            out.extend_from_slice(&bytes[from..at]);
            let mut end = at;
            while end < bytes.len() {
                let c = bytes[end];
                if c.is_ascii_alphanumeric() || c == b'+' || c == b'/' || c == b'=' {
                    end += 1;
                } else {
                    break;
                }
            }
            from = end;
        }
    }
}

// Merged from caspar-common (item 1): used directly.
pub use caspar_common::{check_in_target, live_run_sheet_rules, run_sheet_rules, rundown_timing};

/// `QSysInfo::machineHostName()`.
pub fn machine_host_name() -> String {
    gethostname::gethostname().to_string_lossy().into_owned()
}

/// `QSysInfo::prettyProductName()`, near enough: the distribution's own name on
/// Linux, the OS and version string elsewhere.
pub fn pretty_product_name() -> String {
    if let Ok(text) = std::fs::read_to_string("/etc/os-release") {
        for line in text.lines() {
            if let Some(value) = line.strip_prefix("PRETTY_NAME=") {
                return value.trim_matches('"').to_string();
            }
        }
    }
    std::env::consts::OS.to_string()
}

/// `QFileInfo::completeBaseName()` (stand-in: caspar-common keeps its copy
/// crate-private; move to qtcompat at merge). Both separators count, as Qt's
/// own path handling on Windows does.
pub fn complete_base_name(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match name.rfind('.') {
        Some(at) => name[..at].to_string(),
        None => name.to_string(),
    }
}
