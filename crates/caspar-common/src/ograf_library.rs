//! `Common/OgrafLibrary.h`: finding the OGraf graphics in a template folder,
//! and deciding what to call them in the Library.
//!
//! The Library lists what a server scanned, and a server does not know what
//! OGraf is, so this is a local walk of the template folder. The policy lives
//! here, separately from the walk, because the policy is where the cost is:
//! depth and count are capped, dependency folders are never entered, and none
//! of it runs unless OGraf support is switched on.

use std::cmp::Ordering;

use qtcompat::string::trimmed;

/// How far below the template folder to look: the template folder and the
/// folders directly inside it - which is where a graphic's manifest lives.
pub fn max_depth() -> i32 {
    2
}

/// Enough for any real estate of graphics, low enough that a wrong folder
/// cannot make the Library unusable.
pub fn max_graphics() -> i32 {
    500
}

/// Directories never worth descending into. These are where a graphic keeps
/// its dependencies, not where another graphic lives.
pub fn is_ignored_directory(name: &str) -> bool {
    let lower = name.to_lowercase();
    matches!(
        lower.as_str(),
        "node_modules" | ".git" | ".svn" | "lib" | "libs" | "assets" | "fonts" | "images" | "img"
    ) || lower.starts_with('.')
}

const SUFFIX: &str = ".ograf.json";

/// `text.endsWith(suffix, Qt::CaseInsensitive)` for an ASCII suffix, giving
/// back what is before it.
pub(crate) fn strip_suffix_ci<'a>(text: &'a str, suffix: &str) -> Option<&'a str> {
    let count = suffix.chars().count();
    let start = text.char_indices().rev().nth(count.checked_sub(1)?)?.0;
    let tail = &text[start..];
    (qtcompat::compare_case_insensitive(tail, suffix) == Ordering::Equal).then(|| &text[..start])
}

/// The name a rundown item carries for this graphic, given the manifest's path
/// relative to the template folder. It has to be the name the resolver will
/// look up again later, or an item dragged out of the Library would not
/// preview.
///
/// `SEVILLE/l3rd.ograf.json` -> `SEVILLE/l3rd`; `l3rd.ograf.json` -> `l3rd`.
pub fn item_name_for(relative_manifest_path: &str) -> String {
    let path = relative_manifest_path.replace('\\', "/");
    let path = path.trim_start_matches('/');
    strip_suffix_ci(path, SUFFIX).unwrap_or(path).to_string()
}

/// What to show in the Library. The manifest's own name is meant for people;
/// the file name is the fallback when a manifest has none.
pub fn display_name_for(manifest_name: &str, relative_manifest_path: &str) -> String {
    let name = trimmed(manifest_name);
    if !name.is_empty() {
        return name.to_string();
    }
    let item = item_name_for(relative_manifest_path);
    match item.rfind('/') {
        Some(slash) => item[slash + 1..].to_string(),
        None => item,
    }
}

#[cfg(test)]
mod tests;
