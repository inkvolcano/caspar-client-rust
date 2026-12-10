//! Qt's number formatting with ties rounded away from zero. To be replaced by
//! `qtcompat::fmt_f` / `fmt_g` once their tie rounding is fixed there.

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
/// double-to-string conversion does on an exact tie (Rust's `format!` rounds
/// a tie to even: `-70.25` to one decimal is `-70.2` there and `-70.3` in Qt).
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

/// `QString::number(d, 'f', decimals)` and `arg(d, 0, 'f', decimals)`: fixed
/// notation, an exact tie rounded away from zero, a negative number keeping
/// its sign even when it rounds to zero (`-0.04` is `-0.0`), negative zero
/// written without one.
pub(crate) fn fmt_f(d: f64, decimals: usize) -> String {
    if !d.is_finite() {
        return qtcompat::fmt_g(d);
    }
    let sign = if d < 0.0 { "-" } else { "" };
    let (digits, point) = if d == 0.0 {
        (Vec::new(), 0)
    } else {
        let (digits, point) = exact_decimal(d);
        round_digits(&digits, point, point + decimals as i32)
    };
    // Lay the digits out around the point, padding with zeros either side.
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

/// `QString::number(d, 'g', precision)` and `arg(d)` (precision 6): `%g`
/// with an exact tie rounded away from zero, and negative zero as `0`.
pub(crate) fn fmt_g_precision(d: f64, precision: usize) -> String {
    if !d.is_finite() || d == 0.0 {
        return qtcompat::fmt_g(d);
    }
    let precision = precision.max(1) as i32;
    let (digits, point) = exact_decimal(d);
    let (mut digits, point) = round_digits(&digits, point, precision);
    while digits.len() > 1 && digits.last() == Some(&b'0') {
        digits.pop();
    }
    let exponent = point - 1;
    let sign = if d < 0.0 { "-" } else { "" };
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

/// `QString::number(d)` and `QString("%1").arg(d)`.
pub(crate) fn fmt_g(d: f64) -> String {
    fmt_g_precision(d, 6)
}

#[cfg(test)]
mod tests {
    use super::*;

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
