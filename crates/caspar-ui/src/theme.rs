//! The three themes of `Widgets/Stylesheets` (Curve, Flat, Light) as egui
//! visuals, the Open Sans fonts `Shell/Main.cpp` loads, and the font size
//! setting.
//!
//! Each palette is read off the theme's `Default.css`: the colours of the
//! `QWidget`, `QTreeWidget`, `QTabBar`, `QMenu`, `QPushButton` and `QScrollBar`
//! rules, which between them paint almost every pixel of the window. Qt
//! gradients (Curve and Light buttons and tabs) have no egui equivalent and are
//! flattened to the colour halfway between their two stops.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
};
use std::sync::Arc;

use crate::color::Rgba;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Theme {
    Curve,
    Flat,
    Light,
}

impl Theme {
    /// The names Settings offers and stores in the `Theme` row.
    pub const ALL: [Theme; 3] = [Theme::Curve, Theme::Flat, Theme::Light];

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

    pub fn palette(self) -> Palette {
        match self {
            Theme::Flat => Palette {
                dark: true,
                window: Rgba::opaque(45, 45, 45),
                base: Rgba::opaque(28, 28, 28),
                border: Rgba::opaque(65, 65, 65),
                text: Rgba::opaque(255, 255, 255),
                text_dim: Rgba::opaque(190, 190, 190),
                disabled: Rgba::opaque(128, 128, 128),
                accent: Rgba::opaque(70, 115, 195),
                selection: Rgba::new(70, 115, 195, 64),
                button: Rgba::opaque(35, 35, 35),
                button_hover_border: Rgba::opaque(70, 115, 195),
                menu: Rgba::opaque(35, 35, 35),
                tab: Rgba::new(0, 0, 0, 0),
                tab_selected: Rgba::opaque(70, 115, 195),
                pane_line: Rgba::opaque(70, 115, 195),
                scroll_handle: Rgba::opaque(65, 65, 65),
            },
            Theme::Curve => Palette {
                dark: true,
                window: Rgba::opaque(64, 64, 64),
                base: Rgba::opaque(55, 55, 55),
                border: Rgba::opaque(42, 42, 42),
                text: Rgba::opaque(255, 255, 255),
                text_dim: Rgba::opaque(255, 255, 255),
                disabled: Rgba::opaque(128, 128, 128),
                accent: Rgba::opaque(80, 80, 80),
                selection: Rgba::opaque(80, 80, 80),
                button: Rgba::opaque(70, 70, 70),
                button_hover_border: Rgba::opaque(42, 42, 42),
                menu: Rgba::opaque(60, 60, 60),
                tab: Rgba::opaque(70, 70, 70),
                tab_selected: Rgba::opaque(75, 75, 75),
                pane_line: Rgba::opaque(42, 42, 42),
                scroll_handle: Rgba::opaque(70, 70, 70),
            },
            Theme::Light => Palette {
                dark: false,
                window: Rgba::opaque(240, 240, 240),
                base: Rgba::opaque(255, 255, 255),
                border: Rgba::opaque(190, 190, 190),
                text: Rgba::opaque(34, 34, 34),
                text_dim: Rgba::opaque(34, 34, 34),
                disabled: Rgba::opaque(160, 160, 160),
                accent: Rgba::opaque(200, 220, 255),
                selection: Rgba::opaque(200, 220, 255),
                button: Rgba::opaque(238, 238, 238),
                button_hover_border: Rgba::opaque(190, 190, 190),
                menu: Rgba::opaque(248, 248, 248),
                tab: Rgba::opaque(238, 238, 238),
                tab_selected: Rgba::opaque(228, 228, 228),
                pane_line: Rgba::opaque(190, 190, 190),
                scroll_handle: Rgba::opaque(180, 180, 180),
            },
        }
    }
}

/// The colours one theme paints with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub dark: bool,
    /// `QWidget { background-color }`: panels and the window.
    pub window: Rgba,
    /// `QTreeWidget` / `QLineEdit`: lists, trees and text fields.
    pub base: Rgba,
    pub border: Rgba,
    pub text: Rgba,
    /// Unselected tabs and menu bar items.
    pub text_dim: Rgba,
    pub disabled: Rgba,
    pub accent: Rgba,
    /// Selected rows and menu items.
    pub selection: Rgba,
    pub button: Rgba,
    pub button_hover_border: Rgba,
    /// `QMenu` and `QDialog`.
    pub menu: Rgba,
    pub tab: Rgba,
    pub tab_selected: Rgba,
    /// The line under a tab bar (`QTabWidget::pane { border-top-color }`).
    pub pane_line: Rgba,
    pub scroll_handle: Rgba,
}

impl Palette {
    pub fn visuals(&self) -> egui::Visuals {
        let c = |c: Rgba| c.to_color32();
        let mut v = if self.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        v.override_text_color = Some(c(self.text));
        v.panel_fill = c(self.window);
        v.window_fill = c(self.menu);
        v.window_stroke = Stroke::new(1.0, c(self.border));
        v.extreme_bg_color = c(self.base);
        v.faint_bg_color = c(self.window);
        v.selection.bg_fill = c(self.selection);
        v.selection.stroke = Stroke::new(1.0, c(self.text));
        v.hyperlink_color = c(self.accent);
        v.window_corner_radius = CornerRadius::ZERO;
        v.menu_corner_radius = CornerRadius::ZERO;

        let flat = CornerRadius::ZERO;
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = c(self.window);
        w.noninteractive.weak_bg_fill = c(self.window);
        w.noninteractive.bg_stroke = Stroke::new(1.0, c(self.border));
        w.noninteractive.fg_stroke = Stroke::new(1.0, c(self.text));
        w.noninteractive.corner_radius = flat;
        for state in [&mut w.inactive, &mut w.open] {
            state.bg_fill = c(self.button);
            state.weak_bg_fill = c(self.button);
            state.bg_stroke = Stroke::new(1.0, c(self.border));
            state.fg_stroke = Stroke::new(1.0, c(self.text));
            state.corner_radius = flat;
        }
        for state in [&mut w.hovered, &mut w.active] {
            state.bg_fill = c(self.button);
            state.weak_bg_fill = c(self.button);
            state.bg_stroke = Stroke::new(1.0, c(self.button_hover_border));
            state.fg_stroke = Stroke::new(1.0, c(self.text));
            state.corner_radius = flat;
        }
        v
    }

