//! The three themes of `Widgets/Stylesheets` (Curve, Flat, Light) as egui
//! visuals, the Open Sans fonts `Shell/Main.cpp` loads, the font size setting,
//! and the fixed colours the panels paint with.
//!
//! The theme is not copied out by hand: the original stylesheet files are
//! embedded unchanged (`assets/stylesheets/<Theme>/`) and parsed by [`qss`], in
//! the order `loadStyleSheets` concatenates them (Default, Extended, then the
//! platform file). [`Palette`] is derived from those rules, and a panel that
//! needs a colour the palette does not carry asks the [`Theme::stylesheet`] for
//! the rule the original wrote for its widget (`#treeWidgetRundown::item:selected`).
//!
//! Qt gradients (Curve and Light buttons and tabs) have no egui widget fill;
//! visuals use the colour in the middle of the gradient, which is the pixel
//! the oracle samples from Qt, and [`paint_fill`] draws the real gradient for
//! panels that paint by hand.
//!
//! High DPI: Qt 6 always scales by the screen's device pixel ratio with the
//! `PassThrough` rounding policy (Main.cpp leaves the Qt 5 attribute commented
//! out), so a `font-size: 12px` is 12 logical pixels. eframe sets egui's
//! `pixels_per_point` to the same OS scale factor, and an egui font size is
//! the em size in points, so sizes carry over one to one. egui's own
//! Ctrl +/- zoom is switched off: the original has no zoom, and those keys
//! belong to the shortcut table.

pub mod channel;
pub mod chrome;
pub mod cleartype;
pub mod contrast;
pub mod controls;
pub mod high_contrast;
pub mod menu_chrome;
pub mod qss;
pub mod semantic;
pub mod states;

use crate::color::ToColor32;
use eframe::egui::{
    self, epaint, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect,
    Stroke, TextStyle,
};
use std::sync::{Arc, OnceLock};

use crate::color::Rgba;
use qss::{Fill, Stylesheet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
/// The three themes the original ships.
pub enum Theme {
    /// `Curve`.
    Curve,
    /// `Flat`.
    Flat,
    /// `Light`.
    Light,
}

/// The platform file `loadStyleSheets` appends for this build.
pub const PLATFORM: &str = if cfg!(windows) {
    "Windows"
} else if cfg!(target_os = "macos") {
    "Mac"
} else {
    "Linux"
};

macro_rules! sheet {
    ($theme:literal, $file:literal) => {
        include_str!(concat!(
            "../assets/stylesheets/",
            $theme,
            "/",
            $file,
            ".css"
        ))
    };
}

/// The original stylesheet text of a theme for a platform, as
/// `(Default, Extended, platform)`. Light has no Mac or Linux file in the
/// original, so nothing is appended there, as with Qt's failed `QFile::open`.
pub fn sources(theme: Theme, platform: &str) -> [&'static str; 3] {
    let platform_file = match (theme, platform) {
        (Theme::Curve, "Windows") => sheet!("Curve", "Windows"),
        (Theme::Curve, "Mac") => sheet!("Curve", "Mac"),
        (Theme::Curve, "Linux") => sheet!("Curve", "Linux"),
        (Theme::Flat, "Windows") => sheet!("Flat", "Windows"),
        (Theme::Flat, "Mac") => sheet!("Flat", "Mac"),
        (Theme::Flat, "Linux") => sheet!("Flat", "Linux"),
        (Theme::Light, "Windows") => sheet!("Light", "Windows"),
        _ => "",
    };
    match theme {
        Theme::Curve => [
            sheet!("Curve", "Default"),
            sheet!("Curve", "Extended"),
            platform_file,
        ],
        Theme::Flat => [
            sheet!("Flat", "Default"),
            sheet!("Flat", "Extended"),
            platform_file,
        ],
        Theme::Light => [
            sheet!("Light", "Default"),
            sheet!("Light", "Extended"),
            platform_file,
        ],
    }
}

impl Theme {
    /// The names Settings offers and stores in the `Theme` row.
    pub const ALL: [Theme; 3] = [Theme::Curve, Theme::Flat, Theme::Light];

    /// The name Settings shows and stores.
    pub fn name(self) -> &'static str {
        match self {
            Theme::Curve => "Curve",
            Theme::Flat => "Flat",
            Theme::Light => "Light",
        }
    }

    /// The `Theme` row. The C++ loads `:/Appearances/Stylesheets/<Theme>/...`
    /// and a name with no folder loads no stylesheet at all, leaving Qt's own
    /// look; there is no "Qt look" here, so anything unknown is Flat, the
    /// default a new database gets.
    pub fn from_config(value: &str) -> Theme {
        match value {
            "Curve" => Theme::Curve,
            "Light" => Theme::Light,
            _ => Theme::Flat,
        }
    }

    /// The theme's stylesheet for this platform, parsed once.
    pub fn stylesheet(self) -> &'static Stylesheet {
        static SHEETS: [OnceLock<Stylesheet>; 3] =
            [OnceLock::new(), OnceLock::new(), OnceLock::new()];
        SHEETS[self as usize].get_or_init(|| Self::stylesheet_for(self, PLATFORM))
    }

    /// The stylesheet as another platform's build would load it.
    pub fn stylesheet_for(self, platform: &str) -> Stylesheet {
        let mut sheet = Stylesheet::default();
        for text in sources(self, platform) {
            sheet.append(text);
        }
        sheet
    }

    /// The palette to paint with: the OS high-contrast colours while they
    /// are on ([`high_contrast::palette`]), otherwise the theme's.
    pub fn effective_palette(self) -> Palette {
        high_contrast::palette().unwrap_or_else(|| self.palette())
    }

    /// What the theme gives the About box: `#labelApplicationVersion
    /// { font-size }` from its style sheets (13 px, 14 px in Flat on Linux),
    /// the window's font where none is set.
    pub fn about_style(
        self,
        ctx: &egui::Context,
    ) -> caspar_panel_settings::info_dialogs::AboutStyle {
        let body = TextStyle::Body.resolve(&ctx.global_style()).size;
        caspar_panel_settings::info_dialogs::AboutStyle {
            version_px: self
                .stylesheet()
                .px("#labelApplicationVersion", "font-size")
                .unwrap_or(body),
        }
    }

    /// The rundown's tab row as the theme's style sheets lay it out
    /// (`#tabWidgetRundown QTabBar::tab` over `QTabBar::tab`, the platform
    /// file's rules included): Flat 22 px on Linux (its `margin-top: -2px;
    /// margin-bottom: -1px`), Curve and Light 27 px with their borders and
    /// 4 px under an unselected title.
    pub fn rundown_tab_row(self) -> caspar_panel_rundown::palette::TabRowMetrics {
        rundown_tab_row(self.stylesheet())
    }

    /// The rundown tree's colours (`#treeWidgetRundown` and its selection,
    /// the alternate rows, the detail labels), read from the theme's
    /// stylesheets; the OS high-contrast colours while they are on.
    pub fn rundown_tree_colors(self) -> caspar_panel_rundown::palette::TreeColors {
        use caspar_panel_rundown::palette::TreeColors;
        let q = |c: Rgba| qtcompat::color::Rgba::new(c.r, c.g, c.b, c.a);
        if let Some(p) = high_contrast::palette() {
            return TreeColors {
                base: q(p.base),
                alternate: q(p.base),
                selection: q(p.selection),
                selection_border: q(p.selected_text),
                detail_text: q(p.text),
                detail_italic: false,
                scroll_bar: caspar_panel_rundown::scroll_bar::ScrollBarStyle {
                    border_left: Some(q(p.border)),
                    page: (q(p.base), q(p.base)),
                    handle: (q(p.text), q(p.text)),
                    handle_border: q(p.base),
                    button_fill: (q(p.base), q(p.base)),
                    button_border: q(p.text),
                    button_hover: q(p.selection),
                    ..Default::default()
                },
                frame: None,
            };
        }
        let sheet = self.stylesheet();
        let flat = TreeColors::default();
        let or = |c: Option<Rgba>, d: qtcompat::color::Rgba| c.map_or(d, q);
        TreeColors {
            base: or(
                mid(sheet, &["#treeWidgetRundown"], "background-color"),
                flat.base,
            ),
            alternate: or(
                sheet.color("QWidget", "alternate-background-color"),
                flat.alternate,
            ),
            selection: or(
                mid(
                    sheet,
                    &["#treeWidgetRundown::item:selected"],
                    "background-color",
                ),
                flat.selection,
            ),
            selection_border: or(
                sheet.color("#treeWidgetRundown::item:selected", "border-color"),
                flat.selection_border,
            ),
            detail_text: or(sheet.color("#labelDevice", "color"), flat.detail_text),
            detail_italic: sheet.get("#labelDevice", "font-style") == Some("italic"),
            scroll_bar: rundown_scroll_bar(sheet, self.palette()),
            // Curve's tree is boxed in `QWidget`'s border colour; Light's
            // and Flat's rows reach the column's edges (measured on the
            // C++ client, item 377 leftovers).
            frame: match self {
                Theme::Curve => sheet.color("QWidget", "border-color").map(q),
                Theme::Flat | Theme::Light => None,
            },
        }
    }

    /// The fill of a panel's selected tab where the theme gives that panel's
    /// tab widget its own (`#tabWidgetClock QTabBar::tab { background-color:
    /// transparent }` in Flat), or `None` where it takes the shared tab rule.
    /// Flat draws most single-tab panels' titles as plain text this way.
    pub fn panel_tab_fill(self, panel_id: &str) -> Option<Rgba> {
        type Fills = std::collections::HashMap<(Theme, &'static str), Option<Rgba>>;
        // Asked for every panel tab on every frame: worked out from the
        // stylesheet once per theme and panel.
        static FILLS: std::sync::Mutex<Option<Fills>> = std::sync::Mutex::new(None);
        let name = panel_tab_widget(panel_id)?;
        let mut fills = FILLS.lock().unwrap_or_else(|e| e.into_inner());
        *fills
            .get_or_insert_with(Fills::new)
            .entry((self, name))
            .or_insert_with(|| self.panel_tab_fill_uncached(name))
    }

    fn panel_tab_fill_uncached(self, name: &str) -> Option<Rgba> {
        let sheet = self.stylesheet();
        [
            format!("#{name} QTabBar::tab:selected"),
            format!("#{name} QTabBar::tab"),
        ]
        .iter()
        .find_map(|selector| sheet.fill(selector, "background-color"))
        .map(|fill| fill.representative())
    }

    /// The background of a panel's page, under its tab bar, where the theme
    /// gives that page its own (`#tabServer, #tabActivity, #tabBanks {
    /// background-color }`: 35 in Flat, against the window's 45). `None`
    /// where the page is the window's colour.
    pub fn panel_page_fill(self, panel_id: &str) -> Option<Rgba> {
        let page = panel_tab_widget(panel_id)?.replacen("tabWidget", "tab", 1);
        self.stylesheet()
            .fill(&format!("#{page}"), "background-color")
            .map(|fill| fill.representative())
            .filter(|fill| fill.a > 0)
    }

    /// The frame round each panel and the shape of its tab, where the theme
    /// draws one (Curve and Light); `None` for Flat, whose pane border is
    /// transparent but for the blue line under the tab bar, and while the OS
    /// high-contrast colours are on.
    pub fn pane_frame(self) -> Option<PaneFrame> {
        if high_contrast::palette().is_some() {
            return None;
        }
        // Asked for every panel on every frame.
        static FRAMES: [OnceLock<Option<PaneFrame>>; 3] =
            [OnceLock::new(), OnceLock::new(), OnceLock::new()];
        *FRAMES[self as usize].get_or_init(|| PaneFrame::from_stylesheet(self.stylesheet()))
    }

    /// The theme's colours, read from its stylesheets.
    pub fn palette(self) -> Palette {
        static PALETTES: [OnceLock<Palette>; 3] =
            [OnceLock::new(), OnceLock::new(), OnceLock::new()];
        *PALETTES[self as usize].get_or_init(|| Palette::from_stylesheet(self.stylesheet()))
    }
}

