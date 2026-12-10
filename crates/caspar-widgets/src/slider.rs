//! `QSlider` (horizontal) as the style sheets draw it.

use egui::{Key, Rect, Response, Sense, Ui, Vec2, Widget, WidgetInfo};

use crate::style::{border, style};

/// A horizontal slider over whole numbers: the theme's groove, the filled
/// `::sub-page` left of the handle and `::add-page` right of it, and the
/// 8 px handle standing out 6 px above and below the groove, as the
/// original's `QSlider::*:horizontal` rules size them. Clicking jumps the
/// handle to the pointer and dragging follows it (the Inspector's sliders
/// are "jump to click" through their style).
pub struct Slider<'a> {
    value: &'a mut i32,
    min: i32,
    max: i32,
    width: f32,
}

impl<'a> Slider<'a> {
    /// A slider over `min..=max`, `width` wide.
    pub fn new(value: &'a mut i32, min: i32, max: i32, width: f32) -> Self {
        Self {
            value,
            min,
            max: max.max(min),
            width,
        }
    }
}

/// The slider's height: the handle (`QSlider` sizes itself to it).
pub const SLIDER_HEIGHT: f32 = 18.0;

impl Widget for Slider<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let s = style(ui.ctx());
        let st = &s.slider;
        let (rect, mut response) = ui.allocate_exact_size(
            Vec2::new(self.width, SLIDER_HEIGHT),
            Sense::click_and_drag(),
        );
        let rect = egui::emath::GuiRounding::round_to_pixels(rect, ui.pixels_per_point());
        let handle_w = st.handle_width + 2.0;
        let span = (rect.width() - handle_w).max(1.0);
        let range = (self.max - self.min).max(1) as f32;
        if let Some(pos) = response.interact_pointer_pos() {
            if response.is_pointer_button_down_on() || response.clicked() {
                let t = ((pos.x - rect.left() - handle_w / 2.0) / span).clamp(0.0, 1.0);
                let v = self.min + (t * range).round() as i32;
                if v != *self.value {
                    *self.value = v;
                    response.mark_changed();
                }
            }
        }
        if response.has_focus() {
            // QAbstractSlider: arrows a single step, Page Up/Down ten, Home/End
            // the ends.
            let step = ui.input(|i| {
                if i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::ArrowUp) {
                    Some(1)
                } else if i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowDown) {
                    Some(-1)
                } else if i.key_pressed(Key::PageUp) {
                    Some(10)
                } else if i.key_pressed(Key::PageDown) {
                    Some(-10)
                } else if i.key_pressed(Key::Home) {
                    Some(i32::MIN / 2)
                } else if i.key_pressed(Key::End) {
                    Some(i32::MAX / 2)
                } else {
                    None
                }
            });
            if let Some(step) = step {
                let v = self.value.saturating_add(step).clamp(self.min, self.max);
                if v != *self.value {
                    *self.value = v;
                    response.mark_changed();
                }
            }
        }
        let value = *self.value;
        response.widget_info(|| WidgetInfo::slider(ui.is_enabled(), f64::from(value), ""));
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let t = ((value - self.min) as f32 / range).clamp(0.0, 1.0);
            let handle_x = (rect.left() + span * t).round();
            // The groove: its height plus a 1 px border each side, centred.
            let groove_h = st.groove_height + 2.0;
            let top = (rect.center().y - groove_h / 2.0).round();
            let groove = Rect::from_min_size(
                egui::pos2(rect.left(), top),
                Vec2::new(rect.width(), groove_h),
            );
            if let Some(b) = &st.groove {
                b.paint(painter, groove, st.radius);
            }
            border(painter, groove, st.radius, st.groove_border);
            let sub = Rect::from_min_max(groove.min, egui::pos2(handle_x + 1.0, groove.max.y));
            if let Some(b) = &st.sub_page {
                b.paint(painter, sub, st.radius);
            }
            border(painter, sub, st.radius, st.page_border);
            let add = Rect::from_min_max(
                egui::pos2(handle_x + handle_w - 1.0, groove.min.y),
                groove.max,
            );
            if let Some(b) = &st.add_page {
                b.paint(painter, add, st.radius);
            }
            border(painter, add, st.radius, st.page_border);
            let handle = Rect::from_min_size(
                egui::pos2(handle_x, groove.min.y - st.handle_margin),
                Vec2::new(handle_w, groove_h + 2.0 * st.handle_margin),
            );
            let enabled = ui.is_enabled();
            let fill = if !enabled {
                None
            } else if response.hovered() || response.dragged() {
                st.handle_hover.as_ref().or(st.handle.as_ref())
            } else {
                st.handle.as_ref()
            };
            if let Some(b) = fill {
                b.paint(painter, handle, 0.0);
            }
            let line = match st.handle_hover_border {
                Some(c) if enabled && response.hovered() => c,
                _ => st.handle_border,
            };
            border(painter, handle, 0.0, line);
        }
        response
    }
}
