//! Stand-in for `caspar_common::client_release` (src/Common/ClientRelease.h),
//! which wave-1 item 3 ports. Only what this crate uses, ported line for line;
//! reconciled with the common crate at merge.

use std::cmp::Ordering;

/// `ClientRelease::allowedSources()`: where builds may be fetched from, and
/// nowhere else. A fixed list rather than a setting, because a build is a
/// program that runs with the operator's privileges.
///
/// Fixed at compile time by `CASPAR_UPDATE_SOURCE` (comma-separated, the first
/// is the one asked), as in `caspar_common::client_release`; unset, it is the
/// C++ client's `inkvolcano/casparcg-builds`.
pub fn allowed_sources() -> Vec<&'static str> {
    sources_from(BUILT_IN_SOURCES)
}

/// Where the C++ client fetches builds from.
pub const ORIGINAL_SOURCE: &str = "inkvolcano/casparcg-builds";

/// The `CASPAR_UPDATE_SOURCE` this build was compiled with.
pub const BUILT_IN_SOURCES: &str = match option_env!("CASPAR_UPDATE_SOURCE") {
    Some(sources) => sources,
    None => ORIGINAL_SOURCE,
};

/// A `CASPAR_UPDATE_SOURCE` value as a list: comma-separated, blanks
/// dropped; nothing usable reads as [`ORIGINAL_SOURCE`].
pub fn sources_from(spec: &str) -> Vec<&str> {
    let listed: Vec<&str> = spec
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if listed.is_empty() {
        vec![ORIGINAL_SOURCE]
    } else {
        listed
    }
}

/// The first allowed release source.
pub fn default_source() -> String {
    allowed_sources()[0].to_string()
}

/// owner/repo, however it was written.
pub fn normalise_source(raw: &str) -> String {
    let mut text = raw.trim().to_string();

    if text
        .get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("github:"))
    {
        text = text[7..].trim().to_string();
    }

    // QString::section('@', 0, 0)
    text = text.split('@').next().unwrap_or("").trim().to_string();

    while text.ends_with('/') {
        text.pop();
    }

    text
}

/// Whether `raw` is one of the release sources this build allows.
pub fn is_allowed_source(raw: &str) -> bool {
    is_allowed_source_in(raw, &allowed_sources())
}

/// [`is_allowed_source`] against a given list.
pub fn is_allowed_source_in(raw: &str, allowed: &[&str]) -> bool {
    let wanted = normalise_source(raw);
    if wanted.is_empty() {
        return false;
    }

    allowed
        .iter()
        .any(|allowed| qtcompat::compare_case_insensitive(&wanted, allowed) == Ordering::Equal)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
/// A client version as a release tag gives it.
pub struct Version {
    /// Whether the text parsed.
    pub valid: bool,
    /// Major number.
    pub major: i32,
    /// Minor number.
    pub minor: i32,
    /// Revision number.
    pub revision: i32,
    /// Build number.
    pub build: i32,
    /// The text parsed.
    pub text: String,
}

fn to_int(text: &str) -> i32 {
    qtcompat::to_int(text).unwrap_or(0)
}

/// `ClientRelease::parse`.
pub fn parse(raw: &str) -> Version {
    let mut version = Version {
        text: raw.trim().to_string(),
        ..Version::default()
    };

    if version.text.is_empty() {
        return version;
    }

    // Anything that is not a digit becomes a separator. Deliberate difference:
    // Qt's QChar::isDigit also takes non-ASCII decimal digits, which its toInt
    // then reads as 0; here they are separators.
    let flattened: String = version
        .text
        .chars()
        .map(|c| if c.is_ascii_digit() { c } else { ' ' })
        .collect();
    let numbers: Vec<&str> = flattened.split(' ').filter(|s| !s.is_empty()).collect();
    if numbers.is_empty() {
        return version;
    }

    let build_only = numbers.len() == 1 && version.text.to_lowercase().contains("build");
    if build_only {
        version.valid = true;
        version.build = to_int(numbers[0]);
        return version;
    }

    version.valid = true;
    version.major = to_int(numbers[0]);
    if numbers.len() > 1 {
        version.minor = to_int(numbers[1]);
    }
    if numbers.len() > 2 {
        version.revision = to_int(numbers[2]);
    }
    if numbers.len() > 3 {
        version.build = to_int(numbers[3]);
    }

    version
}

/// Whether `candidate` is newer than `running`; false when either is invalid.
pub fn is_newer(candidate: &Version, running: &Version) -> bool {
    if !candidate.valid || !running.valid {
        return false;
    }
    if candidate.major != running.major {
        return candidate.major > running.major;
    }
    if candidate.minor != running.minor {
        return candidate.minor > running.minor;
    }
    if candidate.revision != running.revision {
        return candidate.revision > running.revision;
    }
    candidate.build > running.build
}

/// The version as the build list shows it; "unknown" when invalid.
pub fn describe(version: &Version) -> String {
    if !version.valid {
        return "unknown".to_string();
    }
    if version.major == 0 && version.minor == 0 && version.revision == 0 {
        return format!("build {}", version.build);
    }
    if version.build > 0 {
        format!(
            "{}.{}.{} build {}",
            version.major, version.minor, version.revision, version.build
        )
    } else {
        format!("{}.{}.{}", version.major, version.minor, version.revision)
    }
}

/// `ClientRelease::platformKey()`: compiled in, a property of the binary.
pub fn platform_key() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "macos-arm64"
        } else {
            "macos-x86_64"
        }
    } else {
        "linux"
    }
}

