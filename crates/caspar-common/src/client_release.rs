//! `Common/ClientRelease.h`: which build is this, which build is published,
//! and is that one newer.
//!
//! The arithmetic half of the updater, kept away from the network: parse a
//! version out of whatever a release tag is called, compare two numerically
//! (so 2.3.10 is not older than 2.3.9), and choose the one asset in a release
//! that belongs on this machine. The build number is the part that matters:
//! upstream's semantic version barely moves while this fork counts builds.

use qtcompat::qchar::is_digit;
use qtcompat::string::{
    contains_case_insensitive as contains_ci, len_utf16 as utf16_len, section_first, section_last,
    starts_with_case_insensitive as starts_with_ci,
};

/// `ClientRelease::allowedSources`: where builds may be fetched from, and
/// nowhere else.
///
/// A build is a program that runs with the operator's privileges, so its
/// source is a code-execution channel; the checksum proves the bytes arrived
/// intact, not who built them. Provenance comes from this list being fixed.
///
/// Fixed when the client is compiled, never at run time: the
/// `CASPAR_UPDATE_SOURCE` environment variable, read by the compiler, names
/// the repositories (comma-separated, the first is the one preferred). Unset,
/// it is [`KNOWN_SOURCES`]: the C++ client's releases repository, where the
/// Rust releases are published too, and nothing else. Every listed repository
/// is asked at each check.
pub fn allowed_sources() -> Vec<&'static str> {
    sources_from(BUILT_IN_SOURCES)
}

/// Where the C++ client fetches builds from.
pub const ORIGINAL_SOURCE: &str = "inkvolcano/casparcg-builds";

/// Where releases are published, for both clients: what a build compiled
/// without `CASPAR_UPDATE_SOURCE` asks. The Rust client's own repository is
/// deliberately not on it: whoever can push a tag there would otherwise reach
/// every venue (docs/security.md).
pub const KNOWN_SOURCES: &str = ORIGINAL_SOURCE;

/// The `CASPAR_UPDATE_SOURCE` this build was compiled with.
pub const BUILT_IN_SOURCES: &str = match option_env!("CASPAR_UPDATE_SOURCE") {
    Some(sources) => sources,
    None => KNOWN_SOURCES,
};

/// A `CASPAR_UPDATE_SOURCE` value as a list: comma-separated, blanks and
/// repeats (compared without case, as GitHub does) dropped; nothing usable
/// reads as [`ORIGINAL_SOURCE`].
pub fn sources_from(spec: &str) -> Vec<&str> {
    let mut listed: Vec<&str> = Vec::new();
    for source in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if !listed.iter().any(|seen| {
            qtcompat::compare_case_insensitive(seen, source) == std::cmp::Ordering::Equal
        }) {
            listed.push(source);
        }
    }
    if listed.is_empty() {
        vec![ORIGINAL_SOURCE]
    } else {
        listed
    }
}

/// The release source used when none is set: the first allowed one.
pub fn default_source() -> &'static str {
    allowed_sources()[0]
}

/// `ClientRelease::normaliseSource`: owner/repo however it was written, with
/// or without `github:`, a branch, or a trailing slash.
pub fn normalise_source(raw: &str) -> String {
    let mut text = raw.trim();
    if starts_with_ci(text, "github:") {
        // QString::mid(7): seven characters, whatever case they were in.
        let cut = text.char_indices().nth(7).map_or(text.len(), |(i, _)| i);
        text = text[cut..].trim();
    }
    // A branch means nothing to a release.
    let mut text = section_first(text, '@').trim();
    while let Some(stripped) = text.strip_suffix('/') {
        text = stripped;
    }
    text.to_string()
}

/// `ClientRelease::isAllowedSource`, compared without case as GitHub does.
pub fn is_allowed_source(raw: &str) -> bool {
    is_allowed_source_in(raw, &allowed_sources())
}

/// [`is_allowed_source`] against a given list, such as `[ORIGINAL_SOURCE]`
/// for checks that must hold whatever this build was compiled with.
pub fn is_allowed_source_in(raw: &str, allowed: &[&str]) -> bool {
    let wanted = normalise_source(raw);
    if wanted.is_empty() {
        return false;
    }
    allowed.iter().any(|allowed| {
        qtcompat::compare_case_insensitive(&wanted, allowed) == std::cmp::Ordering::Equal
    })
}

/// `ClientRelease::Version`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Version {
    /// Whether the text parsed as a version.
    pub valid: bool,
    /// Major version number.
    pub major: i32,
    /// Minor version number.
    pub minor: i32,
    /// Revision number.
    pub revision: i32,
    /// This fork's own counter; 0 when a tag carries none.
    pub build: i32,
    /// What it was parsed from, trimmed, for showing back.
    pub text: String,
}

