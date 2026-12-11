//! `json.golden` and `variant.golden`: Qt's JSON writer and value conversions.

mod support;

use caspar_common::qt_json::{self, JsonValue};
use support::*;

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
        let (compact, indented) = match qt_json::document(&unescape(&line)) {
            Some(value) => (qt_json::to_compact(&value), qt_json::to_indented(&value)),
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
        let value = qt_json::document(&unescape(&line)).unwrap();
        out += &format!("case {}\n", shows(&line));
        for v in value.array().unwrap() {
            out += &format!(
                "  [{}] [{}]\n",
                shows(&qt_json::variant_string(v)),
                shows(v.str())
            );
        }
    }
    assert_golden(mode, &out);
}
