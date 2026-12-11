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

/// Whether a string or key in `value` starts with U+FEFF. Qt writes it as
/// it is and reads it back with `QString::fromUtf8`, which drops a leading
/// BOM (kept on purpose in `qt_json`), so such values do not round-trip in
/// Qt either.
fn has_leading_bom(value: &Json) -> bool {
    match value {
        Json::String(s) => s.starts_with('\u{feff}'),
        Json::Array(items) => items.iter().any(has_leading_bom),
        Json::Object(object) => object
            .iter()
            .any(|(key, v)| key.starts_with('\u{feff}') || has_leading_bom(v)),
        Json::Null | Json::Bool(_) | Json::Integer(_) | Json::Double(_) => false,
    }
}

fuzz_target!(|data: &[u8]| {
    let Ok(value) = qt_json::parse(data) else {
        return;
    };
    // A raw BOM opening a string in the input is dropped as it is read, yet
    // still sorts its key (Qt sorts the stored bytes): the order of keys
    // read back can differ, in Qt as here.
    let raw_bom = data.windows(3).any(|w| w == [0xEF, 0xBB, 0xBF]);
    if raw_bom || has_leading_bom(&value) {
        // Written and parsed again for "no panic", not compared.
        let _ = qt_json::parse(qt_json::to_compact(&value).as_bytes());
        return;
    }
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
