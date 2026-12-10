//! Qt behaviour this batch of `Common/` ports needs that `qtcompat` does not
//! have yet. Private to the crate; meant to move into `qtcompat` (its owner
//! decides) once merged.

/// `QUrl::toPercentEncoding(text)` with no exclude/include sets: every byte of
/// the UTF-8 form except the RFC 3986 unreserved characters
/// (`A-Z a-z 0-9 - . _ ~`) becomes `%XX` with upper-case hex.
pub(crate) fn to_percent_encoding(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for &byte in text.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// `QString::trimmed()`: whitespace off both ends.
pub(crate) fn trimmed(text: &str) -> &str {
    text.trim_matches(char::is_whitespace)
}

/// `QString::simplified()`: trimmed, and every run of whitespace inside
/// becomes a single space.
pub(crate) fn simplified(text: &str) -> String {
    text.split(char::is_whitespace)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `QJsonDocument::fromJson(bytes)` as far as this crate relies on it: the
/// document, or `None` when Qt would report a parse error.
///
/// Qt is more lenient than RFC 8259 in one way that real answers depend on: an
/// unknown escape in a string (`"C:\CasparCG\media"` written with single
/// backslashes, as the media scanner does) stands for the character after the
/// backslash instead of failing the whole document. Those escapes are rewritten
/// before `serde_json` sees the text.
pub(crate) fn parse_json(bytes: &[u8]) -> Option<serde_json::Value> {
    let mut fixed: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut in_string = false;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' && i + 1 < bytes.len() {
                let next = bytes[i + 1];
                if matches!(next, b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' | b'u') {
                    fixed.push(b);
                    fixed.push(next);
                } else {
                    fixed.push(next);
                }
                i += 2;
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
        } else if b == b'"' {
            in_string = true;
        }
        fixed.push(b);
        i += 1;
    }
    serde_json::from_slice(&fixed).ok()
}

/// `QJsonValue::toString()`: the string, or empty for anything else.
pub(crate) fn json_str(value: Option<&serde_json::Value>) -> &str {
    value.and_then(serde_json::Value::as_str).unwrap_or("")
}

/// `QJsonValue::toString(fallback)`.
pub(crate) fn json_str_or<'a>(value: Option<&'a serde_json::Value>, fallback: &'a str) -> &'a str {
    value.and_then(serde_json::Value::as_str).unwrap_or(fallback)
}

/// `QJsonValue::toDouble()`: the number, or 0 for anything else.
pub(crate) fn json_f64(value: Option<&serde_json::Value>) -> f64 {
    value.and_then(serde_json::Value::as_f64).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encoding_matches_qurl() {
        assert_eq!(to_percent_encoding("abc 1&2"), "abc%201%262");
        assert_eq!(to_percent_encoding("A-z_0.9~"), "A-z_0.9~");
        assert_eq!(to_percent_encoding("é/"), "%C3%A9%2F");
    }

    #[test]
    fn json_unknown_escapes_are_the_character() {
        let doc = parse_json(br#"{"path":"C:\CasparCG\media\a.mov","ok":"a\"b\\c\n"}"#).unwrap();
        assert_eq!(doc["path"], "C:CasparCGmediaa.mov");
        assert_eq!(doc["ok"], "a\"b\\c\n");
        assert!(parse_json(b"not json").is_none());
    }

    #[test]
    fn simplified_collapses_whitespace() {
        assert_eq!(simplified("  a \t b\n\nc  "), "a b c");
        assert_eq!(simplified("   "), "");
    }
}
