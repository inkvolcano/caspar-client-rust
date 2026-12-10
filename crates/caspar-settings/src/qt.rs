//! Qt formatting this crate needs that `qtcompat` does not have yet. Candidates
//! to move into `qtcompat` (owned by the main thread); checked by the oracle
//! through the `types` scenario, and the values in the test below by a Qt 6.4
//! `QVariant(double).toString()` run.

/// `QString::number(d, 'g', QLocale::FloatingPointShortest)`, which is what
/// `QVariant(double).toString()` gives in Qt 6: the shortest digits that read
/// back to the same double, in whichever of decimal or exponent form is shorter
/// (exponent at least two digits, `-0` written as `0`).
pub fn number_shortest(d: f64) -> String {
    if d.is_nan() {
        return "nan".into();
    }
    if d.is_infinite() {
        return if d < 0.0 { "-inf" } else { "inf" }.into();
    }
    if d == 0.0 {
        return "0".into();
    }
    // Rust's `{:e}` gives the shortest round-trip digits, as Qt's
    // double-conversion does.
    let sci = format!("{:e}", d.abs());
    let (mantissa, exp) = sci.split_once('e').expect("{:e} has an exponent");
    let exp: i32 = exp.parse().expect("exponent is a number");
    let digits: String = mantissa.chars().filter(|c| c.is_ascii_digit()).collect();
    let digit_count = digits.len() as i32;
    let decpt = exp + 1;

    // QLocaleData::doubleToString, DFSignificantDigits with FloatingPointShortest
    // and ZeroPadExponent (minExponentDigits 2), no grouping.
    let mut bias = 2 + 2;
    if digit_count <= decpt && digit_count > 1 {
        bias += 1;
    } else if digit_count == 1 && decpt <= 0 {
        bias -= 1;
    }
    let use_decimal = if decpt <= 0 {
        1 - decpt <= bias
    } else if decpt <= digit_count {
        0 <= bias
    } else {
        decpt <= digit_count + bias
    };

    let body = if use_decimal {
        if decpt <= 0 {
            format!("0.{}{}", "0".repeat((-decpt) as usize), digits)
        } else if decpt >= digit_count {
            format!("{}{}", digits, "0".repeat((decpt - digit_count) as usize))
        } else {
            format!(
                "{}.{}",
                &digits[..decpt as usize],
                &digits[decpt as usize..]
            )
        }
    } else {
        let mut m = digits[..1].to_string();
        if digit_count > 1 {
            m.push('.');
            m.push_str(&digits[1..]);
        }
        let e = decpt - 1;
        format!("{m}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs())
    };
    if d < 0.0 {
        format!("-{body}")
    } else {
        body
    }
}

#[cfg(test)]
mod tests {
    use super::number_shortest;

    #[test]
    fn shortest_forms() {
        for (d, s) in [
            (100.0, "100"),
            (1e5, "1e+05"),
            (12345.0, "12345"),
            (123000.0, "123000"),
            (1230000.0, "1230000"),
            (12300000.0, "12300000"),
            (1e100, "1e+100"),
            (1.5e-7, "1.5e-07"),
            (5e-324, "5e-324"),
            (f64::MAX, "1.7976931348623157e+308"),
            (0.001, "0.001"),
            (0.0001, "1e-04"),
            (0.00012, "0.00012"),
            (-2.5, "-2.5"),
        ] {
            assert_eq!(number_shortest(d), s, "{d}");
        }
    }
}
