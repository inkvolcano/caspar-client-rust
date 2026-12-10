//! `QSlider` (horizontal) as the style sheets draw it.

use egui::{EventFilter, Key, Rect, Response, Sense, Ui, Vec2, Widget, WidgetInfo};

use crate::style::{border, style};

/// A horizontal slider over whole numbers: the theme's groove, the filled
/// `::sub-page` left of the handle and `::add-page` right of it, and the
/// 8 px handle standing out 6 px above and below the groove, as the
/// original's `QSlider::*:horizontal` rules size them. Clicking jumps the
/// handle to the pointer and dragging follows it (the Inspector's sliders
/// are "jump to click" through their style).
///
/// Like a `QSlider` with `Qt::StrongFocus`: a click takes the focus, and
/// while it has it the arrows step by the single step and keep the focus,
/// Page Up/Down by the page step. The wheel steps it as
/// `QAbstractSlider::scrollByDelta` does (three single steps a notch, a page
/// with Ctrl or Shift, never more than a page); with
/// [`wheel_needs_focus`](Self::wheel_needs_focus) only once it has the focus.
pub struct Slider<'a> {
    value: &'a mut i32,
    min: i32,
    max: i32,
    width: f32,
    single_step: i32,
    page_step: i32,
    wheel_needs_focus: bool,
}

impl<'a> Slider<'a> {
    /// A slider over `min..=max`, `width` wide.
    pub fn new(value: &'a mut i32, min: i32, max: i32, width: f32) -> Self {
        Self {
            value,
            min,
            max: max.max(min),
            width,
            single_step: 1,
            page_step: 10,
            wheel_needs_focus: false,
        }
    }

    /// `QAbstractSlider::singleStep` and `pageStep` (Qt's defaults are 1
    /// and 10).
    pub fn steps(mut self, single: i32, page: i32) -> Self {
        self.single_step = single.max(1);
        self.page_step = page.max(1);
        self
    }

    /// Take the wheel only while focused (the original's `WheelGuard`, so
    /// scrolling a form over a slider scrolls the form).
    pub fn wheel_needs_focus(mut self, needs: bool) -> Self {
        self.wheel_needs_focus = needs;
        self
    }
}

