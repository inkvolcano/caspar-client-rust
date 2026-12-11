//! `QColor` as the client uses it: reading a colour from text, `name()`,
//! HSL conversion with Qt's own arithmetic, and `qRound`.
//!
//! `QColor` keeps 16 bits per component; `red()` and friends read them back as
//! 8 bits with `qt_div_257`. Where a colour is made at 16 bits (`fromHslF`, a
//! 9- or 12-digit hex string) the 8-bit value only matches Qt's if the same
//! rounding is done, so it is.

use crate::qchar_tables::COLOR_NAMES;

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
pub fn q_round_f32(d: f32) -> i32 {
    if d >= 0.0 {
        (d + 0.5f32) as i32
    } else {
        (d - 0.5f32) as i32
    }
}

mod css;
pub use css::from_style_sheet;

/// An 8-bit colour with alpha, unpremultiplied, as `QColor::red()`,
/// `green()`, `blue()` and `alpha()` report it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rgba {
    /// Red, 0 to 255.
    pub r: u8,
    /// Green, 0 to 255.
    pub g: u8,
    /// Blue, 0 to 255.
    pub b: u8,
    /// Alpha, 0 (transparent) to 255 (opaque).
    pub a: u8,
}

impl Rgba {
    /// `Qt::transparent`: black with alpha 0.
    pub const TRANSPARENT: Rgba = Rgba::new(0, 0, 0, 0);

    /// `QColor(r, g, b)`: an opaque colour.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// A colour from its four components.
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// An opaque colour.
    pub const fn opaque(r: u8, g: u8, b: u8) -> Self {
        Self::new(r, g, b, 255)
    }

    /// From `QColor::rgba()`'s `0xAARRGGBB`.
    pub const fn from_argb32(argb: u32) -> Self {
        Self::new(
            (argb >> 16) as u8,
            (argb >> 8) as u8,
            argb as u8,
            (argb >> 24) as u8,
        )
    }

    /// `QColor::rgba()`: `0xAARRGGBB`.
    pub const fn to_argb32(self) -> u32 {
        (self.a as u32) << 24 | (self.r as u32) << 16 | (self.g as u32) << 8 | self.b as u32
    }

