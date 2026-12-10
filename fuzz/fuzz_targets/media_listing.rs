//! `CLS` lines as the server lists them: the MediaListing line parser, the
//! field readers, the display formatters, and the sort orders.
//!
//! Sorting matters on its own: `slice::sort_by` may panic when the comparator
//! is not a total order, so every `SortBy` is checked for antisymmetry and
//! then used to sort the parsed lines.
#![no_main]

use caspar_common::media_listing::{self, SortBy};
use chrono::NaiveDate;
use libfuzzer_sys::fuzz_target;
use std::cmp::Ordering;

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let mut entries = Vec::new();
    for line in text.split('\n') {
        let entry = media_listing::parse_line(line);
        let _ = media_listing::format_size(entry.size_bytes);
        let _ = media_listing::format_date(&entry.timestamp);
        let _ = media_listing::format_date_relative_to(
            &entry.timestamp,
            NaiveDate::from_ymd_opt(2026, 12, 10).unwrap(),
        );
        let _ = media_listing::ms_from_timecode(line);
        let _ = media_listing::fps_from(line);
        let _ = media_listing::date_from(line);
        let mut words = line.split(' ');
        if let (Some(frames), Some(timebase)) = (words.next(), words.next()) {
            let _ = media_listing::duration_from(frames, timebase);
        }
        entries.push(entry);
    }

    for sort in [
        SortBy::Newest,
        SortBy::Largest,
        SortBy::Longest,
        SortBy::Name,
    ] {
        for a in &entries {
            for b in &entries {
                let forward = media_listing::ordering(a, b, sort);
                let backward = media_listing::ordering(b, a, sort);
                assert_eq!(forward, backward.reverse(), "{sort:?} is not antisymmetric");
            }
            assert_eq!(media_listing::ordering(a, a, sort), Ordering::Equal);
        }
        let mut sorted = entries.clone();
        sorted.sort_by(|a, b| media_listing::ordering(a, b, sort));
    }
});
