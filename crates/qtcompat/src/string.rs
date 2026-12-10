//! `QString` operations whose answer depends on Qt working in UTF-16 code
//! units and folding case with its own tables.
//!
//! Qt measures, cuts, searches and orders strings by UTF-16 code unit, and its
//! `Qt::CaseInsensitive` comparisons fold each character with
//! `QChar::toCaseFolded` (simple case folding), not lower-casing: `ς` matches
//! `Σ`, `ſ` matches `s`, and `ß` does not match `ss`. Each function here does
//! the same, and `oracle/qtcompat` checks them against Qt.

use std::cmp::Ordering;

use crate::qchar::{folded, is_space};

/// `QString::size()` / `length()`: the length in UTF-16 code units.
pub fn len_utf16(text: &str) -> usize {
    text.encode_utf16().count()
}

/// `QString::left(n)`: the first `n` UTF-16 code units.
///
/// Where `n` falls between the halves of a surrogate pair Qt keeps the lone
/// high surrogate; a Rust `String` cannot hold one, so the pair is left out.
pub fn left_utf16(text: &str, n: usize) -> &str {
    let mut units = 0;
    for (index, ch) in text.char_indices() {
        let width = ch.len_utf16();
        if units + width > n {
            return &text[..index];
        }
        units += width;
    }
    text
}

/// `QString::trimmed()`: `QChar::isSpace` characters off both ends.
pub fn trimmed(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// `QString::indexOf(needle, from, Qt::CaseSensitive)` over UTF-16 code
/// units. Fold both sides with [`crate::qchar::folded_utf16`] first for
/// `Qt::CaseInsensitive`.
pub fn index_of_utf16(haystack: &[u16], needle: &[u16], from: usize) -> Option<usize> {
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

/// `QString::indexOf(needle, 0, Qt::CaseInsensitive)`, in UTF-16 code units.
pub fn index_of_case_insensitive(haystack: &str, needle: &str) -> Option<usize> {
    if haystack.is_ascii() && needle.is_ascii() {
        // Nearly every clip name: ASCII folds to its lower case, and a byte is
        // a code unit, without building folded copies.
        let (h, n) = (haystack.as_bytes(), needle.as_bytes());
        if n.is_empty() {
            return Some(0);
        }
        return h.windows(n.len()).position(|w| w.eq_ignore_ascii_case(n));
    }
    index_of_utf16(&folded(haystack), &folded(needle), 0)
}

/// `QString::contains(needle, Qt::CaseInsensitive)`.
pub fn contains_case_insensitive(haystack: &str, needle: &str) -> bool {
    index_of_case_insensitive(haystack, needle).is_some()
}

/// `QString::startsWith(prefix, Qt::CaseInsensitive)`.
pub fn starts_with_case_insensitive(text: &str, prefix: &str) -> bool {
    let text = folded(text);
    let prefix = folded(prefix);
    text.starts_with(&prefix)
}

/// `QString::endsWith(suffix, Qt::CaseInsensitive)`.
pub fn ends_with_case_insensitive(text: &str, suffix: &str) -> bool {
    let text = folded(text);
    let suffix = folded(suffix);
    text.ends_with(&suffix)
}

/// `QString::compare(a, b, Qt::CaseInsensitive)`: folded code units in order,
/// then the shorter first.
pub fn compare_case_insensitive(left: &str, right: &str) -> Ordering {
    // ASCII first, a byte at a time: that is nearly every clip name, and going
    // through UTF-16 and the folding tables for it made sorting the Library by
    // name five times slower than Qt (docs/performance.md). At the first byte
    // that is not ASCII on either side, both sides are at the same character
    // boundary and the same UTF-16 position, so the rest is compared the full
    // way.
    let (l, r) = (left.as_bytes(), right.as_bytes());
    let mut i = 0;
    while i < l.len() && i < r.len() {
        let (a, b) = (l[i], r[i]);
        if a >= 0x80 || b >= 0x80 {
            return folded(&left[i..]).cmp(&folded(&right[i..]));
        }
        match a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()) {
            Ordering::Equal => i += 1,
            other => return other,
        }
    }
    l.len().cmp(&r.len())
}

/// `QString::section(sep, 0, 0)`: everything before the first `sep`.
pub fn section_first(text: &str, sep: char) -> &str {
    text.split(sep).next().unwrap_or("")
}

/// `QString::section(sep, -1)`: everything after the last `sep`.
pub fn section_last(text: &str, sep: char) -> &str {
    text.rsplit(sep).next().unwrap_or("")
}

/// `QString::split(sep, Qt::SkipEmptyParts)`.
pub fn split_skip_empty<'a>(text: &'a str, sep: &str) -> Vec<&'a str> {
    text.split(sep).filter(|part| !part.is_empty()).collect()
}

/// A string that orders as `QString::operator<` does, by UTF-16 code unit: a
/// `QMap<QString, _>` key. A plain `String` orders by code point, which puts a
/// character above the Basic Multilingual Plane after U+E000..U+FFFF where Qt
/// puts it before.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Utf16Key(pub String);

impl Ord for Utf16Key {
    fn cmp(&self, other: &Self) -> Ordering {
        crate::compare_utf16(&self.0, &other.0)
    }
}

