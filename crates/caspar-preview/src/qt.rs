//! Qt behaviour this crate's strings depend on and `qtcompat` does not have
//! yet. Per PORTING.md these live here until the owner of `qtcompat` moves
//! them: `QJsonDocument::toJson(Compact)`, `QUrl::toPercentEncoding` and
//! `QSize::scaled(Qt::KeepAspectRatio)`. Each is checked against Qt 6 by the
//! golden file in `tests/golden/`.

use serde_json::Value;

/// `QJsonDocument(value).toJson(QJsonDocument::Compact)`.
///
/// Differs from `serde_json::to_string` in two ways that reach a template:
/// object keys are ordered by UTF-16 code unit, and numbers are written the way
/// Qt writes them (`1e-05`, `1e+21`, integral doubles as integers).
pub fn json_compact(value: &Value) -> String {
    let mut out = String::new();
    write_value(value, &mut out);
    out
}

fn write_value(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(number) => out.push_str(&json_number(number)),
        Value::String(text) => write_string(text, out),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by(|a, b| qtcompat::compare_utf16(a.0, b.0));
            out.push('{');
            for (i, (key, item)) in entries.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_string(key, out);
                out.push(':');
                write_value(item, out);
            }
            out.push('}');
        }
    }
}

/// A JSON string literal as Qt writes it: quotes, backslashes and control
/// characters escaped, everything else - `/`, DEL, non-ASCII - as it is.
pub fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    write_string(text, &mut out);
    out
}

