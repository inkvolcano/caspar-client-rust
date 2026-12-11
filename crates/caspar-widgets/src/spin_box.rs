//! `QSpinBox` and `QDoubleSpinBox` as the style sheets draw them.
//!
//! What a typed text means, which keys the line edit refuses, what the box
//! shows and how it steps is Qt's own logic, ported in [`qtcompat::spin`];
//! numbers are read and written in the system's locale ([`set_number_locale`])
//! as the original's fields are, since it never sets a `QLocale`: on a Dutch
//! or German system the opacity field shows `0,50`. What Qt does, and this
//! does too:
//!
//! * the up and down buttons (16 px wide, top and bottom half) step by the
//!   single step; held down, they repeat after 500 ms every 150 ms
//!   (`SH_SpinBox_ClickAutoRepeatThreshold`/`Rate`);
//! * Up/Down step once (ten times with Ctrl), Page Up/Page Down ten times;
//!   after a step the number is selected;
//! * the wheel over the box steps once per notch (120 eighths of a degree,
//!   half notches add up), ten times with Ctrl, does not scroll what is
//!   behind, and gives the box the focus (`Qt::WheelFocus`);
//! * a key that makes the text something that can never be a value in range
//!   is refused (`QValidator::Invalid`); a text that is a value in range
//!   becomes the value at once (keyboard tracking); Enter or leaving the
//!   field takes the text if it can, else shows the previous value again
//!   (`CorrectToPreviousValue`);
//! * Ctrl+A selects the number between prefix and suffix; the cursor cannot
//!   be put inside the prefix or suffix;
//! * at the minimum or maximum the arrow that cannot step is drawn with the
//!   style sheet's `:off` image, and stepping stops there (no wrapping).

use std::ops::RangeInclusive;
use std::sync::Arc;

use egui::emath::Numeric;
use egui::text::{CCursor, CCursorRange};
use egui::{Context, Id, Key, Modifiers, Rect, Response, Sense, Ui, Vec2, Widget, WidgetInfo};
use qtcompat::locale::NumberLocale;
use qtcompat::spin::{SpinConfig, SpinEdit};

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

fn locale_id() -> Id {
    Id::unique("caspar_widgets::number_locale")
}

/// The locale every spin box reads and writes numbers in: the system's,
/// which the shell sets once at start ([`NumberLocale::from_environment`]
/// on Linux, the user's separators on Windows and macOS). Without it, the C
/// locale.
pub fn set_number_locale(ctx: &Context, locale: NumberLocale) {
    ctx.data_mut(|d| d.insert_temp(locale_id(), Arc::new(locale)));
}

/// The locale set by [`set_number_locale`], or the C locale.
pub fn number_locale(ctx: &Context) -> Arc<NumberLocale> {
    ctx.data(|d| d.get_temp::<Arc<NumberLocale>>(locale_id()))
        .unwrap_or_else(|| Arc::new(NumberLocale::c()))
}

/// What the spin box with this response id was drawn with last frame: its
/// range, step, decimals, prefix, suffix and special value text. For
/// audits that compare every field with the original's.
pub fn spin_config(ctx: &Context, id: Id) -> Option<SpinConfig> {
    ctx.data(|d| d.get_temp::<SpinConfig>(id.with("spin_config")))
}

/// What the line edit of the spin box with this response id showed last
/// frame: its text, the cursor and the other end of the selection (in
/// characters). For tests that replay the original's sessions.
pub fn line_edit(ctx: &Context, id: Id) -> Option<(String, usize, usize)> {
    ctx.data(|d| d.get_temp::<(String, usize, usize)>(id.with("line")))
}

/// Where the line edit of the spin box with this response id was last
/// frame: the text part left of the arrows. A press there is a press on
/// `QAbstractSpinBox`'s line edit, a widget of its own in Qt (the arrows and
/// the keys belong to the box, the line edit's focus proxy), which the
/// Inspector's undo tells apart.
pub fn line_edit_rect(ctx: &Context, id: Id) -> Option<Rect> {
    ctx.data(|d| d.get_temp::<Rect>(id.with("line_rect")))
}

