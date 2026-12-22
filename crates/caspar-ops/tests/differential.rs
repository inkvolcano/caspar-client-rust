//! Show-operation rules and writers, differential (wave 14, item 175).
//!
//! Random (seeded) cases from `oracle/ops_differential/gen_cases.py`, run
//! through the original's rules by `oracle/ops_differential/build.sh` (Qt 6.4,
//! `TZ=UTC`) and here through the port, compared answer for answer:
//!
//! - `find`: find and replace (matches, count, replaced text, excerpt).
//! - `ready`: the readiness check's findings, which servers it asked about,
//!   and the summary line.
//! - `versions`: rundown version names, read back, newest first, which a save
//!   removes, and the dialog's "saved" text.
//! - `shot`: Shotbox rules and the stored `<items>` document.
//! - `time`: time trigger parsing, the badge countdown and when a time is due.
//! - `asrun`: AMCP words, which commands are as-run, the CSV line, the daily
//!   file names and which files expire.
//! - `watch`: watch-folder rules (folders, fresh, gone, the saved "seen" list).
//! - `tpl`: template installer path rules, `QDir::cleanPath`, and what
//!   `installFile` answers and writes.
//!
//! The inputs lean on what tripped ports before: Unicode case folding and full
//! case mapping, UTF-16 order, Unicode spaces, non-ASCII digits, controls and
//! XML/CSV/AMCP specials. Each difference left is named in [`explained`] with
//! the reason; see `DIFFERENCES.md`, "Differential (item 175)".

use std::collections::{BTreeMap, HashSet};
use std::io::Read;

use caspar_common::{
    as_run_log as asrun, find_replace_rules as find, readiness_rules as ready,
    rundown_versions as versions, shotbox_rules as shot, time_trigger_rules as time,
    watch_folder_rules as watch,
};
use caspar_ops::template_installer as tpl;
use chrono::{DateTime, NaiveDateTime, Utc};
use serde_json::{json, Value};

fn gunzip(bytes: &[u8]) -> String {
    let mut text = String::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_string(&mut text)
        .unwrap();
    text
}

/// Qt writes a lone surrogate (half of a pair a QString was cut through) as
/// a `\uD8xx` escape, which a Rust string cannot hold: the port writes U+FFFD
/// there, so the golden is read the same way.
fn lone_surrogates_replaced(line: &str) -> String {
    let hex = |at: usize| -> Option<u16> {
        line.get(at..at + 4)
            .and_then(|h| u16::from_str_radix(h, 16).ok())
    };
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && bytes.get(i + 1) == Some(&b'u') {
            let unit = hex(i + 2).unwrap();
            let pair = (0xD800..0xDC00).contains(&unit)
                && bytes.get(i + 6) == Some(&b'\\')
                && bytes.get(i + 7) == Some(&b'u')
                && hex(i + 8).is_some_and(|low| (0xDC00..0xE000).contains(&low));
            if pair {
                out.push_str(&line[i..i + 12]);
                i += 12;
            } else if (0xD800..0xE000).contains(&unit) {
                out.push_str("\\ufffd");
                i += 6;
            } else {
                out.push_str(&line[i..i + 6]);
                i += 6;
            }
        } else if bytes[i] == b'\\' {
            out.push_str(&line[i..i + 2]);
            i += 2;
        } else {
            let c = line[i..].chars().next().unwrap();
            out.push(c);
            i += c.len_utf8();
        }
    }
    out
}

fn jsonl(text: &str) -> Vec<Value> {
    text.split('\n')
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            serde_json::from_str(&lone_surrogates_replaced(l))
                .unwrap_or_else(|e| panic!("{e}: {l:?}"))
        })
        .collect()
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap()
}

fn i(v: &Value) -> i64 {
    v.as_i64().unwrap()
}

fn b(v: &Value) -> bool {
    v.as_bool().unwrap()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| s(x).to_string())
        .collect()
}

fn at(ms: &Value) -> DateTime<Utc> {
    DateTime::from_timestamp_millis(i(ms)).unwrap()
}

fn stamp(when: Option<NaiveDateTime>) -> String {
    when.map(|w| w.format("%Y-%m-%d %H:%M:%S%.3f").to_string())
        .unwrap_or_default()
}

