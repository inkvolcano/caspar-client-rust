//! `QCheckBox` as the style sheets draw it.

use egui::{Rect, Response, Role, Sense, TextStyle, Ui, Vec2, Widget, WidgetInfo, WidgetText};

use crate::images::Image;
use crate::style::{border, style};

/// The indicator: `*::indicator { width: 11px; height: 11px }` plus its 1 px
/// border.
pub const INDICATOR: f32 = 13.0;

/// From the indicator's left edge to the text (13 px box and Qt's 6 px
/// `PM_CheckBoxLabelSpacing`), measured on the original.
pub const TEXT_OFFSET: f32 = 19.0;

/// A check box with the theme's 13 px indicator and tick image. Rows of them
/// are [`crate::CHECK_PITCH`] apart, as in the original's forms. A drop-in for
/// `egui::Checkbox`.
pub struct CheckBox<'a> {
    checked: &'a mut bool,
    text: WidgetText,
}

impl<'a> CheckBox<'a> {
    /// A check box for `checked`, labelled `text` (may be empty).
    pub fn new(checked: &'a mut bool, text: impl Into<WidgetText>) -> Self {
        Self {
            checked,
            text: text.into(),
        }
    }

    /// A check box with no text beside it.
    pub fn without_text(checked: &'a mut bool) -> Self {
        Self::new(checked, "")
    }
}

/// `ui.checkbox(checked, text)` with the original's look.
pub fn checkbox(ui: &mut Ui, checked: &mut bool, text: impl Into<WidgetText>) -> Response {
    ui.add(CheckBox::new(checked, text))
}

impl Widget for CheckBox<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let CheckBox { checked, text } = self;
        let has_text = !text.is_empty();
        let accessible = text.text().to_string();
        let wrap_width = ui.available_width() - TEXT_OFFSET;
        let galley = has_text.then(|| text.into_galley(ui, None, wrap_width, TextStyle::Button));
        // The row is the pitch minus the layout's spacing, so that rows of
        // check boxes land CHECK_PITCH apart.
        let row = (crate::CHECK_PITCH - ui.spacing().item_spacing.y).max(INDICATOR + 1.0);
        let size = match &galley {
            Some(g) => Vec2::new(TEXT_OFFSET + g.size().x, row.max(g.size().y)),
            None => Vec2::new(INDICATOR, row),
        };
        let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
        if response.clicked() {
            *checked = !*checked;
            response.mark_changed();
        }
        response.widget_info(|| {
            WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *checked, &accessible)
        });

        if ui.is_rect_visible(rect) {
            let s = style(ui.ctx());
            let painter = ui.painter();
            let enabled = ui.is_enabled();
            let top = painter.round_to_pixel_center(rect.center().y - INDICATOR / 2.0) - 0.5;
            let indicator = Rect::from_min_size(
                egui::pos2(painter.round_to_pixel_center(rect.left()) - 0.5, top),
                Vec2::splat(INDICATOR),
            );
            if enabled {
                painter.rect_filled(indicator, 0.0, s.indicator.background);
            }
            let line = match s.indicator.hover_border {
                Some(c) if enabled && response.hovered() => c,
                _ => s.indicator.border,
            };
            border(painter, indicator, 0.0, line);
            if *checked {
                let tick = s.indicator.tick;
                Image::CheckboxChecked.paint_at(painter, indicator.min + Vec2::splat(1.0), tick);
            }
            if let Some(galley) = galley {
                // A disabled Ui fades everything it paints, text included.
                let colour = crate::style::control_text(ui);
                let pos = egui::pos2(
                    rect.left() + TEXT_OFFSET,
                    rect.center().y - galley.size().y / 2.0,
                );
                painter.galley(
                    crate::style::snap(ui.pixels_per_point(), pos),
                    galley,
                    colour,
                );
            }
            if response.has_focus() {
                painter.rect_stroke(
                    indicator.expand(1.0),
                    0.0,
                    ui.visuals().selection.stroke,
                    egui::StrokeKind::Outside,
                );
            }
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_the_original_pitch_apart() {
        let ctx = egui::Context::default();
        crate::test_frame(&ctx, egui::RawInput::default(), |ui| {
            let mut a = true;
            let mut b = false;
            let first = checkbox(ui, &mut a, "Show as button").rect;
            let second = checkbox(ui, &mut b, "Show next button").rect;
            assert_eq!(second.top() - first.top(), crate::CHECK_PITCH);
        });
    }

    #[test]
    fn text_starts_nineteen_pixels_after_the_box() {
        let ctx = egui::Context::default();
        crate::test_frame(&ctx, egui::RawInput::default(), |ui| {
            let mut a = true;
            let r = checkbox(ui, &mut a, "x").rect;
            assert!(r.width() > TEXT_OFFSET);
            let bare = ui.add(CheckBox::without_text(&mut a)).rect;
            assert_eq!(bare.width(), INDICATOR);
        });
    }
}
