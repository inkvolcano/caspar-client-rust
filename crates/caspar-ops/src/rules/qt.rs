//! The Qt string behaviour these rules depend on, mostly from `qtcompat`
//! under the names the rules use.

/// `QChar::isLetterOrNumber()` judged per UTF-16 unit: a character outside
/// the basic plane is two surrogates to Qt, and a surrogate is neither.
pub fn is_letter_or_number(c: char) -> bool {
    (c as u32) <= 0xFFFF && qtcompat::qchar::is_letter_or_number(c)
}

pub use qtcompat::qchar::is_space;
pub use qtcompat::string::trimmed;

/// `QString::toUpper()`.
pub fn to_upper(s: &str) -> String {
    s.to_uppercase()
}

/// `QString::toInt()` with the `ok` ignored: 0 when it does not read.
pub fn to_int(s: &str) -> i32 {
    qtcompat::to_int_or_zero(s)
}

/// The length Qt would give: UTF-16 units.
pub fn len16(s: &str) -> usize {
    qtcompat::string::len_utf16(s)
}

/// `QString::mid(from, n)` on UTF-16 units; `n = None` is to the end.
pub fn mid16(s: &str, from: usize, n: Option<usize>) -> String {
    let units: Vec<u16> = s.encode_utf16().collect();
    let start = from.min(units.len());
    let end = match n {
        Some(n) => (start + n).min(units.len()),
        None => units.len(),
    };
    String::from_utf16_lossy(&units[start..end])
}

/// `QString::section(sep, 0, 0)`: what comes before the first `sep`.
pub fn first_section(s: &str, sep: &str) -> String {
    s.split(sep).next().unwrap_or("").to_string()
}

/// `QString::split(sep).last()` (the whole string when there is no `sep`).
pub fn last_part(s: &str, sep: char) -> String {
    s.rsplit(sep).next().unwrap_or("").to_string()
}

/// `QString::number(n)`'s `%1` with field width and zero fill,
/// `arg(n, width, 10, QChar('0'))`.
pub fn pad2(n: i64) -> String {
    format!("{n:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_numbers_as_qt_reads_them() {
        assert!(is_letter_or_number('a'));
        assert!(is_letter_or_number('É'));
        assert!(is_letter_or_number('٣'));
        assert!(is_letter_or_number('²'));
        assert!(!is_letter_or_number('_'));
        assert!(!is_letter_or_number('\u{202E}'));
        // Above the basic plane: a surrogate pair to Qt, so not a letter.
        assert!(!is_letter_or_number('𝐀'));
    }
}
