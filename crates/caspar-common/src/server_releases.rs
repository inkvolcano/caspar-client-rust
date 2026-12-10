//! `Common/ServerReleases.h`: CasparCG Server builds the client can download
//! and install, from the two places CasparCG publishes them.
//!
//! - GitHub releases of CasparCG/server: stable releases and pre-releases,
//!   each with a Windows zip and the SHA-256 GitHub publishes for it;
//! - `https://casparcg.com/builds/CasparCG%20Server/<branch>/`: the nightly
//!   builds of every branch, a plain directory listing of
//!   `casparcg-server-<commit>-windows.zip`, with no checksum.
//!
//! A new version goes in a new folder beside the current one, and the current
//! `casparcg.config` is kept, with a dated backup written first.

use crate::layout_preset::simplified;
use crate::log_retention::parse_yyyy_mm_dd;
use chrono::{NaiveDate, NaiveDateTime};
use regex::Regex;
use std::sync::OnceLock;

/// Github API.
pub const GITHUB_API: &str = "https://api.github.com/repos/CasparCG/server/releases?per_page=40";
/// Nightly root.
pub const NIGHTLY_ROOT: &str = "https://casparcg.com/builds/CasparCG%20Server/";
/// Nightlies per branch.
pub const NIGHTLIES_PER_BRANCH: usize = 5;

fn regex(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap())
}

/// `ServerReleases::Kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    /// A stable release.
    #[default]
    Stable,
    /// A beta or release candidate.
    PreRelease,
    /// A nightly build.
    Nightly,
}

/// `ServerReleases::Build`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Build {
    /// Kind.
    pub kind: Kind,
    /// "2.5.1" for a release; the branch for a nightly.
    pub version: String,
    /// What the list shows.
    pub title: String,
    /// Nightlies only.
    pub branch: String,
    /// Nightlies only, short.
    pub commit: String,
    /// A release's `published_at` in UTC; a nightly's time as the listing
    /// writes it (the server's wall clock). `None` when it could not be read.
    pub date: Option<NaiveDateTime>,
    /// Bytes; approximate for a nightly (the index rounds).
    pub size: i64,
    /// URL.
    pub url: String,
    /// Releases only; empty when GitHub gave none.
    pub sha256: String,
    /// Releases only: the release text, Markdown.
    pub notes: String,
}

/// `ServerReleases::kindText`.
pub fn kind_text(kind: Kind) -> &'static str {
    match kind {
        Kind::Stable => "Stable",
        Kind::PreRelease => "Pre-release",
        Kind::Nightly => "Nightly",
    }
}

/// `ServerReleases::versionFromTag`: `v2.5.1-stable` is `2.5.1`,
/// `v2.4.0-rc1` is `2.4.0 rc1`, `v2.3.3-lts-stable` is `2.3.3 lts`.
pub fn version_from_tag(tag: &str) -> String {
    static STABLE: OnceLock<Regex> = OnceLock::new();
    let mut text = tag.trim();
    if let Some(rest) = text.strip_prefix(['v', 'V']) {
        text = rest;
    }
    let text = regex(&STABLE, "(?i)-stable$").replace(text, "");
    text.replace('-', " ").trim().to_string()
}

/// `ServerReleases::versionNumbers`: the first `major.minor[.patch]` in a
/// text.
pub fn version_numbers(text: &str) -> Option<(i32, i32, i32)> {
    static NUMBERS: OnceLock<Regex> = OnceLock::new();
    let m = regex(&NUMBERS, r"([0-9]+)\.([0-9]+)(?:\.([0-9]+))?").captures(text)?;
    let int = |s: &str| qtcompat::to_int(s).unwrap_or(0);
    Some((
        int(&m[1]),
        int(&m[2]),
        m.get(3).map_or(0, |p| int(p.as_str())),
    ))
}

