//! Dialog chrome in egui, as Qt draws and answers it: the button row of a
//! `QDialogButtonBox` in the platform's order with its default button, the
//! keys of a `QDialog` (Enter presses the default button, Esc rejects), and
//! `QMessageBox` (icon, text, informative and detailed text, buttons, Enter
//! and Esc). The rules are in [`crate::button_box`], checked against Qt.
//!
//! Every Rust dialog draws its buttons and keys through here, so a dialog
//! laid out on macOS shows Cancel before OK as the C++ client does there.

use crate::button_box::{
    BoxButton, ButtonBoxSpec, ButtonRole, FixedRow, Icon, Keys, MessageSpec, Settled, Slot,
    StandardButton, HIDE_DETAILS, MAC_GAP, SHOW_DETAILS,
};
use egui::{
    Align, Color32, Context, Id, Key, Layout, Modifiers, RichText, Sense, Stroke, Ui, Vec2,
};

/// Draws a button row laid out as `slots` (see [`crate::button_box::arrange`]):
/// what comes before the stretch from the left, what follows it against the
/// right edge. The default button gets the selection stroke, as Qt draws the
/// default button's frame. Returns the index of the button clicked.
pub fn button_row(
    ui: &mut Ui,
    buttons: &[BoxButton],
    slots: &[Slot],
    default: Option<usize>,
    enabled: &dyn Fn(usize) -> bool,
) -> RowResponse {
    button_row_sized(ui, buttons, slots, default, enabled, Vec2::ZERO)
}

/// [`button_row`] with a minimum size for every button (a dialog whose
/// stylesheet or code fixes the button size).
pub fn button_row_sized(
    ui: &mut Ui,
    buttons: &[BoxButton],
    slots: &[Slot],
    default: Option<usize>,
    enabled: &dyn Fn(usize) -> bool,
    min_size: Vec2,
) -> RowResponse {
    let split = slots
        .iter()
        .position(|s| *s == Slot::Stretch)
        .unwrap_or(slots.len());
    let (left, right) = slots.split_at(split);
    let right = right.get(1..).unwrap_or(&[]);
    let mut out = RowResponse::default();
    let draw = |ui: &mut Ui, slot: &Slot, out: &mut RowResponse| match *slot {
        Slot::Button(i) => {
            let b = &buttons[i];
            let mut button = egui::Button::new(&b.text).min_size(min_size);
            if default == Some(i) {
                button = button.stroke(ui.visuals().selection.stroke);
            }
            if !b.focusable {
                // Qt::NoFocus: clickable, never a Tab stop.
                button = button.sense(Sense::CLICK);
            }
            let on = enabled(i);
            let mut response = ui.add_enabled(on, button);
            if !b.tooltip.is_empty() {
                response = if on {
                    response.on_hover_text(&b.tooltip)
                } else {
                    // Qt reads `toolTip` as the description whether or not
                    // the button is enabled; egui's `on_disabled_hover_text`
                    // does not describe it.
                    let tip = b.tooltip.clone();
                    ui.ctx()
                        .accesskit_node_builder(response.id, |n| n.set_description(tip));
                    response.on_disabled_hover_text(&b.tooltip)
                };
            }
            if response.has_focus() {
                out.focused = Some(i);
            }
            if response.clicked() {
                out.clicked = Some(i);
            }
            out.ids.push((i, response.id));
        }
        Slot::Gap => ui.add_space(MAC_GAP),
        Slot::Stretch => {}
    };
    ui.horizontal(|ui| {
        for slot in left {
            draw(ui, slot, &mut out);
        }
        if !right.is_empty() {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for slot in right.iter().rev() {
                    draw(ui, slot, &mut out);
                }
            });
        }
    });
    out
}

/// What [`button_row`] reports.
#[derive(Clone, Debug, Default)]
pub struct RowResponse {
    /// The button clicked this frame.
    pub clicked: Option<usize>,
    /// The button that has keyboard focus.
    pub focused: Option<usize>,
    /// Each drawn button's widget id.
    pub ids: Vec<(usize, Id)>,
}

impl RowResponse {
    /// Gives `index` keyboard focus.
    pub fn focus(&self, ui: &Ui, index: usize) {
        if let Some((_, id)) = self.ids.iter().find(|(i, _)| *i == index) {
            ui.memory_mut(|m| m.request_focus(*id));
        }
    }
}

/// A key a dialog acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogKey {
    /// Enter pressed this button (the default, or the focused one).
    Button(usize),
    /// Esc rejected the dialog (`QDialog::reject`).
    Reject,
}

