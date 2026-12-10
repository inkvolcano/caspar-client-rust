//! The Action panel's look in each theme, from the original style sheets
//! (`Widgets/Stylesheets/<Theme>/{Default,Extended}.css`) and measured by the
//! oracle where Qt computes it.

use egui::Color32;

/// The three themes the original ships.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    /// The `Curve` theme.
    Curve,
    #[default]
    /// The `Flat` theme (the default).
    Flat,
    /// The `Light` theme.
    Light,
}

impl Theme {
    /// Every theme, in the order the settings list them.
    pub const ALL: [Theme; 3] = [Theme::Curve, Theme::Flat, Theme::Light];

    /// The name the settings and the stylesheet folders use.
    pub fn name(self) -> &'static str {
        match self {
            Theme::Curve => "Curve",
            Theme::Flat => "Flat",
            Theme::Light => "Light",
        }
    }

    /// The theme called `name` (as [`Theme::name`] gives it), if any.
    pub fn from_name(name: &str) -> Option<Theme> {
        Theme::ALL.into_iter().find(|t| t.name() == name)
    }

    /// The panel's look in this theme.
    pub fn style(self) -> &'static ActionStyle {
        match self {
            Theme::Curve => &CURVE,
            Theme::Flat => &FLAT,
            Theme::Light => &LIGHT,
        }
    }
}

/// A style sheet fill: plain, or a vertical `qlineargradient` from top to
/// bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    /// One colour.
    Solid(Color32),
    /// A gradient from `top` to `bottom`.
    Vertical {
        /// The colour at the top edge.
        top: Color32,
        /// The colour at the bottom edge.
        bottom: Color32,
    },
}

/// Everything the panel paints.
#[derive(Debug, Clone, PartialEq)]
pub struct ActionStyle {
    /// `#listWidgetAction { background-color }`.
    pub list_background: Color32,
    /// `#listWidgetAction::item { background-color }`.
    pub item_fill: Fill,
    /// `#listWidgetAction::item:hover`, where the theme has one.
    pub item_hover_fill: Option<Fill>,
    /// `#listWidgetAction::item { border-color }`, 1 px.
    pub item_border: Color32,
    /// `#listWidgetAction::item { border-radius }`.
    pub item_radius: u8,
    /// The list's text colour (its palette's Text role).
    pub text: Color32,
    /// The text colour of the selected tile. Flat's
    /// `QListView::item:selected` sets white; its background is overridden
    /// by `#listWidgetAction::item`, so a selected tile looks unselected
    /// apart from the text, in every theme.
    pub selected_text: Color32,
    /// `QTabBar::tab:selected { background-color }`: the one tab is always
    /// selected.
    pub tab_fill: Fill,
    /// `PM_ScrollBarExtent` under the theme, which moves the wrap points.
    pub scrollbar_extent: i32,
    /// The "Actions" tab's size under the theme with the original's
    /// Open Sans 12 px.
    pub tab_size: (i32, i32),
    /// The list's 1 px frame, right under the tab (`QTabWidget::pane` /
    /// `QListView` border; measured in the Qt renders, item 183).
    pub frame: Color32,
}

const fn grey(v: u8) -> Color32 {
    Color32::from_rgb(v, v, v)
}

/// The `Flat` theme's look.
pub static FLAT: ActionStyle = ActionStyle {
    list_background: grey(65),
    item_fill: Fill::Solid(grey(28)),
    item_hover_fill: None,
    item_border: grey(65),
    item_radius: 0,
    text: grey(255),
    selected_text: grey(255),
    tab_fill: Fill::Solid(Color32::from_rgb(70, 115, 195)),
    scrollbar_extent: 17,
    tab_size: (61, 22),
    frame: grey(65),
};

/// The `Curve` theme's look.
pub static CURVE: ActionStyle = ActionStyle {
    list_background: grey(64),
    item_fill: Fill::Vertical {
        top: grey(80),
        bottom: grey(60),
    },
    item_hover_fill: Some(Fill::Vertical {
        top: grey(90),
        bottom: grey(60),
    }),
    item_border: grey(42),
    item_radius: 2,
    text: grey(255),
    selected_text: grey(255),
    tab_fill: Fill::Vertical {
        top: grey(90),
        bottom: grey(60),
    },
    scrollbar_extent: 12,
    tab_size: (83, 24),
    frame: grey(42),
};

/// The `Light` theme's look.
pub static LIGHT: ActionStyle = ActionStyle {
    list_background: grey(240),
    item_fill: Fill::Vertical {
        top: grey(245),
        bottom: grey(230),
    },
    item_hover_fill: Some(Fill::Vertical {
        top: grey(235),
        bottom: grey(220),
    }),
    item_border: grey(190),
    item_radius: 2,
    text: grey(34),
    selected_text: grey(34),
    tab_fill: Fill::Vertical {
        top: grey(235),
        bottom: grey(220),
    },
    scrollbar_extent: 12,
    tab_size: (83, 23),
    frame: grey(190),
};

/// Paints a style sheet fill into `rect`.
pub fn paint_fill(painter: &egui::Painter, rect: egui::Rect, fill: Fill, radius: u8) {
    match fill {
        Fill::Solid(c) => {
            painter.rect_filled(rect, radius, c);
        }
        Fill::Vertical { top, bottom } => {
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(rect.left_top(), top);
            mesh.colored_vertex(rect.right_top(), top);
            mesh.colored_vertex(rect.left_bottom(), bottom);
            mesh.colored_vertex(rect.right_bottom(), bottom);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(1, 3, 2);
            painter.add(egui::Shape::mesh(mesh));
        }
    }
}
