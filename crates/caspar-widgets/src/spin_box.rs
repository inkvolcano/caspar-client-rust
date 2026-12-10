//! `QSpinBox` and `QDoubleSpinBox` as the style sheets draw them.
//!
//! What Qt does, and this does too:
//!
//! * the up and down buttons (16 px wide, top and bottom half) step by the
//!   single step; held down, they repeat after 500 ms every 150 ms
//!   (`SH_SpinBox_ClickAutoRepeatThreshold`/`Rate`);
//! * Up/Down step once, Page Up/Page Down ten times;
//! * the wheel over the box steps once per event, ten times with Ctrl
//!   (`QAbstractSpinBox::wheelEvent`), and does not scroll what is behind;
//! * typing changes the value as soon as the text is a number in range
//!   (`keyboardTracking`, on by default); Enter or leaving the field shows the
//!   value again with its prefix, decimals and suffix;
//! * at the minimum or maximum the arrow that cannot step is drawn with the
//!   style sheet's `:off` image, and stepping stops there (no wrapping).

use std::ops::RangeInclusive;

use egui::emath::Numeric;
use egui::{Key, Modifiers, Rect, Response, Sense, Ui, Vec2, Widget, WidgetInfo};

use crate::images::Image;
use crate::style::{border, style};

/// The width of the up/down buttons.
pub const BUTTON_WIDTH: f32 = 16.0;
/// From the left border to the text, measured on the original.
const TEXT_LEFT: f32 = 5.0;
/// Hold an arrow this long before it repeats (ms).
const REPEAT_THRESHOLD: f64 = 0.5;
/// Then repeat this often (ms).
const REPEAT_RATE: f64 = 0.15;

type GetSet<'a> = Box<dyn 'a + FnMut(Option<f64>) -> f64>;

/// A spin box over any number, with the original's look. Builder methods
/// mirror `egui::DragValue`'s where they mean the same.
pub struct SpinBox<'a> {
    get_set: GetSet<'a>,
    min: f64,
    max: f64,
    step: f64,
    decimals: usize,
    prefix: String,
    suffix: String,
    width: Option<f32>,
    border: Option<egui::Color32>,
    special: Option<String>,
    wheel_needs_focus: bool,
}

impl<'a> SpinBox<'a> {
    /// A spin box for `value`. Integers show no decimals; floats two, as a
    /// `QDoubleSpinBox` does by default.
    pub fn new<N: Numeric>(value: &'a mut N) -> Self {
        let get_set: GetSet<'a> = Box::new(move |set: Option<f64>| {
            if let Some(v) = set {
                *value = N::from_f64(v);
            }
            value.to_f64()
        });
        Self {
            get_set,
            min: N::MIN.to_f64(),
            max: N::MAX.to_f64(),
            step: 1.0,
            decimals: if N::INTEGRAL { 0 } else { 2 },
            prefix: String::new(),
            suffix: String::new(),
            width: None,
            border: None,
            special: None,
            wheel_needs_focus: false,
        }
    }

    /// The original's `WheelGuard`: the wheel changes the box only once it
    /// has the focus (a click); before that the wheel scrolls what the box
    /// sits in. The Inspector, the Simple Inspector and Simple Mode's grid
    /// boxes have it; every other `QSpinBox` takes the wheel on hover.
    pub fn wheel_needs_focus(mut self, needs: bool) -> Self {
        self.wheel_needs_focus = needs;
        self
    }

    /// `setRange`.
    pub fn range<N: Numeric>(mut self, range: RangeInclusive<N>) -> Self {
        self.min = range.start().to_f64();
        self.max = range.end().to_f64().max(self.min);
        self
    }

    /// `setSingleStep`.
    pub fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }

    /// `setDecimals`.
    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = decimals;
        self
    }

    /// `setPrefix`.
    pub fn prefix(mut self, prefix: impl ToString) -> Self {
        self.prefix = prefix.to_string();
        self
    }

    /// `setSuffix`.
    pub fn suffix(mut self, suffix: impl ToString) -> Self {
        self.suffix = suffix.to_string();
        self
    }

    /// `setSpecialValueText`: the minimum is shown as `text` (without prefix
    /// or suffix), and typing `text` sets the minimum.
    pub fn special_value_text(mut self, text: impl ToString) -> Self {
        self.special = Some(text.to_string());
        self
    }

    /// A border colour of its own (a field that needs a value); `None`
    /// keeps the theme's.
    pub fn border(mut self, colour: Option<egui::Color32>) -> Self {
        self.border = colour;
        self
    }

    /// The whole width, border and buttons included. Without it the box
    /// takes `interact_size.x` where the layout set one (a form field), and
    /// is otherwise as wide as its widest value.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
}

