//! `Widgets/AppearanceSettings` and the `ColorCache` / `ChannelColor` values it
//! fills, plus what `WidgetHeaderCSS::generate()` decided with them.
//!
//! The C++ builds a Qt stylesheet from these strings. egui has no stylesheet, so
//! the part that matters, *which colour wins for which panel header*, is ported
//! as [`Appearance::header`] and the shell paints with the answer.

use crate::color::Rgba;
use crate::config::Config;
use qtcompat::color::{from_string, from_style_sheet};

/// `Global.h`, namespace `ChannelColor`: the defaults of the channel hue wheel.
pub mod channel_color {
    /// Golden angle between channel hues, in degrees.
    pub const DEFAULT_ANGLE: f64 = 137.508;
    /// Hue of channel 0, in degrees.
    pub const DEFAULT_OFFSET: f64 = 120.0;
    /// Badge saturation.
    pub const DEFAULT_SATURATION: f64 = 0.65;
    /// Badge lightness.
    pub const DEFAULT_LIGHTNESS: f64 = 0.30;
}

/// The panels whose headers can be given their own colours (Settings >
/// Appearance > Customize widget headers), in the order of
/// `AppearanceSettings::load`.
pub const HEADER_PANELS: [&str; 11] = [
    "Library",
    "Inspector",
    "AudioLevels",
    "Preview",
    "Live",
    "Clock",
    "ServerStatus",
    "Activity",
    "TriggerBanks",
    "NDI",
    "Performance",
];

/// Line, block and text of one panel's header, as stored (`#AARRGGBB` or empty).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeaderStrings {
    /// The line under the tab bar.
    pub line: String,
    /// The selected tab's fill.
    pub block: String,
    /// The selected tab's text.
    pub text: String,
}

/// The colours a header is drawn with. `None` leaves the theme's own colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeaderColors {
    /// The line under the tab bar (`QTabWidget::pane { border-top-color }`).
    pub line: Option<Rgba>,
    /// The selected tab's fill.
    pub block: Option<Rgba>,
    /// The selected tab's text.
    pub text: Option<Rgba>,
}

/// Which header a panel's colours come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderOwner<'a> {
    /// The rundown tabs (`tabWidgetRundown`, `tabWidgetRundownSecondary`).
    Rundown,
    /// A panel by its registry id.
    Panel(&'a str),
}

#[derive(Clone, Debug, PartialEq)]
/// Settings > Appearance, as stored (`AppearanceSettings`).
pub struct Appearance {
    /// The PVW button's colour.
    pub pvw_button: String,
    /// The STEP button's colour.
    pub step_button: String,
    /// The preview border's colour.
    pub preview_border: String,
    /// The autostep highlight's colour.
    pub autostep_highlight: String,
    /// The active indicator's colour.
    pub active_indicator: String,
    /// The Library's section line colour.
    pub library_section_line: String,

    /// Every panel header's colours.
    pub master: HeaderStrings,
    /// The rundown tabs' header colours.
    pub rundown: HeaderStrings,
    /// Whether panels have their own header colours.
    pub customize_headers: bool,
    /// Per panel, in [`HEADER_PANELS`] order.
    pub overrides: Vec<(String, HeaderStrings)>,

    /// The first clock's colour.
    pub clock_color1: String,
    /// The second clock's colour.
    pub clock_color2: String,
    /// The clocks' shadow colour.
    pub clock_shadow: String,

    /// Degrees between channel hues.
    pub channel_angle: f64,
    /// Hue of channel 0.
    pub channel_offset: f64,
    /// Channel badge saturation.
    pub channel_saturation: f64,
    /// Channel badge lightness.
    pub channel_lightness: f64,
}

