//! Qt behaviour the batch-A rules depend on that `qtcompat` does not have yet:
//! character classes and case folding taken from Qt's own tables, UTF-16
//! searching, `QFileInfo::completeBaseName` and `QByteArray::fromPercentEncoding`.
//!
//! Kept private to this crate until it moves into `qtcompat` (see PORTING.md,
//! "Shared code goes through its owner").
//!
//! The tables in `qt/tables.rs` are generated from Qt itself by
//! `oracle/common_rules/qchar_tables.cpp`, so `isLetterOrNumber` and
//! `toCaseFolded` agree with Qt code point for code point rather than with
//! Rust's own (newer, and differently defined) Unicode properties.

mod tables;

use std::cmp::Ordering;

fn in_ranges(ranges: &[(u32, u32)], code: u32) -> bool {
    ranges
        .binary_search_by(|&(low, high)| {
            if high < code {
                Ordering::Less
            } else if low > code {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        })
        .is_ok()
}

/// `QChar::isLetterOrNumber(char32_t)`: general category L* or N*.
pub(crate) fn is_letter_or_number(c: char) -> bool {
    in_ranges(tables::LETTER_OR_NUMBER, c as u32)
}

/// `QChar::isLetterOrNumber()` on one UTF-16 code unit, as `QString::at()`
/// hands it over: half of a surrogate pair is never a letter or a number.
pub(crate) fn unit_is_letter_or_number(unit: u16) -> bool {
    match char::from_u32(unit as u32) {
        Some(c) => is_letter_or_number(c),
        None => false,
    }
}

/// `QChar::toCaseFolded(char32_t)`: Unicode simple case folding.
pub(crate) fn fold(c: char) -> char {
    match tables::CASE_FOLD.binary_search_by_key(&(c as u32), |&(from, _)| from) {
        Ok(index) => char::from_u32(tables::CASE_FOLD[index].1).unwrap_or(c),
        Err(_) => c,
    }
}

/// The text as UTF-16 with every code point case-folded. Simple folding never
/// moves a character between the BMP and the planes above it, so the result
/// has the same length and its offsets are the original's.
pub(crate) fn folded_utf16(units: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(units.len());
    for decoded in char::decode_utf16(units.iter().copied()) {
        match decoded {
            Ok(c) => {
                let mut buffer = [0u16; 2];
                out.extend_from_slice(fold(c).encode_utf16(&mut buffer));
            }
            Err(lone) => out.push(lone.unpaired_surrogate()),
        }
    }
    debug_assert_eq!(out.len(), units.len());
    out
}

/// `QString::indexOf(QString, from, cs)` over UTF-16 code units. The caller
/// folds both sides first for `Qt::CaseInsensitive`.
pub(crate) fn index_of(haystack: &[u16], needle: &[u16], from: usize) -> Option<usize> {
    if from > haystack.len() || needle.len() > haystack.len() - from {
        return None;
    }
    if needle.is_empty() {
        return Some(from);
    }
    haystack[from..]
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|at| at + from)
}

/// `QString::endsWith(suffix, Qt::CaseInsensitive)`.
pub(crate) fn ends_with_case_insensitive(text: &str, suffix: &str) -> bool {
    let text: Vec<u16> = text.encode_utf16().collect();
    let suffix: Vec<u16> = suffix.encode_utf16().collect();
    if suffix.len() > text.len() {
        return false;
    }
    folded_utf16(&text[text.len() - suffix.len()..]) == folded_utf16(&suffix)
}

/// Whether a path separator, as `QFileInfo` sees one on this platform.
fn is_separator(c: char) -> bool {
    c == '/' || (cfg!(windows) && c == '\\')
}

/// `QFileInfo::fileName()`: what follows the last separator (on Windows, a
/// bare drive prefix such as `C:` is not part of the name either).
pub(crate) fn file_name(path: &str) -> &str {
    match path.rfind(is_separator) {
        Some(at) => &path[at + 1..],
        None => {
            let bytes = path.as_bytes();
            if cfg!(windows)
                && bytes.len() >= 2
                && bytes[1] == b':'
                && bytes[0].is_ascii_alphabetic()
            {
                &path[2..]
            } else {
                path
            }
        }
    }
}

