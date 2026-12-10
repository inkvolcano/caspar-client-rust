//! Qt string behaviour this crate needs that `qtcompat` does not have yet.
//! To move into `qtcompat` at merge (the same fix lives in caspar-common's
//! `qt_extra.rs` and in caspar-panel-status / caspar-panel-rundown `qt.rs`).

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
    use super::fmt_f;

    #[test]
    fn ties_round_away_from_zero_like_qt() {
        assert_eq!(fmt_f(1.25, 1), "1.3");
        assert_eq!(fmt_f(1.35, 1), "1.4"); // 1.350000000000000088...
        assert_eq!(fmt_f(1.15, 1), "1.1"); // 1.149999999999999911...
        assert_eq!(fmt_f(9.95, 1), "9.9");
        assert_eq!(fmt_f(9.96, 1), "10.0");
        assert_eq!(fmt_f(0.0, 1), "0.0");
    }
}
