//! Colours for egui. Reading colour text is `qtcompat::color`'s job, with the
//! reader the C++ used for that text:
//!
//! - [`qtcompat::color::from_string`] (`QColor(QString)`) where the C++ makes
//!   a `QColor` from a stored setting (preview border, active indicator,
//!   swatches): `#rgb`, `#rrggbb`, `#aarrggbb`, SVG names, no `rgba()`;
//! - [`qtcompat::color::from_style_sheet`] where the C++ pastes the text
//!   into a style sheet (theme `.qss`, `Global.h` colours, header, clock and
//!   Library section-line settings): `rgba(r, g, b, a)` and the rest of
//!   Qt's CSS colour rules.
//!
//! `None` from either is Qt's invalid colour.

use eframe::egui::Color32;

pub use qtcompat::color::Rgba;

/// A Qt colour as egui draws it.
pub trait ToColor32 {
    /// The colour for egui (unpremultiplied in, premultiplied out).
    fn to_color32(self) -> Color32;
}

impl ToColor32 for Rgba {
    fn to_color32(self) -> Color32 {
        Color32::from_rgba_unmultiplied(self.r, self.g, self.b, self.a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qtcompat::color::{from_string, from_style_sheet};

    #[test]
    fn settings_hex_argb_round_trips() {
        let c = Rgba::new(230, 200, 40, 220);
        assert_eq!(c.name_hex_argb(), "#dce6c828");
        assert_eq!(from_string("#dce6c828"), Some(c));
        assert_eq!(from_style_sheet("#dce6c828"), Some(c));
    }

    // difference: ui/colour-settings-read-original-reader
    #[test]
    fn css_rgba_from_global_h_reads_in_style_sheets_only() {
        assert_eq!(
            from_style_sheet("rgba(70, 115, 195, 255)"),
            Some(Rgba::new(70, 115, 195, 255))
        );
        assert_eq!(from_style_sheet("rgb(1,2,3)"), Some(Rgba::opaque(1, 2, 3)));
        // QColor(QString) knows no rgba().
        assert_eq!(from_string("rgba(70, 115, 195, 255)"), None);
        // Qt's style sheets want four numbers for rgba().
        assert_eq!(from_style_sheet("rgba(1,2,3)"), None);
    }

    #[test]
    fn egui_colour_is_premultiplied() {
        assert_eq!(
            Rgba::new(255, 0, 0, 128).to_color32(),
            Color32::from_rgba_unmultiplied(255, 0, 0, 128)
        );
    }
}
