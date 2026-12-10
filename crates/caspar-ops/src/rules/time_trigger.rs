//! `src/Common/TimeTriggerRules.h`: items that fire at a time of day.

use chrono::{Duration, Local, NaiveDateTime, NaiveTime, TimeZone};

use super::qt::trimmed;

/// "19:59:50" or "19:59" (seconds 0); anything else is no time.
///
/// Qt tries `HH:mm:ss`, `H:mm:ss`, `HH:mm`, `H:mm` in turn; together they take
/// one or two ASCII digits of hour and exactly two of minute and second
/// (checked against Qt 6.4 in `oracle/`).
pub fn parse(text: &str) -> Option<NaiveTime> {
    let t = trimmed(text);
    let parts: Vec<&str> = t.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let digits = |s: &str, min: usize, max: usize| -> Option<u32> {
        if s.len() < min || s.len() > max || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse().ok()
    };
    let h = digits(parts[0], 1, 2)?;
    let m = digits(parts[1], 2, 2)?;
    let s = if parts.len() == 3 { digits(parts[2], 2, 2)? } else { 0 };
    NaiveTime::from_hms_opt(h, m, s)
}

pub fn normalised(text: &str) -> String {
    parse(text).map(|t| t.format("%H:%M:%S").to_string()).unwrap_or_default()
}

/// `QDateTime::secsTo` between two local times: measured in real seconds, so a
/// daylight-saving change in between counts as Qt counts it.
pub fn secs_to(from: NaiveDateTime, to: NaiveDateTime) -> i64 {
    let utc = |t: NaiveDateTime| Local.from_local_datetime(&t).earliest().map(|d| d.timestamp());
    match (utc(from), utc(to)) {
        (Some(a), Some(b)) => b - a,
        _ => (to - from).num_seconds(),
    }
}

/// The next moment `at` comes round, from `now`: today, or tomorrow.
pub fn next(at: NaiveTime, now: NaiveDateTime) -> NaiveDateTime {
    let mut candidate = now.date().and_time(at);
    if candidate <= now {
        candidate += Duration::days(1);
    }
    candidate
}

/// Due when `at` falls after the last look and at or before this one.
pub fn due(at: Option<NaiveTime>, last_look: Option<NaiveDateTime>, now: NaiveDateTime) -> bool {
    let (Some(at), Some(last_look)) = (at, last_look) else {
        return false;
    };
    if now <= last_look {
        return false;
    }
    // At most a minute is caught up.
    if secs_to(last_look, now) > 60 {
        return false;
    }
    let mut moment = last_look.date().and_time(at);
    if moment <= last_look {
        moment += Duration::days(1);
    }
    moment <= now
}

/// "in 3:12", "in 1:04:00", "now".
pub fn countdown(at: NaiveTime, now: NaiveDateTime) -> String {
    let seconds = secs_to(now, next(at, now));
    if seconds <= 0 {
        return "now".to_string();
    }
    let h = seconds / 3600;
    let m = (seconds % 3600) / 60;
    let s = seconds % 60;
    if h > 0 {
        format!("in {h}:{m:02}:{s:02}")
    } else {
        format!("in {m}:{s:02}")
    }
}
