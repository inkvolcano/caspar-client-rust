//! Ported from `tools/test-medialisting.cpp`, check for check, with its wording.

use super::*;

fn ordered(mut entries: Vec<Entry>, sort: SortBy) -> Vec<Entry> {
    entries.sort_by(|l, r| ordering(l, r, sort));
    entries
}

fn make(name: &str, size: i64, stamp: &str, duration_ms: i64) -> Entry {
    Entry {
        name: name.into(),
        kind: "MOVIE".into(),
        size_bytes: size,
        timestamp: stamp.into(),
        duration_ms,
        fps: 0.0,
    }
}

#[test]
fn a_real_line_is_read_whole() {
    let entry = parse_line("\"AMB\"  MOVIE  6445960 20121101160514 643 1/60");
    assert_eq!(entry.name, "AMB", "the name");
    assert_eq!(entry.kind, "MOVIE", "the type");
    assert_eq!(
        entry.size_bytes, 6445960,
        "the size in bytes, which used to be discarded"
    );
    assert_eq!(
        entry.timestamp, "20121101160514",
        "the timestamp, which used to be discarded"
    );
    assert_eq!(entry.duration_ms, 10717, "the length in milliseconds");
    assert!(entry.is_valid(), "and the row is usable");
}

#[test]
fn a_name_with_spaces_survives() {
    let entry = parse_line("\"OPENER FINAL v2\"  MOVIE  123456 20240301093000 250 1/25");
    assert_eq!(
        entry.name, "OPENER FINAL v2",
        "a name with spaces is kept whole"
    );
    assert_eq!(entry.kind, "MOVIE", "and the fields after it still line up");
    assert_eq!(entry.size_bytes, 123456, "including the size");
}

#[test]
fn a_name_in_a_folder_is_normalised() {
    let entry = parse_line("\"SHOW\\STING\"  MOVIE  100 20240301093000 25 1/25");
    assert_eq!(
        entry.name, "SHOW/STING",
        "backslashes become the separator the rest of the client uses"
    );
}

#[test]
fn the_timebase_is_read_the_way_ffmpeg_writes_it() {
    let ntsc = parse_line("\"HOOLOOVOO\"  MOVIE  1111111 20121101150514 2997 100/2997");
    assert_eq!(
        ntsc.duration_ms, 100000,
        "29.97 fps is read as 29.97, not as its reciprocal"
    );
    let pal = parse_line("\"CG1080I50\"  MOVIE  6159792 20121101150514 250 1/25");
    assert_eq!(
        pal.duration_ms, 10000,
        "and 25 fps gives ten seconds for 250 frames"
    );
}

#[test]
fn the_rate_comes_out_with_the_length() {
    let pal = parse_line("\"CG1080I50\"  MOVIE  6159792 20121101150514 250 1/25");
    assert!((pal.fps - 25.0).abs() < 0.001, "25 fps comes out of 1/25");
    let ntsc = parse_line("\"NTSC\"  MOVIE  100 20121101150514 2997 100/2997");
    assert!((ntsc.fps - 29.97).abs() < 0.01, "and 29.97 out of 100/2997");
    let sixty = parse_line("\"AMB\"  MOVIE  6445960 20121101160514 643 1/60");
    assert!((sixty.fps - 60.0).abs() < 0.001, "and 60 out of 1/60");

    let still = parse_line("\"LOGO\"  STILL  45210 20240101120000");
    assert_eq!(still.fps, 0.0, "a row with no rate reports none");

    let junk = parse_line("\"X\"  MOVIE  1 20240101120000 25 notafraction");
    assert_eq!(
        junk.fps, 0.0,
        "and neither does a timebase that is not a fraction"
    );
    assert!(!junk.has_duration(), "which also means no length");

    assert_eq!(fps_from("0/25"), 0.0, "a zero numerator is not a rate");
    assert_eq!(fps_from("1/0"), 0.0, "and neither is a zero denominator");
    assert_eq!(fps_from(""), 0.0, "and neither is nothing at all");

    assert!(
        (pal.duration_ms as f64 / 1000.0 * pal.fps - 250.0).abs() < 0.5,
        "the length and the rate multiply back to the frame count"
    );
}

#[test]
fn a_missing_field_is_missing_rather_than_zero() {
    let still = parse_line("\"LOGO\"  STILL  45210 20240101120000");
    assert_eq!(still.name, "LOGO", "a short line still gives a name");
    assert_eq!(still.kind, "STILL", "and a type");
    assert_eq!(still.size_bytes, 45210, "and a size");
    assert!(
        !still.has_duration(),
        "but no length, rather than a length of zero"
    );
    assert_eq!(still.duration_ms, UNKNOWN, "which is unknown, not 0");

    let bare = parse_line("\"THING\"  STILL");
    assert!(bare.is_valid(), "a name and a type alone is still a row");
    assert!(!bare.has_size(), "with an unknown size");
    assert!(!bare.has_duration(), "and an unknown length");
}

