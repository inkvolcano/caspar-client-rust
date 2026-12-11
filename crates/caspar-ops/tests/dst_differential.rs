//! Daylight saving, differential (wave 13, item 172).
//!
//! Random (seeded) cases from `oracle/dst_triggers/gen_cases.py`, replayed
//! through the original's rules by `oracle/dst_triggers/build.sh` (Qt 6.4,
//! `TZ=<zone>`) and here through the port, in Europe/Amsterdam and four
//! southern-hemisphere zones (Sydney, Santiago at midnight, Auckland, Lord
//! Howe's half hour), around both changes of 2026:
//!
//! - `look`: [`TimeTriggers`] armed, then ticked by a timer that is late,
//!   early, asleep for minutes, or sees the clock stepped back: every badge
//!   countdown and every fire.
//! - `asrun`: [`AsRunWriter`] given commands across the change: the file each
//!   goes to and the line written.
//! - `versions`: rundown version names around the change, read back, newest
//!   first, and which a save removes.
//!
//! Auto-save copies are named after the rundown only (no time), and their
//! timer counts real minutes, so a change does not reach them.
//!
//! Where Qt's answer comes from glibc's `mktime` (which of the two moments a
//! wall time in the repeated hour is), the line is not compared byte for byte;
//! the port's rule is asserted instead. See `DIFFERENCES.md`, "Daylight
//! saving", and `docs/known-issues-in-cpp-client.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

use caspar_common::{rundown_versions as versions, time_trigger_rules as rules};
use caspar_ops::as_run_writer::AsRunWriter;
use caspar_ops::host::{ItemData, MemoryConfig};
use caspar_ops::mock::MockRundown;
use caspar_ops::time_triggers::TimeTriggers;
use chrono::{DateTime, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};
use chrono_tz::Tz;

fn gunzip(bytes: &[u8]) -> String {
    let mut text = String::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_string(&mut text)
        .unwrap();
    text
}

/// The cases, numbered from 1 as the oracle numbers them.
fn cases() -> Vec<String> {
    gunzip(include_bytes!("golden/dst_triggers/cases.txt.gz"))
        .lines()
        .map(str::to_string)
        .collect()
}

/// What the original printed, by case number.
fn golden() -> BTreeMap<usize, Vec<String>> {
    let mut out: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut current = 0;
    for line in gunzip(include_bytes!("golden/dst_triggers/dst_triggers.txt.gz")).lines() {
        if let Some(head) = line.strip_prefix("> ") {
            current = head.split(' ').next().unwrap().parse().unwrap();
            out.insert(current, Vec::new());
        } else {
            out.get_mut(&current).unwrap().push(line.to_string());
        }
    }
    out
}

fn zone(name: &str) -> Tz {
    name.parse().unwrap()
}

fn at_ms(tz: &Tz, ms: i64) -> DateTime<Tz> {
    tz.timestamp_millis_opt(ms).unwrap()
}

fn numbers(list: &str) -> Vec<i64> {
    list.split(',').map(|n| n.parse().unwrap()).collect()
}

/// Whether `at` on `day` names two moments: Qt's pick is glibc's.
fn ambiguous(tz: &Tz, day: NaiveDate, at: NaiveTime) -> bool {
    matches!(
        tz.from_local_datetime(&NaiveDateTime::new(day, at)),
        LocalResult::Ambiguous(..)
    )
}

/// Whether Qt's answer at this look can depend on glibc: the trigger's time
/// is a repeated wall time on a day the rules build a moment for.
fn glibc_dependent(tz: &Tz, at: NaiveTime, previous: &DateTime<Tz>, now: &DateTime<Tz>) -> bool {
    [previous, now].iter().any(|t| {
        let day = t.naive_local().date();
        ambiguous(tz, day, at) || ambiguous(tz, day.succ_opt().unwrap(), at)
    })
}

