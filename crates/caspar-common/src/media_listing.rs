//! `Common/MediaListing.h`: reading what a server says it has, and ordering it.
//!
//! CLS answers with one line per file:
//!
//! ```text
//! "AMB"  MOVIE  6445960 20121101160514 643 1/60
//! ```
//!
//! which is name, type, size in bytes, when it was written, length in frames,
//! and the frame rate as a fraction. Three things about the parsing matter:
//!
//! * Names contain spaces, and the quotes are the only thing separating the
//!   name from the fields.
//! * Trailing fields go missing. Every field is optional, and an absent one is
//!   absent rather than zero: a clip of unknown length is not a clip of length
//!   zero, and sorting has to put it somewhere deliberate.
//! * The date is the file's own timestamp, as sent.

use std::cmp::Ordering;

use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, NaiveTime};

/// A missing number, kept distinct from zero.
pub const UNKNOWN: i64 = -1;

/// One line of a `CLS` reply: a media file on the server.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Name, as the server lists it.
    pub name: String,
    /// Media type as the server names it (`MOVIE`, `STILL`, `AUDIO`).
    pub kind: String,
    /// File size, in bytes.
    pub size_bytes: i64,
    /// As sent, `YYYYMMDDhhmmss`, or empty when the server sent no real date.
    pub timestamp: String,
    /// Length, in milliseconds.
    pub duration_ms: i64,
    /// Kept because the Library still shows a timecode, and building one needs
    /// the rate as well as the length. Zero when there is none.
    pub fps: f64,
}

impl Default for Entry {
    fn default() -> Self {
        Entry {
            name: String::new(),
            kind: String::new(),
            size_bytes: UNKNOWN,
            timestamp: String::new(),
            duration_ms: UNKNOWN,
            fps: 0.0,
        }
    }
}

impl Entry {
    /// Whether it is valid.
    pub fn is_valid(&self) -> bool {
        !self.name.is_empty()
    }
    /// Whether the server sent a size.
    pub fn has_size(&self) -> bool {
        self.size_bytes >= 0
    }
    /// Whether the server sent a length.
    pub fn has_duration(&self) -> bool {
        self.duration_ms >= 0
    }
}

/// The name is whatever sits between the first pair of quotes, with Windows
/// separators turned into the forward slashes the rest of the client uses.
pub fn name_from(line: &str) -> String {
    let Some(open) = line.find('"') else {
        return String::new();
    };
    let Some(close_rel) = line[open + 1..].find('"') else {
        return String::new();
    };
    line[open + 1..open + 1 + close_rel].replace('\\', "/")
}

/// `"20121101160514"` as a date. Anything that is not fourteen digits making a
/// real date is no date at all - CasparCG's own documentation has a line
/// reading `22222222222222`.
pub fn date_from(stamp: &str) -> Option<NaiveDateTime> {
    // QString::length counts UTF-16 units; every digit QDateTime will accept is
    // ASCII, so a 14-byte all-ASCII-digit string is the only thing that parses.
    if stamp.len() != 14 || !stamp.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n = |range: std::ops::Range<usize>| stamp[range].parse::<u32>().ok();
    let year = n(0..4)? as i32;
    // QDate has no year zero.
    if year == 0 {
        return None;
    }
    let date = NaiveDate::from_ymd_opt(year, n(4..6)?, n(6..8)?)?;
    let time = NaiveTime::from_hms_opt(n(8..10)?, n(10..12)?, n(12..14)?)?;
    Some(NaiveDateTime::new(date, time))
}

/// A timebase fraction as frames per second. The fraction is written the way
/// ffmpeg writes it - `1/25` is twenty-five frames a second, `100/2997` is
/// 29.97 - so the numerator is the one that goes on the bottom.
pub fn fps_from(timebase: &str) -> f64 {
    let parts: Vec<&str> = timebase.split('/').collect();
    if parts.len() != 2 {
        return 0.0;
    }
    let (Some(numerator), Some(denominator)) =
        (qtcompat::to_double(parts[0]), qtcompat::to_double(parts[1]))
    else {
        return 0.0;
    };
    // "nan" parses as a number. The original lets it through to a NaN rate,
    // which every caller then treats as no rate and no length; refusing it
    // here gives the same answer without carrying a NaN around.
    if numerator.is_nan() || denominator.is_nan() || numerator <= 0.0 || denominator <= 0.0 {
        return 0.0;
    }
    denominator / numerator
}

