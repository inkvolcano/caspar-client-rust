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
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
    /// Alpha.
    pub a: u8,
}

impl Rgba {
    /// A colour from its four channels.
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// An opaque colour.
    pub const fn opaque(r: u8, g: u8, b: u8) -> Self {
        Self::new(r, g, b, 255)
    }

    /// The colour for egui.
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
    if text.starts_with('#') {
        return from_qcolor_string(text);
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
    from_qcolor_string(text)
}

/// `QColor(QString)`: hex forms and every SVG colour name, from `qtcompat`.
fn from_qcolor_string(text: &str) -> Option<Rgba> {
    qtcompat::color::from_string(text).map(|c| Rgba::new(c.r, c.g, c.b, c.a))
}

fn parse_ints(args: &str) -> Option<Vec<u8>> {
    args.split(',')
        .map(|p| p.trim().parse::<u8>().ok())
        .collect()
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
