//! Colours as the client stores them.
//!
//! Settings stores a picked colour as `QColor::name(QColor::HexArgb)`
//! (`#AARRGGBB`) and reads it back with `QColor(QString)`. The built-in palettes
//! in `Global.h` and the stylesheets are CSS `rgba(r, g, b, a)` with alpha 0-255.
//! [`parse`] accepts both, so either can come out of the database.

use eframe::egui::Color32;

/// An unpremultiplied colour, as Qt keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

    pub const fn opaque(r: u8, g: u8, b: u8) -> Self {
        Self::new(r, g, b, 255)
    }

    pub fn to_color32(self) -> Color32 {
        Color32::from_rgba_unmultiplied(self.r, self.g, self.b, self.a)
    }

    /// `QColor::name(QColor::HexArgb)`: lower-case `#aarrggbb`.
    pub fn name_hex_argb(self) -> String {
        format!("#{:02x}{:02x}{:02x}{:02x}", self.a, self.r, self.g, self.b)
    }
}

/// Reads a stored colour. `None` is Qt's invalid colour: the caller falls back
/// to its default, as the C++ does with `if (!color.isValid() || val.isEmpty())`.
pub fn parse(text: &str) -> Option<Rgba> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(hex) = text.strip_prefix('#') {
        return parse_hex(hex);
    }
    let lower = text.to_ascii_lowercase();
    if let Some(args) = lower
        .strip_prefix("rgba(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let parts = parse_ints(args)?;
        if let [r, g, b, a] = parts[..] {
            return Some(Rgba::new(r, g, b, a));
        }
        return None;
    }
    if let Some(args) = lower.strip_prefix("rgb(").and_then(|s| s.strip_suffix(')')) {
        let parts = parse_ints(args)?;
        if let [r, g, b] = parts[..] {
            return Some(Rgba::opaque(r, g, b));
        }
        return None;
    }
    named(&lower)
}

fn parse_ints(args: &str) -> Option<Vec<u8>> {
    args.split(',')
        .map(|p| p.trim().parse::<u8>().ok())
        .collect()
}

fn hex_digit(c: u8) -> Option<u32> {
    (c as char).to_digit(16)
}

fn parse_hex(hex: &str) -> Option<Rgba> {
    let bytes = hex.as_bytes();
    if bytes.iter().any(|&c| hex_digit(c).is_none()) {
        return None;
    }
    let field = |start: usize, len: usize| -> u32 {
        bytes[start..start + len]
            .iter()
            .fold(0, |acc, &c| acc * 16 + hex_digit(c).unwrap_or(0))
    };
    // QColor::setNamedColor: #RGB, #RRGGBB, #AARRGGBB, #RRRGGGBBB, #RRRRGGGGBBBB.
    match bytes.len() {
        3 => Some(Rgba::opaque(
            (field(0, 1) * 17) as u8,
            (field(1, 1) * 17) as u8,
            (field(2, 1) * 17) as u8,
        )),
        6 => Some(Rgba::opaque(
            field(0, 2) as u8,
            field(2, 2) as u8,
            field(4, 2) as u8,
        )),
        8 => Some(Rgba::new(
            field(2, 2) as u8,
            field(4, 2) as u8,
            field(6, 2) as u8,
            field(0, 2) as u8,
        )),
        9 => Some(Rgba::opaque(
            (field(0, 3) >> 4) as u8,
            (field(3, 3) >> 4) as u8,
            (field(6, 3) >> 4) as u8,
        )),
        12 => Some(Rgba::opaque(
            (field(0, 4) >> 8) as u8,
            (field(4, 4) >> 8) as u8,
            (field(8, 4) >> 8) as u8,
        )),
        _ => None,
    }
}

/// The SVG colour names the client's own defaults and stylesheets use.
fn named(name: &str) -> Option<Rgba> {
    Some(match name {
        "transparent" => Rgba::new(0, 0, 0, 0),
        "black" => Rgba::opaque(0, 0, 0),
        "white" => Rgba::opaque(255, 255, 255),
        "red" => Rgba::opaque(255, 0, 0),
        "green" => Rgba::opaque(0, 128, 0),
        "lime" => Rgba::opaque(0, 255, 0),
        "blue" => Rgba::opaque(0, 0, 255),
        "yellow" => Rgba::opaque(255, 255, 0),
        "orange" => Rgba::opaque(255, 165, 0),
        "gray" | "grey" => Rgba::opaque(128, 128, 128),
        "darkgray" | "darkgrey" => Rgba::opaque(169, 169, 169),
        "lightgray" | "lightgrey" => Rgba::opaque(211, 211, 211),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_hex_argb_round_trips() {
        let c = Rgba::new(230, 200, 40, 220);
        assert_eq!(c.name_hex_argb(), "#dce6c828");
        assert_eq!(parse("#dce6c828"), Some(c));
    }

    #[test]
    fn css_rgba_from_global_h_parses() {
        assert_eq!(
            parse("rgba(70, 115, 195, 255)"),
            Some(Rgba::new(70, 115, 195, 255))
        );
        assert_eq!(parse("rgb(1,2,3)"), Some(Rgba::opaque(1, 2, 3)));
    }

    #[test]
    fn short_and_long_hex_forms() {
        assert_eq!(parse("#fff"), Some(Rgba::opaque(255, 255, 255)));
        assert_eq!(parse("#102030"), Some(Rgba::opaque(16, 32, 48)));
        assert_eq!(parse("#fff000000"), Some(Rgba::opaque(255, 0, 0)));
    }

    #[test]
    fn invalid_colours_are_none() {
        assert_eq!(parse(""), None);
        assert_eq!(parse("#12"), None);
        assert_eq!(parse("#zzzzzz"), None);
        assert_eq!(parse("rgba(1,2,3)"), None);
        assert_eq!(parse("not a colour"), None);
    }

    #[test]
    fn transparent_is_valid() {
        assert_eq!(parse("Transparent"), Some(Rgba::new(0, 0, 0, 0)));
    }
}