/// `QFileInfo::completeBaseName()`: the file name up to its last dot.
pub(crate) fn complete_base_name(path: &str) -> &str {
    let name = file_name(path);
    match name.rfind('.') {
        Some(at) => &name[..at],
        None => name,
    }
}

/// `QByteArray::fromPercentEncoding()`: a `%` with at least two bytes after it
/// takes those two as hex digits. Qt does not check that they are: a byte that
/// is not a hex digit is used as its raw value, and the two are combined as
/// `(a << 4) | b` - kept, so a damaged marker decodes to what Qt makes of it.
pub(crate) fn from_percent_encoding(input: &[u8]) -> Vec<u8> {
    fn digit(byte: u8) -> u32 {
        match byte {
            b'0'..=b'9' => (byte - b'0') as u32,
            b'a'..=b'f' => (byte - b'a' + 10) as u32,
            b'A'..=b'F' => (byte - b'A' + 10) as u32,
            other => other as u32,
        }
    }

    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        if input[i] == b'%' && i + 2 < input.len() {
            out.push(((digit(input[i + 1]) << 4) | digit(input[i + 2])) as u8);
            i += 3;
        } else {
            out.push(input[i]);
            i += 1;
        }
    }
    out
}

/// `QByteArray::toPercentEncoding()` with its defaults: everything but
/// `A-Z a-z 0-9 - . _ ~` is written as `%XX` in capitals.
pub(crate) fn to_percent_encoding(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    for &byte in input {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte);
        } else {
            out.extend_from_slice(format!("%{byte:02X}").as_bytes());
        }
    }
    out
}

/// `QString::fromUtf8()`: every byte that does not belong to a complete,
/// valid sequence becomes its own U+FFFD. (Rust's lossy decoding gives one
/// U+FFFD for a whole broken sequence, so `F0 9F 8E` is three to Qt and one to
/// Rust.) A byte-order mark at the very start is dropped, as Qt drops it.
pub(crate) fn from_utf8(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let mut out = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        out.push_str(chunk.valid());
        for _ in chunk.invalid() {
            out.push('\u{FFFD}');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_and_folding_come_from_qt() {
        assert!(is_letter_or_number('a') && is_letter_or_number('7') && is_letter_or_number('é'));
        assert!(is_letter_or_number('東') && is_letter_or_number('½'));
        assert!(
            !is_letter_or_number('_') && !is_letter_or_number('-') && !is_letter_or_number(' ')
        );
        // Rust calls a combining vowel sign alphabetic; Qt does not call it a letter.
        assert!('\u{093E}'.is_alphabetic() && !is_letter_or_number('\u{093E}'));
        assert!(!unit_is_letter_or_number(0xD835));

        assert_eq!(fold('A'), 'a');
        assert_eq!(fold('É'), 'é');
        assert_eq!(fold('ς'), 'σ');
        assert_eq!(fold('ſ'), 's');
        assert_eq!(fold('ß'), 'ß');
    }

    #[test]
    fn names_and_percent_encoding() {
        assert_eq!(complete_base_name("C:/shows/Tonight.xml"), "Tonight");
        assert_eq!(complete_base_name("archive.tar.gz"), "archive.tar");
        assert_eq!(complete_base_name("C:/shows/"), "");
        assert_eq!(from_percent_encoding(b"C%3A%2Fx%4"), b"C:/x%4");
        assert_eq!(to_percent_encoding("a b/é".as_bytes()), b"a%20b%2F%C3%A9");
        assert_eq!(
            from_utf8(b"\xF0\x9F\x8Ex\xC3\xA9"),
            "\u{FFFD}\u{FFFD}\u{FFFD}x\u{e9}"
        );
    }
}
