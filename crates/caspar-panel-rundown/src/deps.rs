//! Stand-ins for rules other wave-1 crates own, at the size this view needs.
//!
//! Each module names the crate and the C++ header it stands in for. They are
//! line-for-line ports of those headers so the reconciliation at merge is a
//! `use` swap, and their output is checked against the compiled original by
//! `oracle/rundown_view`.

/// `src/Common/RundownTiming.h` and `src/Common/DropRules.h`, now on main.
pub use caspar_common::{drop_rules, rundown_timing};

/// Stands in for `ChannelColor` and `ColorCache` in `src/Common/Global.h`
/// (wave-1 item 3): how a channel number becomes a colour.
pub mod channel_color {
    use crate::qt::{from_hsl_f, Rgba};

    /// Golden angle between channel hues, in degrees.
    pub const DEFAULT_ANGLE: f64 = 137.508;
    /// Hue of channel 0, in degrees.
    pub const DEFAULT_OFFSET: f64 = 120.0;
    /// Badge saturation.
    pub const DEFAULT_SATURATION: f64 = 0.65;
    /// Badge lightness.
    pub const DEFAULT_LIGHTNESS: f64 = 0.30;

    /// The four Settings values the original caches in statics.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct ChannelColorSettings {
        /// Degrees between consecutive channels' hues.
        pub angle: f64,
        /// The hue of channel 0, in degrees.
        pub offset: f64,
        /// Saturation, 0 to 1.
        pub saturation: f64,
        /// Lightness, 0 to 1.
        pub lightness: f64,
    }

    impl Default for ChannelColorSettings {
        fn default() -> Self {
            Self {
                angle: DEFAULT_ANGLE,
                offset: DEFAULT_OFFSET,
                saturation: DEFAULT_SATURATION,
                lightness: DEFAULT_LIGHTNESS,
            }
        }
    }

    impl ChannelColorSettings {
        /// `ChannelColor::hue`: degrees in [0, 360).
        pub fn hue(&self, channel: i32) -> f64 {
            let h = channel as f64 * self.angle + self.offset;
            h - ((h / 360.0) as i32) as f64 * 360.0
        }

        /// Saturation of an active badge: 0.2 more, at most 1.
        pub fn active_saturation(&self) -> f64 {
            (self.saturation + 0.20).min(1.0)
        }

        /// Lightness of an active badge: 0.2 more, at most 0.5.
        pub fn active_lightness(&self) -> f64 {
            (self.lightness + 0.20).min(0.50)
        }

        /// `RundownWidgetHelper::channelColor`: the badge colour.
        pub fn channel_color(&self, channel: i32) -> Rgba {
            from_hsl_f(self.hue(channel) / 360.0, self.saturation, self.lightness)
        }

        /// The brighter colour of the active strip and its flash.
        pub fn active_channel_color(&self, channel: i32) -> Rgba {
            from_hsl_f(
                self.hue(channel) / 360.0,
                self.active_saturation(),
                self.active_lightness(),
            )
        }
    }
}

/// Stands in for the `Color` and `Rundown` constants in `src/Common/Global.h`
/// (wave-1 item 3).
pub mod palette {
    /// A group row's default colour.
    pub const DEFAULT_GROUP_COLOR: &str = "rgba(50, 100, 200, 128)";
    /// An item row's default colour (none).
    pub const DEFAULT_TRANSPARENT_COLOR: &str = "Transparent";