/// The port's lines for a `look` case, each tagged with whether it is
/// compared byte for byte.
fn look(tz: &Tz, args: &[&str]) -> (Vec<(bool, String)>, Vec<NaiveTime>) {
    let texts: Vec<&str> = args[0].split(',').collect();
    let times: Vec<NaiveTime> = texts.iter().map(|t| rules::parse(t).unwrap()).collect();
    let mut t: i64 = args[1].parse().unwrap();
    let steps = numbers(args[2]);

    let mut rundown = MockRundown::new("/shows/Show.xml");
    let ids: Vec<_> = texts
        .iter()
        .map(|fire_at| {
            rundown.add(
                None,
                ItemData {
                    label: "Item".into(),
                    fire_at: fire_at.to_string(),
                    ..Default::default()
                },
            )
        })
        .collect();
    let mut triggers: TimeTriggers<Tz> = TimeTriggers::new();
    let mut events = Vec::new();
    let mut out = Vec::new();
    let mut previous = at_ms(tz, t);
    for index in 0..=steps.len() {
        if index > 0 {
            t += steps[index - 1];
        }
        let now = at_ms(tz, t);
        rundown.executed.clear();
        if index == 0 {
            // TimeTriggers' first tick and Arm Time Triggers, at one instant.
            triggers.start(now, &mut [&mut rundown], &mut events);
            triggers.set_armed(true, now, &mut [&mut rundown], &mut events);
        } else {
            triggers.tick(now, &mut [&mut rundown], &mut events);
        }
        let odd = index > 0 && (steps[index - 1] <= 0 || steps[index - 1] > 1100);
        let badges = index % 97 == 0 || odd;
        let fired: BTreeSet<_> = rundown.executed.iter().map(|(id, ..)| *id).collect();
        for (i, (&at, id)) in times.iter().zip(&ids).enumerate() {
            let exact = !glibc_dependent(tz, at, &previous, &now);
            if badges {
                let text = &triggers.badge(0, *id).unwrap().text;
                let text = text.strip_prefix("\u{23f0} ").unwrap();
                out.push((exact, format!("badge {index} {i} {text}")));
            }
            if fired.contains(id) {
                out.push((
                    exact,
                    format!(
                        "fire {index} {i} {} {}",
                        at.format("%H:%M:%S"),
                        now.format("%H:%M:%S%.3f")
                    ),
                ));
            }
        }
        previous = now;
    }
    (out, times)
}

fn trigger_index(line: &str) -> usize {
    line.split(' ').nth(2).unwrap().parse().unwrap()
}

fn check_look(case: usize, tz: &Tz, args: &[&str], want: &[String]) {
    let (got, times) = look(tz, args);
    // A (look, row) pair Qt answers through glibc on this run.
    let loose: BTreeSet<(String, String)> = got
        .iter()
        .filter(|(exact, _)| !exact)
        .map(|(_, l)| {
            let mut w = l.split(' ').skip(1);
            (w.next().unwrap().to_string(), w.next().unwrap().to_string())
        })
        .collect();
    let key = |l: &str| {
        let mut w = l.split(' ').skip(1);
        (w.next().unwrap().to_string(), w.next().unwrap().to_string())
    };
    let strict = |lines: Vec<&String>| -> Vec<String> {
        lines
            .into_iter()
            .filter(|l| !loose.contains(&key(l)))
            .cloned()
            .collect()
    };
    let got_lines: Vec<&String> = got.iter().map(|(_, l)| l).collect();
    let mine = strict(got_lines.clone());
    let theirs = strict(want.iter().collect());
    if mine != theirs {
        let first = mine
            .iter()
            .zip(&theirs)
            .position(|(a, b)| a != b)
            .unwrap_or(mine.len().min(theirs.len()));
        panic!(
            "case {case} ({}): first difference at line {first}\n port: {:?}\n Qt:   {:?}",
            tz.name(),
            mine.get(first),
            theirs.get(first)
        );
    }
    // The loose rows: the port fires once at each moment the clock shows the
    // time, and Qt fires at most as often.
    for (i, at) in times.iter().enumerate() {
        let fires = |lines: &mut dyn Iterator<Item = &String>| {
            lines
                .filter(|l| l.starts_with("fire ") && trigger_index(l) == i)
                .count()
        };
        let mine = fires(&mut got_lines.iter().copied());
        let theirs = fires(&mut want.iter());
        assert!(
            theirs <= mine,
            "case {case} {} {at}: Qt fired {theirs}, the port {mine}",
            tz.name()
        );
    }
}

fn check_asrun(case: usize, tz: &Tz, args: &[&str], want: &[String]) {
    let dir = tempfile::tempdir().unwrap();
    let mut config = MemoryConfig::default();
    config
        .0
        .insert("AsRunFolder".into(), dir.path().display().to_string());
    let mut writer = AsRunWriter::new();
    let mut t: i64 = args[0].parse().unwrap();
    let steps = numbers(args[1]);
    let mut got = Vec::new();
    let mut open = None;
    for i in 0..=steps.len() {
        if i > 0 {
            t += steps[i - 1];
        }
        let now = at_ms(tz, t).naive_local();
        writer.command_sent(&config, "Main", "PLAY 1-10 AMB", now);
        let name = writer
            .file_name()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_string();
        if open.as_ref() != Some(&name) {
            got.push(format!("open {name}"));
            open = Some(name);
        }
        let file = std::fs::read_to_string(writer.file_name()).unwrap();
        let last = file.trim_end_matches("\r\n").rsplit("\r\n").next().unwrap();
        got.push(format!("line {last}"));
    }
    assert_eq!(got, want, "case {case} asrun {}", tz.name());
}