fn find_case(c: &[Value]) -> Value {
    let options = find::Options {
        match_case: b(&c[4]),
        whole_words: b(&c[5]),
    };
    let (text, what, with) = (s(&c[1]), s(&c[2]), s(&c[3]));
    json!([
        find::matches(text, what, &options),
        find::count(text, what, &options),
        find::replaced(text, what, with, &options),
        find::excerpt(text, what, &options, i(&c[6]) as usize),
    ])
}

fn kind_number(kind: ready::Kind) -> i64 {
    match kind {
        ready::Kind::Server => 0,
        ready::Kind::Locked => 1,
        ready::Kind::Media => 2,
        ready::Kind::Sheet => 3,
    }
}

fn ready_case(c: &[Value]) -> Value {
    let items: Vec<ready::Item> = c[1]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| ready::Item {
            id: i(&a[0]) as i32,
            label: s(&a[1]).into(),
            device: s(&a[2]).into(),
            channel: i(&a[3]) as i32,
            disabled: b(&a[4]),
        })
        .collect();
    let servers = c[2].as_object().unwrap();
    let mut asked = Vec::new();
    let mut findings = ready::check(&items, |name| {
        asked.push(name.to_string());
        servers
            .get(name)
            .map(|a| ready::Server {
                known: b(&a[0]),
                connected: b(&a[1]),
                locked_channels: a[2]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|c| i(c) as i32)
                    .collect::<HashSet<i32>>(),
            })
            .unwrap_or_default()
    });
    let found: Vec<Value> = findings
        .iter()
        .map(|f| json!([kind_number(f.kind), f.item, f.text]))
        .collect();
    for a in c[3].as_array().unwrap() {
        findings.push(ready::Finding {
            kind: if i(&a[0]) == 2 {
                ready::Kind::Media
            } else {
                ready::Kind::Sheet
            },
            item: i(&a[1]) as i32,
            text: s(&a[2]).into(),
        });
    }
    json!([found, asked, ready::summary(&findings)])
}

fn versions_case(c: &[Value]) -> Value {
    let path = s(&c[1]);
    let when = at(&c[2]).naive_utc();
    let names = strings(&c[3]);
    let times: Vec<String> = names
        .iter()
        .map(|n| stamp(versions::version_time(path, n)))
        .collect();
    // QList::mid with a negative start takes the whole list, as keep 0 does.
    let keep = usize::try_from(i(&c[4])).unwrap_or(0);
    json!([
        versions::folder_for(path),
        versions::version_name(path, when),
        caspar_ops::rundown_versions::saved_text(when),
        times,
        versions::versions_among(path, &names),
        versions::beyond_kept(path, &names, keep),
    ])
}

fn shot_case(c: &[Value]) -> Value {
    let items: Vec<caspar_ops::shotbox::ItemXml> = c[9]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            item.as_array()
                .unwrap()
                .iter()
                .map(|f| (s(&f[0]).to_string(), s(&f[1]).to_string()))
                .collect()
        })
        .collect();
    json!([
        shot::accepts(s(&c[1])),
        shot::room(i(&c[2]) as i32),
        shot::move_target(i(&c[3]) as i32, i(&c[4]) as i32, i(&c[5]) as i32),
        shot::drop_notice(i(&c[6]) as i32, i(&c[7]) as i32, i(&c[8]) as i32),
        caspar_ops::shotbox::write_items_envelope(&items),
    ])
}

fn time_case(c: &[Value]) -> Value {
    let t = time::parse(s(&c[1]));
    let (now, last) = (at(&c[2]), at(&c[3]));
    json!([
        time::normalised(s(&c[1])),
        time::countdown(t, &now),
        time::due(t, Some(&last), &now),
    ])
}

