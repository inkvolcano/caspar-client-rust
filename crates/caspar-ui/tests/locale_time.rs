//! Locale, time zone and daylight saving (wave 11, item 146).
//!
//! Replays `oracle/locale_time/cases.txt` through the Rust rules and compares
//! with what the original printed (`oracle/locale_time/build.sh`, Qt 6.4 run
//! with `TZ=<zone>` under eight locales, which all printed the same bytes):
//!
//! - `sim`: time triggers looked at every second (and every 7 s, a late
//!   timer) for three hours around each daylight-saving change: which fire,
//!   when, and the badge countdown every quarter of an hour.
//! - `fmt`: every local-time stamp the client writes (as-run line and file,
//!   version and backup names, bug report folder and log names, start marker,
//!   log line, run sheet, versions dialog, log viewer, clock and its GMT
//!   offset, timing bar) at instants either side of each change.
//! - `parse`: stamps read back (rundown versions, server media dates, the
//!   start marker) at wall times in the skipped and repeated hours.
//!
//! The Rust zone is a `chrono_tz::Tz` standing in for `chrono::Local`: the
//! rules are generic over the zone, and the shell passes `Local::now()`.
//!
//! Where Qt's answer depends on glibc's `mktime` (which of the two moments a
//! wall time in the repeated hour means), the two sides are not compared
//! line for line; the Rust rule is asserted instead. See
//! `crates/caspar-ops/DIFFERENCES.md`, "Daylight saving".

use std::collections::BTreeMap;
use std::io::Read;

use caspar_common::{
    as_run_log, bug_report_rules, media_listing, rundown_versions, server_releases, startup_guard,
    time_trigger_rules as rules,
};
use caspar_ops::time_triggers::TimeTriggers;
use caspar_panel_status::clock::{gmt_offset_string, Zone};
use chrono::{DateTime, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike, Utc};
use chrono_tz::Tz;

fn golden() -> Vec<(String, Vec<String>)> {
    let mut text = String::new();
    flate2::read::GzDecoder::new(&include_bytes!("golden/locale_time/locale_time.txt.gz")[..])
        .read_to_string(&mut text)
        .unwrap();
    let mut cases: Vec<(String, Vec<String>)> = Vec::new();
    for line in text.lines() {
        if let Some(case) = line.strip_prefix("> ") {
            cases.push((case.to_string(), Vec::new()));
        } else {
            cases.last_mut().unwrap().1.push(line.to_string());
        }
    }
    cases
}

fn zone(name: &str) -> Tz {
    name.parse().unwrap()
}

fn instant(zone: &Tz, secs: i64) -> DateTime<Tz> {
    zone.timestamp_opt(secs, 0).unwrap()
}

/// Whether `at` names two moments on any day the run passes through.
fn repeated(zone: &Tz, at: NaiveTime, from: i64, to: i64) -> bool {
    let first = instant(zone, from).naive_local().date();
    let last = instant(zone, to).naive_local().date();
    let mut day = first;
    while day <= last {
        if matches!(
            zone.from_local_datetime(&NaiveDateTime::new(day, at)),
            LocalResult::Ambiguous(..)
        ) {
            return true;
        }
        day = day.succ_opt().unwrap();
    }
    false
}

/// What `TimeTriggerRules` does in `zone`, as the oracle prints it.
fn simulate(zone: &Tz, start: i64, length: i64, stride: i64, times: &[NaiveTime]) -> Vec<String> {
    let mut out = Vec::new();
    let mut last_look = instant(zone, start - 1);
    let mut t = start;
    while t <= start + length {
        let now = instant(zone, t);
        let sample = (t - start) % 900 < stride;
        for &at in times {
            if rules::due(Some(at), Some(&last_look), &now) {
                out.push(format!(
                    "fire {} {t} {}",
                    at.format("%H:%M:%S"),
                    now.format("%H:%M:%S")
                ));
            }
            if sample {
                out.push(format!(
                    "countdown {} {t} {} {}",
                    at.format("%H:%M:%S"),
                    now.format("%H:%M:%S"),
                    rules::countdown(Some(at), &now)
                ));
            }
        }
        last_look = now;
        t += stride;
    }
    out
}

fn trigger_of(line: &str) -> &str {
    line.split(' ').nth(1).unwrap()
}

