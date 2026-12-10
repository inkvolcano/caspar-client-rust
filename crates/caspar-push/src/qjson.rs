//! `QJsonDocument`, as far as the push tool uses it.
//!
//! What reaches the wire is the writer: a `QJsonObject` keeps its keys sorted
//! and `toJson` has a compact and an indented form with their own spacing. A
//! GitHub commit body and the assignments file are written exactly as Qt writes
//! them, so a repository edited by both tools does not churn. The oracle checks
//! this against Qt.
//!
//! Reading uses serde_json, with accessors that answer as `QJsonValue` does: a
//! missing or mistyped value reads as an empty string, `false` or `0` rather
//! than an error.

use serde_json::{Map, Value};

// ---- reading ----

/// `QJsonDocument::fromJson(body).object()`: anything that is not an object is
/// an empty one.
pub fn object(body: &[u8]) -> Map<String, Value> {
    match serde_json::from_slice::<Value>(body) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

/// `QJsonValue::toString()`
pub fn string(map: &Map<String, Value>, key: &str) -> String {
    match map.get(key) {
        Some(Value::String(text)) => text.clone(),
        _ => String::new(),
    }
}

/// `QJsonValue::toBool(fallback)`
pub fn boolean(map: &Map<String, Value>, key: &str, fallback: bool) -> bool {
    match map.get(key) {
        Some(Value::Bool(value)) => *value,
        _ => fallback,
    }
}

/// `QJsonValue::toInt()`: a number that is a whole number in range, else 0.
pub fn int(map: &Map<String, Value>, key: &str) -> i64 {
    int_or(map, key, 0)
}

/// `QJsonValue::toInt(fallback)`
pub fn int_or(map: &Map<String, Value>, key: &str, fallback: i64) -> i64 {
    match map.get(key) {
        Some(Value::Number(number)) => {
            if let Some(whole) = number.as_i64() {
                if i32::try_from(whole).is_ok() {
                    return whole;
                }
                return fallback;
            }
            match number.as_f64() {
                Some(value)
                    if value.fract() == 0.0
                        && value >= i32::MIN as f64
                        && value <= i32::MAX as f64 =>
                {
                    value as i64
                }
                _ => fallback,
            }
        }
        _ => fallback,
    }
}

/// `QJsonValue::toArray()`
pub fn array<'a>(map: &'a Map<String, Value>, key: &str) -> &'a [Value] {
    match map.get(key) {
        Some(Value::Array(items)) => items,
        _ => &[],
    }
}

/// `QJsonValue::toObject()` on an array element.
pub fn as_object(value: &Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map.clone(),
        _ => Map::new(),
    }
}

/// `QJsonValue::toString()` on an array element.
pub fn as_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        _ => String::new(),
    }
}

// ---- writing ----

/// `QJsonDocument(value).toJson(QJsonDocument::Compact)`
pub fn compact(value: &Value) -> String {
    let mut out = String::new();
    write_value(value, &mut out, 0, true);
    out
}

/// `QJsonDocument(value).toJson(QJsonDocument::Indented)`, which ends in a newline.
pub fn indented(value: &Value) -> String {
    let mut out = String::new();
    write_value(value, &mut out, 0, false);
    out.push('\n');
    out
}

fn sorted_keys(map: &Map<String, Value>) -> Vec<&String> {
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort_by(|a, b| qtcompat::compare_utf16(a, b));
    keys
}

fn write_value(value: &Value, out: &mut String, indent: usize, compact: bool) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(number) => {
            if let Some(whole) = number.as_i64() {
                out.push_str(&whole.to_string());
            } else if let Some(whole) = number.as_u64() {
                out.push_str(&whole.to_string());
            } else {
                let value = number.as_f64().unwrap_or(0.0);
                if value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
                    out.push_str(&(value as i64).to_string());
                } else {
                    out.push_str(&value.to_string());
                }
            }
        }
        Value::String(text) => {
            out.push('"');
            escape_into(text, out);
            out.push('"');
        }
        Value::Array(items) => {
            out.push_str(if compact { "[" } else { "[\n" });
            let inner = indent + usize::from(!compact);
            for (i, item) in items.iter().enumerate() {
                if !compact {
                    out.push_str(&" ".repeat(4 * inner));
                }
                write_value(item, out, inner, compact);
                if i + 1 == items.len() {
                    if !compact {
                        out.push('\n');
                    }
                } else {
                    out.push_str(if compact { "," } else { ",\n" });
                }
            }
            if !compact {
                out.push_str(&" ".repeat(4 * indent));
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push_str(if compact { "{" } else { "{\n" });
            let inner = indent + usize::from(!compact);
            let keys = sorted_keys(map);
            for (i, key) in keys.iter().enumerate() {
                if !compact {
                    out.push_str(&" ".repeat(4 * inner));
                }
                out.push('"');
                escape_into(key, out);
                out.push_str(if compact { "\":" } else { "\": " });
                write_value(&map[key.as_str()], out, inner, compact);
                if i + 1 == keys.len() {
                    if !compact {
                        out.push('\n');
                    }
                } else {
                    out.push_str(if compact { "," } else { ",\n" });
                }
            }
            if !compact {
                out.push_str(&" ".repeat(4 * indent));
            }
            out.push('}');
        }
    }
}

fn escape_into(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keys_come_out_sorted() {
        let body = json!({"message": "m", "content": "c", "sha": "s", "branch": "b"});
        assert_eq!(
            compact(&body),
            r#"{"branch":"b","content":"c","message":"m","sha":"s"}"#
        );
    }

    #[test]
    fn indented_has_qt_spacing() {
        let body = json!({"*": ["A", "B"], "x": []});
        assert_eq!(
            indented(&body),
            "{\n    \"*\": [\n        \"A\",\n        \"B\"\n    ],\n    \"x\": [\n    ]\n}\n"
        );
        assert_eq!(indented(&json!({})), "{\n}\n");
    }

    #[test]
    fn accessors_answer_like_qjsonvalue() {
        let map = object(br#"{"n": 3, "f": 2.5, "s": "x", "b": true}"#);
        assert_eq!(int(&map, "n"), 3);
        assert_eq!(int(&map, "f"), 0);
        assert_eq!(int(&map, "s"), 0);
        assert_eq!(string(&map, "n"), "");
        assert!(boolean(&map, "b", false));
        assert!(boolean(&map, "missing", true));
        assert!(object(b"not json").is_empty());
        assert!(object(b"[1]").is_empty());
    }
}