impl PartialOrd for Utf16Key {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl From<String> for Utf16Key {
    fn from(text: String) -> Self {
        Self(text)
    }
}

impl From<&str> for Utf16Key {
    fn from(text: &str) -> Self {
        Self(text.to_string())
    }
}

impl std::borrow::Borrow<str> for Utf16Key {
    fn borrow(&self) -> &str {
        &self.0
    }
}

/// `QString::mid(position, n)` counted in UTF-16 units, as Qt counts; `None`
/// is to the end. A position past the end is empty.
pub fn mid_utf16(text: &str, position: usize, n: Option<usize>) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    let start = position.min(units.len());
    let end = match n {
        Some(n) => start.saturating_add(n).min(units.len()),
        None => units.len(),
    };
    String::from_utf16_lossy(&units[start..end])
}

/// `QString::section(sep, 0, 0)` for a string separator: everything before
/// the first `sep`.
pub fn section_first_str<'a>(text: &'a str, sep: &str) -> &'a str {
    text.split(sep).next().unwrap_or("")
}

/// `QString::rightJustified(width, fill)`: padded on the left to `width`
/// UTF-16 units, never truncated.
pub fn right_justified(text: &str, width: usize, fill: char) -> String {
    let len = len_utf16(text);
    if len >= width {
        return text.to_string();
    }
    let mut out: String = std::iter::repeat_n(fill, width - len).collect();
    out.push_str(text);
    out
}

/// `QString::simplified()`: every run of `QChar::isSpace` characters (which
/// include U+00A0 and U+2003) becomes one space, and the ends are trimmed.
pub fn simplified(text: &str) -> String {
    text.split(crate::qchar::is_space)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `QStringList::contains(text, Qt::CaseInsensitive)`.
pub fn list_contains_case_insensitive(list: &[String], text: &str) -> bool {
    list.iter()
        .any(|item| compare_case_insensitive(item, text) == Ordering::Equal)
}

/// `QString::arg(qlonglong a, fieldWidth, base, fillChar)` with a positive
/// (right-aligned) width: lower-case digits; with a `'0'` fill the zeros go
/// after the sign (`-005`), any other fill goes before it (`  -5`), as Qt 6.4
/// pads. Never truncated.
pub fn arg_int(value: i64, width: usize, base: u32, fill: char) -> String {
    let digits = {
        let mut n = value.unsigned_abs();
        let mut out = Vec::new();
        loop {
            out.push(std::char::from_digit((n % u64::from(base)) as u32, base).unwrap_or('0'));
            n /= u64::from(base);
            if n == 0 {
                break;
            }
        }
        out.iter().rev().collect::<String>()
    };
    let sign = if value < 0 { "-" } else { "" };
    let len = sign.len() + digits.len();
    if len >= width {
        return format!("{sign}{digits}");
    }
    let pad: String = std::iter::repeat_n(fill, width - len).collect();
    if fill == '0' {
        format!("{sign}{pad}{digits}")
    } else {
        format!("{pad}{sign}{digits}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn left_counts_utf16_units() {
        assert_eq!(left_utf16("abcdef", 3), "abc");
        assert_eq!(left_utf16("ab", 5), "ab");
        assert_eq!(left_utf16("a\u{1F600}b", 2), "a");
        assert_eq!(left_utf16("a\u{1F600}b", 3), "a\u{1F600}");
        assert_eq!(len_utf16("a\u{1F600}b"), 4);
    }

    #[test]
    fn case_insensitive_folds_rather_than_lowercases() {
        assert!(contains_case_insensitive("SEVILLE/l3rd", "seville"));
        assert!(contains_case_insensitive("Ångström", "åNG"));
        assert!(contains_case_insensitive("anything", ""));
        assert!(!contains_case_insensitive("abc", "abcd"));
        assert!(contains_case_insensitive("ΣΟΦΟΣ", "σοφος"));
        assert!(!contains_case_insensitive("STRASSE", "straße"));
        assert!(starts_with_case_insensitive("DCI-4K", "dci"));
        assert!(ends_with_case_insensitive("Show.XML", ".xml"));
        assert_eq!(compare_case_insensitive("Mike", "mike"), Ordering::Equal);
        assert_eq!(compare_case_insensitive("alpha", "Mike"), Ordering::Less);
        assert_eq!(index_of_case_insensitive("a\u{1F600}Bc", "bC"), Some(3));
    }

    #[test]
    fn sections_and_trimming() {
        assert_eq!(section_first("owner/repo@main", '@'), "owner/repo");
        assert_eq!(section_first("", '@'), "");
        assert_eq!(section_last("a/b/c.zip", '/'), "c.zip");
        assert_eq!(trimmed("\u{3000} x \u{85}"), "x");
        assert_eq!(trimmed("\u{200B}x"), "\u{200B}x");
        assert_eq!(split_skip_empty(",a,,b,", ","), ["a", "b"]);
    }

    #[test]
    fn keys_order_by_utf16_code_unit() {
        let mut keys = [Utf16Key::from("\u{FF5E}"), Utf16Key::from("\u{1F600}")];
        keys.sort();
        assert_eq!(keys[0].0, "\u{1F600}");
    }
}
