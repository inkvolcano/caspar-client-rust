//! `QJsonDocument`, as far as the push tool uses it, over
//! [`caspar_common::qt_json`].
//!
//! Reading is Qt's own parser (lenient escapes, last repeated key wins), and
//! what reaches the wire is Qt's writer: a `QJsonObject` keeps its keys sorted
//! and `toJson` has a compact and an indented form with their own spacing. A
//! GitHub commit body and the assignments file are written exactly as Qt writes
//! them, so a repository edited by both tools does not churn. The push oracle
//! checks this against Qt.
//!
//! The accessors answer as `QJsonValue` does: a missing or mistyped value reads
//! as an empty string, `false` or `0` rather than an error.

use caspar_common::qt_json::{self, JsonValue};
pub use caspar_common::qt_json::{Json, JsonObject};

// ---- reading ----

/// `QJsonDocument::fromJson(body)`, `None` on a parse error.
pub fn parse(body: &[u8]) -> Option<Json> {
    qt_json::parse(body).ok()
}

/// `QJsonDocument::fromJson(body).object()`: anything that is not an object is
/// an empty one.
pub fn object(body: &[u8]) -> JsonObject {
    match parse(body) {
        Some(Json::Object(map)) => map,
        _ => JsonObject::new(),
    }
}

/// `QJsonValue::toString()`
pub fn string(map: &JsonObject, key: &str) -> String {
    map.get(key).str().to_string()
}

/// `QJsonValue::toBool(fallback)`
pub fn boolean(map: &JsonObject, key: &str, fallback: bool) -> bool {
    map.get(key).bool_or(fallback)
}

/// `QJsonValue::toInt()`: a number that is a whole number in range, else 0.
pub fn int(map: &JsonObject, key: &str) -> i64 {
    int_or(map, key, 0)
}

/// `QJsonValue::toInt(fallback)`
pub fn int_or(map: &JsonObject, key: &str, fallback: i32) -> i64 {
    i64::from(map.get(key).int_or(fallback))
}

/// `QJsonValue::toArray()`
pub fn array<'a>(map: &'a JsonObject, key: &str) -> &'a [Json] {
    map.get(key).array().unwrap_or(&[])
}

/// `QJsonValue::toObject()` on an array element.
pub fn as_object(value: &Json) -> JsonObject {
    value.object().cloned().unwrap_or_default()
}

/// `QJsonValue::toString()` on an array element.
pub fn as_string(value: &Json) -> String {
    value.str().to_string()
}

/// `QJsonValue(text)`
pub fn text(value: impl Into<String>) -> Json {
    Json::String(value.into())
}

// ---- writing ----

/// `QJsonDocument(value).toJson(QJsonDocument::Compact)`
pub fn compact(value: &Json) -> String {
    qt_json::to_compact(value)
}

/// `QJsonDocument(value).toJson(QJsonDocument::Indented)`, which ends in a newline.
pub fn indented(value: &Json) -> String {
    qt_json::to_indented(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_come_out_sorted() {
        let mut body = JsonObject::new();
        for key in ["message", "content", "sha", "branch"] {
            body.insert(key, text(&key[..1]));
        }
        assert_eq!(
            compact(&Json::Object(body)),
            r#"{"branch":"b","content":"c","message":"m","sha":"s"}"#
        );
    }

    #[test]
    fn indented_has_qt_spacing() {
        let body = parse(br#"{"*": ["A", "B"], "x": []}"#).unwrap();
        assert_eq!(
            indented(&body),
            "{\n    \"*\": [\n        \"A\",\n        \"B\"\n    ],\n    \"x\": [\n    ]\n}\n"
        );
        assert_eq!(indented(&Json::Object(JsonObject::new())), "{\n}\n");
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

    #[test]
    fn reads_paths_the_way_qt_does() {
        // An unknown escape (`\C`) is the character after the backslash in Qt,
        // an error in serde_json. `\t` is still a tab.
        let map = object(br#"{"templatesRoot": "C:\CasparCG\templates"}"#);
        assert_eq!(string(&map, "templatesRoot"), "C:CasparCG\templates");
    }
}