fn asrun_case(c: &[Value]) -> Value {
    let line = s(&c[1]);
    let when = at(&c[3]).naive_utc();
    let entry = asrun::from_command(line);
    let parsed = entry
        .as_ref()
        .map(|e| json!([e.channel, e.layer, e.action, e.what]))
        .unwrap_or(Value::Null);
    let csv = entry
        .as_ref()
        .map(|e| json!(asrun::csv_line(when, s(&c[2]), e, line)))
        .unwrap_or(Value::Null);
    let names = strings(&c[4]);
    let dates: Vec<String> = names
        .iter()
        .map(|n| {
            asrun::date_of(n)
                .map(|d| d.format("%Y-%m-%d").to_string())
                .unwrap_or_default()
        })
        .collect();
    json!([
        asrun::words(line),
        parsed,
        csv,
        asrun::file_name(when.date()),
        dates,
        asrun::expired(&names, at(&c[5]).date_naive(), i(&c[6])),
    ])
}

fn watch_case(c: &[Value]) -> Value {
    let folder = s(&c[2]);
    let media: Vec<watch::Media> = c[1]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| watch::Media {
            name: s(&a[0]).into(),
            kind: s(&a[1]).into(),
            timecode: s(&a[2]).into(),
        })
        .collect();
    let names: Vec<String> = media.iter().map(|m| m.name.clone()).collect();
    let in_folder: Vec<bool> = names.iter().map(|n| watch::in_folder(n, folder)).collect();
    let fresh: Vec<Value> = watch::fresh(&media, folder, &strings(&c[3]))
        .iter()
        .map(|m| json!([m.name, m.kind, m.timecode]))
        .collect();
    json!([
        watch::normalise_folder(folder),
        in_folder,
        fresh,
        watch::gone(&media, folder, &strings(&c[4])),
        watch::folders_of(&names),
        watch::join_seen(&strings(&c[3])),
        watch::split_seen(s(&c[5])),
    ])
}

fn files_under(root: &std::path::Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = path.strip_prefix(root).unwrap();
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

fn tpl_case(c: &[Value], scratch: &std::path::Path) -> Value {
    let root = scratch.join("root");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let (pack, path) = (s(&c[1]), s(&c[2]));
    let result = tpl::install_file(root.to_str().unwrap(), pack, path, b"x", s(&c[4]));
    let status = tpl::install_status(&result);
    let error = match &result {
        Err(e) if e.status != 500 => e.message.clone(),
        _ => String::new(),
    };
    json!([
        tpl::is_safe_segment(pack),
        tpl::is_safe_relative_path(path),
        tpl::is_protected(path),
        tpl::clean_path(s(&c[3])),
        status,
        error,
        files_under(&root),
    ])
}

/// `QString::arg(value)` on `text`: every escape with the lowest number
/// (`%1`..`%99`, `%L1`) becomes `value`. The original chains `.arg()` calls,
/// so an escape inside a value put in by an earlier call is filled by a later
/// one.
fn qt_arg(text: &str, value: &str) -> String {
    let units: Vec<char> = text.chars().collect();
    // (start, end, number) of each escape.
    let mut escapes = Vec::new();
    let mut i = 0;
    while i < units.len() {
        if units[i] != '%' {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        if units.get(j) == Some(&'L') {
            j += 1;
        }
        let Some(first) = units.get(j).and_then(|c| c.to_digit(10)) else {
            i += 1;
            continue;
        };
        j += 1;
        let mut number = first;
        if let Some(second) = units.get(j).and_then(|c| c.to_digit(10)) {
            number = number * 10 + second;
            j += 1;
        }
        escapes.push((i, j, number));
        i = j;
    }
    let Some(lowest) = escapes.iter().map(|e| e.2).min() else {
        return text.to_string();
    };
    let mut out = String::new();
    let mut from = 0;
    for (start, end, number) in escapes {
        if number == lowest {
            out.extend(&units[from..start]);
            out.push_str(value);
            from = end;
        }
    }
    out.extend(&units[from..]);
    out
}

/// The readiness check's locked-channel lines as the original writes them:
/// `.arg(label).arg(channel).arg(device)`, one call after another.
fn ready_locked_as_original(case: &[Value]) -> Vec<String> {
    let servers = case[2].as_object().unwrap();
    case[1]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| {
            let (device, channel) = (s(&a[2]), i(&a[3]) as i32);
            !b(&a[4])
                && !device.is_empty()
                && channel > 0
                && servers.get(device).is_some_and(|srv| {
                    b(&srv[0])
                        && srv[2]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|c| i(c) as i32 == channel)
                })
        })
        .map(|a| {
            let text = "'%1' goes to channel %2 on %3, which is locked: it will not play until it is unlocked.";
            let text = qt_arg(text, s(&a[1]));
            let text = qt_arg(&text, &(i(&a[3]) as i32).to_string());
            qt_arg(&text, s(&a[2]))
        })
        .collect()
}

