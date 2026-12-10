//! `QJsonDocument::toJson(QJsonDocument::Compact)` byte for byte, and the
//! lenient `QJsonValue` accessors the client reads JSON settings with.
//!
//! Values are `serde_json::Value`. Parsing goes through `serde_json`, which
//! agrees with Qt's parser on everything the client stores (see
//! `DIFFERENCES.md` for the corners where they part).

use serde_json::Value as Json;

/// `QJsonDocument(value).toJson(QJsonDocument::Compact)`.
pub fn to_compact(value: &Json) -> Vec<u8> {
    let mut out = Vec::new();
    write(value, &mut out);
    out
}

fn write(value: &Json, out: &mut Vec<u8>) {
    match value {
        Json::Null => out.extend_from_slice(b"null"),
        Json::Bool(b) => out.extend_from_slice(if *b { b"true" } else { b"false" }),
        Json::Number(n) => {
            if let Some(i) = n.as_i64() {
                out.extend_from_slice(i.to_string().as_bytes());
            } else if let Some(u) = n.as_u64() {
                // Above i64: Qt holds it as a double.
                out.extend_from_slice(double(u as f64).as_bytes());
            } else {
                out.extend_from_slice(double(n.as_f64().unwrap_or(0.0)).as_bytes());
            }
        }
        Json::String(s) => {
            out.push(b'"');
            escape(s, out);
            out.push(b'"');
        }
        Json::Array(items) => {
            out.push(b'[');
            for (i, item) in items.iter().enumerate() {
                if i != 0 {
                    out.push(b',');
                }
                write(item, out);
            }
            out.push(b']');
        }
        Json::Object(map) => {
            // QJsonObject keeps its keys sorted, by UTF-16 code unit.
            let mut entries: Vec<_> = map.iter().collect();
            entries.sort_by(|a, b| qtcompat::compare_utf16(a.0, b.0));
            out.push(b'{');
            for (i, (k, v)) in entries.into_iter().enumerate() {
                if i != 0 {
                    out.push(b',');
                }
                out.push(b'"');
                escape(k, out);
                out.extend_from_slice(b"\":");
                write(v, out);
            }
            out.push(b'}');
        }
    }
}

/// Qt's JSON writer: a double in its shortest form, and an integral double
/// written without a fraction (non-finite values become `null`).
fn double(d: f64) -> String {
    if !d.is_finite() {
        return "null".to_string();
    }
    crate::qt::number_shortest(d)
}

/// `escapedString` in qjsonwriter.cpp: `"` `\` and controls escaped (`\b \f \n
/// \r \t`, others `\u00XX` in lowercase hex), everything else as UTF-8.
fn escape(s: &str, out: &mut Vec<u8>) {
    for c in s.chars() {
        match c {
            '"' => out.extend_from_slice(b"\\\""),
            '\\' => out.extend_from_slice(b"\\\\"),
            '\u{8}' => out.extend_from_slice(b"\\b"),
            '\u{c}' => out.extend_from_slice(b"\\f"),
            '\n' => out.extend_from_slice(b"\\n"),
            '\r' => out.extend_from_slice(b"\\r"),
            '\t' => out.extend_from_slice(b"\\t"),
            c if (c as u32) < 0x20 => {
                out.extend_from_slice(format!("\\u00{:02x}", c as u32).as_bytes());
            }
            c => {
                let mut buf = [0u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
}

/// `QJsonDocument::fromJson(bytes)`: `None` for anything Qt reports as a parse
/// error (or an empty document).
pub fn parse(bytes: &[u8]) -> Option<Json> {
    let v: Json = serde_json::from_slice(bytes).ok()?;
    match v {
        Json::Object(_) | Json::Array(_) => Some(v),
        // Qt 6 accepts a bare value too, but `.object()` / `.array()` of it
        // are empty, which is what the callers here see.
        _ => Some(Json::Null),
    }
}

/// `QJsonValue::toString()`: empty unless it is a string.
pub fn to_string(v: Option<&Json>) -> String {
    match v {
        Some(Json::String(s)) => s.clone(),
        _ => String::new(),
    }
}

/// `QJsonValue::toBool(default)`.
pub fn to_bool(v: Option<&Json>, default: bool) -> bool {
    match v {
        Some(Json::Bool(b)) => *b,
        _ => default,
    }
}

/// `QJsonValue::toInt(default)`: the default unless it is a number that is a
/// whole number within `int`.
pub fn to_int(v: Option<&Json>, default: i32) -> i32 {
    match v {
        Some(Json::Number(n)) => {
            if let Some(i) = n.as_i64() {
                i32::try_from(i).unwrap_or(default)
            } else if let Some(d) = n.as_f64() {
                if d.fract() == 0.0 && d >= i32::MIN as f64 && d <= i32::MAX as f64 {
                    d as i32
                } else {
                    default
                }
            } else {
                default
            }
        }
        _ => default,
    }
}
