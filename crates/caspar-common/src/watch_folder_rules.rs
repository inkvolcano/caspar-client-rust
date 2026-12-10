//! `Common/WatchFolderRules.h`: watch folders (build 317) - a group that
//! watches a folder inside a server's media and gets an item for every new
//! file in it. The rules here decide what is in the folder, what is new to the
//! group and what has gone; the widgets do the asking and the adding.
//!
//! Names are the server's media names - `INCOMING/INTERVIEW_01` - compared
//! without regard to case, since the scanner reports them in capitals and an
//! operator types a folder however they like.

use std::collections::{BTreeSet, HashSet};

use qtcompat::string::trimmed;

/// A file in a watched folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Media {
    /// Name.
    pub name: String,
    /// MOVIE, STILL or AUDIO; anything else is not added.
    pub kind: String,
    /// Timecode.
    pub timecode: String,
}

/// `incoming\`, `/Incoming/` and `INCOMING` are the same folder.
pub fn normalise_folder(folder: &str) -> String {
    let folder = trimmed(folder).replace('\\', "/");
    folder.trim_matches('/').to_uppercase()
}

/// Anywhere under the folder, subfolders included.
pub fn in_folder(media_name: &str, folder: &str) -> bool {
    let f = normalise_folder(folder);
    if f.is_empty() {
        return false;
    }
    media_name.to_uppercase().starts_with(&(f + "/"))
}

/// Whether media of `kind` is added to the group.
pub fn playable(kind: &str) -> bool {
    matches!(kind, "MOVIE" | "STILL" | "AUDIO")
}

/// What the group gets now: files in the folder it has not had before, in
/// name order. Something it once added and the operator deleted is in `seen`,
/// so it does not come back.
pub fn fresh(all: &[Media], folder: &str, seen: &[String]) -> Vec<Media> {
    let mut had: HashSet<String> = seen.iter().map(|n| n.to_uppercase()).collect();
    let mut found: Vec<Media> = Vec::new();
    for media in all {
        if playable(&media.kind)
            && in_folder(&media.name, folder)
            && had.insert(media.name.to_uppercase())
        {
            found.push(media.clone());
        }
    }
    found.sort_by(|a, b| qtcompat::compare_case_insensitive(&a.name, &b.name));
    found
}

/// The group's items whose file is no longer in the folder (for the missing
/// media marks; the items stay).
pub fn gone(all: &[Media], folder: &str, item_names: &[String]) -> Vec<String> {
    let present: HashSet<String> = all.iter().map(|m| m.name.to_uppercase()).collect();
    item_names
        .iter()
        .filter(|name| in_folder(name, folder) && !present.contains(&name.to_uppercase()))
        .cloned()
        .collect()
}

/// Every folder the server's media names show, nested ones included, for the
/// Inspector's choice: `A/B/CLIP` gives `A` and `A/B`.
pub fn folders_of(media_names: &[String]) -> Vec<String> {
    let mut folders: BTreeSet<String> = BTreeSet::new();
    for name in media_names {
        let upper = name.to_uppercase();
        let parts: Vec<&str> = upper.split('/').filter(|p| !p.is_empty()).collect();
        let mut path = String::new();
        for part in parts.iter().take(parts.len().saturating_sub(1)) {
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(part);
            folders.insert(path.clone());
        }
    }
    let mut sorted: Vec<String> = folders.into_iter().collect();
    sorted.sort_by(|a, b| qtcompat::compare_utf16(a, b));
    sorted
}

/// What the group has had, as it is saved with the rundown: one name a line.
pub fn join_seen(seen: &[String]) -> String {
    seen.join("\n")
}

/// The names in the stored `seen` text: one per line, upper case, without duplicates.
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

#[cfg(test)]
mod tests;
