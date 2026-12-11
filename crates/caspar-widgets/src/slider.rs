//! `QSlider` (horizontal), the way Qt moves it, painted like egui's slider.
//!
//! egui's own slider jumps to wherever it is pressed and writes on the
//! press. Qt's does not, and the original's Inspector writes from its
//! sliders' `valueChanged` (and, for the chroma key, `sliderMoved`), so when
//! a value lands depends on these rules (item 399):
//!
//! * a press on the handle grabs it where it was hit: nothing changes until
//!   the pointer moves, and then the handle keeps that offset to the pointer
//!   (`QSlider::mousePressEvent`, `clickOffset`). Each move is a
//!   `sliderMoved` and, as tracking is on, a `valueChanged`;
//! * a left press on the groove pages one `pageStep` towards the pointer
//!   (`SH_Slider_PageSetButtons`), and held, pages again after 500 ms and then
//!   every 50 ms (`setRepeatAction`) until it is let go, past the pointer if
//!   need be (`SH_Slider_StopMouseOverSlider` is off but on macOS);
//! * with the focus: Right and Up a `singleStep` up, Left and Down one down,
//!   Page Up and Page Down a `pageStep`, Home and End to the ends;
//! * the wheel scrolls `wheelScrollLines` (3) single steps a notch, a page
//!   with Ctrl or Shift; under `WheelGuard` only once the slider has focus.
//!
//! Only a drag is a `sliderMoved` ([`SliderResponse::moved`]).

use egui::{NumExt as _, Pos2, Rect, Response, Sense, Ui, WidgetInfo};

/// Qt's `QAbstractSlider` repeat delays (`setRepeatAction(action, 500, 50)`).
const REPEAT_FIRST: f64 = 0.5;
const REPEAT_NEXT: f64 = 0.05;

/// What a press grabbed, kept between frames.
#[derive(Clone, Copy, Debug, Default)]
struct Grab {
    /// The handle: grabbed `.0` points from its left edge, the pointer last at `.1`.
    handle: Option<(f32, f32)>,
    /// The groove: the page direction and when it repeats next.
    page: Option<(i32, f64)>,
    /// Wheel eighths of a degree not turned into a step yet.
    wheel: f64,
    /// The press under way was handled (so its release is no click to handle).
    pressed: bool,
    /// The slider took the wheel and egui is still handing out that scroll.
    swallow: bool,
}

/// A horizontal `QSlider` over `min..=max` (integers, as Qt's are).
#[must_use = "call .show(ui)"]
pub struct Slider<'a> {
    value: &'a mut i32,
    min: i32,
    max: i32,
    single_step: i32,
    page_step: i32,
    enabled: bool,
    wheel_needs_focus: bool,
    trailing_fill: bool,
}

/// What the slider did this frame.
pub struct SliderResponse {
    /// The widget's response.
    pub response: Response,
    /// The value changed (`valueChanged`).
    pub changed: bool,
    /// The handle was dragged to a new value (`sliderMoved`).
    pub moved: bool,
}

impl<'a> Slider<'a> {
    /// A slider over `min..=max`, steps 1 and 10 as a new `QSlider` has them.
    pub fn new(value: &'a mut i32, min: i32, max: i32) -> Self {
        Self {
            value,
            min,
            max: max.max(min),
            single_step: 1,
            page_step: 10,
            enabled: true,
            wheel_needs_focus: false,
            trailing_fill: true,
        }
    }

    /// Greyed out and not taking input.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// `singleStep`.
    pub fn single_step(mut self, step: i32) -> Self {
        self.single_step = step;
        self
    }

    /// `pageStep`.
    pub fn page_step(mut self, step: i32) -> Self {
        self.page_step = step;
        self
    }

    /// The original's `WheelGuard`: the wheel only once the slider has focus.
    pub fn wheel_needs_focus(mut self, needs: bool) -> Self {
        self.wheel_needs_focus = needs;
        self
    }

    /// Fill the rail from its start to the handle (on by default).
    pub fn trailing_fill(mut self, fill: bool) -> Self {
        self.trailing_fill = fill;
        self
    }

