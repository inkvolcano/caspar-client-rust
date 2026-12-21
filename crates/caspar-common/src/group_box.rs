//! A `QGroupBox` as the client's style sheets draw it, so a box built in
//! code (`new QGroupBox(title)` with a layout in it) takes the pixels the C++
//! one does and its contents fill it as a Qt layout fills its widget.
//!
//! The three sheets give every `QGroupBox` `margin: 4px; padding: 2px;
//! border-width: 1px` and no `border-style`, so no frame is drawn but the
//! box model still keeps 7 px on each side. The title sits over the top
//! edge (`subcontrol-origin: border; top: -1.7ex; left: 5px; padding:
//! 7px`): its text starts 18 px in from the box and its line 4 px above it,
//! measured from the C++ Settings dialog (`tests/visual/settings`). The
//! layout inside adds its own contents margins on top of the 7 px:
//! `spaceOutGroup`'s (10, 18, 10, 10), or the style's 9 px when the code
//! sets none ([`DEFAULT_LAYOUT_MARGINS`]).

use egui::{pos2, vec2, Margin, Rect, Ui, UiBuilder};

/// `margin` + `border-width` + `padding` of the sheets' `QGroupBox` rule.
pub const BOX_INSET: f32 = 7.0;

/// Where the title's text starts, from the box's left edge.
pub const TITLE_X: f32 = 18.0;

/// How far the title's line starts above the box's top edge.
pub const TITLE_RISE: f32 = 4.0;

/// The layout margins Qt's style gives a layout whose code sets none.
pub const DEFAULT_LAYOUT_MARGINS: Margin = Margin::same(9);

/// `spaceOutGroup` in `SettingsDialog.cpp`: `setContentsMargins(10, 18, 10,
/// 10)` (and 8 px of spacing, which the caller applies).
pub const SPACED_OUT_MARGINS: Margin = Margin {
    left: 10,
    right: 10,
    top: 18,
    bottom: 10,
};

/// Draws a group box titled `title`, as wide as `ui` has room for, with
/// `add` laid out inside `margins` (the inner layout's contents margins).
/// Returns what `add` returned and the box's rect.
pub fn group_box<R>(
    ui: &mut Ui,
    title: &str,
    margins: Margin,
    add: impl FnOnce(&mut Ui) -> R,
) -> (R, Rect) {
    let inset = BOX_INSET as i8;
    let frame = egui::Frame::new().inner_margin(Margin {
        left: inset + margins.left,
        right: inset + margins.right,
        top: inset + margins.top,
        bottom: inset + margins.bottom,
    });
    let shown = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    });
    let rect = shown.response.rect;
    if !title.is_empty() {
        // A child that does not move the parent's cursor: the title lies over
        // the box's top edge, above where the box started.
        let line = crate::dialog::qt_line_height(ui);
        let title_rect = Rect::from_min_size(
            pos2(rect.left() + TITLE_X, rect.top() - TITLE_RISE),
            vec2((rect.width() - TITLE_X).max(0.0), line),
        );
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(title_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        child.add(egui::Label::new(title).selectable(false));
    }
    (shown.inner, rect)
}

/// The widths `count` boxes sharing `width` in a `QHBoxLayout` get, `spacing`
/// apart, each with the same stretch: whole pixels, the remainder spread as
/// `qGeomCalc` spreads it (each box ends on the rounded running share).
pub fn shares(width: f32, count: usize, spacing: f32) -> Vec<f32> {
    if count == 0 {
        return Vec::new();
    }
    let share = ((width - spacing * (count - 1) as f32) / count as f32).max(0.0);
    (0..count)
        .map(|i| ((i + 1) as f32 * share).round() - (i as f32 * share).round())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_lists_share_the_settings_page_as_qt_does() {
        // The Layout tab's five group boxes in the 1000 px dialog
        // (tests/visual/settings): 742 px, 6 px apart.
        assert_eq!(
            shares(742.0, 5, 6.0),
            vec![144.0, 143.0, 144.0, 143.0, 144.0]
        );
        assert!(shares(10.0, 0, 6.0).is_empty());
    }
}
