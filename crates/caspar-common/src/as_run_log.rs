//! `Common/AsRunLog.h`: the as-run log - what was actually sent to air, and
//! when.
//!
//! It is taken from the commands themselves, at the moment each one is written
//! to a server - not from the buttons. A button press is not when something
//! aired: an item with a delay sends later, autoplay and group children are
//! fired without any button, and remote triggers, the Shotbox and the Sheets
//! panel each have their own route. Every one of them ends in a command to a
//! server, so that is where the log is written, with the server's own name on
//! each line.
//!
//! This module decides which commands are on-air actions and how a line is
//! written; the log writer does the writing. Daily files, CSV, kept 30 days
//! (the user's choice, 2026-09-23).

use chrono::{Duration, NaiveDate, NaiveDateTime};

/// Days of files kept.
pub const KEEP_DAYS: i64 = 30;

/// One as-run line's facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Channel on the server.
    pub channel: i32,
    /// `-1`: the whole channel.
    pub layer: i32,
    /// Action.
    pub action: String,
    /// Clip, template, source or invoke name; may be empty.
    pub what: String,
}

impl Default for Entry {
    fn default() -> Self {
        Self {
            channel: 0,
            layer: -1,
            action: String::new(),
            what: String::new(),
        }
    }
}

/// An AMCP line split into words, with double-quoted parts kept whole and
/// unquoted (`\"` and `\\` inside quotes are unescaped).
pub fn words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut any = false;

    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted && c == '\\' {
            if let Some(next) = chars.next() {
                current.push(next);
                continue;
            }
        }
        if c == '"' {
            quoted = !quoted;
            any = true;
            continue;
        }
        // QChar::isSpace is Unicode White_Space, as char::is_whitespace is.
        if !quoted && c.is_whitespace() {
            if any || !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            current.clear();
            any = false;
            continue;
        }
        current.push(c);
        any = true;
    }

    if any || !current.is_empty() {
        out.push(current);
    }

    out
}

/// `"1-10"` -> channel 1, layer 10; `"1"` -> channel 1, the whole channel
/// (layer `-1`).
pub fn target(word: &str) -> Option<(i32, i32)> {
    let parts: Vec<&str> = word.split('-').collect();
    let channel = qtcompat::to_int(parts[0])?;
    if channel <= 0 {
        return None;
    }

    let mut layer = -1;
    if parts.len() > 1 {
        layer = qtcompat::to_int(parts[1])?;
    }

    (parts.len() <= 2).then_some((channel, layer))
}

/// Whether this command put something on air or took it off, and what.
/// Queries, listings, mixer changes, and loads that show nothing yet are not
/// as-run.
pub fn from_command(line: &str) -> Option<Entry> {
    let w = words(line.trim());
    if w.len() < 2 {
        return None;
    }

    let verb = w[0].to_uppercase();
    let (channel, layer) = target(&w[1])?;
    let mut entry = Entry {
        channel,
        layer,
        ..Entry::default()
    };

    let source = |index: usize| -> String {
        if w.len() <= index {
            return String::new();
        }
        let first = w[index].to_uppercase();
        if first == "[HTML]" && w.len() > index + 1 {
            return w[index + 1].clone();
        }
        if first == "DECKLINK" {
            // join(' ').section(' ', 0, 2): the first three space-separated
            // fields, counting the spaces inside a quoted word too.
            let joined = w[index..].join(" ");
            return joined.split(' ').take(3).collect::<Vec<_>>().join(" ");
        }
        w[index].clone()
    };

    match verb.as_str() {
        "PLAY" => {
            entry.action = "Play".into();
            entry.what = source(2);
            Some(entry)
        }
        "LOAD" => {
            entry.action = "Load (first frame on air)".into();
            entry.what = source(2);
            Some(entry)
        }
        "LOADBG" => {
            // Only AUTO puts it on air: it plays when the clip before it ends,
            // which the server decides. A plain LOADBG is a preload, not air.
            if w[2..].iter().any(|word| word.to_uppercase() == "AUTO") {
                entry.action = "Queued (plays when the clip before it ends)".into();
                entry.what = source(2);
                Some(entry)
            } else {
                None
            }
        }
        "STOP" | "PAUSE" | "RESUME" => {
            entry.action = format!("{}{}", &verb[..1], verb[1..].to_lowercase());
            (entry.layer >= 0).then_some(entry)
        }
        "CLEAR" => {
            entry.action = if entry.layer >= 0 {
                "Clear"
            } else {
                "Clear channel"
            }
            .into();
            Some(entry)
        }
        "CG" if w.len() >= 3 => {
            let sub = w[2].to_uppercase();
            let action = match sub.as_str() {
                "ADD" if w.len() >= 6 => {
                    // CG c-l ADD flashlayer template playOnLoad [data]
                    if w[5] != "1" {
                        return None;
                    }
                    entry.what = w[4].clone();
                    "Play template"
                }
                "PLAY" => "Play template",
                "STOP" => "Stop template",
                "NEXT" => "Next",
                "UPDATE" => "Update template",
                "REMOVE" => "Remove template",
                "CLEAR" => "Clear templates",
                "INVOKE" => {
                    entry.what = w.get(4).cloned().unwrap_or_default();
                    "Invoke"
                }
                _ => return None,
            };
            entry.action = action.into();
            Some(entry)
        }
        _ => None,
    }
}

