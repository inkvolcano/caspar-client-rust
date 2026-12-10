//! Numbers as Qt's JSON writes and converts them, against Qt 6.4
//! (oracle/sheets/json_numbers_oracle.cpp). Added by mutation testing
//! (item 365): the sheets goldens hold few doubles.

use caspar_common::qt_json::{self, Json, JsonValue};

#[test]
fn doubles_match_qt() {
    let golden = include_str!("golden/json_numbers.golden");
    let mut diffs = Vec::new();
    for line in golden.lines() {
        let parts: Vec<&str> = line.splitn(4, ' ').collect();
        let d = f64::from_bits(u64::from_str_radix(parts[0], 16).unwrap());
        let value = Json::from(d);
        let got = format!(
            "{} {} {}",
            qt_json::to_compact(&Json::Array(vec![value.clone()])),
            Some(&value).int_or(7),
            qt_json::variant_string(&value)
        );
        let want = parts[1..].join(" ");
        if got != want {
            diffs.push(format!("{d:e}: qt {want} / port {got}"));
        }
        // -0.0 is held as the integer 0, as Qt holds it.
        assert_eq!(Some(&value).double(), d);
    }
    assert_eq!(None::<&Json>.double(), 0.0);
    assert_eq!(Some(&Json::from("1")).double(), 0.0);
    assert!(diffs.is_empty(), "{}", diffs.join("\n"));
}
