//! The small parts of Qt's behaviour that the client's wire formats depend on.
//!
//! The C++ client builds every AMCP command with `QString::arg`, sums file names
//! with `qChecksum`, and orders names with `QString::compare`. A server, a
//! database or an operator's muscle memory has come to rely on the exact text
//! those produce, so the rewrite reproduces them here rather than reaching for
//! Rust's nearest equivalent, which differs in small ways (`{}` prints `0.1f32`
//! as `0.1` but `1e7` as `10000000`; Qt prints `1e+07`).
//!
//! Every function in this crate is checked against the real Qt by the oracle in
//! `oracle/`, which compiles the original C++ and prints what it produces.

#![deny(missing_docs)]
#![deny(
    unsafe_code,
    unsafe_op_in_unsafe_fn,
    clippy::undocumented_unsafe_blocks
)]

use std::cmp::Ordering;

pub mod case;
pub mod color;
pub mod dir;
pub mod edit_menu;
pub mod file;
pub mod file_info;
pub mod hash;
pub mod io;
pub mod ip;
pub mod key_bindings;
pub mod line_control;
pub mod locale;
#[rustfmt::skip]
mod locale_data;
#[cfg(feature = "net")]
pub mod net;
pub mod network;
pub mod percent;
pub mod proxy;
pub mod qchar;
mod qchar_tables;
pub mod size;
pub mod socket;
pub mod spin;
pub mod string;
pub mod text_boundary;
pub mod text_control;
#[cfg(feature = "url")]
pub mod url;
pub mod utf8;
pub mod xml_utils;

pub use string::Utf16Key;
pub use utf8::{from_utf8, Utf8Decoder};

/// `QString::arg(double)` with its defaults: `%g` with six significant digits.
///
/// Qt 6 hands this to its own double-to-string conversion, which follows printf
/// `%g` except that a negative zero is written as `0`.
pub fn fmt_g(value: f64) -> String {
    fmt_g_precision(value, 6)
}

/// `%g` with the given number of significant digits, as
/// `QString::number(d, 'g', precision)` writes it: an exact tie rounded away
/// from zero (Rust's `format!` rounds it to even: 12345.25 is "12345.2" there
/// and "12345.3" in Qt), negative zero written as "0".
pub fn fmt_g_precision(value: f64, precision: usize) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value < 0.0 {
            "-inf".to_string()
        } else {
            "inf".to_string()
        };
    }
    if value == 0.0 {
        return "0".to_string();
    }
    let precision = precision.max(1) as i32;
    let (digits, point) = exact_decimal(value);
    let (mut digits, point) = round_digits(&digits, point, precision);
    while digits.len() > 1 && digits.last() == Some(&b'0') {
        digits.pop();
    }
    // Rounding decides the exponent: 999999.5 becomes 1e+06.
    let exponent = point - 1;
    let sign = if value < 0.0 { "-" } else { "" };
    let text = String::from_utf8(digits).expect("ASCII digits");
    if exponent < -4 || exponent >= precision {
        let (first, rest) = text.split_at(1);
        let rest = if rest.is_empty() {
            String::new()
        } else {
            format!(".{rest}")
        };
        let esign = if exponent < 0 { '-' } else { '+' };
        format!("{sign}{first}{rest}e{esign}{:02}", exponent.abs())
    } else if point <= 0 {
        format!("{sign}0.{}{text}", "0".repeat((-point) as usize))
    } else if point as usize >= text.len() {
        format!("{sign}{text}{}", "0".repeat(point as usize - text.len()))
    } else {
        let (whole, fraction) = text.split_at(point as usize);
        format!("{sign}{whole}.{fraction}")
    }
}

/// The exact decimal expansion of a finite, non-zero `|d|`: its significant
/// digits and where the point goes (`value = 0.DIGITS x 10^point`).
fn exact_decimal(d: f64) -> (Vec<u8>, i32) {
    // 800 significant digits are more than any double has (767 at most), so
    // this is the exact value, not a rounding of it.
    let text = format!("{:.800e}", d.abs());
    let (mantissa, exponent) = text.split_once('e').expect("an exponent");
    let mut digits: Vec<u8> = mantissa.bytes().filter(|b| *b != b'.').collect();
    while digits.len() > 1 && digits.last() == Some(&b'0') {
        digits.pop();
    }
    (digits, exponent.parse::<i32>().expect("a number") + 1)
}