/// One CSV field: quoted when it holds a comma, a quote or a line break.
pub fn csv_field(value: &str) -> String {
    if !value.contains([',', '"', '\n', '\r']) {
        return value.to_string();
    }
    format!("\"{}\"", value.replace('"', "\"\""))
}

/// The first line of every file.
pub fn header() -> &'static str {
    "Date,Time,Server,Channel,Layer,Action,What,Command"
}

/// One line of the log.
pub fn csv_line(when: NaiveDateTime, server: &str, entry: &Entry, command: &str) -> String {
    let fields = [
        when.format("%Y-%m-%d").to_string(),
        when.format("%H:%M:%S%.3f").to_string(),
        server.to_string(),
        entry.channel.to_string(),
        if entry.layer >= 0 {
            entry.layer.to_string()
        } else {
            String::new()
        },
        entry.action.clone(),
        entry.what.clone(),
        command.trim().to_string(),
    ];
    fields
        .iter()
        .map(|field| csv_field(field))
        .collect::<Vec<_>>()
        .join(",")
}

/// One file a day.
pub fn file_name(date: NaiveDate) -> String {
    format!("AsRun_{}.csv", date.format("%Y-%m-%d"))
}

/// The day a file is for, from its name: exactly `AsRun_yyyy-MM-dd.csv` with a
/// real date.
pub fn date_of(name: &str) -> Option<NaiveDate> {
    // ^AsRun_(\d{4}-\d{2}-\d{2})\.csv$ - and `$` matches before a final "\n".
    let name = name.strip_suffix('\n').unwrap_or(name);
    let stamp = name.strip_prefix("AsRun_")?.strip_suffix(".csv")?;
    let bytes = stamp.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
    {
        return None;
    }
    let year: i32 = stamp[0..4].parse().ok()?;
    // QDate has no year 0.
    if year == 0 {
        return None;
    }
    NaiveDate::from_ymd_opt(year, stamp[5..7].parse().ok()?, stamp[8..10].parse().ok()?)
}