    /// The Colorize Item menu, top to bottom, with the colour each sets. `None`
    /// is a separator. "Reset" sets the empty string, as `colorLookup` does.
    pub const COLORIZE_MENU: &[Option<(&str, &str)>] = &[
        Some(("Bright Red", "rgba(220, 50, 50, 128)")),
        Some(("Dark Red", "rgba(150, 25, 25, 160)")),
        Some(("Soft Red", "rgba(200, 85, 85, 100)")),
        Some(("Rose", "rgba(200, 60, 100, 128)")),
        None,
        Some(("Orange", "rgba(220, 120, 30, 128)")),
        Some(("Burnt Orange", "rgba(180, 80, 20, 140)")),
        Some(("Peach", "rgba(220, 160, 100, 100)")),
        None,
        Some(("Gold", "rgba(200, 170, 40, 128)")),
        Some(("Yellow", "rgba(210, 195, 50, 112)")),
        Some(("Amber", "rgba(200, 150, 30, 128)")),
        None,
        Some(("Green", "rgba(50, 160, 50, 128)")),
        Some(("Dark Green", "rgba(30, 110, 30, 150)")),
        Some(("Lime", "rgba(120, 185, 40, 120)")),
        Some(("Olive", "rgba(110, 130, 40, 128)")),
        Some(("Teal", "rgba(40, 150, 140, 128)")),
        Some(("Mint", "rgba(80, 190, 140, 100)")),
        None,
        Some(("Blue", "rgba(50, 100, 200, 128)")),
        Some(("Dark Blue", "rgba(30, 60, 150, 150)")),
        Some(("Light Blue", "rgba(100, 165, 220, 100)")),
        Some(("Sky Blue", "rgba(70, 150, 210, 112)")),
        Some(("Navy", "rgba(25, 40, 110, 160)")),
        Some(("Cyan", "rgba(40, 180, 200, 112)")),
        None,
        Some(("Purple", "rgba(130, 60, 180, 128)")),
        Some(("Dark Purple", "rgba(80, 30, 130, 150)")),
        Some(("Lavender", "rgba(150, 120, 200, 100)")),
        Some(("Magenta", "rgba(180, 50, 150, 128)")),
        None,
        Some(("Brown", "rgba(120, 70, 30, 140)")),
        Some(("Warm Gray", "rgba(140, 115, 100, 120)")),
        Some(("Cool Gray", "rgba(90, 105, 125, 120)")),
        Some(("Charcoal", "rgba(60, 60, 75, 160)")),
        None,
        Some(("Reset", "")),
    ];

    /// `RundownTreeWidget::colorLookup(color, true)`: the menu name of a colour,
    /// or empty for one not on the menu. Exact string comparison, as the
    /// original's: a colour saved with different spacing ticks nothing.
    pub fn color_name(color: &str) -> &'static str {
        COLORIZE_MENU
            .iter()
            .flatten()
            .find(|(name, value)| *name != "Reset" && *value == color)
            .map(|(name, _)| *name)
            .unwrap_or("")
    }

    /// `colorLookup(name, false)`: the colour a menu name sets, empty for Reset
    /// or a name not on the menu.
    pub fn color_for_name(name: &str) -> &'static str {
        COLORIZE_MENU
            .iter()
            .flatten()
            .find(|(n, _)| *n == name)
            .map(|(_, value)| *value)
            .unwrap_or("")
    }

    /// An item row's height.
    pub const DEFAULT_ITEM_HEIGHT: f32 = 36.0;
    /// An item row's height in compact view.
    pub const COMPACT_ITEM_HEIGHT: f32 = 21.0;
    /// A row's icon size.
    pub const DEFAULT_ICON_SIZE: f32 = 32.0;
    /// A row's icon size in compact view.
    pub const COMPACT_ICON_SIZE: f32 = 16.0;
    /// What a rundown never saved is called.
    pub const DEFAULT_NAME: &str = "New Rundown";
}

/// Stands in for `caspar_common::media_check` (wave-1 item 2),
/// `src/Common/MediaCheck.h`. The rules are that crate's; the scanner here
/// only walks the rundown and asks them.
pub mod media_check {
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    /// What is known about an item's media.
    pub struct Evidence {
        /// The Library lists it.
        pub in_library: bool,
        /// The Library has been filled for its server.
        pub library_usable: bool,
        /// The server's media folder can be read from here.
        pub path_usable: bool,
        /// The file is in that folder.
        pub on_disk: bool,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    /// What the check decides.
    pub enum Verdict {
        /// The item type has no media.
        NotApplicable,
        /// The media is there.
        Present,
        /// The media is missing.
        Missing,
        /// It cannot be told from here.
        Unknown,
    }

    /// The `MediaCheck::` functions the scanner calls.
    pub trait MediaCheckRules {
        /// Whether `item_type` points at media.
        fn type_uses_media(&self, item_type: &str) -> bool;
        /// Whether `item_type` looks in the template folder.
        fn type_uses_template_path(&self, item_type: &str) -> bool;
        /// The file extensions `item_type` may have.
        fn extensions_for(&self, item_type: &str) -> Vec<String>;
        /// Whether the disk, not the Library, decides.
        fn disk_decides(&self, evidence: &Evidence) -> bool;
        /// The verdict for one item.
        fn verdict_for(&self, item_type: &str, name: &str, evidence: &Evidence) -> Verdict;
        /// The warning text for one item.
        fn explain(&self, item_type: &str, name: &str, evidence: &Evidence) -> String;
    }
}