impl Appearance {
    /// `AppearanceSettings::load()`.
    pub fn load(config: &Config) -> Self {
        let value = |key: &str| config.get(key).to_string();
        let number =
            |key: &str, fallback: f64| qtcompat::to_double(config.get(key)).unwrap_or(fallback);

        let overrides = HEADER_PANELS
            .iter()
            .map(|panel| {
                (
                    (*panel).to_string(),
                    HeaderStrings {
                        line: value(&format!("HeaderLine_{panel}")),
                        block: value(&format!("HeaderBlock_{panel}")),
                        text: value(&format!("HeaderText_{panel}")),
                    },
                )
            })
            .collect();

        Self {
            pvw_button: value("PVWButtonColor"),
            step_button: value("STEPButtonColor"),
            preview_border: value("PreviewBorderColor"),
            autostep_highlight: value("AutostepHighlightColor"),
            active_indicator: value("ActiveIndicatorColor"),
            library_section_line: value("LibrarySectionLineColor"),
            master: HeaderStrings {
                line: value("HeaderLineMaster"),
                block: value("HeaderBlockMaster"),
                text: value("HeaderTextMaster"),
            },
            rundown: HeaderStrings {
                line: value("HeaderLineRundown"),
                block: value("HeaderBlockRundown"),
                text: value("HeaderTextRundown"),
            },
            customize_headers: config.get("CustomizeWidgetHeaders") == "true",
            overrides,
            clock_color1: value("ClockColor1"),
            clock_color2: value("ClockColor2"),
            clock_shadow: value("ClockShadowColor"),
            channel_angle: number("ChannelColorAngle", channel_color::DEFAULT_ANGLE),
            channel_offset: number("ChannelColorOffset", channel_color::DEFAULT_OFFSET),
            channel_saturation: number("ChannelColorSaturation", channel_color::DEFAULT_SATURATION),
            channel_lightness: number("ChannelColorLightness", channel_color::DEFAULT_LIGHTNESS),
        }
    }

    fn override_for(&self, panel: &str) -> Option<&HeaderStrings> {
        self.overrides
            .iter()
            .find(|(id, _)| id == panel)
            .map(|(_, h)| h)
    }

    /// The header colours `WidgetHeaderCSS::generate()` gives a panel.
    ///
    /// The stylesheet works by specificity: the master rules match every tab
    /// widget, and an `#objectName` rule for the rundown or a customised panel is
    /// more specific, so it wins field by field wherever it is set. A customised
    /// panel only counts while customisation is on; the rundown's always counts.
    /// Panels outside [`HEADER_PANELS`] only ever get the master colours.
    pub fn header(&self, owner: HeaderOwner<'_>) -> HeaderColors {
        let specific = match owner {
            HeaderOwner::Rundown => Some(&self.rundown),
            HeaderOwner::Panel(id) if self.customize_headers => self.override_for(id),
            HeaderOwner::Panel(_) => None,
        };
        let pick = |specific: Option<&String>, master: &String| {
            specific
                .filter(|s| !s.is_empty())
                .or(Some(master).filter(|s| !s.is_empty()))
                .and_then(|s| from_style_sheet(s))
        };
        HeaderColors {
            line: pick(specific.map(|h| &h.line), &self.master.line),
            block: pick(specific.map(|h| &h.block), &self.master.block),
            text: pick(specific.map(|h| &h.text), &self.master.text),
        }
    }

    /// Whether panel `id`'s selected-tab fill comes from its own
    /// `#tabWidget… QTabBar::tab:selected` rule (Customize widget headers,
    /// a block colour set for it) rather than the master rule. Only that
    /// one beats a panel's own transparent tab rule (`#tabWidgetLibrary
    /// QTabBar::tab` in Flat): an id selector outranks the master's.
    pub fn block_is_panels_own(&self, id: &str) -> bool {
        self.customize_headers
            && self
                .override_for(id)
                .is_some_and(|h| from_style_sheet(&h.block).is_some())
    }

    /// `MainWindow::updatePreviewBorder`: the stored colour, or the yellow the
    /// client has always used.
    pub fn preview_border_color(&self) -> Rgba {
        from_string(&self.preview_border).unwrap_or(Rgba::new(230, 200, 40, 220))
    }

