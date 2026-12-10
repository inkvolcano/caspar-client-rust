//! Stand-in for `caspar_common::server_releases` (src/Common/ServerReleases.h),
//! which wave-1 item 3 ports. Reconciled with the common crate at merge.
//!
//! Qt's QRegularExpression is PCRE2 without Unicode properties, so `\d` and
//! `\s` there are ASCII; the patterns below spell those classes out.

use std::sync::OnceLock;

use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone};
use regex::Regex;
use serde_json::Value;

/// The GitHub releases of CasparCG Server.
pub const GITHUB_API: &str = "https://api.github.com/repos/CasparCG/server/releases?per_page=40";
/// Where the server's nightly builds are listed.
pub const NIGHTLY_ROOT: &str = "https://casparcg.com/builds/CasparCG%20Server/";
/// Nightly builds listed per branch.
pub const NIGHTLIES_PER_BRANCH: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
/// What kind of build a server build is.
pub enum Kind {
    #[default]
    /// A release.
    Stable,
    /// A GitHub pre-release.
    PreRelease,
    /// A nightly build.
    Nightly,
}

#[derive(Clone, Debug, Default, PartialEq)]
/// One downloadable server build.
pub struct Build {
    /// Its kind.
    pub kind: Kind,
    /// Its version, such as `2.4.0`.
    pub version: String,
    /// The title shown in the list.
    pub title: String,
    /// For a nightly, its branch.
    pub branch: String,
    /// For a nightly, its commit.
    pub commit: String,
    /// None is Qt's invalid QDateTime.
    pub date: Option<DateTime<Local>>,
    /// The download's size in bytes; 0 when unknown.
    pub size: i64,
    /// Where it downloads from.
    pub url: String,
    /// Its SHA-256, hex, when published.
    pub sha256: String,
    /// Its release notes.
    pub notes: String,
}

/// How the list names `kind`.
pub fn kind_text(kind: Kind) -> &'static str {
    match kind {
        Kind::Stable => "Stable",
        Kind::PreRelease => "Pre-release",
        Kind::Nightly => "Nightly",
    }
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("a fixed pattern"))
}

/// The version a release tag names, without a leading `v`.
pub fn version_from_tag(tag: &str) -> String {
    static STABLE: OnceLock<Regex> = OnceLock::new();
    let mut text = tag.trim();
    if text.starts_with('v') || text.starts_with('V') {
        text = &text[1..];
    }
    let text = re(&STABLE, "(?i)-stable$").replace_all(text, "");
    text.replace('-', " ").trim().to_string()
}

fn to_int(text: &str) -> i32 {
    qtcompat::to_int(text).unwrap_or(0)
}

/// The first `major.minor[.patch]` in `text`.
pub fn version_numbers(text: &str) -> Option<(i32, i32, i32)> {
    static NUMBERS: OnceLock<Regex> = OnceLock::new();
    let m = re(&NUMBERS, r"([0-9]+)\.([0-9]+)(?:\.([0-9]+))?").captures(text)?;
    Some((
        to_int(&m[1]),
        to_int(&m[2]),
        m.get(3).map(|p| to_int(p.as_str())).unwrap_or(0),
    ))
}

/// Whether version `release` is newer than `running`; false when either has no numbers.
pub fn is_newer_version(release: &str, running: &str) -> bool {
    let (Some((a, b, c)), Some((x, y, z))) = (version_numbers(release), version_numbers(running))
    else {
        return false;
    };
    if a != x {
        return a > x;
    }
    if b != y {
        return b > y;
    }
    c > z
}

/// The newest stable build; a default build when there is none.
pub fn newest_stable(builds: &[Build]) -> Build {
    let mut newest = Build::default();
    for build in builds {
        if build.kind != Kind::Stable {
            continue;
        }
        if newest.version.is_empty() || is_newer_version(&build.version, &newest.version) {
            newest = build.clone();
        }
    }
    newest
}

// QJsonValue accessors: the wrong type reads as the default.
pub(crate) fn json_str<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}
pub(crate) fn json_bool(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}
pub(crate) fn json_array<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

/// `QDateTime::fromString(text, Qt::ISODate)`, as far as GitHub's timestamps go.
pub(crate) fn iso_date(text: &str) -> Option<DateTime<Local>> {
    if let Ok(parsed) = DateTime::parse_from_rfc3339(text) {
        return Some(parsed.with_timezone(&Local));
    }
    NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S")
        .ok()
        .and_then(|naive| Local.from_local_datetime(&naive).earliest())
}