/// `ServerReleases::isNewerVersion`: whether a release (`2.5.1`) is newer
/// than what a server reports (`2.5.0 7a5e4e2 Stable`). A server that has not
/// said what it is gets no notice.
pub fn is_newer_version(release: &str, running: &str) -> bool {
    match (version_numbers(release), version_numbers(running)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// `ServerReleases::newestStable`: the newest stable release of a list, or a
/// default (empty) build.
pub fn newest_stable(builds: &[Build]) -> Build {
    let mut newest = Build::default();
    for build in builds.iter().filter(|b| b.kind == Kind::Stable) {
        if newest.version.is_empty() || is_newer_version(&build.version, &newest.version) {
            newest = build.clone();
        }
    }
    newest
}

/// `QDateTime::fromString(text, Qt::ISODate)` for what GitHub writes
/// (`2026-09-16T16:29:03Z`), as UTC.
fn parse_github_time(text: &str) -> Option<NaiveDateTime> {
    chrono::DateTime::parse_from_rfc3339(text)
        .map(|t| t.naive_utc())
        .or_else(|_| NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S%.f"))
        .ok()
}

/// Newest first, by date; an unreadable date last. Equal dates keep their
/// order (the original's `std::sort` left that unspecified).
fn sort_newest_first(builds: &mut [Build]) {
    builds.sort_by_key(|b| std::cmp::Reverse(b.date));
}

/// `ServerReleases::parseGitHubReleases`: the Windows zip of every non-draft
/// release, newest first.
pub fn parse_github_releases(json: &[u8]) -> Vec<Build> {
    use crate::qt_json::{self, Json, JsonValue};

    let mut builds = Vec::new();
    // QJsonDocument::fromJson(json).array(): Qt's reader, so a reply Qt
    // refuses gives no builds here either.
    let Some(Json::Array(releases)) = qt_json::document(json) else {
        return builds;
    };

    for release in &releases {
        // value.toObject(): anything else is an empty object.
        let release = release.object_or_empty();
        if release.get("draft").bool_or(false) {
            continue;
        }
        for asset in release.get("assets").items() {
            let asset = asset.object_or_empty();
            let name = asset.get("name").str().to_lowercase();
            if !name.ends_with(".zip") || !name.contains("windows") {
                continue;
            }

            let version = version_from_tag(release.get("tag_name").str());
            let mut title = release.get("name").str().trim().to_string();
            if title.is_empty() {
                title = version.clone();
            }
            let digest = asset.get("digest").str();
            builds.push(Build {
                kind: if release.get("prerelease").bool_or(false) {
                    Kind::PreRelease
                } else {
                    Kind::Stable
                },
                version,
                title,
                date: parse_github_time(release.get("published_at").str()),
                // QJsonValue::toDouble then a cast to qint64.
                size: asset.get("size").double() as i64,
                url: asset.get("browser_download_url").str().to_string(),
                notes: release.get("body").str().to_string(),
                sha256: digest
                    .strip_prefix("sha256:")
                    .map(str::to_lowercase)
                    .unwrap_or_default(),
                ..Build::default()
            });
            break;
        }
    }

    sort_newest_first(&mut builds);
    builds
}

/// `ServerReleases::parseNightlyBranches`: the branch folders of the nightly
/// root listing (`master`, `v2.5.x`, ...), each once, in listing order.
pub fn parse_nightly_branches(html: &str) -> Vec<String> {
    static FOLDER: OnceLock<Regex> = OnceLock::new();
    let mut branches: Vec<String> = Vec::new();
    for m in regex(&FOLDER, r#"<a href="([A-Za-z0-9._~-]+)/">"#).captures_iter(html) {
        let name = &m[1];
        if !branches.iter().any(|b| b == name) {
            branches.push(name.to_string());
        }
    }
    branches
}

/// `ServerReleases::listingSize`: `296M` in bytes, 0 when unreadable.
pub fn listing_size(text: &str) -> i64 {
    static SIZE: OnceLock<Regex> = OnceLock::new();
    let Some(m) = regex(&SIZE, r"^([0-9.]+)([KMG]?)$").captures(text.trim()) else {
        return 0;
    };
    let mut value = qtcompat::to_double_or_zero(&m[1]);
    match &m[2] {
        "K" => value *= 1024.0,
        "M" => value *= 1024.0 * 1024.0,
        "G" => value *= 1024.0 * 1024.0 * 1024.0,
        _ => {}
    }
    value as i64
}

/// `QDateTime::fromString(text, "yyyy-MM-dd HH:mm")`.
fn parse_listing_time(text: &str) -> Option<NaiveDateTime> {
    let (date, time) = text.split_once(' ')?;
    let date: NaiveDate = parse_yyyy_mm_dd(date)?;
    if time.len() != 5 || !time.is_ascii() {
        return None;
    }
    let time = chrono::NaiveTime::parse_from_str(time, "%H:%M").ok()?;
    Some(date.and_time(time))
}

fn date_text(date: Option<NaiveDateTime>) -> String {
    date.map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

/// `ServerReleases::parseNightlyIndex`: the newest `keep` Windows nightlies of
/// one branch, newest first.
pub fn parse_nightly_index(html: &str, branch: &str, branch_url: &str, keep: usize) -> Vec<Build> {
    static ROW: OnceLock<Regex> = OnceLock::new();
    let row = regex(
        &ROW,
        r#"<a href="(casparcg-server-([0-9a-f]{7,40})-windows\.zip)">[^<]*</a>(?-u:\s)+([0-9]{4}-[0-9][0-9]-[0-9][0-9] [0-9][0-9]:[0-9][0-9])(?-u:\s)+([0-9.]+[KMG]?)"#,
    );

    let mut builds: Vec<Build> = row
        .captures_iter(html)
        .map(|m| {
            let commit: String = m[2].chars().take(7).collect();
            let date = parse_listing_time(&m[3]);
            Build {
                kind: Kind::Nightly,
                branch: branch.to_string(),
                version: branch.to_string(),
                title: format!("{} nightly {} ({})", branch, date_text(date), commit),
                commit,
                date,
                size: listing_size(&m[4]),
                url: format!("{}{}", branch_url, &m[1]),
                ..Build::default()
            }
        })
        .collect();

    sort_newest_first(&mut builds);
    builds.truncate(keep);
    builds
}

/// `ServerReleases::folderName`: a folder name for a build, safe on
/// Windows.
pub fn folder_name(build: &Build) -> String {
    let name = if build.kind == Kind::Nightly {
        format!(
            "CasparCG Server {} {} {}",
            build.branch,
            date_text(build.date),
            build.commit
        )
    } else {
        format!("CasparCG Server {}", build.version)
    };
    let name: String = name
        .chars()
        .map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c })
        .collect();
    simplified(&name)
}

/// `ServerReleases::uniqueFolder`: a folder that does not exist yet, the name
/// itself or else `name (2)`, `name (3)`, ...; `None` after 999.
///
/// The original builds the numbered name with two chained `QString::arg`
/// calls, so a `%2` in the path would be replaced by the number; the port
/// writes the path as it is.
pub fn unique_folder(parent: &str, name: &str, exists: impl Fn(&str) -> bool) -> Option<String> {
    let base = if parent.ends_with('/') || parent.ends_with('\\') {
        format!("{parent}{name}")
    } else {
        format!("{parent}/{name}")
    };
    if !exists(&base) {
        return Some(base);
    }
    (2..1000)
        .map(|i| format!("{base} ({i})"))
        .find(|candidate| !exists(candidate))
}

/// `ServerReleases::orderBranches`: master first, then the release branches
/// newest first (descending, ignoring case).
pub fn order_branches(mut branches: Vec<String>) -> Vec<String> {
    branches.sort_by(|a, b| match (a == "master", b == "master") {
        (true, true) => std::cmp::Ordering::Equal,
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        (false, false) => qtcompat::compare_case_insensitive(b, a),
    });
    branches
}

/// `ServerReleases::configBackupName(QDate)`: the dated copy written before a
/// config is carried over or replaced.
pub fn config_backup_name(date: NaiveDate) -> String {
    format!("casparcg.config.{}.bak", date.format("%Y-%m-%d"))
}

/// `ServerReleases::configBackupName(QDateTime, exists)`: a second backup on
/// the same day takes the time too, so neither is lost.
pub fn config_backup_name_at(when: NaiveDateTime, exists: impl Fn(&str) -> bool) -> String {
    let daily = config_backup_name(when.date());
    if !exists(&daily) {
        return daily;
    }
    format!("casparcg.config.{}.bak", when.format("%Y-%m-%d_%H%M%S"))
}

/// `ServerReleases::isRelativeConfigPath`: `media/` is relative;
/// `C:/CasparCG/media/` and `//nas/media` are not; nothing is not.
pub fn is_relative_config_path(path: &str) -> bool {
    let text = path.trim();
    if text.is_empty() || text.starts_with('/') || text.starts_with('\\') {
        return false;
    }
    let mut chars = text.chars();
    !matches!((chars.next(), chars.next()), (Some(c), Some(':')) if c.is_ascii_alphabetic())
}

/// `ServerReleases::CarriedConfig`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CarriedConfig {
    /// The config text for the new folder.
    pub xml: String,
    /// `media-path: media/ -> C:/CasparCG/CasparCG Server/media/`
    pub changed: Vec<String>,
}

/// `ServerReleases::carryConfig`: the current config as the new folder gets
/// it.
///
/// A relative media, template, data or font path would point inside the new,
/// empty install, so it is made to point at the old folder. The log path is
/// left alone, and so is everything inside a comment. Only those values
/// change; the rest of the file stays as written.
pub fn carry_config(xml: &str, old_folder: &str) -> CarriedConfig {
    let mut base = old_folder.replace('\\', "/");
    if !base.ends_with('/') {
        base.push('/');
    }

    // `<(name)(\s[^>]*)?>([^<]*)</\1>`. The regex crate has no back
    // references, so the closing name is captured too and compared; when it
    // differs, the search resumes one character on, as PCRE's would.
    static ELEMENT: OnceLock<Regex> = OnceLock::new();
    let element = regex(
        &ELEMENT,
        r"<(media-path|template-path|data-path|font-path)((?-u:\s)[^>]*)?>([^<]*)</(media-path|template-path|data-path|font-path)>",
    );

    // The shipped config lists examples in comments; those are not settings.
    let mut comments: Vec<(usize, usize)> = Vec::new();
    let mut from = xml.find("<!--");
    while let Some(start) = from {
        match xml[start + 4..].find("-->") {
            Some(offset) => {
                let end = start + 4 + offset + 3;
                comments.push((start, end));
                from = xml[end..].find("<!--").map(|o| end + o);
            }
            None => {
                comments.push((start, xml.len()));
                break;
            }
        }
    }
    let in_comment = |position: usize| comments.iter().any(|&(a, b)| position >= a && position < b);

    let mut carried = CarriedConfig::default();
    let mut out = String::new();
    let mut last = 0;
    let mut at = 0;
    while at <= xml.len() {
        let Some(m) = element.captures_at(xml, at) else {
            break;
        };
        let whole = m.get(0).unwrap();
        if m[1] != m[4] {
            // Not a match for PCRE at this start; try the next character.
            at = whole.start()
                + xml[whole.start()..]
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8);
            continue;
        }
        at = whole.end();

        let value = m.get(3).unwrap();
        if !is_relative_config_path(value.as_str()) || in_comment(whole.start()) {
            continue;
        }
        let mut relative = value.as_str().trim().replace('\\', "/");
        while let Some(rest) = relative.strip_prefix("./") {
            relative = rest.to_string();
        }
        let absolute = format!("{base}{relative}");

        out.push_str(&xml[last..value.start()]);
        out.push_str(&absolute);
        last = value.end();
        carried.changed.push(format!(
            "{}: {} -> {}",
            &m[1],
            value.as_str().trim(),
            absolute
        ));
    }
    out.push_str(&xml[last..]);

    carried.xml = out;
    carried
}

