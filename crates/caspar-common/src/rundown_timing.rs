//! `Common/RundownTiming.h`: how long a rundown runs, how much is left from the
//! selected item, and whether it will finish before a hard-out time the
//! operator types.
//!
//! The user's choices (2026-09-23): a bar under each rundown, back-timed to a
//! hard-out time of day, saved with the rundown.
//!
//! What an item counts:
//!   - a movie or audio clip: its Length setting if one is set, otherwise the
//!     clip's own length from the Library, less where it starts (Seek);
//!   - any other item: its Duration setting, if it has one;
//!   - a group: its own Duration, if one is typed - the planned length of the
//!     segment - otherwise the sum of what is in it;
//!   - a disabled item, and everything in a disabled group: nothing.
//!
//! The arithmetic is here; the rundown's timing bar walks the rundown.

/// Seconds in a day.
pub const DAY: i32 = 24 * 60 * 60;

/// Whether a byte is `\s` as PCRE2 reads it without Unicode properties, which
/// is how `QRegularExpression` compiles by default.
fn is_pcre_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r')
}

/// Takes one to `max` ASCII digits from the front of `text`.
fn digits(text: &str, min: usize, max: usize) -> Option<(&str, &str)> {
    let count = text
        .bytes()
        .take(max)
        .take_while(u8::is_ascii_digit)
        .count();
    (count >= min).then(|| text.split_at(count))
}

/// `"21:00"`, `"21:00:00"` or `"9:05"` as seconds since midnight; `-1` when
/// empty or not a time of day.
///
/// The original's pattern is `^\s*(\d{1,2}):(\d{2})(?::(\d{2}))?\s*$`.
pub fn parse_hard_out(text: &str) -> i32 {
    // `$` also matches before a final newline, which `\s*` would take anyway.
    let body = text
        .trim_start_matches(is_pcre_space)
        .trim_end_matches(is_pcre_space);

    let Some((hours, rest)) = digits(body, 1, 2) else {
        return -1;
    };
    let Some(rest) = rest.strip_prefix(':') else {
        return -1;
    };
    let Some((minutes, rest)) = digits(rest, 2, 2) else {
        return -1;
    };
    let seconds = if rest.is_empty() {
        "0"
    } else {
        let Some(rest) = rest.strip_prefix(':') else {
            return -1;
        };
        match digits(rest, 2, 2) {
            Some((seconds, "")) => seconds,
            _ => return -1,
        }
    };

    let h: i32 = hours.parse().unwrap_or(0);
    let m: i32 = minutes.parse().unwrap_or(0);
    let s: i32 = seconds.parse().unwrap_or(0);
    if h > 23 || m > 59 || s > 59 {
        return -1;
    }

    h * 3600 + m * 60 + s
}

/// A time of day as `HH:MM:SS`, wrapped into one day.
pub fn format_time_of_day(seconds: i32) -> String {
    let seconds = ((seconds % DAY) + DAY) % DAY;
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        (seconds % 3600) / 60,
        seconds % 60
    )
}

/// `qRound64` for the non-negative values it is used on here: half away from
/// zero by adding a half and truncating, as Qt 6 does.
///
/// The `double` to `qint64` conversion is the one x86-64 builds of the
/// original make (`cvttsd2si`): a value out of range, infinity or NaN gives
/// `i64::MIN`, where Rust's `as` would saturate. So an infinite length shows
/// `0:00` as it does in the original's release builds.
pub(crate) fn q_round64(value: f64) -> i64 {
    let rounded = if value >= 0.0 {
        value + 0.5
    } else {
        value - 0.5
    };
    // 2^63: the first value past i64::MAX. NaN is in no range.
    const LIMIT: f64 = 9_223_372_036_854_775_808.0;
    if !(-LIMIT..LIMIT).contains(&rounded) {
        i64::MIN
    } else {
        rounded as i64
    }
}

/// `qMax(a, b)`: `(a < b) ? b : a`, so `qMax(0.0, NaN)` is `0.0`.
pub(crate) fn q_max(a: f64, b: f64) -> f64 {
    if a < b {
        b
    } else {
        a
    }
}

