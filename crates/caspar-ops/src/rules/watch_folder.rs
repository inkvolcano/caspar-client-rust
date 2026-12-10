//! `src/Common/WatchFolderRules.h`: what is in a watched folder, what is new to
//! the group and what has gone.

use std::collections::{BTreeSet, HashSet};

use super::qt::trimmed;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Media {
    pub name: String,
    /// MOVIE, STILL or AUDIO; anything else is not added.
    pub kind: String,
    pub timecode: String,
}

/// "incoming\", "/Incoming/" and "INCOMING" are the same folder.
pub fn normalise_folder(folder: &str) -> String {
    let f = trimmed(folder).replace('\\', "/");
    f.trim_matches('/').to_uppercase()
}

pub fn in_folder(media_name: &str, folder: &str) -> bool {
    let f = normalise_folder(folder);
    if f.is_empty() {
        return false;
    }
    media_name.to_uppercase().starts_with(&(f + "/"))
}

pub fn playable(kind: &str) -> bool {
    kind == "MOVIE" || kind == "STILL" || kind == "AUDIO"
}

/// What the group gets now: files in the folder it has not had before, in
/// name order (case-insensitive, as `QString::compare`).
pub fn fresh(all: &[Media], folder: &str, seen: &[String]) -> Vec<Media> {
    let mut had: HashSet<String> = seen.iter().map(|n| n.to_uppercase()).collect();
    let mut found = Vec::new();
    for media in all {
        if playable(&media.kind)
            && in_folder(&media.name, folder)
            && !had.contains(&media.name.to_uppercase())
        {
            found.push(media.clone());
            had.insert(media.name.to_uppercase());
        }
    }
    found.sort_by(|a, b| qtcompat::compare_case_insensitive(&a.name, &b.name));
    found
}

/// The group's items whose file is no longer in the folder.
pub fn gone(all: &[Media], folder: &str, item_names: &[String]) -> Vec<String> {
    let present: HashSet<String> = all.iter().map(|m| m.name.to_uppercase()).collect();
    item_names
        .iter()
        .filter(|n| in_folder(n, folder) && !present.contains(&n.to_uppercase()))
        .cloned()
        .collect()
}

/// Every folder the server's media names show, nested ones included.
pub fn folders_of(media_names: &[String]) -> Vec<String> {
    let mut folders = BTreeSet::new();
    for name in media_names {
        let upper = name.to_uppercase();
        let parts: Vec<&str> = upper.split('/').filter(|p| !p.is_empty()).collect();
        let mut path = String::new();
        for part in parts.iter().take(parts.len().saturating_sub(1)) {
            path = if path.is_empty() {
                part.to_string()
            } else {
                format!("{path}/{part}")
            };
            folders.insert(path.clone());
        }
    }
    let mut sorted: Vec<String> = folders.into_iter().collect();
    sorted.sort_by(|a, b| qtcompat::compare_utf16(a, b));
    sorted
}

pub fn join_seen(seen: &[String]) -> String {
    seen.join("\n")
}

pub fn split_seen(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for line in text.split('\n').filter(|l| !l.is_empty()) {
        let name = trimmed(line).to_uppercase();
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}
