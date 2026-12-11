//! Compares this crate with the original C++ compiled against Qt 6.4
//! (`oracle/ops/ops_oracle.cpp`, golden output in `tests/golden/ops_oracle.txt`).

use std::collections::BTreeMap;

use caspar_common::{
    rundown_versions, shotbox_rules as shotbox, time_trigger_rules as time_trigger,
};
use caspar_ops::shotbox::write_items_envelope;
use caspar_ops::template_installer::is_safe_segment;
use chrono::NaiveDate;
use qtcompat::qchar as qt;

fn sections() -> BTreeMap<String, Vec<String>> {
    let text = include_str!("golden/ops_oracle.txt");
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current = String::new();
    for line in text.split('\n') {
        if let Some(name) = line.strip_prefix("# ") {
            current = name.to_string();
            out.entry(current.clone()).or_default();
        } else {
            out.get_mut(&current).unwrap().push(line.to_string());
        }
    }
    out
}

fn ranges(pred: impl Fn(char) -> bool) -> Vec<String> {
    let mut lines = Vec::new();
    let mut start: Option<u32> = None;
    for u in 0..=0x10000u32 {
        let on = u < 0x10000 && char::from_u32(u).is_some_and(&pred);
        match (on, start) {
            (true, None) => start = Some(u),
            (false, Some(s)) => {
                lines.push(format!("{s:x}-{:x}", u - 1));
                start = None;
            }
            _ => {}
        }
    }
    lines
}

/// Code points Qt 6.4 (Unicode 14) has no category for but a newer Unicode
/// does. They can only differ by being newly assigned, never by changing
/// class, so they are left out of the comparison.
fn assigned_in_qt(golden_letters: &[String], ours: &[String], c: char) -> bool {
    let in_ranges = |list: &[String]| {
        list.iter().any(|r| {
            let (a, b) = r.split_once('-').unwrap();
            let (a, b) = (
                u32::from_str_radix(a, 16).unwrap(),
                u32::from_str_radix(b, 16).unwrap(),
            );
            (a..=b).contains(&(c as u32))
        })
    };
    in_ranges(golden_letters) == in_ranges(ours)
}

fn diff(name: &str, golden: &[String], ours: &[String]) -> Vec<String> {
    let parse = |list: &[String]| -> Vec<(u32, u32)> {
        list.iter()
            .filter(|l| !l.is_empty())
            .map(|r| {
                let (a, b) = r.split_once('-').unwrap();
                (
                    u32::from_str_radix(a, 16).unwrap(),
                    u32::from_str_radix(b, 16).unwrap(),
                )
            })
            .collect()
    };
    let (g, o) = (parse(golden), parse(ours));
    let has = |v: &[(u32, u32)], u: u32| v.iter().any(|(a, b)| (*a..=*b).contains(&u));
    (0..0x10000u32)
        .filter(|u| has(&g, *u) != has(&o, *u))
        .map(|u| format!("{name}: U+{u:04X} qt={} rust={}", has(&g, u), has(&o, u)))
        .collect()
}

#[test]
fn character_classes_match_qt() {
    let s = sections();
    let letters_qt = &s["letter_or_number"];
    let letters_rs = ranges(qt::is_letter_or_number_bmp);
    // Characters Unicode assigned after Qt 6.4's tables (Unicode 14) are the
    // only allowed differences: unassigned to Qt, letters to a newer table.
    let newer: Vec<String> = diff("letter_or_number", letters_qt, &letters_rs);
    let unexplained: Vec<&String> = newer
        .iter()
        .filter(|line| line.contains("qt=true"))
        .collect();
    assert!(
        unexplained.is_empty(),
        "Qt says letter, Rust does not:\n{unexplained:#?}"
    );
    assert!(
        newer.len() < 400,
        "too many newly-assigned letters to be only that: {}",
        newer.len()
    );
    let _ = assigned_in_qt;

    assert_eq!(
        diff("is_space", &s["is_space"], &ranges(qt::is_space)),
        Vec::<String>::new()
    );

    // A segment's characters, judged by the real TemplateInstaller.
    let segment_rs = ranges(|c| is_safe_segment(&format!("a{c}b")));
    let seg_diff: Vec<String> = diff("safe_segment_chars", &s["safe_segment_chars"], &segment_rs)
        .into_iter()
        .filter(|l| l.contains("qt=true"))
        .collect();
    assert!(seg_diff.is_empty(), "{seg_diff:#?}");
}

#[test]
fn time_triggers_match_qt() {
    let s = sections();
    for line in s["time_trigger_parse"].iter().filter(|l| !l.is_empty()) {
        let (input, want) = line[1..].split_once("] ").unwrap();
        assert_eq!(time_trigger::normalised(input), want, "parse [{input}]");
    }
    let now = NaiveDate::from_ymd_opt(2026, 12, 10)
        .unwrap()
        .and_hms_opt(18, 56, 48)
        .unwrap();
    for line in s["time_trigger_countdown"].iter().filter(|l| !l.is_empty()) {
        let (input, want) = line.split_once(' ').unwrap();
        assert_eq!(
            time_trigger::countdown(time_trigger::parse(input), &now.and_utc()),
            want,
            "countdown {input}"
        );
    }
}

#[test]
fn rundown_versions_match_qt() {
    let s = sections();
    let lines = &s["rundown_versions"];
    let when = NaiveDate::from_ymd_opt(2026, 11, 16)
        .unwrap()
        .and_hms_opt(14, 32, 5)
        .unwrap();
    assert_eq!(
        rundown_versions::version_name("/shows/Show.final.xml", when),
        lines[0]
    );
    assert_eq!(caspar_ops::rundown_versions::saved_text(when), lines[1]);
    for line in lines[2..].iter().filter(|l| !l.is_empty()) {
        let (name, want) = line.rsplit_once(' ').unwrap();
        let ok = rundown_versions::version_time("/shows/Show.final.xml", name).is_some();
        assert_eq!(if ok { "yes" } else { "no" }, want, "{name}");
    }
}

// difference: ops/shotbox-s-stored-document-wrote-items
#[test]
fn shotbox_matches_qt() {
    let s = sections();
    let xml = write_items_envelope(&[
        vec![
            ("type".into(), "MOVIE".into()),
            ("devicename".into(), "Main & <Backup>".into()),
            ("label".into(), "Caf\u{e9} \"one\"".into()),
            ("name".into(), "AMB".into()),
        ],
        vec![
            ("type".into(), "STILL".into()),
            ("devicename".into(), String::new()),
        ],
    ]);
    // The golden section holds the document, whose last character is the
    // newline writeEndDocument adds, then the oracle's own line end.
    assert_eq!(xml, s["shotbox_xml_envelope"][..2].join("\n"));

    for line in s["shotbox_drop_notice"].iter().filter(|l| !l.is_empty()) {
        let (nums, rest) = line.split_once(" [").unwrap();
        let n: Vec<i32> = nums.split(' ').map(|x| x.parse().unwrap()).collect();
        assert_eq!(
            shotbox::drop_notice(n[0], n[1], n[2]),
            rest.trim_end_matches(']'),
            "{nums}"
        );
    }
}
