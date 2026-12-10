//! `src/Widgets/TemplateInstaller`: installing a template pack pushed from a
//! dev machine - the receiving half of the push tool.
//!
//! Three rules, none negotiable from the wire:
//!
//! * It is off unless switched on, and every request carries a token. A
//!   template is HTML that CasparCG executes.
//! * Nothing escapes the pack folder. Paths are taken apart segment by segment
//!   and the result is checked against the folder it must sit under.
//! * `project.js` and `extensions.json` at the root of a pack are never
//!   written: the operator owns them.
//!
//! The original reads its settings from the database inside each call; here
//! the caller passes the templates root ([`templates_root`]) so the functions
//! stay plain. Tested by `tests/template_paths.rs` and
//! `tests/template_install.rs`, ports of `tools/test-paths.cpp` and
//! `tools/test-install.cpp`.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use caspar_common::qt_json::{Json, JsonObject, JsonValue};
use chrono::{DateTime, SecondsFormat, Utc};

use crate::host::{ConfigStore, DeviceInfo};
use caspar_common::git_blob_sha::git_blob_sha_of;
use qtcompat::qchar::is_letter_or_number_bmp as is_letter_or_number;
use qtcompat::string::{section_first, trimmed};
use sha1::{Digest, Sha1};

/// Whether this client accepts template pushes (`TemplatePushEnabled`).
pub fn is_enabled(config: &dyn ConfigStore) -> bool {
    config.get("TemplatePushEnabled") == "true"
}

/// The token a push must carry (`TemplatePushToken`).
pub fn token(config: &dyn ConfigStore) -> String {
    trimmed(&config.get("TemplatePushToken")).to_string()
}

/// A fresh push token, as the Settings dialog's Generate button makes one:
/// `QUuid::createUuid().toString(QUuid::WithoutBraces)`, a random (version 4)
/// UUID from the operating system's random source, in lowercase with dashes.
pub fn new_token() -> String {
    uuid::Uuid::new_v4().hyphenated().to_string()
}

/// Where packs live: the configured path, or the template path of the first
/// device that has one, so a normal setup needs nothing configured.
pub fn templates_root(config: &dyn ConfigStore, devices: &[DeviceInfo]) -> String {
    let configured = config.get("TemplatePushPath");
    let configured = trimmed(&configured);
    if !configured.is_empty() {
        return configured.to_string();
    }
    devices
        .iter()
        .map(|d| trimmed(&d.template_path).to_string())
        .find(|p| !p.is_empty())
        .unwrap_or_default()
}

/// Case-insensitive, and only at the root of a pack.
pub fn is_protected(relative_path: &str) -> bool {
    let normalised = relative_path.replace('\\', "/");
    if normalised.contains('/') {
        return false;
    }
    let lower = normalised.to_lowercase();
    lower == "project.js" || lower == "extensions.json"
}

/// A single path segment: no separators, no dots-only names, nothing a shell
/// or a path parser downstream could read as an instruction.
pub fn is_safe_segment(segment: &str) -> bool {
    if segment.is_empty() || segment == "." || segment == ".." {
        return false;
    }
    for c in segment.chars() {
        if is_letter_or_number(c) {
            continue;
        }
        if matches!(c, '.' | '-' | '_' | ' ' | '(' | ')' | '+') {
            continue;
        }
        return false;
    }
    // Windows strips trailing dots and spaces, so "a. " and "a" would be the
    // same file by two names.
    if segment.ends_with('.') || segment.ends_with(' ') {
        return false;
    }
    // Device names on Windows, with or without an extension.
    const DEVICES: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    !DEVICES.contains(&section_first(segment, '.').to_uppercase().as_str())
}

/// A relative path that stays inside its pack once resolved. A backslash is a
/// separator, as it is on the machine this lands on.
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

/// `sha1("blob <size>\0" + content)`: how Git names a file's contents.
pub fn git_blob_sha(content: &[u8]) -> String {
    git_blob_sha_of(content)
}

