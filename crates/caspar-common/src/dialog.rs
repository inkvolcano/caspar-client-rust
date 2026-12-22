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
use crate::mnemonic::{Fire, Kind, Place};
use crate::qt_chrome::QtScrollArea as _;
use crate::tool_tip::QtToolTip;
use egui::{Context, Id, Key, Modifiers, Sense, Ui, Vec2};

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

/// The spacing Qt's layouts put between widgets (`PM_LayoutHorizontalSpacing`
/// and `PM_LayoutVerticalSpacing` of the client's Fusion style).
pub const QT_LAYOUT_SPACING: f32 = 6.0;

/// The height Qt gives one line of the body font (`QFontMetrics::height`:
/// 17 px for the client's 12 px Open Sans), which a one-line `QLabel` takes.
pub fn qt_line_height(ui: &Ui) -> f32 {
    (egui::TextStyle::Body.resolve(ui.style()).size * 1.3618).ceil()
}

/// How the theme's style sheet sizes a `QPushButton`, so a button row is as
/// wide and high as the C++ client's (item 408). The shell sets it with the
/// theme ([`set_push_button_metrics`]); without it buttons keep egui's size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PushButtonMetrics {
    /// What a button adds to its text's width: padding and border.
    pub extra_width: f32,
    /// What a `QDialogButtonBox` button (a `QMessageBox`'s too) adds on top
    /// of [`Self::extra_width`] past its minimum.
    pub box_text_margin: f32,
    /// The narrowest a button is (`min-width` plus padding and border, or the
    /// style's own minimum).
    pub min_width: f32,
    /// The narrowest a `QMessageBox` button is (`QMessageBox QPushButton`).
    pub box_min_width: f32,
    /// The button's height.
    pub height: f32,
}

fn metrics_id() -> Id {
    Id::unique("caspar-push-button-metrics")
}

/// Sets how push buttons are sized (the theme does, when it is applied).
pub fn set_push_button_metrics(ctx: &Context, metrics: PushButtonMetrics) {
    ctx.data_mut(|d| d.insert_temp(metrics_id(), metrics));
}

/// How push buttons are sized, if the theme said.
pub fn push_button_metrics(ctx: &Context) -> Option<PushButtonMetrics> {
    ctx.data(|d| d.get_temp(metrics_id()))
}

/// Where a push button stands, which changes how Qt sizes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PushKind {
    /// A `QPushButton` in a layout of its own (`.ui` buttons).
    Plain,
    /// A `QDialogButtonBox` button.
    ButtonBox,
    /// A `QMessageBox` button (in its button box, with the box's minimum).
    MessageBox,
}

/// The size a `QPushButton` showing `text` takes under the theme, at least
/// `min`. Without theme metrics, `min`.
pub fn push_button_size(ui: &Ui, text: &str, min: Vec2, kind: PushKind) -> Vec2 {
    let Some(m) = push_button_metrics(ui.ctx()) else {
        return min;
    };
    let font = egui::TextStyle::Button.resolve(ui.style());
    let text_width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE)
        .size()
        .x;
    let floor = if kind == PushKind::MessageBox {
        m.box_min_width.max(m.min_width)
    } else {
        m.min_width
    };
    let margin = if kind == PushKind::Plain {
        0.0
    } else {
        m.box_text_margin
    };
    Vec2::new(
        (text_width + m.extra_width + margin)
            .ceil()
            .max(floor)
            .max(min.x),
        m.height.max(min.y),
    )
}

/// Draws `add` against the right edge of the horizontal row `ui` is in, left
/// to right (a stretch, then the widgets, as a Qt `QHBoxLayout` with
/// `addStretch()` lays them out): Tab meets them in the order they stand.
/// egui's own right-to-left layout would draw them in reverse order, and a
/// row nested in it is right-to-left too, so the group's width from the pass
/// before is kept and the space before it left empty.
pub fn trailing<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let id = ui.scope_id().with("caspar-trailing-width");
    let width: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
    let free = ui.available_width() - width;
    if free > 0.0 {
        ui.add_space(free);
    }
    let r = ui.scope(add);
    let drawn = r.response.rect.width();
    if (drawn - width).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, drawn));
        ui.ctx().request_repaint();
    }
    r.inner
}

