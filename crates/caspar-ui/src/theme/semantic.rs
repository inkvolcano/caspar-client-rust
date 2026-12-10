//! The fixed colours of `Common/Global.h` (namespaces `Color` and
//! `Stylesheet`) and the rundown's colour menu (`RundownTreeWidget::colorLookup`).
//!
//! The strings are kept exactly as the C++ writes them, because they are also
//! what a rundown file stores in an item's `<color>` and what `colorLookup`
//! compares against. [`SemanticColor::rgba`] is the parsed value for painting.
//!
//! When caspar-common's port of `Global.h` (work item 3) lands, these strings
//! should become re-exports of its constants; the table and lookup stay here.

use crate::color::Rgba;
use qtcompat::color::from_style_sheet;

/// One entry of `namespace Color`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SemanticColor {
    /// The C++ constant name, e.g. `SKY_BLUE_COLOR`.
    pub constant: &'static str,
    /// The stored value, e.g. `rgba(70, 150, 210, 112)`.
    pub value: &'static str,
}

impl SemanticColor {
    /// The colour. Every constant in Global.h parses; `Transparent` is
    /// transparent black.
    pub fn rgba(self) -> Rgba {
        from_style_sheet(self.value).unwrap_or(Rgba::new(0, 0, 0, 0))
    }
}

macro_rules! colors {
    ($($name:ident = $value:literal;)*) => {
        $(#[doc = concat!("`Color::", stringify!($name), "`: ", $value, ".")]
        pub const $name: SemanticColor = SemanticColor { constant: stringify!($name), value: $value };)*
        /// Every `Color::` constant, in Global.h order.
        pub const ALL: &[SemanticColor] = &[$($name),*];
    };
}

colors! {
    DEFAULT_ACTIVE_COLOR = "rgba(0, 255, 0, 255)";
    DEFAULT_CONSUMER_COLOR = "rgba(25, 40, 110, 160)";
    DEFAULT_GPI_COLOR = "rgba(220, 120, 30, 128)";
    DEFAULT_GROUP_COLOR = "rgba(50, 100, 200, 128)";
    DEFAULT_AUDIO_COLOR = "rgba(90, 105, 125, 120)";
    DEFAULT_STILL_COLOR = "rgba(200, 170, 40, 128)";
    DEFAULT_MOVIE_COLOR = "rgba(70, 150, 210, 112)";
    DEFAULT_PRINT_COLOR = "rgba(200, 150, 30, 128)";
    DEFAULT_CLEAR_OUTPUT_COLOR = "rgba(200, 85, 85, 100)";
    DEFAULT_COLOR_PRODUCER_COLOR = "rgba(130, 60, 180, 128)";
    DEFAULT_MIXER_COLOR = "rgba(180, 80, 20, 140)";
    DEFAULT_HTTP_COLOR = "rgba(110, 130, 40, 128)";
    DEFAULT_PRODUCER_COLOR = "rgba(50, 160, 50, 128)";
    DEFAULT_TEMPLATE_COLOR = "rgba(40, 150, 140, 128)";
    DEFAULT_SEPARATOR_COLOR = "rgba(150, 25, 25, 160)";
    DEFAULT_AUTOPLAYGATEWAY_COLOR = "rgba(0, 150, 136, 128)";
    DEFAULT_FOCUSGATEWAY_COLOR = "rgba(100, 80, 180, 128)";
    DEFAULT_COMMANDGATEWAY_COLOR = "rgba(180, 100, 40, 128)";
    DEFAULT_STORED_DATA_COLOR = "rgba(120, 70, 30, 140)";
    DEFAULT_SHELLCOMMAND_COLOR = "rgba(70, 80, 95, 150)";
    DEFAULT_TRANSPARENT_COLOR = "Transparent";
    BRIGHT_RED_COLOR = "rgba(220, 50, 50, 128)";
    DARK_RED_COLOR = "rgba(150, 25, 25, 160)";
    SOFT_RED_COLOR = "rgba(200, 85, 85, 100)";
    ROSE_COLOR = "rgba(200, 60, 100, 128)";
    ORANGE_COLOR = "rgba(220, 120, 30, 128)";
    BURNT_ORANGE_COLOR = "rgba(180, 80, 20, 140)";
    PEACH_COLOR = "rgba(220, 160, 100, 100)";
    GOLD_COLOR = "rgba(200, 170, 40, 128)";
    YELLOW_COLOR = "rgba(210, 195, 50, 112)";
    AMBER_COLOR = "rgba(200, 150, 30, 128)";
    GREEN_COLOR = "rgba(50, 160, 50, 128)";
    DARK_GREEN_COLOR = "rgba(30, 110, 30, 150)";
    LIME_COLOR = "rgba(120, 185, 40, 120)";
    OLIVE_COLOR = "rgba(110, 130, 40, 128)";
    TEAL_COLOR = "rgba(40, 150, 140, 128)";
    MINT_COLOR = "rgba(80, 190, 140, 100)";
    BLUE_COLOR = "rgba(50, 100, 200, 128)";
    DARK_BLUE_COLOR = "rgba(30, 60, 150, 150)";
    LIGHT_BLUE_COLOR = "rgba(100, 165, 220, 100)";
    SKY_BLUE_COLOR = "rgba(70, 150, 210, 112)";
    NAVY_COLOR = "rgba(25, 40, 110, 160)";
    CYAN_COLOR = "rgba(40, 180, 200, 112)";
    PURPLE_COLOR = "rgba(130, 60, 180, 128)";
    DARK_PURPLE_COLOR = "rgba(80, 30, 130, 150)";
    LAVENDER_COLOR = "rgba(150, 120, 200, 100)";
    MAGENTA_COLOR = "rgba(180, 50, 150, 128)";
    BROWN_COLOR = "rgba(120, 70, 30, 140)";
    WARM_GRAY_COLOR = "rgba(140, 115, 100, 120)";
    COOL_GRAY_COLOR = "rgba(90, 105, 125, 120)";
    CHARCOAL_COLOR = "rgba(60, 60, 75, 160)";
}

