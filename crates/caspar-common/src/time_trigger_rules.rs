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
//! - a time in the skipped hour fires at the end of the gap, the first
//!   moment after it (03:00 on the spring night in Amsterdam), and the
//!   countdown counts to that moment. This is nick's decision Q7; the
//!   original's `QDateTime` is invalid there, which compares before every
//!   real moment, so the item waits for tomorrow (known issue 46), except
//!   when the change is at midnight (São Paulo until 2019), where `addDays`
//!   pushes it on by the length of the gap.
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
/// two in a repeated hour, and in a skipped hour the end of the gap.
fn occurrences<Tz: TimeZone>(
    zone: &Tz,
    date: NaiveDate,
    at: Option<NaiveTime>,
) -> Vec<DateTime<Tz>> {
    let wall = NaiveDateTime::new(date, at.unwrap_or(NaiveTime::MIN));
    match zone.from_local_datetime(&wall) {
        LocalResult::Single(one) => vec![one],
        LocalResult::Ambiguous(first, second) => vec![first, second],
        LocalResult::None => gap_end(zone, wall).into_iter().collect(),
    }
}

/// The first moment after the skipped stretch of wall-clock time that holds
/// `wall`: the moment of the change, which the clock shows as the end of the
/// gap (03:00:00 when 02:00-02:59 is skipped).
fn gap_end<Tz: TimeZone>(zone: &Tz, wall: NaiveDateTime) -> Option<DateTime<Tz>> {
    // Gaps are an hour or less in practice; a whole skipped day (Samoa 2011)
    // is the longest there has been.
    let before = (1..=48).find_map(|hours| {
        zone.from_local_datetime(&(wall - Duration::hours(hours)))
            .earliest()
    })?;
    let offset = before.naive_local() - before.naive_utc();
    // Read with the offset from before the change, `wall` is a moment past
    // the gap; the change lies between `before` and it. The first moment the
    // clock shows a time at or past `wall` is the change itself.
    // Changes fall on whole seconds, so the search is over whole seconds.
    let mut low = before.naive_utc().and_utc().timestamp();
    let mut high = (wall - offset).and_utc().timestamp();
    let shows_past = |seconds: i64| {
        DateTime::from_timestamp(seconds, 0)
            .is_some_and(|utc| zone.from_utc_datetime(&utc.naive_utc()).naive_local() >= wall)
    };
    if !shows_past(high) {
        return None;
    }
    while high - low > 1 {
        let middle = low + (high - low) / 2;
        if shows_past(middle) {
            high = middle;
        } else {
            low = middle;
        }
    }
    DateTime::from_timestamp(high, 0).map(|utc| zone.from_utc_datetime(&utc.naive_utc()))
}

/// `QDateTime::secsTo`: whole seconds, the remainder dropped toward zero.
fn secs_to<Tz: TimeZone>(from: &DateTime<Tz>, to: &DateTime<Tz>) -> i64 {
    (to.clone() - from.clone()).num_milliseconds() / 1000
}

/// The next moment `at` comes round, from `now`: today, or tomorrow when it
/// has gone by today.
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
    occurrences(&zone, tomorrow, at)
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
        moments = occurrences(&zone, tomorrow, Some(at));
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

    // difference: ops/time-in-skipped-spring-hour-fires-at-gap-end
    #[test]
    fn a_time_in_the_skipped_spring_hour_fires_at_the_end_of_the_gap() {
        use chrono_tz::Europe::Amsterdam;
        // 2026-03-29: 02:00 to 02:59:59 does not happen in Amsterdam.
        let local = |d: u32, h: u32, m: u32, s: u32| {
            Amsterdam
                .with_ymd_and_hms(2026, 3, d, h, m, s)
                .single()
                .unwrap()
        };
        let at = Some(time(2, 30, 0));
        let gap_end = local(29, 3, 0, 0);
        assert_eq!(next(at, &local(29, 1, 0, 0)), gap_end, "today, at 03:00");
        assert_eq!(
            next(at, &local(28, 22, 0, 0)),
            gap_end,
            "from the day before"
        );
        assert_eq!(countdown(at, &local(29, 1, 59, 59)), "in 0:01");
        let last_second = local(29, 1, 59, 59);
        assert!(
            due(at, Some(&last_second), &gap_end),
            "due on the look that reaches 03:00"
        );
        assert!(
            !due(at, Some(&gap_end), &(gap_end + Duration::seconds(1))),
            "and only once"
        );
        assert!(
            !due(
                Some(time(3, 0, 0)),
                Some(&gap_end),
                &(gap_end + Duration::seconds(1))
            ),
            "03:00 itself fired on the same look as the gap"
        );
        assert_eq!(
            next(at, &(gap_end + Duration::seconds(1))),
            local(30, 2, 30, 0),
            "then tomorrow's, a real 02:30"
        );
        // A change at midnight: São Paulo 2018-11-04, 00:00 became 01:00.
        let sao_paulo = chrono_tz::America::Sao_Paulo;
        let before = sao_paulo
            .with_ymd_and_hms(2018, 11, 3, 23, 0, 0)
            .single()
            .unwrap();
        let end = sao_paulo
            .with_ymd_and_hms(2018, 11, 4, 1, 0, 0)
            .single()
            .unwrap();
        assert_eq!(next(Some(time(0, 30, 0)), &before), end);
    }
}