/// Where the shipped config of the new version is kept when the old one is
/// carried over.
pub fn shipped_config_name() -> &'static str {
    "casparcg.config.shipped"
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-serverreleases.cpp`.

    use super::*;
    use chrono::NaiveDate;

    // Shaped like the GitHub API's answer, trimmed.
    const JSON: &str = r#"[
      { "tag_name": "v2.5.1-stable", "name": "v2.5.1 Stable", "draft": false, "prerelease": false,
        "published_at": "2026-09-16T16:29:03Z",
        "assets": [ { "name": "casparcg-server-2.5_2.5.1.stable-noble1_amd64.deb", "size": 1, "browser_download_url": "https://x/deb" },
                    { "name": "casparcg-server-v2.5.1-windows.zip", "size": 295641939,
                      "browser_download_url": "https://github.com/CasparCG/server/releases/download/v2.5.1-stable/casparcg-server-v2.5.1-windows.zip",
                      "digest": "sha256:C0756F53F49908FBA94F17A43B83D45FD275201E24AB1676530D7BB26832EFC6" } ] },
      { "tag_name": "v2.4.0-rc1", "name": "v2.4.0 RC 1", "draft": false, "prerelease": true,
        "published_at": "2024-01-09T21:54:14Z",
        "assets": [ { "name": "casparcg-server-v2.4.0-rc1-windows.zip", "size": 200, "browser_download_url": "https://x/rc1.zip" } ] },
      { "tag_name": "v9.9.9", "name": "draft", "draft": true, "prerelease": false, "published_at": "2026-10-01T00:00:00Z",
        "assets": [ { "name": "casparcg-server-v9.9.9-windows.zip", "size": 1, "browser_download_url": "https://x/draft.zip" } ] },
      { "tag_name": "v2.0.7", "name": "", "draft": false, "prerelease": false, "published_at": "2019-01-01T00:00:00Z",
        "assets": [ { "name": "source.tar.gz", "size": 1, "browser_download_url": "https://x/src" } ] }
    ]"#;

    #[test]
    fn server_releases() {
        assert_eq!(version_from_tag("v2.5.1-stable"), "2.5.1", "a stable tag");
        assert_eq!(
            version_from_tag("v2.4.0-rc1"),
            "2.4.0 rc1",
            "a release candidate"
        );
        assert_eq!(
            version_from_tag("v2.3.3-lts-stable"),
            "2.3.3 lts",
            "an LTS release"
        );

        let releases = parse_github_releases(JSON.as_bytes());
        assert_eq!(
            releases.len(),
            2,
            "drafts and releases without a Windows zip are left out"
        );
        assert!(
            releases[0].version == "2.5.1" && releases[0].kind == Kind::Stable,
            "newest first, stable"
        );
        assert!(
            releases[0]
                .url
                .ends_with("casparcg-server-v2.5.1-windows.zip"),
            "the Windows zip, not the .deb"
        );
        assert_eq!(
            releases[0].sha256, "c0756f53f49908fba94f17a43b83d45fd275201e24ab1676530d7bb26832efc6",
            "GitHub's SHA-256, lower case"
        );
        assert!(
            releases[1].kind == Kind::PreRelease && releases[1].sha256.is_empty(),
            "a pre-release, with no checksum when GitHub gave none"
        );

        // Rows exactly as the Apache listing on casparcg.com writes them.
        let root = "<pre>      <a href=\"?C=N;O=A\">Name</a>  <hr>      <a href=\"/builds/\">Parent Directory</a>   -\n\
            \x20     <a href=\"master/\">master/</a>                 2026-10-15 13:48    -   \n\
            \x20     <a href=\"v2.5.x/\">v2.5.x/</a>                 2026-10-14 15:54    -   \n";
        assert_eq!(
            parse_nightly_branches(root),
            ["master", "v2.5.x"],
            "the branch folders, not the parent"
        );

        let mut index = String::new();
        for i in 0..7 {
            let file = format!("{i}fe19ac0e36bf1d3f080f06ef161dafc4d73cac");
            index += &format!(
                "      <a href=\"casparcg-server-{file}-windows.zip\">casparcg-server-{file}-windows.zip</a>  2026-10-{:02} 13:48  296M  \n",
                10 + i
            );
        }
        index += "      <a href=\"casparcg-server-2.6.0~master-noble+fe19ac0.zip\">casparcg-server-2.6.0~master-noble+fe19ac0.zip</a>  2026-10-15 13:46  129M  \n";
        let nightlies = parse_nightly_index(
            &index,
            "master",
            &format!("{NIGHTLY_ROOT}master/"),
            NIGHTLIES_PER_BRANCH,
        );
        assert_eq!(
            nightlies.len(),
            NIGHTLIES_PER_BRANCH,
            "the newest five, Windows only"
        );
        assert_eq!(
            nightlies[0].date.unwrap().date(),
            NaiveDate::from_ymd_opt(2026, 10, 16).unwrap(),
            "newest first"
        );
        assert_eq!(nightlies[0].commit, "6fe19ac", "with its short commit");
        assert!(
            nightlies[0].url.starts_with(
                "https://casparcg.com/builds/CasparCG%20Server/master/casparcg-server-"
            ),
            "and its address"
        );
        assert_eq!(nightlies[0].title, "master nightly 2026-10-16 (6fe19ac)");
        assert!(
            listing_size("296M") == 296 * 1024 * 1024
                && listing_size("1.5G") > 1_500_000_000
                && listing_size("x") == 0,
            "listing sizes"
        );

        assert_eq!(
            folder_name(&releases[0]),
            "CasparCG Server 2.5.1",
            "a release's folder"
        );
        assert_eq!(
            folder_name(&nightlies[0]),
            "CasparCG Server master 2026-10-16 6fe19ac",
            "a nightly's folder"
        );
        let odd = Build {
            version: "2.5:1/x?".into(),
            ..Build::default()
        };
        assert_eq!(
            folder_name(&odd),
            "CasparCG Server 2.5_1_x_",
            "nothing Windows refuses in a folder name"
        );

        let taken = [
            "C:/CasparCG/CasparCG Server 2.5.1",
            "C:/CasparCG/CasparCG Server 2.5.1 (2)",
        ];
        let exists = |path: &str| taken.contains(&path);
        assert_eq!(
            unique_folder("C:/CasparCG", "CasparCG Server 2.4.3", exists).as_deref(),
            Some("C:/CasparCG/CasparCG Server 2.4.3"),
            "a free name is used as it is"
        );
        assert_eq!(
            unique_folder("C:/CasparCG/", "CasparCG Server 2.5.1", exists).as_deref(),
            Some("C:/CasparCG/CasparCG Server 2.5.1 (3)"),
            "an existing install is never written over"
        );

        assert_eq!(
            config_backup_name(NaiveDate::from_ymd_opt(2026, 10, 20).unwrap()),
            "casparcg.config.2026-10-20.bak",
            "the dated backup"
        );
        let when = NaiveDate::from_ymd_opt(2026, 10, 20)
            .unwrap()
            .and_hms_opt(14, 32, 5)
            .unwrap();
        assert_eq!(
            config_backup_name_at(when, |_| false),
            "casparcg.config.2026-10-20.bak",
            "the first backup of the day"
        );
        assert_eq!(
            config_backup_name_at(when, |name| name == "casparcg.config.2026-10-20.bak"),
            "casparcg.config.2026-10-20_143205.bak",
            "a second one the same day is not written over the first"
        );
        assert_eq!(
            order_branches(vec!["v2.4.x".into(), "master".into(), "v2.5.x".into()]),
            ["master", "v2.5.x", "v2.4.x"],
            "master first, then the newest release branch"
        );
        assert!(
            is_relative_config_path("media/")
                && is_relative_config_path("./data")
                && !is_relative_config_path("C:/CasparCG/media/")
                && !is_relative_config_path("//nas/media")
                && !is_relative_config_path("d:\\x")
                && !is_relative_config_path(""),
            "which config paths are relative"
        );

        // The paths section of the config shipped with 2.5, and of this machine's own.
        let shipped = "<configuration>\n    <paths>\n        <media-path>media/</media-path>\n        <log-path disable=\"false\">log/</log-path>\n\
            \x20       <data-path>data/</data-path>\n        <template-path>template/</template-path>\n    </paths>\n\
            \x20   <!-- <media-path>x/</media-path> is fine in a comment -->\n</configuration>\n";
        let carried = carry_config(shipped, "C:\\CasparCG\\CasparCG Server");
        assert!(
            carried
                .xml
                .contains("<media-path>C:/CasparCG/CasparCG Server/media/</media-path>"),
            "a relative media path points at the old folder"
        );
        assert!(
            carried
                .xml
                .contains("<template-path>C:/CasparCG/CasparCG Server/template/</template-path>")
                && carried
                    .xml
                    .contains("<data-path>C:/CasparCG/CasparCG Server/data/</data-path>"),
            "and the template and data paths"
        );
        assert!(
            carried
                .xml
                .contains("<log-path disable=\"false\">log/</log-path>"),
            "the log path stays with the new server"
        );
        assert!(
            carried.xml.contains("<!-- <media-path>x/</media-path>"),
            "an example in a comment is not a setting"
        );
        assert!(
            carried.changed.len() == 3
                && carried.changed[0] == "media-path: media/ -> C:/CasparCG/CasparCG Server/media/",
            "each change is named: {}",
            carried.changed.join(" | ")
        );
        let local = "<paths>\n        <media-path>C:/CasparCG/media/</media-path>\n        <log-path>log/</log-path>\n\
            \x20       <template-path>C:/CasparCG/templates/</template-path>\n</paths>";
        let kept = carry_config(local, "C:/CasparCG/CasparCG Server/");
        assert!(
            kept.xml == local && kept.changed.is_empty(),
            "absolute paths and everything else are left exactly as written"
        );

        assert!(
            is_newer_version("2.5.1", "2.5.0 7a5e4e2 Stable"),
            "2.5.1 is newer than a 2.5.0 server"
        );
        assert!(
            !is_newer_version("2.5.1", "2.5.1 ec38d94 Stable"),
            "not than the same version"
        );
        assert!(
            !is_newer_version("2.5.1", "2.6.0 fe19ac0 Dev"),
            "a server on the next version's nightly is not behind"
        );
        assert!(
            is_newer_version("2.5.0", "2.4.3 fd9168c Stable")
                && is_newer_version("2.10.0", "2.9.9"),
            "minor and two-digit versions compare as numbers"
        );
        assert!(
            !is_newer_version("2.5.1", "") && !is_newer_version("2.5.1", "unknown"),
            "a server that has not said what it is gets no notice"
        );
        assert_eq!(
            newest_stable(&releases).version,
            "2.5.1",
            "the newest stable of the list, not a pre-release"
        );
        assert!(
            newest_stable(&[]).version.is_empty(),
            "none of an empty list"
        );
    }

    #[test]
    fn a_mismatched_closing_tag_is_not_an_element() {
        let xml = "<media-path>media/</data-path><data-path>data/</data-path>";
        let carried = carry_config(xml, "C:/old");
        assert_eq!(
            carried.xml,
            "<media-path>media/</data-path><data-path>C:/old/data/</data-path>"
        );
        assert_eq!(carried.changed, ["data-path: data/ -> C:/old/data/"]);
    }
}

#[cfg(test)]
mod mutants_tests {
    //! Added by mutation testing (item 364).
    use super::*;

    #[test]
    fn names_the_c_plus_plus_dialog_shows() {
        assert_eq!(kind_text(Kind::Stable), "Stable");
        assert_eq!(kind_text(Kind::PreRelease), "Pre-release");
        assert_eq!(kind_text(Kind::Nightly), "Nightly");
        assert_eq!(shipped_config_name(), "casparcg.config.shipped");
    }

    #[test]
    fn a_github_release_carries_every_field() {
        let json = br#"[
            {"tag_name":"v2.5.0-stable","name":"  ","draft":false,"prerelease":true,
             "published_at":"2026-01-02T03:04:05Z","body":"Notes",
             "assets":[{"name":"casparcg-server-v2.5.0-linux.zip","size":1},
                       {"name":"casparcg-server-v2.5.0-WINDOWS.tar.gz","size":2},
                       {"name":"casparcg-server-v2.5.0-Windows.zip","size":3000,
                        "browser_download_url":"https://x/w.zip","digest":"sha256:ABCD"}]},
            {"tag_name":"v2.4.0","name":"Old","published_at":"2025-01-02T03:04:05",
             "assets":[{"name":"server-windows.zip","size":5}]}]"#;
        let builds = parse_github_releases(json);
        assert_eq!(builds.len(), 2);
        let b = &builds[0];
        assert_eq!(b.kind, Kind::PreRelease);
        assert_eq!(b.title, b.version, "a blank name falls back to the version");
        assert!(!b.version.is_empty());
        assert_eq!(
            b.date,
            NaiveDate::from_ymd_opt(2026, 1, 2)
                .unwrap()
                .and_hms_opt(3, 4, 5)
        );
        assert_eq!(b.size, 3000);
        assert_eq!(b.url, "https://x/w.zip");
        assert_eq!(b.notes, "Notes");
        assert_eq!(b.sha256, "abcd");
        assert_eq!(builds[1].title, "Old");
        assert_eq!(builds[1].kind, Kind::Stable);
        assert_eq!(
            builds[1].date,
            NaiveDate::from_ymd_opt(2025, 1, 2)
                .unwrap()
                .and_hms_opt(3, 4, 5),
            "a time without a zone is read too"
        );
        assert_eq!(parse_github_time("yesterday"), None);
    }

    #[test]
    fn a_nightly_row_carries_its_version_and_size() {
        let html = r#"<a href="casparcg-server-0123456789abcdef-windows.zip">x</a>   2026-03-04 05:06   296M"#;
        let builds = parse_nightly_index(html, "master", "https://n/master/", 5);
        assert_eq!(builds.len(), 1);
        assert_eq!(builds[0].version, "master");
        assert_eq!(builds[0].size, 296 * 1024 * 1024);
        assert_eq!(builds[0].commit, "0123456");
        assert_eq!(parse_listing_time("2026-03-04 5:06"), None);
        assert_eq!(parse_listing_time("2026-03-04 05:6x"), None);
    }

    #[test]
    fn paths_in_any_comment_are_left_alone() {
        let xml = "<configuration><!-- a --><!-- <media-path>c/</media-path> --><paths><media-path>media/</media-path></paths></configuration>";
        let carried = carry_config(xml, "C:/Old");
        assert!(
            carried.xml.contains("<!-- <media-path>c/</media-path> -->"),
            "{}",
            carried.xml
        );
        assert!(
            carried
                .xml
                .contains("<media-path>C:/Old/media/</media-path>"),
            "{}",
            carried.xml
        );
        assert_eq!(carried.changed.len(), 1);
    }

    #[test]
    fn a_second_comment_far_from_the_first_is_still_a_comment() {
        let xml = "<!--a--><paths><media-path>media/</media-path></paths>\n\
                   <!--<data-path>data/</data-path>--><font-path>fonts/</font-path>";
        let carried = carry_config(xml, "C:/old");
        assert_eq!(
            carried.changed,
            [
                "media-path: media/ -> C:/old/media/",
                "font-path: fonts/ -> C:/old/fonts/"
            ]
        );
        assert!(carried.xml.contains("<!--<data-path>data/</data-path>-->"));
    }
}