/// `QString::toInt()` of a run of digits: 0 when it does not fit or is not
/// ASCII.
fn to_int_or_zero(digits: &str) -> i32 {
    qtcompat::to_int(digits).unwrap_or(0)
}

/// `ClientRelease::parse`: every shape a release tag has taken.
///
/// `v2.3.1`, `2.3.1`, `v2.3.1-206`, `v2.3.1-build206`, `build-206`,
/// `2.3.1 build 206`. Anything else is invalid rather than guessed at.
pub fn parse(raw: &str) -> Version {
    let mut version = Version {
        text: raw.trim().to_string(),
        ..Version::default()
    };
    if version.text.is_empty() {
        return version;
    }

    // Anything that is not a digit is a separator.
    let flattened: String = version
        .text
        .chars()
        .map(|c| if is_digit(c) { c } else { ' ' })
        .collect();
    let numbers: Vec<&str> = flattened.split(' ').filter(|s| !s.is_empty()).collect();
    if numbers.is_empty() {
        return version;
    }

    // "build-206": one number, and it is the build, not a major version.
    if numbers.len() == 1 && contains_ci(&version.text, "build") {
        version.valid = true;
        version.build = to_int_or_zero(numbers[0]);
        return version;
    }

    version.valid = true;
    version.major = to_int_or_zero(numbers[0]);
    if let Some(n) = numbers.get(1) {
        version.minor = to_int_or_zero(n);
    }
    if let Some(n) = numbers.get(2) {
        version.revision = to_int_or_zero(n);
    }
    if let Some(n) = numbers.get(3) {
        version.build = to_int_or_zero(n);
    }
    version
}

/// `ClientRelease::isNewer`: numerically, component by component. An
/// unparsable tag is never newer, and nothing is newer than an unknown
/// running version.
pub fn is_newer(candidate: &Version, running: &Version) -> bool {
    if !candidate.valid || !running.valid {
        return false;
    }
    (
        candidate.major,
        candidate.minor,
        candidate.revision,
        candidate.build,
    ) > (
        running.major,
        running.minor,
        running.revision,
        running.build,
    )
}

/// `ClientRelease::describe`: `2.3.1 build 206`, `2.3.1`, `build 206` or
/// `unknown`.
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

/// `ClientRelease::platformKey`: what this binary runs on, in the words the
/// release assets use. Compiled in, not detected.
pub fn platform_key() -> &'static str {
    if cfg!(target_os = "windows") {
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

/// `ClientRelease::assetFor`: the one asset in a release that belongs on this
/// platform, or `None`. Checksums, signatures and debug symbols are never
/// candidates.
pub fn asset_for<'a, S: AsRef<str>>(platform: &str, names: &'a [S]) -> Option<&'a str> {
    names.iter().map(AsRef::as_ref).find(|name| {
        let lower = name.to_lowercase();
        if lower.contains("sha256") || lower.ends_with(".txt") || lower.ends_with(".asc") {
            return false;
        }
        if lower.contains("symbols") || lower.ends_with(".pdb") {
            return false;
        }
        match platform {
            "windows" => lower.contains("windows") && lower.ends_with(".zip"),
            "linux" => lower.ends_with(".deb"),
            "macos-arm64" => lower.contains("arm64") && lower.ends_with(".dmg"),
            "macos-x86_64" => lower.contains("x86_64") && lower.ends_with(".dmg"),
            _ => false,
        }
    })
}

/// `QChar::toLower()` for one character, as a `char` (the first if it would
/// lower to several).
fn char_lower(c: char) -> char {
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

/// `ClientRelease::sha256For`: the hash a SHA256SUMS file gives for an
/// asset, lower case, or `None` when it names no such file or the hash is
/// malformed.
pub fn sha256_for(asset_name: &str, sums_file: &str) -> Option<String> {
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
        let named = section_last(section_last(named, '/'), '\\');
        if named != asset_name {
            continue;
        }
        if utf16_len(hash) != 64 {
            return None;
        }
        if !hash
            .chars()
            .all(|c| is_digit(c) || ('a'..='f').contains(&char_lower(c)))
        {
            return None;
        }
        return Some(hash.to_lowercase());
    }
    None
}

/// `ClientRelease::Direction`: which way installing a build moves this
/// machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// One of the versions did not parse, so the direction is not known.
    Unknown,
    /// The candidate is the version already running.
    Same,
    /// The candidate is newer.
    Upgrade,
    /// The candidate is older.
    Rollback,
}