/// `QDir::cleanPath`, as Qt 6.4 does it: a `..` that climbs past the root
/// of an absolute path is kept (`/../a` stays), and an empty path stays
/// empty. Checked on random paths in `tests/differential.rs`.
pub fn clean_path(path: &str) -> String {
    qtcompat::file_info::clean_path(path)
}

/// `QDir(dir).filePath(name)`.
fn file_path(dir: &str, name: &str) -> String {
    if Path::new(name).is_absolute() || dir.is_empty() {
        return name.to_string();
    }
    if dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

/// `QDir(dir).absolutePath()`.
fn absolute(dir: &str) -> String {
    let p = Path::new(dir);
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    };
    abs.to_string_lossy().replace('\\', "/")
}

/// The files under `dir` as `QDirIterator(dir, QDir::Files, Subdirectories)`
/// finds them: hidden files and folders are not listed, and they are given
/// back sorted so a listing reads the same every time.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    fn hidden(entry: &fs::DirEntry) -> bool {
        entry.file_name().to_string_lossy().starts_with('.')
    }
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        let mut entries: Vec<fs::DirEntry> =
            rd.filter_map(Result::ok).filter(|e| !hidden(e)).collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let path = e.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.is_file() {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, &mut out);
    out
}

fn relative(base: &Path, file: &Path) -> String {
    file.strip_prefix(base)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| file.to_string_lossy().to_string())
}

/// Every file in a pack with the digest to compare it by, keyed on the
/// relative path with forward slashes. Git blob digests when `git_style`.
pub fn pack_digests(root: &str, pack: &str, git_style: bool) -> BTreeMap<String, String> {
    let mut digests = BTreeMap::new();
    if root.is_empty() || !is_safe_segment(pack) {
        return digests;
    }
    let pack_dir = PathBuf::from(file_path(root, pack));
    if !pack_dir.is_dir() {
        return digests;
    }
    for file in files_under(&pack_dir) {
        let Ok(content) = fs::read(&file) else {
            continue;
        };
        let digest = if git_style {
            git_blob_sha(&content)
        } else {
            sha1_hex(&content)
        };
        digests.insert(relative(&pack_dir, &file), digest);
    }
    digests
}

fn iso_utc(time: std::time::SystemTime) -> String {
    let t: DateTime<Utc> = time.into();
    t.with_nanosecond_zero()
        .to_rfc3339_opts(SecondsFormat::Secs, true)
}

trait NoNanos {
    fn with_nanosecond_zero(self) -> Self;
}
impl NoNanos for DateTime<Utc> {
    fn with_nanosecond_zero(self) -> Self {
        use chrono::Timelike;
        self.with_nanosecond(0).unwrap_or(self)
    }
}

/// The packs on this machine, with enough of a fingerprint to compare.
pub fn list_packs(root: &str) -> Json {
    let mut packs = Vec::new();
    let dir = Path::new(root);
    if !root.is_empty() && dir.is_dir() {
        let mut names: Vec<String> = fs::read_dir(dir)
            .map(|rd| {
                rd.filter_map(Result::ok)
                    .filter(|e| e.path().is_dir())
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .filter(|n| !n.starts_with('.'))
                    .collect()
            })
            .unwrap_or_default();
        names.sort_by(|a, b| qtcompat::compare_utf16(a, b));
        for name in names {
            let mut files = 0;
            let mut bytes: u64 = 0;
            let mut newest: Option<std::time::SystemTime> = None;
            for file in files_under(&dir.join(&name)) {
                let Ok(meta) = fs::metadata(&file) else {
                    continue;
                };
                files += 1;
                bytes += meta.len();
                if let Ok(modified) = meta.modified() {
                    if newest.is_none_or(|n| modified > n) {
                        newest = Some(modified);
                    }
                }
            }
            packs.push(Json::from(caspar_common::json_object! {
                "name" => name,
                "files" => files,
                "bytes" => bytes,
                "newest" => newest.map(iso_utc).unwrap_or_default(),
            }));
        }
    }
    Json::from(caspar_common::json_object! { "root" => root, "packs" => packs })
}

