//! `QLocale`'s numbers: how a locale writes and reads them, as the original's
//! `QSpinBox` and `QDoubleSpinBox` fields show and accept them.
//!
//! The C++ client never sets a `QLocale`, so its number fields follow the
//! system locale: on a Dutch or German system the opacity field shows
//! `0,50` and accepts `0,5`, and refuses `0.5` (the dot is the group
//! separator there). What it stores (XML, the database) is always written in
//! the C locale, which this module has nothing to do with.
//!
//! The locale data is Qt's own, dumped for every locale Qt 6 knows by
//! `oracle/number_fields/locale_oracle.cpp` into `locale_data.rs`; the
//! parsing is a port of `QLocaleData::numberToCLocale`,
//! `qt_asciiToDouble` and `bytearrayToLongLong` (Qt 6.4), and the formatting
//! of `QLocaleData::applyIntegerFormatting` and `doubleToString` for the
//! `'f'` format. `crates/qtcompat/tests/locale.rs` replays what Qt answered.

use std::borrow::Cow;

use crate::locale_data::{Row, KEYS, LOCALES};

/// The number data of one locale (`QLocaleData`'s number fields).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NumberLocale {
    name: &'static str,
    decimal: Cow<'static, str>,
    group: Cow<'static, str>,
    minus: &'static str,
    plus: &'static str,
    exponential: &'static str,
    zero: char,
    grouping_top: u8,
    grouping_higher: u8,
    grouping_least: u8,
    omit_group: bool,
}

impl Default for NumberLocale {
    fn default() -> Self {
        Self::c()
    }
}

impl NumberLocale {
    fn from_row(row: &'static Row) -> Self {
        let (name, decimal, group, minus, plus, exponential, zero, top, higher, least, options) =
            *row;
        Self {
            name,
            decimal: Cow::Borrowed(decimal),
            group: Cow::Borrowed(group),
            minus,
            plus,
            exponential,
            zero,
            grouping_top: top,
            grouping_higher: higher,
            grouping_least: least,
            // QLocale::OmitGroupSeparator is 0x01.
            omit_group: options & 1 != 0,
        }
    }

    /// `QLocale::c()`.
    pub fn c() -> Self {
        Self::named("C")
    }

    /// `QLocale(name)`: `nl_NL`, `nl-NL`, `nl_NL.UTF-8`, `de_DE@euro` or a
    /// language alone (`nl`, its most likely territory). A name Qt does not
    /// know gives the C locale, as `QLocale` does.
    pub fn named(name: &str) -> Self {
        // Qt drops the code set and modifier, and takes '-' for '_'.
        let base = name
            .split(['.', '@'])
            .next()
            .unwrap_or_default()
            .replace('-', "_");
        let find = |key: &str| {
            KEYS.binary_search_by(|(k, _)| (*k).cmp(key))
                .ok()
                .map(|i| Self::from_row(&LOCALES[usize::from(KEYS[i].1)]))
        };
        if base == "POSIX" || base.is_empty() {
            return find("C").expect("C is in the table");
        }
        find(&base)
            .or_else(|| {
                // language_Territory that Qt has no data for: the language's.
                let language = base.split('_').next().unwrap_or_default();
                find(language)
            })
            .unwrap_or_else(|| find("C").expect("C is in the table"))
    }

    /// The locale Qt takes as the system locale on Unix (Linux and the
    /// fallback elsewhere): `LC_ALL`, else `LC_NUMERIC`, else `LANG`, as
    /// `QSystemLocaleData::readEnvironment` reads them.
    pub fn from_environment(var: impl Fn(&str) -> Option<String>) -> Self {
        let name = ["LC_ALL", "LC_NUMERIC", "LANG"]
            .into_iter()
            .filter_map(&var)
            .find(|v| !v.is_empty())
            .unwrap_or_default();
        Self::named(&name)
    }

    /// A locale with these separators over `base`'s other data: what Qt's
    /// system locale is on Windows and macOS, where the user can change the
    /// decimal and group separators in the system settings.
    pub fn with_separators(mut self, decimal: Option<&str>, group: Option<&str>) -> Self {
        if let Some(d) = decimal.filter(|d| !d.is_empty()) {
            self.decimal = Cow::Owned(d.to_string());
        }
        if let Some(g) = group {
            self.group = Cow::Owned(g.to_string());
        }
        self
    }

