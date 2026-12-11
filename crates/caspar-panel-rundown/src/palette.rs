//! Colours and sizes from `src/Common/Global.h` as this view uses them: the
//! channel colours (`ChannelColor`), the Colorize Item menu
//! (`RundownTreeWidget::colorLookup`) and the row sizes (`Rundown::`).
//!
//! The values are `caspar_common::global`'s; this module only arranges them
//! the way the view reads them.

use caspar_common::global::{color, rundown};

/// `ChannelColor` and `ColorCache`'s channel settings: how a channel number
/// becomes a colour.
pub mod channel_color {
    use caspar_common::global::channel_color::hue_with;
    pub use caspar_common::global::channel_color::{
        DEFAULT_ANGLE, DEFAULT_LIGHTNESS, DEFAULT_OFFSET, DEFAULT_SATURATION,
    };
    use qtcompat::color::{from_hsl_f, Rgba};

    /// The four Settings values the original caches in statics. The view keeps
    /// its own copy so a frame paints with one consistent set.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct ChannelColorSettings {
        /// Hue step between channels, in degrees.
        pub angle: f64,
        /// Hue of channel 1, in degrees.
        pub offset: f64,
        /// Saturation (0 to 1).
        pub saturation: f64,
        /// Lightness (0 to 1).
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
        /// The client-wide values (`caspar_common::global::channel_color`),
        /// as Settings last set them.
        pub fn current() -> Self {
            use caspar_common::global::channel_color as global;
            Self {
                angle: global::angle(),
                offset: global::offset(),
                saturation: global::saturation(),
                lightness: global::lightness(),
            }
        }

        /// `ChannelColor::hue`: degrees in [0, 360).
        pub fn hue(&self, channel: i32) -> f64 {
            hue_with(channel, self.angle, self.offset)
        }

        /// `ChannelColor::activeSaturation`.
        pub fn active_saturation(&self) -> f64 {
            (self.saturation + 0.20).min(1.0)
        }

