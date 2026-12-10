//! `QPushButton` as the style sheets draw it.

use egui::{Rect, Response, Role, Sense, TextStyle, Ui, Vec2, Widget, WidgetInfo, WidgetText};

use crate::style::{border, qt_painter, style, text_colour};

/// A push button with the theme's fill (Curve and Light: a gradient), border,
/// padding and height (Flat: 23 px, its `min-height`/`max-height: 14px` plus
/// padding and border). A drop-in for `egui::Button::new(text)`.
pub struct Button {
    text: WidgetText,
}

impl Button {
    /// A button labelled `text`.
    pub fn new(text: impl Into<WidgetText>) -> Self {
        Self { text: text.into() }
    }
}

/// `ui.button(text)` with the original's look.
pub fn button(ui: &mut Ui, text: impl Into<WidgetText>) -> Response {
    ui.add(Button::new(text))
}

impl Widget for Button {
    fn ui(self, ui: &mut Ui) -> Response {
        let s = style(ui.ctx());
        let b = &s.button;
        let accessible = self.text.text().to_string();
        let galley = self.text.into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            ui.available_width() - 2.0 * b.padding_x - 2.0,
            TextStyle::Button,
        );
        let content_h = b.content_height.unwrap_or(galley.size().y);
        let size = Vec2::new(
            (galley.size().x + 2.0 * b.padding_x).max(b.min_width) + 2.0,
            content_h + b.padding_top + b.padding_bottom + 2.0,
        );
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let rect = egui::emath::GuiRounding::round_to_pixels(rect, ui.pixels_per_point());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &accessible));
        if ui.is_rect_visible(rect) {
            let enabled = ui.is_enabled();
            let painter = &qt_painter(ui);
            let brush = if !enabled {
                b.disabled_background
            } else if response.is_pointer_button_down_on() {
                b.pressed_background.or(b.hover_background).or(b.background)
            } else if response.hovered() {
                b.hover_background.or(b.background)
            } else {
                b.background
            };
            if let Some(brush) = brush {
                brush.paint(painter, rect, b.radius);
            }
            let line = match b.hover_border {
                Some(c) if enabled && response.hovered() => c,
                _ => b.border,
            };
            border(painter, rect, b.radius, line);
            // Qt centres the text in the padded contents box.
            let content = Rect::from_min_max(
                rect.min + Vec2::new(1.0, 1.0 + b.padding_top),
                rect.max - Vec2::new(1.0, 1.0 + b.padding_bottom),
            );
            let pos = content.center() - galley.size() / 2.0;
            painter.with_clip_rect(rect.shrink(1.0)).galley(
                crate::style::snap(ui.pixels_per_point(), pos),
                galley,
                text_colour(ui, &s),
            );
            if response.has_focus() {
                painter.rect_stroke(
                    rect,
                    0.0,
                    crate::style::focus_stroke(ui, &s),
                    egui::StrokeKind::Inside,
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
    fn flat_buttons_are_23_px_high_and_at_least_57_wide() {
        let ctx = egui::Context::default();
        crate::test_frame(&ctx, egui::RawInput::default(), |ui| {
            let r = button(ui, "OK").rect;
            assert_eq!(r.height(), 23.0);
            assert_eq!(r.width(), 57.0);
        });
    }
}