/// The value as Qt shows it: rounded to `decimals`, half away from zero.
pub fn format_value(value: f64, decimals: usize) -> String {
    let scale = 10f64.powi(decimals as i32);
    let rounded = (value * scale).round() / scale;
    let text = format!("{rounded:.decimals$}");
    // Qt never shows "-0".
    match text.strip_prefix('-') {
        Some(rest) if rest.chars().all(|c| c == '0' || c == '.') => rest.to_string(),
        _ => text,
    }
}

/// The value typed in `text` (prefix and suffix may be left on), if it is a
/// number in `min..=max`.
pub fn parse_value(text: &str, prefix: &str, suffix: &str, min: f64, max: f64) -> Option<f64> {
    let mut t = text.trim();
    if !prefix.is_empty() {
        t = t.strip_prefix(prefix.trim()).unwrap_or(t).trim();
    }
    if !suffix.is_empty() {
        t = t.strip_suffix(suffix.trim()).unwrap_or(t).trim();
    }
    if t.is_empty() || t.contains(char::is_whitespace) {
        return None;
    }
    let v: f64 = t.parse().ok()?;
    (v.is_finite() && v >= min && v <= max).then_some(v)
}

/// One step from `value` by `steps` single steps, kept in range.
pub fn stepped(value: f64, steps: i32, step: f64, min: f64, max: f64, decimals: usize) -> f64 {
    let scale = 10f64.powi(decimals as i32);
    let v = ((value + f64::from(steps) * step) * scale).round() / scale;
    v.clamp(min, max)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Arrow {
    Up,
    Down,
}

#[derive(Clone, Copy, Debug)]
struct Held {
    arrow: Arrow,
    next: f64,
}

impl Widget for SpinBox<'_> {
    fn ui(mut self, ui: &mut Ui) -> Response {
        let s = style(ui.ctx());
        let id = ui.next_auto_id();
        let edit_id = id.with("edit");
        let value = (self.get_set)(None);
        let text_of = |v: f64| match &self.special {
            Some(special) if v == self.min => special.clone(),
            _ => format!(
                "{}{}{}",
                self.prefix,
                format_value(v, self.decimals),
                self.suffix
            ),
        };
        let shown = text_of(value);

        // A field width the layout set (`interact_size.x` changed from the
        // style's) is taken as it is, as a QGridLayout cell sizes the box;
        // otherwise the box is as wide as its widest value (`sizeHint`).
        let laid_out = ui.spacing().interact_size.x;
        let field =
            (laid_out != ui.ctx().global_style().spacing.interact_size.x).then_some(laid_out);
        let width = self.width.or(field).unwrap_or_else(|| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            let widest = [self.min, self.max, value]
                .into_iter()
                .filter(|v| v.abs() < 1e9)
                .map(|v| {
                    let t = text_of(v);
                    ui.painter()
                        .layout_no_wrap(t, font.clone(), egui::Color32::WHITE)
                        .size()
                        .x
                })
                .fold(0.0, f32::max);
            // min-width: 50px, plus the border.
            (widest.ceil() + 2.0 + TEXT_LEFT + 4.0 + BUTTON_WIDTH).max(52.0)
        });
        let (rect, mut response) =
            ui.allocate_exact_size(Vec2::new(width, crate::FIELD_HEIGHT), Sense::CLICK);
        let rect = egui::emath::GuiRounding::round_to_pixels(rect, ui.pixels_per_point());
        let enabled = ui.is_enabled();
        let inner = rect.shrink(1.0);
        let buttons = Rect::from_min_max(
            egui::pos2(inner.right() - BUTTON_WIDTH, inner.top()),
            inner.max,
        );
        let up_rect = Rect::from_min_max(
            buttons.min,
            egui::pos2(buttons.right(), buttons.center().y.floor()),
        );
        let down_rect =
            Rect::from_min_max(egui::pos2(buttons.left(), up_rect.bottom()), buttons.max);
        let can_up = enabled && value < self.max;
        let can_down = enabled && value > self.min;

        let mut new_value = None;
        let step_by = |steps: i32, new_value: &mut Option<f64>| {
            let from = new_value.unwrap_or(value);
            let to = stepped(from, steps, self.step, self.min, self.max, self.decimals);
            if to != from {
                *new_value = Some(to);
            }
        };

        // ---- the arrow buttons: press, hold and repeat ----
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let now = ui.input(|i| i.time);
        let held_id = id.with("held");
        let up_hover =
            enabled && pointer.is_some_and(|p| up_rect.contains(p)) && response.hovered();
        let down_hover =
            enabled && pointer.is_some_and(|p| down_rect.contains(p)) && response.hovered();
        if enabled && response.is_pointer_button_down_on() {
            let held = ui.data(|d| d.get_temp::<Held>(held_id));
            let over = if up_hover {
                Some(Arrow::Up)
            } else if down_hover {
                Some(Arrow::Down)
            } else {
                None
            };
            match (held, over) {
                (None, Some(arrow)) if ui.input(|i| i.pointer.any_pressed()) => {
                    step_by(if arrow == Arrow::Up { 1 } else { -1 }, &mut new_value);
                    ui.data_mut(|d| {
                        d.insert_temp(
                            held_id,
                            Held {
                                arrow,
                                next: now + REPEAT_THRESHOLD,
                            },
                        )
                    });
                    ui.ctx().request_repaint_after_secs(REPEAT_THRESHOLD as f32);
                }
                (Some(h), Some(arrow)) if h.arrow == arrow => {
                    if now >= h.next {
                        step_by(if arrow == Arrow::Up { 1 } else { -1 }, &mut new_value);
                        ui.data_mut(|d| {
                            d.insert_temp(
                                held_id,
                                Held {
                                    arrow,
                                    next: now + REPEAT_RATE,
                                },
                            )
                        });
                    }
                    ui.ctx()
                        .request_repaint_after_secs(((h.next - now).max(0.0)) as f32 + 0.001);
                }
                _ => {}
            }
        } else {
            // A press and release in one frame (a busy frame, remote
            // desktop, a touch tap) never saw the button down: step on the
            // click, unless the press already stepped.
            let held = ui.data(|d| d.get_temp::<Held>(held_id));
            ui.data_mut(|d| d.remove::<Held>(held_id));
            if enabled && held.is_none() && response.clicked() {
                if up_hover {
                    step_by(1, &mut new_value);
                } else if down_hover {
                    step_by(-1, &mut new_value);
                }
            }
        }

        // ---- keys and the wheel ----
        let focused = ui.memory(|m| m.has_focus(edit_id));
        if enabled && focused {
            let (up, down, page_up, page_down) = ui.input_mut(|i| {
                (
                    i.consume_key(Modifiers::NONE, Key::ArrowUp),
                    i.consume_key(Modifiers::NONE, Key::ArrowDown),
                    i.consume_key(Modifiers::NONE, Key::PageUp),
                    i.consume_key(Modifiers::NONE, Key::PageDown),
                )
            });
            for (pressed, steps) in [(up, 1), (down, -1), (page_up, 10), (page_down, -10)] {
                if pressed {
                    step_by(steps, &mut new_value);
                }
            }
        }
        if enabled && ui.rect_contains_pointer(rect) && (focused || !self.wheel_needs_focus) {
            // QAbstractSpinBox::wheelEvent: the angle delta adds up and the
            // box steps once per whole notch (120 units), keeping the rest,
            // so touchpads and smooth wheels step as a notched wheel does.
            let line = ui.ctx().options(|o| o.input_options.line_scroll_speed);
            let (lines, ctrl) = ui.input(|i| {
                let mut lines = 0.0f32;
                let mut ctrl = false;
                for e in &i.events {
                    if let egui::Event::MouseWheel {
                        unit,
                        delta,
                        modifiers,
                        ..
                    } = e
                    {
                        lines += match unit {
                            egui::MouseWheelUnit::Line => delta.y,
                            egui::MouseWheelUnit::Point => delta.y / line.max(1.0),
                            egui::MouseWheelUnit::Page => delta.y * 3.0,
                        };
                        ctrl |= modifiers.ctrl || modifiers.command;
                    }
                }
                (lines, ctrl)
            });
            let wheel_id = id.with("wheel");
            if lines != 0.0 {
                let total = ui.data(|d| d.get_temp::<f32>(wheel_id)).unwrap_or(0.0) + lines;
                let whole = total.trunc();
                ui.data_mut(|d| d.insert_temp(wheel_id, total - whole));
                if whole != 0.0 {
                    let steps = whole as i32;
                    step_by(if ctrl { steps * 10 } else { steps }, &mut new_value);
                }
            }
            // The spin box takes the wheel: nothing behind it scrolls, also
            // not the rest of a notch egui spreads over the next frames.
            ui.input_mut(|i| {
                i.smooth_scroll_delta = Vec2::ZERO;
            });
        } else {
            ui.data_mut(|d| d.remove::<f32>(id.with("wheel")));
        }

        // ---- assistive technologies (as egui's DragValue) ----
        if enabled {
            use egui::accesskit::{Action, ActionData};
            let (inc, dec, set) = ui.input(|i| {
                let set = i
                    .accesskit_action_requests(edit_id, Action::SetValue)
                    .filter_map(|r| match r.data {
                        Some(ActionData::NumericValue(v)) => Some(v),
                        _ => None,
                    })
                    .last();
                (
                    i.num_accesskit_action_requests(edit_id, Action::Increment) as i32,
                    i.num_accesskit_action_requests(edit_id, Action::Decrement) as i32,
                    set,
                )
            });
            if inc != dec {
                step_by(inc - dec, &mut new_value);
            }
            if let Some(v) = set {
                new_value = Some(v.clamp(self.min, self.max));
            }
        }

        // ---- the line edit ----
        let buffer_id = id.with("buffer");
        // The typed text is kept with the value it stood for; when the value
        // changed elsewhere meanwhile (undo, another row selected) the box
        // shows the new value, as QSpinBox does.
        let mut text = if focused {
            ui.data(|d| d.get_temp::<(f64, String)>(buffer_id))
                .filter(|(v, _)| *v == value)
                .map_or_else(|| shown.clone(), |(_, t)| t)
        } else {
            shown.clone()
        };
        if new_value.is_some() {
            // Stepping shows the stepped value, as Qt re-selects the text.
            text = text_of(new_value.unwrap_or(value));
        }
        // The line edit covers the whole text part, so a click anywhere left
        // of the buttons lands in it; its margin puts the text where Qt does.
        let text_rect =
            Rect::from_min_max(inner.min, egui::pos2(buttons.left() - 1.0, inner.bottom()));

        // Paint the frame first, so the text edit draws over it.
        if ui.is_rect_visible(rect) {
            let painter = &crate::style::qt_painter(ui);
            let background = if enabled {
                s.spin.background
            } else {
                s.spin.disabled_background
            };
            if let Some(b) = background {
                b.paint(painter, rect, s.spin.radius);
            }
            let sb = &s.spin_buttons;
            for (r, hovered) in [(up_rect, up_hover), (down_rect, down_hover)] {
                let brush = if hovered {
                    sb.hover_background.or(sb.background)
                } else {
                    sb.background
                };
                if let (Some(b), true) = (brush, enabled) {
                    b.paint(painter, r, 0.0);
                }
            }
            if sb.left_line {
                painter.vline(
                    buttons.left() + 0.5,
                    buttons.y_range(),
                    egui::Stroke::new(1.0, sb.border),
                );
            }
            if sb.middle_line {
                painter.hline(
                    buttons.x_range(),
                    up_rect.bottom() - 0.5,
                    egui::Stroke::new(1.0, sb.border),
                );
            }
            border(
                painter,
                rect,
                s.spin.radius,
                self.border.unwrap_or(s.spin.border),
            );
            let up_image = if can_up {
                Image::ArrowUp
            } else {
                Image::ArrowUpDisabled
            };
            let down_image = if can_down {
                Image::ArrowDown
            } else {
                Image::ArrowDownDisabled
            };
            up_image.paint_centred(painter, up_rect.center() + Vec2::new(0.5, 0.0), s.arrow);
            down_image.paint_centred(painter, down_rect.center() + Vec2::new(0.5, 0.0), s.arrow);
        }

        let edit = egui::TextEdit::singleline(&mut text)
            .id(edit_id)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin {
                left: (TEXT_LEFT - 1.0) as i8,
                ..egui::Margin::ZERO
            })
            .desired_width(text_rect.width() - (TEXT_LEFT - 1.0))
            .align(egui::Align2::LEFT_CENTER);
        let mut edit_response = put_edit(ui, text_rect, edit);
        // Tab into the box selects its text (QAbstractSpinBox::focusInEvent
        // with Qt::TabFocusReason), so typing replaces the number; a click
        // puts the cursor where it lands.
        if edit_response.gained_focus()
            && !ui.input(|i| i.pointer.any_pressed() || i.pointer.any_released())
        {
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), edit_id) {
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::select_all_str(&text)));
                state.store(ui.ctx(), edit_id);
                ui.ctx().request_repaint();
            }
        }
        if edit_response.changed() {
            if self
                .special
                .as_deref()
                .is_some_and(|sp| text.trim() == sp.trim())
            {
                new_value = Some(self.min);
            } else if let Some(v) =
                parse_value(&text, &self.prefix, &self.suffix, self.min, self.max)
            {
                // QSpinBox's validator refuses a '.', QDoubleSpinBox digits
                // past its decimals: such text sets nothing.
                if format_value(v, self.decimals).parse::<f64>().ok() == Some(v) {
                    new_value = Some(v);
                }
            }
        }

        if let Some(v) = new_value {
            if v != value {
                (self.get_set)(Some(v));
                response.mark_changed();
            }
        }
        let committed = edit_response.lost_focus();
        if ui.memory(|m| m.has_focus(edit_id)) && !committed {
            let now = (self.get_set)(None);
            ui.data_mut(|d| d.insert_temp(buffer_id, (now, text)));
        } else {
            ui.data_mut(|d| d.remove::<(f64, String)>(buffer_id));
        }

        // To a screen reader the spin box is one control: the line edit's
        // node, as a spin button with the value. The returned response has
        // its id, so a name the caller gives (`accessible_name`) lands there.
        // `changed()` is a change of the value only, not every keystroke
        // (Qt's valueChanged).
        edit_response.flags.remove(egui::response::Flags::CHANGED);
        let response = edit_response | response;
        let shown_value = (self.get_set)(None);
        response.widget_info(|| WidgetInfo::drag_value(enabled, shown_value));
        let (min, max, step) = (self.min, self.max, self.step);
        ui.ctx().accesskit_node_builder(response.id, |node| {
            use egui::accesskit::Action;
            node.set_min_numeric_value(min);
            node.set_max_numeric_value(max);
            node.set_numeric_value_step(step);
            node.add_action(Action::SetValue);
            node.add_action(Action::Increment);
            node.add_action(Action::Decrement);
        });
        response
    }
}