    /// The locale's name as `QLocale::name` gives it (`nl_NL`, `C`).
    pub fn name(&self) -> &str {
        self.name
    }

    /// `QLocale::decimalPoint`.
    pub fn decimal_point(&self) -> &str {
        &self.decimal
    }

    /// `QLocale::groupSeparator`.
    pub fn group_separator(&self) -> &str {
        &self.group
    }

    /// `QLocale::negativeSign`.
    pub fn negative_sign(&self) -> &str {
        self.minus
    }

    /// `QLocale::zeroDigit`.
    pub fn zero_digit(&self) -> char {
        self.zero
    }

    fn digit(&self, d: u8) -> char {
        // Suzhou numerals are not contiguous (QTBUG-85409).
        if self.zero == '\u{3007}' && d > 0 {
            return char::from_u32(0x3020 + u32::from(d)).unwrap_or('?');
        }
        char::from_u32(self.zero as u32 + u32::from(d)).unwrap_or('?')
    }

    fn localise_digits(&self, ascii: &str) -> String {
        ascii
            .chars()
            .map(|c| match c {
                '0'..='9' => self.digit(c as u8 - b'0'),
                c => c,
            })
            .collect()
    }

    fn group_digits(&self, digits: &str) -> String {
        // QLocaleData::applyIntegerFormatting with GroupDigits.
        let chars: Vec<char> = digits.chars().collect();
        let count = chars.len() as isize;
        let mut cuts = Vec::new();
        let mut i = count - isize::from(self.grouping_least);
        if i >= isize::from(self.grouping_top) {
            cuts.push(i);
            loop {
                i -= isize::from(self.grouping_higher);
                if self.grouping_higher == 0 || i < isize::from(self.grouping_top) {
                    break;
                }
                cuts.push(i);
            }
        }
        let mut out = String::new();
        for (n, c) in chars.iter().enumerate() {
            if cuts.contains(&(n as isize)) {
                out.push_str(&self.group);
            }
            out.push(*c);
        }
        out
    }

    /// `QLocale::toString(int)`: digit groups unless the locale omits them
    /// (the C locale does).
    pub fn format_int(&self, value: i64) -> String {
        let digits = self.localise_digits(&value.unsigned_abs().to_string());
        let body = if self.omit_group {
            digits
        } else {
            self.group_digits(&digits)
        };
        if value < 0 {
            format!("{}{body}", self.minus)
        } else {
            body
        }
    }

    /// `QLocale::toString(double, 'f', decimals)`: an exact tie rounds away
    /// from zero, as Qt's double-conversion does (Rust's `format!` rounds it
    /// to even). Digit groups unless the locale omits them.
    pub fn format_fixed(&self, value: f64, decimals: usize) -> String {
        if value.is_nan() {
            return "nan".to_string();
        }
        if value.is_infinite() {
            return if value < 0.0 {
                format!("{}inf", self.minus)
            } else {
                "inf".to_string()
            };
        }
        let ascii = fixed_half_up(value.abs(), decimals);
        let (int_part, frac) = match ascii.split_once('.') {
            Some((i, f)) => (i.to_string(), Some(f.to_string())),
            None => (ascii.clone(), None),
        };
        let int_local = self.localise_digits(&int_part);
        let mut body = if self.omit_group {
            int_local
        } else {
            self.group_digits(&int_local)
        };
        if let Some(f) = frac {
            body.push_str(&self.decimal);
            body.push_str(&self.localise_digits(&f));
        }
        // Qt writes the sign of a negative value even when it rounds to zero
        // ("-0.00"), but not for -0.0 itself.
        if value < 0.0 {
            format!("{}{body}", self.minus)
        } else {
            body
        }
    }