/// Files older than `keep_days` before today. Only exact `AsRun_date.csv`
/// names with a real date; a file dated in the future is kept.
pub fn expired<S: AsRef<str>>(names: &[S], today: NaiveDate, keep_days: i64) -> Vec<String> {
    if keep_days <= 0 {
        return Vec::new();
    }
    let Some(oldest_kept) = today.checked_sub_signed(Duration::days(keep_days)) else {
        return Vec::new();
    };
    names
        .iter()
        .map(AsRef::as_ref)
        .filter(|name| date_of(name).is_some_and(|date| date < oldest_kept))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-asrun.cpp`: which server commands are on-air
    //! actions, how a line is written as CSV, and which daily files are old
    //! enough to go.

    use super::*;

    fn parse(line: &str) -> (bool, Entry) {
        match from_command(line) {
            Some(entry) => (true, entry),
            None => (false, Entry::default()),
        }
    }

    #[test]
    fn words_keep_quoted_names_whole() {
        assert!(
            words("PLAY 1-10 \"MY CLIP\" MIX 25") == ["PLAY", "1-10", "MY CLIP", "MIX", "25"],
            "a quoted name stays one word"
        );
        assert!(
            words("CG 1-20 INVOKE 1 \"say \\\"hi\\\"\"").last().unwrap() == "say \"hi\"",
            "escaped quotes are unescaped"
        );
    }

    #[test]
    fn what_is_on_air() {
        let (ok, e) = parse("PLAY 1-10 \"AMB_OPENER\" MIX 25 LINEAR RIGHT");
        assert!(
            ok && e.action == "Play" && e.what == "AMB_OPENER" && e.channel == 1 && e.layer == 10,
            "a clip played"
        );
        let (ok, e) = parse("PLAY 2-10");
        assert!(
            ok && e.action == "Play" && e.what.is_empty(),
            "playing what was loaded"
        );
        let (ok, e) = parse("PLAY 1-20 [HTML] \"http://x/y.html\" CUT 1 Linear RIGHT");
        assert!(
            ok && e.what == "http://x/y.html",
            "an HTML page names its address"
        );
        let (ok, e) = parse("PLAY 1-10 DECKLINK DEVICE 2 FORMAT 1080i5000");
        assert!(
            ok && e.what == "DECKLINK DEVICE 2",
            "a DeckLink input names its device"
        );

        let (ok, _) = parse("LOADBG 1-10 \"NEXT_CLIP\" MIX 25");
        assert!(!ok, "a preload is not on air");
        let (ok, e) = parse("LOADBG 1-10 \"NEXT_CLIP\" MIX 25 LINEAR RIGHT AUTO");
        assert!(
            ok && e.action.starts_with("Queued") && e.what == "NEXT_CLIP",
            "a queued clip is logged as queued"
        );
        let (ok, e) = parse("LOAD 1-10 \"FROZEN\"");
        assert!(
            ok && e.action.starts_with("Load"),
            "a load shows its first frame, so it counts"
        );

        let (ok, e) = parse("STOP 1-10");
        assert!(ok && e.action == "Stop", "stop");
        let (ok, e) = parse("PAUSE 1-10");
        assert!(ok && e.action == "Pause", "pause");
        let (ok, e) = parse("CLEAR 1-10");
        assert!(
            ok && e.action == "Clear" && e.layer == 10,
            "clearing a layer"
        );
        let (ok, e) = parse("CLEAR 1");
        assert!(
            ok && e.action == "Clear channel" && e.layer == -1,
            "clearing a channel"
        );

        let (ok, e) = parse("CG 1-20 ADD 1 \"LOWER_THIRD\" 1 \"<templateData/>\"");
        assert!(
            ok && e.action == "Play template" && e.what == "LOWER_THIRD",
            "a template added and played"
        );
        let (ok, _) = parse("CG 1-20 ADD 1 \"LOWER_THIRD\" 0");
        assert!(!ok, "a template added without playing is not on air yet");
        let (ok, e) = parse("CG 1-20 ADD 1 LOWER_THIRD \"1\" \"data\"");
        assert!(
            ok && e.what == "LOWER_THIRD",
            "the client's other CG ADD form reads the same"
        );
        let (ok, e) = parse("CG 1-20 NEXT 1");
        assert!(ok && e.action == "Next", "a template stepped on");
        let (ok, e) = parse("CG 1-20 INVOKE 1 \"showScore\"");
        assert!(
            ok && e.action == "Invoke" && e.what == "showScore",
            "an invoke names its function"
        );

        let not_as_run = [
            "CLS",
            "TLS",
            "INFO",
            "THUMBNAIL LIST",
            "VERSION SERVER",
            "MIXER 1-10 OPACITY 0.5 25",
            "DATA LIST",
            "CALL 1-10 LOOP 1",
        ];
        for quiet in not_as_run {
            let (ok, _) = parse(quiet);
            assert!(!ok, "not as-run: {quiet}");
        }
    }

    #[test]
    fn csv() {
        assert!(csv_field("plain") == "plain", "a plain field is left alone");
        assert!(csv_field("a, b") == "\"a, b\"", "a comma is quoted");
        assert!(
            csv_field("say \"hi\"") == "\"say \"\"hi\"\"\"",
            "a quote is doubled"
        );
        assert!(
            csv_field("two\nlines") == "\"two\nlines\"",
            "a line break is quoted"
        );

        let (_, e) = parse("PLAY 1-10 \"AMB, final\"");
        let when = NaiveDate::from_ymd_opt(2026, 9, 23)
            .unwrap()
            .and_hms_milli_opt(20, 15, 3, 42)
            .unwrap();
        let line = csv_line(when, "Main", &e, "PLAY 1-10 \"AMB, final\"");
        assert!(
            line == "2026-09-23,20:15:03.042,Main,1,10,Play,\"AMB, final\",\"PLAY 1-10 \"\"AMB, final\"\"\"",
            "a whole line: {line}"
        );
        assert!(
            header().split(',').count() == 8,
            "the header has eight columns"
        );
    }

    #[test]
    fn daily_files() {
        let today = NaiveDate::from_ymd_opt(2026, 9, 23).unwrap();
        assert!(file_name(today) == "AsRun_2026-09-23.csv", "one file a day");
        let folder = [
            "AsRun_2026-09-23.csv",
            "AsRun_2026-08-24.csv",
            "AsRun_2026-08-23.csv",
            "AsRun_2026-10-01.csv",
            "Client_2025-01-01.log",
            "AsRun_2026-02-30.csv",
        ];
        let old = expired(&folder, today, KEEP_DAYS);
        assert!(
            old == ["AsRun_2026-08-23.csv"],
            "only the 31-day-old file goes: {}",
            old.join(", ")
        );
        assert!(
            expired(&folder, today, 0).is_empty(),
            "a keep of 0 deletes nothing"
        );
    }
}