/// Keeps the first `keep` digits, rounding half away from zero as Qt's
/// double-to-string conversion does on an exact tie.
fn round_digits(digits: &[u8], point: i32, keep: i32) -> (Vec<u8>, i32) {
    if keep < 0 {
        return (Vec::new(), point);
    }
    let keep = keep as usize;
    if keep >= digits.len() {
        return (digits.to_vec(), point);
    }
    let mut kept = digits[..keep].to_vec();
    let mut point = point;
    if digits[keep] >= b'5' {
        let mut i = kept.len();
        loop {
            if i == 0 {
                kept.insert(0, b'1');
                point += 1;
                break;
            }
            i -= 1;
            if kept[i] == b'9' {
                kept[i] = b'0';
            } else {
                kept[i] += 1;
                break;
            }
        }
    }
    (kept, point)
}

/// `QString::arg(double, 0, 'f', decimals)`: fixed notation, rounded.
///
/// An exact tie rounds away from zero, a negative number keeps its sign even
/// when it rounds to zero (`-0.04` is "-0.0"), and negative zero is written
/// without one. Infinity and NaN are written as `%g` writes them.
pub fn fmt_f(value: f64, decimals: usize) -> String {
    if !value.is_finite() {
        return fmt_g(value);
    }
    let sign = if value < 0.0 { "-" } else { "" };
    let (digits, point) = if value == 0.0 {
        (Vec::new(), 0)
    } else {
        let (digits, point) = exact_decimal(value);
        round_digits(&digits, point, point + decimals as i32)
    };
    let at = |i: i32| -> char {
        if i >= 0 && (i as usize) < digits.len() {
            digits[i as usize] as char
        } else {
            '0'
        }
    };
    let mut out = String::from(sign);
    if point <= 0 {
        out.push('0');
    } else {
        for i in 0..point {
            out.push(at(i));
        }
    }
    if decimals > 0 {
        out.push('.');
        for i in 0..decimals as i32 {
            out.push(at(point + i));
        }
    }
    out
}

/// `QString::number(d, 'g', QLocale::FloatingPointShortest)`, which is also
/// `QVariant(double).toString()` and how Qt's JSON writes a double: the
/// shortest digits that read back as `d`, in fixed or exponent form, whichever
/// Qt's length rule picks, with `-0` written as `0`.
pub fn fmt_shortest(d: f64) -> String {
    if d == 0.0 {
        return "0".to_string();
    }
    if d.is_nan() {
        return "nan".to_string();
    }
    if d.is_infinite() {
        return if d < 0.0 { "-inf" } else { "inf" }.to_string();
    }
    let sci = format!("{:e}", d.abs());
    let (mantissa, exponent) = sci.split_once('e').expect("an exponent");
    let mut digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let decpt: i64 = exponent.parse::<i64>().expect("a number") + 1;
    shortest_tie_to_even(d, &mut digits);
    let count = digits.len() as i64;

    // Qt's bias: exponent form adds a separator, a sign and two digits.
    let mut bias: i64 = 4;
    if count <= decpt && count > 1 {
        bias += 1;
    } else if count == 1 && decpt <= 0 {
        bias -= 1;
    }
    let use_decimal = if decpt <= 0 {
        1 - decpt <= bias
    } else if decpt <= count {
        0 <= bias
    } else {
        decpt <= count + bias
    };

    let sign = if d < 0.0 { "-" } else { "" };
    if use_decimal {
        if decpt <= 0 {
            format!("{sign}0.{}{digits}", "0".repeat((-decpt) as usize))
        } else if decpt >= count {
            format!("{sign}{digits}{}", "0".repeat((decpt - count) as usize))
        } else {
            let (whole, fraction) = digits.split_at(decpt as usize);
            format!("{sign}{whole}.{fraction}")
        }
    } else {
        let exponent = decpt - 1;
        let (first, rest) = digits.split_at(1);
        let point = if rest.is_empty() {
            String::new()
        } else {
            format!(".{rest}")
        };
        let esign = if exponent < 0 { '-' } else { '+' };
        format!("{sign}{first}{point}e{esign}{:02}", exponent.abs())
    }
}

