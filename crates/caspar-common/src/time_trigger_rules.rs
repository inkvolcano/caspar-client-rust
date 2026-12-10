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
//! Times are local wall-clock times, but every comparison is between real
//! instants, as `QDateTime` compares them: the rules take a zone-aware
//! [`DateTime`], so a look that crosses a daylight-saving change is one second
//! long, not an hour. Where the clock skips or repeats an hour the original's
//! `QDateTime(date, time)` decides what happens, and this copies it (checked
//! against Qt in every zone of `oracle/locale_time`):
//!
//! - a time in the skipped hour is not a time that day: `QDateTime` is
//!   invalid, which compares before every real moment, so the item waits for
//!   tomorrow. Only when the change is at midnight, so that `addDays` lands
//!   in the gap (São Paulo until 2019), is it pushed forward to the first
//!   moment after the gap, where it fires.
//! - a time in the repeated hour happens twice, and fires at each. Qt on
//!   glibc picks one of the two through `mktime`'s memory of its last call,
//!   so whether the very first second of the repeated hour fires again, and
//!   which of the two a countdown counts to, depend on the C library; here a
//!   countdown counts to the next of the two that is still to come. See
//!   `crates/caspar-ops/DIFFERENCES.md`.
//!
//! A `QTime` that is not valid is `None` here; where the original builds a
//! `QDateTime` from one, Qt takes it as midnight, and so does this.

use chrono::{DateTime, Duration, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};

/// Splits `text` as `QTime::fromString` reads `H:mm[:ss]` in the C locale:
/// an hour of one or two ASCII digits (`HH` wants exactly two, `H` one or two,
/// and the original tries both), then two-digit minutes and seconds.
fn read(text: &str, with_seconds: bool) -> Option<NaiveTime> {
    // At most three fields, without a Vec: every row's time is read every
    // second.
    let mut fields = [""; 3];
    let mut count = 0;
    for field in text.split(':') {
        if count == 3 {
            return None;
        }
        fields[count] = field;
        count += 1;
    }
    if count != if with_seconds { 3 } else { 2 } {
        return None;
    }
    let fields = &fields[..count];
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

/// The moments a wall-clock time names on a day in `zone`, earliest first:
/// none in a skipped hour, two in a repeated one.
fn occurrences<Tz: TimeZone>(
    zone: &Tz,
    date: NaiveDate,
    at: Option<NaiveTime>,
) -> Vec<DateTime<Tz>> {
    let wall = NaiveDateTime::new(date, at.unwrap_or(NaiveTime::MIN));
    match zone.from_local_datetime(&wall) {
        LocalResult::Single(one) => vec![one],
        LocalResult::Ambiguous(first, second) => vec![first, second],
        LocalResult::None => Vec::new(),
    }
}

/// `QDateTime::addDays(1)` onto `date`: the same wall-clock time, and in a
/// skipped hour Qt moves it on by the length of the gap (02:30 becomes 03:30),
/// which is the wall time read with the offset from before the change.
fn added_day<Tz: TimeZone>(zone: &Tz, date: NaiveDate, at: Option<NaiveTime>) -> Vec<DateTime<Tz>> {
    let found = occurrences(zone, date, at);
    if !found.is_empty() {
        return found;
    }
    let wall = NaiveDateTime::new(date, at.unwrap_or(NaiveTime::MIN));
    // Gaps are an hour or less in practice; a whole skipped day (Samoa 2011)
    // is the longest there has been.
    (1..=48)
        .find_map(|hours| {
            zone.from_local_datetime(&(wall - Duration::hours(hours)))
                .earliest()
        })
        .map(|before| {
            let offset = before.naive_local() - before.naive_utc();
            vec![zone.from_utc_datetime(&(wall - offset))]
        })
        .unwrap_or_default()
}

/// `QDateTime::secsTo`: whole seconds, the remainder dropped toward zero.
fn secs_to<Tz: TimeZone>(from: &DateTime<Tz>, to: &DateTime<Tz>) -> i64 {
    (to.clone() - from.clone()).num_milliseconds() / 1000
}

/// The next moment `at` comes round, from `now`: today, or tomorrow when it
/// has gone by today (or is no time today, the clock skipping it).
pub fn next<Tz: TimeZone>(at: Option<NaiveTime>, now: &DateTime<Tz>) -> DateTime<Tz> {
    let zone = now.timezone();
    let today = now.naive_local().date();
    if let Some(still) = occurrences(&zone, today, at)
        .into_iter()
        .find(|moment| moment > now)
    {
        return still;
    }
    let tomorrow = today.succ_opt().unwrap_or(today);
    added_day(&zone, tomorrow, at)
        .into_iter()
        .next()
        .unwrap_or_else(|| now.clone())
}

/// Due when `at` falls after the last look and at or before this one -
/// across midnight too.
pub fn due<Tz: TimeZone>(
    at: Option<NaiveTime>,
    last_look: Option<&DateTime<Tz>>,
    now: &DateTime<Tz>,
) -> bool {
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
    let zone = now.timezone();
    let day = last_look.naive_local().date();
    let mut moments: Vec<DateTime<Tz>> = occurrences(&zone, day, Some(at))
        .into_iter()
        .filter(|moment| moment > last_look)
        .collect();
    if moments.is_empty() {
        let tomorrow = day.succ_opt().unwrap_or(day);
        moments = added_day(&zone, tomorrow, Some(at));
    }
    moments
        .iter()
        .any(|moment| moment > last_look && moment <= now)
}

/// `"in 3:12"`, `"in 1:04:00"`, `"now"`.
pub fn countdown<Tz: TimeZone>(at: Option<NaiveTime>, now: &DateTime<Tz>) -> String {
    let seconds = secs_to(now, &next(at, now));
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
    use chrono::Utc;

    fn time(h: u32, m: u32, s: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, s).unwrap()
    }

    fn on_16th(h: u32, m: u32, s: u32) -> DateTime<Utc> {
        Utc.from_utc_datetime(
            &NaiveDate::from_ymd_opt(2026, 11, 16)
                .unwrap()
                .and_time(time(h, m, s)),
        )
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
            !due(at, Some(&look), &(look + Duration::milliseconds(900))),
            "not before its second"
        );
        assert!(
            due(at, Some(&look), &(look + Duration::seconds(1))),
            "due on the look that passes its second"
        );
        assert!(
            due(at, Some(&look), &(look + Duration::seconds(3))),
            "and when that look came a little late"
        );
        assert!(
            !due(
                at,
                Some(&(look + Duration::seconds(1))),
                &(look + Duration::seconds(2))
            ),
            "but only once: the next look is past it"
        );
        assert!(
            !due(
                at,
                Some(&(look - Duration::seconds(3600))),
                &(look + Duration::seconds(1))
            ),
            "a client asleep for an hour does not fire what it slept through"
        );

        let before_midnight = on_16th(23, 59, 59);
        assert!(
            due(
                Some(time(0, 0, 0)),
                Some(&before_midnight),
                &(before_midnight + Duration::seconds(1))
            ),
            "a midnight time is due across the change of day"
        );
    }

    #[test]
    fn the_countdown() {
        let at = Some(time(19, 59, 50));
        assert!(
            countdown(at, &on_16th(19, 56, 38)) == "in 3:12",
            "minutes and seconds to go"
        );
        assert!(
            countdown(at, &on_16th(18, 55, 50)) == "in 1:04:00",
            "hours when it is over an hour"
        );
        assert!(
            countdown(at, &on_16th(20, 0, 0)) == "in 23:59:50",
            "gone by today: tomorrow's"
        );
    }
}