    /// `QColor::name()` (`QColor::HexRgb`): lower-case `#rrggbb`, alpha left out.
    pub fn name(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// `QColor::name(QColor::HexArgb)`: lower-case `#aarrggbb`.
    pub fn name_hex_argb(&self) -> String {
        format!("#{:02x}{:02x}{:02x}{:02x}", self.a, self.r, self.g, self.b)
    }
}

/// `QRgba64::div_257` (what `QColor::red()` and friends use): a 16-bit
/// component to 8 bits, rounded, as `div_257_floor(x + 128)`. The often-seen
/// `(x - (x >> 8) + 0x80) >> 8` is one higher for some values (32767 gives
/// 128 there, 127 in Qt), which the oracle caught on `fromHslF` colours.
pub fn div_257(x: u32) -> u8 {
    let x = x + 128;
    ((x - (x >> 8)) >> 8) as u8
}

fn hex(digits: &[u8]) -> Option<u32> {
    digits.iter().try_fold(0u32, |acc, &c| {
        (c as char).to_digit(16).map(|d| acc * 16 + d)
    })
}

/// `QColor(QString)` / `QColor::fromString`: `#rgb`, `#rrggbb`, `#aarrggbb`,
/// `#rrrgggbbb`, `#rrrrggggbbbb`, or one of the SVG colour names (any case,
/// spaces and tabs ignored) or `transparent`. `None` is Qt's invalid colour. Nothing
/// else is accepted: no `rgb()`, and no surrounding whitespace.
pub fn from_string(text: &str) -> Option<Rgba> {
    if let Some(digits) = text.strip_prefix('#') {
        let d = digits.as_bytes();
        let (r, g, b, a) = match d.len() {
            3 => (
                hex(&d[0..1])? * 0x1111,
                hex(&d[1..2])? * 0x1111,
                hex(&d[2..3])? * 0x1111,
                0xFFFF,
            ),
            6 => (
                hex(&d[0..2])? * 0x101,
                hex(&d[2..4])? * 0x101,
                hex(&d[4..6])? * 0x101,
                0xFFFF,
            ),
            8 => (
                hex(&d[2..4])? * 0x101,
                hex(&d[4..6])? * 0x101,
                hex(&d[6..8])? * 0x101,
                hex(&d[0..2])? * 0x101,
            ),
            9 => {
                let widen = |x: u32| (x << 4) | (x >> 8);
                (
                    widen(hex(&d[0..3])?),
                    widen(hex(&d[3..6])?),
                    widen(hex(&d[6..9])?),
                    0xFFFF,
                )
            }
            12 => (hex(&d[0..4])?, hex(&d[4..8])?, hex(&d[8..12])?, 0xFFFF),
            _ => return None,
        };
        return Some(Rgba::new(div_257(r), div_257(g), div_257(b), div_257(a)));
    }
    let name: String = text
        .chars()
        .filter(|&c| c != ' ' && c != '\t')
        .map(|c| c.to_ascii_lowercase())
        .collect();
    COLOR_NAMES
        .binary_search_by(|&(entry, _)| entry.cmp(name.as_str()))
        .ok()
        .map(|index| Rgba::from_argb32(COLOR_NAMES[index].1))
}

/// `QColor::fromHslF(h, s, l).toRgb()`, with Qt 6's single-precision maths and
/// 16-bit components, read back the way `red()`, `green()` and `blue()` read
/// it. `h` is in turns (0 to 1, or -1 for achromatic). Out of range, Qt warns
/// and returns an invalid colour, which reads as opaque black.
pub fn from_hsl_f(h: f64, s: f64, l: f64) -> Rgba {
    // Qt's parameters are float.
    let (h, s, l) = (h as f32, s as f32, l as f32);
    if !(0.0..1.0).contains(&h) && h != -1.0
        || !(0.0..=1.0).contains(&s)
        || !(0.0..=1.0).contains(&l)
    {
        return Rgba::new(0, 0, 0, 255);
    }

    let hue: u32 = if h == -1.0 {
        u16::MAX as u32
    } else {
        q_round_f32(h * 36000.0) as u32
    };
    let saturation = q_round_f32(s * u16::MAX as f32) as u32;
    let lightness = q_round_f32(l * u16::MAX as f32) as u32;

    let rgb = hsl16_to_rgb16(hue, saturation, lightness);
    Rgba::new(div_257(rgb[0]), div_257(rgb[1]), div_257(rgb[2]), 255)
}

/// `QColor::toRgb()` of an HSL colour from its 16-bit components (hue in
/// hundredths of a degree, `u16::MAX` for achromatic).
pub(crate) fn hsl16_to_rgb16(hue: u32, saturation: u32, lightness: u32) -> [u32; 3] {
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

    rgb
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
    fn hsl_primaries() {
        assert_eq!(from_hsl_f(0.0, 1.0, 0.5).name(), "#ff0000");
        assert_eq!(from_hsl_f(1.0 / 3.0, 1.0, 0.5).name(), "#00ff00");
        assert_eq!(from_hsl_f(0.0, 0.0, 1.0).name(), "#ffffff");
        assert_eq!(from_hsl_f(0.5, 1.0, 0.0).name(), "#000000");
    }

    #[test]
    fn strings() {
        assert_eq!(from_string("#80ff0000"), Some(Rgba::new(255, 0, 0, 0x80)));
        assert_eq!(from_string("#fff"), Some(Rgba::opaque(255, 255, 255)));
        assert_eq!(from_string("#fff000000"), Some(Rgba::opaque(255, 0, 0)));
        assert_eq!(from_string("Dark Blue"), Some(Rgba::opaque(0, 0, 139)));
        assert_eq!(from_string("Transparent"), Some(Rgba::TRANSPARENT));
        assert_eq!(from_string("not a colour"), None);
        assert_eq!(from_string("#12"), None);
        assert_eq!(Rgba::new(230, 200, 40, 220).name_hex_argb(), "#dce6c828");
    }
}