/// The object name of the `QTabWidget` that holds each panel in the
/// original (its `.ui` file, or the code that builds it), by panel registry
/// id.
pub const PANEL_TAB_WIDGETS: [(&str, &str); 15] = [
    ("AudioLevels", "tabWidgetAudioLevels"),
    ("Preview", "tabWidgetPreview"),
    ("Library", "tabWidgetLibrary"),
    ("ServerStatus", "tabWidgetServer"),
    ("Activity", "tabWidgetActivity"),
    ("TriggerBanks", "tabWidgetBanks"),
    ("Clock", "tabWidgetClock"),
    ("Live", "tabWidgetLive"),
    ("NDI", "tabWidgetNdi"),
    ("Performance", "tabWidgetPerformance"),
    ("HttpLog", "tabWidgetHttpLog"),
    ("Sheets", "tabWidgetSheets"),
    ("Inspector", "tabWidgetInspector"),
    ("Rundown", "tabWidgetRundown"),
    ("Action", "tabWidgetAction"),
];

/// Where panel `panel_id` is in [`PANEL_TAB_WIDGETS`].
pub fn panel_tab_index(panel_id: &str) -> Option<usize> {
    PANEL_TAB_WIDGETS.iter().position(|(id, _)| *id == panel_id)
}

/// The object name of the `QTabWidget` that holds a panel in the original,
/// by panel registry id ([`PANEL_TAB_WIDGETS`]).
pub fn panel_tab_widget(panel_id: &str) -> Option<&'static str> {
    panel_tab_index(panel_id).map(|i| PANEL_TAB_WIDGETS[i].1)
}

/// Curve's and Light's panel frame: `QTabWidget::pane` is a 1 px box with
/// 2 px rounded corners, its top edge (`top: -1px`) the line the tabs stand
/// on, and `QTabBar::tab` is boxed in the same way with rounded top corners,
/// the selected one open at the bottom so it joins its pane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaneFrame {
    /// `QTabWidget::pane { border-color }`.
    pub border: Rgba,
    /// `QTabWidget::pane { border-radius }`.
    pub radius: u8,
    /// `QTabBar::tab { border-color }`.
    pub tab_border: Rgba,
    /// `QTabBar::tab { border-top-left-radius }`.
    pub tab_radius: u8,
    /// A tab's width beside its title: `padding-left`, `padding-right` and
    /// the two 1 px borders of `QTabBar::tab`.
    pub tab_extra_width: f32,
}

impl PaneFrame {
    /// The frame a stylesheet draws; `None` where its pane border is
    /// transparent or has no width.
    pub fn from_stylesheet(sheet: &Stylesheet) -> Option<PaneFrame> {
        const PANE: &str = "QTabWidget::pane";
        const TAB: &str = "QTabBar::tab";
        let border = sheet.color(PANE, "border-color").filter(|c| c.a > 0)?;
        if sheet.px(PANE, "border-width").unwrap_or(0.0) <= 0.0
            || sheet
                .get(PANE, "border-style")
                .is_some_and(|s| s.trim() == "none")
        {
            return None;
        }
        let px = |selector: &str, property: &str| {
            sheet
                .px(selector, property)
                .map_or(0, |r| r.clamp(0.0, 255.0) as u8)
        };
        Some(PaneFrame {
            border,
            radius: px(PANE, "border-radius"),
            tab_border: sheet.color(TAB, "border-color").unwrap_or(border),
            tab_radius: px(TAB, "border-top-left-radius"),
            tab_extra_width: sheet.px(TAB, "padding-left").unwrap_or(0.0)
                + sheet.px(TAB, "padding-right").unwrap_or(0.0)
                + 2.0 * sheet.px(TAB, "border-width").unwrap_or(0.0),
        })
    }

    /// Draws the box round a tab body below its tab bar `bar`: `body` is
    /// the whole body. Only the sides and the bottom: the top edge is the
    /// line [`crate::dock::PanelFrame::paint`] draws along the bar's last
    /// pixel row, which leaves the selected tab open into its pane. Drawn over the panel, as Qt draws a
    /// widget's border over its contents' edge.
    pub fn paint(&self, painter: &egui::Painter, bar: Rect, body: Rect) {
        let rect = Rect::from_min_max(
            Pos2::new(body.left(), bar.bottom() - 1.0),
            Pos2::new(body.right(), body.bottom()),
        );
        let clip = Rect::from_min_max(Pos2::new(rect.left(), bar.bottom()), rect.max);
        painter.with_clip_rect(clip).rect_stroke(
            rect,
            CornerRadius::same(self.radius),
            Stroke::new(1.0, self.border.to_color32()),
            egui::StrokeKind::Inside,
        );
    }
}

/// The colours one theme paints with, each read from the rule named beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// Light is the only theme on a light background.
    pub dark: bool,
    /// `QWidget { background-color }`: panels and the window.
    pub window: Rgba,
    /// `QTreeWidget { background-color }`: lists, trees and text fields.
    pub base: Rgba,
    /// `QTreeWidget { border-color }`.
    pub border: Rgba,
    /// `QWidget { color }`.
    pub text: Rgba,
    /// `QTabBar::tab:!selected { color }`: unselected tabs and menu bar items.
    pub text_dim: Rgba,
    /// `QWidget:disabled { color }`.
    pub disabled: Rgba,
    /// The highlight: `QPushButton:hover { border-color }` where a theme hovers
    /// with its own colour (Flat's blue), else the selection colour, opaque.
    pub accent: Rgba,
    /// `QTreeWidget::item:selected { background-color }`: selected rows.
    pub selection: Rgba,
    /// `QPushButton { background-color }` (gradient middle).
    pub button: Rgba,
    /// `QPushButton:hover { background-color }` (gradient middle; Flat
    /// keeps the plain fill).
    pub button_hover: Rgba,
    /// `QPushButton:pressed { background-color }`, as the cascade gives it.
    pub button_pressed: Rgba,
    /// `QPushButton:hover { border-color }`.
    pub button_hover_border: Rgba,
    /// The border of a pressed `QPushButton` (`:pressed` also holds
    /// `:hover`, so Flat's blue).
    pub button_pressed_border: Rgba,
    /// `QMenu { background-color }`.
    pub menu: Rgba,
    /// `QTabBar::tab { background-color }` (gradient middle).
    pub tab: Rgba,
    /// `QTabBar::tab:selected { background-color }` (gradient middle).
    pub tab_selected: Rgba,
    /// The line under a tab bar (`QTabWidget::pane { border-top-color }`).
    pub pane_line: Rgba,
    /// `QScrollBar::handle:vertical { background-color }`.
    pub scroll_handle: Rgba,
    /// `QDialog { background-color }`.
    pub dialog: Rgba,
    /// `QMenu::item:selected { background-color }`.
    pub menu_selection: Rgba,
    /// `QLineEdit { background-color }`.
    pub line_edit: Rgba,
    /// Links: the accent, mixed toward the text colour until it reads as
    /// text on dialogs (WCAG AA). The original paints links in Qt's default
    /// link blue, which no stylesheet sets.
    pub link: Rgba,
    /// `QTreeWidget::item:selected { color }`: text on the selection, the
    /// selected tab and the highlighted menu entry.
    pub selected_text: Rgba,
    /// `QWidget { border-radius }`: 2 px in Curve and Light, square in Flat.
    pub radius: u8,
    /// Flat's tabs: `QTabBar::tab` has no border width, so no tab is boxed,
    /// and `QTabWidget::pane` (`top: -1px`, transparent but for its blue top
    /// edge) lays its line under every tab, the selected one too.
    pub flat_tabs: bool,
    /// The OS high-contrast colours ([`high_contrast`]), not a theme's.
    pub high_contrast: bool,
    /// The panels' `QTabWidget` geometry from `QTabBar::tab` and
    /// `QTabWidget::pane`.
    pub tabs: TabGeometry,
    /// Each panel's tab, as [`PANEL_TAB_WIDGETS`] lists them: some themes
    /// give a panel's tab widget its own padding.
    pub panel_tabs: [TabGeometry; PANEL_TAB_WIDGETS.len()],
}

/// How big a theme makes a panel's `QTabWidget` parts, in px at 100 %, read
/// from its `QTabBar::tab` and `QTabWidget::pane` rules as Qt's style sheet
/// style sizes a panel's one tab, which is always the selected one: the
/// panel's own `#tabWidget… QTabBar::tab:selected` and `#tabWidget…
/// QTabBar::tab` rules first (an id beats a pseudo-class), then the shared
/// `QTabBar::tab:selected` and `QTabBar::tab`. The tab's height is its
/// text's or `min-height`, whichever is more, plus padding and border.
/// Checked against Qt 6 at 9 to 24 px fonts (deep review batch 14): Flat's
/// bar is 22 px up to 12 px text (`min-height: 17px`), Curve's 24 on Linux
/// and macOS (`min-height: 18px` in the platform file, 2 + 3 padding, a 1 px
/// top border and none at the bottom, `:selected`), and 26 for the HTTP
/// log, whose tab widget keeps the shared `:selected` 5 px bottom padding.
/// Light's sheet has Curve's numbers (the C++ CMake build does not ship it,
/// so its window falls back to Fusion there).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabGeometry {
    /// `padding-left` and `padding-right` of the tab.
    pub pad_x: [u8; 2],
    /// `padding-top` and `padding-bottom` of the tab.
    pub pad_y: [u8; 2],
    /// The tab's `border-left-width` and `border-right-width`.
    pub border_x: [u8; 2],
    /// The tab's `border-top-width` and `border-bottom-width`.
    pub border_y: [u8; 2],
    /// The tab's `min-height`: its contents are never shorter.
    pub min_height: u8,
    /// `QTabWidget::pane { border-width }`: the frame round the page.
    pub pane: u8,
}

impl TabGeometry {
    /// Flat's: what a sheet without the rules gets too.
    pub const FLAT: TabGeometry = TabGeometry {
        pad_x: [10, 10],
        pad_y: [2, 3],
        border_x: [0, 0],
        border_y: [0, 0],
        min_height: 17,
        pane: 1,
    };

    /// Read from a theme's rules for the panel whose `QTabWidget` is named
    /// `tab_widget` (`tabWidgetClock`), or for any panel when `None`.
    pub fn from_stylesheet(sheet: &Stylesheet, tab_widget: Option<&str>) -> TabGeometry {
        let own = tab_widget.map(|name| {
            [
                format!("#{name} QTabBar::tab:selected"),
                format!("#{name} QTabBar::tab"),
            ]
        });
        let shared = ["QTabBar::tab:selected", "QTabBar::tab"];
        // The first rule, most specific first, that sets `property` or its
        // shorthand.
        let px = |property: &str, shorthand: &str, or: u8| {
            own.iter()
                .flatten()
                .map(String::as_str)
                .chain(shared)
                .find_map(|selector| {
                    sheet
                        .px(selector, property)
                        .or_else(|| sheet.px(selector, shorthand))
                })
                .map_or(or, |v| v.clamp(0.0, 255.0) as u8)
        };
        let flat = TabGeometry::FLAT;
        let border = |side: &str| px(&format!("border-{side}-width"), "border-width", 0);
        TabGeometry {
            pad_x: [
                px("padding-left", "padding", flat.pad_x[0]),
                px("padding-right", "padding", flat.pad_x[1]),
            ],
            pad_y: [
                px("padding-top", "padding", flat.pad_y[0]),
                px("padding-bottom", "padding", flat.pad_y[1]),
            ],
            border_x: [border("left"), border("right")],
            border_y: [border("top"), border("bottom")],
            min_height: px("min-height", "min-height", 0),
            pane: sheet
                .px("QTabWidget::pane", "border-width")
                .map_or(flat.pane, |v| v.clamp(0.0, 255.0) as u8),
        }
    }

