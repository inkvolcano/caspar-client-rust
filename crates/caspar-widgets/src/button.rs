//! `QPushButton` as the style sheets draw it.

use egui::{Rect, Response, Role, Sense, TextStyle, Ui, Vec2, Widget, WidgetInfo, WidgetText};

use crate::style::{border, qt_painter, style, text_colour};

/// A push button with the theme's fill (Curve and Light: a gradient), border,
/// padding and height (Flat: 23 px, its `min-height`/`max-height: 14px` plus
/// padding and border). A drop-in for `egui::Button::new(text)`.
pub struct Button {
    text: WidgetText,
    width: Option<f32>,
}

impl Button {
    /// A button labelled `text`.
    pub fn new(text: impl Into<WidgetText>) -> Self {
        Self {
            text: text.into(),
            width: None,
        }
    }

    /// This wide, whatever its text: a button a Qt layout squeezed below its
    /// size hint keeps its text centred and cuts it at both ends, as
    /// QPushButton does.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// How wide the button is when nothing squeezes it (`sizeHint`, which
    /// `minimumSizeHint` equals for a push button): its text plus padding,
    /// never under `min-width`, plus the border.
    pub fn hint_width(ui: &Ui, text: &str) -> f32 {
        let s = style(ui.ctx());
        let b = &s.button;
        let galley = WidgetText::from(text).into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            TextStyle::Button,
        );
        galley.size().x.max(b.min_width) + 2.0 * b.padding_x + 2.0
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
        let galley = match self.width {
            Some(_) => self.text.into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                TextStyle::Button,
            ),
            None => self.text.into_galley(
                ui,
                Some(egui::TextWrapMode::Truncate),
                ui.available_width() - 2.0 * b.padding_x - 2.0,
                TextStyle::Button,
            ),
        };
        let content_h = b.content_height.unwrap_or(galley.size().y);
        let size = Vec2::new(
            self.width
                .unwrap_or(galley.size().x.max(b.min_width) + 2.0 * b.padding_x + 2.0),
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
            // Qt draws the text inside the padded contents rect: a squeezed
            // button cuts it at both ends there.
            let clip = if self.width.is_some() {
                rect.shrink2(Vec2::new(1.0 + b.padding_x, 1.0))
            } else {
                rect.shrink(1.0)
            };
            painter
                .with_clip_rect(clip.intersect(painter.clip_rect()))
                .galley(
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
    fn flat_buttons_are_23_px_high_and_at_least_77_wide() {
        // Qt's min-width is the contents box: 55 + 2 x 10 padding + 2 x 1
        // border. The C++ Inspector's Choose... and Clear are 77 wide.
        let ctx = egui::Context::default();
        crate::test_frame(&ctx, egui::RawInput::default(), |ui| {
            let r = button(ui, "OK").rect;
            assert_eq!(r.height(), 23.0);
            assert_eq!(r.width(), 77.0);
        });
    }

    #[test]
    fn a_squeezed_button_keeps_its_width() {
        let ctx = egui::Context::default();
        crate::test_frame(&ctx, egui::RawInput::default(), |ui| {
            let r = ui.add(Button::new("From Preview").width(77.0)).rect;
            assert_eq!(r.width(), 77.0);
        });
    }
}
