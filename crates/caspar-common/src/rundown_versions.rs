//! `Common/RundownVersions.h`: the last saves of a rundown, kept beside it
//! (build 300).
//!
//! Each save that changes the file keeps what was there before, in a folder
//! next to the rundown named after it:
//!
//! ```text
//! Show.xml
//! Show.xml versions\Show 2026-11-16 143205.xml
//! ```
//!
//! The newest ten are kept; File > Rundown Versions... lists them to open or
//! put back. Only files named the way this writes them are ever counted or
//! removed - anything else someone puts in that folder is left alone. Autosave
//! covers a crash; this covers an edit that should not have been saved.
//!
//! Times are local wall-clock times, as the original's `QDateTime`s are.

use chrono::{NaiveDate, NaiveDateTime};

/// How many versions are kept.
pub const KEEP: usize = 10;

/// The folder the versions go in: beside the rundown, named after it.
pub fn folder_for(rundown_path: &str) -> String {
    format!("{rundown_path} versions")
}

/// `QFileInfo::completeBaseName()` of the rundown.
pub fn base_name(rundown_path: &str) -> &str {
    qtcompat::file_info::complete_base_name(rundown_path)
}

/// The file name a version saved at `when` gets.
pub fn version_name(rundown_path: &str, when: NaiveDateTime) -> String {
    format!(
        "{} {}.xml",
        base_name(rundown_path),
        when.format("%Y-%m-%d %H%M%S")
    )
}

/// When a version file was saved, from its name; `None` when it is not one of
/// this rundown's versions.
pub fn version_time(rundown_path: &str, file_name: &str) -> Option<NaiveDateTime> {
    let prefix = format!("{} ", base_name(rundown_path));
    if !file_name.starts_with(&prefix)
        || !qtcompat::string::ends_with_case_insensitive(file_name, ".xml")
    {
        return None;
    }
    // Nothing but ".xml" in any case folds to ".xml", so the suffix is four
    // ASCII bytes and the stamp lies between it and the prefix.
    let stamp_end = file_name.len().checked_sub(4)?;
    if stamp_end < prefix.len() || !file_name.is_char_boundary(stamp_end) {
        return None;
    }
    let stamp = &file_name[prefix.len()..stamp_end];
    parse_stamp(stamp)
}

/// `^\d{4}-\d\d-\d\d \d{6}$` and then `QDateTime::fromString(stamp,
/// "yyyy-MM-dd HHmmss")`. A stamp that ends in a newline gets past the
/// pattern (`$` matches before one) but not past `fromString`, so it is no
/// time either way.
fn parse_stamp(stamp: &str) -> Option<NaiveDateTime> {
    let bytes = stamp.as_bytes();
    let shape = b"dddd-dd-dd dddddd";
    if bytes.len() != shape.len() {
        return None;
    }
    for (&byte, &want) in bytes.iter().zip(shape.iter()) {
        let fits = if want == b'd' {
            byte.is_ascii_digit()
        } else {
            byte == want
        };
        if !fits {
            return None;
        }
    }

    let number = |range: std::ops::Range<usize>| -> u32 { stamp[range].parse().unwrap_or(0) };
    let year = number(0..4) as i32;
    // QDate has no year 0.
    if year == 0 {
        return None;
    }
    let date = NaiveDate::from_ymd_opt(year, number(5..7), number(8..10))?;
    let time = chrono::NaiveTime::from_hms_opt(number(11..13), number(13..15), number(15..17))?;
    Some(NaiveDateTime::new(date, time))
}

/// This rundown's versions among a folder's file names, newest first.
pub fn versions_among<S: AsRef<str>>(rundown_path: &str, file_names: &[S]) -> Vec<String> {
    let mut versions: Vec<(NaiveDateTime, String)> = file_names
        .iter()
        .filter_map(|name| {
            let name = name.as_ref();
            version_time(rundown_path, name).map(|time| (time, name.to_string()))
        })
        .collect();
    // The original's std::sort leaves two names with the same time in no
    // particular order; a stable sort keeps them in the folder's order.
    versions.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
    versions.into_iter().map(|(_, name)| name).collect()
}

/// The versions past the newest `keep`, to be removed.
pub fn beyond_kept<S: AsRef<str>>(
    rundown_path: &str,
    file_names: &[S],
    keep: usize,
) -> Vec<String> {
    let mut versions = versions_among(rundown_path, file_names);
    let keep = keep.min(versions.len());
    versions.split_off(keep)
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-rundownversions.cpp`: naming, recognising,
    //! keeping ten.

    use super::*;
    use chrono::{Duration, NaiveDate};

    const RUNDOWN: &str = "D:/Shows/Late Show.xml";

    fn when() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, 16)
            .unwrap()
            .and_hms_opt(14, 32, 5)
            .unwrap()
    }

    #[test]
    fn naming_and_recognising() {
        assert!(
            folder_for(RUNDOWN) == "D:/Shows/Late Show.xml versions",
            "the folder sits beside the rundown, named after it"
        );
        assert!(
            version_name(RUNDOWN, when()) == "Late Show 2026-11-16 143205.xml",
            "a version is named by the rundown and the second it was kept"
        );
        assert!(
            version_time(RUNDOWN, &version_name(RUNDOWN, when())) == Some(when()),
            "and the time reads back from the name"
        );
        assert!(
            version_time(RUNDOWN, "Late Show notes.xml").is_none()
                && version_time(RUNDOWN, "Other 2026-11-16 143205.xml").is_none()
                && version_time(RUNDOWN, "Late Show 2026-11-16 143205.txt").is_none(),
            "anything else in the folder is not a version"
        );
    }

    #[test]
    fn keeping_ten() {
        let mut names: Vec<String> = (0..13)
            .map(|i| version_name(RUNDOWN, when() - Duration::seconds(60 * i)))
            .collect();
        names.push("Late Show notes.xml".into());
        names.push("readme.txt".into());

        let versions = versions_among(RUNDOWN, &names);
        assert!(
            versions.len() == 13 && versions[0] == version_name(RUNDOWN, when()),
            "the versions, newest first"
        );

        let gone = beyond_kept(RUNDOWN, &names, KEEP);
        assert!(
            gone.len() == 3
                && *gone.last().unwrap()
                    == version_name(RUNDOWN, when() - Duration::seconds(60 * 12)),
            "past the newest ten, the oldest three go"
        );
        assert!(
            !gone
                .iter()
                .any(|g| g == "Late Show notes.xml" || g == "readme.txt"),
            "and nothing that is not a version"
        );
        assert!(
            beyond_kept(RUNDOWN, &names[0..4], KEEP).is_empty(),
            "four versions: none go"
        );
    }

    #[test]
    fn a_stamp_must_be_a_real_time() {
        assert!(version_time(RUNDOWN, "Late Show 2026-02-30 143205.xml").is_none());
        assert!(version_time(RUNDOWN, "Late Show 2026-11-16 246000.xml").is_none());
        assert!(version_time(RUNDOWN, "Late Show 0000-11-16 143205.xml").is_none());
        assert!(version_time(RUNDOWN, "Late Show 2026-11-16 143205.XML").is_some());
    }
}
