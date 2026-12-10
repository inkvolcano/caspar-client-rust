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
    /// The server's name.
    pub name: String,
    /// Its template folder.
    pub template_path: String,
}

/// `DatabaseManager::getConfigurationByName` / `updateConfiguration` / `getDevice`.
/// A missing setting reads as empty, as it does in the original.
pub trait Settings: Send + Sync {
    /// The value of row `name`; empty when there is none.
    fn get(&self, name: &str) -> String;
    /// Sets row `name` to `value`.
    fn set(&self, name: &str, value: &str);
    /// Every configured server.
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
    /// Empty settings.
    pub fn new() -> Self {
        Self::default()
    }

    /// These settings with `name` set to `value`.
    pub fn with(self, name: &str, value: &str) -> Self {
        self.set(name, value);
        self
    }

    /// Replaces the servers.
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
    /// Whether template push is on.
    fn is_enabled(&self) -> bool;
    /// The push token clients must send.
    fn token(&self) -> String;
    /// The templates folder.
    fn templates_root(&self) -> String;
    /// What `/templates/identify` answers.
    fn identify(&self) -> Value;
    /// Whether `peer` is locked out after bad tokens.
    fn is_throttled(&self, peer: &str) -> bool;
    /// Counts a bad token from `peer`.
    fn note_bad_token(&self, peer: &str);
    /// Clears `peer`'s bad tokens.
    fn note_good_token(&self, peer: &str);
    /// Relative path -> digest; Git blob digests when `git_style`.
    fn pack_digests(&self, pack: &str, git_style: bool) -> BTreeMap<String, String>;
    /// What `/templates/packs` answers.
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

/// `Common/GitBlobSha.h`.
pub use caspar_common::git_blob_sha::git_blob_sha_of as git_blob_sha;
/// `Common/TemplateScan.h`.
pub use caspar_common::template_scan;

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
