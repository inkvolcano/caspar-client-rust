//! `QJsonDocument::fromJson` as `caspar_common::qt_json` ports it (OGraf
//! manifests, template data, sheets, the media scanner's JSON), and Qt's
//! compact and indented writers.
//!
//! Besides "no panic": what the writers produce parses back to the same value,
//! and writing that again gives the same text (Qt's shortest number form is a
//! fixed point).
#![no_main]

use caspar_common::qt_json::{self, Json};
use libfuzzer_sys::fuzz_target;

fn same(a: &Json, b: &Json) -> bool {
    // Doubles by bits: -0.0 and 0.0 differ, and a NaN cannot be written.
    match (a, b) {
        (Json::Double(x), Json::Double(y)) => x.to_bits() == y.to_bits(),
        (Json::Array(x), Json::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y))
        }
        (Json::Object(x), Json::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .zip(y.iter())
                    .all(|((kx, vx), (ky, vy))| kx == ky && same(vx, vy))
        }
        _ => a == b,
    }
}

fuzz_target!(|data: &[u8]| {
    let Ok(value) = qt_json::parse(data) else {
        return;
    };
    let compact = qt_json::to_compact(&value);
    let indented = qt_json::to_indented(&value);
    for text in [&compact, &indented] {
        let again = qt_json::parse(text.as_bytes()).unwrap_or_else(|e| {
            panic!("written JSON does not parse ({}): {text}", e.error_string())
        });
        assert!(
            same(&again, &value),
            "parse(write(x)) != x\n{value:?}\n{again:?}"
        );
        assert_eq!(
            qt_json::to_compact(&again),
            compact,
            "writing twice changed the text"
        );
    }
});
