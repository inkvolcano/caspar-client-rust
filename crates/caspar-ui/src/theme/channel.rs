//! Channel colours: `ChannelColor` in `Common/Global.h`, the badge of
//! `Common/ChannelBadge.h`, and `RundownWidgetHelper::channelColor` /
//! `activeColor`, all of which go through `QColor::fromHslF`.
//!
//! [`from_hsl_f`] reproduces Qt 6's conversion step for step (16-bit
//! components, `float` maths, `qRound`, `qt_div_257`) so a channel shows the
//! same `#rrggbb` the C++ client shows; `oracle/theme` checks it against Qt.

use crate::appearance::{channel_color as defaults, Appearance};
use crate::color::Rgba;

/// The four ChannelColor settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChannelColors {
    /// Degrees between channel hues.
    pub angle: f64,
    /// Hue of channel 0.
    pub offset: f64,
    /// Saturation.
    pub saturation: f64,
    /// Lightness.
    pub lightness: f64,
}

impl Default for ChannelColors {
    fn default() -> Self {
        Self {
            angle: defaults::DEFAULT_ANGLE,
            offset: defaults::DEFAULT_OFFSET,
            saturation: defaults::DEFAULT_SATURATION,
            lightness: defaults::DEFAULT_LIGHTNESS,
        }
    }
}

impl From<&Appearance> for ChannelColors {
    fn from(a: &Appearance) -> Self {
        Self {
            angle: a.channel_angle,
            offset: a.channel_offset,
            saturation: a.channel_saturation,
            lightness: a.channel_lightness,
        }
    }
}

impl ChannelColors {
    /// `ChannelColor::hue`, degrees in [0, 360) for channels >= 0.
    pub fn hue(&self, channel: i32) -> f64 {
        let h = f64::from(channel) * self.angle + self.offset;
        h - f64::from((h / 360.0) as i32) * 360.0
    }

    /// `activeSaturation()`: brighter than the badge, at most 1.
    pub fn active_saturation(&self) -> f64 {
        (self.saturation + 0.20).min(1.0)
    }

    /// `activeLightness()`: lighter than the badge, at most 0.5.
    pub fn active_lightness(&self) -> f64 {
        (self.lightness + 0.20).min(0.50)
    }

    /// The badge colour (`RundownWidgetHelper::channelColor`,
    /// `ChannelBadge::style`, the Settings preview swatches).
    pub fn badge(&self, channel: i32) -> Rgba {
        from_hsl_f(self.hue(channel) / 360.0, self.saturation, self.lightness)
    }

    /// The derived active-indicator colour (`ActiveAnimation`,
    /// `RundownWidgetHelper::activeColor` with no custom colour).
    pub fn active(&self, channel: i32) -> Rgba {
        from_hsl_f(
            self.hue(channel) / 360.0,
            self.active_saturation(),
            self.active_lightness(),
        )
    }

    /// `RundownWidgetHelper::activeColor`: the `ActiveIndicatorColor` setting
    /// when it is a valid colour with some opacity, else [`Self::active`].
    pub fn active_or_custom(&self, channel: i32, custom: &str) -> Rgba {
        match qtcompat::color::from_string(custom) {
            Some(c) if c.a > 0 => c,
            _ => self.active(channel),
        }
    }

    /// `ChannelBadge::style`: the Qt stylesheet the Activity and Trigger Banks
    /// panels set on a badge. Kept as text because it is what they compare and
    /// cache; [`badge_font_px`] is the part egui needs.
    pub fn badge_style(&self, channel: i32, big_bold: bool) -> String {
        format!(
            "background-color: {}; color: white; font-size: {}px; font-weight: bold;",
            name_rgb(self.badge(channel)),
            badge_font_px(big_bold)
        )
    }
}

/// The badge text size: 14 px with the "big bold" display setting, else 10.
pub fn badge_font_px(big_bold: bool) -> i32 {
    if big_bold {
        14
    } else {
        10
    }
}