/// A spin box over any number, with the original's look. Builder methods
/// mirror `egui::DragValue`'s where they mean the same.
pub struct SpinBox<'a> {
    get_set: GetSet<'a>,
    config: SpinConfig,
    width: Option<f32>,
    border: Option<egui::Color32>,
    wheel_needs_focus: bool,
}

impl<'a> SpinBox<'a> {
    /// A spin box for `value`. Integers are a `QSpinBox`; floats a
    /// `QDoubleSpinBox` with two decimals, its default.
    pub fn new<N: Numeric>(value: &'a mut N) -> Self {
        let get_set: GetSet<'a> = Box::new(move |set: Option<f64>| {
            if let Some(v) = set {
                *value = N::from_f64(v);
            }
            value.to_f64()
        });
        let config = if N::INTEGRAL {
            let clamp = |v: f64| v.clamp(f64::from(i32::MIN), f64::from(i32::MAX));
            SpinConfig {
                min: clamp(N::MIN.to_f64()),
                max: clamp(N::MAX.to_f64()),
                ..SpinConfig::int(0, 0)
            }
        } else {
            SpinConfig::double(0.0, 99.99, 2)
        };
        Self {
            get_set,
            config,
            width: None,
            border: None,
            wheel_needs_focus: false,
        }
    }

    /// `setRange` (a double box rounds the ends to its decimals).
    pub fn range<N: Numeric>(mut self, range: RangeInclusive<N>) -> Self {
        self.config.min = self.config.round(range.start().to_f64());
        self.config.max = self.config.round(range.end().to_f64()).max(self.config.min);
        self
    }

    /// `setSingleStep`.
    pub fn step(mut self, step: f64) -> Self {
        self.config.step = step;
        self
    }

    /// `setDecimals` (of a `QDoubleSpinBox`; an integer box has none).
    pub fn decimals(mut self, decimals: usize) -> Self {
        if self.config.decimals.is_some() {
            self.config.decimals = Some(decimals);
            self.config.min = self.config.round(self.config.min);
            self.config.max = self.config.round(self.config.max);
        }
        self
    }

    /// `setPrefix`.
    pub fn prefix(mut self, prefix: impl ToString) -> Self {
        self.config.prefix = prefix.to_string();
        self
    }

    /// `setSuffix`.
    pub fn suffix(mut self, suffix: impl ToString) -> Self {
        self.config.suffix = suffix.to_string();
        self
    }

    /// `setSpecialValueText`: the minimum is shown as `text` (without prefix
    /// or suffix), and typing `text` sets the minimum.
    pub fn special_value_text(mut self, text: impl ToString) -> Self {
        self.config.special = text.to_string();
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

    /// The original's `WheelGuard`: the wheel changes the box only once it
    /// has the focus (a click); before that the wheel scrolls what the box
    /// sits in. The Inspector, the Simple Inspector and Simple Mode's grid
    /// boxes have it; every other `QSpinBox` takes the wheel on hover.
    pub fn wheel_needs_focus(mut self, needs: bool) -> Self {
        self.wheel_needs_focus = needs;
        self
    }
}

/// The value as the C locale shows it with `decimals` places (Qt rounds an
/// exact tie away from zero).
pub fn format_value(value: f64, decimals: usize) -> String {
    NumberLocale::c().format_fixed(value, decimals)
}

/// The editing state of a focused spin box, kept between frames.
#[derive(Clone, Debug)]
struct Editing {
    edit: SpinEdit,
    /// The other end of the selection (`edit.cursor` is the moving end).
    anchor: usize,
    /// An input method's pre-edit text is in the line edit: not validated
    /// until it is committed (Qt's line edit holds pre-edit text apart).
    composing: Option<(String, usize, usize)>,
    /// The owner's value at the end of the last frame: a different one now
    /// was set from outside.
    owner: f64,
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

fn char_range(edit_id: Id, ctx: &Context) -> Option<(usize, usize)> {
    egui::TextEdit::load_state(ctx, edit_id)
        .and_then(|s| s.cursor.char_range())
        .map(|r| (r.primary.index.0, r.secondary.index.0))
}

fn set_char_range(edit_id: Id, ctx: &Context, cursor: usize, anchor: usize) {
    let mut state = egui::TextEdit::load_state(ctx, edit_id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange {
        primary: CCursor::new(cursor),
        secondary: CCursor::new(anchor),
        h_pos: None,
    }));
    state.store(ctx, edit_id);
}

