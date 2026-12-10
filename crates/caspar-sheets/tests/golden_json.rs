//! `json.golden` and `variant.golden`: Qt's JSON writer and value conversions.

mod support;

use caspar_sheets::qjson;
use serde_json::Value;
use support::*;

#[test]
fn json_is_written_the_way_qt_writes_it() {
    let mut out = String::new();
    for line in cases("json") {
        let value: Value = serde_json::from_slice(&unescape(&line)).unwrap();
        out += &format!("case {}\n", shows(&line));
        out += &format!("  compact  {}\n", shows(&qjson::compact(&value)));
        out += &format!("  indented {}\n", shows(&qjson::indented(&value)));
    }
    assert_golden("json", &out);
}

#[test]
fn values_read_as_text_the_way_qt_reads_them() {
    let mut out = String::new();
    for line in cases("variant") {
        let value: Value = serde_json::from_slice(&unescape(&line)).unwrap();
        out += &format!("case {}\n", shows(&line));
        for v in value.as_array().unwrap() {
            out += &format!(
                "  [{}] [{}]\n",
                shows(&qjson::variant_string(v)),
                shows(&qjson::to_string(Some(v)))
            );
        }
    }
    assert_golden("variant", &out);
}