#[test]
fn rubbish_is_refused_rather_than_guessed_at() {
    let entry = parse_line("\"HOOLOOVOO\"  MOVIE  1111111 22222222222222 333 100/2997");
    assert_eq!(entry.name, "HOOLOOVOO", "the name is still read");
    assert_eq!(entry.size_bytes, 1111111, "and the size");
    assert!(
        entry.timestamp.is_empty(),
        "but a timestamp that is not a date is no timestamp at all"
    );

    assert!(
        date_from("22222222222222").is_none(),
        "and it is not a valid date"
    );
    assert!(
        date_from("2024030109300").is_none(),
        "nor is a thirteen-digit one"
    );
    assert!(date_from("2024-03-01T09:30").is_none(), "nor an ISO one");
    assert!(date_from("20240301093000").is_some(), "a real one is");
}

#[test]
fn a_line_that_is_not_a_listing_is_not_a_row() {
    assert!(!parse_line("").is_valid(), "an empty line is not a row");
    assert!(
        !parse_line("201 CLS OK").is_valid(),
        "and neither is a response header"
    );
    assert!(
        !parse_line("\"unterminated MOVIE 1").is_valid(),
        "and neither is a name with no closing quote"
    );
    assert!(
        !parse_line("\"\"  MOVIE  1 20240101120000").is_valid(),
        "and an empty name is not a row either"
    );
}

#[test]
fn a_negative_or_junk_size_is_unknown() {
    let junk = parse_line("\"X\"  MOVIE  notanumber 20240101120000 25 1/25");
    assert!(!junk.has_size(), "a size that is not a number is unknown");
    assert_eq!(
        junk.duration_ms, 1000,
        "and the fields after it are still read"
    );
    let negative = parse_line("\"X\"  MOVIE  -5 20240101120000 25 1/25");
    assert!(!negative.has_size(), "and so is a negative one");
}

#[test]
fn a_timecode_reads_back_into_milliseconds() {
    assert_eq!(ms_from_timecode("00:00:10:00"), 10000, "ten seconds");
    assert_eq!(
        ms_from_timecode("00:01:30:12"),
        90000,
        "a minute and a half"
    );
    assert_eq!(ms_from_timecode("01:00:00:00"), 3600000, "an hour");
    assert_eq!(
        ms_from_timecode("00:00:00:00"),
        0,
        "and nothing is zero, not unknown"
    );
    assert_eq!(
        ms_from_timecode("00:01:30.12"),
        90000,
        "drop-frame notation reads the same"
    );
    assert_eq!(
        ms_from_timecode(""),
        UNKNOWN,
        "an empty timecode is unknown"
    );
    assert_eq!(ms_from_timecode("--"), UNKNOWN, "and so is rubbish");
    assert_eq!(
        ms_from_timecode("12:34"),
        UNKNOWN,
        "and so is a partial one"
    );
    assert_eq!(
        ms_from_timecode("aa:bb:cc:dd"),
        UNKNOWN,
        "and so are letters"
    );
    assert!(
        ms_from_timecode("00:02:00:00") > ms_from_timecode("00:01:59:24"),
        "two minutes is longer than one fifty-nine and change"
    );
}

#[test]
fn name_is_what_it_always_was() {
    let sorted = ordered(
        vec![
            make("zulu", 1, "20240101120000", 1000),
            make("alpha", 9, "20240301120000", 9000),
            make("Mike", 5, "20240201120000", 5000),
        ],
        SortBy::Name,
    );
    assert_eq!(sorted[0].name, "alpha", "name order is alphabetical");
    assert_eq!(
        sorted[1].name, "Mike",
        "and case does not split the list in two"
    );
    assert_eq!(sorted[2].name, "zulu", "as it would if it compared by byte");
}

#[test]
fn newest_puts_the_clip_that_just_landed_first() {
    let sorted = ordered(
        vec![
            make("old", 1, "20200101120000", 1000),
            make("newest", 1, "20240601093000", 1000),
            make("middle", 1, "20220301120000", 1000),
        ],
        SortBy::Newest,
    );
    assert_eq!(sorted[0].name, "newest", "the most recent file is first");
    assert_eq!(sorted[1].name, "middle", "then the next");
    assert_eq!(sorted[2].name, "old", "then the oldest");
}

#[test]
fn largest_and_longest_put_the_big_ones_first() {
    let entries = vec![
        make("small", 100, "20240101120000", 1000),
        make("huge", 900000, "20240101120000", 500),
        make("medium", 5000, "20240101120000", 90000),
    ];
    let by_size = ordered(entries.clone(), SortBy::Largest);
    assert_eq!(by_size[0].name, "huge", "the largest file is first");
    assert_eq!(by_size[2].name, "small", "and the smallest last");
    let by_length = ordered(entries, SortBy::Longest);
    assert_eq!(by_length[0].name, "medium", "the longest item is first");
    assert_eq!(
        by_length[2].name, "huge",
        "regardless of how big its file is"
    );
}