/// Puts a frameless line edit in `rect` without letting it grow past it (a
/// field's `interact_size` would make it taller than the box).
pub(crate) fn put_edit(ui: &mut Ui, rect: Rect, edit: egui::TextEdit<'_>) -> Response {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.spacing_mut().interact_size = rect.size();
    if !child.is_enabled() {
        // As QLineEdit:disabled: grey text, not a faded field.
        let opacity = crate::style::unfaded_opacity(&child);
        child.set_opacity(opacity);
        child.visuals_mut().override_text_color = Some(crate::style::style(ui.ctx()).disabled_text);
    }
    child.add_sized(rect.size(), edit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_show_as_qt_rounds_them() {
        assert_eq!(format_value(7.0, 0), "7");
        assert_eq!(format_value(2.5, 0), "3");
        assert_eq!(format_value(-2.5, 0), "-3");
        assert_eq!(format_value(0.125, 2), "0.13");
        assert_eq!(format_value(-0.0001, 2), "0.00");
        assert_eq!(format_value(1.0, 1), "1.0");
    }

    #[test]
    fn typed_text_counts_only_in_range() {
        assert_eq!(parse_value("42", "", "", 0.0, 100.0), Some(42.0));
        assert_eq!(parse_value(" 42 ms", "", " ms", 0.0, 100.0), Some(42.0));
        assert_eq!(parse_value("#3", "#", "", 0.0, 9.0), Some(3.0));
        assert_eq!(parse_value("142", "", "", 0.0, 100.0), None);
        assert_eq!(parse_value("", "", "", 0.0, 100.0), None);
        assert_eq!(parse_value("4 2", "", "", 0.0, 100.0), None);
        assert_eq!(parse_value("-", "", "", -5.0, 5.0), None);
    }

    #[test]
    fn steps_stop_at_the_ends() {
        assert_eq!(stepped(99.0, 10, 1.0, 0.0, 100.0, 0), 100.0);
        assert_eq!(stepped(1.0, -1, 1.0, 1.0, 100.0, 0), 1.0);
        assert_eq!(stepped(0.1, 1, 0.1, 0.0, 1.0, 1), 0.2);
    }

    fn frame(ctx: &egui::Context, events: Vec<egui::Event>, value: &mut i32) -> Response {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(400.0, 200.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = None;
        crate::test_frame(ctx, input, |ui| {
            out = Some(ui.add(SpinBox::new(value).range(0..=100).width(120.0)));
        });
        out.expect("drawn")
    }

    #[test]
    fn the_special_value_text_stands_for_the_minimum() {
        let ctx = egui::Context::default();
        let mut v = 0;
        let mut shown = Vec::new();
        for _ in 0..2 {
            crate::test_frame(&ctx, egui::RawInput::default(), |ui| {
                let r = ui.add(
                    SpinBox::new(&mut v)
                        .range(0..=10)
                        .special_value_text("off")
                        .suffix(" min"),
                );
                shown.push(r.rect.width());
            });
        }
        // Wide enough for "off" and "10 min"; nothing changed.
        assert_eq!(v, 0);
        assert_eq!(shown[0], shown[1]);
    }

    #[test]
    fn a_click_then_typing_sets_the_value() {
        let ctx = egui::Context::default();
        let mut v = 5;
        let r = frame(&ctx, vec![], &mut v);
        let at = egui::pos2(r.rect.left() + 4.0, r.rect.center().y);
        let click = |pressed: bool| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(&ctx, vec![egui::Event::PointerMoved(at)], &mut v);
        frame(&ctx, vec![click(true)], &mut v);
        frame(&ctx, vec![click(false)], &mut v);
        frame(&ctx, vec![], &mut v);
        let key = |key: Key, modifiers: Modifiers| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        frame(&ctx, vec![key(Key::A, Modifiers::COMMAND)], &mut v);
        frame(&ctx, vec![egui::Event::Text("8".into())], &mut v);
        assert_eq!(v, 8, "the value follows the typing");
        frame(&ctx, vec![key(Key::Enter, Modifiers::NONE)], &mut v);
        frame(&ctx, vec![], &mut v);
        assert_eq!(v, 8);
    }

    #[test]
    fn the_wheel_steps_once_per_event_and_ten_with_ctrl() {
        let ctx = egui::Context::default();
        let mut v = 5;
        let r = frame(&ctx, vec![], &mut v);
        let over = r.rect.center();
        let wheel = |ctrl: bool| egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: Vec2::new(0.0, 1.0),
            modifiers: if ctrl {
                Modifiers::CTRL
            } else {
                Modifiers::NONE
            },
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        };
        frame(&ctx, vec![egui::Event::PointerMoved(over)], &mut v);
        frame(&ctx, vec![wheel(false)], &mut v);
        assert_eq!(v, 6);
        frame(&ctx, vec![wheel(true)], &mut v);
        assert_eq!(v, 16, "ten steps");
        frame(&ctx, vec![wheel(true); 9], &mut v);
        assert_eq!(v, 100, "stopped at the maximum");
    }

    #[test]
    fn the_up_button_steps_and_the_down_button_stops_at_the_minimum() {
        let ctx = egui::Context::default();
        let mut v = 1;
        let r = frame(&ctx, vec![], &mut v);
        let up = egui::pos2(r.rect.right() - 6.0, r.rect.top() + 4.0);
        let down = egui::pos2(r.rect.right() - 6.0, r.rect.bottom() - 4.0);
        let click = |p: egui::Pos2, pressed: bool| egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(&ctx, vec![egui::Event::PointerMoved(up)], &mut v);
        frame(&ctx, vec![click(up, true)], &mut v);
        frame(&ctx, vec![click(up, false)], &mut v);
        assert_eq!(v, 2);
        for _ in 0..3 {
            frame(&ctx, vec![egui::Event::PointerMoved(down)], &mut v);
            frame(&ctx, vec![click(down, true)], &mut v);
            frame(&ctx, vec![click(down, false)], &mut v);
        }
        assert_eq!(v, 0);
    }

    fn key(key: Key, modifiers: Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    /// Clicks into the text and selects all of it.
    fn focus_and_select_all(ctx: &egui::Context, v: &mut i32) {
        let r = frame(ctx, vec![], v);
        let at = egui::pos2(r.rect.left() + 4.0, r.rect.center().y);
        frame(ctx, vec![egui::Event::PointerMoved(at)], v);
        frame(ctx, vec![button(at, true)], v);
        frame(ctx, vec![button(at, false)], v);
        frame(ctx, vec![], v);
        frame(ctx, vec![key(Key::A, Modifiers::COMMAND)], v);
    }

    #[test]
    fn keystrokes_that_keep_the_value_are_not_a_change() {
        let ctx = egui::Context::default();
        let mut v = 5;
        focus_and_select_all(&ctx, &mut v);
        let r = frame(&ctx, vec![egui::Event::Text("5".into())], &mut v);
        assert!(!r.changed(), "the same number again");
        let r = frame(&ctx, vec![key(Key::Backspace, Modifiers::NONE)], &mut v);
        assert!(!r.changed(), "an empty field");
        let r = frame(&ctx, vec![egui::Event::Text("x".into())], &mut v);
        assert!(!r.changed(), "not a number");
        assert_eq!(v, 5);
        let r = frame(&ctx, vec![key(Key::Backspace, Modifiers::NONE)], &mut v);
        let r2 = frame(&ctx, vec![egui::Event::Text("7".into())], &mut v);
        assert!(!r.changed() && r2.changed(), "a new value is a change");
        assert_eq!(v, 7);
    }

    #[test]
    fn a_whole_number_box_takes_no_decimals() {
        let ctx = egui::Context::default();
        let mut v = 5;
        focus_and_select_all(&ctx, &mut v);
        for t in ["2", ".", "9"] {
            frame(&ctx, vec![egui::Event::Text(t.into())], &mut v);
        }
        assert_eq!(v, 2, "2.9 is refused, as QSpinBox's validator does");
    }

    #[test]
    fn typed_text_gives_way_to_a_value_changed_elsewhere() {
        let ctx = egui::Context::default();
        let mut v = 5;
        focus_and_select_all(&ctx, &mut v);
        frame(&ctx, vec![egui::Event::Text("8".into())], &mut v);
        assert_eq!(v, 8);
        v = 3; // undo, or another row selected
        frame(&ctx, vec![], &mut v);
        frame(&ctx, vec![egui::Event::Text("9".into())], &mut v);
        assert_eq!(v, 39, "typed after the new value, not after the old text");
    }

    #[test]
    fn tab_into_the_box_selects_its_text() {
        let ctx = egui::Context::default();
        let mut v = 5;
        frame(&ctx, vec![], &mut v);
        frame(&ctx, vec![key(Key::Tab, Modifiers::NONE)], &mut v);
        frame(&ctx, vec![], &mut v);
        frame(&ctx, vec![egui::Event::Text("7".into())], &mut v);
        assert_eq!(v, 7, "the typing replaced the number");
    }

    #[test]
    fn small_wheel_events_add_up_to_notches() {
        let ctx = egui::Context::default();
        let line = ctx.options(|o| o.input_options.line_scroll_speed);
        let mut v = 5;
        let r = frame(&ctx, vec![], &mut v);
        let points = |y: f32| egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: Vec2::new(0.0, y),
            modifiers: Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        };
        frame(
            &ctx,
            vec![egui::Event::PointerMoved(r.rect.center())],
            &mut v,
        );
        let small = line / 10.0;
        for _ in 0..9 {
            frame(&ctx, vec![points(small)], &mut v);
        }
        assert_eq!(v, 5, "less than a notch");
        for _ in 0..11 {
            frame(&ctx, vec![points(small)], &mut v);
        }
        assert_eq!(v, 7, "two notches in all");
    }

    #[test]
    fn a_press_and_release_in_one_frame_steps() {
        let ctx = egui::Context::default();
        let mut v = 5;
        let r = frame(&ctx, vec![], &mut v);
        let up = egui::pos2(r.rect.right() - 6.0, r.rect.top() + 4.0);
        frame(&ctx, vec![egui::Event::PointerMoved(up)], &mut v);
        frame(&ctx, vec![button(up, true), button(up, false)], &mut v);
        assert_eq!(v, 6);
        frame(&ctx, vec![button(up, true)], &mut v);
        frame(&ctx, vec![button(up, false)], &mut v);
        assert_eq!(v, 7, "a slow click steps once");
    }
}
