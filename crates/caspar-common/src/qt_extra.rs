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
    fn simplified_collapses_whitespace() {
        assert_eq!(simplified("  a \t b\n\nc  "), "a b c");
        assert_eq!(simplified("   "), "");
    }
}