/// The one asset in a release that belongs on this platform.
pub fn asset_for(platform: &str, names: &[String]) -> String {
    for name in names {
        let lower = name.to_lowercase();

        if lower.contains("sha256") || lower.ends_with(".txt") || lower.ends_with(".asc") {
            continue;
        }
        if lower.contains("symbols") || lower.ends_with(".pdb") {
            continue;
        }
        if platform == "windows" && lower.contains("windows") && lower.ends_with(".zip") {
            return name.clone();
        }
        if platform == "linux" && lower.ends_with(".deb") {
            return name.clone();
        }
        if platform == "macos-arm64" && lower.contains("arm64") && lower.ends_with(".dmg") {
            return name.clone();
        }
        if platform == "macos-x86_64" && lower.contains("x86_64") && lower.ends_with(".dmg") {
            return name.clone();
        }
    }
    String::new()
}

fn is_hex_char_any_case(c: char) -> bool {
    c.is_ascii_digit() || matches!(c.to_ascii_lowercase(), 'a'..='f')
}

/// `QString::section(sep, -1)`: what follows the last separator.
fn last_section(text: &str, sep: char) -> &str {
    text.rsplit(sep).next().unwrap_or(text)
}

/// The SHA-256 a SHA256SUMS file gives for one asset, lower case; empty when
/// it gives none, or gives one that is malformed.
pub fn sha256_for(asset_name: &str, sums_file: &str) -> String {
    for line in sums_file.split('\n') {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        let split = match trimmed.find(' ') {
            Some(i) if i > 0 => i,
            _ => continue,
        };

        let hash = trimmed[..split].trim();
        let mut named = trimmed[split..].trim();
        if let Some(rest) = named.strip_prefix('*') {
            named = rest;
        }
        let named = last_section(last_section(named, '/'), '\\');

        if named != asset_name {
            continue;
        }

        // QString::length counts UTF-16 units; a 64-unit hash of hex digits is
        // 64 bytes, and anything non-ASCII fails the digit check below anyway.
        if hash.encode_utf16().count() != 64 {
            return String::new();
        }
        if !hash.chars().all(is_hex_char_any_case) {
            return String::new();
        }

        return hash.to_lowercase();
    }
    String::new()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// How a candidate build compares with the running one.
pub enum Direction {
    /// One of them is invalid.
    Unknown,
    /// The same build.
    Same,
    /// A newer build.
    Upgrade,
    /// An older build.
    Rollback,
}

/// How `candidate` compares with `running`.
pub fn direction_of(candidate: &Version, running: &Version) -> Direction {
    if !candidate.valid || !running.valid {
        return Direction::Unknown;
    }
    if is_newer(candidate, running) {
        return Direction::Upgrade;
    }
    if is_newer(running, candidate) {
        return Direction::Rollback;
    }
    Direction::Same
}

/// The build list label for `candidate`, marked newest, current or older.
pub fn choice_label(candidate: &Version, running: &Version, newest: bool) -> String {
    let mut label = describe(candidate);
    label += match direction_of(candidate, running) {
        Direction::Same => {
            if newest {
                "  (running now, newest)"
            } else {
                "  (running now)"
            }
        }
        Direction::Upgrade => {
            if newest {
                "  (newest)"
            } else {
                "  (newer)"
            }
        }
        Direction::Rollback => "  (older: roll back)",
        Direction::Unknown => "  (version not understood)",
    };
    label
}

/// The record kept beside a verified download.
pub fn record_file_name() -> &'static str {
    "downloaded.txt"
}

