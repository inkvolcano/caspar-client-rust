//! The egui panels and dialogs over the logic modules. Each takes the state
//! it draws and the interfaces it acts through; nothing here owns data the
//! logic does not already hold, so the shell (caspar-ui) can wire them into
//! its dock with whatever it has.

pub mod dialogs;
pub mod shotbox;
pub mod simple_icon;
pub mod simple_mode;
pub mod trigger_banks;

use caspar_common::channel_badge;
use caspar_common::global::channel_color;
use egui::{Color32, FontId};

use crate::simple_mode::TextMeasure;

/// `ChannelBadge` / `RundownWidgetHelper::channelColor`: the badge colour
/// of a channel, with the hue, saturation and lightness the settings give
/// (`caspar_common::global::channel_color`), as Qt names it.
pub fn channel_color(channel: i32) -> Color32 {
    hsl(
        channel_color::hue(channel),
        channel_color::saturation(),
        channel_color::lightness(),
    )
}

/// The brighter colour of a lit key's tally.
pub fn active_color(channel: i32) -> Color32 {
    hsl(
        channel_color::hue(channel),
        (channel_color::saturation() + 0.20).min(1.0),
        (channel_color::lightness() + 0.20).min(0.50),
    )
}

/// `QColor::fromHslF(h / 360, s, l)` with Qt's rounding
/// (`caspar_common::channel_badge::hsl_f_name`).
fn hsl(hue_degrees: f64, s: f64, l: f64) -> Color32 {
    let name = channel_badge::hsl_f_name(hue_degrees / 360.0, s, l);
    parse_color(&name).unwrap_or(Color32::BLACK)
}

/// The bold face the shell registers (`OpenSans-Bold`), or the
/// proportional one where it is not (the examples' bare egui).
pub fn bold_family(ctx: &egui::Context) -> egui::FontFamily {
    let bold = egui::FontFamily::Name("OpenSans-Bold".into());
    if ctx.fonts(|f| f.families().contains(&bold)) {
        bold
    } else {
        egui::FontFamily::Proportional
    }
}

/// A styled `QLabel` used as a chip or badge: `background-color`,
/// `border-radius: 3px`, no border, bold text of `font_px` centred. Takes
/// exactly `size`.
pub fn chip(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    fill: Color32,
    text: &str,
    font_px: f32,
    colour: Color32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter().rect_filled(rect, 3.0, fill);
    let font = egui::FontId::new(font_px, bold_family(ui.ctx()));
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        font,
        colour,
    );
    response
}

/// `RundownWidgetHelper::badgeText`: "1-10", or "1" for a whole channel.
pub fn badge_text(channel: i32, layer: i32) -> String {
    if layer > 0 {
        format!("{channel}-{layer}")
    } else {
        channel.to_string()
    }
}

/// `rgba(r, g, b, a)` from the original's style sheets.
pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// An item colour from the rundown XML ("#rrggbb", "#aarrggbb" or
/// "rgba(..)"); `None` for the default transparent colour or nothing.
pub fn parse_color(text: &str) -> Option<Color32> {
    let t = text.trim();
    if let Some(hex) = t.strip_prefix('#') {
        let v = u32::from_str_radix(hex, 16).ok()?;
        return match hex.len() {
            6 => Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)),
            8 => Some(Color32::from_rgba_unmultiplied(
                (v >> 16) as u8,
                (v >> 8) as u8,
                v as u8,
                (v >> 24) as u8,
            )),
            _ => None,
        };
    }
    let inner = t.strip_prefix("rgba(")?.strip_suffix(')')?;
    let p: Vec<u8> = inner
        .split(',')
        .filter_map(|x| x.trim().parse().ok())
        .collect();
    (p.len() == 4 && p[3] > 0).then(|| rgba(p[0], p[1], p[2], p[3]))
}

/// Text measured with the fonts of the window that draws it.
pub struct EguiMeasure<'a>(pub &'a egui::Context);

impl TextMeasure for EguiMeasure<'_> {
    fn line_height(&self, pixel_size: i32) -> i32 {
        self.0
            .fonts_mut(|f| f.row_height(&FontId::proportional(pixel_size as f32)))
            .ceil() as i32
    }
    fn wrapped_height(&self, text: &str, pixel_size: i32, width: i32) -> i32 {
        let galley = self.0.fonts_mut(|f| {
            f.layout(
                text.to_string(),
                FontId::proportional(pixel_size as f32),
                Color32::WHITE,
                width as f32,
            )
        });
        galley.size().y.ceil() as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: ops/channel-badge-colours
    #[test]
    fn channel_colours_follow_the_golden_angle() {
        // The colour Qt names for channel 1 with the default settings.
        assert_eq!(
            channel_color(1),
            parse_color(&channel_badge::hsl_f_name(
                channel_color::hue(1) / 360.0,
                channel_color::saturation(),
                channel_color::lightness()
            ))
            .unwrap()
        );
        assert_ne!(channel_color(1), channel_color(2));
        assert_eq!(badge_text(2, 20), "2-20");
        assert_eq!(badge_text(2, 0), "2");
        assert_eq!(parse_color("#ff0000"), Some(Color32::from_rgb(255, 0, 0)));
        assert_eq!(parse_color("rgba(0,0,0,0)"), None);
    }
}