fn check_sim(zone_name: &str, args: &[&str], want: &[String]) {
    let tz = zone(zone_name);
    let start: i64 = args[0].parse().unwrap();
    let length: i64 = args[1].parse().unwrap();
    let stride: i64 = args[2].parse().unwrap();
    let times: Vec<NaiveTime> = args[3]
        .split(',')
        .map(|t| rules::parse(t).unwrap())
        .collect();
    let got = simulate(&tz, start, length, stride, &times);

    // Times that fall in a repeated hour are left to the rule below; Qt's
    // answer for them is glibc's.
    let doubled: Vec<String> = times
        .iter()
        .filter(|&&at| repeated(&tz, at, start, start + length))
        .map(|at| at.format("%H:%M:%S").to_string())
        .collect();
    let compared = |lines: &[String]| -> Vec<String> {
        lines
            .iter()
            .filter(|l| !doubled.iter().any(|d| d == trigger_of(l)))
            .cloned()
            .collect()
    };
    assert_eq!(
        compared(&got),
        compared(want),
        "sim {zone_name} {}",
        args.join(" ")
    );

    for at in &doubled {
        let fires: Vec<i64> = got
            .iter()
            .filter(|l| l.starts_with("fire ") && trigger_of(l) == at)
            .map(|l| l.split(' ').nth(2).unwrap().parse().unwrap())
            .collect();
        // The clock shows it twice, an hour (or half an hour) apart; the
        // original fires both on glibc for all but the first second of the
        // repeated hour.
        assert_eq!(fires.len(), 2, "{zone_name} {at} fires at each: {fires:?}");
        let gap = fires[1] - fires[0];
        assert!(
            (gap - 3600).abs() < stride || (gap - 1800).abs() < stride,
            "{zone_name} {at}: {fires:?}"
        );
        let qt_fires = want
            .iter()
            .filter(|l| l.starts_with("fire ") && trigger_of(l) == at)
            .count();
        assert!(
            (1..=2).contains(&qt_fires),
            "{zone_name} {at}: the original fired {qt_fires} times"
        );
        // A countdown is to the next moment the clock shows it.
        for line in got
            .iter()
            .filter(|l| l.starts_with("countdown ") && trigger_of(l) == at)
        {
            let t: i64 = line.split(' ').nth(2).unwrap().parse().unwrap();
            let now = instant(&tz, t);
            let next = rules::next(rules::parse(at), &now);
            assert!(next > now && next.naive_local().time() == rules::parse(at).unwrap());
            let seconds = (next - now).num_seconds();
            assert!(seconds <= 25 * 3600, "{line}");
        }
    }
}

fn format_at(zone_name: &str, secs: i64) -> Vec<String> {
    let tz = zone(zone_name);
    let when = tz.timestamp_millis_opt(secs * 1000 + 42).unwrap();
    let local = when.naive_local();
    let entry = as_run_log::Entry {
        channel: 1,
        layer: 10,
        action: "PLAY".into(),
        what: "AMB".into(),
    };
    let source = caspar_sheets::run_sheet::RunSheetSource::default();
    let summary = caspar_sheets::run_sheet::summary(&source, local);
    let runsheet = summary
        .strip_prefix("Run sheet, ")
        .and_then(|s| s.split(". Running").next())
        .unwrap()
        .to_string();
    let other_day = NaiveDate::from_ymd_opt(2000, 1, 1).unwrap();
    let offset = Zone::Named(tz).offset_at(when.with_timezone(&Utc));
    vec![
        format!(
            "asrun {}",
            as_run_log::csv_line(local, "Main", &entry, "PLAY 1-10 AMB")
        ),
        format!("asrun-file {}", as_run_log::file_name(local.date())),
        format!(
            "version {}",
            rundown_versions::version_name("/shows/Show.xml", local)
        ),
        format!(
            "bugreport {} {}",
            bug_report_rules::report_folder_name(local),
            bug_report_rules::log_file_names(local.date()).join(" ")
        ),
        format!(
            "backup {}",
            server_releases::config_backup_name_at(local, |_| true)
        ),
        format!(
            "marker {}",
            startup_guard::marker_text(42, Some(local), "322").replace('\n', "|")
        ),
        format!("log {}", caspar_log::line::timestamp(&local)),
        format!("runsheet {runsheet}"),
        format!(
            "versions-dialog {}",
            caspar_ops::rundown_versions::saved_text(local)
        ),
        format!(
            "log-viewer {}",
            caspar_panel_status::log_viewer::day_label(
                &format!("Client_{}.log", local.format("%Y-%m-%d")),
                other_day
            )
        ),
        format!(
            "clock {} {}",
            local.format("%H:%M:%S"),
            gmt_offset_string(offset)
        ),
        format!("timing-bar {}", local.num_seconds_from_midnight()),
        format!(
            "utc {}",
            when.with_timezone(&Utc).format("%Y-%m-%dT%H:%M:%SZ")
        ),
    ]
}

