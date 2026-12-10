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
// caspar-common (wave 1, items 1-3): the rules from src/Common used here.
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

/// `Common/RundownTiming.h`, the formatting the run sheets use.
pub mod rundown_timing {
    pub const DAY: i32 = 24 * 60 * 60;

    pub fn parse_hard_out(text: &str) -> i32 {
        let re = regex::Regex::new(r"^\s*(\d{1,2}):(\d{2})(?::(\d{2}))?\s*$").unwrap();
        let Some(m) = re.captures(text) else {
            return -1;
        };
        let h: i32 = m[1].parse().unwrap_or(0);
        let mi: i32 = m[2].parse().unwrap_or(0);
        let s: i32 = m
            .get(3)
            .map(|s| s.as_str().parse().unwrap_or(0))
            .unwrap_or(0);
        if h > 23 || mi > 59 || s > 59 {
            return -1;
        }
        h * 3600 + mi * 60 + s
    }

    pub fn format_time_of_day(seconds: i32) -> String {
        let seconds = ((seconds % DAY) + DAY) % DAY;
        format!(
            "{:02}:{:02}:{:02}",
            seconds / 3600,
            (seconds % 3600) / 60,
            seconds % 60
        )
    }

    pub fn format_length(seconds: f64) -> String {
        // qRound64 rounds half away from zero.
        let total = (seconds.round() as i64).max(0);
        let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
        if h > 0 {
            format!("{h}:{m:02}:{s:02}")
        } else {
            format!("{m}:{s:02}")
        }
    }
}

/// `Common/RunSheetRules.h`.
pub mod run_sheet_rules {
    use super::rundown_timing;

    pub fn starts(lengths: &[f64], hard_out_seconds: i32) -> Vec<String> {
        let total: f64 = lengths.iter().filter(|l| **l >= 0.0).sum();
        let mut out = Vec::new();
        let mut offset = 0.0;
        for &length in lengths {
            if length < 0.0 {
                out.push(String::new());
                continue;
            }
            if hard_out_seconds >= 0 {
                let mut at = hard_out_seconds - (total - offset + 0.5) as i32;
                while at < 0 {
                    at += 24 * 3600;
                }
                out.push(rundown_timing::format_time_of_day(at % (24 * 3600)));
            } else {
                out.push(format!("+{}", rundown_timing::format_length(offset)));
            }
            offset += length;
        }
        out
    }

    pub fn total(lengths: &[f64]) -> f64 {
        lengths.iter().filter(|l| **l >= 0.0).sum()
    }
}

/// `Common/LiveRunSheetRules.h`.
pub mod live_run_sheet_rules {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum State {
        Idle,
        OnAir,
        Playing,
        Paused,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Live {
        pub state: State,
        pub remaining: f64,
    }