/// Qt's `a.date > b.date` with an invalid date oldest.
fn newest_first(a: &Build, b: &Build) -> std::cmp::Ordering {
    b.date.cmp(&a.date)
}

/// The builds in a GitHub releases reply (only those with a Windows zip).
pub fn parse_github_releases(json: &[u8]) -> Vec<Build> {
    let mut builds = Vec::new();
    let document: Value = serde_json::from_slice(json).unwrap_or(Value::Null);
    let releases = document.as_array().map(Vec::as_slice).unwrap_or(&[]);

    for release in releases {
        if json_bool(release, "draft") {
            continue;
        }

        for asset in json_array(release, "assets") {
            let name = json_str(asset, "name");
            let lower = name.to_lowercase();
            if !lower.ends_with(".zip") || !lower.contains("windows") {
                continue;
            }

            let mut build = Build {
                kind: if json_bool(release, "prerelease") {
                    Kind::PreRelease
                } else {
                    Kind::Stable
                },
                version: version_from_tag(json_str(release, "tag_name")),
                title: json_str(release, "name").trim().to_string(),
                ..Build::default()
            };
            if build.title.is_empty() {
                build.title = build.version.clone();
            }
            build.date = iso_date(json_str(release, "published_at"));
            build.size = asset.get("size").and_then(Value::as_f64).unwrap_or(0.0) as i64;
            build.url = json_str(asset, "browser_download_url").to_string();
            build.notes = json_str(release, "body").to_string();

            if let Some(hash) = json_str(asset, "digest").strip_prefix("sha256:") {
                build.sha256 = hash.to_lowercase();
            }

            builds.push(build);
            break;
        }
    }

    builds.sort_by(newest_first);
    builds
}

/// The branch folders in the nightly root listing.
pub fn parse_nightly_branches(html: &str) -> Vec<String> {
    static FOLDER: OnceLock<Regex> = OnceLock::new();
    let mut branches: Vec<String> = Vec::new();
    for m in re(&FOLDER, r#"<a href="([A-Za-z0-9._~-]+)/">"#).captures_iter(html) {
        let name = m[1].to_string();
        if !branches.contains(&name) {
            branches.push(name);
        }
    }
    branches
}

/// A size in a directory listing (`12.3M`) in bytes; 0 when unreadable.
pub fn listing_size(text: &str) -> i64 {
    static SIZE: OnceLock<Regex> = OnceLock::new();
    let Some(m) = re(&SIZE, r"^([0-9.]+)([KMG]?)$").captures(text.trim()) else {
        return 0;
    };
    let mut value = qtcompat::to_double(&m[1]).unwrap_or(0.0);
    match &m[2] {
        "K" => value *= 1024.0,
        "M" => value *= 1024.0 * 1024.0,
        "G" => value *= 1024.0 * 1024.0 * 1024.0,
        _ => {}
    }
    value as i64
}

/// The newest `keep` builds in a nightly branch listing.
pub fn parse_nightly_index(html: &str, branch: &str, branch_url: &str, keep: usize) -> Vec<Build> {
    static ROW: OnceLock<Regex> = OnceLock::new();
    let row = re(
        &ROW,
        r#"<a href="(casparcg-server-([0-9a-f]{7,40})-windows\.zip)">[^<]*</a>[\t\n\x0B\x0C\r ]+([0-9]{4}-[0-9][0-9]-[0-9][0-9] [0-9][0-9]:[0-9][0-9])[\t\n\x0B\x0C\r ]+([0-9.]+[KMG]?)"#,
    );

    let mut builds = Vec::new();
    for m in row.captures_iter(html) {
        let date = NaiveDateTime::parse_from_str(&m[3], "%Y-%m-%d %H:%M")
            .ok()
            .and_then(|naive| Local.from_local_datetime(&naive).earliest());
        let commit: String = m[2].chars().take(7).collect();
        let day = date
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_default();
        builds.push(Build {
            kind: Kind::Nightly,
            branch: branch.to_string(),
            version: branch.to_string(),
            title: format!("{branch} nightly {day} ({commit})"),
            commit,
            date,
            size: listing_size(&m[4]),
            url: format!("{branch_url}{}", &m[1]),
            ..Build::default()
        });
    }

    builds.sort_by(newest_first);
    builds.truncate(keep);
    builds
}

