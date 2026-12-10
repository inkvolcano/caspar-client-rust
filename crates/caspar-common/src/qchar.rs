//! `QChar` and `QString` behaviour the batch-C rules rely on.
//!
//! Kept private to this crate for now; it belongs in `qtcompat` and moves
//! there when the owner of that crate takes it.

use unicode_general_category::{get_general_category, GeneralCategory};

/// `QChar::isDigit()`: Unicode category Nd, so not only `0`..`9`.
pub(crate) fn is_digit(c: char) -> bool {
    get_general_category(c) == GeneralCategory::DecimalNumber
}

/// `QString::section(sep, 0, 0)`: everything before the first `sep`.
pub(crate) fn section_first(text: &str, sep: char) -> &str {
    text.split(sep).next().unwrap_or("")
}

/// `QString::section(sep, -1)`: everything after the last `sep`.
pub(crate) fn section_last(text: &str, sep: char) -> &str {
    text.rsplit(sep).next().unwrap_or("")
}

/// `QString::startsWith(prefix, Qt::CaseInsensitive)`.
pub(crate) fn starts_with_ci(text: &str, prefix: &str) -> bool {
    let mut chars = text.chars().flat_map(char::to_lowercase);
    prefix
        .chars()
        .flat_map(char::to_lowercase)
        .all(|p| chars.next() == Some(p))
}

/// `QString::contains(needle, Qt::CaseInsensitive)`.
pub(crate) fn contains_ci(haystack: &str, needle: &str) -> bool {
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

/// `QString::length()`: UTF-16 units.
pub(crate) fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_are_unicode_decimal_digits() {
        assert!(is_digit('7'));
        assert!(is_digit('\u{0663}'), "ARABIC-INDIC DIGIT THREE");
        assert!(!is_digit('\u{00b2}'), "SUPERSCRIPT TWO is No, not Nd");
        assert!(!is_digit('x'));
    }

    #[test]
    fn sections() {
        assert_eq!(section_first("owner/repo@main", '@'), "owner/repo");
        assert_eq!(section_first("", '@'), "");
        assert_eq!(section_last("a/b/c.zip", '/'), "c.zip");
        assert_eq!(section_last("c.zip", '/'), "c.zip");
    }
}