/// `QDialog::keyPressEvent` for a dialog that has the keyboard: Esc rejects;
/// Enter (plain, or keypad Enter) presses the default button when it is
/// enabled. A focused button is left to egui, which clicks it on Enter and
/// Space itself (Qt's auto-default button is the default while focused).
/// Consumes the keys it acts on.
pub fn dialog_keys(
    ui: &Ui,
    row: &RowResponse,
    default: Option<usize>,
    enabled: &dyn Fn(usize) -> bool,
) -> Option<DialogKey> {
    // An open combo list is a Qt popup: it takes Esc (and Enter) first and
    // closes only itself, so `QDialog::keyPressEvent` never sees them.
    if popup_has_keys(ui.ctx()) {
        return None;
    }
    if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        return Some(DialogKey::Reject);
    }
    if row.focused.is_some() {
        return None;
    }
    let d = default?;
    if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) && enabled(d) {
        return Some(DialogKey::Button(d));
    }
    None
}

/// Whether an open popup (a combo box's list, a menu) takes this frame's
/// keys, as a Qt popup takes Esc and Enter before the dialog under it. True
/// while one is open, and in the frame after: egui closes a combo list on
/// Esc while drawing it, before the dialog's own key check runs, so "open
/// at the start of the frame" is what counts. Call it every frame the
/// dialog is drawn (not only when Esc is down), so it sees the list open.
pub fn popup_has_keys(ctx: &Context) -> bool {
    let key = Id::unique("caspar_common::dialog::popup_seen");
    let pass = ctx.cumulative_pass_nr();
    if egui::Popup::is_any_open(ctx) {
        ctx.data_mut(|d| d.insert_temp(key, pass));
        return true;
    }
    ctx.data(|d| d.get_temp::<u64>(key))
        .is_some_and(|seen| seen + 1 >= pass)
}

/// `QInputDialog::setVisible`: the input field (a spin box) has the
/// keyboard while the box is open, so a number typed at once replaces the
/// one shown and Enter accepts what was typed. Call just before adding the
/// field's `DragValue` (it names the next widget). It takes the focus
/// whenever nothing in the box has it (the first frame, and after a click on
/// the box's empty area, which in Qt leaves the focus where it was). Given
/// before the field is drawn, egui selects its text as it gains the focus,
/// as Qt's `selectAll`.
pub fn input_field_focus(ui: &Ui) {
    let id = ui.next_auto_id();
    ui.memory_mut(|m| {
        if m.focused().is_none() {
            m.request_focus(id);
        }
    });
}

/// Whether a modal box ([`MessageBox`], [`message_box`] or any other
/// `egui::Modal`) was open last frame. A window's shortcut handling must treat
/// its own window as inactive then, application-wide shortcuts included: Qt's
/// `QShortcutMap` does not fire an `ApplicationShortcut` while a modal dialog
/// blocks the window, so the box gets Esc as its escape button.
pub fn modal_box_open(ctx: &Context) -> bool {
    ctx.memory(|m| m.top_modal_layer()).is_some()
}

/// Whether a modeless dialog window has the keyboard, as an activated Qt
/// window does: true when it opens, false after a click outside it, true
/// again after a click inside it. Call inside the window with its id.
pub fn window_is_active(ui: &Ui, id: Id) -> bool {
    let rect = ui
        .ctx()
        .memory(|m| m.area_rect(ui.layer_id().id))
        .unwrap_or_else(|| ui.max_rect());
    let pressed = ui.input(|i| {
        if i.pointer.any_pressed() {
            i.pointer.interact_pos()
        } else {
            None
        }
    });
    let key = id.with("dialog-active");
    let mut active = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(true);
    if let Some(pos) = pressed {
        active = rect.contains(pos);
    }
    ui.data_mut(|d| d.insert_temp(key, active));
    active
}

/// Forgets a window's active state, so it is active again when it next opens.
pub fn forget_window(ctx: &Context, id: Id) {
    ctx.data_mut(|d| d.remove::<bool>(id.with("dialog-active")));
}

/// A `QDialogButtonBox` at the bottom of a dialog: draws the row in the
/// platform order with the default button, and (when `keys` is set) answers
/// Enter and Esc like `QDialog`. `field_first` says a field before the box
/// has the focus when the dialog opens (Enter then presses the default).
pub struct ButtonBox<'a> {
    spec: &'a ButtonBoxSpec,
    enabled: Vec<bool>,
    keys: bool,
    field_first: bool,
    min_size: Vec2,
}

/// What a [`ButtonBox`] reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ButtonBoxResponse {
    /// The button clicked or pressed with Enter.
    pub clicked: Option<usize>,
    /// Esc was pressed, or a reject-role button clicked (`rejected()`).
    pub rejected: bool,
    /// An accept- or yes-role button was clicked (`accepted()`).
    pub accepted: bool,
}