/// QString::simplified: whitespace runs to one space, trimmed.
pub(crate) fn simplified(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The folder a build is installed into, from its version, branch and date.
pub fn folder_name(build: &Build) -> String {
    let name = if build.kind == Kind::Nightly {
        let day = build
            .date
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_default();
        format!("CasparCG Server {} {} {}", build.branch, day, build.commit)
    } else {
        format!("CasparCG Server {}", build.version)
    };

    let name: String = name
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    simplified(&name)
}

/// `parent/name`, with ` (2)`, ` (3)`... added until `exists` says no.
pub fn unique_folder(parent: &str, name: &str, exists: impl Fn(&str) -> bool) -> String {
    let base = if parent.ends_with('/') || parent.ends_with('\\') {
        format!("{parent}{name}")
    } else {
        format!("{parent}/{name}")
    };
    if !exists(&base) {
        return base;
    }
    for i in 2..1000 {
        let candidate = format!("{base} ({i})");
        if !exists(&candidate) {
            return candidate;
        }
    }
    String::new()
}

/// Branches in list order: master first, then newest first.
pub fn order_branches(mut branches: Vec<String>) -> Vec<String> {
    branches.sort_by(|a, b| {
        use std::cmp::Ordering::*;
        if a == "master" || b == "master" {
            return match (a == "master", b == "master") {
                (true, false) => Less,
                (false, true) => Greater,
                _ => Equal,
            };
        }
        // Descending, case-insensitively.
        qtcompat::compare_case_insensitive(b, a)
    });
    branches
}

/// The config backup's name for `date`.
pub fn config_backup_name_for_date(date: NaiveDate) -> String {
    format!("casparcg.config.{}.bak", date.format("%Y-%m-%d"))
}

/// A config backup name for `when` that `exists` says is free.
pub fn config_backup_name(when: NaiveDateTime, exists: impl Fn(&str) -> bool) -> String {
    let daily = config_backup_name_for_date(when.date());
    if !exists(&daily) {
        return daily;
    }
    format!("casparcg.config.{}.bak", when.format("%Y-%m-%d_%H%M%S"))
}

/// Whether a path in the config is relative (so it moves with the server folder).
pub fn is_relative_config_path(path: &str) -> bool {
    let text = path.trim();
    if text.is_empty() || text.starts_with('/') || text.starts_with('\\') {
        return false;
    }
    let mut chars = text.chars();
    !matches!((chars.next(), chars.next()), (Some(c), Some(':')) if c.is_ascii_alphabetic())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
/// A config moved to a new server folder.
pub struct CarriedConfig {
    /// The config text.
    pub xml: String,
    /// The elements whose relative paths were rewritten.
    pub changed: Vec<String>,
}

/// Rewrites the config's relative paths so they still point into `old_folder`.
pub fn carry_config(xml: &str, old_folder: &str) -> CarriedConfig {
    static ELEMENT: OnceLock<Regex> = OnceLock::new();
    // The original's pattern closes with a backreference, \1, which this regex
    // engine does not have; the closing name is compared by hand instead.
    let element = re(
        &ELEMENT,
        r"<(media-path|template-path|data-path|font-path)([\t\n\x0B\x0C\r ][^>]*)?>([^<]*)</(media-path|template-path|data-path|font-path)>",
    );

    let mut base = old_folder.replace('\\', "/");
    if !base.ends_with('/') {
        base.push('/');
    }

    let mut comments: Vec<(usize, usize)> = Vec::new();
    let mut from = xml.find("<!--");
    while let Some(start) = from {
        let end = xml[start + 4..].find("-->").map(|e| e + start + 4);
        comments.push((start, end.map(|e| e + 3).unwrap_or(xml.len())));
        match end {
            None => break,
            Some(e) => from = xml[e + 3..].find("<!--").map(|f| f + e + 3),
        }
    }
    let in_comment = |position: usize| comments.iter().any(|&(s, e)| position >= s && position < e);

    let mut carried = CarriedConfig::default();
    let mut out = String::new();
    let mut last = 0;
    let mut search = 0;

    while search <= xml.len() {
        let Some(m) = element.captures_at(xml, search) else {
            break;
        };
        let whole = m.get(0).expect("group 0");
        if m[1] != m[4] {
            // What \1 would have refused: try again one character on.
            search = whole.start()
                + xml[whole.start()..]
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8);
            continue;
        }
        search = whole.end();

        let value = m.get(3).expect("group 3");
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

/// The new build's own config, kept beside it under this name.
pub fn shipped_config_name() -> &'static str {
    "casparcg.config.shipped"
}