/// Frames and a timebase as milliseconds, rounded half up.
pub fn duration_from(frames: &str, timebase: &str) -> i64 {
    let Some(frame_count) = qtcompat::to_long_long(frames) else {
        return UNKNOWN;
    };
    if frame_count < 0 {
        return UNKNOWN;
    }
    let fps = fps_from(timebase);
    if fps <= 0.0 {
        return UNKNOWN;
    }
    ((frame_count as f64 / fps) * 1000.0 + 0.5) as i64
}

/// `QString::trimmed`: Unicode whitespace off both ends.
fn qt_trimmed(s: &str) -> &str {
    s.trim_matches(char::is_whitespace)
}

/// `split(QRegularExpression("\\s+"), Qt::SkipEmptyParts)`. Without the
/// Unicode-properties option PCRE's `\s` is ASCII whitespace only.
fn split_ascii_whitespace_runs(s: &str) -> Vec<&str> {
    s.split([' ', '\t', '\n', '\x0B', '\x0C', '\r'])
        .filter(|part| !part.is_empty())
        .collect()
}

/// Parses one line of a `CLS` reply.
pub fn parse_line(line: &str) -> Entry {
    let mut entry = Entry {
        name: name_from(line),
        ..Entry::default()
    };
    if entry.name.is_empty() {
        return entry;
    }

    // Everything after the closing quote is fields, separated by runs of
    // whitespace that the server is not consistent about.
    let open = line
        .find('"')
        .expect("a name was found, so there is a quote");
    let close = open + 1 + line[open + 1..].find('"').expect("and a closing one");
    let fields = split_ascii_whitespace_runs(qt_trimmed(&line[close + 1..]));

    if fields.is_empty() {
        return entry;
    }

    entry.kind = fields[0].to_string();

    if fields.len() > 1 {
        if let Some(size) = qtcompat::to_long_long(fields[1]) {
            if size >= 0 {
                entry.size_bytes = size;
            }
        }
    }

    if fields.len() > 2 && date_from(fields[2]).is_some() {
        // Kept as sent rather than as a date: it goes into the database as text.
        entry.timestamp = fields[2].to_string();
    }

    if fields.len() > 4 {
        entry.duration_ms = duration_from(fields[3], fields[4]);
        entry.fps = fps_from(fields[4]);
    }

    entry
}

/// Reading a timecode back into milliseconds, for sorting by length. Frames
/// are ignored: without the rate they cannot become time, and a frame is far
/// below anything that decides an ordering.
pub fn ms_from_timecode(timecode: &str) -> i64 {
    if timecode.is_empty() {
        return UNKNOWN;
    }
    let normalised = timecode.replace('.', ":");
    let parts: Vec<&str> = normalised.split(':').collect();
    if parts.len() < 3 {
        return UNKNOWN;
    }
    let (Some(hours), Some(minutes), Some(seconds)) = (
        qtcompat::to_long_long(parts[0]),
        qtcompat::to_long_long(parts[1]),
        qtcompat::to_long_long(parts[2]),
    ) else {
        return UNKNOWN;
    };
    if hours < 0 || minutes < 0 || seconds < 0 {
        return UNKNOWN;
    }
    // Wrapping, as the original's qint64 arithmetic does on every platform
    // it builds for: a stored timecode such as "9223372036854775807:0:0:0"
    // panicked a debug build here (found by the Library differential test,
    // work item 366).
    hours
        .wrapping_mul(60)
        .wrapping_add(minutes)
        .wrapping_mul(60)
        .wrapping_add(seconds)
        .wrapping_mul(1000)
}

// ------------------------------------------------------------------ sorting --

/// How the media list is sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    /// By name.
    Name,
    /// Newest first.
    Newest,
    /// Largest first.
    Largest,
    /// Longest first.
    Longest,
}

