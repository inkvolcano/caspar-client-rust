//! Numbers as Qt's JSON writes and converts them, against Qt 6.4
//! (oracle/sheets/json_numbers_oracle.cpp). Added by mutation testing
//! (item 365): the sheets goldens hold few doubles.

use caspar_sheets::qjson;
use serde_json::{Number, Value};

#[test]
fn doubles_match_qt() {
    let golden = include_str!("golden/json_numbers.golden");
    let mut diffs = Vec::new();
    for line in golden.lines() {
        let parts: Vec<&str> = line.splitn(4, ' ').collect();
        let d = f64::from_bits(u64::from_str_radix(parts[0], 16).unwrap());
        let value = Number::from_f64(d).map(Value::Number);
        let got = format!(
            "[{}] {} {}",
            qjson::double(d),
            qjson::to_int(value.as_ref(), 7),
            value
                .as_ref()
                .map(qjson::variant_string)
                .unwrap_or_default()
        );
        let want = parts[1..].join(" ");
        if got != want {
            diffs.push(format!("{d:e}: qt {want} / port {got}"));
        }
        assert_eq!(qjson::to_double(value.as_ref()).to_bits(), d.to_bits());
    }
    assert_eq!(qjson::to_double(None), 0.0);
    assert_eq!(qjson::to_double(Some(&Value::String("1".into()))), 0.0);
    assert!(diffs.is_empty(), "{}", diffs.join("\n"));
}
