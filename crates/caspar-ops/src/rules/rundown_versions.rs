//! `src/Common/RundownVersions.h`: the last saves of a rundown, kept beside it.

use chrono::NaiveDateTime;
use regex::Regex;
use std::sync::OnceLock;

pub const KEEP: usize = 10;

pub fn folder_for(rundown_path: &str) -> String {
    format!("{rundown_path} versions")
}

/// `QFileInfo::completeBaseName()`: the file name up to its last dot.
pub fn base_name(rundown_path: &str) -> String {
    #[cfg(windows)]
    let file = rundown_path.rsplit(['/', '\\']).next().unwrap_or("");
    #[cfg(not(windows))]
    let file = rundown_path.rsplit('/').next().unwrap_or("");
    match file.rfind('.') {
        Some(dot) => file[..dot].to_string(),
        None => file.to_string(),
    }
}

pub fn version_name(rundown_path: &str, when: NaiveDateTime) -> String {
    format!("{} {}.xml", base_name(rundown_path), when.format("%Y-%m-%d %H%M%S"))
}

/// When a version file was saved, from its name; `None` when it is not one of
/// this rundown's versions.
pub fn version_time(rundown_path: &str, file_name: &str) -> Option<NaiveDateTime> {
    let prefix = format!("{} ", base_name(rundown_path));
    if !file_name.starts_with(&prefix) || !file_name.to_lowercase().ends_with(".xml") {
        return None;
    }
    if file_name.len() < prefix.len() + 4 {
        return None;
    }
    let stamp = &file_name[prefix.len()..file_name.len() - 4];
    static STAMP: OnceLock<Regex> = OnceLock::new();
    let re = STAMP.get_or_init(|| Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{6}$").unwrap());
    if !re.is_match(stamp) {
        return None;
    }
    NaiveDateTime::parse_from_str(stamp, "%Y-%m-%d %H%M%S").ok()
}

/// This rundown's versions among a folder's file names, newest first.
pub fn versions_among(rundown_path: &str, file_names: &[String]) -> Vec<String> {
    let mut versions: Vec<String> = file_names
        .iter()
        .filter(|n| version_time(rundown_path, n).is_some())
        .cloned()
        .collect();
    // std::sort is not stable; equal stamps cannot happen within one folder
    // listing except by case ("x.xml"/"x.XML"), which keep listing order here.
    versions.sort_by(|a, b| version_time(rundown_path, b).cmp(&version_time(rundown_path, a)));
    versions
}

/// The versions past the newest `keep`, to be removed.
pub fn beyond_kept(rundown_path: &str, file_names: &[String], keep: usize) -> Vec<String> {
    let versions = versions_among(rundown_path, file_names);
    versions.into_iter().skip(keep).collect()
}