        /// `ChannelColor::activeLightness`.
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

/// Default group row colour.
pub const DEFAULT_GROUP_COLOR: &str = color::DEFAULT_GROUP_COLOR;
/// Fully transparent colour.
pub const DEFAULT_TRANSPARENT_COLOR: &str = color::DEFAULT_TRANSPARENT_COLOR;

/// The Colorize Item menu, top to bottom, with the colour each sets. `None`
/// is a separator. "Reset" sets the empty string, as `colorLookup` does.
pub const COLORIZE_MENU: &[Option<(&str, &str)>] = &[
    Some(("Bright Red", color::BRIGHT_RED_COLOR)),
    Some(("Dark Red", color::DARK_RED_COLOR)),
    Some(("Soft Red", color::SOFT_RED_COLOR)),
    Some(("Rose", color::ROSE_COLOR)),
    None,
    Some(("Orange", color::ORANGE_COLOR)),
    Some(("Burnt Orange", color::BURNT_ORANGE_COLOR)),
    Some(("Peach", color::PEACH_COLOR)),
    None,
    Some(("Gold", color::GOLD_COLOR)),
    Some(("Yellow", color::YELLOW_COLOR)),
    Some(("Amber", color::AMBER_COLOR)),
    None,
    Some(("Green", color::GREEN_COLOR)),
    Some(("Dark Green", color::DARK_GREEN_COLOR)),
    Some(("Lime", color::LIME_COLOR)),
    Some(("Olive", color::OLIVE_COLOR)),
    Some(("Teal", color::TEAL_COLOR)),
    Some(("Mint", color::MINT_COLOR)),
    None,
    Some(("Blue", color::BLUE_COLOR)),
    Some(("Dark Blue", color::DARK_BLUE_COLOR)),
    Some(("Light Blue", color::LIGHT_BLUE_COLOR)),
    Some(("Sky Blue", color::SKY_BLUE_COLOR)),
    Some(("Navy", color::NAVY_COLOR)),
    Some(("Cyan", color::CYAN_COLOR)),
    None,
    Some(("Purple", color::PURPLE_COLOR)),
    Some(("Dark Purple", color::DARK_PURPLE_COLOR)),
    Some(("Lavender", color::LAVENDER_COLOR)),
    Some(("Magenta", color::MAGENTA_COLOR)),
    None,
    Some(("Brown", color::BROWN_COLOR)),
    Some(("Warm Gray", color::WARM_GRAY_COLOR)),
    Some(("Cool Gray", color::COOL_GRAY_COLOR)),
    Some(("Charcoal", color::CHARCOAL_COLOR)),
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

/// Row height in normal view.
pub const DEFAULT_ITEM_HEIGHT: f32 = rundown::DEFAULT_ITEM_HEIGHT as f32;
/// Row height in compact view.
pub const COMPACT_ITEM_HEIGHT: f32 = rundown::COMPACT_ITEM_HEIGHT as f32;
/// Icon size in normal view.
pub const DEFAULT_ICON_SIZE: f32 = rundown::DEFAULT_ICON_WIDTH as f32;
/// Icon size in compact view.
pub const COMPACT_ICON_SIZE: f32 = rundown::COMPACT_ICON_WIDTH as f32;
/// Default rundown name.
pub const DEFAULT_NAME: &str = rundown::DEFAULT_NAME;

/// How the rundown's own tab row (`#tabWidgetRundown QTabBar::tab`) is laid
/// out by the theme's style sheets: what decides where the first row starts
/// (item 406). The default is Flat's on Linux, which the C++ client draws
/// 22 px tall over the tree's 1 px top border.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TabRowMetrics {
    /// A tab's height, top border to the tree's line: `margin-top`,
    /// `border-top-width`, `padding-top`, the content, the larger of the
    /// selected and unselected `padding-bottom` and `border-bottom-width`,
    /// and `margin-bottom`.
    pub height: f32,
    /// `padding-left` and `padding-right`.
    pub pad_x: f32,
    /// `border-width` round each tab (Curve, Light: 1; Flat: none).
    pub border: f32,
    /// Where the title's box starts under the tab's top: `margin-top`,
    /// the top border and `padding-top`.
    pub content_top: f32,
    /// What is under an unselected title's box: `padding-bottom` and the
    /// bottom border and margin.
    pub below: f32,
    /// What is under the selected title's box.
    pub below_selected: f32,
}

/// What Qt gives a rundown tab's content box: the title's line, the
/// RemoteTriggeringSmall icon and the 16 px close button, measured on the
/// C++ client (Open Sans 12 px, Linux) as 20 px; `min-height` only wins
/// when it is larger.
pub const TAB_CONTENT_HEIGHT: f32 = 20.0;

impl Default for TabRowMetrics {
    fn default() -> Self {
        Self {
            height: 22.0,
            pad_x: 10.0,
            border: 0.0,
            content_top: 0.0,
            below: 2.0,
            below_selected: 2.0,
        }
    }
}

/// The rundown tree's own colours, from the theme's stylesheets: the rows
/// (`#treeWidgetRundown` and `QWidget { alternate-background-color }`, the
/// tree has `alternatingRowColors`), the selection
/// (`#treeWidgetRundown::item:selected`) and the row's second line
/// (`#labelDevice`, `#labelChannel` and the other detail labels). The
/// default is the Flat theme's; the shell sets the theme in use.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TreeColors {
    /// Even rows: `#treeWidgetRundown { background-color }`.
    pub base: qtcompat::color::Rgba,
    /// Odd rows: `QWidget { alternate-background-color }`.
    pub alternate: qtcompat::color::Rgba,
    /// `#treeWidgetRundown::item:selected { background-color }`.
    pub selection: qtcompat::color::Rgba,
    /// `#treeWidgetRundown::item:selected { border-color }`, 1 px round a
    /// selected row.
    pub selection_border: qtcompat::color::Rgba,
    /// `#labelDevice { color }`: the second line's texts.
    pub detail_text: qtcompat::color::Rgba,
    /// `#labelDevice { font-style: italic }`: Flat only.
    pub detail_italic: bool,
    /// `QScrollBar:vertical` and its parts, and `QToolButton` for the
    /// go-to buttons in it.
    pub scroll_bar: crate::scroll_bar::ScrollBarStyle,
    /// The 1 px box round the tree (`QWidget { border-color }` with
    /// `QTreeView { border-width: 1px }`), left, right and bottom, its
    /// bottom corners rounded. Measured on the C++ client it shows in
    /// Curve only (at 100 % and 250 %); `None`: no box, the rows reach the
    /// column's edges.
    pub frame: Option<qtcompat::color::Rgba>,
}

impl Default for TreeColors {
    fn default() -> Self {
        use qtcompat::color::Rgba;
        Self {
            base: Rgba::new(28, 28, 28, 255),
            alternate: Rgba::new(45, 45, 45, 255),
            selection: Rgba::new(0, 255, 0, 32),
            selection_border: Rgba::new(0, 255, 0, 255),
            detail_text: Rgba::new(190, 190, 190, 255),
            detail_italic: true,
            scroll_bar: crate::scroll_bar::ScrollBarStyle::default(),
            frame: None,
        }
    }
}

/// `RundownWidgetHelper::setSelectionHighlight`: the current row of the
/// focused pane, when it is not playing, shows this green on its active
/// strip and down the left of its badge.
pub const CURRENT_HIGHLIGHT: qtcompat::color::Rgba = qtcompat::color::Rgba::new(0, 255, 0, 255);
