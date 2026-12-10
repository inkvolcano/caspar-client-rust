//! Qt string behaviour this crate needs that `qtcompat` does not have yet.
//! To move into `qtcompat` at merge.

/// `QString::size()`: the length in UTF-16 code units.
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

/// `QString::contains(needle, Qt::CaseInsensitive)`. Qt folds each UTF-16
/// unit; lower-casing both sides gives the same answer for every text a log
/// or a search box holds.
pub fn contains_case_insensitive(haystack: &str, needle: &str) -> bool {
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

/// `QString::trimmed()`: whitespace off both ends.
pub fn trimmed(text: &str) -> &str {
    text.trim()
}

/// `QString::arg(double, 0, 'f', decimals)`: fixed notation, rounding the
/// exact binary value half away from zero, as Qt's double-conversion does.
/// `qtcompat::fmt_f` uses Rust's ties-to-even, so 3.25 gives "3.2" where Qt
/// writes "3.3"; this is the fix to move there.
pub fn fmt_f(value: f64, decimals: usize) -> String {
    if !value.is_finite() {
        return qtcompat::fmt_f(value, decimals);
    }
    // Every finite double is an exact decimal of at most 1074 fraction digits.
    let exact = format!("{:.1100}", value.abs());
    let (int_part, frac_part) = exact.split_once('.').unwrap_or((&exact, ""));
    let mut digits: Vec<u8> = int_part
        .bytes()
        .chain(frac_part.bytes().take(decimals))
        .map(|b| b - b'0')
        .collect();
    let round_up = frac_part
        .as_bytes()
        .get(decimals)
        .is_some_and(|d| *d >= b'5');
    if round_up {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, 1);
                break;
            }
            i -= 1;
            if digits[i] == 9 {
                digits[i] = 0;
            } else {
                digits[i] += 1;
                break;
            }
        }
    }
    let int_len = digits.len() - decimals;
    let mut text: String = digits[..int_len]
        .iter()
        .map(|d| (b'0' + d) as char)
        .collect();
    if decimals > 0 {
        text.push('.');
        text.extend(digits[int_len..].iter().map(|d| (b'0' + d) as char));
    }
    let negative = value < 0.0 && text.bytes().any(|b| b != b'0' && b != b'.');
    if negative {
        text.insert(0, '-');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn left_counts_utf16_units() {
        assert_eq!(left_utf16("abcdef", 3), "abc");
        assert_eq!(left_utf16("ab", 5), "ab");
        // U+1F600 is two units: cutting between them leaves it out.
        assert_eq!(left_utf16("a\u{1F600}b", 2), "a");
        assert_eq!(left_utf16("a\u{1F600}b", 3), "a\u{1F600}");
        assert_eq!(len_utf16("a\u{1F600}b"), 4);
    }

    #[test]
    fn fixed_rounds_half_away_from_zero() {
        assert_eq!(fmt_f(3.25, 1), "3.3");
        assert_eq!(fmt_f(12.345, 1), "12.3");
        assert_eq!(fmt_f(99.99, 1), "100.0");
        assert_eq!(fmt_f(0.0, 1), "0.0");
        assert_eq!(fmt_f(-0.04, 1), "0.0");
        assert_eq!(fmt_f(-2.5, 0), "-3");
    }

    #[test]
    fn contains_ignores_case() {
        assert!(contains_case_insensitive("Connection REFUSED", "refused"));
        assert!(!contains_case_insensitive("abc", "abd"));
    }
}
