//! `QJsonValue` accessors as the original reads GitHub's replies: a missing key
//! or a value of the wrong type reads as the type's default.

use serde_json::Value;

/// `obj.value(key).toString()`.
pub(crate) fn json_str<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

/// `obj.value(key).toBool()`.
pub(crate) fn json_bool(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// `obj.value(key).toArray()`.
pub(crate) fn json_array<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}