#[test]
fn unknown_always_sorts_last() {
    let by_size = ordered(
        vec![
            make("nosize", UNKNOWN, "20240101120000", 1000),
            make("tiny", 1, "20240101120000", 1000),
            make("big", 900000, "20240101120000", 1000),
        ],
        SortBy::Largest,
    );
    assert_eq!(by_size[0].name, "big", "the known sizes come first");
    assert_eq!(by_size[1].name, "tiny", "in order");
    assert_eq!(
        by_size[2].name, "nosize",
        "and the unknown one is last, not first"
    );

    let undated = vec![
        make("nodate", 1, "", 1000),
        make("dated", 1, "20200101120000", 1000),
    ];
    assert_eq!(
        ordered(undated, SortBy::Newest)[1].name,
        "nodate",
        "and an undated file sorts after every dated one, however old"
    );

    let unmeasured = vec![
        make("nolength", 1, "20240101120000", UNKNOWN),
        make("brief", 1, "20240101120000", 1),
    ];
    assert_eq!(
        ordered(unmeasured, SortBy::Longest)[1].name,
        "nolength",
        "and one of unknown length after the briefest known one"
    );
}

#[test]
fn ties_fall_back_to_the_name() {
    let entries = vec![
        make("charlie", 500, "20240101120000", 1000),
        make("alpha", 500, "20240101120000", 1000),
        make("bravo", 500, "20240101120000", 1000),
    ];
    for by in SortBy::ALL {
        let sorted = ordered(entries.clone(), by);
        assert_eq!(
            sorted[0].name,
            "alpha",
            "under {}, equal rows fall back to the name",
            by.label()
        );
        assert_eq!(
            sorted[2].name,
            "charlie",
            "under {}, all the way down",
            by.label()
        );
    }
}

#[test]
fn every_unknown_is_a_stable_order_too() {
    let entries = vec![
        make("zulu", UNKNOWN, "", UNKNOWN),
        make("alpha", UNKNOWN, "", UNKNOWN),
    ];
    assert_eq!(
        ordered(entries.clone(), SortBy::Largest)[0].name,
        "alpha",
        "two unknowns are still ordered by name"
    );
    assert_eq!(
        ordered(entries, SortBy::Newest)[0].name,
        "alpha",
        "under every sort"
    );
}

#[test]
fn the_stored_key_round_trips() {
    for sort in SortBy::ALL {
        assert_eq!(
            SortBy::from_key(sort.to_key()),
            sort,
            "\"{}\" survives the round trip",
            sort.to_key()
        );
        assert!(
            !sort.label().is_empty(),
            "\"{}\" has something to show in the menu",
            sort.to_key()
        );
    }
    assert_eq!(
        SortBy::from_key("rating"),
        SortBy::Name,
        "an unrecognised key falls back to name"
    );
    assert_eq!(
        SortBy::from_key(""),
        SortBy::Name,
        "and so does an empty one"
    );
    assert_eq!(
        SortBy::from_key("  NEWEST  "),
        SortBy::Newest,
        "and a key is not case or whitespace sensitive"
    );
}

#[test]
fn sizes_read_as_sizes() {
    assert_eq!(format_size(0), "0 B", "zero bytes");
    assert_eq!(format_size(512), "512 B", "bytes stay bytes");
    assert_eq!(
        format_size(6445960),
        "6.1 MB",
        "the AMB clip from the documentation"
    );
    assert_eq!(format_size(1024 * 1024 * 1024 * 3), "3.0 GB", "gigabytes");
    assert_eq!(
        format_size(UNKNOWN),
        "",
        "and an unknown size shows nothing rather than a wrong number"
    );
    assert!(
        format_size(999999999999).len() <= 8,
        "even a very large size fits a narrow column"
    );
}

#[test]
fn dates_read_as_dates() {
    assert_eq!(
        format_date("20240301093000"),
        "2024-03-01 09:30",
        "an older file shows its date"
    );
    assert_eq!(
        format_date("22222222222222"),
        "",
        "and rubbish shows nothing rather than a wrong date"
    );
    assert_eq!(format_date(""), "", "and so does an absent one");
    let today = Local::now().date_naive().format("%Y%m%d").to_string() + "143000";
    assert_eq!(
        format_date(&today),
        "14:30",
        "a file from today shows the time"
    );
}

#[test]
fn qdate_has_no_year_zero() {
    assert!(date_from("00000101000000").is_none());
    assert!(
        date_from("20240230120000").is_none(),
        "nor a thirtieth of February"
    );
    assert!(date_from("20240301240000").is_none(), "nor hour 24");
}