impl<'a> ButtonBox<'a> {
    /// A box over `spec`, every button enabled, keys on.
    pub fn new(spec: &'a ButtonBoxSpec) -> Self {
        ButtonBox {
            spec,
            enabled: vec![true; spec.buttons.len()],
            keys: true,
            field_first: false,
            min_size: Vec2::ZERO,
        }
    }

    /// A minimum size for every button.
    pub fn min_size(mut self, size: Vec2) -> Self {
        self.min_size = size;
        self
    }

    /// Enables or disables a button.
    pub fn enabled(mut self, index: usize, enabled: bool) -> Self {
        if let Some(e) = self.enabled.get_mut(index) {
            *e = enabled;
        }
        self
    }

    /// Whether the dialog has the keyboard (see [`window_is_active`]).
    pub fn keys(mut self, keys: bool) -> Self {
        self.keys = keys;
        self
    }

    /// A field before the box takes the focus when the dialog opens.
    pub fn field_first(mut self, field_first: bool) -> Self {
        self.field_first = field_first;
        self
    }

    /// The default button, first focus and Enter target.
    pub fn settled_keys(&self) -> Keys {
        self.spec.keys(self.field_first)
    }

    /// Draws the row and handles the keys.
    pub fn show(self, ui: &mut Ui) -> ButtonBoxResponse {
        let keys = self.settled_keys();
        let enabled = |i: usize| self.enabled.get(i).copied().unwrap_or(true);
        let slots = self.spec.slots();
        let row = button_row_sized(
            ui,
            &self.spec.buttons,
            &slots,
            keys.default,
            &enabled,
            self.min_size,
        );
        let mut clicked = row.clicked;
        let mut rejected = false;
        if self.keys {
            match dialog_keys(ui, &row, keys.enter, &enabled) {
                Some(DialogKey::Button(i)) => clicked = Some(i),
                Some(DialogKey::Reject) => rejected = true,
                None => {}
            }
        }
        let role = clicked.map(|i| self.spec.buttons[i].role);
        ButtonBoxResponse {
            clicked,
            rejected: rejected || role == Some(ButtonRole::Reject),
            accepted: matches!(role, Some(ButtonRole::Accept | ButtonRole::Yes)),
        }
    }
}

/// What a [`fixed_row`] reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FixedResponse {
    /// The button clicked, pressed with Enter, or with its Alt mnemonic.
    pub clicked: Option<usize>,
    /// Esc was pressed (`QDialog::reject`).
    pub rejected: bool,
}

/// Draws a row of plain push buttons (see [`FixedRow`]) and, when `keys` is
/// set, answers Enter (the default, if the row has one), Esc (reject) and
/// each button's Alt mnemonic (`&OK` is Alt+O).
pub fn fixed_row(
    ui: &mut Ui,
    row: &FixedRow,
    enabled: &dyn Fn(usize) -> bool,
    keys: bool,
    field_first: bool,
) -> FixedResponse {
    let k = row.keys(field_first);
    let drawn = button_row(ui, &row.buttons, &row.slots, k.default, enabled);
    let mut out = FixedResponse {
        clicked: drawn.clicked,
        rejected: false,
    };
    if !keys || out.clicked.is_some() {
        return out;
    }
    match dialog_keys(ui, &drawn, k.enter, enabled) {
        Some(DialogKey::Button(i)) => out.clicked = Some(i),
        Some(DialogKey::Reject) => out.rejected = true,
        None => {
            for i in 0..row.buttons.len() {
                let Some(key) = row.mnemonic(i).and_then(|c| Key::from_name(&c.to_string())) else {
                    continue;
                };
                if enabled(i) && ui.input_mut(|inp| inp.consume_key(Modifiers::ALT, key)) {
                    out.clicked = Some(i);
                    break;
                }
            }
        }
    }
    out
}

/// The answer of a [`MessageBox`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// The button's index in [`MessageSpec::buttons`] (0 for the OK button
    /// Qt adds to a box given none).
    pub index: usize,
    /// The standard button, if it is one (`QMessageBox::exec`'s result).
    pub standard: Option<StandardButton>,
    /// The button's role.
    pub role: ButtonRole,
}

impl Answer {
    /// The answer is this standard button.
    pub fn is(&self, button: StandardButton) -> bool {
        self.standard == Some(button)
    }
}

/// A `QMessageBox`, drawn as an egui modal. Keep it while it waits and call
/// [`MessageBox::show`] every frame until it answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageBox {
    /// What it shows.
    pub spec: MessageSpec,
    details_shown: bool,
    focused_once: bool,
}