/// `QApplication::wheelScrollLines()`.
const WHEEL_SCROLL_LINES: f32 = 3.0;
/// egui points of a pixel-precise wheel (a touchpad) that make one notch.
const POINTS_PER_NOTCH: f32 = 50.0;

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
        if response.drag_started() || response.clicked() {
            // Qt::StrongFocus: a click focuses the slider.
            response.request_focus();
        }
        let enabled = ui.is_enabled();
        if response.has_focus() {
            // The arrows step the slider, not egui's focus.
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    response.id,
                    EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..Default::default()
                    },
                );
            });
            // QAbstractSlider: arrows a single step, Page Up/Down a page,
            // Home/End the ends.
            let (single, page) = (self.single_step, self.page_step);
            let step = ui.input(|i| {
                if i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::ArrowUp) {
                    Some(single)
                } else if i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowDown) {
                    Some(-single)
                } else if i.key_pressed(Key::PageUp) {
                    Some(page)
                } else if i.key_pressed(Key::PageDown) {
                    Some(-page)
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
        // ---- the wheel (QAbstractSlider::scrollByDelta) ----
        let wheel_id = response.id.with("wheel");
        if enabled
            && ui.rect_contains_pointer(rect)
            && (response.has_focus() || !self.wheel_needs_focus)
        {
            let notches: Vec<(f32, bool)> = ui.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::MouseWheel {
                            delta,
                            modifiers,
                            unit,
                            ..
                        } if delta.y != 0.0 => {
                            let n = match unit {
                                egui::MouseWheelUnit::Line => delta.y,
                                egui::MouseWheelUnit::Page => delta.y * WHEEL_SCROLL_LINES,
                                egui::MouseWheelUnit::Point => delta.y / POINTS_PER_NOTCH,
                            };
                            Some((n, modifiers.ctrl || modifiers.command || modifiers.shift))
                        }
                        _ => None,
                    })
                    .collect()
            });
            let mut offset: f32 = ui.data(|d| d.get_temp(wheel_id)).unwrap_or(0.0);
            for (n, page) in notches {
                offset += if page {
                    n * self.page_step as f32
                } else {
                    n * WHEEL_SCROLL_LINES * self.single_step as f32
                };
                let steps = (offset.trunc() as i32).clamp(-self.page_step, self.page_step);
                offset -= steps as f32;
                let v = self.value.saturating_add(steps).clamp(self.min, self.max);
                if v != *self.value {
                    *self.value = v;
                    response.mark_changed();
                }
            }
            ui.data_mut(|d| d.insert_temp(wheel_id, offset));
            // The slider takes the wheel: nothing behind it scrolls.
            ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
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

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Modifiers, PointerButton, Pos2};

    /// One frame with a Rotation-like slider over two other widgets'
    /// neighbours (a slider above, one below), so egui's arrow-key focus
    /// navigation has somewhere to go.
    fn frame(ctx: &egui::Context, events: Vec<egui::Event>, value: &mut i32) -> Response {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 200.0))),
            events,
            ..Default::default()
        };
        let mut out = None;
        let (mut above, mut below) = (0, 0);
        crate::test_frame(ctx, input, |ui| {
            ui.add(Slider::new(&mut above, 0, 100, 200.0));
            out = Some(
                ui.add(
                    Slider::new(value, -36000, 36000, 200.0)
                        .steps(100, 1000)
                        .wheel_needs_focus(true),
                ),
            );
            ui.add(Slider::new(&mut below, 0, 100, 200.0));
        });
        out.expect("drawn")
    }

    fn key(k: Key) -> egui::Event {
        egui::Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    fn wheel(lines: f32) -> egui::Event {
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: Vec2::new(0.0, lines),
            modifiers: Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        }
    }

    fn click(at: Pos2) -> Vec<egui::Event> {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        vec![egui::Event::PointerMoved(at), button(true), button(false)]
    }

    /// InspectorRotationWidget.ui (singleStep 100, pageStep 1000) under
    /// WheelGuard's StrongFocus.
    #[test]
    fn a_clicked_slider_keeps_the_focus_and_steps_by_its_own_steps() {
        let ctx = egui::Context::default();
        let mut v = 0;
        let r = frame(&ctx, vec![], &mut v);
        let centre = r.rect.center();
        // Not focused yet: the wheel scrolls past it.
        frame(
            &ctx,
            vec![egui::Event::PointerMoved(centre), wheel(1.0)],
            &mut v,
        );
        assert_eq!(v, 0, "an unfocused guarded slider ignores the wheel");
        frame(&ctx, click(centre), &mut v);
        let r = frame(&ctx, vec![], &mut v);
        assert!(r.has_focus(), "a click focuses the slider");
        let clicked = v;
        for k in [Key::ArrowRight, Key::ArrowUp, Key::ArrowRight] {
            let r = frame(&ctx, vec![key(k)], &mut v);
            assert!(r.has_focus(), "{k:?} keeps the focus on the slider");
        }
        assert_eq!(v, clicked + 300, "three single steps of 100");
        frame(&ctx, vec![key(Key::PageDown)], &mut v);
        assert_eq!(v, clicked - 700, "a page of 1000");
        frame(&ctx, vec![key(Key::ArrowDown)], &mut v);
        assert_eq!(v, clicked - 800);
        // Focused: a notch is three single steps.
        frame(&ctx, vec![wheel(1.0)], &mut v);
        assert_eq!(v, clicked - 500);
        // Half notches add up.
        frame(&ctx, vec![wheel(-0.5)], &mut v);
        frame(&ctx, vec![wheel(-0.5)], &mut v);
        assert_eq!(v, clicked - 800);
    }
}