/// A stamp read back: the original's instant, or `invalid` when the wall time
/// is in the skipped hour. The Rust readers return the wall time and leave
/// the zone to whoever compares instants.
fn check_parse(zone_name: &str, stamp: &str, want: &[String]) {
    let tz = zone(zone_name);
    let spaced = stamp.replace('_', " ");
    let compact = stamp.replace(['-', '_'], "");
    let iso = format!(
        "{}T{}:{}:{}",
        &spaced[..10],
        &spaced[11..13],
        &spaced[13..15],
        &spaced[15..17]
    );
    let got = [
        (
            "version-time",
            rundown_versions::version_time("/shows/Show.xml", &format!("Show {spaced}.xml")),
        ),
        ("media-date", media_listing::date_from(&compact)),
        (
            "marker-when",
            startup_guard::parse_marker(&format!("pid=1\nwhen={iso}\n")).when,
        ),
    ];
    for ((name, wall), line) in got.iter().zip(want) {
        let (label, rest) = line.split_once(' ').unwrap();
        assert_eq!(label, *name);
        let wall = wall.unwrap_or_else(|| panic!("{zone_name} {stamp}: {name} read nothing"));
        let resolved = tz.from_local_datetime(&wall);
        if rest.starts_with("invalid") {
            // Qt has no such moment and drops the stamp; Rust keeps the wall
            // time it names (DIFFERENCES.md). It is in the gap.
            assert!(
                matches!(resolved, LocalResult::None),
                "{zone_name} {stamp}: Qt invalid but {wall} exists"
            );
            continue;
        }
        let qt_secs: i64 = rest.split(' ').next().unwrap().parse().unwrap();
        match resolved {
            LocalResult::Single(one) => {
                assert_eq!(one.timestamp(), qt_secs, "{zone_name} {stamp} {name}")
            }
            LocalResult::Ambiguous(a, b) => assert!(
                a.timestamp() == qt_secs || b.timestamp() == qt_secs,
                "{zone_name} {stamp} {name}"
            ),
            LocalResult::None => panic!("{zone_name} {stamp}: Qt valid, Rust in a gap"),
        }
    }
}

#[test]
fn locale_time_and_dst_match_the_original() {
    let cases = golden();
    assert!(cases.len() > 200, "golden has {} cases", cases.len());
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    for (case, want) in &cases {
        let fields: Vec<&str> = case.split(' ').collect();
        *kinds.entry(fields[0]).or_default() += 1;
        match fields[0] {
            "sim" => check_sim(fields[1], &fields[2..], want),
            "fmt" => assert_eq!(
                format_at(fields[1], fields[2].parse().unwrap()),
                *want,
                "{case}"
            ),
            "parse" => check_parse(fields[1], fields[2], want),
            other => panic!("unknown case {other}"),
        }
    }
    assert!(
        kinds["sim"] >= 20 && kinds["fmt"] >= 100 && kinds["parse"] >= 50,
        "{kinds:?}"
    );
}

/// The bug this item found: with wall-clock (naive) times the spring change
/// was an hour-long look, past the one-minute catch-up, so a trigger at 03:00
/// never fired; the autumn change made the clock go backwards.
// difference: ops/time-in-skipped-spring-hour-fires-at-gap-end
#[test]
fn a_trigger_right_after_the_spring_change_fires() {
    let tz = zone("Europe/Amsterdam");
    // 2026-03-29 01:59:59 CET, then 03:00:00 CEST one second later.
    let before = instant(&tz, 1_774_745_999);
    let after = instant(&tz, 1_774_746_000);
    let at = rules::parse("03:00:00");
    assert!(rules::due(at, Some(&before), &after));
    assert_eq!(rules::countdown(at, &before), "in 0:01");
    // 02:30 is not a time that day: it fires at the end of the gap, with
    // 03:00 (nick's decision Q7; the original waited for tomorrow).
    assert_eq!(rules::countdown(rules::parse("02:30"), &before), "in 0:01");
    assert!(rules::due(rules::parse("02:30"), Some(&before), &after));
}

/// The shell's `TimeTriggers` goes through the same rules with the zone.
#[test]
fn time_triggers_fire_once_across_the_spring_change() {
    use caspar_ops::host::{ItemData, PlayoutType};
    use caspar_ops::mock::MockRundown;
    let tz = zone("Europe/Amsterdam");
    let mut rundown = MockRundown::new("/shows/a.xml");
    let item = rundown.add(
        None,
        ItemData {
            label: "Night ident".into(),
            fire_at: "03:00:00".into(),
            ..Default::default()
        },
    );
    let mut triggers: TimeTriggers<Tz> = TimeTriggers::new();
    let mut events = Vec::new();
    triggers.start(
        instant(&tz, 1_774_745_990),
        &mut [&mut rundown],
        &mut events,
    );
    triggers.set_armed(
        true,
        instant(&tz, 1_774_745_990),
        &mut [&mut rundown],
        &mut events,
    );
    for t in 1_774_745_991..1_774_746_010 {
        triggers.tick(instant(&tz, t), &mut [&mut rundown], &mut events);
    }
    assert_eq!(rundown.executed, vec![(item, PlayoutType::Play, false)]);
}
