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

use std::cmp::Ordering;

/// `QString::arg(double)` with its defaults: `%g` with six significant digits.
///
/// Qt 6 hands this to its own double-to-string conversion, which follows printf
/// `%g` except that a negative zero is written as `0`.
pub fn fmt_g(value: f64) -> String {
    fmt_g_precision(value, 6)
}

/// `%g` with the given number of significant digits.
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

    let precision = precision.max(1);

    // Rounding to the precision first decides the exponent: 999999.5 rounds up
    // to 1e+06 and has to be written in scientific form.
    let scientific = format!("{:.*e}", precision - 1, value);
    let (mantissa, exponent) = scientific
        .split_once('e')
        .expect("Rust always writes an exponent");
    let exponent: i32 = exponent.parse().expect("the exponent is a number");

    if exponent < -4 || exponent >= precision as i32 {
        let mantissa = strip_trailing_zeros(mantissa);
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{mantissa}e{sign}{:02}", exponent.abs())
    } else {
        let decimals = (precision as i32 - 1 - exponent).max(0) as usize;
        strip_trailing_zeros(&format!("{:.*}", decimals, value)).to_string()
    }
}

fn strip_trailing_zeros(number: &str) -> &str {
    if !number.contains('.') {
        return number;
    }
    number.trim_end_matches('0').trim_end_matches('.')
}

/// `QString::arg(double, 0, 'f', decimals)`: fixed notation, rounded.
pub fn fmt_f(value: f64, decimals: usize) -> String {
    format!("{:.*}", decimals, value)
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
    left.encode_utf16().cmp(right.encode_utf16())
}

/// `QString::compare(a, b, Qt::CaseInsensitive)`: code units compared after
/// folding each one's case.
pub fn compare_case_insensitive(left: &str, right: &str) -> Ordering {
    // ASCII first, a byte at a time: that is nearly every clip name, and
    // going through UTF-16 and Unicode case tables for it made sorting the
    // Library by name five times slower than Qt (docs/performance.md). At the
    // first byte that is not ASCII on either side, both sides are at the same
    // character boundary and the same UTF-16 position, so the rest is
    // compared the full way.
    let (l, r) = (left.as_bytes(), right.as_bytes());
    let mut i = 0;
    while i < l.len() && i < r.len() {
        let (a, b) = (l[i], r[i]);
        if a >= 0x80 || b >= 0x80 {
            return compare_case_insensitive_utf16(&left[i..], &right[i..]);
        }
        match a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()) {
            Ordering::Equal => i += 1,
            other => return other,
        }
    }
    l.len().cmp(&r.len())
}

fn compare_case_insensitive_utf16(left: &str, right: &str) -> Ordering {
    let fold = |unit: u16| -> u32 {
        // Qt folds per UTF-16 unit with its own tables; for every character it
        // can fold that is the simple lowercase mapping.
        match char::from_u32(unit as u32) {
            Some(c) => {
                let mut lower = c.to_lowercase();
                match (lower.next(), lower.next()) {
                    (Some(l), None) => l as u32,
                    _ => c as u32,
                }
            }
            None => unit as u32,
        }
    };
    left.encode_utf16()
        .map(fold)
        .cmp(right.encode_utf16().map(fold))
}

/// `QString::toLongLong(&ok)` in base 10: surrounding whitespace allowed, a
/// sign allowed, nothing else.
pub fn to_long_long(text: &str) -> Option<i64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<i64>().ok()
}

/// `QString::toInt(&ok)` in base 10.
pub fn to_int(text: &str) -> Option<i32> {
    to_long_long(text).and_then(|v| i32::try_from(v).ok())
}

/// `QString::toDouble(&ok)`.
pub fn to_double(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Qt accepts "inf" and "nan" in the C locale, as Rust does, but not
    // "infinity" spelled out or a hexadecimal float.
    let lower = trimmed.to_ascii_lowercase();
    let bare = lower.trim_start_matches(['+', '-']);
    if bare == "infinity" || bare.starts_with("0x") {
        return None;
    }
    trimmed.parse::<f64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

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
                    compare_case_insensitive_utf16(l, r),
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
}