/// `QColor::name()` (`#rrggbb`, lower case, alpha dropped).
pub fn name_rgb(c: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

const USHRT_MAX: f32 = 65535.0;

/// Qt 6's `qRound(float)`.
fn q_round(d: f32) -> i32 {
    if d >= 0.0 {
        (d + 0.5) as i32
    } else {
        (d - 0.5) as i32
    }
}

/// `qt_div_257`: a 16-bit component to 8 bits, rounding.
fn div_257(x: u32) -> u8 {
    ((x + 128 - ((x + 128) >> 8)) >> 8) as u8
}

/// `QColor::fromHslF(h, s, l)` then `red()/green()/blue()`.
///
/// The arguments arrive as `double` (the C++ passes `hue / 360.0` and the
/// cached doubles) and are narrowed to `float`, as Qt 6's `float` signature
/// does. Out-of-range arguments make Qt return an invalid colour, which paints
/// as black; that is kept.
pub fn from_hsl_f(h: f64, s: f64, l: f64) -> Rgba {
    let (h, s, l) = (h as f32, s as f32, l as f32);
    let in_range = |v: f32| (0.0..=1.0).contains(&v);
    if !(in_range(s) && in_range(l) && (in_range(h) || h == -1.0)) {
        return Rgba::opaque(0, 0, 0);
    }
    // setHslF: the stored 16-bit components.
    let hue: u32 = if h == -1.0 {
        u32::from(u16::MAX)
    } else {
        q_round(h * 36000.0) as u32
    };
    let sat = q_round(s * USHRT_MAX) as u32;
    let light = q_round(l * USHRT_MAX) as u32;

    // toRgb() for Hsl.
    let rgb: [u32; 3] = if sat == 0 || hue == u32::from(u16::MAX) {
        [light; 3]
    } else if light == 0 {
        [0; 3]
    } else {
        let h = if hue == 36000 {
            0.0f32
        } else {
            hue as f32 / 36000.0
        };
        let s = sat as f32 / USHRT_MAX;
        let l = light as f32 / USHRT_MAX;
        let temp2 = if l < 0.5 {
            l * (1.0 + s)
        } else {
            l + s - (l * s)
        };
        let temp1 = (2.0 * l) - temp2;
        let mut temp3 = [h + (1.0 / 3.0), h, h - (1.0 / 3.0)];
        let mut out = [0u32; 3];
        for i in 0..3 {
            if temp3[i] < 0.0 {
                temp3[i] += 1.0;
            } else if temp3[i] > 1.0 {
                temp3[i] -= 1.0;
            }
            let sixtemp3 = temp3[i] * 6.0;
            let v = if sixtemp3 < 1.0 {
                temp1 + (temp2 - temp1) * sixtemp3
            } else if temp3[i] * 2.0 < 1.0 {
                temp2
            } else if temp3[i] * 3.0 < 2.0 {
                temp1 + (temp2 - temp1) * (2.0 / 3.0 - temp3[i]) * 6.0
            } else {
                temp1
            };
            out[i] = q_round(v * USHRT_MAX) as u32;
            // Qt clamps a rounding artefact of 1 to 0.
            if out[i] == 1 {
                out[i] = 0;
            }
        }
        out
    };
    Rgba::opaque(div_257(rgb[0]), div_257(rgb[1]), div_257(rgb[2]))
}

#[cfg(test)]
mod tests {
    use super::*;

    // src/Tests/ChannelColorTest.cpp, case for case.

    #[test]
    fn hue_in_range() {
        let c = ChannelColors::default();
        for ch in 0..20 {
            let h = c.hue(ch);
            assert!((0.0..360.0).contains(&h), "hue({ch}) = {h} out of range");
        }
    }

    #[test]
    fn hue_distinct_for_first_channels() {
        let c = ChannelColors::default();
        let (h0, h1, h2) = (c.hue(0), c.hue(1), c.hue(2));
        assert!((h0 - h1).abs() > 1.0);
        assert!((h1 - h2).abs() > 1.0);
        assert!((h0 - h2).abs() > 1.0);
    }

    #[test]
    fn custom_angle_changes_output() {
        let default_hue1 = ChannelColors::default().hue(1);
        let custom = ChannelColors {
            angle: 90.0,
            ..Default::default()
        };
        assert!((default_hue1 - custom.hue(1)).abs() > 1.0);
    }

    #[test]
    fn custom_offset_changes_output() {
        let default_hue0 = ChannelColors::default().hue(0);
        let custom = ChannelColors {
            offset: 0.0,
            ..Default::default()
        };
        assert!((default_hue0 - custom.hue(0)).abs() > 1.0);
    }

    #[test]
    fn active_saturation_capped() {
        let c = ChannelColors {
            saturation: 0.95,
            ..Default::default()
        };
        assert!(c.active_saturation() <= 1.0);
    }

    #[test]
    fn active_lightness_capped() {
        let c = ChannelColors {
            lightness: 0.45,
            ..Default::default()
        };
        assert!(c.active_lightness() <= 0.50);
    }

    #[test]
    fn badge_style_text() {
        let c = ChannelColors::default();
        assert_eq!(
            c.badge_style(1, false),
            format!(
                "background-color: {}; color: white; font-size: 10px; font-weight: bold;",
                name_rgb(c.badge(1))
            )
        );
        assert!(c.badge_style(1, true).contains("font-size: 14px"));
    }

    #[test]
    fn custom_active_indicator_needs_alpha() {
        let c = ChannelColors::default();
        assert_eq!(c.active_or_custom(1, "#ff00ff00"), Rgba::opaque(0, 255, 0));
        assert_eq!(c.active_or_custom(1, "#0000ff00"), c.active(1));
        assert_eq!(c.active_or_custom(1, ""), c.active(1));
    }

    #[test]
    fn hsl_primaries() {
        assert_eq!(from_hsl_f(0.0, 1.0, 0.5), Rgba::opaque(255, 0, 0));
        assert_eq!(from_hsl_f(1.0 / 3.0, 1.0, 0.5), Rgba::opaque(0, 255, 0));
        assert_eq!(from_hsl_f(0.5, 0.0, 0.5), Rgba::opaque(128, 128, 128));
        assert_eq!(from_hsl_f(0.5, 1.0, 0.0), Rgba::opaque(0, 0, 0));
    }
}
