//! `src/Common/AsRunLog.h`: which commands are on-air actions and how a line
//! of the as-run log is written.

use chrono::{Duration, NaiveDate, NaiveDateTime};

use super::qt::{is_space, trimmed};

pub const KEEP_DAYS: i32 = 30;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    pub channel: i32,
    /// -1: the whole channel.
    pub layer: i32,
    pub action: String,
    /// Clip, template, source or invoke name; may be empty.
    pub what: String,
}

/// An AMCP line split into words, double-quoted parts kept whole and unquoted.
pub fn words(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut any = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if quoted && c == '\\' && i + 1 < chars.len() {
            i += 1;
            current.push(chars[i]);
            i += 1;
            continue;
        }
        if c == '"' {
            quoted = !quoted;
            any = true;
            i += 1;
            continue;
        }
        if !quoted && is_space(c) {
            if any || !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            current.clear();
            any = false;
            i += 1;
            continue;
        }
        current.push(c);
        any = true;
        i += 1;
    }
    if any || !current.is_empty() {
        out.push(current);
    }
    out
}

/// "1-10" -> channel 1, layer 10; "1" -> channel 1, the whole channel.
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
    if parts.len() <= 2 {
        Some((channel, layer))
    } else {
        None
    }
}

/// Whether this command put something on air or took it off, and what.
pub fn from_command(line: &str) -> Option<Entry> {
    let w = words(trimmed(line));
    if w.len() < 2 {
        return None;
    }
    let verb = w[0].to_uppercase();
    let (channel, layer) = target(&w[1])?;
    let mut entry = Entry { channel, layer, ..Default::default() };
    let source = |index: usize| -> String {
        if w.len() <= index {
            return String::new();
        }
        let first = w[index].to_uppercase();
        if first == "[HTML]" && w.len() > index + 1 {
            return w[index + 1].clone();
        }
        if first == "DECKLINK" {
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
            if w.iter().skip(2).any(|x| x.to_uppercase() == "AUTO") {
                entry.action = "Queued (plays when the clip before it ends)".into();
                entry.what = source(2);
                Some(entry)
            } else {
                None
            }
        }
        "STOP" | "PAUSE" | "RESUME" => {
            let mut chars = verb.chars();
            let first: String = chars.next().into_iter().collect();
            entry.action = first + &chars.as_str().to_lowercase();
            if entry.layer >= 0 {
                Some(entry)
            } else {
                None
            }
        }
        "CLEAR" => {
            entry.action = if entry.layer >= 0 { "Clear" } else { "Clear channel" }.into();
            Some(entry)
        }
        "CG" if w.len() >= 3 => {
            let sub = w[2].to_uppercase();
            let action = match sub.as_str() {
                "ADD" if w.len() >= 6 => {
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

pub fn header() -> &'static str {
    "Date,Time,Server,Channel,Layer,Action,What,Command"
}

pub fn csv_line(when: NaiveDateTime, server: &str, entry: &Entry, command: &str) -> String {
    let fields = [
        when.format("%Y-%m-%d").to_string(),
        when.format("%H:%M:%S%.3f").to_string(),
        server.to_string(),
        entry.channel.to_string(),
        if entry.layer >= 0 { entry.layer.to_string() } else { String::new() },
        entry.action.clone(),
        entry.what.clone(),
        trimmed(command).to_string(),
    ];
    fields.iter().map(|f| csv_field(f)).collect::<Vec<_>>().join(",")
}

pub fn file_name(date: NaiveDate) -> String {
    format!("AsRun_{}.csv", date.format("%Y-%m-%d"))
}

pub fn date_of(name: &str) -> Option<NaiveDate> {
    let stamp = name.strip_prefix("AsRun_")?.strip_suffix(".csv")?;
    let b = stamp.as_bytes();
    let shape = b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit());
    if !shape {
        return None;
    }
    NaiveDate::parse_from_str(stamp, "%Y-%m-%d").ok()
}

/// Days older than `keep_days` before today; a file dated in the future is kept.
pub fn expired(names: &[String], today: NaiveDate, keep_days: i32) -> Vec<String> {
    if keep_days <= 0 {
        return Vec::new();
    }
    let oldest_kept = today - Duration::days(keep_days as i64);
    names
        .iter()
        .filter(|n| date_of(n).is_some_and(|d| d < oldest_kept))
        .cloned()
        .collect()
}