    /// `QLocaleData::numericToCLocale`: one character (a code point) of a
    /// number in this locale as the C locale writes it, or `None`.
    fn numeric_to_c(&self, c: char) -> Option<char> {
        let mut buf = [0u8; 4];
        let s: &str = c.encode_utf8(&mut buf);
        if s == self.plus || c == '+' {
            return Some('+');
        }
        if s == self.minus || c == '-' || c == '\u{2212}' {
            return Some('-');
        }
        if s == self.decimal {
            return Some('.');
        }
        if crate::string::compare_case_insensitive(s, self.exponential).is_eq() {
            return Some('e');
        }
        if s == self.group {
            return Some(',');
        }
        if (self.group == "\u{a0}" || self.group == "\u{202f}") && c == ' ' {
            return Some(',');
        }
        let u = c as u32;
        let zero = self.zero as u32;
        if self.zero == '\u{3007}' {
            if u == zero {
                return Some('0');
            }
            if u > 0x3020 && u <= 0x3029 {
                return char::from_u32('0' as u32 + u - 0x3020);
            }
        } else if zero <= u && u < zero + 10 {
            return char::from_u32('0' as u32 + u - zero);
        }
        c.is_ascii_digit().then_some(c)
    }

    /// `QLocaleData::numberToCLocale` with the default number options (group
    /// separators accepted where the locale puts them).
    fn to_c_locale(&self, s: &str) -> Option<String> {
        let s = trim_qt(s);
        if s.is_empty() {
            return None;
        }
        let chars: Vec<char> = s.chars().collect();
        let mut out = String::new();
        let mut digits_in_group: isize = 0;
        let mut decpt: Option<usize> = None;
        let mut last_separator: Option<usize> = None;
        let mut start_of_digits: Option<usize> = None;
        let mut exponent: Option<usize> = None;
        let top = isize::from(self.grouping_top);
        let higher = isize::from(self.grouping_higher);
        let least = isize::from(self.grouping_least);
        let mut idx = 0;
        while idx < chars.len() {
            let c = chars[idx];
            let out_c = match self.numeric_to_c(c) {
                Some(o) => o,
                None => {
                    // The list separator and percent sign come out as ';'
                    // and '%' and fail later; letters pass through for
                    // "inf" and "nan".
                    if c.is_ascii_alphabetic() {
                        c.to_ascii_lowercase()
                    } else if c == ';' || c == '%' {
                        c
                    } else {
                        break;
                    }
                }
            };
            if out_c == '.' {
                if decpt.is_some() || exponent.is_some() {
                    return None;
                }
                decpt = Some(idx);
            } else if out_c == 'e' {
                exponent = Some(idx);
            }
            if start_of_digits.is_none() && out_c.is_ascii_digit() {
                start_of_digits = Some(idx);
                digits_in_group += 1;
            } else if out_c == ',' {
                if decpt.is_some() || exponent.is_some() {
                    return None;
                }
                if last_separator.is_none() {
                    if start_of_digits.is_none()
                        || top > digits_in_group
                        || digits_in_group >= higher + top
                    {
                        return None;
                    }
                } else if digits_in_group != higher {
                    return None;
                }
                last_separator = Some(idx);
                digits_in_group = 0;
                idx += 1;
                continue;
            } else if out_c == '.' || Some(idx) == exponent {
                if last_separator.is_some() && digits_in_group != least {
                    return None;
                }
                last_separator = None;
            } else if out_c.is_ascii_digit() {
                digits_in_group += 1;
            }
            out.push(out_c);
            idx += 1;
        }
        if let Some(l) = last_separator {
            if l + 1 == idx || digits_in_group != least {
                return None;
            }
        }
        (idx == chars.len()).then_some(out)
    }

    /// `QLocale::toDouble`: `None` where Qt's `ok` is false.
    pub fn to_double(&self, s: &str) -> Option<f64> {
        ascii_to_double(&self.to_c_locale(s)?)
    }