/// Rust and Qt pick the same shortest digits except where `d` lies exactly
/// half way between the two shortest candidates (`-0.73416900634765625`,
/// whose 16-digit neighbours `...562` and `...563` both read back as it):
/// Rust takes the upper, Qt's double-conversion the even one.
fn shortest_tie_to_even(d: f64, digits: &mut String) {
    let n = digits.len();
    // Every double is an exact decimal of at most 767 significant digits.
    let exact = format!("{:.800e}", d.abs());
    let exact: String = exact
        .split_once('e')
        .expect("an exponent")
        .0
        .chars()
        .filter(|c| *c != '.')
        .collect();
    let exact = exact.trim_end_matches('0');
    if exact.len() != n + 1 || !exact.ends_with('5') {
        return;
    }
    let lower = &exact[..n];
    let last = lower.as_bytes()[n - 1] - b'0';
    if last.is_multiple_of(2) && digits.as_str() != lower {
        *digits = lower.to_string();
    }
}

/// `qChecksum(data)` with Qt's default, `Qt::ChecksumIso3309`: CRC-16/X-25.
///
/// The client names the file recorder's consumer index by this sum of the file
/// name, and removes it by the same, so the number has to come out as Qt's did
/// for a recording started by the old client to be stoppable by this one.
pub fn checksum(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xffff;
    for &byte in data {
        crc ^= byte as u16;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0x8408
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// `QString::compare(a, b, Qt::CaseSensitive)`: UTF-16 code unit order.
///
/// Differs from `str::cmp` (code point order) only where a character above the
/// basic plane meets one in U+E000..U+FFFF, but that is a difference.
pub fn compare_utf16(left: &str, right: &str) -> Ordering {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    // UTF-8 bytes sort in code point order, which is UTF-16 order but for
    // the characters above the basic plane (lead bytes F0..F4): their
    // surrogates sort before U+E000..U+FFFF (lead bytes EE and EF). Every
    // key of the OSC monitor's batch is compared here thousands of times a
    // second, so nothing is decoded.
    let order = left.cmp(right);
    if order == Ordering::Equal {
        return order;
    }
    let differing = left.iter().zip(right).find(|(l, r)| l != r);
    match differing {
        Some((&l, &r)) if l >= 0xF0 && matches!(r, 0xEE | 0xEF) => Ordering::Less,
        Some((&l, &r)) if r >= 0xF0 && matches!(l, 0xEE | 0xEF) => Ordering::Greater,
        _ => order,
    }
}

/// `QString::compare(a, b, Qt::CaseInsensitive)`: code units compared after
/// case folding with Qt's own tables (see [`string::compare_case_insensitive`]).
pub fn compare_case_insensitive(left: &str, right: &str) -> Ordering {
    string::compare_case_insensitive(left, right)
}

/// `QString::toLongLong(&ok)` in base 10: surrounding ASCII whitespace
/// allowed, a sign allowed, nothing else.
///
/// Qt 6.4 parses a C string here, so the text ends at the first NUL
/// (`"6\0x"` is 6) and only C `isspace` whitespace is skipped (a no-break
/// space or U+2003 makes it fail, unlike in [`to_double`]). Both were found
/// by caspar-playout's `tests/differential.rs` against the compiled Qt.
pub fn to_long_long(text: &str) -> Option<i64> {
    let text = text.split('\0').next().unwrap_or("");
    let trimmed = text.trim_matches(is_c_space);
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<i64>().ok()
}

/// C `isspace` in the C locale: the whitespace `QString::toInt` skips.
fn is_c_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r')
}

/// `QString::toLongLong(&ok, base)` for bases 2 to 36: surrounding ASCII
/// whitespace and a sign allowed, and for base 16 a `0x`/`0X` prefix after the
/// sign (`"-0x10"` is -16), nothing else. Text ends at a NUL as in
/// [`to_long_long`]. Checked against Qt 6.4 by `oracle/qtcompat`.
pub fn to_long_long_base(text: &str, base: u32) -> Option<i64> {
    if !(2..=36).contains(&base) {
        return None;
    }
    let text = text.split('\0').next().unwrap_or("");
    let trimmed = text.trim_matches(is_c_space);
    let (negative, body) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    let body = if base == 16 {
        body.strip_prefix("0x")
            .or_else(|| body.strip_prefix("0X"))
            .unwrap_or(body)
    } else {
        body
    };
    if body.is_empty() || !body.chars().all(|c| c.is_digit(base)) {
        return None;
    }
    let magnitude = u64::from_str_radix(body, base).ok()?;
    if negative {
        if magnitude == 1 << 63 {
            Some(i64::MIN)
        } else {
            i64::try_from(magnitude).ok().map(|v| -v)
        }
    } else {
        i64::try_from(magnitude).ok()
    }
}

/// `QString::toInt(&ok, base)`: [`to_long_long_base`] that fits an `int`.
pub fn to_int_base(text: &str, base: u32) -> Option<i32> {
    to_long_long_base(text, base).and_then(|v| i32::try_from(v).ok())
}

/// `qBound(min, value, max)`: `qMax(min, qMin(max, value))`, so `min` wins
/// when the range is empty.
pub fn q_bound<T: PartialOrd + Copy>(min: T, value: T, max: T) -> T {
    let inner = if max < value { max } else { value };
    if min > inner {
        min
    } else {
        inner
    }
}

/// `QString::toInt(&ok)` in base 10.
pub fn to_int(text: &str) -> Option<i32> {
    to_long_long(text).and_then(|v| i32::try_from(v).ok())
}

/// `QString::toInt()` with no `ok`: 0 for anything that is not a number.
pub fn to_int_or_zero(text: &str) -> i32 {
    to_int(text).unwrap_or(0)
}

/// `QString::toDouble()` with no `ok`: the number, or what Qt returns when it
/// is not one. That is 0, except for a value too large for a double, where Qt
/// returns the infinity it overflowed to ("1e400" is inf, "-1e400" -inf).
pub fn to_double_or_zero(text: &str) -> f64 {
    if let Some(value) = to_double(text) {
        return value;
    }
    let text = text.trim().replace('\u{2212}', "-");
    match text.parse::<f64>() {
        Ok(v) if v.is_infinite() && !text.to_ascii_lowercase().contains("inf") => v,
        _ => 0.0,
    }
}

/// `QString::toDouble(&ok)`.
///
/// Surrounding Unicode whitespace is skipped (`QChar::isSpace`, the same set
/// as Rust's `char::is_whitespace`), and U+2212 MINUS SIGN counts as '-'.
/// A value out of range is not a number: Qt sets `ok` false when the text
/// overflows to infinity or a non-zero text underflows to zero. For the value
/// Qt returns then (the infinity), use [`to_double_or_zero`].
pub fn to_double(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let text = trimmed.replace('\u{2212}', "-");
    // Qt accepts "inf" and "nan" in the C locale, as Rust does, but not
    // "infinity" spelled out, a signed "nan" or a hexadecimal float.
    let lower = text.to_ascii_lowercase();
    let bare = lower.trim_start_matches(['+', '-']);
    if bare == "infinity" || bare.starts_with("0x") || (bare == "nan" && bare != lower) {
        return None;
    }
    let value = text.parse::<f64>().ok()?;
    if value.is_infinite() && bare != "inf" {
        return None;
    }
    if value == 0.0
        && bare
            .bytes()
            .take_while(|b| *b != b'e')
            .any(|b| (b'1'..=b'9').contains(&b))
    {
        return None;
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The byte comparison is the UTF-16 one, for every pair of texts made
    /// of characters on both sides of the surrogates.
    #[test]
    fn compare_utf16_is_code_unit_order() {
        let parts = [
            "",
            "a",
            "B",
            "/",
            "\u{7F}",
            "\u{80}",
            "\u{7FF}",
            "\u{800}",
            "\u{D7FF}",
            "\u{E000}",
            "\u{EFFF}",
            "\u{F000}",
            "\u{FFFF}",
            "\u{10000}",
            "\u{1F600}",
            "\u{10FFFF}",
        ];
        let mut texts = Vec::new();
        for a in parts {
            for b in parts {
                texts.push(format!("{a}{b}"));
                texts.push(format!("x{a}/{b}y"));
            }
        }
        for a in &texts {
            for b in &texts {
                assert_eq!(
                    compare_utf16(a, b),
                    a.encode_utf16().cmp(b.encode_utf16()),
                    "{a:?} {b:?}"
                );
            }
        }
    }

    #[test]
    fn to_int_and_to_double_whitespace_and_nul_as_qt() {
        // What Qt 6.4.2 returned for QString::toInt(&ok) / toDouble(&ok).
        assert_eq!(to_int("1\0"), Some(1));
        assert_eq!(to_int("6\0🎬true"), Some(6));
        assert_eq!(to_int("\u{0}1"), None);
        assert_eq!(to_int("\u{a0}1"), None);
        assert_eq!(to_int("1\u{2003}"), None);
        assert_eq!(to_int("\u{b}1"), Some(1));
        assert_eq!(to_int(" 1 "), Some(1));
        assert_eq!(to_double("\u{a0}1.5"), Some(1.5));
        assert_eq!(to_double("1\u{2028}"), Some(1.0));
        assert_eq!(to_double("1.5\0zz"), None);
        assert_eq!(to_double("1\0"), None);
    }

    #[test]
    #[allow(clippy::approx_constant)] // 3.14159 is a test value, not pi.
    fn g_matches_qt_for_floats() {
        // Every pair is what Qt 6.4 printed for QString("%1").arg(float).
        let cases: &[(f32, &str)] = &[
            (0.1, "0.1"),
            (0.5, "0.5"),
            (1.0, "1"),
            (1.5, "1.5"),
            (0.333333, "0.333333"),
            (100000.0, "100000"),
            (1234567.0, "1.23457e+06"),
            (1e7, "1e+07"),
            (1e16, "1e+16"),
            (1e-4, "0.0001"),
            (1e-5, "1e-05"),
            (0.0001234, "0.0001234"),
            (-0.25, "-0.25"),
            (123456789.0, "1.23457e+08"),
            (0.0, "0"),
            (-0.0, "0"),
            (1e20, "1e+20"),
            (3.14159, "3.14159"),
            (2.0 / 3.0, "0.666667"),
            (12345678912345.0, "1.23457e+13"),
        ];
        for (value, wanted) in cases {
            assert_eq!(fmt_g(*value as f64), *wanted, "{value}");
        }
        assert_eq!(fmt_g(f64::NAN), "nan");
        assert_eq!(fmt_g(f64::INFINITY), "inf");
    }

    #[test]
    fn g_rounds_before_choosing_the_form() {
        assert_eq!(fmt_g(999999.5), "1e+06");
        assert_eq!(fmt_g(0.000099999999), "0.0001");
        assert_eq!(fmt_g(1e100), "1e+100");
    }

    #[test]
    fn checksum_is_crc16_x25() {
        assert_eq!(checksum(b"123456789"), 36974);
        assert_eq!(checksum(b""), 0);
        assert_eq!(checksum(b"test.mov"), 37730);
    }

    #[test]
    fn case_insensitive_ascii_fast_path_agrees_with_the_full_comparison() {
        let words = [
            "",
            "a",
            "A",
            "ab",
            "aB",
            "Ab",
            "abc",
            "Café",
            "CAFÉ",
            "cafe",
            "café x",
            "Über",
            "über",
            "uber",
            "テロップ",
            "テロップ 2",
            "\u{212A}elvin",
            "kelvin",
            "KELVIN",
            "z",
            "Z~",
            "z_",
            "[",
            "`",
            "\u{1F3AC} clip",
            "\u{FF41}",
        ];
        for l in words {
            for r in words {
                assert_eq!(
                    compare_case_insensitive(l, r),
                    crate::qchar::folded(l).cmp(&crate::qchar::folded(r)),
                    "{l:?} vs {r:?}"
                );
            }
        }
    }

    #[test]
    fn case_insensitive_compare_folds() {
        assert_eq!(compare_case_insensitive("Mike", "mike"), Ordering::Equal);
        assert_eq!(compare_case_insensitive("alpha", "Mike"), Ordering::Less);
        assert_eq!(compare_utf16("Mike", "mike"), Ordering::Less);
    }

    #[test]
    fn utf16_order_differs_from_code_point_order() {
        // U+1F600 is a surrogate pair starting 0xD83D, below U+FF21.
        assert_eq!(compare_utf16("\u{1F600}", "\u{FF21}"), Ordering::Less);
        assert_eq!("\u{1F600}".cmp("\u{FF21}"), Ordering::Greater);
    }

    #[test]
    fn numbers_parse_like_qt() {
        assert_eq!(to_long_long(" 42 "), Some(42));
        assert_eq!(to_long_long("+5"), Some(5));
        assert_eq!(to_long_long("-5"), Some(-5));
        assert_eq!(to_long_long("5x"), None);
        assert_eq!(to_long_long(""), None);
        assert_eq!(to_double("1/25"), None);
        assert_eq!(to_double("2997"), Some(2997.0));
    }

    #[test]
    fn numbers_as_qt_6_4_writes_them() {
        // QString::number(d,'f',2) | 'f',1 | 'f',0 | 'f',9 | number(d) | 'g',3,
        // as Qt 6.4.2 printed them.
        let cases: &[(f64, &str)] = &[
            (-0.0, "0.00|0.0|0|0.000000000|0|0"),
            (-70.25, "-70.25|-70.3|-70|-70.250000000|-70.25|-70.3"),
            (0.125, "0.13|0.1|0|0.125000000|0.125|0.125"),
            (2.5, "2.50|2.5|3|2.500000000|2.5|2.5"),
            (-0.5, "-0.50|-0.5|-1|-0.500000000|-0.5|-0.5"),
            (0.375, "0.38|0.4|0|0.375000000|0.375|0.375"),
            (1234565.0, "1234565.00|1234565.0|1234565|1234565.000000000|1.23457e+06|1.23e+06"),
            (0.0000125, "0.00|0.0|0|0.000012500|1.25e-05|1.25e-05"),
            (2.25, "2.25|2.3|2|2.250000000|2.25|2.25"),
            (999999.5, "999999.50|999999.5|1000000|999999.500000000|1e+06|1e+06"),
            (9.9999995, "10.00|10.0|10|9.999999500|10|10"),
            (0.000099999995, "0.00|0.0|0|0.000100000|0.0001|0.0001"),
            (1e-5, "0.00|0.0|0|0.000010000|1e-05|1e-05"),
            (123456789.0, "123456789.00|123456789.0|123456789|123456789.000000000|1.23457e+08|1.23e+08"),
            (0.1, "0.10|0.1|0|0.100000000|0.1|0.1"),
            (1.0 / 3.0, "0.33|0.3|0|0.333333333|0.333333|0.333"),
            (-0.04, "-0.04|-0.0|-0|-0.040000000|-0.04|-0.04"),
            (5e-324, "0.00|0.0|0|0.000000000|4.94066e-324|4.94e-324"),
            (0.05, "0.05|0.1|0|0.050000000|0.05|0.05"),
            (0.15, "0.15|0.1|0|0.150000000|0.15|0.15"),
            (0.25, "0.25|0.3|0|0.250000000|0.25|0.25"),
            (0.35, "0.35|0.3|0|0.350000000|0.35|0.35"),
            (
                1e21,
                "1000000000000000000000.00|1000000000000000000000.0|1000000000000000000000|1000000000000000000000.000000000|1e+21|1e+21",
            ),
            (0.00001234565, "0.00|0.0|0|0.000012346|1.23456e-05|1.23e-05"),
        ];
        for (d, expected) in cases {
            let got = [
                fmt_f(*d, 2),
                fmt_f(*d, 1),
                fmt_f(*d, 0),
                fmt_f(*d, 9),
                fmt_g(*d),
                fmt_g_precision(*d, 3),
            ]
            .join("|");
            assert_eq!(&got, expected, "{d}");
        }
    }
}
