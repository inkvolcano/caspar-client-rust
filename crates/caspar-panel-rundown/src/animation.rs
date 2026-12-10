//! `ActiveAnimation` and the row's active strip: the 8 px bar at the right of
//! a row that flashes white and settles to the channel's colour when the item
//! plays, and the colours the original styles it with.

use crate::colours::parse_qcolor;
use crate::palette::channel_color::ChannelColorSettings;
use qtcompat::color::Rgba;

/// The flash runs 350 ms, its value falling linearly from 255 to 0.
pub const FLASH_MS: f64 = 350.0;

/// `ActiveAnimation::setColor`: white at 255 to the channel's active colour
/// at 0, each component truncated as the original's `static_cast<int>`.
pub fn flash_color(value: i32, base: Rgba) -> Rgba {
    let t = (255.0 - value as f64) / 255.0;
    let mix = |c: u8| (255.0 + t * (c as f64 - 255.0)) as i32 as u8;
    Rgba::new(mix(base.r), mix(base.g), mix(base.b), 255)
}

/// The animation's value after `elapsed_ms` of one loop: `QPropertyAnimation`
/// with key values 255 at 0 and 0 at 1, linear easing, read as an int.
pub fn flash_value(elapsed_ms: f64) -> i32 {
    let progress = (elapsed_ms / FLASH_MS).clamp(0.0, 1.0);
    // QVariant interpolation of ints: start + (end - start) * progress,
    // truncated.
    (255.0 + (0.0 - 255.0) * progress) as i32
}

/// `RundownWidgetHelper::activeColor`: Settings > Active indicator when it is
/// a valid, visible colour, else the channel's own brighter colour.
pub fn active_color(channel: i32, active_indicator: &str, colors: &ChannelColorSettings) -> Rgba {
    if let Some(custom) = parse_qcolor(active_indicator) {
        if !active_indicator.is_empty() && custom.a > 0 {
            return custom;
        }
    }
    colors.active_channel_color(channel)
}

/// `setAutostepHighlight`'s fill: Settings > Autostep highlight, else purple.
pub fn autostep_color(autostep_highlight: &str) -> Rgba {
    match parse_qcolor(autostep_highlight) {
        Some(c) if !autostep_highlight.is_empty() => c,
        _ => Rgba::new(130, 80, 200, 80),
    }
}

/// `setAutoPlayHighlight`'s fill.
pub const AUTOPLAY_HIGHLIGHT: Rgba = Rgba::new(33, 150, 243, 32);

/// A flash in progress on one row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flash {
    /// When it started, in seconds.
    pub started: f64,
    /// The channel whose colour it flashes in.
    pub channel: i32,
}

impl Flash {
    /// The strip's colour at `now` (seconds, egui's clock), `None` once the
    /// flash has run: then the strip shows the active colour, or nothing.
    pub fn color_at(&self, now: f64, colors: &ChannelColorSettings) -> Option<Rgba> {
        let elapsed = (now - self.started) * 1000.0;
        if elapsed >= FLASH_MS {
            return None;
        }
        Some(flash_color(
            flash_value(elapsed),
            colors.active_channel_color(self.channel),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flash_runs_from_white_to_the_channel() {
        let base = Rgba::new(40, 120, 200, 255);
        assert_eq!(flash_color(255, base), Rgba::new(255, 255, 255, 255));
        assert_eq!(flash_color(0, base), base);
        assert_eq!(flash_value(0.0), 255);
        assert_eq!(flash_value(175.0), 127);
        assert_eq!(flash_value(400.0), 0);
    }

    #[test]
    fn custom_colours_win_when_visible() {
        let colors = ChannelColorSettings::default();
        assert_eq!(
            active_color(1, "#ff8800", &colors),
            Rgba::new(255, 136, 0, 255)
        );
        assert_eq!(
            active_color(1, "#00ff8800", &colors),
            colors.active_channel_color(1),
            "a transparent custom colour is ignored"
        );
        assert_eq!(active_color(1, "", &colors), colors.active_channel_color(1));
        assert_eq!(autostep_color(""), Rgba::new(130, 80, 200, 80));
    }

    #[test]
    fn flash_expires() {
        let colors = ChannelColorSettings::default();
        let flash = Flash {
            started: 10.0,
            channel: 1,
        };
        assert_eq!(
            flash.color_at(10.0, &colors),
            Some(Rgba::new(255, 255, 255, 255))
        );
        assert_eq!(flash.color_at(10.4, &colors), None);
    }
}
