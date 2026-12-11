//! `QCheckBox` as the style sheets draw it, and as it takes keys
//! (`QAbstractButton::keyPressEvent`, recorded in `tests/golden/
//! behaviour.txt` by `oracle/widget_behaviour`):
//!
//! * Space presses the box and its release toggles it; a held
//!   Space does not repeat. Esc while Space is down lets go without a toggle.
//!   The style sheets' `:pressed` images are commented out, so a pressed box
//!   looks like any other.
//! * Enter does nothing to it: the dialog's default button gets it.
//! * Up/Left move the focus to the previous control in the Tab order,
//!   Down/Right to the next one.
//! * A click toggles it only on the indicator or the text, not the empty
//!   row beside them.
//! * A tristate box goes unchecked, partly checked, checked, unchecked.

use egui::{Key, Rect, Response, Role, Sense, TextStyle, Ui, Vec2, Widget, WidgetInfo, WidgetText};

use crate::images::Image;
use crate::style::{border, style};

/// The indicator: `*::indicator { width: 11px; height: 11px }` plus its 1 px
/// border.
pub const INDICATOR: f32 = 13.0;

/// From the indicator's left edge to the text (13 px box and Qt's 6 px
/// `PM_CheckBoxLabelSpacing`), measured on the original.
pub const TEXT_OFFSET: f32 = 19.0;

/// `Qt::CheckState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum CheckState {
    /// `Qt::Unchecked`.
    #[default]
    Unchecked = 0,
    /// `Qt::PartiallyChecked`: only a tristate box has it.
    PartiallyChecked = 1,
    /// `Qt::Checked`.
    Checked = 2,
}

impl CheckState {
    /// `QCheckBox::nextCheckState`: a click's next state.
    pub fn next(self, tristate: bool) -> Self {
        match (self, tristate) {
            (Self::Unchecked, true) => Self::PartiallyChecked,
            (Self::Unchecked, false) | (Self::PartiallyChecked, _) => Self::Checked,
            (Self::Checked, _) => Self::Unchecked,
        }
    }

    /// `isChecked()`: a partly checked box counts as checked.
    pub fn is_checked(self) -> bool {
        self != Self::Unchecked
    }
}

/// A key as a check box sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckKey {
    /// Space (`ButtonPressKeys`).
    Space,
    /// Return or Enter.
    Enter,
    /// Escape.
    Escape,
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Anything else.
    Other,
}

/// What a key press does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    /// The box used it (Space down, or Esc letting go of Space).
    Press,
    /// The focus goes to the previous control.
    FocusPrevious,
    /// The focus goes to the next control.
    FocusNext,
    /// The box did not use it: it goes on to the dialog.
    Ignored,
}

/// A check box's key state between frames: whether Space holds it down.
#[derive(Clone, Copy, Debug, Default)]
pub struct CheckModel {
    down: bool,
}

impl CheckModel {
    /// Space holds the box down.
    pub fn down(&self) -> bool {
        self.down
    }

    /// A key went down (not a repeat).
    pub fn key_down(&mut self, key: CheckKey) -> KeyAction {
        match key {
            CheckKey::Space => {
                self.down = true;
                KeyAction::Press
            }
            CheckKey::Up | CheckKey::Left => KeyAction::FocusPrevious,
            CheckKey::Down | CheckKey::Right => KeyAction::FocusNext,
            CheckKey::Escape if self.down => {
                self.down = false;
                KeyAction::Press
            }
            CheckKey::Enter | CheckKey::Escape | CheckKey::Other => KeyAction::Ignored,
        }
    }

    /// A key came up; true when that clicks the box (Space let go).
    pub fn key_up(&mut self, key: CheckKey) -> bool {
        if key == CheckKey::Space && self.down {
            self.down = false;
            return true;
        }
        false
    }
}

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
        let model_id = response.id.with("keys");
        let mut model: CheckModel = ui.data(|d| d.get_temp(model_id)).unwrap_or_default();
        let focused = response.has_focus();
        // egui turns Space and Enter on a focused widget into a click; Qt
        // toggles on Space's release and leaves Enter to the dialog. Pointer
        // and accessibility clicks stay clicks.
        let keyed = focused && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter));
        let mut toggle =
            response.clicked() && !(keyed && !response.clicked_by(egui::PointerButton::Primary));
        if focused {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    response.id,
                    egui::EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..Default::default()
                    },
                )
            });
            let keys: Vec<(CheckKey, bool, bool)> = ui.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Key {
                            key,
                            pressed,
                            repeat,
                            modifiers,
                            ..
                        } if !modifiers.any() || *key == Key::Space => {
                            let k = match key {
                                Key::Space => CheckKey::Space,
                                Key::Escape => CheckKey::Escape,
                                Key::ArrowUp => CheckKey::Up,
                                Key::ArrowDown => CheckKey::Down,
                                Key::ArrowLeft => CheckKey::Left,
                                Key::ArrowRight => CheckKey::Right,
                                _ => return None,
                            };
                            Some((k, *pressed, *repeat))
                        }
                        _ => None,
                    })
                    .collect()
            });
            for (key, pressed, repeat) in keys {
                if !pressed {
                    toggle |= model.key_up(key);
                } else if !repeat {
                    let direction = match model.key_down(key) {
                        KeyAction::FocusPrevious => Some(egui::FocusDirection::Previous),
                        KeyAction::FocusNext => Some(egui::FocusDirection::Next),
                        KeyAction::Press | KeyAction::Ignored => None,
                    };
                    if let Some(d) = direction {
                        ui.memory_mut(|m| m.move_focus(d));
                    }
                }
            }
        } else {
            model = CheckModel::default();
        }
        ui.data_mut(|d| d.insert_temp(model_id, model));
        if toggle {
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

    fn key(key: Key, pressed: bool) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// One frame of a focused check box; returns whether it changed and the
    /// events nobody used.
    fn focused(ctx: &egui::Context, on: &mut bool, events: Vec<egui::Event>) -> bool {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut changed = false;
        crate::test_frame(ctx, input, |ui| {
            let r = checkbox(ui, on, "Loop");
            ui.memory_mut(|m| m.request_focus(r.id));
            changed = r.changed();
        });
        changed
    }

    #[test]
    fn space_toggles_on_release_and_enter_is_left_alone() {
        let ctx = egui::Context::default();
        let mut on = false;
        focused(&ctx, &mut on, vec![]);
        focused(&ctx, &mut on, vec![]);
        assert!(
            !focused(&ctx, &mut on, vec![key(Key::Space, true)]),
            "pressed: not yet"
        );
        assert!(!on);
        assert!(focused(&ctx, &mut on, vec![key(Key::Space, false)]));
        assert!(on, "released: toggled");
        assert!(!focused(&ctx, &mut on, vec![key(Key::Enter, true)]));
        assert!(on, "Enter is the dialog's");
    }

    #[test]
    fn tristate_cycles_like_qt() {
        let mut s = CheckState::Unchecked;
        let mut seen = Vec::new();
        for _ in 0..4 {
            s = s.next(true);
            seen.push(s as u8);
        }
        assert_eq!(seen, [1, 2, 0, 1]);
        assert_eq!(CheckState::Checked.next(false), CheckState::Unchecked);
    }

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
