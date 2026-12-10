//! Replays `tests/golden/rundown_helper.cases` and compares every answer with
//! `tests/golden/rundown_helper.golden`, which `oracle/rundown_helper/build.sh`
//! writes by running the original `src/Widgets/Rundown/RundownWidgetHelper.h`
//! (compiled against Qt 6, with DatabaseManager's lookups served from the same
//! in-memory tables) over the same cases.
//!
//! The cases file format is described in
//! `oracle/rundown_helper/rundown_helper_oracle.cpp`. Numbers in the golden
//! file are `QString::number(d, 'g', 17)` and are compared as numbers.

use std::collections::HashMap;

use caspar_common::rundown_helper::{
    channel_fps, format_timecode, human_readable_duration, timecode_to_seconds, DisplaySettings,
};

const CASES: &str = include_str!("golden/rundown_helper.cases");
const GOLDEN: &str = include_str!("golden/rundown_helper.golden");

fn number(text: &str) -> f64 {
    text.parse()
        .unwrap_or_else(|_| panic!("a number in the cases file: {text}"))
}

fn int(text: &str) -> i32 {
    text.parse()
        .unwrap_or_else(|_| panic!("an integer in the cases file: {text}"))
}

enum Answer {
    Text(String),
    Number(f64),
}

#[test]
fn every_case_matches_the_original() {
    let mut settings: HashMap<String, String> = HashMap::new();
    let mut devices: HashMap<String, String> = HashMap::new();
    let mut formats: HashMap<String, String> = HashMap::new();
    let mut golden = GOLDEN.lines();
    let mut checked = 0;
    let mut failures = Vec::new();

    for line in CASES.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let a = fields.get(1).copied().unwrap_or("");
        let b = fields.get(2).copied().unwrap_or("");
        let display =
            || DisplaySettings::from_config(|name| settings.get(name).cloned().unwrap_or_default());

        let answer = match fields[0] {
            "set" => {
                settings.insert(a.into(), b.into());
                continue;
            }
            "device" => {
                devices.insert(a.into(), b.into());
                continue;
            }
            "format" => {
                formats.insert(a.into(), b.into());
                continue;
            }
            "tc" => Answer::Text(format_timecode(number(a))),
            "hr" => Answer::Text(human_readable_duration(number(a))),
            "secs" => Answer::Text(display().format_seconds(number(a))),
            "delay" => Answer::Text(display().format_delay(int(a), number(b))),
            "dur" => Answer::Text(display().format_duration(int(a), number(b))),
            "tcs" => Answer::Number(timecode_to_seconds(a)),
            "fps" => Answer::Number(channel_fps(
                a,
                int(b),
                |device| devices.get(device).cloned().unwrap_or_default(),
                |format| formats.get(format).cloned().unwrap_or_default(),
            )),
            other => panic!("unknown case kind {other:?} in: {line}"),
        };

        let expected = golden
            .next()
            .unwrap_or_else(|| panic!("the golden file ends before case: {line}"));
        let ok = match &answer {
            Answer::Text(text) => text == expected,
            Answer::Number(value) => {
                let want = number(expected);
                (value.is_nan() && want.is_nan()) || value.to_bits() == want.to_bits()
            }
        };
        if !ok {
            let got = match answer {
                Answer::Text(text) => text,
                Answer::Number(value) => format!("{value:?}"),
            };
            failures.push(format!("{line:?}: original {expected:?}, port {got:?}"));
        }
        checked += 1;
    }

    assert!(
        golden.next().is_none(),
        "the golden file has more lines than there are cases"
    );
    assert!(checked > 3000, "only {checked} cases were checked");
    assert!(
        failures.is_empty(),
        "{} of {checked} cases differ from the original:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