/// The width egui gives `egui::Button::new(text).min_size(min)`.
fn button_width(ui: &Ui, text: &str, min: Vec2) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let text_width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE)
        .size()
        .x;
    (text_width + 2.0 * ui.spacing().button_padding.x).max(min.x)
}

/// A push button sized as the theme's `QPushButton` (see
/// [`push_button_size`]).
pub fn push_button<'a>(ui: &Ui, text: &'a str) -> egui::Button<'a> {
    let size = push_button_size(ui, text, Vec2::ZERO, PushKind::Plain);
    egui::Button::new(text).min_size(size)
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
    button_row_with(
        ui,
        buttons,
        slots,
        default,
        enabled,
        min_size,
        PushKind::ButtonBox,
        true,
    )
}

/// [`button_row_sized`]; `kind` says how Qt sizes the buttons,
/// `mnemonics` false leaves the buttons' Alt+letter keys out (another
/// dialog has the keyboard).
#[allow(clippy::too_many_arguments)]
fn button_row_with(
    ui: &mut Ui,
    buttons: &[BoxButton],
    slots: &[Slot],
    default: Option<usize>,
    enabled: &dyn Fn(usize) -> bool,
    min_size: Vec2,
    kind: PushKind,
    mnemonics: bool,
) -> RowResponse {
    let split = slots
        .iter()
        .position(|s| *s == Slot::Stretch)
        .unwrap_or(slots.len());
    let (left, right) = slots.split_at(split);
    let right = right.get(1..).unwrap_or(&[]);
    let sizes: Vec<Vec2> = buttons
        .iter()
        .map(|b| push_button_size(ui, &b.text, min_size, kind))
        .collect();
    let mut out = RowResponse::default();
    let draw = |ui: &mut Ui, slot: &Slot, out: &mut RowResponse| match *slot {
        Slot::Button(i) => {
            let b = &buttons[i];
            // Qt draws the `&` mnemonic underlined (crate::mnemonic).
            let label = crate::mnemonic::text(ui, &b.label, egui::TextStyle::Button, Place::Widget);
            let mut button = egui::Button::new(label).min_size(sizes[i]);
            if default == Some(i) {
                button = button.stroke(ui.visuals().selection.stroke);
            }
            if !b.focusable {
                // Qt::NoFocus: clickable, never a Tab stop.
                button = button.sense(Sense::CLICK);
            }
            let on = enabled(i);
            let mut response = ui.add_enabled(on, button);
            // Shown enabled or not, like Qt.
            response = response.qt_tooltip(&b.tooltip);
            if response.has_focus() {
                out.focused = Some(i);
            }
            if response.clicked() {
                out.clicked = Some(i);
            }
            if on && mnemonics {
                // Alt+letter: pressed, or focused when another button of
                // the window has the same letter (QShortcutMap).
                let kind = Kind::Button {
                    focusable: b.focusable,
                };
                match crate::mnemonic::register(ui, response.id, &b.label, kind) {
                    Some(Fire::Click) => out.clicked = Some(i),
                    Some(Fire::Focus) => response.request_focus(),
                    _ => {}
                }
            }
            out.ids.push((i, response.id));
        }
        Slot::Gap => ui.add_space(MAC_GAP),
        Slot::Stretch => {}
    };
    ui.horizontal(|ui| {
        // Qt's layout spacing between the buttons of a row
        // (`PM_LayoutHorizontalSpacing`, 6 px).
        ui.spacing_mut().item_spacing.x = QT_LAYOUT_SPACING;
        for slot in left {
            draw(ui, slot, &mut out);
        }
        if !right.is_empty() {
            // Right-aligned as a group, but drawn left to right, so Tab
            // meets the buttons in the order they stand, as in Qt (the box
            // sets its focus chain in layout order). An egui row inside a
            // right-to-left layout would draw them in reverse, so the group's
            // width is measured first and the space before it left empty.
            let spacing = ui.spacing().item_spacing.x;
            // A Gap is `add_space`, which egui follows with no item
            // spacing, as QBoxLayout gives none after a spacer: it counts
            // as MAC_GAP alone, the spacing before the next button left out.
            let mut group = 0.0;
            let mut after_button = false;
            for slot in right {
                match *slot {
                    Slot::Button(i) => {
                        if after_button {
                            group += spacing;
                        }
                        group += button_width(ui, &buttons[i].text, sizes[i]);
                        after_button = true;
                    }
                    Slot::Gap => {
                        if after_button {
                            group += spacing;
                        }
                        group += MAC_GAP;
                        after_button = false;
                    }
                    Slot::Stretch => {}
                }
            }
            let free = ui.available_width() - group;
            if free > 0.0 {
                ui.add_space(free);
            }
            for slot in right {
                draw(ui, slot, &mut out);
            }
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
    // A message box is a modal window of its own (`os_window`), which marks
    // itself as `exec()`ed.
    ctx.memory(|m| m.top_modal_layer()).is_some() || exec_open(ctx)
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
    if ui.ctx().viewport_id() != egui::ViewportId::ROOT {
        // A window of its own (`os_window`): it has the keyboard when the
        // OS says so. A click in the main window never reaches this
        // window's input, so presses cannot tell (deep review batch 14).
        active = ui.input(|i| i.focused);
    } else if let Some(pos) = pressed {
        active = rect.contains(pos);
    }
    ui.data_mut(|d| d.insert_temp(key, active));
    if active {
        let pass = root_pass(ui.ctx());
        ui.data_mut(|d| d.insert_temp(modeless_key(), pass));
    }
    active
}

/// The main window's pass number. Inside a dialog's own viewport
/// `cumulative_pass_nr` counts that viewport's passes, so marks made in
/// one window and read in another must use the main window's count.
fn root_pass(ctx: &Context) -> u64 {
    ctx.cumulative_pass_nr_for(egui::ViewportId::ROOT)
}

/// The dialog `id` loses the keyboard to the main window, as
/// `activateWindow()` on the main window takes it from a modeless Qt
/// dialog: [`window_is_active`] is false until the next click inside it, and
/// [`modeless_active`] no longer holds the main window's shortcuts back.
pub fn deactivate_window(ctx: &Context, id: Id) {
    ctx.data_mut(|d| {
        d.insert_temp(id.with("dialog-active"), false);
        d.remove::<u64>(modeless_key());
    });
}

fn modeless_key() -> Id {
    Id::NULL.with("caspar-common-modeless-active")
}

/// A modeless dialog (one the original `show()`s) had the keyboard in this
/// pass or the one before, by [`window_is_active`]. The main window is then
/// not the active window: its window shortcuts stop, its application
/// shortcuts (the panic clear) still run.
pub fn modeless_active(ctx: &Context) -> bool {
    let pass = root_pass(ctx);
    ctx.data(|d| d.get_temp::<u64>(modeless_key()))
        .is_some_and(|marked| marked + 1 >= pass)
}

/// Marks a modeless dialog as having the keyboard this pass, for
/// [`modeless_active`]: used by dialogs in windows of their own.
pub fn mark_modeless_active(ctx: &Context) {
    let pass = root_pass(ctx);
    ctx.data_mut(|d| d.insert_temp(modeless_key(), pass));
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
        // An inactive dialog (`keys(false)`) has no Alt+letter keys either.
        let row = button_row_with(
            ui,
            &self.spec.buttons,
            &slots,
            keys.default,
            &enabled,
            self.min_size,
            PushKind::ButtonBox,
            self.keys,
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
    fixed_row_sized(ui, row, enabled, keys, field_first, Vec2::ZERO)
}

/// [`fixed_row`] with every button at least `min_size`.
pub fn fixed_row_sized(
    ui: &mut Ui,
    row: &FixedRow,
    enabled: &dyn Fn(usize) -> bool,
    keys: bool,
    field_first: bool,
    min_size: Vec2,
) -> FixedResponse {
    let k = row.keys(field_first);
    let drawn = button_row_with(
        ui,
        &row.buttons,
        &row.slots,
        k.default,
        enabled,
        min_size,
        PushKind::Plain,
        keys,
    );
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
        // The buttons' Alt mnemonics answered in button_row.
        None => {}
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
    sounded: bool,
}

impl MessageBox {
    /// A box over `spec`.
    pub fn new(spec: MessageSpec) -> Self {
        MessageBox {
            spec,
            details_shown: false,
            focused_once: false,
            sounded: false,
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
        if !std::mem::replace(&mut self.sounded, true) {
            // `QMessageBox::showEvent`: Qt plays the icon's system sound.
            crate::attention::message_box_shown(ctx, self.spec.icon);
        }
        let settled = self.spec.settle();
        let mut pressed = None;
        // QMessageBox: a window of its own, as big as its text, application
        // modal; the title bar's close is the escape button (none: it stays).
        let window = crate::os_window::OsWindow::new(self.spec.title.as_str())
            .id(id)
            .default_size([360.0, 120.0])
            .resizable(false)
            .fit_content(true)
            .modal(true)
            .keep_on_close(true)
            // `QAccessibleMessageBox` is an `AlertMessage`: screen readers
            // announce the box as an alert (item 428).
            .alert(true)
            .show(ctx, |ui| pressed = self.body(ui, &settled, false));
        if window.close_requested && pressed.is_none() {
            pressed = settled.escape.filter(|e| Some(*e) != settled.details);
        }
        self.answer(&settled, pressed?)
    }

    /// The box drawn into `ui`, the whole inside of a window that is the
    /// box (`main`'s `QMessageBox::exec` before the main window exists: the
    /// window system draws the title). Same keys and answers as
    /// [`MessageBox::show`]; the icon's sound is queued the first time.
    pub fn show_in(&mut self, ui: &mut Ui) -> Option<Answer> {
        if !std::mem::replace(&mut self.sounded, true) {
            crate::attention::message_box_shown(ui.ctx(), self.spec.icon);
        }
        // QAccessibleMessageBox is an AlertMessage, as OsWindow::alert
        // makes every other box.
        crate::attention::alert_window(ui);
        let settled = self.spec.settle();
        let pressed = self.body(ui, &settled, true)?;
        self.answer(&settled, pressed)
    }

    /// The button Esc presses (`QMessageBox::escapeButton`, or the one Qt
    /// picks), as an [`Answer`]: what closing the box's window answers.
    pub fn escape_answer(&self) -> Option<Answer> {
        let settled = self.spec.settle();
        let escape = settled.escape.filter(|e| Some(*e) != settled.details)?;
        self.answer(&settled, escape)
    }

    /// The [`Answer`] for the settled button `i`.
    fn answer(&self, settled: &Settled, i: usize) -> Option<Answer> {
        let b = settled.buttons.get(i)?;
        // The automatically added OK is not in spec.buttons; it is index 0.
        let index = if self.spec.buttons.is_empty() { 0 } else { i };
        Some(Answer {
            index,
            standard: b.standard,
            role: b.role,
        })
    }

    /// Icon, texts, buttons and details; the index of the button pressed.
    /// `fixed_width`: the box's window already has its width (the safe start
    /// question, sized as the C++ box), so the informative text wraps at that
    /// width instead of the main text's.
    fn body(&mut self, ui: &mut Ui, settled: &Settled, fixed_width: bool) -> Option<usize> {
        let mut pressed = None;
        if !fixed_width {
            ui.set_max_width(520.0);
        }
        ui.horizontal_top(|ui| {
            if self.spec.icon != Icon::None {
                draw_icon(ui, self.spec.icon);
                // QMessageBox puts the text 19 px right of its icon.
                ui.add_space(19.0 - ui.spacing().item_spacing.x);
            }
            ui.vertical(|ui| {
                let main = ui.add(egui::Label::new(&self.spec.text).wrap());
                if !self.spec.informative.is_empty() {
                    // QMessageBox sizes itself to the main text; the
                    // informative text wraps at that width, its top
                    // 13 px under the main text's Qt lines.
                    let row = ui.text_style_height(&egui::TextStyle::Body);
                    let lines = (main.rect.height() / row).round().max(1.0);
                    let top = main.rect.top() + lines * qt_line_height(ui) + 13.0;
                    ui.add_space((top - ui.cursor().top()).max(0.0));
                    if !fixed_width {
                        ui.set_max_width(main.rect.width().max(200.0));
                    }
                    ui.add(egui::Label::new(&self.spec.informative).wrap());
                }
            });
        });
        // QMessageBox's grid puts its vertical spacing (6 px) between
        // the text rows and the button box.
        ui.add_space(QT_LAYOUT_SPACING - ui.spacing().item_spacing.y);
        let mut buttons = settled.buttons.clone();
        // The button row is as wide as the text above it, or as its
        // buttons if they need more (QMessageBox's grid), not the
        // widest a box may be.
        let row_width = ui.min_rect().width().max(buttons.len() as f32 * 86.0);
        ui.set_max_width(row_width);
        if let Some(d) = settled.details {
            buttons[d].text = if self.details_shown {
                HIDE_DETAILS
            } else {
                SHOW_DETAILS
            }
            .into();
            buttons[d].label = buttons[d].text.clone();
        }
        let enabled = |_: usize| true;
        let row = button_row_with(
            ui,
            &buttons,
            &settled.slots,
            settled.keys.default,
            &enabled,
            Vec2::ZERO,
            PushKind::MessageBox,
            true,
        );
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
        if hit.is_none() {
            hit = box_mnemonic(ui, &settled.buttons, self.spec.layout);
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
            let text = self.spec.detailed.as_str();
            egui::ScrollArea::vertical()
                .max_height(160.0)
                .show_qt(ui, |ui| {
                    ui.add(
                        crate::text_field::TextField::multiline_read_only(text)
                            .desired_width(f32::INFINITY),
                    );
                });
        }
        pressed
    }
}

/// `QInputDialog` (`getInt`, `getText`, `getItem`): a window of its own
/// titled `title`, modal, as big as its contents and at least Qt's 200 px
/// wide; its width can be dragged wider, its height is fixed, as Qt's: `label`, the field `field` draws (it has the focus, as Qt gives
/// it), and OK / Cancel in the platform's order. Enter presses OK, Esc and
/// the title bar's close cancel. `Some(true)` on OK, `Some(false)` on
/// Cancel, `None` while it waits.
pub fn input_box(
    ctx: &Context,
    id: Id,
    title: &str,
    label: &str,
    mut field: impl FnMut(&mut Ui) -> egui::Response,
) -> Option<bool> {
    let window = crate::os_window::OsWindow::new(title)
        .id(id)
        .default_size(crate::os_window::INPUT_DIALOG_SIZE)
        .fit_content(true)
        .fit_width_free(true)
        .resizable(false)
        .modal(true)
        .show(ctx, |ui| {
            let margins = 2.0 * f32::from(crate::os_window::TOP_LEVEL_MARGIN);
            // QInputDialog's QVBoxLayout: the label a Qt line high, then 6 px,
            // the field, 6 px, the button box.
            let shown = ui.label(label);
            let gap = qt_line_height(ui) - shown.rect.height();
            ui.add_space(gap.max(0.0) + QT_LAYOUT_SPACING - ui.spacing().item_spacing.y);
            // As wide as the label, at least Qt's 200 px: the field and the
            // buttons take that width, not the widest a box may be.
            let width = ui.min_rect().width().max(INPUT_BOX_MIN_WIDTH - margins);
            ui.set_max_width(width);
            ui.set_min_width(width);
            // `QInputDialog::setVisible` focuses the field and selects its
            // text. The focus is asked for before the field is drawn (by the
            // id it had last frame), so egui sees it gained and selects the
            // text, and typing replaces the number. Asked again whenever
            // nothing in the box has the focus, as a click on the box's empty
            // area leaves it in the field in Qt.
            let field_key = id.with("input-box-field");
            if let Some(field_id) = ui.data(|d| d.get_temp::<Id>(field_key)) {
                if ui.memory(|m| m.focused().is_none()) {
                    ui.memory_mut(|m| m.request_focus(field_id));
                }
            }
            let response = field(ui);
            ui.data_mut(|d| d.insert_temp(field_key, response.id));
            ui.add_space(QT_LAYOUT_SPACING - ui.spacing().item_spacing.y);
            let spec = ButtonBoxSpec::new(&[StandardButton::Ok, StandardButton::Cancel]);
            let r = ButtonBox::new(&spec).field_first(true).show(ui);
            if r.accepted {
                Some(true)
            } else if r.rejected {
                Some(false)
            } else {
                None
            }
        });
    let answer = match window.inner {
        None if window.close_requested => Some(false),
        answer => answer,
    };
    if answer.is_some() {
        ctx.data_mut(|d| d.remove::<bool>(id.with("input-box-focused")));
    }
    answer
}

/// The narrowest Qt lays out a `QInputDialog` (its field's 200 px).
pub const INPUT_BOX_MIN_WIDTH: f32 = 200.0;

/// `QMessageBox::keyPressEvent`: a letter key, with no Alt, Ctrl or Meta,
/// presses the button whose `&` mnemonic it is, and Alt with the letter
/// does too (the button's own shortcut). The standard buttons carry the
/// platform theme's mnemonics (`&Yes`, `&No`): with them the unsaved-changes
/// boxes, whose buttons take no focus and have no default, answer Y and N
/// (found by the keyboard-only show, work item 358: Quit's box could only
/// be answered with the mouse in Rust). None on macOS, as in Qt there.
fn box_mnemonic(
    ui: &Ui,
    buttons: &[crate::button_box::BoxButton],
    layout: crate::button_box::ButtonLayout,
) -> Option<usize> {
    // macOS: Qt makes no mnemonic shortcuts, so letters press nothing.
    if !crate::mnemonic::os(ui.ctx()).mnemonics_on() {
        return None;
    }
    for (index, button) in buttons.iter().enumerate() {
        let Some(letter) = button
            .standard
            .and_then(|s| crate::button_box::mnemonic_of(s.text_with_mnemonic(layout)))
        else {
            continue;
        };
        let Some(key) = Key::from_name(&letter.to_string()) else {
            continue;
        };
        let pressed = ui.input_mut(|i| take_key_and_text(i, key));
        if pressed {
            return Some(index);
        }
    }
    None
}

/// Takes a press of `key` with no modifier, Shift or Alt, and the text egui
/// sends right after it for the same press: the box has the keyboard in Qt,
/// so the letter is not typed into a field that kept egui's focus under it.
fn take_key_and_text(input: &mut egui::InputState, key: Key) -> bool {
    let at = input.events.iter().position(|e| {
        matches!(e, egui::Event::Key { key: k, pressed: true, modifiers, .. }
            if *k == key
                && [Modifiers::NONE, Modifiers::SHIFT, Modifiers::ALT]
                    .iter()
                    .any(|m| modifiers.matches_exact(*m)))
    });
    let Some(at) = at else {
        return false;
    };
    input.events.remove(at);
    if matches!(input.events.get(at), Some(egui::Event::Text(_))) {
        input.events.remove(at);
    }
    true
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

/// Draws a message box icon: the client's own picture for the
/// `setIconPixmap` icons, otherwise Qt's own 32 px standard pictures
/// (`QStyle::SP_MessageBox*` of the Fusion style the client runs, taken
/// from Qt 6.4's `qt-project.org/styles/commonstyle` resources).
pub fn draw_icon(ui: &mut Ui, icon: Icon) {
    let picture = match icon {
        Icon::Attention => Some("Attention.png"),
        Icon::InformationPicture => Some("Information.png"),
        _ => None,
    };
    if let Some(name) = picture {
        // Both pictures are 32x32, the size of the standard icons' cell.
        if let Some(image) = crate::images::image(ui.ctx(), name) {
            ui.add(image);
        }
        return;
    }
    let (name, rgba): (&str, &[u8]) = match icon {
        Icon::None | Icon::Attention | Icon::InformationPicture => return,
        Icon::Information => (
            "information",
            include_bytes!("../assets/message-box/information-32.rgba"),
        ),
        Icon::Question => (
            "question",
            include_bytes!("../assets/message-box/question-32.rgba"),
        ),
        Icon::Warning => (
            "warning",
            include_bytes!("../assets/message-box/warning-32.rgba"),
        ),
        Icon::Critical => (
            "critical",
            include_bytes!("../assets/message-box/critical-32.rgba"),
        ),
    };
    let key = Id::NULL.with(("caspar-message-box-icon", name));
    let texture = match ui.data(|d| d.get_temp::<egui::TextureHandle>(key)) {
        Some(texture) => texture,
        None => {
            let image = egui::ColorImage::from_rgba_unmultiplied([32, 32], rgba);
            // Qt scales its 32 px picture up at high DPI: so does this.
            let texture = ui.ctx().load_texture(
                format!("message-box-{name}"),
                image,
                egui::TextureOptions::LINEAR,
            );
            ui.data_mut(|d| d.insert_temp(key, texture.clone()));
            texture
        }
    };
    ui.add(egui::Image::new((texture.id(), Vec2::splat(32.0))));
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
    let pass = root_pass(ctx);
    ctx.data_mut(|d| d.insert_temp(exec_key(), pass));
}

/// Forgets [`mark_exec`]: a dialog that panicked while being drawn no
/// longer holds the window's shortcuts (`caspar_ui::native_dialogs::sync`).
pub fn clear_exec(ctx: &Context) {
    ctx.data_mut(|d| d.remove::<u64>(exec_key()));
}

/// A dialog called [`mark_exec`] in this pass or the one before: true while
/// the keys of a pass are read, before the dialog is drawn again.
pub fn exec_open(ctx: &Context) -> bool {
    let pass = root_pass(ctx);
    ctx.data(|d| d.get_temp::<u64>(exec_key()))
        .is_some_and(|marked| marked + 1 >= pass)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::button_box::{MessageSpec, StandardButton};

    /// QInputDialog's chain (dialog_behaviour.golden, input-*): the field,
    /// then OK and Cancel.
    #[test]
    fn input_box_tab_order_is_qts() {
        let ctx = Context::default();
        let mut text = String::from("Layout");
        let chain = crate::focus::tab_chain(
            &ctx,
            |ui| {
                input_box(
                    ui.ctx(),
                    Id::NULL.with("tab-input"),
                    "Save Layout",
                    "Name this layout:",
                    |ui| ui.text_edit_singleline(&mut text),
                );
            },
            10,
        );
        assert_eq!(chain.len(), 3, "{chain:?}");
        // The buttons in the order they stand in (macOS: Cancel first).
        let buttons = if cfg!(target_os = "macos") {
            ["Cancel", "OK"]
        } else {
            ["OK", "Cancel"]
        };
        assert_eq!(&chain[1..], buttons);
    }

    /// The letter's text goes with its key: a field that kept egui's focus
    /// under the box does not get it.
    #[test]
    fn a_mnemonic_takes_its_text_too() {
        let key = |key, modifiers| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        };
        let mut input = egui::InputState::default();
        input.events = vec![
            key(Key::Y, Modifiers::CTRL),
            key(Key::N, Modifiers::NONE),
            egui::Event::Text("n".into()),
            egui::Event::Text("x".into()),
        ];
        assert!(take_key_and_text(&mut input, Key::N));
        assert_eq!(
            input.events,
            vec![key(Key::Y, Modifiers::CTRL), egui::Event::Text("x".into())]
        );
        assert!(!take_key_and_text(&mut input, Key::Y), "Ctrl+Y is not it");
    }

    #[test]
    fn a_letter_presses_the_button_of_its_mnemonic() {
        // QMessageBox::keyPressEvent: Y and N (and Alt+Y) answer a box with
        // Yes and No, whose buttons take no focus and have no default, as
        // the unsaved-changes boxes have (work item 358).
        let answer_with = |key: Key, modifiers: Modifiers| {
            let ctx = Context::default();
            // Mnemonics are off on macOS; the rule is checked as on Linux.
            crate::mnemonic::set_os(&ctx, crate::mnemonic::Os::Linux);
            let id = Id::NULL.with("mnemonic-box");
            let mut answer = None;
            for events in [
                vec![],
                vec![],
                vec![egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
            ] {
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |ui| {
                    if let Some(a) = message_box(ui.ctx(), id, || {
                        let mut spec = MessageSpec::question(
                            "Quit Application",
                            "Save it?",
                            &[
                                StandardButton::Yes,
                                StandardButton::No,
                                StandardButton::Cancel,
                            ],
                            None,
                        );
                        for b in &mut spec.buttons {
                            b.focusable = false;
                        }
                        spec
                    }) {
                        answer = Some(a);
                    }
                });
                out.textures_delta.clear();
            }
            answer.and_then(|a| a.standard)
        };
        assert_eq!(
            answer_with(Key::Y, Modifiers::NONE),
            Some(StandardButton::Yes)
        );
        assert_eq!(
            answer_with(Key::N, Modifiers::NONE),
            Some(StandardButton::No)
        );
        assert_eq!(
            answer_with(Key::Y, Modifiers::ALT),
            Some(StandardButton::Yes)
        );
        assert_eq!(
            answer_with(Key::Y, Modifiers::CTRL),
            None,
            "Ctrl+Y is not the mnemonic"
        );
        assert_eq!(
            answer_with(Key::C, Modifiers::NONE),
            None,
            "Cancel has no mnemonic"
        );
    }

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

    /// [`input_box`]: digits typed once it is up replace the number, and
    /// Enter accepts them (`QInputDialog::getInt`).
    #[test]
    fn the_input_box_takes_typed_digits() {
        let ctx = Context::default();
        let mut value = 5;
        let mut answer = None;
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                if let Some(a) = input_box(ui.ctx(), Id::unique("int-input-box"), "T", "L", |ui| {
                    ui.add(egui::DragValue::new(&mut value).range(1..=999))
                }) {
                    answer = Some(a);
                }
            });
            out.textures_delta.clear();
        };
        let enter = |pressed| egui::Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        for _ in 0..3 {
            frame(vec![]);
        }
        frame(vec![egui::Event::Text("45".into())]);
        frame(vec![enter(true), enter(false)]);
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

    #[test]
    fn a_message_box_plays_its_sound_once_when_it_appears() {
        use crate::attention::{take_sounds, SystemSound};
        let ctx = Context::default();
        ctx.enable_accesskit();
        let frame = |name: &str, spec: fn() -> MessageSpec| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                message_box(ui.ctx(), Id::NULL.with(name), spec);
            });
            out.textures_delta.clear();
        };
        let warning = || MessageSpec::warning("Not Started", "The scanner did not start.");
        frame("warn-box", warning);
        frame("warn-box", warning);
        frame("warn-box", warning);
        assert_eq!(take_sounds(&ctx), [SystemSound::Exclamation]);
        let question =
            || MessageSpec::question("Close", "Save changes?", &[StandardButton::Yes], None);
        frame("question-box", question);
        assert!(take_sounds(&ctx).is_empty(), "a question box is silent");
    }

    #[test]
    fn a_message_box_is_an_alert_to_screen_readers() {
        let ctx = Context::default();
        ctx.enable_accesskit();
        let id = Id::NULL.with("alert-box");
        let roles = || {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                message_box(ui.ctx(), id, || MessageSpec::information("Saved", "Done."));
            });
            out.textures_delta.clear();
            let update = out
                .platform_output
                .accesskit_update
                .expect("accesskit is on");
            update
                .nodes
                .iter()
                .map(|(_, n)| n.role())
                .collect::<Vec<_>>()
        };
        // The first pass lays the box out unseen.
        roles();
        let roles = roles();
        assert!(
            roles.contains(&egui::accesskit::Role::AlertDialog),
            "{roles:?}"
        );
        assert!(!roles.contains(&egui::accesskit::Role::Dialog), "{roles:?}");
    }
}