/// Every file with a digest, so the pusher sends only what differs. The bool
/// says whether the pack was there.
pub fn describe_pack(root: &str, pack: &str) -> (Json, bool) {
    let mut result = JsonObject::new();
    result.insert("name", Json::from(pack));
    if root.is_empty() || !is_safe_segment(pack) {
        return (Json::Object(result), false);
    }
    let pack_dir = PathBuf::from(file_path(root, pack));
    if !pack_dir.is_dir() {
        return (Json::Object(result), false);
    }
    let mut files = Vec::new();
    for file in files_under(&pack_dir) {
        let rel = relative(&pack_dir, &file);
        let mut entry = JsonObject::new();
        entry.insert("path", Json::from(&rel));
        entry.insert(
            "bytes",
            Json::from(fs::metadata(&file).map(|m| m.len()).unwrap_or(0)),
        );
        entry.insert("protected", Json::from(is_protected(&rel)));
        if let Ok(content) = fs::read(&file) {
            entry.insert("sha1", Json::from(sha1_hex(&content)));
        }
        files.push(Json::Object(entry));
    }
    result.insert("files", Json::Array(files));
    (Json::Object(result), true)
}

/// A refused or failed install: the HTTP status to answer and why, so the
/// reason survives all the way to the pusher's log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallError {
    /// The HTTP status to answer.
    pub status: u16,
    /// Why.
    pub message: String,
}

fn refuse(status: u16, message: impl Into<String>) -> Result<(), InstallError> {
    Err(InstallError {
        status,
        message: message.into(),
    })
}

/// Writes one file into a pack, whole or not at all. `expected_sha1`, when
/// not empty, must match the body or nothing is written. `Ok` is a 200.
pub fn install_file(
    root: &str,
    pack: &str,
    relative_path: &str,
    body: &[u8],
    expected_sha1: &str,
) -> Result<(), InstallError> {
    if !expected_sha1.is_empty() && !sha1_hex(body).eq_ignore_ascii_case(trimmed(expected_sha1)) {
        // Checked first: the cheapest thing to do with bytes that are not what
        // the sender says they are is nothing at all.
        return refuse(422, "The body does not match the digest the sender claimed");
    }
    if root.is_empty() {
        return refuse(500, "No template path is configured and no device has one");
    }
    if !is_safe_segment(pack) {
        return refuse(400, format!("'{pack}' is not a usable pack name"));
    }
    if !is_safe_relative_path(relative_path) {
        return refuse(
            400,
            format!("'{relative_path}' is not a usable path inside a pack"),
        );
    }
    if is_protected(relative_path) {
        return refuse(
            409,
            format!("{relative_path} belongs to this machine and is never written by a push"),
        );
    }

    let pack_dir = file_path(root, pack);
    // A backslash is a separator on the machine a pack lands on (Windows); it
    // is read as one everywhere, so a Windows-style path lands in the same
    // place on any platform.
    let destination = clean_path(&file_path(&pack_dir, &relative_path.replace('\\', "/")));

    // Both prefixes, not just the pack: a pack name that climbed out of the
    // templates folder would take the pack prefix with it.
    let root_prefix = clean_path(&absolute(root)) + "/";
    let pack_prefix = clean_path(&absolute(&pack_dir)) + "/";
    if !destination.starts_with(&pack_prefix) || !destination.starts_with(&root_prefix) {
        return refuse(400, "That path would land outside the pack");
    }

    let destination = PathBuf::from(destination);
    let folder = destination
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    if fs::create_dir_all(&folder).is_err() {
        return refuse(500, format!("Cannot create {}", folder.display()));
    }

    // QSaveFile: a temporary beside the target, renamed over it once complete.
    let file_name = destination
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    // QSaveFile::open's own refusals, before it makes its temporary.
    if destination.is_dir() {
        return refuse(
            500,
            format!(
                "Cannot write {}: Filename refers to a directory",
                destination.display()
            ),
        );
    }
    if destination.exists()
        && fs::OpenOptions::new()
            .write(true)
            .open(&destination)
            .is_err()
    {
        return refuse(
            500,
            format!(
                "Cannot write {0}: Existing file {0} is not writable",
                destination.display()
            ),
        );
    }
    let temp = folder.join(format!(".{file_name}.{}.part", std::process::id()));
    let written = fs::File::create(&temp).and_then(|mut f| {
        f.write_all(body)?;
        f.sync_all()
    });
    if let Err(e) = written {
        let _ = fs::remove_file(&temp);
        return refuse(
            500,
            format!(
                "Cannot write {}: {}",
                destination.display(),
                error_string(&e)
            ),
        );
    }
    if let Err(e) = fs::rename(&temp, &destination) {
        let _ = fs::remove_file(&temp);
        return refuse(
            500,
            format!(
                "Cannot finish writing {}: {}",
                destination.display(),
                error_string(&e)
            ),
        );
    }
    Ok(())
}