    /// The tab bar's height for text `font_px` high: Qt's font height (its
    /// rounded ascent and descent, 17 px at 12 px) or `min-height`, plus
    /// padding and border.
    pub fn bar_height(&self, font_px: f32) -> f32 {
        let qt_font_height = (font_px * 1.0688).round() + (font_px * 0.293).round();
        let sum = |pair: [u8; 2]| f32::from(pair[0]) + f32::from(pair[1]);
        qt_font_height.max(f32::from(self.min_height)) + sum(self.pad_y) + sum(self.border_y)
    }

    /// What a tab adds to its text's width.
    pub fn tab_extra_width(&self) -> f32 {
        let sum = |pair: [u8; 2]| f32::from(pair[0]) + f32::from(pair[1]);
        sum(self.pad_x) + sum(self.border_x)
    }
}

/// The middle colour of a rule's brush, or transparent where the rule sets none.
/// The rundown tree's `QScrollBar:vertical` from the theme's style sheet,
/// and `QToolButton` for the go-to buttons in it (item 377).
fn rundown_scroll_bar(
    sheet: &Stylesheet,
    palette: Palette,
) -> caspar_panel_rundown::scroll_bar::ScrollBarStyle {
    use caspar_panel_rundown::scroll_bar::ScrollBarStyle;
    let q = |c: Rgba| qtcompat::color::Rgba::new(c.r, c.g, c.b, c.a);
    // A vertical bar's brushes run across it (x1:0 to x2:1): left, right.
    let across = |f: Fill| (q(f.at(0.0)), q(f.at(1.0)));
    let flat = ScrollBarStyle::default();
    let bar = "QScrollBar:vertical";
    let handle = "QScrollBar::handle:vertical";
    let page = "QScrollBar::add-page:vertical";
    let width_of = |selector: &str, side: &str| {
        sheet
            .px(selector, &format!("border-{side}-width"))
            .or_else(|| sheet.px(selector, "border-width"))
            .unwrap_or(0.0)
    };
    let left_border = |selector: &str| {
        (width_of(selector, "left") > 0.0)
            .then(|| sheet.color(selector, "border-color").map(q))
            .flatten()
    };
    let button = sheet.fill("QToolButton", "background-color");
    // `y1:1, y2:0`: the first stop is at the bottom.
    let button_fill = button.map_or(flat.button_fill, |f| match &f {
        Fill::Linear { start, end, .. } if start[1] > end[1] => (q(f.at(1.0)), q(f.at(0.0))),
        _ => (q(f.at(0.0)), q(f.at(1.0))),
    });
    let button_border = sheet
        .color("QToolButton", "border-color")
        .map_or_else(|| q(palette.border), q);
    ScrollBarStyle {
        width: sheet.px(bar, "width").unwrap_or(flat.width),
        border_left: left_border(bar),
        page: sheet
            .fill(page, "background-color")
            .or_else(|| sheet.fill(bar, "background-color"))
            .map_or(flat.page, across),
        page_border_left: left_border(page),
        handle: sheet
            .fill(handle, "background-color")
            .map_or(flat.handle, across),
        handle_border: sheet
            .color(handle, "border-color")
            .map_or(flat.handle_border, q),
        handle_border_width: [
            width_of(handle, "top"),
            width_of(handle, "right"),
            width_of(handle, "bottom"),
            width_of(handle, "left"),
        ],
        handle_radius: sheet.px(handle, "border-radius").unwrap_or(0.0),
        handle_min: sheet.px(handle, "min-height").unwrap_or(flat.handle_min),
        button_fill,
        button_border,
        button_hover: sheet
            .color("QToolButton:hover", "border-color")
            .map_or(button_border, q),
    }
}

fn mid(sheet: &Stylesheet, selectors: &[&str], property: &str) -> Option<Rgba> {
    selectors
        .iter()
        .find_map(|s| sheet.fill(s, property))
        .map(|f| f.representative())
}

impl Palette {
    /// Sets [`Palette::link`] from the accent and the dialog background.
    pub fn with_readable_link(mut self) -> Palette {
        let c = |c: Rgba| [c.r, c.g, c.b, c.a];
        let shown = caspar_common::contrast::over(c(self.dialog), c(self.window));
        let [r, g, b, _] =
            caspar_common::contrast::adjusted(c(self.accent), shown, contrast::AA_TEXT);
        self.link = Rgba::opaque(r, g, b);
        self
    }

    /// Derives the palette from a theme's rules. Every theme's sheets set all
    /// of these; the fallbacks only matter for a sheet edited by hand.
    pub fn from_stylesheet(sheet: &Stylesheet) -> Palette {
        let transparent = Rgba::new(0, 0, 0, 0);
        let window =
            mid(sheet, &["QWidget"], "background-color").unwrap_or(Rgba::opaque(45, 45, 45));
        let text = sheet
            .color("QWidget", "color")
            .unwrap_or(Rgba::opaque(255, 255, 255));
        let base = mid(sheet, &["QTreeWidget"], "background-color").unwrap_or(window);
        let border = sheet
            .first(&["QTreeWidget", "QLineEdit", "QWidget"], "border-color")
            .and_then(qtcompat::color::from_style_sheet)
            .unwrap_or(transparent);
        let hover = sheet
            .color("QPushButton:hover", "border-color")
            .unwrap_or(border);
        let selection = mid(sheet, &["QTreeWidget::item:selected"], "background-color");
        // Flat highlights with its blue hover border; Curve and Light hover with
        // the plain border and highlight only through the selection colour.
        let accent = if hover != border {
            hover
        } else {
            selection.map_or(hover, |s| Rgba::opaque(s.r, s.g, s.b))
        };
        let pane_line = sheet
            .color("QTabWidget::pane", "border-top-color")
            .or_else(|| sheet.color("QTabWidget::pane", "border-color"))
            .unwrap_or(border);
        let lightness = u32::from(window.r) + u32::from(window.g) + u32::from(window.b);
        // A push button's fill (gradient middle) and border in a state, by
        // Qt's cascade (`states`).
        let push = |state: states::State| {
            let look = states::look(sheet, states::Kind::PushButton, state);
            (look.background.map(|f| f.representative()), look.border)
        };
        Palette {
            dark: lightness < 3 * 128,
            window,
            base,
            border,
            text,
            text_dim: sheet
                .color("QTabBar::tab:!selected", "color")
                .unwrap_or(text),
            disabled: sheet.color("QWidget:disabled", "color").unwrap_or(text),
            accent,
            selection: selection.unwrap_or(accent),
            button: mid(sheet, &["QPushButton"], "background-color").unwrap_or(window),
            button_hover: push(states::State::NORMAL.hovered()).0.unwrap_or(window),
            button_pressed: push(states::State::NORMAL.pressed()).0.unwrap_or(window),
            button_hover_border: hover,
            button_pressed_border: push(states::State::NORMAL.pressed()).1.unwrap_or(hover),
            menu: mid(sheet, &["QMenu"], "background-color").unwrap_or(window),
            tab: mid(sheet, &["QTabBar::tab"], "background-color").unwrap_or(transparent),
            tab_selected: mid(sheet, &["QTabBar::tab:selected"], "background-color")
                .unwrap_or(window),
            pane_line,
            scroll_handle: mid(sheet, &["QScrollBar::handle:vertical"], "background-color")
                .unwrap_or(border),
            dialog: mid(sheet, &["QDialog"], "background-color").unwrap_or(window),
            menu_selection: mid(sheet, &["QMenu::item:selected"], "background-color")
                .unwrap_or(accent),
            line_edit: mid(sheet, &["QLineEdit"], "background-color").unwrap_or(base),
            link: Rgba::opaque(0, 0, 0),
            selected_text: sheet
                .color("QTreeWidget::item:selected", "color")
                .unwrap_or(text),
            radius: sheet
                .px("QWidget", "border-radius")
                .map_or(0, |r| r.clamp(0.0, 255.0) as u8),
            flat_tabs: sheet.px("QTabBar::tab", "border-width").unwrap_or(0.0) <= 0.0
                && sheet
                    .color("QTabWidget::pane", "border-color")
                    .is_none_or(|c| c.a == 0),
            high_contrast: false,
            tabs: TabGeometry::from_stylesheet(sheet, None),
            panel_tabs: PANEL_TAB_WIDGETS
                .map(|(_, name)| TabGeometry::from_stylesheet(sheet, Some(name))),
        }
        .with_readable_link()
    }

    /// How much a disabled egui widget is faded: so far that text in the
    /// theme's colour on the window reads as `QWidget:disabled { color }`
    /// does in the original. egui fades a disabled widget as a whole, where
    /// Qt changes only its text and makes its fill transparent; the
    /// `caspar_widgets` controls undo the fade and paint Qt's disabled look
    /// exactly (see DIFFERENCES.md).
    ///
    /// Under high contrast the disabled colour is a system colour of its
    /// own (High Contrast White's GrayText is a dark red), not a dimmed
    /// text colour, so no fade reaches it: egui's own 0.5 keeps disabled
    /// entries visibly dimmer than enabled ones.
    pub fn disabled_alpha(&self) -> f32 {
        if self.high_contrast {
            return 0.5;
        }
        let channel = |text: u8, disabled: u8, window: u8| {
            let span = f32::from(text) - f32::from(window);
            (span.abs() > 8.0).then(|| (f32::from(disabled) - f32::from(window)) / span)
        };
        let parts: Vec<f32> = [
            channel(self.text.r, self.disabled.r, self.window.r),
            channel(self.text.g, self.disabled.g, self.window.g),
            channel(self.text.b, self.disabled.b, self.window.b),
        ]
        .into_iter()
        .flatten()
        .collect();
        if parts.is_empty() {
            return 0.5;
        }
        (parts.iter().sum::<f32>() / parts.len() as f32).clamp(0.2, 1.0)
    }