/// `_q_editorCursorPositionChanged`: a cursor moved into the prefix or the
/// suffix (no selection) goes back to the number.
fn keep_out_of_affixes(
    config: &SpinConfig,
    text: &str,
    old: usize,
    new: usize,
) -> Option<(usize, usize)> {
    if !config.special.is_empty() && text == config.special {
        return None;
    }
    let len = text.chars().count();
    let prefix = config.prefix.chars().count();
    let suffix = config.suffix.chars().count();
    if new < prefix && new != 0 {
        Some(if old == 0 {
            (prefix, prefix)
        } else {
            (old, old)
        })
    } else if new > len.saturating_sub(suffix) && new != len {
        Some(if old == len {
            let p = len - suffix;
            (p, p)
        } else {
            (len, len)
        })
    } else {
        None
    }
}

impl Widget for SpinBox<'_> {
    fn ui(mut self, ui: &mut Ui) -> Response {
        let s = style(ui.ctx());
        let locale = number_locale(ui.ctx());
        let config = self.config.clone();
        let id = ui.next_auto_id();
        let edit_id = id.with("edit");
        let editing_id = id.with("editing");
        let value = (self.get_set)(None);
        let shown = config.display_text(&locale, value);

        // A field width the layout set (`interact_size.x` changed from the
        // style's) is taken as it is, as a QGridLayout cell sizes the box;
        // otherwise the box is as wide as its widest value (`sizeHint`).
        let laid_out = ui.spacing().interact_size.x;
        let field =
            (laid_out != ui.ctx().global_style().spacing.interact_size.x).then_some(laid_out);
        let width = self.width.or(field).unwrap_or_else(|| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            let widest = [config.min, config.max, value]
                .into_iter()
                .filter(|v| v.abs() < 1e9)
                .map(|v| {
                    let t = config.display_text(&locale, v);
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

        // The editing state lives while the line edit has the focus; the
        // arrows and the wheel step a box without it too.
        let focused = ui.memory(|m| m.has_focus(edit_id));
        let stored: Option<Editing> = ui.data(|d| d.get_temp(editing_id));
        // Editing last frame: the focus may have gone between frames.
        let was_editing = stored.is_some();
        let mut editing = match stored {
            Some(mut e) => {
                if value != e.owner {
                    // Changed from outside (undo, another view, the next
                    // row): Qt's setValue drops typed text that is still
                    // pending and shows the new value.
                    e.edit.set_value(&config, &locale, value);
                    e.anchor = e.edit.cursor;
                }
                e
            }
            None => {
                let edit = SpinEdit::showing(&config, &locale, value);
                let (cursor, anchor) =
                    char_range(edit_id, ui.ctx()).unwrap_or((edit.cursor, edit.cursor));
                let len = edit.text.chars().count();
                Editing {
                    anchor: anchor.min(len),
                    edit: SpinEdit {
                        cursor: cursor.min(len),
                        ..edit
                    },
                    composing: None,
                    owner: value,
                }
            }
        };
        let wheel_id = id.with("wheel");
        editing.edit.wheel_remainder = ui.data(|d| d.get_temp::<i32>(wheel_id)).unwrap_or(0);
        let mut stepped = false;
        let select_number = |e: &mut Editing| {
            let (lo, hi) = e.edit.select_all_range(&config);
            e.edit.cursor = lo;
            e.anchor = hi;
        };

        // ---- the arrow buttons: press, hold and repeat ----
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let now = ui.input(|i| i.time);
        let held_id = id.with("held");
        let up_hover =
            enabled && pointer.is_some_and(|p| up_rect.contains(p)) && response.hovered();
        let down_hover =
            enabled && pointer.is_some_and(|p| down_rect.contains(p)) && response.hovered();
        let arrow_step = |arrow: Arrow, e: &mut Editing| {
            let (u, d) = config.step_enabled(e.edit.value);
            let ok = if arrow == Arrow::Up { u } else { d };
            ok && e
                .edit
                .step_by(&config, &locale, if arrow == Arrow::Up { 1 } else { -1 })
        };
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
                    stepped |= arrow_step(arrow, &mut editing);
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
                        stepped |= arrow_step(arrow, &mut editing);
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
                    stepped |= arrow_step(Arrow::Up, &mut editing);
                } else if down_hover {
                    stepped |= arrow_step(Arrow::Down, &mut editing);
                }
            }
        }

        // ---- keys: steps, Enter and select all, before the line edit ----
        let mut entered = false;
        if enabled && focused && editing.composing.is_none() {
            let keys = ui.input_mut(|i| {
                let mut found = Vec::new();
                for (key, steps) in [
                    (Key::ArrowUp, 1),
                    (Key::ArrowDown, -1),
                    (Key::PageUp, 10),
                    (Key::PageDown, -10),
                ] {
                    for ctrl in [false, true] {
                        let m = if ctrl {
                            Modifiers::COMMAND
                        } else {
                            Modifiers::NONE
                        };
                        while i.consume_key(m, key) {
                            found.push((steps, ctrl));
                        }
                    }
                }
                found
            });
            for (steps, ctrl) in keys {
                stepped |= editing.edit.key_step(&config, &locale, steps, ctrl);
            }
            // QAbstractSpinBox ignores Enter after interpreting it, so a
            // dialog's default button still takes it: it is not consumed.
            if ui.input(|i| {
                i.events.iter().any(|e| {
                    matches!(e, egui::Event::Key { key: Key::Enter, pressed: true, modifiers, .. }
                        if modifiers.is_none())
                })
            }) {
                editing.edit.enter(&config, &locale);
                select_number(&mut editing);
                entered = true;
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A)) {
                select_number(&mut editing);
            }
            // QLineEdit moves Left/Right from the cursor even over a
            // selection (egui jumps to the selection's end), and the spin box
            // keeps the cursor out of the prefix and suffix.
            // In right-to-left text (QString::isRightToLeft) Left moves
            // forward.
            let rtl = if qtcompat::qchar::is_right_to_left(&editing.edit.text) {
                -1
            } else {
                1
            };
            for (key, delta) in [(Key::ArrowLeft, -rtl), (Key::ArrowRight, rtl)] {
                while ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                    let len = editing.edit.text.chars().count() as i64;
                    let old = editing.edit.cursor;
                    let new = (old as i64 + i64::from(delta)).clamp(0, len) as usize;
                    let (c, a) = keep_out_of_affixes(&config, &editing.edit.text, old, new)
                        .unwrap_or((new, new));
                    editing.edit.cursor = c;
                    editing.anchor = a;
                }
            }
            // keyPressEvent: typed text never goes into the prefix.
            let typing = ui.input(|i| {
                i.events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Text(t) if !t.is_empty()))
            });
            let prefix = config.prefix.chars().count();
            if typing && editing.edit.cursor < prefix {
                editing.edit.cursor = prefix;
                editing.anchor = prefix;
            }
        }
        // The line edit's context menu: Step up / Step down
        // (`QAbstractSpinBox::contextMenuEvent`), enabled as `stepEnabled`.
        if enabled {
            let (u, d) = config.step_enabled(editing.edit.value);
            if let Some(up) = crate::spin_menu::spin(ui.ctx(), edit_id, u, d) {
                stepped |= arrow_step(if up { Arrow::Up } else { Arrow::Down }, &mut editing);
            }
        }
        // ---- the wheel ----
        let over = ui.rect_contains_pointer(rect);
        let swallow_id = id.with("wheel-swallow");
        let mut swallow = ui.data(|d| d.get_temp::<bool>(swallow_id)).unwrap_or(false);
        if enabled && over && (focused || !self.wheel_needs_focus) {
            crate::wheel::claim(ui.ctx(), rect);
            // Angle deltas as Qt's QWheelEvent has them, 120 a notch. A
            // touchpad's pixel deltas are 2 angle units a point, as Qt's
            // Cocoa plugin makes them, added up over the frame.
            let notch = crate::wheel::TOUCHPAD_POINTS_PER_NOTCH;
            let frame_notches = crate::wheel::frame_notches(ui.ctx());
            let notches: Vec<(i32, bool)> = if let Some(notches) = &frame_notches {
                // The window cut these notches into pixels before the box
                // could claim the wheel (its first frame under the pointer):
                // each counts as it came, Ctrl as the step modifier.
                notches
                    .iter()
                    .map(|n| ((n.lines * 120.0).round() as i32, n.ctrl))
                    .collect()
            } else {
                ui.input(|i| {
                    let mut out: Vec<(i32, bool)> = Vec::new();
                    let mut points: Option<(f32, bool)> = None;
                    for e in &i.events {
                        if let egui::Event::MouseWheel {
                            delta,
                            modifiers,
                            unit,
                            ..
                        } = e
                        {
                            if delta.y == 0.0 {
                                continue;
                            }
                            let ctrl = modifiers.ctrl || modifiers.command;
                            match unit {
                                egui::MouseWheelUnit::Point => {
                                    let angle = delta.y * 120.0 / notch;
                                    points = match points {
                                        Some((a, c)) if c == ctrl => Some((a + angle, c)),
                                        Some((a, c)) => {
                                            out.push((a.round() as i32, c));
                                            Some((angle, ctrl))
                                        }
                                        None => Some((angle, ctrl)),
                                    };
                                }
                                egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => {
                                    if let Some((a, c)) = points.take() {
                                        out.push((a.round() as i32, c));
                                    }
                                    let per = if *unit == egui::MouseWheelUnit::Page {
                                        120.0 * 3.0
                                    } else {
                                        120.0
                                    };
                                    out.push(((delta.y * per).round() as i32, ctrl));
                                }
                            }
                        }
                    }
                    if let Some((a, c)) = points {
                        out.push((a.round() as i32, c));
                    }
                    out
                })
            };
            if !notches.is_empty() {
                if !self.wheel_needs_focus && !focused {
                    // Qt::WheelFocus: the wheel gives the box the focus.
                    ui.memory_mut(|m| m.request_focus(edit_id));
                }
                for (angle, ctrl) in notches {
                    stepped |= editing.edit.wheel(&config, &locale, angle, ctrl);
                }
                // QAbstractSpinBox::wheelEvent accepts the event, also at
                // an end of the range: the page behind never gets it.
                swallow = true;
            }
        }
        // Nothing behind the box scrolls with that wheel, also not with what
        // egui hands out of the notch over the next frames; until that scroll
        // ends or the pointer leaves the box.
        if swallow {
            if over {
                ui.input_mut(|i| {
                    i.events
                        .retain(|e| !matches!(e, egui::Event::MouseWheel { .. }));
                    i.smooth_scroll_delta = Vec2::ZERO;
                });
            }
            if !over || !ui.input(|i| i.is_scrolling()) {
                swallow = false;
            }
        }
        ui.data_mut(|d| d.insert_temp(swallow_id, swallow));
        ui.data_mut(|d| d.insert_temp(wheel_id, editing.edit.wheel_remainder));
        if stepped {
            // SH_SpinBox_SelectOnStep: the number is selected after a step.
            select_number(&mut editing);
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
                editing.edit.step_by(&config, &locale, inc - dec);
            }
            if let Some(v) = set {
                editing.edit.set_value(&config, &locale, v);
            }
        }

        // ---- the line edit ----
        let mut text = if focused || stepped || entered {
            editing.edit.text.clone()
        } else {
            shown.clone()
        };
        if focused {
            set_char_range(edit_id, ui.ctx(), editing.edit.cursor, editing.anchor);
        }
        // An input method's pre-edit text is held apart from validation.
        let composing_now = focused
            && ui.input(|i| {
                i.events
                    .iter()
                    .fold(editing.composing.is_some(), |c, e| match e {
                        egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => !text.is_empty(),
                        egui::Event::Ime(egui::ImeEvent::Commit(_)) => false,
                        _ => c,
                    })
            });
        if composing_now && editing.composing.is_none() {
            editing.composing = Some((
                editing.edit.text.clone(),
                editing.edit.cursor,
                editing.anchor,
            ));
        }
        // The line edit covers the whole text part, so a click anywhere left
        // of the buttons lands in it; its margin puts the text where Qt does.
        let text_rect =
            Rect::from_min_max(inner.min, egui::pos2(buttons.left() - 1.0, inner.bottom()));

        let (can_up, can_down) = {
            let (u, d) = config.step_enabled(editing.edit.value);
            (enabled && u, enabled && d)
        };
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
            .return_key(None)
            .margin(egui::Margin {
                left: (TEXT_LEFT - 1.0) as i8,
                ..egui::Margin::ZERO
            })
            .desired_width(text_rect.width() - (TEXT_LEFT - 1.0))
            .align(egui::Align2::LEFT_CENTER);
        let mut edit_response = put_edit(ui, text_rect, edit);
        let now_focused = ui.memory(|m| m.has_focus(edit_id));
        if now_focused {
            let (cursor, anchor) =
                char_range(edit_id, ui.ctx()).unwrap_or((editing.edit.cursor, editing.anchor));
            if composing_now {
                // Shown as typed; nothing is validated yet.
                editing.edit.text = text.clone();
                editing.edit.cursor = cursor;
                editing.anchor = anchor;
            } else if let Some((old_text, old_cursor, old_anchor)) = editing.composing.take() {
                // Committed: the whole commit is one change to validate.
                editing.edit.text = old_text;
                editing.edit.cursor = old_cursor;
                editing.anchor = old_anchor;
                if text != editing.edit.text && editing.edit.edited(&config, &locale, &text, cursor)
                {
                    editing.anchor = editing.edit.cursor;
                }
            } else if text != editing.edit.text {
                let old_cursor = editing.edit.cursor;
                if editing.edit.edited(&config, &locale, &text, cursor) {
                    editing.anchor = if text == editing.edit.text {
                        anchor
                    } else {
                        editing.edit.cursor
                    };
                } else {
                    // QLineEdit undoes a change its validator calls invalid.
                    editing.edit.cursor = old_cursor;
                }
            } else if cursor == anchor {
                let fixed = keep_out_of_affixes(&config, &text, editing.edit.cursor, cursor);
                let (c, a) = fixed.unwrap_or((cursor, anchor));
                editing.edit.cursor = c;
                editing.anchor = a;
            } else {
                editing.edit.cursor = cursor;
                editing.anchor = anchor;
            }
            // Tab into the box selects the number (QAbstractSpinBox::
            // focusInEvent with Qt::TabFocusReason), so typing replaces it;
            // a click puts the cursor where it lands.
            if !was_editing
                && edit_response.gained_focus()
                && !ui.input(|i| i.pointer.any_pressed() || i.pointer.any_released())
            {
                select_number(&mut editing);
                ui.ctx().request_repaint();
            }
            set_char_range(edit_id, ui.ctx(), editing.edit.cursor, editing.anchor);
        }
        if was_editing && !now_focused {
            // The focus left: a pending text is taken if it can be, and the
            // selection goes.
            editing.composing = None;
            editing.edit.focus_out(&config, &locale);
            let end = editing.edit.cursor;
            editing.anchor = end;
            set_char_range(edit_id, ui.ctx(), end, end);
        }
        let new_value = editing.edit.value;
        let line = if now_focused || was_editing {
            (
                editing.edit.text.clone(),
                editing.edit.cursor,
                editing.anchor,
            )
        } else {
            let (c, a) = char_range(edit_id, ui.ctx()).unwrap_or((0, 0));
            let len = config.display_text(&locale, new_value).chars().count();
            (
                config.display_text(&locale, new_value),
                c.min(len),
                a.min(len),
            )
        };
        ui.data_mut(|d| d.insert_temp(edit_id.with("line"), line));
        if new_value != value {
            (self.get_set)(Some(new_value));
            response.mark_changed();
        }
        if now_focused {
            editing.owner = (self.get_set)(None);
            ui.data_mut(|d| d.insert_temp(editing_id, editing));
        } else {
            ui.data_mut(|d| d.remove::<Editing>(editing_id));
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
        let (min, max, step) = (config.min, config.max, config.step);
        ui.ctx().accesskit_node_builder(response.id, |node| {
            use egui::accesskit::Action;
            node.set_min_numeric_value(min);
            node.set_max_numeric_value(max);
            node.set_numeric_value_step(step);
            node.add_action(Action::SetValue);
            node.add_action(Action::Increment);
            node.add_action(Action::Decrement);
        });
        ui.data_mut(|d| d.insert_temp(response.id.with("spin_config"), config));
        ui.data_mut(|d| d.insert_temp(response.id.with("line_rect"), text_rect));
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

    /// Runs frames from `t` every 16 ms, the first with `events`, and adds
    /// up the scroll a scroll area behind the box would still get.
    fn leaked_scroll(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        t: f64,
        needs_focus: bool,
        v: &mut i32,
    ) -> f32 {
        let mut leaked = 0.0;
        let mut events = Some(events);
        for n in 0..40 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(400.0, 200.0),
                )),
                events: events.take().unwrap_or_default(),
                time: Some(t + n as f64 * 0.016),
                ..Default::default()
            };
            crate::test_frame(ctx, input, |ui| {
                ui.add(
                    SpinBox::new(&mut *v)
                        .range(0..=100)
                        .width(120.0)
                        .wheel_needs_focus(needs_focus),
                );
                leaked += ui.input(|i| i.smooth_scroll_delta.y.abs());
            });
        }
        leaked
    }

    #[test]
    fn the_rest_of_a_wheeled_notch_does_not_scroll_the_page() {
        let notch = || egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: Vec2::new(0.0, 1.0),
            modifiers: Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        };
        // Focused (the Inspector's WheelGuard boxes): the box steps and the
        // page behind gets nothing over the frames egui spreads it on.
        let ctx = egui::Context::default();
        let mut v = 50;
        let r = frame(&ctx, vec![], &mut v);
        let at = egui::pos2(r.rect.left() + 4.0, r.rect.center().y);
        frame(&ctx, vec![egui::Event::PointerMoved(at)], &mut v);
        frame(&ctx, vec![button(at, true)], &mut v);
        frame(&ctx, vec![button(at, false)], &mut v);
        assert_eq!(leaked_scroll(&ctx, vec![notch()], 1.0, true, &mut v), 0.0);
        assert_eq!(v, 51);
        // At the maximum Qt still takes the wheel.
        v = 100;
        assert_eq!(leaked_scroll(&ctx, vec![notch()], 3.0, true, &mut v), 0.0);
        assert_eq!(v, 100);

        // Unfocused behind a WheelGuard: the page scrolls, the value stays.
        let ctx = egui::Context::default();
        let mut v = 50;
        let r = frame(&ctx, vec![], &mut v);
        frame(
            &ctx,
            vec![egui::Event::PointerMoved(r.rect.center())],
            &mut v,
        );
        assert!(leaked_scroll(&ctx, vec![notch()], 1.0, true, &mut v) > 0.0);
        assert_eq!(v, 50);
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

    /// A value set from outside while typed text is pending (empty here)
    /// replaces that text, as `QAbstractSpinBoxPrivate::setValue` does; the
    /// focus leaving then keeps the new value instead of writing back the
    /// old one.
    #[test]
    fn a_new_value_replaces_pending_text() {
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
        frame(&ctx, vec![key(Key::Backspace, Modifiers::NONE)], &mut v);
        assert_eq!(v, 5, "empty text is pending, the value stays");
        // The owner moves on (another row) with a value of its own.
        v = 3;
        let r = frame(&ctx, vec![], &mut v);
        assert_eq!(v, 3);
        assert!(!r.changed(), "the new value is not reported as an edit");
        // The focus leaves: the box keeps 3, not the old row's 5.
        ctx.memory_mut(|m| m.surrender_focus(m.focused().expect("focused")));
        let r = frame(&ctx, vec![], &mut v);
        frame(&ctx, vec![], &mut v);
        assert_eq!(v, 3);
        assert!(!r.changed());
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
        assert!(
            ctx.memory(|m| m.focused().is_some()),
            "Qt::WheelFocus: the wheel focused the box"
        );
        frame(&ctx, vec![wheel(true)], &mut v);
        assert_eq!(v, 16, "ten steps");
        frame(&ctx, vec![wheel(true); 9], &mut v);
        assert_eq!(v, 100, "stopped at the maximum");
    }

    /// The original's `WheelGuard` (Inspector, Simple Inspector, Simple Mode).
    #[test]
    fn a_guarded_box_takes_the_wheel_only_after_a_click() {
        let ctx = egui::Context::default();
        let mut v = 5;
        let guarded = |ctx: &egui::Context, events: Vec<egui::Event>, v: &mut i32| {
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
                out = Some(
                    ui.add(
                        SpinBox::new(v)
                            .range(0..=10)
                            .width(120.0)
                            .wheel_needs_focus(true),
                    ),
                );
            });
            out.expect("drawn")
        };
        let r = guarded(&ctx, vec![], &mut v);
        let over = egui::pos2(r.rect.left() + 4.0, r.rect.center().y);
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: Vec2::new(0.0, 1.0),
            modifiers: Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        };
        guarded(&ctx, vec![egui::Event::PointerMoved(over)], &mut v);
        guarded(&ctx, vec![wheel.clone()], &mut v);
        assert_eq!(v, 5, "no focus: the wheel scrolls past the box");
        let click = |pressed: bool| egui::Event::PointerButton {
            pos: over,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        guarded(&ctx, vec![click(true)], &mut v);
        guarded(&ctx, vec![click(false)], &mut v);
        guarded(&ctx, vec![], &mut v);
        guarded(&ctx, vec![wheel], &mut v);
        assert_eq!(v, 6, "focused: the wheel steps it");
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

    /// A notch the window cut into pixels before the box claimed the wheel
    /// is one step.
    #[test]
    fn a_notch_cut_into_pixels_is_one_step() {
        let ctx = egui::Context::default();
        let mut v = 5;
        let r = frame(&ctx, vec![], &mut v);
        let over = r.rect.center();
        let pixels = |n: usize| {
            let mut events = vec![egui::Event::PointerMoved(over)];
            events.extend((0..n).map(|_| egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, 7.0),
                modifiers: Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            }));
            events
        };
        crate::set_frame_notches(
            &ctx,
            &[crate::Notch {
                lines: 1.0,
                ctrl: false,
            }],
        );
        frame(&ctx, pixels(15), &mut v);
        assert_eq!(v, 6);
        // A Ctrl notch the window made a page of pixels: ten steps, as
        // QAbstractSpinBox's step modifier.
        crate::set_frame_notches(
            &ctx,
            &[crate::Notch {
                lines: 1.0,
                ctrl: true,
            }],
        );
        frame(&ctx, pixels(140), &mut v);
        assert_eq!(v, 16);
        crate::set_frame_notches(&ctx, &[]);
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
        // QSpinBox's validator refuses the '.' and QLineEdit undoes it, so
        // the 9 follows the 2 (the Qt spin oracle replays the same).
        assert_eq!(v, 29, "the '.' is refused, as QSpinBox's validator does");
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
        let small = crate::TOUCHPAD_POINTS_PER_NOTCH / 10.0;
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
