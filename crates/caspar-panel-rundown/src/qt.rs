//! Qt behaviour the rundown view reproduces. `QColor`, `qRound` and the
//! colour arithmetic come from `qtcompat`; what is left here is the rundown's
//! own reading of style-sheet colours, and a Qt-style `fmt_f` until
//! `qtcompat::fmt_f` rounds ties as Qt does.

pub use qtcompat::color::{from_hsl_f, q_round, q_round64, Rgba};

/// The colour as egui paints it.
pub fn to_egui(c: Rgba) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

/// `QString::arg(double, 0, 'f', decimals)` as Qt writes it: the exact value
/// rounded half away from zero. `qtcompat::fmt_f` uses Rust's formatting,
/// which rounds a tie to even, so 0.25 at one decimal is "0.2" there and
/// "0.3" in Qt (the oracle caught it). Belongs in `qtcompat`.
pub fn fmt_f(value: f64, decimals: usize) -> String {
    if !value.is_finite() {
        return qtcompat::fmt_f(value, decimals);
    }
    // Enough digits to see past any tie a double can hold at these widths.
    let exact = format!("{:.*}", decimals + 40, value.abs());
    let (whole, fraction) = exact.split_once('.').unwrap_or((&exact, ""));
    let mut digits: Vec<u8> = whole
        .bytes()
        .chain(fraction.bytes().take(decimals))
        .map(|b| b - b'0')
        .collect();
    if fraction
        .as_bytes()
        .get(decimals)
        .is_some_and(|d| *d >= b'5')
    {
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
    let mut text: String = digits[..split].iter().map(|d| (b'0' + d) as char).collect();
    if decimals > 0 {
        text.push('.');
        text.extend(digits[split..].iter().map(|d| (b'0' + d) as char));
    }
    if value.is_sign_negative() && text.bytes().any(|b| b.is_ascii_digit() && b != b'0') {
        text.insert(0, '-');
    }
    text
}

/// What `QColor(QString)` makes of a colour typed into Settings, surrounding
/// whitespace ignored. `None` where Qt's colour would be invalid.
pub fn parse_qcolor(text: &str) -> Option<Rgba> {
    qtcompat::color::from_string(text.trim())
}

/// A colour as the original writes it into a row's style sheet:
/// `rgba(r, g, b, a)` with alpha 0 to 255, `rgb(r, g, b)`, `Transparent`, or
/// anything `QColor` reads. A colour Qt's style sheet parser would refuse
/// leaves the row unpainted, which is transparent.
pub fn parse_style_color(text: &str) -> Rgba {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    let inner = lower
        .strip_prefix("rgba(")
        .or_else(|| lower.strip_prefix("rgb("))
        .and_then(|rest| rest.strip_suffix(')'));
    if let Some(inner) = inner {
        let parts: Vec<i64> = inner
            .split(',')
            .filter_map(|p| p.trim().parse::<i64>().ok())
            .collect();
        let clamp = |v: i64| v.clamp(0, 255) as u8;
        return match parts.as_slice() {
            [r, g, b] => Rgba::new(clamp(*r), clamp(*g), clamp(*b), 255),
            [r, g, b, a] => Rgba::new(clamp(*r), clamp(*g), clamp(*b), clamp(*a)),
            _ => Rgba::TRANSPARENT,
        };
    }
    parse_qcolor(t).unwrap_or(Rgba::TRANSPARENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_rounds_ties_away_from_zero() {
        assert_eq!(fmt_f(0.25, 1), "0.3");
        assert_eq!(fmt_f(0.24, 1), "0.2");
        assert_eq!(fmt_f(0.95, 1), "0.9", "0.95 is a hair under in binary");
        assert_eq!(fmt_f(9.96, 1), "10.0");
        assert_eq!(fmt_f(-0.25, 1), "-0.3");
        assert_eq!(fmt_f(2.0, 0), "2");
    }

    #[test]
    fn style_colors() {
        assert_eq!(
            parse_style_color("rgba(70, 150, 210, 112)"),
            Rgba::new(70, 150, 210, 112)
        );
        assert_eq!(parse_style_color("Transparent"), Rgba::TRANSPARENT);
        assert_eq!(
            parse_style_color("#444444"),
            Rgba::new(0x44, 0x44, 0x44, 255)
        );
        assert_eq!(parse_qcolor("#80ff0000"), Some(Rgba::new(255, 0, 0, 0x80)));
        assert_eq!(parse_qcolor("not a colour"), None);
    }
}