    /// egui's visuals for the theme.
    pub fn visuals(&self) -> egui::Visuals {
        let c = |c: Rgba| c.to_color32();
        let mut v = if self.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        // Qt's raster engine blends glyph coverage linearly in every theme;
        // egui's dark default (2c - c^2) draws Open Sans visibly heavier than
        // the original on the dark themes.
        v.text_options.color_transfer_function = epaint::FontColorTransferFunction::Off;
        v.text_options.font_hinting = FONT_HINTING;
        v.override_text_color = Some(c(self.text));
        v.weak_text_color = Some(c(self.text_dim));
        v.panel_fill = c(self.window);
        v.window_fill = c(self.dialog);
        v.window_stroke = Stroke::new(1.0, c(self.border));
        v.extreme_bg_color = c(self.base);
        v.text_edit_bg_color = Some(c(self.line_edit));
        v.faint_bg_color = c(self.window);
        v.selection.bg_fill = c(self.selection);
        v.selection.stroke = Stroke::new(1.0, c(self.selected_text));
        v.hyperlink_color = c(self.link);
        v.window_corner_radius = CornerRadius::ZERO;
        v.menu_corner_radius = CornerRadius::ZERO;

        let radius = CornerRadius::same(self.radius);
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = c(self.window);
        w.noninteractive.weak_bg_fill = c(self.window);
        w.noninteractive.bg_stroke = Stroke::new(1.0, c(self.border));
        w.noninteractive.fg_stroke = Stroke::new(1.0, c(self.text));
        w.noninteractive.corner_radius = radius;
        for state in [&mut w.inactive, &mut w.open] {
            state.bg_fill = c(self.button);
            state.weak_bg_fill = c(self.button);
            state.bg_stroke = Stroke::new(1.0, c(self.border));
            state.fg_stroke = Stroke::new(1.0, c(self.text));
            state.corner_radius = radius;
        }
        // Hovered as `QPushButton:hover` paints it (Curve and Light lighten
        // the gradient; Flat turns the border blue). `active` is the focus
        // look here, the normal one: egui paints a focused widget `active`,
        // and the sheets have no `:focus` rule, so Qt draws a focused button
        // unchanged. While a mouse button is down [`follow_press`] makes
        // `active` the `:pressed` look ([`Palette::pressed_visuals`]).
        w.hovered.bg_fill = c(self.button_hover);
        w.hovered.weak_bg_fill = c(self.button_hover);
        w.hovered.bg_stroke = Stroke::new(1.0, c(self.button_hover_border));
        w.hovered.fg_stroke = Stroke::new(1.0, c(self.text));
        w.hovered.corner_radius = radius;
        w.hovered.expansion = 0.0;
        w.active.bg_fill = c(self.button);
        w.active.weak_bg_fill = c(self.button);
        w.active.bg_stroke = Stroke::new(1.0, c(self.border));
        w.active.fg_stroke = Stroke::new(1.0, c(self.text));
        w.active.corner_radius = radius;
        w.active.expansion = 0.0;
        v.disabled_alpha = self.disabled_alpha();
        if self.high_contrast {
            // As Windows draws its own controls in high contrast: the
            // highlight behind the hovered control, its text in
            // the highlight text colour, and every control outlined.
            // `active` stays as it is: egui's strong text takes its colour.
            w.hovered.bg_fill = c(self.accent);
            w.hovered.weak_bg_fill = c(self.accent);
            w.hovered.fg_stroke = Stroke::new(1.0, c(self.selected_text));
            // One text colour for everything would also paint it on the
            // highlight (dock tabs, hovered entries), where it cannot be read.
            v.override_text_color = None;
            w.inactive.bg_stroke = Stroke::new(1.0, c(self.border));
            w.open.bg_stroke = Stroke::new(1.0, c(self.border));
            // Keyboard focus outlined in the highlight, as Windows does.
            w.active.bg_stroke = Stroke::new(1.0, c(self.accent));
            w.noninteractive.fg_stroke = Stroke::new(1.0, c(self.text));
            v.window_stroke = Stroke::new(1.0, c(self.border));
        }
        v
    }

    /// egui's `active` look while a widget is held: `QPushButton:pressed`
    /// (in every sheet the same as `:hover`); under high contrast the
    /// hovered look, as Windows draws a pressed control.
    pub fn pressed_visuals(&self) -> egui::style::WidgetVisuals {
        let v = self.visuals();
        let mut pressed = v.widgets.hovered;
        if !self.high_contrast {
            let c = |c: Rgba| c.to_color32();
            pressed.bg_fill = c(self.button_pressed);
            pressed.weak_bg_fill = c(self.button_pressed);
            pressed.bg_stroke = Stroke::new(1.0, c(self.button_pressed_border));
        }
        pressed
    }

    /// The panels' `QTabWidget` frames in the theme's colours: the tab bar,
    /// the one title tab and the page ([`crate::dock::FrameStyle`]).
    pub fn frame_style(&self, style: &egui::Style) -> crate::dock::FrameStyle {
        let c = |c: Rgba| c.to_color32();
        let font_px = TextStyle::Body.resolve(style).size;
        crate::dock::FrameStyle {
            bar_height: self.tabs.bar_height(font_px),
            panel_bar_heights: self.panel_tabs.map(|tabs| tabs.bar_height(font_px)),
            tab_extra_width: self.tabs.tab_extra_width(),
            pane: f32::from(self.tabs.pane),
            bar_fill: c(self.window),
            bar_line: c(self.pane_line),
            page_fill: c(self.window),
            page_margin: 4.0,
            tab: crate::dock::TabLook {
                fill: c(self.tab_selected),
                text: c(if self.high_contrast {
                    self.selected_text
                } else {
                    self.text
                }),
                // Flat's tabs stand on the pane's line, unboxed.
                outline: if self.flat_tabs {
                    Color32::TRANSPARENT
                } else {
                    c(self.border)
                },
                page: None,
                line: None,
            },
            font: TextStyle::Button.resolve(style),
            line_under_tab: self.flat_tabs,
            pane_frame: None,
        }
    }
}

/// The dock tab bar's height in Flat (and where no theme is known): 22 px
/// at the default 12 px font, as the original's tab bar; taller with a
/// larger font ([`TabGeometry::bar_height`]). The window's frames take their
/// theme's ([`Palette::frame_style`]).
pub fn tab_bar_height(style: &egui::Style) -> f32 {
    TabGeometry::FLAT.bar_height(TextStyle::Body.resolve(style).size)
}

/// Paints a stylesheet brush over `rect`: solid, or the real linear gradient
/// (Qt's `ObjectBoundingMode`: coordinates are fractions of the rect, `pad`
/// spread). The gradient is drawn as bands, one per pixel along its axis.
pub fn paint_fill(painter: &egui::Painter, rect: Rect, fill: &Fill) {
    let Fill::Linear { start, end, .. } = fill else {
        painter.rect_filled(rect, CornerRadius::ZERO, fill.at(0.0).to_color32());
        return;
    };
    let at = |fx: f32, fy: f32| {
        Pos2::new(
            rect.left() + fx * rect.width(),
            rect.top() + fy * rect.height(),
        )
    };
    let (p1, p2) = (at(start[0], start[1]), at(end[0], end[1]));
    let axis = p2 - p1;
    let len2 = axis.length_sq();
    let t_of = |p: Pos2| {
        if len2 <= f32::EPSILON {
            0.0
        } else {
            ((p - p1).dot(axis) / len2).clamp(0.0, 1.0)
        }
    };
    let mut mesh = epaint::Mesh::default();
    let vertical = axis.y.abs() >= axis.x.abs();
    let steps = if vertical {
        rect.height()
    } else {
        rect.width()
    }
    .ceil()
    .max(1.0) as usize;
    for i in 0..=steps {
        let f = i as f32 / steps as f32;
        let (a, b) = if vertical {
            let y = rect.top() + f * rect.height();
            (Pos2::new(rect.left(), y), Pos2::new(rect.right(), y))
        } else {
            let x = rect.left() + f * rect.width();
            (Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom()))
        };
        let colour = fill
            .at(t_of(Pos2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)))
            .to_color32();
        mesh.colored_vertex(a, colour);
        mesh.colored_vertex(b, colour);
        if i > 0 {
            let k = (2 * i) as u32;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k + 1, k);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// `FontSize`, in pixels, 12 in a new database. `QString::toInt` gives 0 for
/// anything unreadable, and the C++ then writes `font-size: 0px`, which Qt
/// ignores; here that keeps the default.
pub fn font_size(value: &str) -> f32 {
    match qtcompat::to_int(value) {
        Some(px) if px > 0 => px as f32,
        _ => 12.0,
    }
}

/// Whether glyph outlines are hinted (snapped to the pixel grid) when no
/// screen is scaled, as Qt draws them where the client runs: hinted on
/// Windows (Qt 6.5's GDI engine) and on Linux desktops (fontconfig's default
/// `hintslight`), unhinted on macOS (Core Text never hints). Measured against
/// Qt glyph by glyph in `docs/visual/text.md`; egui's other text options
/// (hinting target, sub-pixel binning) are closest to Qt at their defaults.
/// With a scaled screen, [`font_hinting`] decides.
pub const FONT_HINTING: bool = !cfg!(target_os = "macos");

/// Whether glyphs are hinted, as Qt 6.5 draws them (measured glyph by glyph
/// in `docs/visual/text.md` at 100 %, 150 % and 250 %):
///
/// - `high_dpi`: `QHighDpiScaling::isActive()`, true as soon as any screen's
///   scale factor is not 1 (with Qt 6's `PassThrough` rounding, 125 % counts),
///   for every window, also one on a 100 % screen;
/// - Linux: fontconfig's hint style is replaced by none while high DPI
///   scaling is active (`defaultHintStyleFromMatch`), so unhinted then;
/// - Windows: hinted at every scale. Qt leaves GDI for DirectWrite once high
///   DPI scaling is active, in a "natural" rendering mode, but DirectWrite
///   still grid-fits Open Sans vertically (its `gasp` table asks for it at
///   every size), which is what egui's hinting does: hinted egui measures
///   closer to Qt on Windows at 150 % and 250 % too;
/// - macOS: never.
pub fn font_hinting(high_dpi: bool) -> bool {
    FONT_HINTING && (cfg!(windows) || !high_dpi)
}

/// Whether text is laid out as Windows GDI lays it out: every glyph advances
/// a whole number of pixels (its advance at the pixel size, rounded) and
/// nothing is kerned. Qt 6.5 draws with GDI on Windows while high DPI scaling
/// is off (`high_dpi` as for [`font_hinting`]); once a screen is scaled it uses
/// DirectWrite, which keeps fractional advances and kerns, as egui does.
/// Measured on a Windows PC: every sample's width is the sum of its rounded
/// advances (`docs/visual/text.md`, "On Windows"; EL-12a in
/// `docs/egui-limits.md`).
pub fn whole_pixel_advances(high_dpi: bool) -> bool {
    cfg!(windows) && !high_dpi
}

/// Turns [`whole_pixel_advances`] on or off in the text layout
/// (`epaint::text::whole_pixel`, a patch). Text is laid out again on a
/// change: the setting is part of the galley cache key.
pub fn set_whole_pixel_advances(on: bool) {
    use eframe::epaint::text::whole_pixel;
    if whole_pixel::whole_pixel_advances() != on {
        log::info!("Whole-pixel text advances (GDI): {on}");
        whole_pixel::set_whole_pixel_advances(on);
    }
}

/// Sets egui's hinting to [`font_hinting`] if it is not that already
/// (changing it clears the glyph cache, so only on a change).
pub fn set_font_hinting(ctx: &egui::Context, hinted: bool) {
    if ctx.global_style().visuals.text_options.font_hinting != hinted {
        ctx.all_styles_mut(|style| style.visuals.text_options.font_hinting = hinted);
    }
}

/// The ten Open Sans faces `loadFonts` registers, by file stem.
pub const FACES: [(&str, &[u8]); 10] = [
    (
        "OpenSans-Bold",
        include_bytes!("../assets/fonts/OpenSans-Bold.ttf"),
    ),
    (
        "OpenSans-BoldItalic",
        include_bytes!("../assets/fonts/OpenSans-BoldItalic.ttf"),
    ),
    (
        "OpenSans-ExtraBold",
        include_bytes!("../assets/fonts/OpenSans-ExtraBold.ttf"),
    ),
    (
        "OpenSans-ExtraBoldItalic",
        include_bytes!("../assets/fonts/OpenSans-ExtraBoldItalic.ttf"),
    ),
    (
        "OpenSans-Italic",
        include_bytes!("../assets/fonts/OpenSans-Italic.ttf"),
    ),
    (
        "OpenSans-Light",
        include_bytes!("../assets/fonts/OpenSans-Light.ttf"),
    ),
    (
        "OpenSans-LightItalic",
        include_bytes!("../assets/fonts/OpenSans-LightItalic.ttf"),
    ),
    (
        "OpenSans-Regular",
        include_bytes!("../assets/fonts/OpenSans-Regular.ttf"),
    ),
    (
        "OpenSans-Semibold",
        include_bytes!("../assets/fonts/OpenSans-Semibold.ttf"),
    ),
    (
        "OpenSans-SemiboldItalic",
        include_bytes!("../assets/fonts/OpenSans-SemiboldItalic.ttf"),
    ),
];

/// Open Sans weights, as a stylesheet's `font-weight` picks them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weight {
    /// 300.
    Light,
    /// 400.
    Regular,
    /// 600.
    Semibold,
    /// 700.
    Bold,
    /// 800.
    ExtraBold,
}

