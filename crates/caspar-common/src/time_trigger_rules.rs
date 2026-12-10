//! `Common/TimeTriggerRules.h`: items that fire at a time of day (build 303).
//!
//! An item's "Fire at" is a clock time, every day: `"19:59:50"`, or `"19:59"`
//! for the top of that minute. The rows show how long is left either way; the
//! item only fires when Rundown > Arm Time Triggers is on, which is off at
//! every start - a rundown opened at the wrong moment, or left open overnight,
//! does nothing on its own until someone arms it.
//!
//! The clock is looked at once a second. An item is due when its time is past
//! the last look and not past this one, so a second the timer arrived late for
//! still fires once, and a time is never fired twice for the same moment.
//!
//! Times are local wall-clock times. A `QTime` that is not valid is `None`
//! here; where the original builds a `QDateTime` from one, Qt takes it as
//! midnight, and so does this.

use chrono::{Duration, NaiveDateTime, NaiveTime};

/// Splits `text` as `QTime::fromString` reads `H:mm[:ss]` in the C locale:
/// an hour of one or two ASCII digits (`HH` wants exactly two, `H` one or two,
/// and the original tries both), then two-digit minutes and seconds.
fn read(text: &str, with_seconds: bool) -> Option<NaiveTime> {
    let fields: Vec<&str> = text.split(':').collect();
    if fields.len() != if with_seconds { 3 } else { 2 } {
        return None;
    }
    let all_digits = |field: &str, min: usize, max: usize| {
        (min..=max).contains(&field.len()) && field.bytes().all(|b| b.is_ascii_digit())
    };
    if !all_digits(fields[0], 1, 2) || !fields[1..].iter().all(|field| all_digits(field, 2, 2)) {
        return None;
    }
    let number = |field: &str| field.parse::<u32>().ok();
    let seconds = if with_seconds { number(fields[2])? } else { 0 };
    NaiveTime::from_hms_opt(number(fields[0])?, number(fields[1])?, seconds)
}

/// `"19:59:50"` or `"19:59"` (seconds 0); anything else is no time.
pub fn parse(text: &str) -> Option<NaiveTime> {
    let t = text.trim();
    read(t, true).or_else(|| read(t, false))
}

/// The time in the one form it is kept in, `HH:mm:ss`; empty for no time.
pub fn normalised(text: &str) -> String {
    match parse(text) {
        Some(time) => time.format("%H:%M:%S").to_string(),
        None => String::new(),
    }
}

/// `QDateTime(date, time)`: an invalid time is midnight.
fn at_on(date: chrono::NaiveDate, at: Option<NaiveTime>) -> NaiveDateTime {
    NaiveDateTime::new(date, at.unwrap_or(NaiveTime::MIN))
}

/// `QDateTime::secsTo`: whole seconds, the remainder dropped toward zero.
fn secs_to(from: NaiveDateTime, to: NaiveDateTime) -> i64 {
    (to - from).num_milliseconds() / 1000
}

/// The next moment `at` comes round, from `now`: today, or tomorrow when it
/// has gone by today.
pub fn next(at: Option<NaiveTime>, now: NaiveDateTime) -> NaiveDateTime {
    let candidate = at_on(now.date(), at);
    if candidate <= now {
        candidate + Duration::days(1)
    } else {
        candidate
    }
}

/// Due when `at` falls after the last look and at or before this one -
/// across midnight too.
pub fn due(at: Option<NaiveTime>, last_look: Option<NaiveDateTime>, now: NaiveDateTime) -> bool {
    let (Some(at), Some(last_look)) = (at, last_look) else {
        return false;
    };
    if now <= last_look {
        return false;
    }
    // At most a minute is caught up: a client asleep for an hour does not fire
    // everything it slept through when it wakes.
    if secs_to(last_look, now) > 60 {
        return false;
    }
    let mut moment = NaiveDateTime::new(last_look.date(), at);
    if moment <= last_look {
        moment += Duration::days(1);
    }
    moment <= now
}

/// `"in 3:12"`, `"in 1:04:00"`, `"now"`.
pub fn countdown(at: Option<NaiveTime>, now: NaiveDateTime) -> String {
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

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-timetriggers.cpp`: reading the time, when it is
    //! due, the countdown.

    use super::*;
    use chrono::NaiveDate;

    fn time(h: u32, m: u32, s: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, s).unwrap()
    }

    fn on_16th(h: u32, m: u32, s: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, 16)
            .unwrap()
            .and_time(time(h, m, s))
    }

    #[test]
    fn reading_the_time() {
        assert!(
            parse("19:59:50") == Some(time(19, 59, 50))
                && parse(" 7:05:00 ") == Some(time(7, 5, 0)),
            "a time of day, with or without a leading zero"
        );
        assert!(
            parse("19:59") == Some(time(19, 59, 0)),
            "minutes only: the top of that minute"
        );
        assert!(
            parse("25:00").is_none() && parse("soon").is_none() && parse("").is_none(),
            "anything else is no time"
        );
        assert!(
            normalised("9:05") == "09:05:00" && normalised("x").is_empty(),
            "kept in one form"
        );
    }

    #[test]
    fn when_it_is_due() {
        let look = on_16th(19, 59, 49);
        let at = Some(time(19, 59, 50));
        assert!(
            !due(at, Some(look), look + Duration::milliseconds(900)),
            "not before its second"
        );
        assert!(
            due(at, Some(look), look + Duration::seconds(1)),
            "due on the look that passes its second"
        );
        assert!(
            due(at, Some(look), look + Duration::seconds(3)),
            "and when that look came a little late"
        );
        assert!(
            !due(
                at,
                Some(look + Duration::seconds(1)),
                look + Duration::seconds(2)
            ),
            "but only once: the next look is past it"
        );
        assert!(
            !due(
                at,
                Some(look - Duration::seconds(3600)),
                look + Duration::seconds(1)
            ),
            "a client asleep for an hour does not fire what it slept through"
        );

        let before_midnight = on_16th(23, 59, 59);
        assert!(
            due(
                Some(time(0, 0, 0)),
                Some(before_midnight),
                before_midnight + Duration::seconds(1)
            ),
            "a midnight time is due across the change of day"
        );
    }

    #[test]
    fn the_countdown() {
        let at = Some(time(19, 59, 50));
        assert!(
            countdown(at, on_16th(19, 56, 38)) == "in 3:12",
            "minutes and seconds to go"
        );
        assert!(
            countdown(at, on_16th(18, 55, 50)) == "in 1:04:00",
            "hours when it is over an hour"
        );
        assert!(
            countdown(at, on_16th(20, 0, 0)) == "in 23:59:50",
            "gone by today: tomorrow's"
        );
    }
}
