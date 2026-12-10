//! `QJsonDocument` as this crate uses it, over [`caspar_common::qt_json`]:
//! Qt 6's own parser and compact writer, so the Push tool's saved targets and
//! the layout preset JSON read and write exactly as the C++ client does them.
//!
//! What that means in practice (each checked by the oracle or the tests):
//!
//! - an unknown escape (`"C:\Temp"`) is the character after the backslash, not
//!   an error, raw control characters are kept, and invalid UTF-8 is an
//!   error; a lone surrogate escape (`"\ud83c"`) reads as U+FFFD, where Qt
//!   keeps the lone code unit;
//! - a repeated key keeps its last value, and keys are written sorted in
//!   UTF-16 order;
//! - `toInt` takes any whole number in `int` range (`3000`, `3000.0`, `3e3`)
//!   and falls back for fractions, overflow and non-numbers;
//! - anything Qt reports as a parse error, or a document that is not an object
//!   or an array, is `None`.
//!
//! The accessors answer as `QJsonValue` does: a missing or mistyped value is
//! empty, the given default, or `false`.

use caspar_common::qt_json::{self, JsonValue};
pub use caspar_common::qt_json::{Json, JsonObject};

/// `QJsonDocument(value).toJson(QJsonDocument::Compact)`.
pub fn to_compact(value: &Json) -> Vec<u8> {
    qt_json::to_compact(value).into_bytes()
}

/// `QJsonDocument::fromJson(bytes)`: `None` for anything Qt reports as a parse
/// error.
pub fn parse(bytes: &[u8]) -> Option<Json> {
    qt_json::parse(bytes).ok()
}

/// `QJsonValue::toString()`: empty unless it is a string.
pub fn to_string(v: Option<&Json>) -> String {
    v.str().to_string()
}

/// `QJsonValue::toBool(default)`.
pub fn to_bool(v: Option<&Json>, default: bool) -> bool {
    v.bool_or(default)
}

/// `QJsonValue::toInt(default)`: the default unless it is a number that is a
/// whole number within `int`.
pub fn to_int(v: Option<&Json>, default: i32) -> i32 {
    v.int_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(json: &str) -> JsonObject {
        match parse(json.as_bytes()) {
            Some(Json::Array(items)) => items[0].object().cloned().unwrap_or_default(),
            other => panic!("{json}: {other:?}"),
        }
    }

    #[test]
    fn numbers_read_as_qt_reads_them() {
        let o = first(
            r#"[{"a":3000,"b":3000.0,"c":3e3,"d":1.5,"e":-0,"f":2147483648,"g":-2147483648,"h":18446744073709551616}]"#,
        );
        assert_eq!(o.get("a"), Some(&Json::Integer(3000)));
        assert_eq!(to_int(o.get("b"), 7), 3000);
        assert_eq!(to_int(o.get("c"), 7), 3000);
        assert_eq!(to_int(o.get("d"), 7), 7);
        assert_eq!(to_int(o.get("e"), 7), 0);
        assert_eq!(to_int(o.get("f"), 7), 7);
        assert_eq!(to_int(o.get("g"), 7), i32::MIN);
        assert_eq!(to_int(o.get("h"), 7), 7);
        assert_eq!(to_int(o.get("missing"), 7), 7);
    }

    #[test]
    fn escapes_read_as_qt_reads_them() {
        let o = first(r#"[{"a":"C:\Temp\new","b":"\u00e9\/","c":"\ud83c\udfac","d":"\ud83c"}]"#);
        assert_eq!(to_string(o.get("a")), "C:Temp\new");
        assert_eq!(to_string(o.get("b")), "é/");
        assert_eq!(to_string(o.get("c")), "🎬");
        assert_eq!(to_string(o.get("d")), "\u{fffd}");
    }

    #[test]
    fn invalid_documents_are_none() {
        let bad: [&[u8]; 11] = [
            b"",
            b"5",
            b"\"str\"",
            b"[1,]",
            b"[1 2]",
            b"{\"a\" 1}",
            b"[\"open",
            b"[01]",
            b"[1] x",
            b"[\"\\u12\"]",
            b"[\"\xff\"]",
        ];
        for bad in bad {
            assert_eq!(parse(bad), None, "{:?}", String::from_utf8_lossy(bad));
        }
        assert!(parse(b"[\"\x01\"]").is_some(), "a raw control is kept");
        assert!(parse(b"\xef\xbb\xbf[]").is_some(), "a BOM is skipped");
        assert!(parse(b" \t\r\n[ ] \n").is_some());
    }

    #[test]
    fn repeated_key_keeps_the_last_value() {
        let o = first(r#"[{"port":1,"port":2}]"#);
        assert_eq!(to_int(o.get("port"), 0), 2);
    }

    #[test]
    fn writes_sorted_compact() {
        let mut o = JsonObject::new();
        o.insert("send", Json::Bool(true));
        o.insert("host", Json::String("a\"b\\\u{1}é".into()));
        o.insert("port", Json::Integer(3000));
        o.insert("ratio", Json::Double(1e20));
        assert_eq!(
            String::from_utf8(to_compact(&Json::Array(vec![Json::Object(o)]))).unwrap(),
            "[{\"host\":\"a\\\"b\\\\\\u0001é\",\"port\":3000,\"ratio\":1e+20,\"send\":true}]"
        );
    }
}
