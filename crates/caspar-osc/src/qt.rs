//! Qt string conversions the OSC paths depend on.
//!
//! These belong in `qtcompat`; they live here until that crate's owner moves
//! them (see PORTING.md, "Shared code goes through its owner").

/// `QString::fromUtf8(const char*)` as Qt 6 decodes it, returned as UTF-8.
///
/// Two things differ from `String::from_utf8_lossy`:
/// - a byte order mark at the very start is dropped;
/// - every byte of an invalid or truncated sequence becomes its own U+FFFD,
///   where Rust replaces a maximal invalid prefix with a single one
///   (`"\xe2\x82"` is two replacement characters in Qt, one in Rust).
///
/// Checked against Qt by the string cases in `tests/data/packets.txt`.
pub fn from_utf8(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let mut out = String::with_capacity(bytes.len());
    let mut rest = bytes;
    while !rest.is_empty() {
        match std::str::from_utf8(rest) {
            Ok(valid) => {
                out.push_str(valid);
                break;
            }
            Err(error) => {
                let good = error.valid_up_to();
                // valid_up_to is a char boundary, so this cannot fail.
                out.push_str(std::str::from_utf8(&rest[..good]).unwrap_or_default());
                out.push('\u{FFFD}');
                rest = &rest[good + 1..];
            }
        }
    }
    out
}

/// `QString::toUtf8()` of UTF-16 that may hold lone surrogates: Qt writes each
/// lone surrogate as `?`. Only the JSON parser can make one (`"\ud800"`).
pub fn utf16_to_string(units: &[u16]) -> String {
    char::decode_utf16(units.iter().copied())
        .map(|unit| unit.unwrap_or('?'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_each_bad_byte() {
        assert_eq!(from_utf8(b"a\xe2\x82"), "a\u{FFFD}\u{FFFD}");
        assert_eq!(from_utf8(b"\xed\xa0\x80"), "\u{FFFD}\u{FFFD}\u{FFFD}");
        assert_eq!(from_utf8("été".as_bytes()), "été");
    }

    #[test]
    fn drops_a_leading_bom_only() {
        assert_eq!(from_utf8(b"\xef\xbb\xbfbom"), "bom");
        assert_eq!(from_utf8(b"a\xef\xbb\xbf"), "a\u{FEFF}");
    }

    #[test]
    fn lone_surrogates_become_question_marks() {
        assert_eq!(utf16_to_string(&[0x2f, 0xdfa5, 0xd83c]), "/??");
        assert_eq!(utf16_to_string(&[0xd83c, 0xdfa5]), "\u{1F3A5}");
    }
}