    /// `QLocale::toInt`: `None` where Qt's `ok` is false.
    pub fn to_int(&self, s: &str) -> Option<i32> {
        let c = self.to_c_locale(s)?;
        // qstrntoll, base 10: an optional sign and at least one digit, then
        // nothing else.
        let (negative, digits) = match c.as_bytes().first() {
            Some(b'-') => (true, &c[1..]),
            Some(b'+') => (false, &c[1..]),
            _ => (false, &c[..]),
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let magnitude: i128 = digits.bytes().try_fold(0i128, |acc, b| {
            let next = acc * 10 + i128::from(b - b'0');
            (next <= i128::from(i64::MAX) + 1).then_some(next)
        })?;
        let value = if negative { -magnitude } else { magnitude };
        // qlonglong overflow, then the int range (QLocale::toInt).
        if value > i128::from(i64::MAX) || value < i128::from(i64::MIN) {
            return None;
        }
        i32::try_from(value).ok()
    }
}

/// `QStringView::trimmed`: what `QChar::isSpace` counts as white space.
pub(crate) fn trim_qt(s: &str) -> &str {
    crate::string::trimmed(s)
}

/// `qt_asciiToDouble` (no trailing junk, no white space) on the C-locale
/// text `numberToCLocale` made.
fn ascii_to_double(num: &str) -> Option<f64> {
    match num {
        "" => return None,
        "nan" => return Some(f64::NAN),
        "+nan" | "-nan" => return None,
        "inf" | "+inf" => return Some(f64::INFINITY),
        "-inf" => return Some(f64::NEG_INFINITY),
        _ => {}
    }
    // double-conversion's StringToDouble with NO_FLAGS: [+-] digits [. digits]
    // [e [+-] digits], at least one digit before the exponent.
    let b = num.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let mut mantissa_digits = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
        mantissa_digits += 1;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
            mantissa_digits += 1;
        }
    }
    if mantissa_digits == 0 {
        return None;
    }
    if i < b.len() && b[i] == b'e' {
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            i += 1;
        }
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return None;
        }
    }
    if i != b.len() {
        return None;
    }
    let d: f64 = num.parse().ok()?;
    if !d.is_finite() {
        // Overflow.
        return None;
    }
    if d == 0.0 {
        // Underflow: a non-zero digit before the exponent.
        let mantissa = num.split('e').next().unwrap_or_default();
        if mantissa.bytes().any(|c| (b'1'..=b'9').contains(&c)) {
            return None;
        }
    }
    Some(d)
}

/// `value` (not negative) with `decimals` places, an exact tie rounded up.
fn fixed_half_up(value: f64, decimals: usize) -> String {
    // The exact decimal expansion of a double has at most 1074 places; the
    // ones a field holds end long before 80 places past its decimals, so this
    // sees every tie.
    let long = format!("{value:.*}", decimals + 80);
    let (int_part, frac) = long.split_once('.').unwrap_or((&long, ""));
    let mut digits: Vec<u8> = int_part
        .bytes()
        .chain(frac.bytes().take(decimals))
        .map(|b| b - b'0')
        .collect();
    let round_up = frac.as_bytes().get(decimals).is_some_and(|&d| d >= b'5');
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
    let split = digits.len() - decimals;
    let mut s: String = digits[..split]
        .iter()
        .map(|d| char::from(b'0' + d))
        .collect();
    if decimals > 0 {
        s.push('.');
        s.extend(digits[split..].iter().map(|d| char::from(b'0' + d)));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dutch_and_german_write_a_comma() {
        let nl = NumberLocale::named("nl_NL.UTF-8");
        assert_eq!(nl.name(), "nl_NL");
        assert_eq!(nl.format_fixed(0.5, 2), "0,50");
        assert_eq!(nl.format_int(1234567), "1.234.567");
        assert_eq!(nl.to_double("0,5"), Some(0.5));
        assert_eq!(nl.to_double("0.5"), None);
        assert_eq!(nl.to_double("1.234,5"), Some(1234.5));
        assert_eq!(NumberLocale::c().format_int(1234567), "1234567");
        assert_eq!(NumberLocale::c().to_int("1,234"), Some(1234));
    }

    #[test]
    fn ties_round_away_from_zero() {
        let c = NumberLocale::c();
        assert_eq!(c.format_fixed(0.125, 2), "0.13");
        assert_eq!(c.format_fixed(2.5, 0), "3");
        assert_eq!(c.format_fixed(9.995, 2), "9.99"); // 9.99499999...
        assert_eq!(c.format_fixed(99.5, 0), "100");
    }

    #[test]
    fn unknown_names_are_c() {
        assert_eq!(NumberLocale::named("xx_YY").name(), "C");
        assert_eq!(NumberLocale::named("").name(), "C");
        assert_eq!(NumberLocale::named("nl").name(), "nl_NL");
        let env = |k: &str| (k == "LANG").then(|| "de_DE.UTF-8".to_string());
        assert_eq!(NumberLocale::from_environment(env).name(), "de_DE");
    }
}
