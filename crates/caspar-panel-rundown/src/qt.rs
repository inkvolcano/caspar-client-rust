//! Qt behaviour the rundown view reproduces: `QColor`'s HSL arithmetic and
//! `name()`, `qRound`, and the colour strings the original writes into style
//! sheets.
//!
//! These belong in `qtcompat` and live here until the main thread moves them
//! (PORTING.md, "Shared code goes through its owner"). They are checked against
//! Qt itself by `oracle/rundown_view`.

/// `qRound(double)` as Qt 6.4 builds it on x86-64 and ARM64: half away from
/// zero (`d + copysign(0.5, d)`, truncated).
pub fn q_round(d: f64) -> i32 {
    if d >= 0.0 {
        (d + 0.5) as i32
    } else {
        (d - 0.5) as i32
    }
}

/// `qRound64(double)`.
pub fn q_round64(d: f64) -> i64 {
    if d >= 0.0 {
        (d + 0.5) as i64
    } else {
        (d - 0.5) as i64
    }
}

/// `qRound(float)`, the single-precision overload `QColor` uses.
fn q_round_f32(d: f32) -> i32 {
    if d >= 0.0 {
        (d + 0.5f32) as i32
    } else {
        (d - 0.5f32) as i32
    }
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

/// An 8-bit colour with alpha, as `QColor::red()` and friends report it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const TRANSPARENT: Rgba = Rgba::new(0, 0, 0, 0);

    /// `QColor::name()`: `#rrggbb`, alpha left out.
    pub fn name(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    pub fn to_egui(self) -> egui::Color32 {
        egui::Color32::from_rgba_unmultiplied(self.r, self.g, self.b, self.a)
    }
}

/// `qt_div_257`: a 16-bit colour component to 8 bits, rounded.
fn div_257(x: u32) -> u8 {
    ((x - (x >> 8) + 0x80) >> 8) as u8
}

/// `QColor::fromHslF(h, s, l).toRgb()`, with Qt 6's single-precision maths and
/// 16-bit components, then read back the way `red()`, `green()` and `blue()`
/// read it. `h` is in turns (0 to 1), as the original passes `hue / 360.0`.
///
/// Every channel badge colour is this: a hex string in a style sheet in the
/// original, so a channel's colour only matches if this rounds as Qt does.
pub fn from_hsl_f(h: f64, s: f64, l: f64) -> Rgba {
    // The original passes doubles to a float parameter.
    let (h, s, l) = (h as f32, s as f32, l as f32);
    if !(0.0..1.0).contains(&h) && h != -1.0
        || !(0.0..=1.0).contains(&s)
        || !(0.0..=1.0).contains(&l)
    {
        // Qt warns and returns an invalid colour, which reads as black.
        return Rgba::new(0, 0, 0, 255);
    }

    let hue: u32 = if h == -1.0 {
        u16::MAX as u32
    } else {
        q_round_f32(h * 36000.0) as u32
    };
    let saturation = q_round_f32(s * u16::MAX as f32) as u32;
    let lightness = q_round_f32(l * u16::MAX as f32) as u32;

    let mut rgb = [0u32; 3];
    if saturation == 0 || hue == u16::MAX as u32 {
        rgb = [lightness; 3];
    } else if lightness == 0 {
        rgb = [0; 3];
    } else {
        let h = if hue == 36000 {
            0.0f32
        } else {
            hue as f32 / 36000.0f32
        };
        let s = saturation as f32 / u16::MAX as f32;
        let l = lightness as f32 / u16::MAX as f32;

        let temp2 = if l < 0.5f32 {
            l * (1.0f32 + s)
        } else {
            l + s - (l * s)
        };
        let temp1 = (2.0f32 * l) - temp2;
        let mut temp3 = [h + (1.0f32 / 3.0f32), h, h - (1.0f32 / 3.0f32)];

        for i in 0..3 {
            if temp3[i] < 0.0f32 {
                temp3[i] += 1.0f32;
            } else if temp3[i] > 1.0f32 {
                temp3[i] -= 1.0f32;
            }

            let sixtemp3 = temp3[i] * 6.0f32;
            let value = if sixtemp3 < 1.0f32 {
                (temp1 + (temp2 - temp1) * sixtemp3) * u16::MAX as f32
            } else if temp3[i] * 2.0f32 < 1.0f32 {
                temp2 * u16::MAX as f32
            } else if temp3[i] * 3.0f32 < 2.0f32 {
                (temp1 + (temp2 - temp1) * (2.0f32 / 3.0f32 - temp3[i]) * 6.0f32) * u16::MAX as f32
            } else {
                temp1 * u16::MAX as f32
            };
            rgb[i] = q_round_f32(value) as u32;
        }
        for c in rgb.iter_mut() {
            if *c == 1 {
                *c = 0;
            }
        }
    }

    Rgba::new(div_257(rgb[0]), div_257(rgb[1]), div_257(rgb[2]), 255)
}

/// What `QColor(QString)` makes of a colour typed into Settings: `#rgb`,
/// `#rrggbb`, `#aarrggbb`, `transparent` and the few SVG names a person is
/// likely to type. `None` where Qt's colour would be invalid.
pub fn parse_qcolor(text: &str) -> Option<Rgba> {
    let t = text.trim();
    if let Some(hex) = t.strip_prefix('#') {
        let digit = |c: char| c.to_digit(16).map(|d| d as u8);
        let digits: Option<Vec<u8>> = hex.chars().map(digit).collect();
        let d = digits?;
        return match d.len() {
            3 => Some(Rgba::new(d[0] * 17, d[1] * 17, d[2] * 17, 255)),
            6 => Some(Rgba::new(
                d[0] * 16 + d[1],
                d[2] * 16 + d[3],
                d[4] * 16 + d[5],
                255,
            )),
            8 => Some(Rgba::new(
                d[2] * 16 + d[3],
                d[4] * 16 + d[5],
                d[6] * 16 + d[7],
                d[0] * 16 + d[1],
            )),
            _ => None,
        };
    }
    match t.to_ascii_lowercase().as_str() {
        "transparent" => Some(Rgba::TRANSPARENT),
        "black" => Some(Rgba::new(0, 0, 0, 255)),
        "white" => Some(Rgba::new(255, 255, 255, 255)),
        "red" => Some(Rgba::new(255, 0, 0, 255)),
        "green" => Some(Rgba::new(0, 128, 0, 255)),
        "lime" => Some(Rgba::new(0, 255, 0, 255)),
        "blue" => Some(Rgba::new(0, 0, 255, 255)),
        "yellow" => Some(Rgba::new(255, 255, 0, 255)),
        "orange" => Some(Rgba::new(255, 165, 0, 255)),
        "purple" => Some(Rgba::new(128, 0, 128, 255)),
        "gray" | "grey" => Some(Rgba::new(128, 128, 128, 255)),
        "firebrick" => Some(Rgba::new(178, 34, 34, 255)),
        _ => None,
    }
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
    fn rounds_half_away_from_zero() {
        assert_eq!(q_round(2.5), 3);
        assert_eq!(q_round(-2.5), -3);
        assert_eq!(q_round(2.49), 2);
        assert_eq!(q_round64(3599.5), 3600);
    }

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
    fn hsl_primaries() {
        assert_eq!(from_hsl_f(0.0, 1.0, 0.5).name(), "#ff0000");
        assert_eq!(from_hsl_f(1.0 / 3.0, 1.0, 0.5).name(), "#00ff00");
        assert_eq!(from_hsl_f(0.0, 0.0, 1.0).name(), "#ffffff");
        assert_eq!(from_hsl_f(0.5, 1.0, 0.0).name(), "#000000");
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
