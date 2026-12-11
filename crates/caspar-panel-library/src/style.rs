//! The Library's colours and fixed sizes, as the original's stylesheets give
//! them (item 183, visual parity).
//!
//! The panel does not read the stylesheets itself: the shell owns the theme
//! and fills a [`LibraryStyle`] from it (`caspar-ui`'s
//! `host::library_style`). [`LibraryStyle::default`] is the Flat theme, the
//! client's default, so a panel drawn without a host still looks like the
//! original.

use egui::{Color32, Rect, Stroke, StrokeKind, Vec2};

/// Row height of the Tools tree: 16 px icons, `setIndentation(10)`, Open
/// Sans 12 px (measured in the Qt build: 17 px).
pub const TOOL_ROW_HEIGHT: f32 = 17.0;
/// Row height of the media, template, data and preset trees (19 px in Qt).
pub const MEDIA_ROW_HEIGHT: f32 = 19.0;
/// A `QToolBox` page button is 25 px tall with its borders inside it: 24 px
/// plus one border.
pub const TOOLBOX_TAB_HEIGHT: f32 = 24.0;
/// `QToolBox::tab { padding-left: 6px }` plus the 4 px Qt leaves before the
/// title: the title starts 10 px into the button.
pub const TOOLBOX_TEXT_X: f32 = 10.0;

/// The colours the Library is painted in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LibraryStyle {
    /// `#treeWidget…` / `QTreeView` `background-color`.
    pub tree_background: Color32,
    /// `#treeWidgetTool`'s own `background-color` where a theme sets one
    /// (Light), else the same as [`Self::tree_background`].
    pub tool_tree_background: Color32,
    /// `#treeWidget…` `color`.
    pub tree_text: Color32,
    /// `QTreeView::item:selected` `background-color` (may be translucent).
    pub selected_background: Color32,
    /// `QTreeView::item:selected` `color`.
    pub selected_text: Color32,
    /// The Tools category rows' brush from `LibraryWidget.ui`.
    pub category_background: Color32,
    /// The Tools category rows' text.
    pub category_text: Color32,
    /// `QToolBox` `background-color`: behind the page headers.
    pub toolbox_background: Color32,
    /// `QToolBox { border-color }`: its 1 px frame (Flat sets none, so the
    /// frame is the tool box's own background).
    pub toolbox_border: Color32,
    /// `QToolBox { border-radius }`.
    pub toolbox_radius: f32,
    /// Whether `QToolBox::tab` has a top border (Curve, Light): every
    /// button but the first then starts with a line.
    pub tab_top_border: bool,
    /// The tab widget's pane (`#tabWidgetLibrary::pane`): its left and right
    /// border (Flat's is transparent, showing the pane's background).
    pub pane_side: Color32,
    /// The pane's bottom border.
    pub pane_bottom: Color32,
    /// `QTabWidget::pane { border-radius }`.
    pub pane_radius: f32,
    /// `QToolBox::tab` `background-color`, top and bottom (one colour twice
    /// for a solid fill; `None` for transparent).
    pub tab_fill: Option<(Color32, Color32)>,
    /// `QToolBox::tab` `border-color`: the line under each header.
    pub tab_line: Color32,
    /// The line under the open page's header: `LibrarySectionLineColor`,
    /// else `QToolBox::tab:selected` `border-bottom-color`.
    pub tab_line_selected: Color32,
    /// `QToolBox::tab:!selected` `color`.
    pub tab_text: Color32,
    /// The open page's header text (the widget's own text colour).
    pub tab_text_selected: Color32,
    /// `QToolBox::tab:!selected:hover` `color`.
    pub tab_text_hover: Color32,
    /// Where a page header's title starts in its button: `QToolBox::tab`
    /// `padding-left` plus 4 px ([`TOOLBOX_TEXT_X`] in Flat).
    pub tab_text_x: f32,
}

impl Default for LibraryStyle {
    /// Flat (`Stylesheets/Flat/Default.css` and `Extended.css`).
    fn default() -> Self {
        LibraryStyle {
            tree_background: Color32::from_rgb(35, 35, 35),
            tool_tree_background: Color32::from_rgb(35, 35, 35),
            tree_text: Color32::from_rgb(190, 190, 190),
            selected_background: Color32::from_rgba_unmultiplied(70, 115, 195, 64),
            selected_text: Color32::WHITE,
            category_background: Color32::from_rgb(45, 45, 45),
            category_text: Color32::WHITE,
            toolbox_background: Color32::from_rgb(45, 45, 45),
            toolbox_border: Color32::from_rgb(45, 45, 45),
            toolbox_radius: 0.0,
            tab_top_border: false,
            pane_side: Color32::from_rgb(35, 35, 35),
            pane_bottom: Color32::from_rgb(45, 45, 45),
            pane_radius: 0.0,
            tab_fill: None,
            tab_line: Color32::from_rgb(65, 65, 65),
            tab_line_selected: Color32::from_rgb(76, 175, 80),
            tab_text: Color32::from_rgb(190, 190, 190),
            tab_text_selected: Color32::from_rgb(255, 255, 255),
            tab_text_hover: Color32::WHITE,
            tab_text_x: TOOLBOX_TEXT_X,
        }
    }
}

/// Paints the tab widget's pane round `rect` (its left, right and bottom
/// borders; the tab bar draws the top) and returns the page inside it.
pub(crate) fn paint_pane(painter: &egui::Painter, rect: Rect, style: &LibraryStyle) -> Rect {
    let (l, r, b) = (rect.left(), rect.right(), rect.bottom());
    let px = |x: f32, y: f32, c: Color32| {
        painter.rect_filled(
            Rect::from_min_size(egui::pos2(x, y), Vec2::splat(1.0)),
            0.0,
            c,
        )
    };
    let corner = if style.pane_radius > 0.0 { 2.0 } else { 0.0 };
    painter.rect_filled(
        Rect::from_min_max(egui::pos2(l, rect.top()), egui::pos2(l + 1.0, b - corner)),
        0.0,
        style.pane_side,
    );
    painter.rect_filled(
        Rect::from_min_max(egui::pos2(r - 1.0, rect.top()), egui::pos2(r, b - corner)),
        0.0,
        style.pane_side,
    );
    painter.rect_filled(
        Rect::from_min_max(egui::pos2(l + corner, b - 1.0), egui::pos2(r - corner, b)),
        0.0,
        style.pane_bottom,
    );
    if corner > 0.0 {
        // Qt's 2 px rounded corner, antialiased: a quarter-covered pixel at
        // each end of the bend.
        let soft = style.pane_bottom.gamma_multiply(0.25);
        px(l, b - 2.0, soft);
        px(l + 1.0, b - 1.0, soft);
        px(r - 1.0, b - 2.0, soft);
        px(r - 2.0, b - 1.0, soft);
    }
    Rect::from_min_max(
        egui::pos2(l + 1.0, rect.top()),
        egui::pos2(r - 1.0, b - 1.0),
    )
}

/// Paints a 1 px frame round `rect` over `background`, its corners rounded
/// by `radius` as Qt draws a style sheet's `border-radius`.
pub(crate) fn paint_frame(
    painter: &egui::Painter,
    rect: Rect,
    background: Color32,
    border: Color32,
    radius: f32,
) {
    painter.rect_filled(rect, 0.0, background);
    painter.rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);
}