impl SortBy {
    /// Every order, as offered in the menu.
    pub const ALL: [SortBy; 4] = [
        SortBy::Name,
        SortBy::Newest,
        SortBy::Largest,
        SortBy::Longest,
    ];

    /// Stored in the database, so these strings cannot change without a
    /// migration.
    pub fn to_key(self) -> &'static str {
        match self {
            SortBy::Newest => "newest",
            SortBy::Largest => "largest",
            SortBy::Longest => "longest",
            SortBy::Name => "name",
        }
    }

    /// An unrecognised key is Name, not an error: an older or newer build may
    /// have written it.
    pub fn from_key(key: &str) -> SortBy {
        match qt_trimmed(key).to_lowercase().as_str() {
            "newest" => SortBy::Newest,
            "largest" => SortBy::Largest,
            "longest" => SortBy::Longest,
            _ => SortBy::Name,
        }
    }

    /// Label shown to the user.
    pub fn label(self) -> &'static str {
        match self {
            SortBy::Newest => "Newest first",
            SortBy::Largest => "Largest first",
            SortBy::Longest => "Longest first",
            SortBy::Name => "Name",
        }
    }
}

/// Case-insensitive, then case-sensitive so that names identical but for case
/// still have one stable order.
pub fn compare_names(left: &str, right: &str) -> Ordering {
    qtcompat::compare_case_insensitive(left, right)
        .then_with(|| qtcompat::compare_utf16(left, right))
}

/// The original's `lessThan`. Unknown sorts last under every order, and ties
/// fall back to the name.
pub fn less_than(left: &Entry, right: &Entry, sort: SortBy) -> bool {
    match sort {
        SortBy::Newest => {
            let left_has = !left.timestamp.is_empty();
            let right_has = !right.timestamp.is_empty();
            if left_has != right_has {
                return left_has;
            }
            // Fourteen ASCII digits compare as dates when compared as text.
            if left_has && left.timestamp != right.timestamp {
                return qtcompat::compare_utf16(&left.timestamp, &right.timestamp)
                    == Ordering::Greater;
            }
        }
        SortBy::Largest => {
            if left.has_size() != right.has_size() {
                return left.has_size();
            }
            if left.has_size() && left.size_bytes != right.size_bytes {
                return left.size_bytes > right.size_bytes;
            }
        }
        SortBy::Longest => {
            if left.has_duration() != right.has_duration() {
                return left.has_duration();
            }
            if left.has_duration() && left.duration_ms != right.duration_ms {
                return left.duration_ms > right.duration_ms;
            }
        }
        SortBy::Name => {}
    }
    compare_names(&left.name, &right.name) == Ordering::Less
}

/// A total order built from [`less_than`], for `sort_by` (which is stable, as
/// the original's `std::stable_sort` is).
pub fn ordering(left: &Entry, right: &Entry, sort: SortBy) -> Ordering {
    if less_than(left, right, sort) {
        Ordering::Less
    } else if less_than(right, left, sort) {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

// ------------------------------------------------------------------ display --

/// Sizes for a narrow column: three significant figures at most, in the unit
/// the number is actually in.
pub fn format_size(bytes: i64) -> String {
    if bytes < 0 {
        return String::new();
    }
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let units = ["KB", "MB", "GB", "TB"];
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit < 3 {
        value /= 1024.0;
        unit += 1;
    }
    let decimals = if value < 10.0 { 1 } else { 0 };
    format!("{} {}", qtcompat::fmt_f(value, decimals), units[unit])
}

/// A date for a tooltip: today's files show a time, older ones a date.
pub fn format_date(stamp: &str) -> String {
    format_date_relative_to(stamp, Local::now().date_naive())
}

/// [`format_date`] with "today" given, so it can be tested.
pub fn format_date_relative_to(stamp: &str, today: NaiveDate) -> String {
    let Some(when) = date_from(stamp) else {
        return String::new();
    };
    if when.date() == today {
        return when.format("%H:%M").to_string();
    }
    format!("{:04}-{}", when.year(), when.format("%m-%d %H:%M"))
}

#[cfg(test)]
mod tests;