    /// Lays the slider out `ui.spacing().slider_width` wide and runs it.
    pub fn show(self, ui: &mut Ui) -> SliderResponse {
        let height = ui
            .text_style_height(&egui::TextStyle::Body)
            .at_least(ui.spacing().interact_size.y);
        let size = egui::vec2(ui.spacing().slider_width, height);
        let sense = if self.enabled {
            Sense::click_and_drag() | Sense::FOCUSABLE
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(size, sense);
        self.run(ui, rect, response)
    }

    fn run(self, ui: &mut Ui, rect: Rect, mut response: Response) -> SliderResponse {
        let Self {
            value,
            min,
            max,
            single_step,
            page_step,
            enabled,
            wheel_needs_focus,
            trailing_fill,
        } = self;
        let geometry = Geometry::new(rect);
        let before = (*value).clamp(min, max);
        let mut v = before;
        let mut moved = false;
        let id = response.id;
        let mut grab: Grab = ui.data(|d| d.get_temp(id)).unwrap_or_default();

        if enabled {
            let now = ui.input(|i| i.time);
            let handle = geometry.handle_rect(v, min, max);
            // ---- the press ----
            let press_now =
                response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed());
            // A press released in the same frame (a tap, a slow frame) never
            // shows as down on the widget: it is still a press to Qt.
            // Only a real pointer tap: Space/Enter and AccessKit's Click also
            // report `clicked()`, and QSlider ignores those.
            let tapped = !press_now
                && !grab.pressed
                && response.clicked_by(egui::PointerButton::Primary)
                && ui.input(|i| i.pointer.primary_released());
            if press_now || tapped {
                response.request_focus();
                if let Some(at) =
                    ui.input(|i| i.pointer.press_origin().or(i.pointer.interact_pos()))
                {
                    if handle.contains(at) {
                        if press_now {
                            grab.handle = Some((at.x - handle.left(), at.x));
                        }
                    } else {
                        let wanted = geometry.value_at(at.x - handle.width() / 2.0, min, max);
                        let direction = (wanted - v).signum();
                        if direction != 0 {
                            v = step(v, direction * page_step, min, max);
                            if press_now {
                                grab.page = Some((direction, now + REPEAT_FIRST));
                                ui.ctx()
                                    .request_repaint_after(std::time::Duration::from_secs_f64(
                                        REPEAT_FIRST,
                                    ));
                            }
                        }
                    }
                }
                grab.pressed = press_now;
            }
            let down = ui.input(|i| i.pointer.primary_down());
            if !down && !press_now {
                grab.pressed = false;
            }
            // ---- dragging the handle ----
            if let Some((offset, last)) = grab.handle {
                // Only a move of the pointer moves the handle (a mouse move event).
                if let Some(at) = ui
                    .input(|i| i.pointer.interact_pos())
                    .filter(|at| at.x != last)
                {
                    grab.handle = Some((offset, at.x));
                    let to = geometry.value_at(at.x - offset, min, max);
                    if to != v {
                        v = to;
                        moved = true;
                    }
                }
                if !down {
                    grab.handle = None;
                }
            }
            // ---- holding on the groove ----
            if let Some((direction, next)) = grab.page {
                if !down {
                    grab.page = None;
                } else if now >= next {
                    v = step(v, direction * page_step, min, max);
                    grab.page = Some((direction, now + REPEAT_NEXT));
                    // Qt's timer pages every 50 ms whether anything repaints or not.
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_secs_f64(REPEAT_NEXT));
                } else {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_secs_f64(next - now));
                }
            }
            // ---- keys ----
            if response.has_focus() {
                let keys = ui.input(|i| {
                    let mut steps = Vec::new();
                    for event in &i.events {
                        if let egui::Event::Key {
                            key, pressed: true, ..
                        } = event
                        {
                            steps.push(*key);
                        }
                    }
                    steps
                });
                for key in keys {
                    v = match key {
                        egui::Key::ArrowRight | egui::Key::ArrowUp => {
                            step(v, single_step, min, max)
                        }
                        egui::Key::ArrowLeft | egui::Key::ArrowDown => {
                            step(v, -single_step, min, max)
                        }
                        egui::Key::PageUp => step(v, page_step, min, max),
                        egui::Key::PageDown => step(v, -page_step, min, max),
                        egui::Key::Home => min,
                        egui::Key::End => max,
                        _ => v,
                    };
                }
                if ui.memory(|m| m.has_focus(id)) {
                    // The arrows move the slider, not the focus.
                    ui.memory_mut(|m| {
                        m.set_focus_lock_filter(
                            id,
                            egui::EventFilter {
                                horizontal_arrows: true,
                                vertical_arrows: true,
                                ..Default::default()
                            },
                        )
                    });
                }
            }
            // ---- the wheel ----
            let over = response.contains_pointer();
            if over && (response.has_focus() || !wheel_needs_focus) {
                let (angle, page) = ui.input(|i| {
                    let mut angle = 0.0f64;
                    for event in &i.events {
                        if let egui::Event::MouseWheel { unit, delta, .. } = event {
                            // QAbstractSlider::wheelEvent falls back to the
                            // negated x delta (macOS turns Shift+wheel into one).
                            let d = if delta.y != 0.0 { delta.y } else { -delta.x } as f64;
                            angle += match unit {
                                egui::MouseWheelUnit::Line => d * 120.0,
                                egui::MouseWheelUnit::Page => d * 360.0,
                                egui::MouseWheelUnit::Point => d * 120.0 / 50.0,
                            };
                        }
                    }
                    // Qt's ControlModifier is Command on macOS.
                    (
                        angle,
                        i.modifiers.command || i.modifiers.ctrl || i.modifiers.shift,
                    )
                });
                if angle != 0.0 {
                    let offset = angle / 120.0;
                    let steps = if page {
                        grab.wheel = 0.0;
                        ((offset * page_step as f64) as i32).clamp(-page_step, page_step)
                    } else {
                        // scrollByDelta drops what is left over when the
                        // wheel turns the other way.
                        if grab.wheel != 0.0 && (offset / grab.wheel) < 0.0 {
                            grab.wheel = 0.0;
                        }
                        grab.wheel += 3.0 * offset * single_step as f64;
                        let whole = grab.wheel.trunc();
                        grab.wheel -= whole;
                        (whole as i32).clamp(-page_step.abs(), page_step.abs())
                    };
                    let was = v;
                    v = step(v, steps, min, max);
                    // QAbstractSliderPrivate::scrollByDelta: a wheel that moves
                    // nothing (at an end) is ignored and scrolls the page; less
                    // than a step is kept for the next notch and taken, unless
                    // the value cannot move that way any more.
                    let taken = if steps == 0 {
                        (grab.wheel > 0.0 && v < max) || (grab.wheel < 0.0 && v > min)
                    } else {
                        v != was
                    };
                    if !taken {
                        grab.wheel = 0.0;
                    }
                    grab.swallow = taken;
                }
            }
            // The slider took the wheel: nothing behind it scrolls, also not
            // with what egui hands out of that notch over the next frames.
            if grab.swallow {
                if over {
                    ui.input_mut(|i| {
                        i.events
                            .retain(|e| !matches!(e, egui::Event::MouseWheel { .. }));
                        i.smooth_scroll_delta = egui::Vec2::ZERO;
                    });
                }
                if !over || !ui.input(|i| i.is_scrolling()) {
                    grab.swallow = false;
                }
            }
            ui.data_mut(|d| d.insert_temp(id, grab));
            // ---- assistive technologies ----
            use egui::accesskit::{Action, ActionData};
            let (inc, dec, set) = ui.input(|i| {
                (
                    i.num_accesskit_action_requests(id, Action::Increment) as i32,
                    i.num_accesskit_action_requests(id, Action::Decrement) as i32,
                    i.accesskit_action_requests(id, Action::SetValue)
                        .filter_map(|r| match r.data {
                            Some(ActionData::NumericValue(v)) => Some(v),
                            _ => None,
                        })
                        .last(),
                )
            });
            if inc != dec {
                v = step(v, (inc - dec) * single_step, min, max);
            }
            if let Some(to) = set {
                v = (to.round() as i64).clamp(min as i64, max as i64) as i32;
            }
        }

        let changed = v != before;
        *value = v;
        if changed {
            response.mark_changed();
        }

        // ---- painting, as egui paints its slider ----
        if ui.is_rect_visible(rect) {
            let visuals = ui.style().interact(&response);
            let rail_radius = (ui.spacing().slider_rail_height / 2.0).at_least(0.0);
            let rail = Rect::from_min_max(
                Pos2::new(rect.left(), rect.center().y - rail_radius),
                Pos2::new(rect.right(), rect.center().y + rail_radius),
            );
            let widgets = &ui.visuals().widgets;
            ui.painter().rect_filled(
                rail,
                widgets.inactive.corner_radius,
                widgets.inactive.bg_fill,
            );
            let handle = geometry.handle_rect(v, min, max);
            if trailing_fill {
                let mut fill = rail;
                fill.max.x = handle.center().x.at_most(rail.max.x);
                ui.painter().rect_filled(
                    fill,
                    widgets.inactive.corner_radius,
                    ui.visuals().selection.bg_fill,
                );
            }
            ui.painter().add(egui::epaint::CircleShape {
                center: handle.center(),
                radius: geometry.radius + visuals.expansion,
                fill: visuals.bg_fill,
                stroke: visuals.fg_stroke,
            });
        }

        response.widget_info(|| WidgetInfo::slider(enabled, v as f64, ""));
        ui.ctx().accesskit_node_builder(id, |node| {
            use egui::accesskit::Action;
            node.set_min_numeric_value(min as f64);
            node.set_max_numeric_value(max as f64);
            node.set_numeric_value_step(single_step as f64);
            node.add_action(Action::SetValue);
            if v < max {
                node.add_action(Action::Increment);
            }
            if v > min {
                node.add_action(Action::Decrement);
            }
        });
        SliderResponse {
            response,
            changed,
            moved,
        }
    }
}

