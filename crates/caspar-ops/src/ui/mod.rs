//! The egui panels and dialogs over the logic modules. Each takes the state
//! it draws and the interfaces it acts through; nothing here owns data the
//! logic does not already hold, so the shell (caspar-ui) can wire them into
//! its dock with whatever it has.

pub mod dialogs;
pub mod shotbox;
pub mod simple_mode;
pub mod trigger_banks;

use egui::{Color32, FontId};

use crate::simple_mode::TextMeasure;

/// `ChannelBadge` / `RundownWidgetHelper::channelColor` with the default
/// hue rotation, saturation and lightness (stand-in for `caspar-common`
/// batch C, item 3, which owns the configurable version).
pub fn channel_color(channel: i32) -> Color32 {
    hsl(hue(channel), 0.65, 0.30)
}

/// The brighter colour of a lit key's tally.
pub fn active_color(channel: i32) -> Color32 {
    hsl(
        hue(channel),
        (0.65f64 + 0.20).min(1.0),
        (0.30f64 + 0.20).min(0.50),
    )
}

fn hue(channel: i32) -> f64 {
    let h = channel as f64 * 137.508 + 120.0;
    h - ((h / 360.0) as i64) as f64 * 360.0
}

fn hsl(h: f64, s: f64, l: f64) -> Color32 {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let to = |v: f64| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(to(r), to(g), to(b))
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

    #[test]
    fn channel_colours_follow_the_golden_angle() {
        // Channel 1: hue 257.508.
        assert_eq!(channel_color(1), hsl(257.508, 0.65, 0.30));
        assert_ne!(channel_color(1), channel_color(2));
        assert_eq!(badge_text(2, 20), "2-20");
        assert_eq!(badge_text(2, 0), "2");
        assert_eq!(parse_color("#ff0000"), Some(Color32::from_rgb(255, 0, 0)));
        assert_eq!(parse_color("rgba(0,0,0,0)"), None);
    }
}
