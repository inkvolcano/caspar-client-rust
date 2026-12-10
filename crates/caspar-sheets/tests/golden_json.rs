//! `json.golden` and `variant.golden`: Qt's JSON writer and value conversions.

mod support;

use caspar_sheets::qjson;
use support::*;

// difference: sheets/src-qjson-rs-crate-s-qt
#[test]
fn json_is_written_the_way_qt_writes_it() {
    replay_json("json");
}

/// Random cases from `oracle/sheets/gen_cases.py` (item 176).
#[test]
fn json_is_written_the_way_qt_writes_it_on_random_cases() {
    replay_json("random/json");
}

fn replay_json(mode: &str) {
    let mut out = String::new();
    for line in cases(mode) {
        out += &format!("case {}\n", shows(&line));
        // A document Qt cannot read is written as nothing at all.
        let (compact, indented) = match qjson::parse(&unescape(&line)) {
            Some(value) => (qjson::compact(&value), qjson::indented(&value)),
            None => (String::new(), String::new()),
        };
        out += &format!("  compact  {}\n", shows(&compact));
        out += &format!("  indented {}\n", shows(&indented));
    }
    assert_golden(mode, &out);
}

#[test]
fn values_read_as_text_the_way_qt_reads_them() {
    replay_variant("variant");
}

/// Random cases from `oracle/sheets/gen_cases.py` (item 176).
// difference: sheets/reading-json
#[test]
fn values_read_as_text_the_way_qt_reads_them_on_random_cases() {
    replay_variant("random/variant");
}

fn replay_variant(mode: &str) {
    let mut out = String::new();
    for line in cases(mode) {
        let value = qjson::parse(&unescape(&line)).unwrap();
        out += &format!("case {}\n", shows(&line));
        for v in value.as_array().unwrap() {
            out += &format!(
                "  [{}] [{}]\n",
                shows(&qjson::variant_string(v)),
                shows(&qjson::to_string(Some(v)))
            );
        }
    }
    assert_golden(mode, &out);
}
