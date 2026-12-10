//! The stored colours put where the panels read them (`AppearanceSettings`,
//! `ColorCache`, `ChannelColor`).
//!
//! Source: src/Widgets/AppearanceSettings.cpp, the ColorCache and ChannelColor
//! namespaces in src/Common/Global.h.

use std::collections::BTreeMap;

use crate::catalog::HEADER_PANELS;
use crate::dialog_rules;
use crate::host::SettingsBackend;
use qtcompat::color::Rgba;

/// Default golden-angle step between channel hues, in degrees.
pub const DEFAULT_ANGLE: f64 = 137.508;
/// Default hue of channel 1, in degrees.
pub const DEFAULT_OFFSET: f64 = 120.0;
/// Default channel colour saturation (0 to 1).
pub const DEFAULT_SATURATION: f64 = 0.65;
/// Default channel colour lightness (0 to 1).
pub const DEFAULT_LIGHTNESS: f64 = 0.30;

/// The channel colour parameters (`ChannelColor`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChannelColor {
    /// Hue step between channels, in degrees.
    pub angle: f64,
    /// Hue of channel 1, in degrees.
    pub offset: f64,
    /// Saturation (0 to 1).
    pub saturation: f64,
    /// Lightness (0 to 1).
    pub lightness: f64,
}

impl Default for ChannelColor {
    fn default() -> Self {
        ChannelColor {
            angle: DEFAULT_ANGLE,
            offset: DEFAULT_OFFSET,
            saturation: DEFAULT_SATURATION,
            lightness: DEFAULT_LIGHTNESS,
        }
    }
}

impl ChannelColor {
    /// Hue in degrees, [0, 360).
    pub fn hue(&self, channel: i32) -> f64 {
        let h = channel as f64 * self.angle + self.offset;
        h - ((h / 360.0) as i64) as f64 * 360.0
    }

    /// The badge colour of a channel.
    pub fn color(&self, channel: i32) -> Rgba {
        dialog_rules::hsl_to_rgb(self.hue(channel) / 360.0, self.saturation, self.lightness)
    }

    /// Brighter, for the active indicator.
    pub fn active_saturation(&self) -> f64 {
        (self.saturation + 0.20).min(1.0)
    }

    /// The lightness used for an active (on-air) channel badge.
    pub fn active_lightness(&self) -> f64 {
        (self.lightness + 0.20).min(0.50)
    }
}

/// Everything `AppearanceSettings::load` puts in place. Colours are kept as
/// the stored text; empty means "use the built-in one".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Appearance {
    /// PVW button colour.
    pub pvw_button: String,
    /// Step button colour.
    pub step_button: String,
    /// Preview border colour.
    pub preview_border: String,
    /// Auto-step highlight colour.
    pub autostep_highlight: String,
    /// Active-item indicator colour.
    pub active_indicator: String,
    /// Library section line colour.
    pub library_section_line: String,
    /// Master rundown header line colour.
    pub header_line_master: String,
    /// Master rundown header block colour.
    pub header_block_master: String,
    /// Master rundown header text colour.
    pub header_text_master: String,
    /// Rundown header line colour.
    pub header_line_rundown: String,
    /// Rundown header block colour.
    pub header_block_rundown: String,
    /// Rundown header text colour.
    pub header_text_rundown: String,
    /// Whether the header colours above are used instead of the theme's.
    pub customize_headers: bool,
    /// Per panel (`Library`, `Inspector`, ...): line, block and text overrides.
    pub panel_overrides: BTreeMap<String, [String; 3]>,
    /// First clock colour.
    pub clock_color1: String,
    /// Second clock colour.
    pub clock_color2: String,
    /// Clock shadow colour.
    pub clock_shadow: String,
    /// Channel badge colour rules.
    pub channel: ChannelColor,
}

impl Appearance {
    /// `AppearanceSettings::load`.
    pub fn load(backend: &dyn SettingsBackend) -> Self {
        let value = |key: &str| backend.config(key);
        let number =
            |key: &str, fallback: f64| qtcompat::to_double(&value(key)).unwrap_or(fallback);
        let mut panel_overrides = BTreeMap::new();
        for (_, panel) in HEADER_PANELS {
            panel_overrides.insert(
                panel.to_string(),
                [
                    value(&format!("HeaderLine_{panel}")),
                    value(&format!("HeaderBlock_{panel}")),
                    value(&format!("HeaderText_{panel}")),
                ],
            );
        }
        Appearance {
            pvw_button: value("PVWButtonColor"),
            step_button: value("STEPButtonColor"),
            preview_border: value("PreviewBorderColor"),
            autostep_highlight: value("AutostepHighlightColor"),
            active_indicator: value("ActiveIndicatorColor"),
            library_section_line: value("LibrarySectionLineColor"),
            header_line_master: value("HeaderLineMaster"),
            header_block_master: value("HeaderBlockMaster"),
            header_text_master: value("HeaderTextMaster"),
            header_line_rundown: value("HeaderLineRundown"),
            header_block_rundown: value("HeaderBlockRundown"),
            header_text_rundown: value("HeaderTextRundown"),
            customize_headers: value("CustomizeWidgetHeaders") == "true",
            panel_overrides,
            clock_color1: value("ClockColor1"),
            clock_color2: value("ClockColor2"),
            clock_shadow: value("ClockShadowColor"),
            channel: ChannelColor {
                angle: number("ChannelColorAngle", DEFAULT_ANGLE),
                offset: number("ChannelColorOffset", DEFAULT_OFFSET),
                saturation: number("ChannelColorSaturation", DEFAULT_SATURATION),
                lightness: number("ChannelColorLightness", DEFAULT_LIGHTNESS),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::MemoryBackend;

    #[test]
    fn hue_wraps_like_the_original() {
        let c = ChannelColor::default();
        assert!((c.hue(1) - 257.508).abs() < 1e-9);
        assert!((c.hue(2) - (2.0 * 137.508 + 120.0 - 360.0)).abs() < 1e-9);
        let zero = ChannelColor {
            angle: 90.0,
            offset: 0.0,
            ..Default::default()
        };
        assert_eq!(zero.hue(4), 0.0);
    }

    #[test]
    fn active_colours_are_brighter_but_capped() {
        let c = ChannelColor {
            saturation: 0.9,
            lightness: 0.4,
            ..Default::default()
        };
        assert_eq!(c.active_saturation(), 1.0);
        assert_eq!(c.active_lightness(), 0.5);
    }

    #[test]
    fn load_reads_every_colour_and_falls_back_on_numbers() {
        let backend = MemoryBackend::new()
            .with("PVWButtonColor", "#ffc89600")
            .with("HeaderText_NDI", "#ff000000")
            .with("CustomizeWidgetHeaders", "true")
            .with("ChannelColorAngle", "90")
            .with("ChannelColorOffset", "x");
        let a = Appearance::load(&backend);
        assert_eq!(a.pvw_button, "#ffc89600");
        assert_eq!(a.panel_overrides["NDI"][2], "#ff000000");
        assert_eq!(a.panel_overrides.len(), 11);
        assert!(a.customize_headers);
        assert_eq!(a.channel.angle, 90.0);
        assert_eq!(a.channel.offset, DEFAULT_OFFSET);
    }
}