impl Weight {
    /// CSS `font-weight` as Qt maps it onto the faces present: `bold` and 700
    /// are Bold, 600 Semibold, 800+ ExtraBold, 300 and below Light.
    pub fn from_css(value: &str) -> Weight {
        match value.trim() {
            "bold" => Weight::Bold,
            "normal" => Weight::Regular,
            v => match v.parse::<u32>() {
                Ok(n) if n <= 300 => Weight::Light,
                Ok(n) if n < 600 => Weight::Regular,
                Ok(600) => Weight::Semibold,
                Ok(n) if n < 800 => Weight::Bold,
                Ok(_) => Weight::ExtraBold,
                Err(_) => Weight::Regular,
            },
        }
    }

    fn stem(self) -> &'static str {
        match self {
            Weight::Light => "OpenSans-Light",
            Weight::Regular => "OpenSans-Regular",
            Weight::Semibold => "OpenSans-Semibold",
            Weight::Bold => "OpenSans-Bold",
            Weight::ExtraBold => "OpenSans-ExtraBold",
        }
    }
}

/// The egui family for a weight and slant, registered by [`fonts`].
pub fn family(weight: Weight, italic: bool) -> FontFamily {
    FontFamily::Name(face_name(weight, italic).into())
}

fn face_name(weight: Weight, italic: bool) -> String {
    match (weight, italic) {
        (Weight::Regular, true) => "OpenSans-Italic".to_string(),
        (w, true) => format!("{}Italic", w.stem()),
        (w, false) => w.stem().to_string(),
    }
}

/// The name bold text is drawn with (`FontFamily::Name`).
pub const BOLD: &str = "OpenSans-Bold";

/// The face the application font is: `QFont("Open Sans Semibold")` on
/// Windows, where Regular looks thin at these sizes, `QFont("Open Sans")`
/// elsewhere.
pub fn body_weight() -> Weight {
    if cfg!(windows) {
        Weight::Semibold
    } else {
        Weight::Regular
    }
}

/// The symbols and emoji the panels draw that neither Open Sans nor egui's
/// own fonts (Ubuntu Light and its icon font) have, in the order they are
/// tried after the face: text-style symbols first, then emoji (see
/// `assets/fonts/README`).
pub const SYMBOL_FONTS: [(&str, &[u8]); 2] = [
    (
        "CasparSymbols",
        include_bytes!("../assets/fonts/CasparSymbols.ttf"),
    ),
    (
        "NotoEmoji-Regular",
        include_bytes!("../assets/fonts/NotoEmoji-Regular.ttf"),
    ),
];

/// Symbols the panels draw that the fonts above must have (the full check
/// over every panel's strings is `tests/glyphs.rs`).
pub const SYMBOLS: &str = "→↺⇄⇅⇥≡⎙⏭⏱⏳⏸⏺■▣▤▲▶▸▼▾☐☑♪⚙⚠⚡✎✔✕✖➜⟳⤒⤓⧉📷🔁🔊🔌🔒🔓🔗🖼🟢🟥🧤";

/// [`fonts`] with the system colour emoji font in every family, so emoji
/// draw in colour as Qt's font fallback draws them (`crate::emoji_font`).
/// On Linux it goes in front of the bundled symbols, which then draw only
/// what it skips (the characters fontconfig has a text font for first,
/// `FontTweak::skip_in_fallback`); elsewhere in front of the bundled
/// monochrome emoji.
pub fn fonts_with_colour_emoji(font: FontData) -> FontDefinitions {
    fonts_with_colour_emoji_at(font, crate::emoji_font::FOLLOWS_FONTCONFIG)
}

/// [`fonts_with_colour_emoji`] with the colour font in front of the bundled
/// symbols (`before_symbols`, Linux) or of the monochrome emoji.
pub fn fonts_with_colour_emoji_at(font: FontData, before_symbols: bool) -> FontDefinitions {
    let mut fonts = fonts();
    let name = crate::emoji_font::COLOUR_EMOJI;
    fonts.font_data.insert(name.into(), Arc::new(font));
    let before = if before_symbols {
        SYMBOL_FONTS[0].0
    } else {
        SYMBOL_FONTS[SYMBOL_FONTS.len() - 1].0
    };
    for chain in fonts.families.values_mut() {
        if let Some(at) = chain.iter().position(|font| font == before) {
            chain.insert(at, name.into());
        }
    }
    fonts
}

/// [`fonts`] with Qt's fallback fonts (`crate::emoji_font::fontconfig_fallbacks`,
/// Linux) between the faces and the bundled symbols in every family, in
/// fontconfig's order, so each symbol the faces lack comes from the font Qt
/// takes it from. The bundled symbols stay behind them for what no system
/// font has.
pub fn fonts_with_fallbacks(chain: Vec<(String, FontData)>) -> FontDefinitions {
    let mut fonts = fonts();
    let names: Vec<String> = chain.iter().map(|(name, _)| name.clone()).collect();
    for (name, data) in chain {
        fonts.font_data.insert(name, Arc::new(data));
    }
    let before = SYMBOL_FONTS[0].0;
    for family in fonts.families.values_mut() {
        if let Some(at) = family.iter().position(|font| font == before) {
            family.splice(at..at, names.iter().cloned());
        }
    }
    fonts
}

/// `loadFonts`: every face, the body face first in the proportional family.
/// egui's own fonts stay behind them for symbols Open Sans lacks.
pub fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    for (stem, bytes) in FACES {
        fonts
            .font_data
            .insert(stem.into(), Arc::new(FontData::from_static(bytes)));
    }
    // The symbols come straight after the face, before egui's fonts.
    // Monospace keeps its own face first.
    for (i, (name, bytes)) in SYMBOL_FONTS.into_iter().enumerate() {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
        let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
        proportional.insert(i, name.into());
        let mono = fonts.families.entry(FontFamily::Monospace).or_default();
        let at = mono.len().min(1 + i);
        mono.insert(at, name.into());
    }
    let fallbacks = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, body_weight().stem().into());
    for weight in [
        Weight::Light,
        Weight::Regular,
        Weight::Semibold,
        Weight::Bold,
        Weight::ExtraBold,
    ] {
        for italic in [false, true] {
            let mut chain = vec![face_name(weight, italic)];
            chain.extend(fallbacks.iter().cloned());
            fonts.families.insert(family(weight, italic), chain);
        }
    }
    add_qt_monospace(&mut fonts);
    fonts
}

/// "Consolas, monospace" as Qt resolves it (the loudness readout): Consolas
/// on Windows, fontconfig's monospace (DejaVu Sans Mono) on Linux, Menlo on
/// macOS; regular as `QtMono`, bold as `QtMonoBold`, each falling back to
/// egui's monospace chain where the system face is missing.
fn add_qt_monospace(fonts: &mut FontDefinitions) {
    const REGULAR: &[&str] = &[
        "C:\\Windows\\Fonts\\consola.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
        "/usr/share/fonts/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono.ttf",
        "/System/Library/Fonts/Menlo.ttc",
    ];
    const BOLD: &[&str] = &[
        "C:\\Windows\\Fonts\\consolab.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf",
        "/usr/share/fonts/TTF/DejaVuSansMono-Bold.ttf",
        "/usr/share/fonts/dejavu/DejaVuSansMono-Bold.ttf",
        "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono-Bold.ttf",
        "/System/Library/Fonts/Menlo.ttc",
    ];
    let mono = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    for (name, paths, ttc_index) in [("QtMono", REGULAR, 0), ("QtMonoBold", BOLD, 1)] {
        let mut chain = Vec::new();
        if let Some((path, bytes)) = paths
            .iter()
            .find_map(|path| std::fs::read(path).ok().map(|b| (*path, b)))
        {
            let mut data = FontData::from_owned(bytes);
            if path.ends_with(".ttc") {
                data.index = ttc_index;
            }
            fonts.font_data.insert(name.into(), Arc::new(data));
            // In egui's monospace face's place: the symbol fonts stay
            // right behind the face, as in every family.
            chain.push(name.to_string());
            chain.extend(mono.iter().skip(1).cloned());
            chain.extend(mono.first().cloned());
        } else {
            chain.extend(mono.iter().cloned());
        }
        fonts.families.insert(FontFamily::Name(name.into()), chain);
    }
}

/// Applies a theme and font size to the whole UI.
///
/// The theme preference is pinned to the theme's own darkness, so the OS
/// switching between light and dark mode does not swap in egui's other
/// built-in style: like the Qt client, the stylesheet decides.
///
/// Call [`follow_press`] every frame after it.
pub fn apply(ctx: &egui::Context, theme: Theme, font_px: f32) {
    crate::qt_file_dialog::set_look(theme.name(), font_px);
    let palette = theme.effective_palette();
    let pref = if palette.dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    };
    ctx.options_mut(|o| {
        o.theme_preference = pref;
        o.zoom_with_keyboard = false;
    });
    // Spin boxes, combo boxes, check boxes and buttons (caspar-widgets).
    caspar_widgets::set_style(
        ctx,
        if palette.high_contrast {
            controls::from_palette(theme, &palette)
        } else {
            controls::control_style(theme)
        },
    );
    let visuals = palette.visuals();
    ctx.data_mut(|d| {
        d.insert_temp(
            press_looks_id(),
            (visuals.widgets.active, palette.pressed_visuals()),
        );
        d.insert_temp(press_shown_id(), false);
    });
    ctx.set_visuals_of(egui::Theme::Dark, visuals.clone());
    ctx.set_visuals_of(egui::Theme::Light, visuals);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(font_px - 2.0)),
            (TextStyle::Body, FontId::proportional(font_px)),
            (TextStyle::Button, FontId::proportional(font_px)),
            (
                TextStyle::Heading,
                FontId::new(font_px + 4.0, FontFamily::Name(BOLD.into())),
            ),
            (TextStyle::Monospace, FontId::monospace(font_px)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(4.0, 4.0);
        style.spacing.button_padding = egui::vec2(10.0, 3.0);
        // QLabel text is not selectable, so no I-beam over it.
        crate::window_chrome::apply_style(style);
    });
    caspar_common::panel_tabs::set_colors(ctx, tab_bar_colors(theme));
    caspar_common::qt_chrome::install(ctx, chrome::chrome(theme, &palette, font_px));
    caspar_common::dialog::set_push_button_metrics(ctx, push_button_metrics(theme, font_px));
    cleartype::apply(&palette);
    // Qt's timing: no fades, jumps into view, the OS cursor blink (item 388).
    crate::qt_timing::apply_style(ctx, crate::qt_timing::OsTiming::read());
    // Tooltips are the platform style's in every theme, at the stylesheets'
    // `QToolTip` size, which outranks `QWidget { font-size }` from FontSize
    // (oracle/tooltips/qt_tooltips.cpp).
    caspar_common::tool_tip::install(ctx, tooltip_px(theme, font_px));
}

/// The tooltip font size: the theme's `QToolTip { font-size }` for this
/// platform (11 px, 12 px for Curve on Linux and Flat on macOS), else the
/// window's.
pub fn tooltip_px(theme: Theme, font_px: f32) -> f32 {
    theme
        .stylesheet()
        .px("QToolTip", "font-size")
        .unwrap_or(font_px)
}

/// The height Qt gives a line of Open Sans at `font_px` (`QFontMetrics::height`,
/// 17 px at the default 12 px).
pub fn qt_line_height(font_px: f32) -> f32 {
    (font_px * 1.3618).ceil()
}

/// What Qt adds round a dialog button box button's text inside its
/// style-sheet box.
const BOX_BUTTON_TEXT_MARGIN: f32 = 20.0;