    /// `ChannelColor::hue(channel)`, degrees in [0, 360).
    pub fn channel_hue(&self, channel: i32) -> f64 {
        let h = f64::from(channel) * self.channel_angle + self.channel_offset;
        // h - static_cast<int>(h / 360.0) * 360.0, truncating as the C++ does.
        h - f64::from((h / 360.0) as i32) * 360.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgba(r: u8, g: u8, b: u8, a: u8) -> Option<Rgba> {
        Some(Rgba::new(r, g, b, a))
    }

    #[test]
    fn an_empty_database_overrides_nothing() {
        let appearance = Appearance::load(&Config::schema_defaults());
        assert_eq!(
            appearance.header(HeaderOwner::Rundown),
            HeaderColors::default()
        );
        assert_eq!(
            appearance.header(HeaderOwner::Panel("Library")),
            HeaderColors::default()
        );
        assert_eq!(appearance.channel_angle, channel_color::DEFAULT_ANGLE);
        assert_eq!(
            appearance.preview_border_color(),
            Rgba::new(230, 200, 40, 220)
        );
    }

    #[test]
    fn master_colours_reach_every_panel() {
        let config: Config = [
            ("HeaderLineMaster", "#ff112233"),
            ("HeaderTextMaster", "#80ffffff"),
        ]
        .into_iter()
        .collect();
        let appearance = Appearance::load(&config);
        let expected = HeaderColors {
            line: rgba(0x11, 0x22, 0x33, 255),
            block: None,
            text: rgba(255, 255, 255, 0x80),
        };
        assert_eq!(appearance.header(HeaderOwner::Panel("Library")), expected);
        assert_eq!(appearance.header(HeaderOwner::Panel("Shotbox")), expected);
        assert_eq!(appearance.header(HeaderOwner::Rundown), expected);
    }

    #[test]
    fn rundown_override_applies_without_customisation() {
        let config: Config = [
            ("HeaderLineMaster", "#ff112233"),
            ("HeaderLineRundown", "#ff445566"),
        ]
        .into_iter()
        .collect();
        let appearance = Appearance::load(&config);
        assert_eq!(
            appearance.header(HeaderOwner::Rundown).line,
            rgba(0x44, 0x55, 0x66, 255)
        );
        assert_eq!(
            appearance.header(HeaderOwner::Panel("Inspector")).line,
            rgba(0x11, 0x22, 0x33, 255)
        );
    }

    #[test]
    fn panel_overrides_only_count_while_customisation_is_on() {
        let mut config: Config = [
            ("HeaderBlockMaster", "#ff000001"),
            ("HeaderBlock_Clock", "#ff000002"),
        ]
        .into_iter()
        .collect();
        assert_eq!(
            Appearance::load(&config)
                .header(HeaderOwner::Panel("Clock"))
                .block,
            rgba(0, 0, 1, 255)
        );
        config.set("CustomizeWidgetHeaders", "true");
        let appearance = Appearance::load(&config);
        assert_eq!(
            appearance.header(HeaderOwner::Panel("Clock")).block,
            rgba(0, 0, 2, 255)
        );
        // Field by field: an unset override field keeps the master's.
        assert_eq!(appearance.header(HeaderOwner::Panel("Clock")).line, None);
        assert_eq!(
            appearance.header(HeaderOwner::Panel("Library")).block,
            rgba(0, 0, 1, 255)
        );
    }

    #[test]
    fn channel_colour_numbers_fall_back_when_unreadable() {
        let config: Config = [("ChannelColorAngle", " 90 "), ("ChannelColorOffset", "x")]
            .into_iter()
            .collect();
        let appearance = Appearance::load(&config);
        assert_eq!(appearance.channel_angle, 90.0);
        assert_eq!(appearance.channel_offset, channel_color::DEFAULT_OFFSET);
    }

    #[test]
    fn channel_hue_wraps_like_the_cpp() {
        let appearance = Appearance::load(&Config::new());
        assert!((appearance.channel_hue(0) - 120.0).abs() < 1e-9);
        assert!((appearance.channel_hue(1) - 257.508).abs() < 1e-9);
        assert!((appearance.channel_hue(2) - (2.0 * 137.508 + 120.0 - 360.0)).abs() < 1e-9);
    }
}