/// `QFileDevice::errorString()` for an OS error: the system's text
/// (`qt_error_string`), which `std::io::Error` prints with " (os error N)"
/// after it.
fn error_string(e: &std::io::Error) -> String {
    let text = e.to_string();
    match (e.raw_os_error(), text.rfind(" (os error ")) {
        (Some(_), Some(at)) => text[..at].to_string(),
        _ => text,
    }
}

/// The status `installFile` answered: 200, or the refusal's.
pub fn install_status(result: &Result<(), InstallError>) -> u16 {
    match result {
        Ok(()) => 200,
        Err(e) => e.status,
    }
}

/// This machine's name, `QSysInfo::machineHostName()`: `gethostname()` on
/// Unix and the DNS host name on Windows, as Qt asks the system for it.
pub fn host_name() -> String {
    gethostname::gethostname().to_string_lossy().into_owned()
}

/// `QSysInfo::prettyProductName()`: on Linux the os-release PRETTY_NAME, as Qt
/// reads it; elsewhere the platform's name.
pub fn pretty_product_name() -> String {
    if cfg!(target_os = "linux") {
        if let Ok(text) = fs::read_to_string("/etc/os-release") {
            for line in text.lines() {
                if let Some(v) = line.strip_prefix("PRETTY_NAME=") {
                    return v.trim_matches('"').to_string();
                }
            }
        }
        return "Linux".into();
    }
    if cfg!(windows) {
        "Windows".into()
    } else if cfg!(target_os = "macos") {
        "macOS".into()
    } else {
        std::env::consts::OS.into()
    }
}

/// Who this client is, for a pusher that has only an address to go on.
pub fn identify(config: &dyn ConfigStore, root: &str) -> Json {
    let packs = list_packs(root).get("packs").items().len();
    Json::from(caspar_common::json_object! {
        "application" => "CasparCG Client",
        "host" => host_name(),
        "os" => pretty_product_name(),
        "templatesRoot" => root,
        "pushEnabled" => is_enabled(config),
        "packs" => packs,
        "at" => Utc::now().with_nanosecond_zero().to_rfc3339_opts(SecondsFormat::Secs, true),
    })
}

const MAXIMUM_FAILURES: i32 = 5;
const BLOCK_MS: i64 = 5 * 60 * 1000;
/// Addresses tracked at once. Past this, addresses that are not blocked are
/// forgotten first, so many addresses each sending one wrong token cannot
/// grow the table without end (DIFFERENCES.md).
pub const MAXIMUM_TRACKED_PEERS: usize = 4096;

#[derive(Debug, Clone, Copy, Default)]
struct Attempts {
    failures: i32,
    blocked_until: i64,
}

/// Wrong tokens by address. Repeated ones from the same address are refused
/// outright for five minutes. In memory only: a restart clears it.
#[derive(Debug, Default)]
pub struct Throttle {
    attempts: HashMap<String, Attempts>,
}

fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

impl Throttle {
    /// Nobody throttled.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether `peer` is locked out now.
    pub fn is_throttled(&self, peer: &str) -> bool {
        self.is_throttled_at(peer, now_ms())
    }

    /// Whether `peer` is locked out at `now_ms`.
    pub fn is_throttled_at(&self, peer: &str, now_ms: i64) -> bool {
        self.attempts
            .get(peer)
            .is_some_and(|a| a.blocked_until > now_ms)
    }