/// The marker an install leaves beside the build it backs up.
pub fn backup_marker_name() -> &'static str {
    "update-backup-of.txt"
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// What [`record_file_name`] says about a download.
pub struct DownloadRecord {
    /// Whether the record parsed.
    pub valid: bool,
    /// The release tag.
    pub tag: String,
    /// The package's file name.
    pub asset: String,
    /// The package's SHA-256, hex.
    pub sha256: String,
    /// The package's size in bytes.
    pub size: i64,
    /// When it was downloaded.
    pub when: String,
}

impl Default for DownloadRecord {
    fn default() -> Self {
        DownloadRecord {
            valid: false,
            tag: String::new(),
            asset: String::new(),
            sha256: String::new(),
            size: -1,
            when: String::new(),
        }
    }
}

/// Whether `name` is a bare file name (no path, not hidden).
pub fn is_plain_file_name(name: &str) -> bool {
    if name.is_empty() || name.starts_with('.') {
        return false;
    }
    !name
        .encode_utf16()
        .any(|c| c == '/' as u16 || c == '\\' as u16 || c == ':' as u16 || c < 32)
}

/// Whether `hash` is 64 hex digits.
pub fn is_sha256_hex(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

/// `ClientRelease::recordText`. Deliberate difference (PORTING.md): Qt's
/// chained `arg()` would substitute a `%4` or `%5` inside the tag, asset or
/// hash; here values are written as they are.
pub fn record_text(record: &DownloadRecord) -> String {
    format!(
        "tag={}\nasset={}\nsha256={}\nsize={}\nwhen={}\n",
        record.tag, record.asset, record.sha256, record.size, record.when
    )
}

/// Reads a download record; an unreadable one is not valid.
pub fn parse_record(text: &str) -> DownloadRecord {
    let mut record = DownloadRecord::default();

    for line in text.split('\n') {
        let trimmed = line.trim();
        let equals = match trimmed.find('=') {
            Some(i) if i > 0 => i,
            _ => continue,
        };
        let name = trimmed[..equals].trim();
        let value = trimmed[equals + 1..].trim();

        match name {
            "tag" => record.tag = value.to_string(),
            "asset" => record.asset = value.to_string(),
            "sha256" => record.sha256 = value.to_lowercase(),
            "size" => record.size = qtcompat::to_long_long(value).unwrap_or(-1),
            "when" => record.when = value.to_string(),
            _ => {}
        }
    }

    record.valid = parse(&record.tag).valid
        && is_plain_file_name(&record.asset)
        && is_sha256_hex(&record.sha256)
        && record.size > 0;

    record
}

/// The "What's new" part of a release's notes.
pub fn whats_new(notes: &str) -> String {
    let normalised = notes.replace("\r\n", "\n");
    let mut out: Vec<&str> = Vec::new();
    let mut inside = false;

    for line in normalised.split('\n') {
        if let Some(heading) = line.strip_prefix("## ") {
            if inside {
                break;
            }
            let heading = heading.trim().to_lowercase().replace('\u{2019}', "'");
            inside = heading.starts_with("what's new");
            continue;
        }
        if inside {
            out.push(line);
        }
    }

    out.join("\n").trim().to_string()
}

#[derive(Clone, Debug)]
/// One release's notes.
pub struct PublishedNotes {
    /// The release's version.
    pub version: Version,
    /// Its notes, Markdown.
    pub notes: String,
}

/// The notes of every release after `running` up to `chosen`, newest first; empty unless `chosen` is newer.
pub fn whats_new_since(releases: &[PublishedNotes], chosen: &Version, running: &Version) -> String {
    if !is_newer(chosen, running) {
        return String::new();
    }

    let mut wanted: Vec<&PublishedNotes> = releases
        .iter()
        .filter(|r| is_newer(&r.version, running) && !is_newer(&r.version, chosen))
        .collect();

    // std::sort with isNewer as "less than": newest first. Equal versions keep
    // no particular order in Qt either; a stable sort is one valid outcome.
    wanted.sort_by(|a, b| {
        if is_newer(&a.version, &b.version) {
            Ordering::Less
        } else if is_newer(&b.version, &a.version) {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    });

    let parts: Vec<String> = wanted
        .iter()
        .filter_map(|release| {
            let text = whats_new(&release.notes);
            (!text.is_empty()).then(|| format!("## {}\n\n{}", describe(&release.version), text))
        })
        .collect();

    parts.join("\n\n")
}