fn check_versions(case: usize, tz: &Tz, args: &[&str], want: &[String]) {
    let keep: usize = args[0].parse().unwrap();
    let names: Vec<String> = args[1..].iter().map(|n| n.replace('_', " ")).collect();
    let rundown = "/shows/Show.xml";
    let mut qt_time: BTreeMap<String, Option<i64>> = BTreeMap::new();
    for line in want.iter().filter(|l| l.starts_with("time ")) {
        let (name, secs) = line["time ".len()..].rsplit_once(" = ").unwrap();
        qt_time.insert(name.to_string(), secs.parse().ok());
    }
    for name in &names {
        let wall = versions::version_time(rundown, name);
        let qt = qt_time[name];
        match wall.map(|w| tz.from_local_datetime(&w)) {
            None => assert_eq!(qt, None, "case {case} {name}"),
            Some(LocalResult::Single(t)) => {
                assert_eq!(qt, Some(t.timestamp()), "case {case} {name}")
            }
            // Qt: no such time. The port keeps the wall time (caspar-common
            // DIFFERENCES); checked below.
            Some(LocalResult::None) => assert_eq!(qt, None, "case {case} {name}"),
            // glibc picks one of the two.
            Some(LocalResult::Ambiguous(a, b)) => assert!(
                qt == Some(a.timestamp()) || qt == Some(b.timestamp()),
                "case {case} {name}: Qt {qt:?}"
            ),
        }
    }
    let list = |prefix: &str| -> Vec<String> {
        let line = want.iter().find(|l| l.starts_with(prefix)).unwrap();
        let rest = &line[prefix.len()..];
        if rest.is_empty() {
            Vec::new()
        } else {
            rest.split('|').map(str::to_string).collect()
        }
    };
    let (qt_among, qt_beyond) = (list("among "), list("beyond "));
    let among = versions::versions_among(rundown, &names);
    let beyond = versions::beyond_kept(rundown, &names, keep);

    // Names in the skipped hour are versions to the port, not to Qt.
    let skipped = |n: &String| {
        matches!(
            versions::version_time(rundown, n).map(|w| tz.from_local_datetime(&w)),
            Some(LocalResult::None)
        )
    };
    let shown: Vec<String> = among.iter().filter(|n| !skipped(n)).cloned().collect();
    // Same files, in the same order; the order of two names with the same
    // time (the same name twice) is std::sort's.
    let order = |v: &[String]| -> Vec<Option<NaiveDateTime>> {
        v.iter()
            .map(|n| versions::version_time(rundown, n))
            .collect()
    };
    let mut sorted_shown = shown.clone();
    sorted_shown.sort();
    let mut sorted_qt = qt_among.clone();
    sorted_qt.sort();
    assert_eq!(
        sorted_shown,
        sorted_qt,
        "case {case} versions {}",
        tz.name()
    );
    assert_eq!(
        order(&shown),
        order(&qt_among),
        "case {case} order {}",
        tz.name()
    );
    if among.iter().all(|n| !skipped(n)) {
        let mut b = beyond.clone();
        b.sort();
        let mut q = qt_beyond.clone();
        q.sort();
        assert_eq!(b, q, "case {case} beyond {}", tz.name());
    }
}

// difference: ops/fire-time-inside-repeated-autumn-hour
// difference: ops/time-in-skipped-spring-hour-fires-at-gap-end
#[test]
fn time_triggers_as_run_and_versions_match_the_original_across_dst() {
    let golden = golden();
    let cases = cases();
    assert!(cases.len() >= 100, "{} cases", cases.len());
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for (n, case) in cases.iter().enumerate() {
        let number = n + 1;
        let f: Vec<&str> = case.split(' ').collect();
        let tz = zone(f[1]);
        let want = &golden[&number];
        match f[0] {
            "look" => check_look(number, &tz, &f[2..], want),
            "asrun" => check_asrun(number, &tz, &f[2..], want),
            "versions" => check_versions(number, &tz, &f[2..], want),
            other => panic!("unknown case {other}"),
        }
        *counts.entry(f[0]).or_default() += 1;
    }
    assert_eq!(counts.len(), 3);
}