/// How the theme's `QPushButton` rule sizes a push button (item 408): the
/// content box (`min-width`, `min-height`/`max-height`, else the text's own
/// size) plus padding and the 1 px border. Measured from the C++ dialogs:
/// Flat 77 x 23 at least, Curve 26 high, box buttons text + 42 past min-width, message box buttons at least
/// `QMessageBox QPushButton { min-width }` + 22.
pub fn push_button_metrics(theme: Theme, font_px: f32) -> caspar_common::dialog::PushButtonMetrics {
    let sheet = theme.stylesheet();
    let px = |selector: &str, property: &str| sheet.px(selector, property);
    let border = 2.0 * px("QPushButton", "border-width").unwrap_or(1.0);
    let extra_width = px("QPushButton", "padding-left").unwrap_or(0.0)
        + px("QPushButton", "padding-right").unwrap_or(0.0)
        + border;
    let content_height = px("QPushButton", "max-height")
        .or(px("QPushButton", "min-height"))
        .unwrap_or_else(|| qt_line_height(font_px));
    let height = content_height
        + px("QPushButton", "padding-top").unwrap_or(0.0)
        + px("QPushButton", "padding-bottom").unwrap_or(0.0)
        + border;
    let min_width = px("QPushButton", "min-width").map_or(0.0, |w| w + extra_width);
    let box_min_width = px("QMessageBox QPushButton", "min-width").map_or(0.0, |w| w + extra_width);
    caspar_common::dialog::PushButtonMetrics {
        extra_width,
        // A QDialogButtonBox button's contents are its text plus 20 px past
        // min-width (measured from the C++ dialogs with Qt's Linux button
        // icons off: Check Now 106, Cancel 80, Discard 84; a plain
        // QPushButton such as the Log viewer's Open Folder is text + 22).
        box_text_margin: BOX_BUTTON_TEXT_MARGIN,
        min_width,
        box_min_width,
        height,
    }
}

fn press_looks_id() -> egui::Id {
    egui::Id::unique("caspar-theme/press-looks")
}

fn press_shown_id() -> egui::Id {
    egui::Id::unique("caspar-theme/press-shown")
}

/// egui draws a widget `active` both while it is held and while it has
/// keyboard focus, where Qt shows `:pressed` only for the press and nothing
/// for focus. So `active` is the focus (normal) look, and while a mouse
/// button is down it is the pressed look; the style changes only when the
/// button goes down or up. A focused widget elsewhere also shows the pressed
/// look while the button is held (difference ui/egui-active-press-and-focus).
pub fn follow_press(ctx: &egui::Context) {
    let down = ctx.input(|i| i.pointer.any_down());
    let (shown, looks) = ctx.data(|d| {
        (
            d.get_temp::<bool>(press_shown_id()).unwrap_or(false),
            d.get_temp::<(egui::style::WidgetVisuals, egui::style::WidgetVisuals)>(
                press_looks_id(),
            ),
        )
    });
    let Some((focus, pressed)) = looks else {
        return;
    };
    if down == shown {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(press_shown_id(), down));
    let look = if down { pressed } else { focus };
    ctx.all_styles_mut(|style| style.visuals.widgets.active = look);
}

/// The colours of a side panel's own tab bar and tab page (Live, Preview,
/// Audio Levels, NDI): `QTabBar::tab`, `QTabWidget::pane`,
/// `#tabWidgetLive::pane` and the corner `QToolButton`.
pub fn tab_bar_colors(theme: Theme) -> caspar_common::panel_tabs::TabBarColors {
    let palette = theme.effective_palette();
    let sheet = theme.stylesheet();
    let c = |c: Rgba| c.to_color32();
    let or = |selectors: &[&str], property: &str, fallback: Rgba| {
        if palette.high_contrast {
            return c(fallback);
        }
        c(mid(sheet, selectors, property).unwrap_or(fallback))
    };
    caspar_common::panel_tabs::TabBarColors {
        window: c(palette.window),
        tab_selected: c(palette.tab_selected),
        pane_line: c(palette.pane_line),
        pane: or(&["#tabWidgetLive::pane"], "background-color", palette.base),
        pane_bottom: or(
            &["#tabWidgetLive::pane"],
            "border-bottom-color",
            palette.window,
        ),
        selected_text: c(palette.selected_text),
        text_dim: c(palette.text_dim),
        button_border: or(&["QToolButton"], "border-color", palette.border),
        button_hover_border: or(&["QToolButton:hover"], "border-color", palette.accent),
        button_fill: or(&["QToolButton"], "background-color", palette.base),
        button_text: c(palette.text_dim),
        boxed: if palette.high_contrast {
            None
        } else {
            boxed_tabs(sheet)
        },
        slider: if palette.high_contrast {
            caspar_common::panel_tabs::SliderColors {
                groove: c(palette.base),
                groove_border: c(palette.border),
                sub_page: c(palette.accent),
                radius: 0.0,
                handle: caspar_common::panel_tabs::Gradient::solid(c(palette.window)),
                handle_hover: caspar_common::panel_tabs::Gradient::solid(c(palette.window)),
                handle_border: c(palette.text),
                handle_hover_border: c(palette.accent),
            }
        } else {
            slider_colors(sheet)
        },
        button_glyph: c(palette.text),
    }
}

/// `QSlider::groove`, `::sub-page` and `::handle` of a theme.
fn slider_colors(sheet: &Stylesheet) -> caspar_common::panel_tabs::SliderColors {
    let base = caspar_common::panel_tabs::SliderColors::default();
    let colour = |selector: &str, property: &str, fallback| {
        sheet
            .color(selector, property)
            .map(|c| c.to_color32())
            .unwrap_or(fallback)
    };
    let handle = sheet_gradient(sheet, "QSlider::handle").unwrap_or(base.handle);
    caspar_common::panel_tabs::SliderColors {
        groove: colour("QSlider::groove", "background-color", base.groove),
        groove_border: colour("QSlider::groove", "border-color", base.groove_border),
        sub_page: colour("QSlider::sub-page", "background-color", base.sub_page),
        radius: sheet.px("QSlider::groove", "border-radius").unwrap_or(0.0),
        handle,
        handle_hover: sheet_gradient(sheet, "QSlider::handle:hover").unwrap_or(handle),
        handle_border: colour("QSlider::handle", "border-color", base.handle_border),
        handle_hover_border: colour(
            "QSlider::handle:hover",
            "border-color",
            colour("QSlider::handle", "border-color", base.handle_hover_border),
        ),
    }
}

/// [`Theme::rundown_tab_row`] from `sheet`.
pub fn rundown_tab_row(sheet: &Stylesheet) -> caspar_panel_rundown::palette::TabRowMetrics {
    use caspar_panel_rundown::palette::{TabRowMetrics, TAB_CONTENT_HEIGHT};
    const OWN: &str = "#tabWidgetRundown QTabBar::tab";
    const TAB: &str = "QTabBar::tab";
    // The most specific rule that sets `property` for a tab in `state`
    // ("" for every tab, ":selected", ":!selected").
    let px = |state: &str, property: &str| -> f32 {
        let own = format!("{OWN}{state}");
        let any = format!("{TAB}{state}");
        let mut selectors = vec![own.as_str(), any.as_str()];
        if !state.is_empty() {
            selectors.extend([OWN, TAB]);
        }
        selectors
            .iter()
            .find_map(|s| sheet.px(s, property))
            .unwrap_or(0.0)
    };
    // A border shows only with a style (`border-style: solid`); its width
    // is `border-width` unless a side says otherwise.
    let styled = sheet.first(&[OWN, TAB], "border-style").is_some();
    let side = |state: &str, name: &str| -> f32 {
        if !styled {
            return 0.0;
        }
        let property = format!("border-{name}-width");
        let own = format!("{OWN}{state}");
        let any = format!("{TAB}{state}");
        [own.as_str(), OWN, any.as_str(), TAB]
            .iter()
            .find_map(|s| {
                sheet
                    .px(s, &property)
                    .or_else(|| sheet.px(s, "border-width"))
            })
            .unwrap_or(0.0)
    };
    let content = px("", "min-height").max(TAB_CONTENT_HEIGHT);
    let content_top = px("", "margin-top") + side("", "top") + px("", "padding-top");
    let below =
        px(":!selected", "padding-bottom") + side(":!selected", "bottom") + px("", "margin-bottom");
    let below_selected =
        px(":selected", "padding-bottom") + side(":selected", "bottom") + px("", "margin-bottom");
    TabRowMetrics {
        height: content_top + content + below.max(below_selected),
        pad_x: px("", "padding-left"),
        border: side("", "left"),
        content_top,
        below,
        below_selected,
    }
}

/// A `background-color` as a top/bottom gradient (a solid colour is both).
fn sheet_gradient(
    sheet: &Stylesheet,
    selector: &str,
) -> Option<caspar_common::panel_tabs::Gradient> {
    let fill = sheet.fill(selector, "background-color")?;
    let (top, bottom) = match &fill {
        Fill::Linear { start, end, .. } if start[1] > end[1] => (fill.at(1.0), fill.at(0.0)),
        _ => (fill.at(0.0), fill.at(1.0)),
    };
    Some(caspar_common::panel_tabs::Gradient {
        top: top.to_color32(),
        bottom: bottom.to_color32(),
    })
}

/// Curve's and Light's boxed tabs, read from `QTabBar::tab`,
/// `QTabWidget::pane` and `QToolButton`; `None` where the pane has no
/// visible border (Flat).
fn boxed_tabs(sheet: &Stylesheet) -> Option<caspar_common::panel_tabs::BoxedTabs> {
    use caspar_common::panel_tabs::{BoxedTabs, Gradient};
    const PANE: &str = "QTabWidget::pane";
    const TAB: &str = "QTabBar::tab";
    let pane_border = sheet.color(PANE, "border-color").filter(|c| c.a > 0)?;
    if sheet.px(PANE, "border-width").unwrap_or(0.0) <= 0.0 {
        return None;
    }
    let gradient = |selector: &str| -> Option<Gradient> { sheet_gradient(sheet, selector) };
    let tab = gradient(TAB)?;
    let px = |selector: &str, property: &str| sheet.px(selector, property).unwrap_or(0.0);
    let border_width = px(TAB, "border-width");
    let head = border_width + px(TAB, "padding-top") + px(TAB, "min-height");
    let below = border_width
        + sheet
            .px("QTabBar::tab:!selected", "padding-bottom")
            .unwrap_or(px(TAB, "padding-bottom"));
    let below_selected = sheet
        .px("QTabBar::tab:selected", "padding-bottom")
        .unwrap_or(px(TAB, "padding-bottom"));
    let below_selected_own = sheet
        .px("#tabWidgetLive QTabBar::tab:selected", "padding-bottom")
        .unwrap_or(below_selected);
    let button = gradient("QToolButton").unwrap_or(tab);
    Some(BoxedTabs {
        border: sheet
            .color(TAB, "border-color")
            .unwrap_or(pane_border)
            .to_color32(),
        radius: px(TAB, "border-top-left-radius"),
        pad_x: px(TAB, "padding-left"),
        head,
        below,
        below_selected,
        below_selected_own,
        tab,
        selected: gradient("QTabBar::tab:selected").unwrap_or(tab),
        hover: gradient("QTabBar::tab:!selected:hover").unwrap_or(tab),
        own_selected: sheet
            .color(
                "#tabWidgetAudioLevels QTabBar::tab:selected",
                "background-color",
            )
            .map(|c| c.to_color32())
            .unwrap_or(tab.top),
        pane_border: pane_border.to_color32(),
        button,
        button_hover: gradient("QToolButton:hover").unwrap_or(button),
        live_button_image: sheet.get("#toolButtonLiveDropdown", "image").is_some(),
    })
}

/// A theme's colour as egui wants it; for panels that paint by hand.
pub fn color(c: Rgba) -> Color32 {
    c.to_color32()
}