/// `ClientRelease::directionOf`: which way installing `candidate` over `running` moves.
pub fn direction_of(candidate: &Version, running: &Version) -> Direction {
    if !candidate.valid || !running.valid {
        Direction::Unknown
    } else if is_newer(candidate, running) {
        Direction::Upgrade
    } else if is_newer(running, candidate) {
        Direction::Rollback
    } else {
        Direction::Same
    }
}

/// `ClientRelease::choiceLabel`: how a build reads in the list the operator
/// chooses from.
pub fn choice_label(candidate: &Version, running: &Version, newest: bool) -> String {
    let suffix = match direction_of(candidate, running) {
        Direction::Same if newest => "  (running now, newest)",
        Direction::Same => "  (running now)",
        Direction::Upgrade if newest => "  (newest)",
        Direction::Upgrade => "  (newer)",
        Direction::Rollback => "  (older: roll back)",
        Direction::Unknown => "  (version not understood)",
    };
    describe(candidate) + suffix
}

/// Written beside a package once it has matched its checksum.
pub fn record_file_name() -> &'static str {
    "downloaded.txt"
}

/// What an install writes into the kept build, naming it.
pub fn backup_marker_name() -> &'static str {
    "update-backup-of.txt"
}

/// `ClientRelease::DownloadRecord`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadRecord {
    /// Whether a record was read.
    pub valid: bool,
    /// Release tag the build came from.
    pub tag: String,
    /// File name of the downloaded asset.
    pub asset: String,
    /// SHA-256 of the download, as hex.
    pub sha256: String,
    /// Size.
    pub size: i64,
    /// When it was downloaded, as text.
    pub when: String,
}

impl Default for DownloadRecord {
    fn default() -> Self {
        Self {
            valid: false,
            tag: String::new(),
            asset: String::new(),
            sha256: String::new(),
            size: -1,
            when: String::new(),
        }
    }
}

/// `ClientRelease::isPlainFileName`: a file name and nothing else, so an
/// edited record cannot name a file outside the updates folder.
pub fn is_plain_file_name(name: &str) -> bool {
    if name.is_empty() || name.starts_with('.') {
        return false;
    }
    !name
        .chars()
        .any(|c| c == '/' || c == '\\' || c == ':' || (c as u32) < 32)
}

/// `ClientRelease::isSha256Hex`: 64 lower-case hex digits (any Unicode decimal
/// digit passes the digit test, as `QChar::isDigit` does).
pub fn is_sha256_hex(hash: &str) -> bool {
    utf16_len(hash) == 64
        && hash
            .chars()
            .all(|c| is_digit(c) || ('a'..='f').contains(&c))
}

/// `ClientRelease::recordText`: plain `name=value` lines.
///
/// The original substitutes the first three fields together and then the
/// size and time with two more chained `arg` calls, so a `%1`..`%5` inside a
/// tag, asset name or hash would itself be replaced. The port writes each
/// field as it is (see *Deliberate differences* in PORTING.md).
pub fn record_text(record: &DownloadRecord) -> String {
    format!(
        "tag={}\nasset={}\nsha256={}\nsize={}\nwhen={}\n",
        record.tag, record.asset, record.sha256, record.size, record.when
    )
}

/// `ClientRelease::parseRecord`: valid only when every part is present and
/// well formed.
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

