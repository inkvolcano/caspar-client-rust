//! The Library's colours and fixed sizes, as the original's stylesheets give
//! them (item 183, visual parity).
//!
//! The panel does not read the stylesheets itself: the shell owns the theme
//! and fills a [`LibraryStyle`] from it (`caspar-ui`'s
//! `host::library_style`). [`LibraryStyle::default`] is the Flat theme, the
//! client's default, so a panel drawn without a host still looks like the
//! original.

use egui::Color32;

/// Row height of the Tools tree: 16 px icons, `setIndentation(10)`, Open
/// Sans 12 px (measured in the Qt build: 17 px).
pub const TOOL_ROW_HEIGHT: f32 = 17.0;
/// Row height of the media, template, data and preset trees (19 px in Qt).
pub const MEDIA_ROW_HEIGHT: f32 = 19.0;
/// A `QToolBox` page header: 24 px plus its 1 px bottom border.
pub const TOOLBOX_TAB_HEIGHT: f32 = 24.0;
/// `QToolBox::tab { padding-left: 6px }`, plus the tool box's 1 px frame
/// and the button's own margin: the title starts 13 px in.
pub const TOOLBOX_TEXT_X: f32 = 13.0;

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
    /// Where a page header's title starts: `QToolBox::tab` `padding-left`
    /// plus 7 px ([`TOOLBOX_TEXT_X`] in Flat).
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

/// Paints a vertical two-colour fill, `top` at the top edge.
pub(crate) fn paint_vertical(
    painter: &egui::Painter,
    rect: egui::Rect,
    top: Color32,
    bottom: Color32,
) {
    if top == bottom {
        painter.rect_filled(rect, 0.0, top);
        return;
    }
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}