/// A length: `"4:05"` under an hour, `"1:04:05"` from an hour, `"0:00"` for
/// nothing.
pub fn format_length(seconds: f64) -> String {
    let total = q_round64(seconds).max(0);
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;

    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Seconds the show ends after the hard out: positive is over, negative under.
///
/// A hard out more than twelve hours behind now is taken to be tomorrow's, and
/// more than twelve hours ahead yesterday's, so 00:30 works for a show at
/// 23:00.
pub fn over_by(now_seconds: i32, remaining_seconds: f64, hard_out_seconds: i32) -> f64 {
    let mut hard_out = hard_out_seconds as f64;
    while hard_out < (now_seconds - DAY / 2) as f64 {
        hard_out += DAY as f64;
    }
    while hard_out > (now_seconds + DAY / 2) as f64 {
        hard_out -= DAY as f64;
    }

    (now_seconds as f64 + remaining_seconds) - hard_out
}

/// A clip: the Length setting in frames if set, otherwise the clip's length
/// less its Seek (also frames). Nothing when the frame rate is not known.
pub fn clip_seconds(
    clip_length_seconds: f64,
    seek_frames: i32,
    length_frames: i32,
    fps: f64,
) -> f64 {
    if length_frames > 0 {
        return if fps > 0.0 {
            length_frames as f64 / fps
        } else {
            0.0
        };
    }

    let seek = if fps > 0.0 && seek_frames > 0 {
        seek_frames as f64 / fps
    } else {
        0.0
    };
    q_max(0.0, clip_length_seconds - seek)
}

/// A Duration setting, in milliseconds or in frames by the client's setting.
pub fn duration_seconds(value: i32, in_milliseconds: bool, fps: f64) -> f64 {
    if value <= 0 {
        return 0.0;
    }
    if in_milliseconds {
        return value as f64 / 1000.0;
    }
    if fps > 0.0 {
        value as f64 / fps
    } else {
        0.0
    }
}

/// The hard out a saved rundown carries, if any, written in full; empty when
/// there is none or it is damaged.
///
/// The original's pattern is `<hardout>\s*([^<]*?)\s*</hardout>`, first match.
pub fn hard_out_in(rundown_xml: &str) -> String {
    const OPEN: &str = "<hardout>";
    const CLOSE: &str = "</hardout>";

    // The value cannot hold a '<', so a match is an opening tag followed by
    // anything but '<' and then the closing tag. Try each opening tag in turn.
    let mut from = 0;
    while let Some(found) = rundown_xml[from..].find(OPEN) {
        let start = from + found + OPEN.len();
        let rest = &rundown_xml[start..];
        let value_end = rest.find('<').unwrap_or(rest.len());
        if rest[value_end..].starts_with(CLOSE) {
            let value = rest[..value_end]
                .trim_start_matches(is_pcre_space)
                .trim_end_matches(is_pcre_space);
            let seconds = parse_hard_out(value);
            return if seconds < 0 {
                String::new()
            } else {
                format_time_of_day(seconds)
            };
        }
        from = start;
    }
    String::new()
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-rundowntiming.cpp`: hard-out times, over and
    //! under across midnight, clip and duration lengths, and what a saved
    //! rundown carries.

    use super::*;

    #[test]
    fn hard_out_times() {
        assert!(parse_hard_out("21:00") == 21 * 3600, "21:00");
        assert!(parse_hard_out("21:00:30") == 21 * 3600 + 30, "21:00:30");
        assert!(
            parse_hard_out(" 9:05 ") == 9 * 3600 + 5 * 60,
            "9:05, with spaces"
        );
        assert!(
            parse_hard_out("") == -1
                && parse_hard_out("24:00") == -1
                && parse_hard_out("21:60") == -1
                && parse_hard_out("nine") == -1,
            "nothing, or not a time of day, is no hard out"
        );
        assert!(
            format_time_of_day(21 * 3600 + 5) == "21:00:05",
            "a time of day is written in full"
        );
    }

    #[test]
    fn lengths() {
        assert!(
            format_length(0.0) == "0:00"
                && format_length(65.0) == "1:05"
                && format_length(3725.0) == "1:02:05",
            "lengths"
        );
        assert!(format_length(59.6) == "1:00", "rounded to the second");
    }

    /// `qRound64` of a length past `qint64` gives `INT64_MIN` on the
    /// original's x86-64 builds, which `qMax(0, ...)` shows as nothing.
    #[test]
    fn a_length_out_of_range_shows_nothing_as_on_x86() {
        for seconds in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN, 1e19, -1e19] {
            assert!(format_length(seconds) == "0:00", "{seconds}");
        }
        assert!(format_length(9.2e18) == "2555555555555555:33:20");
    }

    #[test]
    fn over_and_under() {
        let now = 20 * 3600; // 20:00:00
        assert!(
            over_by(now, (30 * 60) as f64, 21 * 3600) == (-30 * 60) as f64,
            "ends 20:30 for a 21:00 hard out: 30 minutes under"
        );
        assert!(
            over_by(now, (75 * 60) as f64, 21 * 3600) == (15 * 60) as f64,
            "ends 21:15: 15 minutes over"
        );
        assert!(
            over_by(23 * 3600, (20 * 60) as f64, 30 * 60) == (-70 * 60) as f64,
            "a 00:30 hard out at 23:00 is tonight's, not this morning's"
        );
        assert!(
            over_by(30 * 60, (10 * 60) as f64, 23 * 3600 + 50 * 60) == (50 * 60) as f64,
            "and a 23:50 hard out at 00:30 was yesterday's"
        );
    }

    #[test]
    fn clip_and_duration_lengths() {
        assert!(
            clip_seconds(120.0, 0, 0, 50.0) == 120.0,
            "a clip runs its own length"
        );
        assert!(
            clip_seconds(120.0, 500, 0, 50.0) == 110.0,
            "less where it starts"
        );
        assert!(
            clip_seconds(120.0, 0, 1500, 50.0) == 30.0,
            "or the Length set on it"
        );
        assert!(
            clip_seconds(120.0, 0, 1500, 0.0) == 0.0,
            "a Length without a frame rate counts nothing, rather than a guess"
        );
        assert!(
            clip_seconds(10.0, 1000, 0, 50.0) == 0.0,
            "a seek past the end counts nothing, not less than nothing"
        );

        assert!(
            duration_seconds(5000, true, 0.0) == 5.0,
            "a duration in milliseconds"
        );
        assert!(
            duration_seconds(250, false, 50.0) == 5.0,
            "a duration in frames"
        );
        assert!(
            duration_seconds(0, true, 50.0) == 0.0 && duration_seconds(250, false, 0.0) == 0.0,
            "no duration, or no frame rate, is nothing"
        );
    }

    #[test]
    fn what_a_saved_rundown_carries() {
        assert!(
            hard_out_in(
                "<items><allowremotetriggering>false</allowremotetriggering><hardout>21:00:00</hardout><item/></items>"
            ) == "21:00:00",
            "a saved hard out is read back"
        );
        assert!(
            hard_out_in("<items><hardout>9:5</hardout></items>").is_empty(),
            "a damaged one is ignored"
        );
        assert!(
            hard_out_in("<items><item/></items>").is_empty(),
            "and a rundown without one has none"
        );
    }
}