/// `ClientRelease::whatsNew`: the text under a `## What's new` heading of a
/// release's notes, up to the next heading of that level; empty when there
/// is none.
pub fn whats_new(notes: &str) -> String {
    let notes = notes.replace("\r\n", "\n");
    let mut out: Vec<&str> = Vec::new();
    let mut inside = false;
    for line in notes.split('\n') {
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

/// `ClientRelease::PublishedNotes`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedNotes {
    /// Version.
    pub version: Version,
    /// Notes.
    pub notes: String,
}

/// `ClientRelease::whatsNewSince`: for a build newer than the one running,
/// the What's new of every published build after the running one up to and
/// including the chosen one, newest first, each under its own heading. Empty
/// for a rollback or when none of them has one.
pub fn whats_new_since(releases: &[PublishedNotes], chosen: &Version, running: &Version) -> String {
    if !is_newer(chosen, running) {
        return String::new();
    }
    let mut wanted: Vec<&PublishedNotes> = releases
        .iter()
        .filter(|r| is_newer(&r.version, running) && !is_newer(&r.version, chosen))
        .collect();
    // Newest first. Equal versions keep their order (the original's std::sort
    // left that unspecified).
    wanted.sort_by(|a, b| {
        if is_newer(&a.version, &b.version) {
            std::cmp::Ordering::Less
        } else if is_newer(&b.version, &a.version) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    wanted
        .into_iter()
        .filter_map(|r| {
            let text = whats_new(&r.notes);
            (!text.is_empty()).then(|| format!("## {}\n\n{}", describe(&r.version), text))
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-clientrelease.cpp`.

    use super::*;

    #[test]
    fn every_shape_a_tag_has_taken_parses() {
        let upstream = parse("v2.3.1");
        assert!(upstream.valid, "upstream's own shape parses");
        assert_eq!(upstream.major, 2, "major");
        assert_eq!(upstream.minor, 3, "minor");
        assert_eq!(upstream.revision, 1, "revision");
        assert_eq!(
            upstream.build, 0,
            "and no build, because an upstream tag carries none"
        );
        let bare = parse("2.3.1");
        assert!(bare.valid && bare.revision == 1, "the same without the v");
        assert_eq!(
            parse("v2.3.1-206").build,
            206,
            "a fork tag carries the build"
        );
        assert_eq!(parse("v2.3.1-build206").build, 206, "spelled out, too");
        let title_bar = parse("2.3.1 build 206");
        assert_eq!(title_bar.build, 206, "and the form the window title uses");
        assert_eq!(
            title_bar.major, 2,
            "without the build being read as the major version"
        );
    }

    #[test]
    fn a_build_only_tag_is_a_build_not_a_major_version() {
        let build_only = parse("build-206");
        assert!(build_only.valid, "a build-only tag parses");
        assert_eq!(build_only.build, 206, "as a build");
        assert_eq!(build_only.major, 0, "and not as a major version");
        let running = parse("2.3.1 build 206");
        assert!(
            !is_newer(&build_only, &running),
            "so it does not read as newer than the build it names"
        );
    }

    #[test]
    fn an_unreadable_tag_is_never_newer() {
        let nonsense = parse("nightly");
        assert!(
            !nonsense.valid,
            "a tag with no numbers in it is not a version"
        );
        let running = parse("2.3.1 build 206");
        assert!(!is_newer(&nonsense, &running), "and is never newer");
        assert!(!is_newer(&parse(""), &running), "nor is an empty tag");
        assert!(!is_newer(&parse("   "), &running), "nor a blank one");
        assert!(
            !is_newer(&parse("v9.9.9"), &parse("")),
            "an unknown running version is never behind"
        );
    }

    #[test]
    fn the_comparison_is_numeric_not_alphabetical() {
        let (nine, ten) = (parse("2.3.9"), parse("2.3.10"));
        assert!(is_newer(&ten, &nine), "2.3.10 is newer than 2.3.9");
        assert!(!is_newer(&nine, &ten), "and 2.3.9 is not newer than 2.3.10");
        let (b99, b100) = (parse("2.3.1 build 99"), parse("2.3.1 build 100"));
        assert!(is_newer(&b100, &b99), "build 100 is newer than build 99");
        assert!(!is_newer(&b99, &b100), "and not the other way about");
    }

    #[test]
    fn the_build_decides_when_nothing_else_moved() {
        let running = parse("2.3.1 build 206");
        let published = parse("v2.3.1-210");
        assert!(
            is_newer(&published, &running),
            "a newer build alone is newer"
        );
        assert!(!is_newer(&running, &published), "and the older one is not");
        assert!(
            !is_newer(&running, &running),
            "and a build is not newer than itself"
        );
        assert!(
            !is_newer(&parse("v2.3.1"), &running),
            "an upstream tag of the same version is not an update"
        );
        assert!(
            is_newer(&parse("v2.4.0"), &running),
            "a newer upstream version is"
        );
    }

    #[test]
    fn each_platform_gets_its_own_package() {
        let assets = [
            "casparcg-client-v2.3.1-macos-arm64.dmg",
            "casparcg-client-v2.3.1-macos-x86_64.dmg",
            "casparcg-client-v2.3.1-ubuntu22.deb",
            "casparcg-client-v2.3.1-windows.zip",
            "SHA256SUMS.txt",
        ];
        assert_eq!(
            asset_for("windows", &assets),
            Some("casparcg-client-v2.3.1-windows.zip"),
            "Windows takes the zip"
        );
        assert_eq!(
            asset_for("linux", &assets),
            Some("casparcg-client-v2.3.1-ubuntu22.deb"),
            "Linux takes the deb"
        );
        assert_eq!(
            asset_for("macos-arm64", &assets),
            Some("casparcg-client-v2.3.1-macos-arm64.dmg"),
            "an arm Mac takes the arm build"
        );
        assert_eq!(
            asset_for("macos-x86_64", &assets),
            Some("casparcg-client-v2.3.1-macos-x86_64.dmg"),
            "and an intel Mac the intel one"
        );

        let with_symbols = [
            "casparcg-client-v2.3.1-294-symbols.zip",
            "casparcg-client-v2.3.1-294-windows.zip",
            "SHA256SUMS.txt",
        ];
        assert_eq!(
            asset_for("windows", &with_symbols),
            Some("casparcg-client-v2.3.1-294-windows.zip"),
            "the symbols are never taken for the client"
        );
        assert!(
            !"casparcg-client-v2.3.1-294-symbols.zip".contains("windows"),
            "and their name has no \"windows\", which builds up to 293 match on"
        );
        assert_eq!(
            asset_for("macos-arm64", &["casparcg-client-v2.3.1-macos-x86_64.dmg"]),
            None,
            "an arm Mac is given nothing rather than the intel build"
        );
        assert_eq!(
            asset_for("windows", &["SHA256SUMS.txt"]),
            None,
            "the sums file is never chosen as a package"
        );
        assert_eq!(
            asset_for::<&str>("windows", &[]),
            None,
            "a release with no assets offers nothing"
        );
    }

    #[test]
    fn the_macos_and_linux_symbols_are_never_the_client() {
        // packaging/symbols.sh (docs/crash-reports.md).
        let assets = [
            "casparcg-client-v2.3.1-322-linux-x86_64-symbols.tar.xz",
            "casparcg-client-v2.3.1-322-macos-arm64-symbols.tar.xz",
            "casparcg-client-v2.3.1-322-macos-x86_64-symbols.tar.xz",
            "casparcg-client-v2.3.1-322-symbols.zip",
        ];
        for platform in ["windows", "linux", "macos-arm64", "macos-x86_64"] {
            assert_eq!(asset_for(platform, &assets), None, "{platform}");
        }
        let mut with_packages = assets.to_vec();
        with_packages.push("casparcg-client-v2.3.1-322-linux-amd64.deb");
        with_packages.push("casparcg-client-v2.3.1-322-macos-arm64.dmg");
        assert_eq!(
            asset_for("linux", &with_packages),
            Some("casparcg-client-v2.3.1-322-linux-amd64.deb")
        );
        assert_eq!(
            asset_for("macos-arm64", &with_packages),
            Some("casparcg-client-v2.3.1-322-macos-arm64.dmg")
        );
    }

    #[test]
    fn nothing_else_in_a_release_is_mistaken_for_the_client() {
        let assets = [
            "casparcg-client-v2.3.1-211-windows.zip",
            "SHA256SUMS.txt",
            "install-update.cmd",
            "server-php.zip",
        ];
        assert_eq!(
            asset_for("windows", &assets),
            Some("casparcg-client-v2.3.1-211-windows.zip"),
            "the client build is still the one chosen"
        );
        assert_eq!(
            asset_for("windows", &["server-php.zip"]),
            None,
            "the PHP archive is never chosen, even though it is also a zip"
        );
        assert_eq!(
            asset_for("windows", &["install-update.cmd"]),
            None,
            "and neither is the standalone updater"
        );
        assert_eq!(
            asset_for("macos-arm64", &assets),
            None,
            "a platform with no build in the release is offered nothing at all"
        );
        assert_eq!(
            asset_for("linux", &assets),
            None,
            "and so is one with no package of its own"
        );
    }

    #[test]
    fn the_checksum_is_read_for_the_right_file() {
        let sums = "# generated by the release workflow\n\
            aaaa111122223333444455556666777788889999aaaabbbbccccddddeeeeffff  casparcg-client-v2.3.1-macos-arm64.dmg\n\
            1111222233334444555566667777888899990000aaaabbbbccccddddeeeeffff  casparcg-client-v2.3.1-windows.zip\n";
        assert_eq!(
            sha256_for("casparcg-client-v2.3.1-windows.zip", sums).as_deref(),
            Some("1111222233334444555566667777888899990000aaaabbbbccccddddeeeeffff"),
            "the hash for the asset being downloaded"
        );
        assert_eq!(
            sha256_for("casparcg-client-v2.3.1-linux.deb", sums),
            None,
            "and nothing for an asset the file does not mention"
        );
    }

    #[test]
    fn a_malformed_sums_file_verifies_nothing() {
        assert_eq!(
            sha256_for("app.zip", "deadbeef  app.zip"),
            None,
            "a hash that is too short is not a hash"
        );
        assert_eq!(
            sha256_for("app.zip", &format!("{}  app.zip", "z".repeat(64))),
            None,
            "nor is one that is the right length but not hexadecimal"
        );
        assert_eq!(
            sha256_for("app.zip", ""),
            None,
            "an empty file has no hashes"
        );
        assert_eq!(
            sha256_for("app.zip", "app.zip"),
            None,
            "and a line with no hash on it is not one"
        );
    }

    #[test]
    fn the_sums_file_is_read_the_way_coreutils_writes_it() {
        let hash = "1".repeat(64);
        assert_eq!(
            sha256_for("app.zip", &format!("{hash} *app.zip")),
            Some(hash.clone()),
            "the star of binary mode is not part of the name"
        );
        assert_eq!(
            sha256_for("app.zip", &format!("{hash}  ./dist/app.zip")),
            Some(hash.clone()),
            "a leading path is ignored"
        );
        assert_eq!(
            sha256_for("app.zip", &format!("{hash}  dist\\app.zip")),
            Some(hash.clone()),
            "including a Windows one"
        );
        assert_eq!(
            sha256_for("app.zip", &format!("{}  app.zip", "A".repeat(64))),
            Some("a".repeat(64)),
            "a hash is returned lower case"
        );
    }

    #[test]
    fn a_version_can_be_shown_back() {
        assert_eq!(
            describe(&parse("v2.3.1-206")),
            "2.3.1 build 206",
            "a full version reads as the title bar does"
        );
        assert_eq!(
            describe(&parse("v2.3.1")),
            "2.3.1",
            "one with no build does not invent one"
        );
        assert_eq!(
            describe(&parse("build-206")),
            "build 206",
            "and a build-only release says so"
        );
        assert_eq!(
            describe(&parse("nightly")),
            "unknown",
            "something unreadable says so rather than showing zeroes"
        );
    }

    const ORIGINAL: &[&str] = &[ORIGINAL_SOURCE];

    #[test]
    fn the_source_list_is_read_from_the_build() {
        assert_eq!(
            sources_from(""),
            vec![ORIGINAL_SOURCE],
            "unset is the original"
        );
        assert_eq!(
            sources_from(" , "),
            vec![ORIGINAL_SOURCE],
            "and so is blank"
        );
        assert_eq!(
            sources_from("inkvolcano/caspar-client-rust"),
            vec!["inkvolcano/caspar-client-rust"]
        );
        assert_eq!(
            sources_from(" inkvolcano/caspar-client-rust , inkvolcano/casparcg-builds "),
            vec![
                "inkvolcano/caspar-client-rust",
                "inkvolcano/casparcg-builds"
            ],
            "a list, first one preferred"
        );
        assert_eq!(
            sources_from("inkvolcano/caspar-client-rust,InkVolcano/Caspar-Client-Rust, inkvolcano/casparcg-builds"),
            vec![
                "inkvolcano/caspar-client-rust",
                "inkvolcano/casparcg-builds"
            ],
            "a repeat is asked once"
        );
        assert_eq!(
            sources_from(KNOWN_SOURCES),
            vec![ORIGINAL_SOURCE],
            "unset, a build asks only where releases are published"
        );
        assert!(
            !is_allowed_source_in(
                "inkvolcano/caspar-client-rust",
                &sources_from(KNOWN_SOURCES)
            ),
            "the source repository is not an update source"
        );
        assert_eq!(allowed_sources(), sources_from(BUILT_IN_SOURCES));
        let rust = ["inkvolcano/caspar-client-rust"];
        assert!(is_allowed_source_in(
            "github:InkVolcano/Caspar-Client-Rust@main",
            &rust
        ));
        assert!(!is_allowed_source_in("inkvolcano/casparcg-builds", &rust));
    }

    #[test]
    fn builds_come_from_one_known_place() {
        assert!(
            !allowed_sources().is_empty(),
            "there is somewhere to fetch from"
        );
        assert!(
            is_allowed_source(default_source()),
            "and the default is itself allowed, or nothing could ever be fetched"
        );
        assert!(
            is_allowed_source_in("inkvolcano/casparcg-builds", ORIGINAL),
            "the builds repository is allowed"
        );
        assert!(
            !is_allowed_source_in("attacker/casparcg-builds", ORIGINAL),
            "the same repository name under another owner is not"
        );
        assert!(
            !is_allowed_source_in("inkvolcano/casparcg-client", ORIGINAL),
            "nor is another repository of the same owner"
        );
        assert!(!is_allowed_source_in("", ORIGINAL), "nor is nothing at all");
        assert!(!is_allowed_source_in("   ", ORIGINAL), "nor blank space");
        assert!(
            !is_allowed_source_in("inkvolcano/casparcg-builds-evil", ORIGINAL),
            "and neither does a name that merely starts the same way"
        );
        assert!(
            !is_allowed_source_in("evil.com/inkvolcano/casparcg-builds", ORIGINAL),
            "nor one with the allowed name buried inside it"
        );
    }

    #[test]
    fn a_source_is_read_however_it_was_written() {
        assert_eq!(
            normalise_source("github:inkvolcano/casparcg-builds"),
            "inkvolcano/casparcg-builds",
            "the github: prefix is stripped"
        );
        assert_eq!(
            normalise_source("  inkvolcano/casparcg-builds  "),
            "inkvolcano/casparcg-builds",
            "and surrounding space"
        );
        assert_eq!(
            normalise_source("github:inkvolcano/casparcg-builds@main"),
            "inkvolcano/casparcg-builds",
            "a branch means nothing to a release"
        );
        assert_eq!(
            normalise_source("inkvolcano/casparcg-builds/"),
            "inkvolcano/casparcg-builds",
            "and a trailing slash is not part of the name"
        );
        assert!(
            is_allowed_source_in("InkVolcano/CasparCG-Builds", ORIGINAL),
            "capitalisation does not decide whether a source is allowed"
        );
        assert!(
            is_allowed_source_in("github:inkvolcano/casparcg-builds@main", ORIGINAL),
            "and a fully written one is still allowed"
        );
    }

    #[test]
    fn this_build_knows_what_it_is() {
        let platform = platform_key();
        assert!(
            ["windows", "linux", "macos-arm64", "macos-x86_64"].contains(&platform),
            "the compiled platform key \"{platform}\" is one the assets use"
        );
    }

    #[test]
    fn every_published_build_is_a_choice() {
        let running = parse("2.3.1 build 235");
        assert_eq!(
            direction_of(&parse("v2.3.1-236"), &running),
            Direction::Upgrade,
            "a later build is an upgrade"
        );
        assert_eq!(
            direction_of(&parse("v2.3.1-233"), &running),
            Direction::Rollback,
            "an earlier build is a rollback"
        );
        assert_eq!(
            direction_of(&parse("v2.3.1-235"), &running),
            Direction::Same,
            "the running build is neither"
        );
        assert_eq!(
            direction_of(&parse("v2.3.1-99"), &running),
            Direction::Rollback,
            "build 99 is older than 235, numerically"
        );
        assert_eq!(
            direction_of(&parse("nightly"), &running),
            Direction::Unknown,
            "a tag nobody can read is neither, and so never offered"
        );
        assert!(
            choice_label(&parse("v2.3.1-236"), &running, true).contains("newest"),
            "the newest build says so in the list"
        );
        assert!(
            choice_label(&parse("v2.3.1-233"), &running, false).contains("roll back"),
            "an older build says what choosing it does"
        );
        assert!(
            choice_label(&parse("v2.3.1-235"), &running, false).contains("running now"),
            "and the running build is marked"
        );
    }

    #[test]
    fn a_verified_download_is_remembered() {
        let record = DownloadRecord {
            valid: false,
            tag: "v2.3.1-236".into(),
            asset: "casparcg-client-v2.3.1-236-windows.zip".into(),
            sha256: "a".repeat(64),
            size: 106_000_000,
            when: "2026-09-15 14:02".into(),
        };
        let back = parse_record(&record_text(&record));
        assert!(back.valid, "a record reads back as valid");
        assert!(
            back.tag == record.tag
                && back.asset == record.asset
                && back.sha256 == record.sha256
                && back.size == record.size
                && back.when == record.when,
            "with every field as written"
        );
        assert!(
            parse_record(&record_text(&record).replace('\n', "\r\n")).valid,
            "and survives Windows line endings"
        );

        let bad = |change: &dyn Fn(&mut DownloadRecord)| {
            let mut r = record.clone();
            change(&mut r);
            parse_record(&record_text(&r)).valid
        };
        assert!(
            !bad(&|r| r.asset = "..\\..\\casparcg-client.exe".into()),
            "a record naming a file outside the updates folder is no record"
        );
        assert!(
            !bad(&|r| r.asset = "C:casparcg.zip".into()),
            "nor one with a drive in it"
        );
        assert!(
            !bad(&|r| r.sha256 = "abc".into()),
            "nor one with a short hash"
        );
        assert!(!bad(&|r| r.size = 0), "nor one with no size");
        assert!(
            !bad(&|r| r.tag = "nightly".into()),
            "nor one whose build is unreadable"
        );
        assert!(
            !parse_record("tag=v2.3.1-236\n").valid,
            "and half a record is none"
        );
        assert_eq!(
            parse_record(&format!(
                "tag=v2.3.1-236\nasset=a.zip\nsha256={}\nsize=5\n",
                "A".repeat(64)
            ))
            .sha256,
            "a".repeat(64),
            "a hash is read in lower case"
        );
        assert!(
            is_plain_file_name("casparcg-client-v2.3.1-236-windows.zip"),
            "a package name is a plain name"
        );
        assert!(!is_plain_file_name(".hidden"), "a dot file is not");
        assert!(!is_plain_file_name("sub/file.zip"), "nor a path");
    }

    // difference: common/n-inside-fields-not-re-substituted
    #[test]
    fn a_percent_in_a_field_is_written_as_it_is() {
        // Deliberate difference: Qt's chained arg() would put the size here.
        let record = DownloadRecord {
            tag: "v2.3.1-%1".into(),
            size: 5,
            ..DownloadRecord::default()
        };
        assert!(record_text(&record).starts_with("tag=v2.3.1-%1\n"));
    }

    #[test]
    fn whats_new() {
        let published285 = "## What's new since build 284\n\n### Reference Pictures\n\n- Every hover is the same size.\n\n\
            ## Installing\n\nBuild 285 of the client, 2.3.1.";
        assert_eq!(
            super::whats_new(published285),
            "### Reference Pictures\n\n- Every hover is the same size.",
            "What's new is the text under its heading, and stops at the next heading"
        );
        assert!(
            super::whats_new("Build 282 of the client, 2.3.1.\n\nVerified against SHA256SUMS.txt")
                .is_empty(),
            "a release published before notes were written has none"
        );
        assert!(
            super::whats_new("## What\u{2019}s New\r\n\r\n- curly quote, Windows lines\r\n")
                .contains("curly quote"),
            "a typographic apostrophe and Windows line endings are read too"
        );

        let notes = |tag: &str, text: &str| PublishedNotes {
            version: parse(tag),
            notes: text.into(),
        };
        let releases = [
            notes("v2.3.1-285", published285),
            notes(
                "v2.3.1-284",
                "## What's new since build 282\n\n### Pictures on items\n\n## Installing\n\nx",
            ),
            notes("v2.3.1-282", "Build 282 of the client."),
            notes(
                "v2.3.1-266",
                "## What's new since build 260\n\n### Server menu\n",
            ),
        ];
        let from_old = whats_new_since(&releases, &parse("v2.3.1-285"), &parse("2.3.1 build 266"));
        assert!(
            from_old.contains("Reference Pictures") && from_old.contains("Pictures on items"),
            "an operator two builds behind sees both builds' What's new"
        );
        assert!(from_old.find("285") < from_old.find("284"), "newest first");
        assert!(
            !from_old.contains("Server menu"),
            "but not what the running build already has"
        );
        let one_step = whats_new_since(&releases, &parse("v2.3.1-284"), &parse("2.3.1 build 282"));
        assert!(
            one_step.contains("Pictures on items") && !one_step.contains("Reference Pictures"),
            "choosing an older newer build stops at that build"
        );
        assert!(
            whats_new_since(&releases, &parse("v2.3.1-282"), &parse("2.3.1 build 285")).is_empty(),
            "rolling back shows no What's new"
        );
        assert!(
            whats_new_since(&releases, &parse("v2.3.1-282"), &parse("2.3.1 build 266")).is_empty(),
            "nor does a build whose releases carry none"
        );
    }
}

#[cfg(test)]
mod mutants_tests {
    //! Added by mutation testing (item 364). The parsing rules themselves are
    //! checked against the C++ ClientRelease in tests/oracle_batch_c.rs.
    use super::*;

    #[test]
    fn only_compiled_in_sources_are_allowed() {
        for source in allowed_sources() {
            assert!(is_allowed_source(source));
            assert!(is_allowed_source(&source.to_uppercase()));
        }
        assert!(!is_allowed_source("someone/else"));
        assert!(!is_allowed_source(""));
        assert!(!is_allowed_source("inkvolcano/casparcg-builds-evil"));
    }

    #[test]
    fn file_names_the_scripts_and_the_c_plus_plus_client_share() {
        assert_eq!(record_file_name(), "downloaded.txt");
        assert_eq!(backup_marker_name(), "update-backup-of.txt");
    }
}