impl MessageBox {
    /// A box over `spec`.
    pub fn new(spec: MessageSpec) -> Self {
        MessageBox {
            spec,
            details_shown: false,
            focused_once: false,
        }
    }

    /// The box as Qt settles it (row, default, Esc).
    pub fn settled(&self) -> Settled {
        self.spec.settle()
    }

    /// Draws the box over everything; `Some` once a button is pressed (by
    /// click, Enter on the default button, or Esc on the escape button). Esc
    /// does nothing in a box without an escape button, as in Qt, and a click
    /// outside the box does nothing either.
    pub fn show(&mut self, ctx: &Context, id: Id) -> Option<Answer> {
        let settled = self.spec.settle();
        let mut pressed = None;
        egui::Modal::new(id).show(ctx, |ui| {
            ui.set_max_width(520.0);
            ui.label(RichText::new(&self.spec.title).strong());
            ui.add_space(6.0);
            ui.horizontal_top(|ui| {
                if self.spec.icon != Icon::None {
                    draw_icon(ui, self.spec.icon);
                    ui.add_space(8.0);
                }
                ui.vertical(|ui| {
                    ui.add(egui::Label::new(&self.spec.text).wrap());
                    if !self.spec.informative.is_empty() {
                        ui.add_space(6.0);
                        ui.add(egui::Label::new(&self.spec.informative).wrap());
                    }
                });
            });
            ui.add_space(10.0);
            let mut buttons = settled.buttons.clone();
            if let Some(d) = settled.details {
                buttons[d].text = if self.details_shown {
                    HIDE_DETAILS
                } else {
                    SHOW_DETAILS
                }
                .into();
            }
            let enabled = |_: usize| true;
            let row = button_row(ui, &buttons, &settled.slots, settled.keys.default, &enabled);
            if !self.focused_once {
                self.focused_once = true;
                if let Some(f) = settled.keys.focus {
                    row.focus(ui, f);
                }
            }
            let mut hit = row.clicked;
            if hit.is_none() {
                if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                    hit = settled.escape;
                } else if row.focused.is_none() {
                    if let Some(d) = settled.keys.enter {
                        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
                            hit = Some(d);
                        }
                    }
                }
            }
            if let Some(i) = hit {
                if Some(i) == settled.details {
                    self.details_shown = !self.details_shown;
                } else {
                    pressed = Some(i);
                }
            }
            if self.details_shown {
                ui.add_space(6.0);
                let mut text = self.spec.detailed.as_str();
                egui::ScrollArea::vertical()
                    .max_height(160.0)
                    .show(ui, |ui| {
                        ui.add(egui::TextEdit::multiline(&mut text).desired_width(f32::INFINITY));
                    });
            }
        });
        let i = pressed?;
        let b = &settled.buttons[i];
        // The automatically added OK is not in spec.buttons; it is index 0.
        let index = if self.spec.buttons.is_empty() { 0 } else { i };
        Some(Answer {
            index,
            standard: b.standard,
            role: b.role,
        })
    }
}

/// Shows the message box `spec` under `id` until it is answered, keeping its
/// state in egui's memory, so a caller need not hold a [`MessageBox`]. Pass
/// the same spec every frame.
pub fn message_box(ctx: &Context, id: Id, spec: impl FnOnce() -> MessageSpec) -> Option<Answer> {
    let key = id.with("message-box");
    let mut shown = ctx
        .data(|d| d.get_temp::<MessageBox>(key))
        .unwrap_or_else(|| MessageBox::new(spec()));
    let answer = shown.show(ctx, id);
    if answer.is_some() {
        ctx.data_mut(|d| d.remove::<MessageBox>(key));
    } else {
        ctx.data_mut(|d| d.insert_temp(key, shown));
    }
    answer
}

/// Paints a message box icon: a filled disc with its sign, in the colours
/// Qt's standard icons use (blue information, amber warning, red critical,
/// blue question).
pub fn draw_icon(ui: &mut Ui, icon: Icon) {
    let (fill, sign) = match icon {
        Icon::None => return,
        Icon::Information => (Color32::from_rgb(0x2b, 0x6c, 0xc4), "i"),
        Icon::Question => (Color32::from_rgb(0x2b, 0x6c, 0xc4), "?"),
        Icon::Warning => (Color32::from_rgb(0xe8, 0xa3, 0x17), "!"),
        Icon::Critical => (Color32::from_rgb(0xd0, 0x2b, 0x2b), "×"),
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
    let painter = ui.painter();
    painter.circle(rect.center(), 15.0, fill, Stroke::NONE);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        sign,
        egui::FontId::proportional(20.0),
        Color32::WHITE,
    );
}