/// Why a difference is not a bug in the port, or `None` when it is one.
fn explained(case: &[Value], ours: &Value, theirs: &Value) -> Option<&'static str> {
    match s(&case[0]) {
        // A label or server name holding "%1".."%99" is filled again by the
        // original's next .arg() call; the port writes the name as it is
        // (the deliberate difference "no %N re-substitution in names").
        // Everything else in the answer must match, and the original's lines
        // must be exactly what chained .arg() calls make.
        "ready" => {
            let mut ours = ours.clone();
            let original = ready_locked_as_original(case);
            let mut locked = original.iter();
            for finding in ours[0].as_array_mut().unwrap() {
                if finding[0] == 1 {
                    finding[2] = json!(locked.next()?);
                }
            }
            (&ours == theirs)
                .then_some("ready: %N in a name filled again by the original's chained .arg()")
        }
        _ => None,
    }
}

// difference: ops/readiness-n-names
// difference: ops/cut-surrogate-pairs
// difference: ops/shotbox-s-stored-document-wrote-items
#[test]
fn ops_rules_match_the_original_on_random_inputs() {
    let cases = jsonl(&gunzip(include_bytes!(
        "golden/differential/cases.jsonl.gz"
    )));
    let answers = jsonl(&gunzip(include_bytes!(
        "golden/differential/answers.jsonl.gz"
    )));
    assert_eq!(cases.len(), answers.len(), "one answer per case");
    let scratch = tempfile::tempdir().unwrap();

    let mut ran: BTreeMap<String, usize> = BTreeMap::new();
    let mut allowed: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut failures = Vec::new();
    let mut failed: BTreeMap<String, usize> = BTreeMap::new();
    for (n, (case, theirs)) in cases.iter().zip(&answers).enumerate() {
        let c = case.as_array().unwrap();
        let kind = s(&c[0]);
        let ours = match kind {
            "find" => find_case(c),
            "ready" => ready_case(c),
            "versions" => versions_case(c),
            "shot" => shot_case(c),
            "time" => time_case(c),
            "asrun" => asrun_case(c),
            "watch" => watch_case(c),
            "tpl" => tpl_case(c, scratch.path()),
            other => panic!("unknown case kind {other}"),
        };
        *ran.entry(kind.to_string()).or_default() += 1;
        // The oracle also says whether QXmlStreamWriter flagged an error (a
        // character XML cannot hold, which it leaves out); the panel never
        // reads that flag, so only the document is compared.
        let theirs = &if kind == "shot" {
            Value::Array(theirs.as_array().unwrap()[..5].to_vec())
        } else {
            theirs.clone()
        };
        // The original ran on Linux. On Windows cleanPath reads `\\` as `/` and
        // keeps the `//` of a UNC path; every other answer stays.
        let mut theirs = theirs.clone();
        if cfg!(windows) && kind == "tpl" {
            let path = s(&c[3]);
            if path.contains('\\') || path.starts_with("//") {
                theirs[3] = Value::String(tpl::clean_path(&path.replace('\\', "/")));
            }
        }
        let theirs = &theirs;
        if &ours == theirs {
            continue;
        }
        if let Some(why) = explained(c, &ours, theirs) {
            *allowed.entry(why).or_default() += 1;
            continue;
        }
        *failed.entry(kind.to_string()).or_default() += 1;
        failures.push(format!(
            "case {} {case}\n  original: {theirs}\n  port:     {ours}",
            n + 1
        ));
    }
    eprintln!("ran {ran:?}; explained differences {allowed:?}; unexplained {failed:?}");
    // OPS_DIFFERENTIAL_OUT=<file> keeps every unexplained difference.
    if let Ok(path) = std::env::var("OPS_DIFFERENTIAL_OUT") {
        std::fs::write(path, failures.join("\n")).unwrap();
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases differ from the original:\n{}",
        failures.len(),
        cases.len(),
        failures
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