#[cfg(test)]
mod tests {

    // difference: ui/egui-active-press-and-focus
    #[test]
    fn active_is_the_focus_look_until_a_button_is_down() {
        let ctx = egui::Context::default();
        let frame = |down: Option<bool>| {
            let mut input = egui::RawInput::default();
            if let Some(pressed) = down {
                input
                    .events
                    .push(egui::Event::PointerMoved(egui::pos2(5.0, 5.0)));
                input.events.push(egui::Event::PointerButton {
                    pos: egui::pos2(5.0, 5.0),
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
            }
            ctx.run_ui(input, |ui| follow_press(ui.ctx()))
                .textures_delta
                .clear();
            ctx.global_style().visuals.widgets.active
        };
        for theme in [Theme::Flat, Theme::Curve, Theme::Light] {
            apply(&ctx, theme, 12.0);
            let palette = theme.palette();
            let focus = palette.visuals().widgets.active;
            assert_eq!(focus.bg_fill, palette.button.to_color32(), "{theme:?}");
            assert_eq!(frame(None), focus, "{theme:?}");
            assert_eq!(frame(Some(true)), palette.pressed_visuals(), "{theme:?}");
            assert_eq!(frame(None), palette.pressed_visuals(), "{theme:?} held");
            assert_eq!(frame(Some(false)), focus, "{theme:?}");
        }
        // High contrast: focus is outlined in the highlight.
        let hc = high_contrast::BLACK.palette();
        assert_eq!(
            hc.visuals().widgets.active.bg_stroke.color,
            hc.accent.to_color32()
        );
    }
    use super::*;

    #[test]
    fn hinting_follows_qt_at_100_and_250_percent() {
        // No scaled screen: as FONT_HINTING (hinted except on macOS).
        assert_eq!(font_hinting(false), FONT_HINTING);
        // A scaled screen: Qt stops hinting on Linux (fontconfig); on
        // Windows DirectWrite still grid-fits; macOS never hints.
        assert_eq!(font_hinting(true), cfg!(windows));
        assert_eq!(whole_pixel_advances(false), cfg!(windows));
        assert!(!whole_pixel_advances(true));
    }

    #[test]
    fn set_font_hinting_changes_both_styles() {
        let ctx = egui::Context::default();
        set_font_hinting(&ctx, false);
        assert!(!ctx.global_style().visuals.text_options.font_hinting);
        ctx.set_theme(egui::Theme::Light);
        assert!(!ctx.global_style().visuals.text_options.font_hinting);
        set_font_hinting(&ctx, true);
        assert!(ctx.global_style().visuals.text_options.font_hinting);
    }

    // difference: ui/unknown-theme-values-flat
    #[test]
    fn an_unknown_theme_value_is_flat() {
        assert_eq!(Theme::from_config("Plasma"), Theme::Flat);
        assert_eq!(Theme::from_config(""), Theme::Flat);
    }

    #[test]
    fn flat_tabs_stand_on_the_pane_line_unboxed() {
        let flat = Theme::Flat.palette();
        assert!(flat.flat_tabs);
        let frame = flat.frame_style(&egui::Style::default());
        assert!(frame.line_under_tab);
        for theme in [Theme::Curve, Theme::Light] {
            let palette = theme.palette();
            assert!(!palette.flat_tabs, "{theme:?}");
            let frame = palette.frame_style(&egui::Style::default());
            assert!(!frame.line_under_tab, "{theme:?}");
        }
    }

    #[test]
    fn status_panel_pages_take_their_own_background() {
        // `#tabServer, #tabActivity, #tabBanks { background-color }`.
        for id in ["ServerStatus", "Activity", "TriggerBanks"] {
            assert_eq!(
                Theme::Flat.panel_page_fill(id),
                Some(Rgba::opaque(35, 35, 35)),
                "{id}"
            );
            assert_eq!(
                Theme::Curve.panel_page_fill(id),
                Some(Rgba::opaque(60, 60, 60)),
                "{id}"
            );
        }
        // The Clock's page is the window's colour (its pane rule is covered
        // by the page widget), as measured on the C++ client.
        assert_eq!(Theme::Flat.panel_page_fill("Clock"), None);
        assert_eq!(Theme::Flat.panel_page_fill("Inspector"), None);
        assert_eq!(Theme::Flat.panel_page_fill("NoSuchPanel"), None);
    }

    #[test]
    fn curve_and_light_frame_their_panes_and_flat_does_not() {
        // Curve/Default.css and Light/Default.css: QTabWidget::pane and
        // QTabBar::tab; Flat's pane border is transparent.
        assert_eq!(PaneFrame::from_stylesheet(Theme::Flat.stylesheet()), None);
        let curve = PaneFrame::from_stylesheet(Theme::Curve.stylesheet()).unwrap();
        assert_eq!(curve.border, Rgba::opaque(42, 42, 42));
        assert_eq!(curve.tab_border, Rgba::opaque(42, 42, 42));
        assert_eq!((curve.radius, curve.tab_radius), (2, 2));
        assert_eq!(curve.tab_extra_width, 42.0);
        let light = PaneFrame::from_stylesheet(Theme::Light.stylesheet()).unwrap();
        assert_eq!(light.border, Rgba::opaque(190, 190, 190));
        assert_eq!((light.radius, light.tab_radius), (2, 2));
    }

    #[test]
    fn theme_names_round_trip() {
        for theme in Theme::ALL {
            assert_eq!(Theme::from_config(theme.name()), theme);
        }
        assert_eq!(Theme::from_config(""), Theme::Flat);
        // A name with no stylesheet folder: Qt's unstyled look in the C++,
        // Flat here.
        assert_eq!(Theme::from_config("Fancy"), Theme::Flat);
        assert_eq!(Theme::from_config("curve"), Theme::Flat);
    }

    // difference: ui/egui-s-ctrl-zoom-off
    // difference: ui/os-light-dark-setting-does-not
    #[test]
    fn apply_turns_zoom_off_and_pins_the_theme_preference() {
        for theme in Theme::ALL {
            let ctx = egui::Context::default();
            apply(&ctx, theme, 12.0);
            let (zoom, pref) = ctx.options(|o| (o.zoom_with_keyboard, o.theme_preference));
            assert!(!zoom, "{theme:?}: Ctrl +/- belongs to the shortcut table");
            let want = if theme.effective_palette().dark {
                egui::ThemePreference::Dark
            } else {
                egui::ThemePreference::Light
            };
            assert_eq!(pref, want, "{theme:?}");
            // Both of egui's styles are the theme's, so whatever the OS says
            // the same colours are drawn.
            let dark = ctx.style_of(egui::Theme::Dark).visuals.panel_fill;
            let light = ctx.style_of(egui::Theme::Light).visuals.panel_fill;
            assert_eq!(dark, light, "{theme:?}");
            assert_eq!(
                dark,
                theme.effective_palette().window.to_color32(),
                "{theme:?}"
            );
        }
    }

    // difference: ui/text-blended-linearly
    #[test]
    fn text_is_blended_linearly_on_every_theme() {
        for theme in Theme::ALL {
            assert_eq!(
                theme
                    .palette()
                    .visuals()
                    .text_options
                    .color_transfer_function,
                epaint::FontColorTransferFunction::Off,
                "{theme:?}"
            );
        }
    }

    // difference: ui/dock-tab-bar-grows-font-size
    #[test]
    fn the_dock_tab_bar_grows_with_the_font_size() {
        // The platform file decides the floor: Flat's Mac.css raises
        // `min-height` to 18 px, Linux.css leaves Default.css's 17.
        let height = |platform: &str, px: f32| {
            let ctx = egui::Context::default();
            apply(&ctx, Theme::Flat, px);
            Palette::from_stylesheet(&Theme::Flat.stylesheet_for(platform))
                .frame_style(&ctx.global_style())
                .bar_height
        };
        // Qt's: the font's rounded ascent + descent, never under
        // `min-height`, and 2 + 3 px of padding (Flat's `QTabBar::tab`),
        // measured in Qt 6 at each size with each platform's sheets.
        let qt = [
            (
                "Linux",
                [
                    (10.0, 22.0),
                    (12.0, 22.0),
                    (14.0, 24.0),
                    (16.0, 27.0),
                    (24.0, 38.0),
                ],
            ),
            (
                "Mac",
                [
                    (10.0, 23.0),
                    (12.0, 23.0),
                    (14.0, 24.0),
                    (16.0, 27.0),
                    (24.0, 38.0),
                ],
            ),
        ];
        for (platform, sizes) in qt {
            for (px, want) in sizes {
                assert_eq!(height(platform, px), want, "{platform} at {px} px");
            }
        }
    }

    /// Panel tab bar heights Qt 6 gives each theme's Linux sheets
    /// (Default + Extended + Linux.css, Open Sans), one selected tab in a
    /// `QTabWidget` named as the panel's, at 9 to 24 px (deep review batch
    /// 14; the C++ window measured 22 Flat, 24 Curve, 26 Curve's HTTP log
    /// at 12 px in tools/visual/geometry).
    #[test]
    fn panel_tab_bars_follow_min_height_and_their_selected_rules() {
        let qt: [(Theme, &str, f32, f32); 12] = [
            (Theme::Flat, "Clock", 9.0, 22.0),
            (Theme::Flat, "HttpLog", 12.0, 22.0),
            (Theme::Flat, "Inspector", 14.0, 24.0),
            (Theme::Flat, "ServerStatus", 24.0, 38.0),
            (Theme::Curve, "Clock", 9.0, 24.0),
            (Theme::Curve, "Clock", 12.0, 24.0),
            (Theme::Curve, "Clock", 14.0, 25.0),
            (Theme::Curve, "Inspector", 16.0, 28.0),
            (Theme::Curve, "ServerStatus", 24.0, 39.0),
            (Theme::Curve, "HttpLog", 10.0, 26.0),
            (Theme::Curve, "HttpLog", 12.0, 26.0),
            (Theme::Curve, "HttpLog", 24.0, 41.0),
        ];
        for (theme, panel, px, want) in qt {
            let palette = Palette::from_stylesheet(&theme.stylesheet_for("Linux"));
            let mut style = egui::Style::default();
            style
                .text_styles
                .insert(TextStyle::Body, egui::FontId::proportional(px));
            let frame = palette.frame_style(&style);
            assert_eq!(
                frame.bar_height_for(panel),
                want,
                "{theme:?} {panel} at {px} px"
            );
            assert_eq!(
                frame.chrome().bar(panel),
                want,
                "{theme:?} {panel} at {px} px"
            );
        }
    }

    #[test]
    fn flat_palette_matches_its_stylesheet() {
        // Flat/Default.css: QWidget, QTreeWidget, QTabBar::tab:selected.
        let p = Theme::Flat.palette();
        assert_eq!(p.window, Rgba::opaque(45, 45, 45));
        assert_eq!(p.base, Rgba::opaque(28, 28, 28));
        assert_eq!(p.border, Rgba::opaque(65, 65, 65));
        assert_eq!(p.tab_selected, Rgba::opaque(70, 115, 195));
        assert_eq!(p.selection, Rgba::new(70, 115, 195, 64));
        assert_eq!(p.accent, Rgba::opaque(70, 115, 195));
        assert_eq!(p.text_dim, Rgba::opaque(190, 190, 190));
        assert_eq!(p.dialog, Rgba::opaque(35, 35, 35));
        assert_eq!(p.radius, 0);
    }

    // difference: ui/gradients-egui-widgets-flat
    #[test]
    fn curve_flattens_gradients_to_their_middle() {
        let p = Theme::Curve.palette();
        assert_eq!(p.window, Rgba::opaque(64, 64, 64));
        assert_eq!(p.radius, 2);
        let sheet = Theme::Curve.stylesheet();
        let button = sheet.fill("QPushButton", "background-color").unwrap();
        assert!(button.is_gradient());
        assert_eq!(p.button, button.representative());
    }

    #[test]
    fn the_rundown_scroll_bar_is_each_themes_qscrollbar() {
        use caspar_panel_rundown::scroll_bar::ScrollBarStyle;
        use qtcompat::color::Rgba as Q;
        // Flat's rules are the panel's own default.
        assert_eq!(
            Theme::Flat.rundown_tree_colors().scroll_bar,
            ScrollBarStyle::default()
        );
        let curve = Theme::Curve.rundown_tree_colors().scroll_bar;
        assert_eq!(curve.width, 12.0);
        assert_eq!(curve.border_left, None);
        assert_eq!(
            curve.page,
            (Q::new(42, 42, 42, 255), Q::new(55, 55, 55, 255))
        );
        assert_eq!(curve.page_border_left, Some(Q::new(42, 42, 42, 255)));
        assert_eq!(
            curve.handle,
            (Q::new(80, 80, 80, 255), Q::new(60, 60, 60, 255))
        );
        assert_eq!(curve.handle_border_width, [1.0, 0.0, 1.0, 1.0]);
        assert_eq!((curve.handle_radius, curve.handle_min), (6.0, 21.0));
        // `y1:1, y2:0`: 80 at the top, 60 at the bottom.
        assert_eq!(
            curve.button_fill,
            (Q::new(80, 80, 80, 255), Q::new(60, 60, 60, 255))
        );
        let light = Theme::Light.rundown_tree_colors().scroll_bar;
        assert_eq!(
            light.page,
            (Q::new(230, 230, 230, 255), Q::new(230, 230, 230, 255))
        );
        assert_eq!(light.page_border_left, Some(Q::new(190, 190, 190, 255)));
        assert_eq!(light.handle_border, Q::new(160, 160, 160, 255));
    }

    // difference: panel-rundown/selection-alternating-row-colours
    #[test]
    fn rundown_tree_colours_are_each_themes_rules() {
        use qtcompat::color::Rgba as Q;
        let t = |theme: Theme| {
            let c = theme.rundown_tree_colors();
            (
                c.base,
                c.alternate,
                c.selection,
                c.selection_border,
                c.detail_text,
            )
        };
        assert!(Theme::Flat.rundown_tree_colors().detail_italic);
        assert!(!Theme::Curve.rundown_tree_colors().detail_italic);
        assert!(!Theme::Light.rundown_tree_colors().detail_italic);
        // The box round the tree: Curve's `QWidget { border-color }`; the
        // C++ client shows none in Flat and Light.
        assert_eq!(
            Theme::Curve.rundown_tree_colors().frame,
            Some(Q::new(42, 42, 42, 255))
        );
        assert_eq!(Theme::Flat.rundown_tree_colors().frame, None);
        assert_eq!(Theme::Light.rundown_tree_colors().frame, None);
        assert_eq!(t(Theme::Light).4, Q::new(100, 100, 100, 255));
        // Extended.css `#treeWidgetRundown`, Default.css `QWidget
        // { alternate-background-color }`, `::item:selected`, `#labelDevice`.
        assert_eq!(
            t(Theme::Flat),
            (
                Q::new(28, 28, 28, 255),
                Q::new(45, 45, 45, 255),
                Q::new(0, 255, 0, 32),
                Q::new(0, 255, 0, 255),
                Q::new(190, 190, 190, 255)
            )
        );
        assert_eq!(t(Theme::Curve).0, Q::new(55, 55, 55, 255));
        assert_eq!(t(Theme::Curve).1, Q::new(64, 64, 64, 255));
        assert_eq!(t(Theme::Curve).2, Q::new(0, 255, 0, 64));
        assert_eq!(t(Theme::Light).0, Q::new(255, 255, 255, 255));
        assert_eq!(t(Theme::Light).1, Q::new(240, 240, 240, 255));
        assert_eq!(t(Theme::Flat), {
            let d = caspar_panel_rundown::palette::TreeColors::default();
            (
                d.base,
                d.alternate,
                d.selection,
                d.selection_border,
                d.detail_text,
            )
        });
    }

    // difference: ui/light-check-box-tick-shows
    #[test]
    fn a_ticked_check_box_shows_its_tick_in_every_theme() {
        // egui paints the box in the inactive widget's fill and the tick in
        // its foreground stroke. The C++ Light theme puts a white tick on a
        // white box (KI 98); here the tick must read on the box.
        for theme in Theme::ALL {
            let w = theme.palette().visuals().widgets.inactive;
            let ratio = caspar_common::contrast::ratio(
                w.fg_stroke.color.to_srgba_unmultiplied(),
                w.bg_fill.to_srgba_unmultiplied(),
            );
            assert!(ratio >= 3.0, "{theme:?}: tick on box is {ratio:.2}:1");
        }
    }

    #[test]
    fn light_is_the_only_light_theme() {
        assert!(Theme::Flat.palette().dark);
        assert!(Theme::Curve.palette().dark);
        assert!(!Theme::Light.palette().dark);
    }

    // Item 406: where the rundown's first row starts depends on its tab
    // row, measured on the C++ client (Linux): Flat 22 px (its Linux.css
    // pulls the tabs in by 3 px), Curve 27 px boxed; Light as Curve.
    #[test]
    fn the_rundown_tab_row_is_as_tall_as_the_cpp_one() {
        let flat = rundown_tab_row(&Theme::Flat.stylesheet_for("Linux"));
        assert_eq!((flat.height, flat.pad_x, flat.border), (22.0, 10.0, 0.0));
        let curve = rundown_tab_row(&Theme::Curve.stylesheet_for("Linux"));
        assert_eq!((curve.height, curve.pad_x, curve.border), (27.0, 20.0, 1.0));
        assert_eq!(
            (curve.content_top, curve.below, curve.below_selected),
            (3.0, 4.0, 3.0)
        );
        let light = rundown_tab_row(&Theme::Light.stylesheet_for("Linux"));
        assert_eq!((light.height, light.pad_x, light.border), (27.0, 20.0, 1.0));
        // Windows has no Linux.css: Flat's tabs keep their 3 px there.
        assert_eq!(
            rundown_tab_row(&Theme::Flat.stylesheet_for("Windows")).height,
            25.0
        );
    }

    #[test]
    fn every_platform_file_is_loaded_where_the_original_has_one() {
        // Light ships only Windows.css; Flat and Curve have all three.
        assert!(sources(Theme::Light, "Linux")[2].is_empty());
        assert!(Theme::Flat
            .stylesheet_for("Linux")
            .has("#labelAudioMeterChannel"));
        assert_eq!(
            Theme::Flat
                .stylesheet_for("Linux")
                .px("#labelAudioMeterChannel", "font-size"),
            Some(9.0)
        );
    }

    #[test]
    fn the_flat_horizontal_scrollbar_is_blue() {
        // Flat/Default.css sets the track twice; Qt keeps the later `blue`.
        assert_eq!(
            Theme::Flat
                .stylesheet()
                .color("QScrollBar:horizontal", "background-color"),
            Some(Rgba::opaque(0, 0, 255))
        );
    }

    #[test]
    fn font_size_falls_back_to_twelve() {
        assert_eq!(font_size("14"), 14.0);
        assert_eq!(font_size(""), 12.0);
        assert_eq!(font_size("0"), 12.0);
        assert_eq!(font_size("big"), 12.0);
    }

    #[test]
    fn every_face_is_registered() {
        let defs = fonts();
        for (stem, _) in FACES {
            assert!(defs.font_data.contains_key(stem), "{stem}");
        }
        assert_eq!(
            defs.families[&FontFamily::Proportional][0],
            body_weight().stem()
        );
        assert_eq!(
            defs.families[&family(Weight::Regular, true)][0],
            "OpenSans-Italic"
        );
        assert_eq!(
            defs.families[&family(Weight::Bold, true)][0],
            "OpenSans-BoldItalic"
        );
        assert!(defs.families.contains_key(&FontFamily::Name(BOLD.into())));
    }

    /// The symbol fonts are in every family, behind the face and before
    /// egui's.
    #[test]
    fn the_symbol_fonts_are_in_every_family() {
        let defs = fonts();
        for (family, chain) in &defs.families {
            for (i, (name, _)) in SYMBOL_FONTS.iter().enumerate() {
                let at = chain.iter().position(|f| f == name);
                assert_eq!(at, Some(1 + i), "{family:?}: {chain:?}");
            }
        }
    }

    // difference: ui/symbols-emoji-come-from-bundled-fonts
    /// Every symbol is in one of the symbol fonts.
    #[test]
    fn the_symbol_fonts_have_their_glyphs() {
        use read_fonts::{FontRef, TableProvider};
        let cmaps: Vec<_> = SYMBOL_FONTS
            .iter()
            .map(|(_, bytes)| FontRef::new(bytes).expect("font").cmap().expect("cmap"))
            .collect();
        for c in SYMBOLS.chars() {
            assert!(
                cmaps.iter().any(|cmap| cmap.map_codepoint(c).is_some()),
                "{c} U+{:04X} is in no symbol font",
                c as u32
            );
        }
    }

    #[test]
    fn css_weights() {
        assert_eq!(Weight::from_css("bold"), Weight::Bold);
        assert_eq!(Weight::from_css("600"), Weight::Semibold);
        assert_eq!(Weight::from_css("300"), Weight::Light);
        assert_eq!(Weight::from_css("900"), Weight::ExtraBold);
        assert_eq!(Weight::from_css("normal"), Weight::Regular);
    }
}

/// The width Qt gives `galley`'s text in a widget (`QFontMetrics::size`,
/// which `QTabBar` and `QMenuBar` size their tabs and titles by): the
/// advance rounded up to a whole pixel. Qt also counts the last glyph's ink
/// past its advance (a `k`, `y` or `w`), one pixel more for those; egui's
/// galley does not give the font's bearings, so those come out a pixel
/// narrow (measured against Qt 6 with Open Sans 12 px by
/// tools/visual/geometry, item 407).
pub fn qt_text_width(galley: &egui::Galley) -> f32 {
    // A hair over a whole pixel from float noise is not another pixel.
    (galley.size().x - 0.01).ceil()
}

#[cfg(test)]
mod qt_text_width_tests {
    use super::*;

    #[test]
    fn widths_as_qt_measures_them() {
        let ctx = egui::Context::default();
        let mut seen = Vec::new();
        // Fonts set in one pass are used from the next.
        ctx.set_fonts(fonts());
        let mut out = ctx.run_ui(Default::default(), |ui| apply(ui.ctx(), Theme::Flat, 12.0));
        out.textures_delta.clear();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            for (text, qt) in [
                ("Clock", 31.0),
                ("Server Status", 74.0),
                ("Library", 40.0),
                ("Activity", 41.0),
                ("Http Log", 48.0),
                ("Inspector", 53.0),
                ("Trigger Banks", 76.0),
                ("CH 1", 27.0),
                ("File", 19.0),
                ("Edit", 22.0),
                ("View", 27.0),
                ("Rundown", 54.0),
            ] {
                // Measured with Regular, the application's font on Linux.
                let galley = ui.painter().layout_no_wrap(
                    text.into(),
                    egui::FontId::new(12.0, family(Weight::Regular, false)),
                    egui::Color32::WHITE,
                );
                seen.push((text, qt_text_width(&galley), qt, galley.size().x));
            }
        });
        out.textures_delta.clear();
        // Within a pixel, and exact where the last letter stays inside its
        // advance.
        let wrong: Vec<_> = seen
            .iter()
            .filter(|(text, w, qt, _)| {
                let overhang = text.ends_with(['k', 'y', 'w']);
                *w != *qt && !(overhang && *qt - *w == 1.0)
            })
            .collect();
        assert!(wrong.is_empty(), "{seen:?}");
    }
}