/// `value + by`, clamped (Qt's `overflowSafeAdd` and `bound`).
fn step(value: i32, by: i32, min: i32, max: i32) -> i32 {
    (value as i64 + by as i64).clamp(min as i64, max as i64) as i32
}

/// Where the handle goes: its left edge travels the rect less its own width.
struct Geometry {
    rect: Rect,
    radius: f32,
}

impl Geometry {
    fn new(rect: Rect) -> Self {
        Self {
            rect,
            radius: rect.height() / 2.5,
        }
    }

    fn span(&self) -> f32 {
        (self.rect.width() - 2.0 * self.radius).max(0.0)
    }

    /// The handle's rect at `value` (Qt's `sliderPositionFromValue`).
    fn handle_rect(&self, value: i32, min: i32, max: i32) -> Rect {
        let range = (max as f64 - min as f64).max(0.0);
        let t = if range > 0.0 {
            ((value as f64 - min as f64) / range) as f32
        } else {
            0.0
        };
        let left = self.rect.left() + (t * self.span()).round();
        Rect::from_min_size(
            Pos2::new(left, self.rect.center().y - self.radius),
            egui::vec2(2.0 * self.radius, 2.0 * self.radius),
        )
    }

    /// The value whose handle's left edge is at `x`
    /// (`QStyle::sliderValueFromPosition`, rounding to the nearest).
    fn value_at(&self, x: f32, min: i32, max: i32) -> i32 {
        let span = self.span() as f64;
        let pos = (x - self.rect.left()) as f64;
        if span <= 0.0 || pos <= 0.0 {
            return min;
        }
        if pos >= span {
            return max;
        }
        let range = max as f64 - min as f64;
        (min as f64 + (pos * range / span).round()) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        t: f64,
        value: &mut i32,
    ) -> (bool, bool, Rect) {
        let mut out = (false, false, Rect::NOTHING);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 100.0))),
                events,
                time: Some(t),
                ..Default::default()
            },
            |ui| {
                ui.spacing_mut().slider_width = 220.0;
                let r = Slider::new(value, 0, 100).show(ui);
                out = (r.changed, r.moved, r.response.rect);
            },
        );
        output.textures_delta.clear();
        out
    }

    fn press(at: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn a_press_on_the_groove_pages_and_a_press_on_the_handle_changes_nothing() {
        let ctx = egui::Context::default();
        let mut v = 20;
        let (_, _, rect) = frame(&ctx, vec![], 0.0, &mut v);
        let g = Geometry::new(rect);
        let right = g.handle_rect(20, 0, 100).right() + 40.0;
        let at = Pos2::new(right, rect.center().y);
        frame(&ctx, vec![egui::Event::PointerMoved(at)], 0.1, &mut v);
        let (changed, moved, _) = frame(&ctx, vec![press(at, true)], 0.2, &mut v);
        assert_eq!((v, changed, moved), (30, true, false));
        // Held: nothing more before 500 ms, then a page every 50 ms.
        frame(&ctx, vec![], 0.6, &mut v);
        assert_eq!(v, 30);
        frame(&ctx, vec![], 0.71, &mut v);
        assert_eq!(v, 40);
        frame(&ctx, vec![], 0.77, &mut v);
        assert_eq!(v, 50);
        frame(&ctx, vec![press(at, false)], 0.9, &mut v);
        frame(&ctx, vec![], 2.0, &mut v);
        assert_eq!(v, 50);

        // On the handle: nothing until it moves, then it keeps the offset.
        let handle = g.handle_rect(50, 0, 100);
        let at = handle.center() + egui::vec2(3.0, 0.0);
        frame(&ctx, vec![egui::Event::PointerMoved(at)], 3.0, &mut v);
        let (changed, _, _) = frame(&ctx, vec![press(at, true)], 3.1, &mut v);
        assert_eq!((v, changed), (50, false));
        let to = at + egui::vec2(g.span() / 10.0, 0.0);
        let (changed, moved, _) = frame(&ctx, vec![egui::Event::PointerMoved(to)], 3.2, &mut v);
        assert_eq!((v, changed, moved), (60, true, true));
        frame(&ctx, vec![press(to, false)], 3.3, &mut v);
    }

    #[test]
    fn a_tap_on_the_groove_pages_once_and_a_held_groove_asks_for_frames() {
        let ctx = egui::Context::default();
        let mut v = 20;
        let (_, _, rect) = frame(&ctx, vec![], 0.0, &mut v);
        let g = Geometry::new(rect);
        let at = Pos2::new(g.handle_rect(20, 0, 100).right() + 40.0, rect.center().y);
        frame(&ctx, vec![egui::Event::PointerMoved(at)], 0.1, &mut v);
        // Press and release in one frame.
        let (changed, _, _) = frame(&ctx, vec![press(at, true), press(at, false)], 0.2, &mut v);
        assert_eq!((v, changed), (30, true));
        frame(&ctx, vec![], 1.5, &mut v);
        assert_eq!(v, 30);
        // Held: each repeat asks for the next frame 50 ms on.
        let at = Pos2::new(g.handle_rect(30, 0, 100).right() + 40.0, rect.center().y);
        frame(&ctx, vec![egui::Event::PointerMoved(at)], 1.9, &mut v);
        frame(&ctx, vec![press(at, true)], 2.0, &mut v);
        assert_eq!(v, 40);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 100.0))),
                time: Some(2.6),
                ..Default::default()
            },
            |ui| {
                ui.spacing_mut().slider_width = 220.0;
                let _ = Slider::new(&mut v, 0, 100).show(ui);
            },
        );
        output.textures_delta.clear();
        assert_eq!(v, 50);
        let delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        assert!(delay <= std::time::Duration::from_millis(50), "{delay:?}");
        frame(&ctx, vec![press(at, false)], 2.7, &mut v);
    }

    /// Runs frames from `t` every 16 ms, the first with `events`, and adds up
    /// the scroll a scroll area behind the slider would still get.
    fn leaked_scroll(ctx: &egui::Context, events: Vec<egui::Event>, t: f64, v: &mut i32) -> f32 {
        let mut leaked = 0.0;
        let mut events = Some(events);
        for n in 0..40 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 100.0))),
                    events: events.take().unwrap_or_default(),
                    time: Some(t + n as f64 * 0.016),
                    ..Default::default()
                },
                |ui| {
                    ui.spacing_mut().slider_width = 220.0;
                    let _ = Slider::new(v, 0, 100).wheel_needs_focus(true).show(ui);
                    leaked += ui.input(|i| i.smooth_scroll_delta.y.abs());
                },
            );
            output.textures_delta.clear();
        }
        leaked
    }

    #[test]
    // difference: widgets/slider-wheel-natural-scrolling-macos (the delta is
    // taken as egui gives it: up is up, whatever the system setting)
    fn a_focused_slider_keeps_the_whole_notch_and_lets_it_go_at_an_end() {
        let ctx = egui::Context::default();
        let mut v = 50;
        let (_, _, rect) = frame(&ctx, vec![], 0.0, &mut v);
        let at = Geometry::new(rect).handle_rect(50, 0, 100).center();
        frame(&ctx, vec![egui::Event::PointerMoved(at)], 0.1, &mut v);
        frame(&ctx, vec![press(at, true)], 0.2, &mut v);
        frame(&ctx, vec![press(at, false)], 0.3, &mut v);
        let notch = |y: f32| egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, y),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        };
        assert_eq!(leaked_scroll(&ctx, vec![notch(1.0)], 1.0, &mut v), 0.0);
        assert_eq!(v, 53);
        // At the top a notch up moves nothing, so the page gets it.
        v = 100;
        assert!(leaked_scroll(&ctx, vec![notch(1.0)], 3.0, &mut v) > 0.0);
        assert_eq!(v, 100);
    }

    #[test]
    fn keys_step_like_qt_once_focused() {
        let ctx = egui::Context::default();
        let mut v = 0;
        let (_, _, rect) = frame(&ctx, vec![], 0.0, &mut v);
        let at = Geometry::new(rect).handle_rect(0, 0, 100).center();
        frame(&ctx, vec![egui::Event::PointerMoved(at)], 0.1, &mut v);
        frame(&ctx, vec![press(at, true)], 0.2, &mut v);
        frame(&ctx, vec![press(at, false)], 0.3, &mut v);
        let key = |k| egui::Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let mut seen = Vec::new();
        for k in [
            egui::Key::ArrowRight,
            egui::Key::ArrowUp,
            egui::Key::PageUp,
            egui::Key::ArrowLeft,
            egui::Key::End,
            egui::Key::PageDown,
            egui::Key::Home,
        ] {
            frame(&ctx, vec![key(k)], 1.0, &mut v);
            seen.push(v);
        }
        assert_eq!(seen, [1, 2, 12, 11, 100, 90, 0]);
    }

    #[test]
    fn space_and_enter_do_not_page_toward_the_pointer() {
        let ctx = egui::Context::default();
        let mut v = 20;
        let (_, _, rect) = frame(&ctx, vec![], 0.0, &mut v);
        let g = Geometry::new(rect);
        let handle = g.handle_rect(20, 0, 100).center();
        frame(&ctx, vec![egui::Event::PointerMoved(handle)], 0.1, &mut v);
        frame(&ctx, vec![press(handle, true)], 0.2, &mut v);
        frame(&ctx, vec![press(handle, false)], 0.3, &mut v);
        // The pointer rests on the groove right of the handle.
        let groove = Pos2::new(g.handle_rect(20, 0, 100).right() + 40.0, rect.center().y);
        frame(&ctx, vec![egui::Event::PointerMoved(groove)], 0.4, &mut v);
        for (n, k) in [egui::Key::Space, egui::Key::Enter].into_iter().enumerate() {
            for pressed in [true, false] {
                let event = egui::Event::Key {
                    key: k,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                };
                let t = 1.0 + n as f64 + if pressed { 0.0 } else { 0.1 };
                let (changed, _, _) = frame(&ctx, vec![event], t, &mut v);
                assert!(!changed, "{k:?}");
            }
        }
        assert_eq!(v, 20);
    }

    fn wheel(unit: egui::MouseWheelUnit, x: f32, y: f32) -> egui::Event {
        egui::Event::MouseWheel {
            unit,
            delta: egui::vec2(x, y),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Focuses a slider at `v` and leaves the pointer over its handle.
    fn focused(ctx: &egui::Context, v: &mut i32) {
        let (_, _, rect) = frame(ctx, vec![], 0.0, v);
        let at = Geometry::new(rect).handle_rect(*v, 0, 100).center();
        frame(ctx, vec![egui::Event::PointerMoved(at)], 0.1, v);
        frame(ctx, vec![press(at, true)], 0.2, v);
        frame(ctx, vec![press(at, false)], 0.3, v);
    }

    #[test]
    fn a_sideways_wheel_turns_the_other_way_like_qt() {
        let ctx = egui::Context::default();
        let mut v = 50;
        focused(&ctx, &mut v);
        // QAbstractSlider::wheelEvent negates angleDelta().x().
        leaked_scroll(
            &ctx,
            vec![wheel(egui::MouseWheelUnit::Line, 1.0, 0.0)],
            1.0,
            &mut v,
        );
        assert_eq!(v, 47);
    }

    #[test]
    fn part_of_a_step_is_kept_only_while_the_value_can_move_that_way() {
        let ctx = egui::Context::default();
        let mut v = 100;
        focused(&ctx, &mut v);
        // A tenth of a step up at the top: the page gets it.
        let up = wheel(egui::MouseWheelUnit::Point, 0.0, 50.0 / 30.0 / 10.0 * 3.0);
        assert!(leaked_scroll(&ctx, vec![up.clone()], 1.0, &mut v) > 0.0);
        assert_eq!(v, 100);
        // Away from the end it is kept and taken.
        v = 50;
        assert_eq!(leaked_scroll(&ctx, vec![up], 2.0, &mut v), 0.0);
        assert_eq!(v, 50);
        // Turning the other way drops what was kept: down 0.9 of a step,
        // then down 0.12, is one step (0.03 up kept would make it 0.99).
        let down = |f: f32| wheel(egui::MouseWheelUnit::Point, 0.0, -50.0 / 3.0 * f);
        leaked_scroll(&ctx, vec![down(0.9)], 3.0, &mut v);
        assert_eq!(v, 50);
        leaked_scroll(&ctx, vec![down(0.12)], 4.0, &mut v);
        assert_eq!(v, 49);
    }
}