    /// The dock's tab bars, separators and drop overlay in the theme's colours.
    pub fn dock_style(&self, style: &egui::Style) -> egui_dock::Style {
        let c = |c: Rgba| c.to_color32();
        let mut dock = egui_dock::Style::from_egui(style);
        dock.tab_bar.bg_fill = c(self.window);
        dock.tab_bar.hline_color = c(self.pane_line);
        dock.tab_bar.corner_radius = CornerRadius::ZERO;
        dock.tab_bar.height = 21.0;
        dock.separator.width = 4.0;
        dock.separator.color_idle = c(self.window);
        dock.separator.color_hovered = c(self.border);
        dock.separator.color_dragged = c(self.accent);
        dock.tab.tab_body.bg_fill = c(self.window);
        dock.tab.tab_body.stroke = Stroke::NONE;
        dock.tab.tab_body.corner_radius = CornerRadius::ZERO;
        dock.tab.hline_below_active_tab_name = false;
        dock.tab.active.bg_fill = c(self.tab_selected);
        dock.tab.active.text_color = c(self.text);
        dock.tab.active.outline_color = c(self.border);
        dock.tab.active.corner_radius = CornerRadius::ZERO;
        dock.tab.focused = dock.tab.active.clone();
        dock.tab.inactive.bg_fill = c(self.tab);
        dock.tab.inactive.text_color = c(self.text_dim);
        dock.tab.inactive.outline_color = c(self.border);
        dock.tab.inactive.corner_radius = CornerRadius::ZERO;
        dock.tab.hovered = dock.tab.inactive.clone();
        dock.tab.hovered.text_color = c(self.text);
        dock.tab.active_with_kb_focus = dock.tab.active.clone();
        dock.tab.focused_with_kb_focus = dock.tab.active.clone();
        dock.tab.inactive_with_kb_focus = dock.tab.inactive.clone();
        dock.overlay.selection_color = c(self.selection);
        dock
    }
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

const OPEN_SANS_REGULAR: &[u8] = include_bytes!("../assets/fonts/OpenSans-Regular.ttf");
const OPEN_SANS_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/OpenSans-Semibold.ttf");
const OPEN_SANS_BOLD: &[u8] = include_bytes!("../assets/fonts/OpenSans-Bold.ttf");

/// The name bold text is drawn with (`FontFamily::Name`).
pub const BOLD: &str = "OpenSansBold";

/// `loadFonts`: Open Sans, Semibold on Windows (where Regular looks thin at
/// these sizes) and Regular elsewhere.
pub fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let body = if cfg!(windows) {
        OPEN_SANS_SEMIBOLD
    } else {
        OPEN_SANS_REGULAR
    };
    fonts
        .font_data
        .insert("OpenSans".into(), Arc::new(FontData::from_static(body)));
    fonts
        .font_data
        .insert(BOLD.into(), Arc::new(FontData::from_static(OPEN_SANS_BOLD)));
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "OpenSans".into());
    fonts.families.insert(
        FontFamily::Name(BOLD.into()),
        vec![BOLD.into(), "OpenSans".into()],
    );
    fonts
}

/// Applies a theme and font size to the whole UI.
pub fn apply(ctx: &egui::Context, theme: Theme, font_px: f32) {
    let palette = theme.palette();
    ctx.set_visuals(palette.visuals());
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
    });
}

/// A theme's colour as egui wants it; for panels that paint by hand.
pub fn color(c: Rgba) -> Color32 {
    c.to_color32()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_names_round_trip() {
        for theme in Theme::ALL {
            assert_eq!(Theme::from_config(theme.name()), theme);
        }
        assert_eq!(Theme::from_config(""), Theme::Flat);
    }

    #[test]
    fn flat_palette_matches_its_stylesheet() {
        // Flat/Default.css: QWidget, QTreeWidget, QTabBar::tab:selected.
        let p = Theme::Flat.palette();
        assert_eq!(p.window, Rgba::opaque(45, 45, 45));
        assert_eq!(p.base, Rgba::opaque(28, 28, 28));
        assert_eq!(p.tab_selected, Rgba::opaque(70, 115, 195));
        assert_eq!(p.selection, Rgba::new(70, 115, 195, 64));
    }

    #[test]
    fn light_is_the_only_light_theme() {
        assert!(Theme::Flat.palette().dark);
        assert!(Theme::Curve.palette().dark);
        assert!(!Theme::Light.palette().dark);
    }

    #[test]
    fn font_size_falls_back_to_twelve() {
        assert_eq!(font_size("14"), 14.0);
        assert_eq!(font_size(""), 12.0);
        assert_eq!(font_size("0"), 12.0);
        assert_eq!(font_size("big"), 12.0);
    }
}