    pub fn live_state(
        clip_known: bool,
        elapsed: f64,
        total: f64,
        paused: bool,
        fired_at: i64,
        length: f64,
        now: i64,
    ) -> Live {
        let mut live = Live {
            state: State::Idle,
            remaining: -1.0,
        };
        if clip_known {
            live.state = if paused {
                State::Paused
            } else {
                State::Playing
            };
            live.remaining = if total > 0.0 {
                (total - elapsed).max(0.0)
            } else {
                -1.0
            };
            return live;
        }
        if fired_at < 0 {
            return live;
        }
        if length > 0.0 {
            let left = (fired_at as f64 + length * 1000.0 - now as f64) / 1000.0;
            if left <= 0.0 {
                return live;
            }
            live.state = State::OnAir;
            live.remaining = left;
            return live;
        }
        live.state = State::OnAir;
        live
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Pick {
        pub on_air: bool,
        pub disabled: bool,
        pub remaining: f64,
        pub fired_at: i64,
    }

    impl Default for Pick {
        fn default() -> Self {
            Self {
                on_air: false,
                disabled: false,
                remaining: -1.0,
                fired_at: -1,
            }
        }
    }

    pub fn primary_on_air(rows: &[Pick]) -> i32 {
        let (mut ending, mut latest, mut first) = (-1i32, -1i32, -1i32);
        for (i, row) in rows.iter().enumerate() {
            let i = i as i32;
            if !row.on_air {
                continue;
            }
            if first < 0 {
                first = i;
            }
            if row.remaining > 0.0
                && (ending < 0 || row.remaining < rows[ending as usize].remaining)
            {
                ending = i;
            }
            if row.fired_at >= 0 && (latest < 0 || row.fired_at > rows[latest as usize].fired_at) {
                latest = i;
            }
        }
        if ending >= 0 {
            ending
        } else if latest >= 0 {
            latest
        } else {
            first
        }
    }

    pub fn next_item(rows: &[Pick], selected: i32) -> i32 {
        let valid = |i: i32| i >= 0 && (i as usize) < rows.len();
        if valid(selected) && !rows[selected as usize].on_air && !rows[selected as usize].disabled {
            return selected;
        }
        let mut last_on_air = -1i32;
        for (i, row) in rows.iter().enumerate() {
            if row.on_air {
                last_on_air = i as i32;
            }
        }
        if valid(selected) && rows[selected as usize].on_air {
            last_on_air = last_on_air.max(selected);
        }
        for i in (last_on_air + 1).max(0)..rows.len() as i32 {
            let row = &rows[i as usize];
            if !row.on_air && !row.disabled {
                return i;
            }
        }
        -1
    }

    pub fn state_text(state: State) -> &'static str {
        match state {
            State::Playing => "playing",
            State::Paused => "paused",
            State::OnAir => "onair",
            State::Idle => "",
        }
    }
}

/// `Common/CheckInTarget.h`.
pub mod check_in_target {
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Decision {
        pub send: bool,
        pub url: String,
        pub token: String,
        pub reason: String,
    }

    pub fn decide(
        source_is_github: bool,
        source_url: &str,
        source_token: &str,
        check_in_url: &str,
        check_in_token: &str,
    ) -> Decision {
        let mut decision = Decision::default();
        let override_url = check_in_url.trim();
        if !override_url.is_empty() {
            let explicit_token = check_in_token.trim();
            decision.token = if explicit_token.is_empty() && !source_is_github {
                source_token.trim().to_string()
            } else {
                explicit_token.to_string()
            };
            if decision.token.is_empty() {
                decision.reason = if source_is_github {
                    "A check-in address is set but no check-in token. The GitHub token is \
                     not used here, so this needs the relay's own token."
                } else {
                    "A check-in address is set but there is no token to send with it."
                }
                .into();
                return decision;
            }
            decision.send = true;
            decision.url = override_url.to_string();
            return decision;
        }
        if source_is_github {
            decision.reason = "Templates come from GitHub, which has no check-in. \
                               Set a check-in address to report to a relay instead."
                .into();
            return decision;
        }
        if source_url.trim().is_empty() || source_token.trim().is_empty() {
            decision.reason = "No relay is configured, so there is nothing to report to.".into();
            return decision;
        }
        decision.send = true;
        decision.url = source_url.trim().to_string();
        decision.token = source_token.trim().to_string();
        decision
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Report {
        Nothing,
        Changed,
        Heartbeat,
    }

    pub fn report_for(
        digest: &str,
        last_digest: &str,
        seconds_since_last_send: i64,
        heartbeat_minutes: i32,
    ) -> Report {
        if seconds_since_last_send < 0 || last_digest.is_empty() {
            return Report::Changed;
        }
        if digest != last_digest {
            return Report::Changed;
        }
        if heartbeat_minutes <= 0 {
            return Report::Nothing;
        }
        if seconds_since_last_send >= heartbeat_minutes as i64 * 60 {
            Report::Heartbeat
        } else {
            Report::Nothing
        }
    }

    pub fn endpoint_for(base: &str) -> String {
        let trimmed = base.trim();
        if trimmed.is_empty() {
            return String::new();
        }
        format!(
            "{trimmed}{}",
            if trimmed.contains('?') {
                "&action=checkin"
            } else {
                "?action=checkin"
            }
        )
    }
}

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