/// Where [`mark_exec`] keeps the pass it was last called in.
fn exec_key() -> Id {
    Id::NULL.with("caspar-common-exec-dialog")
}

/// Says that a dialog the original `exec()`s, drawn as a plain window, is up
/// this pass. Call it from the dialog's `show` every pass it is drawn. The
/// window then counts it as modal ([`exec_open`]): Qt's `tryModalHelper`
/// refuses every shortcut of the main window behind such a dialog, so its
/// keys (Esc above all, which is the panic clear's) go to the dialog. An
/// `egui::Modal` needs no mark: egui reports it as the top modal layer.
pub fn mark_exec(ctx: &Context) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(exec_key(), pass));
}

/// A dialog called [`mark_exec`] in this pass or the one before: true while
/// the keys of a pass are read, before the dialog is drawn again.
pub fn exec_open(ctx: &Context) -> bool {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<u64>(exec_key()))
        .is_some_and(|marked| marked + 1 >= pass)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::button_box::{MessageSpec, StandardButton};

    #[test]
    fn an_open_message_box_counts_as_modal() {
        let ctx = Context::default();
        let frame = |open: bool| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                if open {
                    message_box(ui.ctx(), Id::NULL.with("test-box"), || {
                        MessageSpec::question(
                            "Close",
                            "Save changes?",
                            &[StandardButton::Yes, StandardButton::No],
                            None,
                        )
                    });
                }
            });
            out.textures_delta.clear();
        };
        frame(false);
        assert!(!modal_box_open(&ctx));
        frame(true);
        frame(true);
        assert!(modal_box_open(&ctx), "the box keeps the keys");
        frame(false);
        frame(false);
        assert!(!modal_box_open(&ctx));
    }

    /// A `QInputDialog::getInt` box: what is typed straight after it opens
    /// replaces the number, and Enter accepts it.
    #[test]
    fn an_int_box_takes_typed_digits_and_enter_accepts_them() {
        use crate::button_box::ButtonBoxSpec;
        let ctx = Context::default();
        let mut value = 5;
        let mut answer = None;
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                egui::Modal::new(Id::unique("int-box")).show(ui.ctx(), |ui| {
                    input_field_focus(ui);
                    ui.add(egui::DragValue::new(&mut value).range(1..=999));
                    let spec = ButtonBoxSpec::new(&[StandardButton::Ok, StandardButton::Cancel]);
                    let r = ButtonBox::new(&spec).field_first(true).show(ui);
                    if r.accepted || r.rejected {
                        answer = Some(r.accepted);
                    }
                });
            });
            out.textures_delta.clear();
        };
        let key = |key: Key, pressed: bool| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        frame(vec![]);
        frame(vec![]);
        frame(vec![egui::Event::Text("45".into())]);
        frame(vec![key(Key::Enter, true), key(Key::Enter, false)]);
        assert_eq!(answer, Some(true));
        assert_eq!(value, 45);
    }

    /// Esc with a combo list open closes the list, not the dialog.
    #[test]
    fn esc_with_an_open_combo_list_leaves_the_dialog_open() {
        use crate::button_box::ButtonBoxSpec;
        let ctx = Context::default();
        let answer = std::cell::Cell::new(None);
        let mut choice = 0;
        let mut frame = |events: Vec<egui::Event>, open_list: bool| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                egui::Modal::new(Id::unique("combo-box")).show(ui.ctx(), |ui| {
                    let combo = egui::ComboBox::from_id_salt("mode")
                        .selected_text(choice.to_string())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut choice, 0, "0");
                            ui.selectable_value(&mut choice, 1, "1");
                        });
                    if open_list {
                        egui::Popup::open_id(ui.ctx(), combo.response.id.with("popup"));
                    }
                    let spec = ButtonBoxSpec::new(&[StandardButton::Ok, StandardButton::Cancel]);
                    let r = ButtonBox::new(&spec).show(ui);
                    if r.accepted || r.rejected {
                        answer.set(Some(r.accepted));
                    }
                });
            });
            out.textures_delta.clear();
        };
        let esc = || egui::Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        frame(vec![], false);
        frame(vec![], true);
        frame(vec![], false);
        assert!(egui::Popup::is_any_open(&ctx), "the list is open");
        frame(vec![esc()], false);
        assert_eq!(answer.get(), None, "only the list closed");
        frame(vec![], false);
        assert!(!egui::Popup::is_any_open(&ctx));
        frame(vec![esc()], false);
        assert_eq!(answer.get(), Some(false), "then Esc rejects");
    }
}