    /// Counts a bad token from `peer` now.
    pub fn note_bad_token(&mut self, peer: &str) {
        self.note_bad_token_at(peer, now_ms());
    }

    /// Counts a bad token from `peer` at `now_ms`.
    pub fn note_bad_token_at(&mut self, peer: &str, now_ms: i64) {
        if !self.attempts.contains_key(peer) && self.attempts.len() >= MAXIMUM_TRACKED_PEERS {
            self.attempts.retain(|_, a| a.blocked_until > now_ms);
            if self.attempts.len() >= MAXIMUM_TRACKED_PEERS {
                let soonest = self
                    .attempts
                    .iter()
                    .min_by_key(|(_, a)| a.blocked_until)
                    .map(|(p, _)| p.clone());
                if let Some(soonest) = soonest {
                    self.attempts.remove(&soonest);
                }
            }
        }
        let attempts = self.attempts.entry(peer.to_string()).or_default();
        attempts.failures += 1;
        if attempts.failures >= MAXIMUM_FAILURES {
            attempts.blocked_until = now_ms + BLOCK_MS;
            attempts.failures = 0;
        }
    }

    /// One good token clears the count.
    pub fn note_good_token(&mut self, peer: &str) {
        self.attempts.remove(peer);
    }
}

/// sha1 of the bytes as lowercase hex, `QCryptographicHash::hash(.., Sha1).toHex()`.
pub fn sha1_hex(content: &[u8]) -> String {
    Sha1::digest(content)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::MemoryConfig;

    #[test]
    fn new_tokens_are_random_uuids() {
        let a = new_token();
        let b = new_token();
        assert_ne!(a, b, "every press of Generate gives a new token");
        // QUuid::WithoutBraces: 8-4-4-4-12 lowercase hex, version 4.
        assert_eq!(a.len(), 36);
        let parts: Vec<&str> = a.split('-').collect();
        assert_eq!(
            parts.iter().map(|p| p.len()).collect::<Vec<_>>(),
            [8, 4, 4, 4, 12]
        );
        assert!(a
            .chars()
            .all(|c| c == '-' || c.is_ascii_digit() || ('a'..='f').contains(&c)));
        assert!(parts[2].starts_with('4'));
    }

    #[test]
    fn settings_and_root() {
        let mut config = MemoryConfig::default();
        let devices = vec![
            DeviceInfo {
                name: "A".into(),
                template_path: "  ".into(),
                ..Default::default()
            },
            DeviceInfo {
                name: "B".into(),
                template_path: " /srv/templates ".into(),
                ..Default::default()
            },
        ];
        assert!(!is_enabled(&config));
        assert_eq!(templates_root(&config, &devices), "/srv/templates");
        assert_eq!(templates_root(&config, &[]), "");
        config.set("TemplatePushPath", " /data/t ");
        config.set("TemplatePushEnabled", "true");
        config.set("TemplatePushToken", " secret\n");
        assert_eq!(templates_root(&config, &devices), "/data/t");
        assert!(is_enabled(&config));
        assert_eq!(token(&config), "secret");
    }

    /// Not in the original (DIFFERENCES.md): one wrong token from each of
    /// very many addresses does not grow the table without end, and a
    /// blocked address stays blocked.
    // difference: ops/token-lockout-table-bounded
    #[test]
    fn the_lockout_table_is_bounded() {
        let mut t = Throttle::new();
        for _ in 0..5 {
            t.note_bad_token_at("blocked", 1000);
        }
        for i in 0..MAXIMUM_TRACKED_PEERS * 3 {
            t.note_bad_token_at(&format!("10.0.{}.{}", i / 256, i % 256), 2000);
        }
        assert!(t.attempts.len() <= MAXIMUM_TRACKED_PEERS);
        assert!(t.is_throttled_at("blocked", 3000));
    }

    #[test]
    fn the_block_lasts_five_minutes() {
        let mut t = Throttle::new();
        for _ in 0..5 {
            t.note_bad_token_at("p", 1000);
        }
        assert!(t.is_throttled_at("p", 1000 + BLOCK_MS - 1));
        assert!(!t.is_throttled_at("p", 1000 + BLOCK_MS));
    }

    // difference: ops/template-installer-listings
    #[test]
    fn listings_are_sorted_and_skip_hidden_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for path in [
            "b/z.html",
            "b/a/y.css",
            "b/.git/HEAD",
            "b/.secret",
            "a/x.html",
            ".hidden/x",
        ] {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"x").unwrap();
        }
        let root = root.to_str().unwrap();
        let names: Vec<_> = list_packs(root)
            .get("packs")
            .items()
            .iter()
            .map(|p| p.get("name").str().to_string())
            .collect();
        assert_eq!(names, ["a", "b"]);
        let (pack, found) = describe_pack(root, "b");
        assert!(found);
        let paths: Vec<_> = pack
            .get("files")
            .items()
            .iter()
            .map(|f| f.get("path").str().to_string())
            .collect();
        assert_eq!(paths, ["a/y.css", "z.html"]);
        let digests: Vec<_> = pack_digests(root, "b", false).into_keys().collect();
        assert_eq!(digests, ["a/y.css", "z.html"]);
    }

    /// `QSaveFile`'s refusals and `QFileDevice::errorString()`, as Qt 6.4
    /// words them (checked with a QSaveFile on Linux, run as a user).
    #[cfg(unix)]
    #[test]
    fn io_errors_read_as_qt_words_them() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_str().unwrap();
        // A folder where the file should go.
        fs::create_dir_all(dir.path().join("P/a.html/inside")).unwrap();
        let err = install_file(root, "P", "a.html", b"x", "").unwrap_err();
        assert_eq!(err.status, 500);
        let target = dir.path().join("P/a.html");
        assert_eq!(
            err.message,
            format!(
                "Cannot write {}: Filename refers to a directory",
                target.display()
            )
        );
        // Root may write anywhere; the rest needs an ordinary user.
        let probe = dir.path().join("probe");
        fs::write(&probe, b"x").unwrap();
        fs::set_permissions(&probe, fs::Permissions::from_mode(0o400)).unwrap();
        let root_user = fs::OpenOptions::new().write(true).open(&probe).is_ok();
        if !root_user {
            fs::write(dir.path().join("P/ro.html"), b"old").unwrap();
            let ro = dir.path().join("P/ro.html");
            fs::set_permissions(&ro, fs::Permissions::from_mode(0o400)).unwrap();
            let err = install_file(root, "P", "ro.html", b"x", "").unwrap_err();
            assert_eq!(
                err.message,
                format!(
                    "Cannot write {0}: Existing file {0} is not writable",
                    ro.display()
                )
            );
            fs::create_dir_all(dir.path().join("Q")).unwrap();
            fs::set_permissions(dir.path().join("Q"), fs::Permissions::from_mode(0o500)).unwrap();
            let err = install_file(root, "Q", "a.html", b"x", "").unwrap_err();
            assert_eq!(
                err.message,
                format!(
                    "Cannot write {}: Permission denied",
                    dir.path().join("Q/a.html").display()
                )
            );
            fs::set_permissions(dir.path().join("Q"), fs::Permissions::from_mode(0o700)).unwrap();
        }
        let os = std::io::Error::from_raw_os_error(13);
        assert_eq!(error_string(&os), "Permission denied");
        let plain = std::io::Error::new(std::io::ErrorKind::WriteZero, "short write");
        assert_eq!(error_string(&plain), "short write");
    }

    // difference: ops/template-installer-clean-path-turned-into
    #[test]
    fn clean_path_as_qt() {
        assert_eq!(clean_path("/a/b/../c//d/./"), "/a/c/d");
        assert_eq!(clean_path("/../a"), "/../a");
        assert_eq!(clean_path("/a/b/../../.."), "/..");
        assert_eq!(clean_path("a/../../b"), "../b");
        assert_eq!(clean_path(""), "");
        assert_eq!(clean_path("a/.."), ".");
    }
}