/// `Stylesheet::DEFAULT_BORDER_COLOR`: the components only, for splicing into
/// `rgba(%1)`.
pub const DEFAULT_BORDER_COLOR: &str = "42, 42, 42, 255";

/// The rundown's Colorize menu, grouped as the C++ groups it, with the label
/// the menu shows and the colour it stores. An empty label resets.
pub const MENU: &[(&str, &[(&str, SemanticColor)])] = &[
    (
        "Reds",
        &[
            ("Bright Red", BRIGHT_RED_COLOR),
            ("Dark Red", DARK_RED_COLOR),
            ("Soft Red", SOFT_RED_COLOR),
            ("Rose", ROSE_COLOR),
        ],
    ),
    (
        "Oranges",
        &[
            ("Orange", ORANGE_COLOR),
            ("Burnt Orange", BURNT_ORANGE_COLOR),
            ("Peach", PEACH_COLOR),
        ],
    ),
    (
        "Yellows",
        &[
            ("Gold", GOLD_COLOR),
            ("Yellow", YELLOW_COLOR),
            ("Amber", AMBER_COLOR),
        ],
    ),
    (
        "Greens",
        &[
            ("Green", GREEN_COLOR),
            ("Dark Green", DARK_GREEN_COLOR),
            ("Lime", LIME_COLOR),
            ("Olive", OLIVE_COLOR),
            ("Teal", TEAL_COLOR),
            ("Mint", MINT_COLOR),
        ],
    ),
    (
        "Blues",
        &[
            ("Blue", BLUE_COLOR),
            ("Dark Blue", DARK_BLUE_COLOR),
            ("Light Blue", LIGHT_BLUE_COLOR),
            ("Sky Blue", SKY_BLUE_COLOR),
            ("Navy", NAVY_COLOR),
            ("Cyan", CYAN_COLOR),
        ],
    ),
    (
        "Purples",
        &[
            ("Purple", PURPLE_COLOR),
            ("Dark Purple", DARK_PURPLE_COLOR),
            ("Lavender", LAVENDER_COLOR),
            ("Magenta", MAGENTA_COLOR),
        ],
    ),
    (
        "Neutrals & Browns",
        &[
            ("Brown", BROWN_COLOR),
            ("Warm Gray", WARM_GRAY_COLOR),
            ("Cool Gray", COOL_GRAY_COLOR),
            ("Charcoal", CHARCOAL_COLOR),
        ],
    ),
];

fn menu_entries() -> impl Iterator<Item = (&'static str, SemanticColor)> {
    MENU.iter().flat_map(|(_, entries)| entries.iter().copied())
}

/// `colorLookup(label, false)`: the stored colour for a menu label, or "" (the
/// Reset entry and anything unknown).
pub fn color_for_label(label: &str) -> &'static str {
    menu_entries()
        .find(|(name, _)| *name == label)
        .map_or("", |(_, c)| c.value)
}

/// `colorLookup(stored, true)`: the menu label for a stored colour, or "".
///
/// The comparison is on the exact string, as in the C++. Several constants
/// share a value (Dark Red is the separator default, Orange the GPI default);
/// the first menu entry wins, as the C++ `if/else` chain does.
pub fn label_for_color(stored: &str) -> &'static str {
    menu_entries()
        .find(|(_, c)| c.value == stored)
        .map_or("", |(name, _)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_constant_parses() {
        assert_eq!(ALL.len(), 51);
        for c in ALL {
            assert!(
                from_style_sheet(c.value).is_some(),
                "{} = {}",
                c.constant,
                c.value
            );
        }
        assert_eq!(DEFAULT_TRANSPARENT_COLOR.rgba(), Rgba::new(0, 0, 0, 0));
        assert_eq!(SKY_BLUE_COLOR.rgba(), Rgba::new(70, 150, 210, 112));
    }

    #[test]
    fn menu_round_trips_by_label() {
        let mut count = 0;
        for (label, c) in menu_entries() {
            assert_eq!(color_for_label(label), c.value);
            assert_eq!(label_for_color(c.value), label);
            count += 1;
        }
        assert_eq!(count, 30);
        assert_eq!(color_for_label("Reset"), "");
        assert_eq!(label_for_color(DEFAULT_TRANSPARENT_COLOR.value), "");
    }

    #[test]
    fn defaults_that_share_a_menu_colour_show_its_label() {
        assert_eq!(label_for_color(DEFAULT_SEPARATOR_COLOR.value), "Dark Red");
        assert_eq!(label_for_color(DEFAULT_GROUP_COLOR.value), "Blue");
        // Exact string: a stored colour written differently has no label.
        assert_eq!(label_for_color("rgba(50,100,200,128)"), "");
    }
}