fn write_string(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn json_number(number: &serde_json::Number) -> String {
    if let Some(integer) = number.as_i64() {
        return integer.to_string();
    }
    let value = number.as_f64().unwrap_or(0.0);
    json_double(value)
}

/// A double as Qt's JSON writer prints it. One that is a whole number in the
/// range of a 64-bit integer is stored as that integer; anything else is
/// written with the fewest digits that read back the same, in whichever of
/// decimal and exponent form is shorter (decimal on a tie).
pub fn json_double(value: f64) -> String {
    if !value.is_finite() {
        return "null".to_string();
    }
    if value.fract() == 0.0
        && (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&value)
    {
        return (value as i64).to_string();
    }

    let scientific = format!("{:e}", value.abs());
    let (mantissa, exponent) = scientific
        .split_once('e')
        .expect("Rust always writes an exponent");
    let exponent: i32 = exponent.parse().expect("the exponent is a number");
    let digits: String = mantissa.chars().filter(|c| c.is_ascii_digit()).collect();
    let count = digits.len() as i32;
    let decpt = exponent + 1;
    let sign = if value < 0.0 { "-" } else { "" };

    let exponent_digits = if exponent.abs() >= 100 { 3 } else { 2 };
    let exponent_length = count + i32::from(count > 1) + 2 + exponent_digits;
    let decimal_length = if decpt <= 0 {
        count + 2 - decpt
    } else if decpt >= count {
        decpt
    } else {
        count + 1
    };

    if decimal_length <= exponent_length {
        if decpt <= 0 {
            format!("{sign}0.{}{digits}", "0".repeat((-decpt) as usize))
        } else if decpt >= count {
            format!("{sign}{digits}{}", "0".repeat((decpt - count) as usize))
        } else {
            format!(
                "{sign}{}.{}",
                &digits[..decpt as usize],
                &digits[decpt as usize..]
            )
        }
    } else {
        let point = if count > 1 { "." } else { "" };
        let exponent_sign = if exponent < 0 { '-' } else { '+' };
        format!(
            "{sign}{}{point}{}e{exponent_sign}{:02}",
            &digits[..1],
            &digits[1..],
            exponent.abs()
        )
    }
}

/// `QString::number(value, 'f', decimals)` and `arg(value, 0, 'f', decimals)`.
///
/// `qtcompat::fmt_f` formats with Rust's `{:.N}`, which rounds a value lying
/// exactly half way to the even digit; Qt rounds it away from zero. 50.625 is
/// `50.63` in Qt and `50.62` in Rust. Found by this crate's oracle; this
/// version belongs in `qtcompat` and is here until its owner moves it.
pub fn fmt_f(value: f64, decimals: usize) -> String {
    if !value.is_finite() {
        return qtcompat::fmt_f(value, decimals);
    }
    // Rust prints a double's exact decimal expansion when asked for enough
    // digits, which is what shows whether the value is an exact tie.
    let exact = format!("{:.*}", decimals + 400, value.abs());
    let cut = exact.len() - 400;
    let (kept, tail) = exact.split_at(cut);
    let tie = tail.starts_with('5') && tail[1..].bytes().all(|b| b == b'0');
    if !tie {
        return format!("{:.*}", decimals, value);
    }

    // Half way: up, in magnitude.
    let mut digits: Vec<u8> = kept.bytes().collect();
    let mut at = digits.len();
    let mut carry = true;
    while carry && at > 0 {
        at -= 1;
        match digits[at] {
            b'.' => {}
            b'9' => digits[at] = b'0',
            digit => {
                digits[at] = digit + 1;
                carry = false;
            }
        }
    }
    let mut text = String::from_utf8(digits).expect("digits and a point");
    if carry {
        text.insert(0, '1');
    }
    let text = text.strip_suffix('.').unwrap_or(&text).to_string();
    if value < 0.0 {
        format!("-{text}")
    } else {
        text
    }
}

/// `QUrl::toPercentEncoding(text)` with no exclusions: everything but ASCII
/// letters, digits and `-._~` as `%XX` of its UTF-8, in upper case.
pub fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// `QSize(width, height).scaled(to_width, to_height, Qt::KeepAspectRatio)`,
/// with Qt's integer arithmetic.
pub fn scaled_keep_aspect(width: i32, height: i32, to_width: i32, to_height: i32) -> (i32, i32) {
    if width == 0 || height == 0 {
        return (to_width, to_height);
    }
    let rw = to_height as i64 * width as i64 / height as i64;
    if rw <= to_width as i64 {
        (rw as i32, to_height)
    } else {
        (
            to_width,
            (to_width as i64 * height as i64 / width as i64) as i32,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_as_qt_writes_them() {
        // Each pair was printed by Qt 6.4 (QJsonDocument::fromJson, then toJson).
        let cases = [
            ("9223372036854775808", "9223372036854776000"),
            ("1e19", "1e+19"),
            ("1.5e20", "1.5e+20"),
            ("1e21", "1e+21"),
            ("0.1", "0.1"),
            ("0.0001", "1e-04"),
            ("0.00001", "1e-05"),
            ("0.00012345", "0.00012345"),
            ("1.5e-5", "1.5e-05"),
            ("123456.789", "123456.789"),
            ("1e-7", "1e-07"),
            ("-1.5", "-1.5"),
            ("2.5e10", "25000000000"),
            ("1.7976931348623157e308", "1.7976931348623157e+308"),
            ("5e-324", "5e-324"),
            ("100000000000000000000000", "1e+23"),
            ("0.30000000000000004", "0.30000000000000004"),
            ("-1e-10", "-1e-10"),
            ("12345678901234567890123", "1.2345678901234568e+22"),
            ("12345678901234567890", "12345678901234567000"),
            ("4.35", "4.35"),
            ("1E5", "100000"),
            ("-0", "0"),
            ("-0.0", "0"),
            ("1.0e0", "1"),
            ("123456789.125", "123456789.125"),
            ("0.000123456789012345678", "0.00012345678901234567"),
            ("9223372036854775807", "9223372036854775807"),
        ];
        for (input, expected) in cases {
            let value: Value = serde_json::from_str(&format!("[{input}]")).unwrap();
            assert_eq!(json_compact(&value), format!("[{expected}]"), "{input}");
        }
    }

    #[test]
    fn keys_are_ordered_by_utf16_code_unit() {
        let value: Value = serde_json::from_str(
            "{\"b\":1,\"aa\":2,\"B\":4,\"\u{e9}\":5,\"\":6,\"Z\":7,\"a\":8,\"\u{1f600}\":9,\"\u{ffff}\":10,\"zz\":11,\"z\":12,\"ab\":13,\"abc\":14}",
        )
        .unwrap();
        assert_eq!(
            json_compact(&value),
            "{\"\":6,\"B\":4,\"Z\":7,\"a\":8,\"aa\":2,\"ab\":13,\"abc\":14,\"b\":1,\"z\":12,\"zz\":11,\"\u{e9}\":5,\"\u{1f600}\":9,\"\u{ffff}\":10}"
        );
    }

    #[test]
    fn a_value_exactly_half_way_rounds_away_from_zero() {
        // Each printed by Qt 6.4.
        assert_eq!(fmt_f(50.625, 2), "50.63");
        assert_eq!(fmt_f(0.390625, 5), "0.39063");
        assert_eq!(fmt_f(3.25, 1), "3.3");
        assert_eq!(fmt_f(-100.25, 1), "-100.3");
        assert_eq!(fmt_f(-23.05, 1), "-23.1");
        assert_eq!(fmt_f(-23.04, 1), "-23.0");
        assert_eq!(fmt_f(9.5, 0), "10");
        assert_eq!(fmt_f(0.5, 0), "1");
        assert_eq!(fmt_f(65.0, 2), "65.00");
    }

    #[test]
    fn sizes_scale_as_qsize_does() {
        assert_eq!(scaled_keep_aspect(1920, 1080, 384, 216), (384, 216));
        assert_eq!(scaled_keep_aspect(1080, 1920, 384, 216), (121, 216));
        assert_eq!(scaled_keep_aspect(0, 0, 384, 216), (384, 216));
    }
}
