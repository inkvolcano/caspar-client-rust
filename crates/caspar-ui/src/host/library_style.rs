//! The Library's colours from the theme's stylesheets (item 183, visual
//! parity): what Qt applies to `LibraryWidget`'s tool box and trees, looked up
//! rule by rule as `QStyleSheetStyle` resolves them.

use crate::color::ToColor32;
use caspar_panel_library::LibraryStyle;
use eframe::egui::Color32;

use crate::theme::qss::{Fill, Stylesheet};
use crate::theme::Theme;

/// The Library's style in `theme`. `section_line` is the
/// `LibrarySectionLineColor` setting (empty when unset), which the original
/// appends as `QToolBox::tab:selected { border-bottom-color: … }`.
pub fn library_style(theme: Theme, section_line: &str) -> LibraryStyle {
    from_sheet(theme.stylesheet(), section_line)
}

fn from_sheet(sheet: &Stylesheet, section_line: &str) -> LibraryStyle {
    let flat = LibraryStyle::default();
    let colour = |selectors: &[&str], property: &str, fallback: Color32| {
        selectors
            .iter()
            .find_map(|s| sheet.color(s, property))
            .map_or(fallback, |c| c.to_color32())
    };

    let tree_background = colour(
        &["#treeWidgetVideo", "QTreeView"],
        "background-color",
        flat.tree_background,
    );
    let tree_text = colour(&["#treeWidgetVideo", "QTreeView"], "color", flat.tree_text);
    let tab_line = colour(&["QToolBox::tab"], "border-color", flat.tab_line);
    // What a rule without `color` inherits: `QWidget { color }`.
    let widget_text = colour(&["QWidget"], "color", flat.tab_text_selected);
    let category_background = colour(
        &[
            "QTreeWidget::item:has-children",
            "QTreeView::item:has-children",
        ],
        "background-color",
        flat.category_background,
    );
    let line_selected = qtcompat::color::from_style_sheet(section_line)
        .map(|c| c.to_color32())
        .unwrap_or_else(|| colour(&["QToolBox::tab:selected"], "border-bottom-color", tab_line));
    let toolbox_background = colour(&["QToolBox"], "background-color", flat.toolbox_background);
    // The pane's sides: its border colour, or, where that is transparent
    // (Flat), the pane's own background showing through.
    let pane_background = colour(
        &["#tabWidgetLibrary::pane", "QTabWidget::pane"],
        "background-color",
        flat.pane_side,
    );
    let pane_side = sheet
        .color("QTabWidget::pane", "border-color")
        .filter(|c| c.a > 0)
        .map_or(pane_background, |c| c.to_color32());
    let tab_fill = sheet
        .fill("QToolBox::tab", "background-color")
        .and_then(|fill| vertical(&fill));

    LibraryStyle {
        tree_background,
        tool_tree_background: colour(&["#treeWidgetTool"], "background-color", tree_background),
        tree_text: colour(&["#treeWidgetTool"], "color", tree_text),
        selected_background: colour(
            &["QTreeView::item:selected"],
            "background-color",
            flat.selected_background,
        ),
        selected_text: colour(&["QTreeView::item:selected"], "color", flat.selected_text),
        // `QTreeView::item:has-children` paints the category rows; their
        // white text is LibraryWidget.ui's. Light paints them white, which
        // leaves the original's labels white on white: the port uses the
        // theme's text colour there instead (DIFFERENCES.md).
        category_background,
        category_text: if category_background.r() > 128 {
            widget_text
        } else {
            flat.category_text
        },
        toolbox_background,
        tab_fill,
        tab_line,
        tab_line_selected: line_selected,
        tab_text: colour(&["QToolBox::tab:!selected"], "color", widget_text),
        tab_text_selected: colour(&["QToolBox::tab:selected"], "color", widget_text),
        tab_text_hover: colour(&["QToolBox::tab:!selected:hover"], "color", widget_text),
        tab_text_x: sheet
            .px("QToolBox::tab", "padding-left")
            .map_or(flat.tab_text_x, |p| p + 4.0),
        toolbox_border: colour(&["QToolBox"], "border-color", toolbox_background),
        toolbox_radius: sheet.px("QToolBox", "border-radius").unwrap_or(0.0),
        tab_top_border: sheet
            .px("QToolBox::tab", "border-top-width")
            .is_some_and(|w| w > 0.0),
        pane_side,
        pane_bottom: colour(
            &["#tabWidgetLibrary::pane", "QTabWidget::pane"],
            "border-bottom-color",
            pane_side,
        ),
        pane_radius: sheet.px("QTabWidget::pane", "border-radius").unwrap_or(0.0),
    }
}

/// A brush as top and bottom colours; `None` when transparent.
fn vertical(fill: &Fill) -> Option<(Color32, Color32)> {
    let (top, bottom) = match fill {
        Fill::Solid(c) => (*c, *c),
        Fill::Linear { start, end, .. } => {
            let dy = end[1] - start[1];
            if dy.abs() < f32::EPSILON {
                let c = fill.representative();
                (c, c)
            } else {
                (
                    fill.at((0.0 - start[1]) / dy),
                    fill.at((1.0 - start[1]) / dy),
                )
            }
        }
    };
    (top.a > 0 || bottom.a > 0).then(|| (top.to_color32(), bottom.to_color32()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_is_the_panel_default() {
        assert_eq!(library_style(Theme::Flat, ""), LibraryStyle::default());
    }

    // difference: panel-library/light-s-tools-category-rows
    #[test]
    fn curve_and_light_have_gradient_headers_and_their_own_trees() {
        let curve = library_style(Theme::Curve, "");
        assert_eq!(curve.tree_background, Color32::from_rgb(55, 55, 55));
        assert_eq!(
            curve.tab_fill,
            Some((Color32::from_rgb(80, 80, 80), Color32::from_rgb(60, 60, 60)))
        );
        let light = library_style(Theme::Light, "");
        assert_eq!(light.tool_tree_background, Color32::from_rgb(248, 248, 248));
        assert_eq!(light.tree_background, Color32::from_rgb(255, 255, 255));
        assert_eq!(light.tree_text, Color32::from_rgb(100, 100, 100));
        assert_eq!(light.tab_text_x, 24.0);
        assert!(light.tab_top_border);
        assert_eq!(curve.pane_side, Color32::from_rgb(42, 42, 42));
        assert_eq!(curve.toolbox_border, Color32::from_rgb(42, 42, 42));
        assert_eq!(light.tab_text, Color32::from_rgb(34, 34, 34));
        assert_eq!(light.category_text, Color32::from_rgb(34, 34, 34));
    }

    #[test]
    fn the_section_line_setting_wins() {
        let style = library_style(Theme::Flat, "#ff0000");
        assert_eq!(style.tab_line_selected, Color32::from_rgb(255, 0, 0));
    }
}
