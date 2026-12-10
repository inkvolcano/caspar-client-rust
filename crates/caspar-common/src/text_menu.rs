//! The standard context menu of a text field, as Qt 6.4 builds it
//! (`QLineEdit::createStandardContextMenu`, `QWidgetTextControl::
//! createStandardContextMenu` for multi-line fields, and
//! `QAbstractSpinBox::contextMenuEvent`), for every egui text field of the
//! window: a right click opens it at the pointer, the context menu key at
//! the text cursor (work item 423).
//!
//! egui keeps a field's text with its owner, so the menu does not edit the
//! text itself: the entry chosen goes to the field as the key or clipboard
//! event that does the same in egui (Ctrl+Z, Ctrl+Shift+Z, Cut, Copy,
//! Paste, Delete, Ctrl+A) in the next frame, with the field focused again.
//! What the menu knows of the text it takes from egui: the cursor and undo
//! history from the field's `TextEditState`, the text from the accessibility
//! events egui sends when a field gains the focus or changes, editable and
//! password from the field's IME output.

use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{Context, Event, Id, Key, Modifiers, Pos2, Ui};

use crate::context_key::{self, Bound, Platform};

/// One entry of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// `&Undo`.
    Undo,
    /// `&Redo`.
    Redo,
    /// `Cu&t`.
    Cut,
    /// `&Copy`.
    Copy,
    /// `&Paste`.
    Paste,
    /// `Delete`.
    Delete,
    /// `Select All` (`&Select All` in a spin box).
    SelectAll,
    /// A spin box's `&Step up`.
    StepUp,
    /// A spin box's `Step &down`.
    StepDown,
}

/// A line of the menu: an entry, or a separator (`act` None).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// What the entry does; None for a separator.
    pub act: Option<Act>,
    /// The text with Qt's `&` before the mnemonic letter.
    pub text: &'static str,
    /// The key shown in the shortcut column, if any.
    pub shortcut: Option<&'static str>,
    /// Whether it can be chosen.
    pub enabled: bool,
}

impl Entry {
    fn separator() -> Self {
        Self {
            act: None,
            text: "",
            shortcut: None,
            enabled: false,
        }
    }
}

/// What the menu is built from: the field as it was when it opened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Field {
    /// The text cannot be edited (`setReadOnly(true)`).
    pub read_only: bool,
    /// A multi-line field (`QTextEdit`/`QPlainTextEdit`).
    pub multi_line: bool,
    /// A password field (`echoMode() != Normal`): no Cut or Copy.
    pub password: bool,
    /// Some text is selected.
    pub has_selection: bool,
    /// The text is empty.
    pub empty: bool,
    /// All the text is selected.
    pub all_selected: bool,
    /// Undo can undo something.
    pub undo: bool,
    /// Redo can redo something.
    pub redo: bool,
    /// The clipboard has text.
    pub clipboard_has_text: bool,
    /// A spin box, with whether it can step up and down.
    pub spin: Option<(bool, bool)>,
}

/// The keys `QKeySequence(QKeySequence::StandardKey).toString(NativeText)`
/// gives on `platform` (measured with Qt 6.4 on X11 and offscreen; Windows
/// uses the Windows key scheme). None on macOS, which shows no keys in
/// context menus (`ShowShortcutsInContextMenus` is false in the Cocoa theme).
fn key_text(act: Act, platform: Platform) -> Option<&'static str> {
    if platform == Platform::MacOs {
        return None;
    }
    Some(match act {
        Act::Undo => "Ctrl+Z",
        Act::Redo if platform == Platform::Windows => "Ctrl+Y",
        Act::Redo => "Ctrl+Shift+Z",
        Act::Cut => "Ctrl+X",
        Act::Copy => "Ctrl+C",
        Act::Paste => "Ctrl+V",
        Act::SelectAll => "Ctrl+A",
        Act::Delete | Act::StepUp | Act::StepDown => return None,
    })
}

/// The menu Qt builds for `field`, entry by entry. `bound` leaves out the
/// key of an entry whose key a window shortcut uses (`ACCEL_KEY`).
pub fn entries(field: &Field, platform: Platform, bound: &Bound) -> Vec<Entry> {
    let accel = |act: Act, taken: bool| if taken { None } else { key_text(act, platform) };
    let entry =
        |act: Act, text: &'static str, shortcut: Option<&'static str>, enabled: bool| Entry {
            act: Some(act),
            text,
            shortcut,
            enabled,
        };
    let editable = !field.read_only;
    let mut menu = Vec::new();
    if editable {
        menu.push(entry(
            Act::Undo,
            "&Undo",
            accel(Act::Undo, bound.undo),
            field.undo,
        ));
        menu.push(entry(
            Act::Redo,
            "&Redo",
            accel(Act::Redo, bound.redo),
            field.redo,
        ));
        menu.push(Entry::separator());
        menu.push(entry(
            Act::Cut,
            "Cu&t",
            accel(Act::Cut, bound.cut),
            field.has_selection && !field.password,
        ));
    }
    let copy = field.has_selection && !field.password;
    menu.push(entry(
        Act::Copy,
        "&Copy",
        accel(Act::Copy, bound.copy),
        copy,
    ));
    if editable {
        menu.push(entry(
            Act::Paste,
            "&Paste",
            accel(Act::Paste, bound.paste),
            field.clipboard_has_text,
        ));
        menu.push(entry(
            Act::Delete,
            "Delete",
            None,
            field.has_selection && !field.empty,
        ));
    }
    menu.push(Entry::separator());
    let select_all = if field.multi_line {
        !field.empty
    } else {
        !field.empty && !field.all_selected
    };
    if let Some((up, down)) = field.spin {
        // `QAbstractSpinBox` puts its own `&Select All` (an action with
        // the Select All key) where the line edit's was, and adds the steps.
        menu.push(entry(
            Act::SelectAll,
            "&Select All",
            key_text(Act::SelectAll, platform),
            // A new action `contextMenuEvent` never disables.
            true,
        ));
        menu.push(Entry::separator());
        menu.push(entry(Act::StepUp, "&Step up", None, up));
        menu.push(entry(Act::StepDown, "Step &down", None, down));
    } else {
        menu.push(entry(
            Act::SelectAll,
            "Select All",
            accel(Act::SelectAll, bound.select_all),
            select_all,
        ));
    }
    menu
}

/// The letter after `&` in `text` (`QKeySequence::mnemonic`), upper case.
/// None on macOS, where Qt has no mnemonics.
pub fn mnemonic(text: &str, platform: Platform) -> Option<char> {
    if platform == Platform::MacOs {
        return None;
    }
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '&' {
            match chars.next() {
                Some('&') => continue,
                Some(m) => return m.to_uppercase().next(),
                None => return None,
            }
        }
    }
    None
}

/// The entry a typed letter picks (`QMenu::keyPressEvent`): with exactly one
/// entry whose mnemonic is `c` it is run; with several, the next one after
/// `current` is highlighted (returned with false), and nothing runs.
pub fn by_letter(
    entries: &[Entry],
    c: char,
    current: Option<usize>,
    platform: Platform,
) -> Option<(usize, bool)> {
    let texts: Vec<Option<&str>> = entries.iter().map(|e| e.act.map(|_| e.text)).collect();
    pick_letter(&texts, c, current, platform)
}

/// [`by_letter`] over entry texts (None for a separator).
pub fn pick_letter(
    texts: &[Option<&str>],
    c: char,
    current: Option<usize>,
    platform: Platform,
) -> Option<(usize, bool)> {
    let c = c.to_uppercase().next()?;
    let matching: Vec<usize> = texts
        .iter()
        .enumerate()
        .filter(|(_, t)| t.is_some_and(|t| mnemonic(t, platform) == Some(c)))
        .map(|(i, _)| i)
        .collect();
    match matching.len() {
        0 => None,
        1 => Some((matching[0], true)),
        _ => {
            let next = current
                .and_then(|cur| matching.iter().copied().find(|&i| i > cur))
                .filter(|_| current.is_some_and(|cur| matching.contains(&cur)))
                .unwrap_or(matching[0]);
            Some((next, false))
        }
    }
}

/// The events that do `act` in an egui text field.
pub fn events_for(act: Act, platform: Platform, clipboard: &dyn Fn() -> String) -> Vec<Event> {
    let mac = platform == Platform::MacOs;
    let command = Modifiers {
        ctrl: !mac,
        mac_cmd: mac,
        command: true,
        ..Modifiers::NONE
    };
    let key = |key: Key, modifiers: Modifiers| {
        vec![
            Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            },
            Event::Key {
                key,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers,
            },
        ]
    };
    match act {
        Act::Undo => key(Key::Z, command),
        Act::Redo => key(Key::Z, command | Modifiers::SHIFT),
        Act::Cut => vec![Event::Cut],
        Act::Copy => vec![Event::Copy],
        Act::Paste => vec![Event::Paste(clipboard())],
        Act::Delete => key(Key::Delete, Modifiers::NONE),
        Act::SelectAll => key(Key::A, command),
        Act::StepUp | Act::StepDown => Vec::new(),
    }
}

/// Makes the `DragValue` just added a spin box for its context menu
/// (`QAbstractSpinBox::contextMenuEvent`): the menu gets Step up and Step
/// down, enabled as `stepEnabled` says, and one chosen steps `value` by
/// `step` within `range` as `stepBy` does, marking the response changed.
/// Call it right after `ui.add(DragValue::new(&mut value)..)`. A double
/// spin box rounds the result to its decimals itself.
pub fn stepped<N: egui::emath::Numeric>(
    mut response: egui::Response,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
    step: f64,
) -> egui::Response {
    let (min, max) = (range.start().to_f64(), range.end().to_f64());
    let now = value.to_f64();
    if let Some(up) = spin(&response.ctx, response.id, now < max, now > min) {
        let next = if up { now + step } else { now - step };
        let next = next.clamp(min, max);
        *value = N::from_f64(if N::INTEGRAL { next.round() } else { next });
        response.mark_changed();
    }
    response
}

/// A spin box says so each frame, so that its field's menu has the steps:
/// `up`/`down` whether it can step that way now. Returns the step the menu
/// chose for it (true = up), to be done in this frame.
pub fn spin(ctx: &Context, field: Id, up: bool, down: bool) -> Option<bool> {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        d.insert_temp(spin_id(field), (up, down, pass));
        d.remove_temp::<bool>(step_id(field))
    })
}

fn spin_id(field: Id) -> Id {
    field.with("caspar-text-menu-spin")
}

fn step_id(field: Id) -> Id {
    field.with("caspar-text-menu-step")
}

fn spin_of(ctx: &Context, field: Id) -> Option<(bool, bool)> {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<(bool, bool, u64)>(spin_id(field)))
        .filter(|&(_, _, at)| at + 1 >= pass)
        .map(|(up, down, _)| (up, down))
}

/// The menu while it is up.
struct Open {
    field: Id,
    at: Pos2,
    entries: Vec<Entry>,
    /// Frames shown: the first is egui's sizing pass.
    shown: u32,
    /// The field's selection: egui drops it from a field without the
    /// focus, Qt keeps it while the menu is up, and the entry acts on it.
    range: Option<CCursorRange>,
    /// egui undo steps to the nearest state with other text (Undo, Redo).
    steps: (usize, usize),
}

/// A menu to open once the field has the focus (a right click focuses the
/// field first, as the press does in Qt).
struct Pending {
    field: Id,
    at: Option<Pos2>,
    frames: u8,
}

/// The text field menu of [`crate::context_key::ContextMenus`].
pub struct TextMenu {
    clipboard: Box<dyn Fn() -> String + Send + Sync>,
    /// The focused field's text, as egui last reported it.
    text: Option<(Id, String)>,
    /// A right press over a field: the field and its selection before the
    /// press, which egui moves and Qt does not (`QLineEdit::mousePressEvent`
    /// returns at once for the right button).
    kept: Option<(Id, Option<CCursorRange>)>,
    pending: Option<Pending>,
    open: Option<Open>,
    /// What the chosen entry gives the field in the next frame.
    replay: Option<(Id, Vec<Event>)>,
    /// The field gets the focus (and its selection) back in the next frame.
    focus_back: Option<(Id, Option<CCursorRange>)>,
}

impl TextMenu {
    pub(crate) fn new(clipboard: Box<dyn Fn() -> String + Send + Sync>) -> Self {
        Self {
            clipboard,
            text: None,
            kept: None,
            pending: None,
            open: None,
            replay: None,
            focus_back: None,
        }
    }

    pub(crate) fn input_hook(&mut self, ctx: &Context, input: &mut egui::RawInput) {
        if let Some((field, events)) = self.replay.take() {
            if ctx.memory(|m| m.has_focus(field)) || ctx.memory(|m| m.focused().is_none()) {
                let pass = ctx.cumulative_pass_nr();
                ctx.data_mut(|d| d.insert_temp(replayed_id(), (pass, events.clone())));
                input.events.extend(events);
            }
        }
        // The field under the pointer at a right press keeps its selection.
        let right_press = input.events.iter().any(|e| {
            matches!(
                e,
                Event::PointerButton {
                    button: egui::PointerButton::Secondary,
                    pressed: true,
                    ..
                }
            )
        });
        if right_press {
            let hit = ctx.viewport(|v| v.hits.click.map(|w| w.id));
            if let Some(id) = hit.filter(|&id| TextEditState::load(ctx, id).is_some()) {
                let range = TextEditState::load(ctx, id).and_then(|s| s.cursor.char_range());
                self.kept = Some((id, range));
            }
        }
    }

    pub(crate) fn end_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let focused = ctx.memory(|m| m.focused());
        self.track_text(&ctx, focused);
        self.keep_selection(&ctx);
        if let Some((field, range)) = self.focus_back.take() {
            // egui collapsed the selection of the field while it had no
            // focus; Qt keeps it (a popup focus-out does not deselect).
            set_range(&ctx, field, range);
            if ctx.memory(|m| m.focused().is_none_or(|f| f != field)) {
                ctx.memory_mut(|m| m.request_focus(field));
            }
        }

        // What opens a menu this frame.
        if self.open.is_none() {
            if let Some(field) = focused.filter(|&id| is_field(&ctx, id)) {
                if context_key::pressed(&ctx)
                    && ctx.read_response(field).is_some_and(|r| r.enabled())
                {
                    self.pending = Some(Pending {
                        field,
                        at: None,
                        frames: 0,
                    });
                }
            }
            let right_click =
                ctx.input(|i| i.pointer.button_clicked(egui::PointerButton::Secondary));
            if right_click {
                let hit = ctx.viewport(|v| v.hits.click.map(|w| w.id));
                if let Some(field) = hit.filter(|&id| is_field(&ctx, id)) {
                    let at = ctx.input(|i| i.pointer.interact_pos());
                    ctx.memory_mut(|m| m.request_focus(field));
                    self.pending = Some(Pending {
                        field,
                        at,
                        frames: 0,
                    });
                }
            }
        }
        if let Some(mut pending) = self.pending.take() {
            if focused == Some(pending.field) {
                self.open_menu(&ctx, pending.field, pending.at);
            } else if pending.frames < 2 {
                pending.frames += 1;
                self.pending = Some(pending);
            }
        }
        self.draw(ui);
    }

    /// egui says what a field holds when it gains the focus and when it
    /// changes; kept for the focused field.
    fn track_text(&mut self, ctx: &Context, focused: Option<Id>) {
        let Some(focused) = focused else { return };
        let text = ctx.output(|o| {
            o.events.iter().rev().find_map(|e| {
                use egui::output::OutputEvent;
                let info = match e {
                    OutputEvent::FocusGained(info)
                    | OutputEvent::ValueChanged(info)
                    | OutputEvent::TextSelectionChanged(info) => info,
                    _ => return None,
                };
                (info.role == egui::accesskit::Role::TextInput)
                    .then(|| info.current_text_value.clone())
                    .flatten()
            })
        });
        if let Some(text) = text {
            if is_field(ctx, focused) {
                self.text = Some((focused, text));
            }
        }
    }

    fn keep_selection(&mut self, ctx: &Context) {
        let Some((id, range)) = self.kept else { return };
        set_range(ctx, id, range);
        if !ctx.input(|i| i.pointer.button_down(egui::PointerButton::Secondary)) {
            self.kept = None;
        }
    }

    fn open_menu(&mut self, ctx: &Context, field: Id, at: Option<Pos2>) {
        let Some(response) = ctx.read_response(field) else {
            return;
        };
        let state = TextEditState::load(ctx, field).unwrap_or_default();
        let ime = ctx.output(|o| o.ime);
        // egui says where the cursor is (and that the text can be edited)
        // only for an editable field it draws a cursor in.
        let read_only = ime.is_none();
        let password = ime.is_some_and(|i| i.purpose == egui::IMEPurpose::Password);
        let text = self
            .text
            .as_ref()
            .filter(|(id, _)| *id == field)
            .map(|(_, t)| t.clone());
        let range = state.cursor.char_range();
        let chars = text.as_ref().map(|t| t.chars().count());
        let selected = range
            .map(|r| r.as_sorted_char_range())
            .filter(|r| r.start != r.end);
        let all_selected = match (selected.as_ref(), chars) {
            (Some(r), Some(n)) => r.start.0 == 0 && r.end.0 >= n,
            _ => false,
        };
        let (undo, redo) = match &text {
            Some(text) => {
                let current = (
                    range.unwrap_or_else(|| CCursorRange::one(CCursor::new(0))),
                    text.clone(),
                );
                let undoer = state.undoer();
                (
                    text_steps(&undoer, &current, false),
                    text_steps(&undoer, &current, true),
                )
            }
            None => (None, None),
        };
        let steps = (undo.unwrap_or(0), redo.unwrap_or(0));
        let (undo, redo) = (undo.is_some(), redo.is_some());
        let row = ctx.global_style().text_styles[&egui::TextStyle::Body].size;
        let field_state = Field {
            read_only,
            multi_line: response.rect.height() > row * 2.6,
            password,
            has_selection: selected.is_some(),
            empty: chars.is_some_and(|n| n == 0),
            all_selected,
            undo,
            redo,
            clipboard_has_text: !read_only && !(self.clipboard)().is_empty(),
            spin: spin_of(ctx, field),
        };
        let platform = context_key::platform(ctx);
        let entries = entries(&field_state, platform, &context_key::bound(ctx));
        // A key opens the menu at the text cursor (`ImCursorRectangle`); a
        // spin box opens it half its width right of that, half its height
        // down from its top (`QAbstractSpinBox::contextMenuEvent`).
        let at = at.unwrap_or_else(|| {
            let cursor = ime
                .map(|i| i.cursor_rect.center())
                .unwrap_or(response.rect.center());
            let point = egui::pos2(cursor.x.floor(), cursor.y.floor());
            if field_state.spin.is_some() {
                egui::pos2(
                    (point.x + response.rect.width() / 2.0).floor(),
                    (response.rect.top() + response.rect.height() / 2.0).floor(),
                )
            } else {
                point
            }
        });
        ctx.memory_mut(|m| m.surrender_focus(field));
        egui::Popup::open_id(ctx, menu_id(field));
        self.open = Some(Open {
            field,
            at,
            entries,
            shown: 0,
            range,
            steps,
        });
    }

    fn draw(&mut self, ui: &mut Ui) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        let ctx = ui.ctx().clone();
        let id = menu_id(open.field);
        let platform = context_key::platform(&ctx);
        let mut chosen: Option<Act> = None;
        let entries = open.entries.clone();
        let letters = if open.shown > 0 {
            typed_letters(&ctx)
        } else {
            Vec::new()
        };
        let lines: Vec<Option<MenuLine<'_>>> = entries
            .iter()
            .map(|e| {
                e.act.map(|_| MenuLine {
                    text: e.text,
                    shortcut: e.shortcut,
                    enabled: e.enabled,
                })
            })
            .collect();
        context_key::mark_open(&ctx);
        let shown = context_key::popup(&ctx, id, open.at, ui.layer_id())
            .show(|ui| draw_lines(ui, &lines, &letters, platform));
        if let Some(index) = shown.as_ref().and_then(|s| s.inner) {
            chosen = entries[index].act;
            egui::Popup::close_id(&ctx, id);
        }
        open.shown += 1;
        set_range(&ctx, open.field, open.range);
        let still_open = shown.is_some() && egui::Popup::is_id_open(&ctx, id);
        if still_open && chosen.is_none() {
            return;
        }
        let field = open.field;
        let steps = open.steps;
        let range = open.range;
        self.open = None;
        egui::Popup::close_id(&ctx, id);
        match chosen {
            Some(act @ (Act::StepUp | Act::StepDown)) => {
                ctx.data_mut(|d| d.insert_temp(step_id(field), act == Act::StepUp));
                ctx.memory_mut(|m| m.request_focus(field));
            }
            Some(act) => {
                let mut events = events_for(act, platform, &*self.clipboard);
                // One egui undo step may only move the cursor; Qt's Undo
                // and Redo always change the text.
                let times = match act {
                    Act::Undo => steps.0,
                    Act::Redo => steps.1,
                    _ => 1,
                };
                events = std::iter::repeat_n(events, times.max(1))
                    .flatten()
                    .collect();
                self.replay = Some((field, events));
                ctx.memory_mut(|m| m.request_focus(field));
            }
            None => {
                // At once when nothing else took the keyboard (Esc, a click
                // outside), as Qt's `closePopup` does; the selection again
                // in the next frame.
                if ctx.memory(|m| m.focused().is_none()) {
                    ctx.memory_mut(|m| m.request_focus(field));
                }
                set_range(&ctx, field, range);
                self.focus_back = Some((field, range));
            }
        }
        ctx.request_repaint();
    }
}

/// The events the menu put into this pass's input for its chosen entry. They
/// stand for a call on the field (`QLineEdit::undo()` and so on), not for
/// keys the user pressed, so the window's key handling skips them.
pub fn replayed(ctx: &Context) -> Vec<Event> {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<(u64, Vec<Event>)>(replayed_id()))
        .filter(|(at, _)| *at == pass)
        .map(|(_, events)| events)
        .unwrap_or_default()
}

fn replayed_id() -> Id {
    Id::NULL.with("caspar-text-menu-replayed")
}

/// How many egui undo (or redo) steps reach a state whose text differs from
/// `current`'s: egui records cursor moves as steps too, Qt only edits.
fn text_steps(
    undoer: &egui::util::undoer::Undoer<(CCursorRange, String)>,
    current: &(CCursorRange, String),
    redo: bool,
) -> Option<usize> {
    let mut undoer = undoer.clone();
    let mut at = current.clone();
    for step in 1..=undoer_limit() {
        let next = if redo {
            undoer.redo(&at)
        } else {
            undoer.undo(&at)
        }?
        .clone();
        if next.1 != current.1 {
            return Some(step);
        }
        at = next;
    }
    None
}

fn undoer_limit() -> usize {
    egui::util::undoer::Settings::default().max_undos
}

fn menu_id(field: Id) -> Id {
    field.with("caspar-text-menu")
}

/// Puts `range` back as `field`'s selection.
fn set_range(ctx: &Context, field: Id, range: Option<CCursorRange>) {
    if let Some(mut state) = TextEditState::load(ctx, field) {
        if state.cursor.char_range() != range {
            state.cursor.set_char_range(range);
            state.store(ctx, field);
        }
    }
}

/// Whether `id` is an egui text field.
/// An egui text field this menu serves: a spin box being typed in, or a
/// plain `TextEdit`. [`crate::text_field::TextField`] has Qt's menu itself.
fn is_field(ctx: &Context, id: Id) -> bool {
    TextEditState::load(ctx, id).is_some() && !crate::text_field::is_text_field(ctx, id)
}

/// One entry of a menu drawn with [`draw_lines`] (None is a separator).
#[derive(Clone, Copy, Debug)]
pub struct MenuLine<'a> {
    /// The text with Qt's `&` before the mnemonic letter.
    pub text: &'a str,
    /// The key shown in the shortcut column.
    pub shortcut: Option<&'a str>,
    /// Whether it can be chosen.
    pub enabled: bool,
}

/// Draws a QMenu's entries (mnemonic underlined, shortcut column) and runs
/// the `letters` typed while it is up as `QMenu::keyPressEvent` does: the
/// one entry with that mnemonic is chosen, several are cycled. Returns the
/// index of the entry chosen (clicked, Return, or its letter) and closes the
/// menu then.
pub fn draw_lines(
    ui: &mut Ui,
    lines: &[Option<MenuLine<'_>>],
    letters: &[char],
    platform: Platform,
) -> Option<usize> {
    let mut chosen = None;
    let mut ids = Vec::with_capacity(lines.len());
    for (index, line) in lines.iter().enumerate() {
        let Some(line) = line else {
            crate::menu::separator(ui);
            ids.push(None);
            continue;
        };
        // Drawn as QMenu draws a QAction (`crate::menu::Item`): `&` a
        // mnemonic, the key in the menu's shortcut column.
        let response = crate::menu::Item::new(line.text)
            .shortcut(line.shortcut)
            .enabled(line.enabled)
            .ui(ui);
        ids.push(Some(response.id));
        if response.clicked() {
            chosen = Some(index);
        }
    }
    let texts: Vec<Option<&str>> = lines.iter().map(|l| l.map(|l| l.text)).collect();
    for &c in letters {
        if chosen.is_some() {
            break;
        }
        let current = ui
            .ctx()
            .memory(|m| m.focused())
            .and_then(|f| ids.iter().position(|id| *id == Some(f)));
        if let Some((index, run)) = pick_letter(&texts, c, current, platform) {
            if run && lines[index].is_some_and(|l| l.enabled) {
                chosen = Some(index);
            } else if let Some(Some(target)) = ids.get(index) {
                ui.ctx().memory_mut(|m| m.request_focus(*target));
            }
        }
    }
    if chosen.is_some() {
        ui.close();
    }
    chosen
}

/// The letters typed this frame, for [`draw_lines`].
pub fn typed_letters(ctx: &Context) -> Vec<char> {
    ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                Event::Text(t) => t.chars().next(),
                _ => None,
            })
            .collect()
    })
}

/// `text` without its `&`, the mnemonic letter underlined (Qt draws the
/// underline in menus on Windows and Linux; macOS has no mnemonics).
pub fn label(ui: &Ui, text: &str, platform: Platform) -> egui::WidgetText {
    let font = egui::TextStyle::Button.resolve(ui.style());
    // The button's own colour (hovered, disabled, high contrast's highlight
    // text) fills in the placeholder.
    let _ = ui;
    let color = egui::Color32::PLACEHOLDER;
    let mut job = egui::text::LayoutJob::default();
    let mut chars = text.chars().peekable();
    let mut underline_next = false;
    while let Some(c) = chars.next() {
        if c == '&' {
            if chars.peek() == Some(&'&') {
                chars.next();
            } else {
                underline_next = platform != Platform::MacOs;
                continue;
            }
        }
        let mut format = egui::TextFormat::simple(font.clone(), color);
        if underline_next {
            format.underline = egui::Stroke::new(1.0, color);
            underline_next = false;
        }
        job.append(&c.to_string(), 0.0, format);
    }
    job.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(entries: &[Entry]) -> Vec<String> {
        entries
            .iter()
            .map(|e| match e.act {
                None => "--".to_string(),
                Some(_) => format!(
                    "[{}] {}{}",
                    if e.enabled { "on" } else { "off" },
                    e.text,
                    e.shortcut.map(|k| format!(" TAB {k}")).unwrap_or_default()
                ),
            })
            .collect()
    }

    /// The menus the Qt 6.4 probe printed (docs/parity/context-menu-keys.md),
    /// with Windows' Redo key (the probe ran with the Windows key scheme).
    #[test]
    fn the_line_edit_menu_is_qts() {
        let none = Bound::default();
        let w = Platform::Windows;
        let no_selection = Field {
            ..Default::default()
        };
        assert_eq!(
            line(&entries(&no_selection, w, &none)),
            [
                "[off] &Undo TAB Ctrl+Z",
                "[off] &Redo TAB Ctrl+Y",
                "--",
                "[off] Cu&t TAB Ctrl+X",
                "[off] &Copy TAB Ctrl+C",
                "[off] &Paste TAB Ctrl+V",
                "[off] Delete",
                "--",
                "[on] Select All TAB Ctrl+A",
            ]
        );
        let selection = Field {
            has_selection: true,
            clipboard_has_text: true,
            ..Default::default()
        };
        assert_eq!(
            line(&entries(&selection, w, &none))[3..],
            [
                "[on] Cu&t TAB Ctrl+X",
                "[on] &Copy TAB Ctrl+C",
                "[on] &Paste TAB Ctrl+V",
                "[on] Delete",
                "--",
                "[on] Select All TAB Ctrl+A",
            ]
        );
        let all = Field {
            all_selected: true,
            ..selection
        };
        assert_eq!(
            line(&entries(&all, w, &none))[8],
            "[off] Select All TAB Ctrl+A"
        );
        let empty = Field {
            empty: true,
            ..Default::default()
        };
        assert!(line(&entries(&empty, w, &none))
            .iter()
            .all(|l| !l.starts_with("[on]")));
        let read_only = Field {
            read_only: true,
            ..Default::default()
        };
        assert_eq!(
            line(&entries(&read_only, w, &none)),
            ["[off] &Copy TAB Ctrl+C", "--", "[on] Select All TAB Ctrl+A"]
        );
    }

    #[test]
    fn spin_boxes_and_multi_line_fields_as_qt() {
        let none = Bound::default();
        let spin = Field {
            spin: Some((false, true)),
            ..Default::default()
        };
        assert_eq!(
            line(&entries(&spin, Platform::Windows, &none))[7..],
            [
                "--",
                "[on] &Select All TAB Ctrl+A",
                "--",
                "[off] &Step up",
                "[on] Step &down",
            ]
        );
        // QWidgetTextControl: Select All while all is selected.
        let text = Field {
            multi_line: true,
            all_selected: true,
            has_selection: true,
            ..Default::default()
        };
        assert_eq!(
            line(&entries(&text, Platform::Linux, &none))[8],
            "[on] Select All TAB Ctrl+A"
        );
    }

    #[test]
    fn keys_per_system_and_shortcuts_of_the_window() {
        let field = Field::default();
        let linux = entries(&field, Platform::Linux, &Bound::default());
        assert_eq!(linux[1].shortcut, Some("Ctrl+Shift+Z"));
        let mac = entries(&field, Platform::MacOs, &Bound::default());
        assert!(mac.iter().all(|e| e.shortcut.is_none()));
        // The C++ Edit menu's Undo/Redo, enabled: their keys are left out.
        let bound = Bound {
            undo: true,
            redo: true,
            ..Default::default()
        };
        let menu = entries(&field, Platform::Windows, &bound);
        assert_eq!(menu[0].shortcut, None);
        assert_eq!(menu[1].shortcut, None);
        assert_eq!(menu[3].shortcut, Some("Ctrl+X"));
    }

    #[test]
    fn letters_run_their_entry() {
        let menu = entries(
            &Field {
                has_selection: true,
                ..Default::default()
            },
            Platform::Linux,
            &Bound::default(),
        );
        // `t` is Cut's mnemonic: run at once (the Qt probe cut the text).
        assert_eq!(
            by_letter(&menu, 't', None, Platform::Linux),
            Some((3, true))
        );
        assert_eq!(
            by_letter(&menu, 'C', None, Platform::Linux),
            Some((4, true))
        );
        assert_eq!(by_letter(&menu, 'x', None, Platform::Linux), None);
        assert_eq!(by_letter(&menu, 't', None, Platform::MacOs), None);
        assert_eq!(mnemonic("Big & Bold Mode", Platform::Linux), Some(' '));
        assert_eq!(mnemonic("A && B", Platform::Linux), None);
    }

    #[test]
    // difference: common/text-menu-entries-are-keys
    fn entries_become_the_keys_egui_fields_take() {
        let clip = || "clip".to_string();
        assert_eq!(
            events_for(Act::Paste, Platform::Linux, &clip),
            [Event::Paste("clip".into())]
        );
        assert_eq!(events_for(Act::Copy, Platform::Linux, &clip), [Event::Copy]);
        let undo = events_for(Act::Undo, Platform::MacOs, &clip);
        assert!(matches!(
            undo[0],
            Event::Key { key: Key::Z, pressed: true, modifiers, .. } if modifiers.mac_cmd && modifiers.command
        ));
    }

    /// A window with one text field, the plugin installed.
    struct Window {
        ctx: Context,
        text: String,
        field: Id,
    }

    impl Window {
        fn new(text: &str) -> Self {
            let ctx = Context::default();
            ctx.add_plugin(crate::context_key::ContextMenus::new(|| "clip".to_string()));
            context_key::set_platform(&ctx, Platform::Linux);
            let mut window = Self {
                ctx,
                text: text.to_string(),
                field: Id::NULL.with("field"),
            };
            window.frame(Vec::new());
            window.ctx.memory_mut(|m| m.request_focus(window.field));
            window.frame(Vec::new());
            window.frame(Vec::new());
            window
        }

        /// One frame; returns the texts painted and the copied text.
        fn frame(&mut self, events: Vec<Event>) -> (Vec<String>, Option<String>) {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                events,
                ..Default::default()
            };
            let field = self.field;
            let text = &mut self.text;
            let mut out = self.ctx.run_ui(input, |ui| {
                ui.add_space(20.0);
                ui.add(egui::TextEdit::singleline(text).id(field));
                context_key::end_frame(ui);
            });
            out.textures_delta.clear();
            let painted = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect();
            let copied = out.platform_output.commands.iter().find_map(|c| match c {
                egui::OutputCommand::CopyText(t) => Some(t.clone()),
                _ => None,
            });
            (painted, copied)
        }

        fn key(&mut self, key: Key) -> (Vec<String>, Option<String>) {
            self.frame(vec![
                Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                },
                Event::Key {
                    key,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                },
            ])
        }

        fn select(&self, from: usize, to: usize) {
            let mut state = TextEditState::load(&self.ctx, self.field).expect("field state");
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(from),
                CCursor::new(to),
            )));
            state.store(&self.ctx, self.field);
        }

        fn focused(&self) -> bool {
            self.ctx.memory(|m| m.has_focus(self.field))
        }
    }

    /// Item 423: the Menu key on a text field shows Qt's menu; Down goes to
    /// the first enabled entry (Paste: nothing is selected, the clipboard has
    /// text), Return runs it in the field, and the field keeps the keyboard.
    #[test]
    fn the_menu_key_opens_the_field_menu_and_paste_pastes() {
        let mut w = Window::new("hello");
        assert!(w.focused());
        w.key(Key::Menu);
        let (painted, _) = w.frame(Vec::new());
        for entry in [
            "Undo",
            "Redo",
            "Cut",
            "Copy",
            "Paste",
            "Delete",
            "Select All",
        ] {
            assert!(painted.iter().any(|t| t == entry), "{entry} in {painted:?}");
        }
        assert!(painted.iter().any(|t| t == "Ctrl+Shift+Z"), "{painted:?}");
        assert!(!w.focused(), "the menu has the keys");
        w.key(Key::ArrowDown);
        w.key(Key::Enter);
        w.frame(Vec::new());
        w.frame(Vec::new());
        assert_eq!(w.text, "helloclip");
        assert!(w.focused(), "the field has the keys again");
        let (painted, _) = w.frame(Vec::new());
        assert!(!painted.iter().any(|t| t == "Select All"), "menu closed");
    }

    /// Esc closes the menu and leaves the keyboard with the field.
    #[test]
    fn esc_closes_the_menu_and_the_field_keeps_the_keys() {
        let mut w = Window::new("hello");
        w.key(Key::Menu);
        w.frame(Vec::new());
        w.key(Key::Escape);
        w.frame(Vec::new());
        let (painted, _) = w.frame(Vec::new());
        assert!(!painted.iter().any(|t| t == "Select All"), "{painted:?}");
        assert!(w.focused());
        assert_eq!(w.text, "hello");
    }

    /// A right click keeps the selection (Qt's line edit ignores the right
    /// press) and opens the menu at the pointer; `c` (Copy's mnemonic) copies
    /// the selection at once.
    #[test]
    fn a_right_click_keeps_the_selection_and_c_copies_it() {
        let mut w = Window::new("hello world");
        w.select(0, 5);
        let at = w.ctx.read_response(w.field).expect("field").rect.center();
        w.frame(vec![Event::PointerMoved(at)]);
        let press = |pressed| Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        w.frame(vec![press(true)]);
        w.frame(vec![press(false)]);
        let (painted, _) = w.frame(Vec::new());
        assert!(painted.iter().any(|t| t == "Copy"), "{painted:?}");
        let (_, copied) = w.frame(vec![Event::Text("c".into())]);
        let (_, copied_next) = w.frame(Vec::new());
        assert_eq!(copied.or(copied_next).as_deref(), Some("hello"));
        assert_eq!(w.text, "hello world");
    }

    /// On macOS no key opens it.
    #[test]
    fn the_menu_key_does_nothing_on_macos() {
        let mut w = Window::new("hello");
        context_key::set_platform(&w.ctx, Platform::MacOs);
        w.key(Key::Menu);
        let (painted, _) = w.frame(Vec::new());
        assert!(!painted.iter().any(|t| t == "Select All"));
        assert!(w.focused());
    }

    /// A spin box (an egui DragValue being typed in, registered with
    /// [`spin`]) has Qt's Step up and Step down; at its maximum Step up is
    /// off, and Step down steps it down.
    #[test]
    fn a_spin_box_menu_steps_the_value() {
        let ctx = Context::default();
        ctx.add_plugin(crate::context_key::ContextMenus::new(String::new));
        context_key::set_platform(&ctx, Platform::Linux);
        let mut value = 10;
        let mut id = None;
        let run = |events: Vec<Event>, value: &mut i32, id: &mut Option<Id>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let response = ui.add(egui::DragValue::new(value).range(0..=10));
                *id = Some(response.id);
                stepped(response, value, 0..=10, 1.0);
                context_key::end_frame(ui);
            });
            out.textures_delta.clear();
            out.shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        run(Vec::new(), &mut value, &mut id);
        let field = id.expect("drag value");
        ctx.memory_mut(|m| m.request_focus(field));
        run(Vec::new(), &mut value, &mut id);
        run(Vec::new(), &mut value, &mut id);
        assert!(is_field(&ctx, field), "the drag value is being typed in");
        let menu_key = |pressed| Event::Key {
            key: Key::Menu,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        run(vec![menu_key(true)], &mut value, &mut id);
        let painted = run(Vec::new(), &mut value, &mut id);
        assert!(painted.iter().any(|t| t == "Step down"), "{painted:?}");
        // `d`: Step &down.
        run(vec![Event::Text("d".into())], &mut value, &mut id);
        run(Vec::new(), &mut value, &mut id);
        assert_eq!(value, 9);
    }

    /// Review of item 423: Qt enables Undo and Redo only when they change
    /// the text; egui's undoer also keeps cursor-only steps, which the menu
    /// counts past (and Undo then takes them all at once).
    #[test]
    // difference: common/text-menu-redo-lost-on-cursor-move
    fn undo_and_redo_count_only_text_changes() {
        type U = egui::util::undoer::Undoer<(CCursorRange, String)>;
        let at = |n| CCursorRange::one(CCursor::new(n));
        let empty = (at(0), String::new());
        let typed = (at(2), "ab".to_string());
        let moved = (at(0), "ab".to_string());
        let mut undoer = U::default();
        undoer.add_undo(&empty);
        undoer.add_undo(&typed);
        undoer.add_undo(&moved);
        assert_eq!(text_steps(&undoer, &moved, false), Some(2));
        assert_eq!(text_steps(&undoer, &moved, true), None);
        // Undone twice: back at the empty text, Redo brings "ab" in one step.
        let mut back = undoer.clone();
        let one = back.undo(&moved).cloned().expect("one");
        let two = back.undo(&one).cloned().expect("two");
        assert_eq!(two.1, "");
        assert_eq!(text_steps(&back, &two, true), Some(1));
        // Only a selection made in an unedited field: nothing to undo.
        let mut fresh = U::default();
        fresh.add_undo(&moved);
        let selected = (
            CCursorRange::two(CCursor::new(0), CCursor::new(2)),
            "ab".to_string(),
        );
        assert!(fresh.has_undo(&selected), "egui counts the selection");
        assert_eq!(text_steps(&fresh, &selected, false), None);
    }

    /// Review of item 423: the spin box's `&Select All` is a new action Qt
    /// never disables, also with all the text selected.
    #[test]
    fn the_spin_box_select_all_is_always_enabled() {
        let field = Field {
            all_selected: true,
            spin: Some((true, true)),
            ..Field::default()
        };
        let entries = entries(&field, Platform::Linux, &Bound::default());
        let select_all = entries
            .iter()
            .find(|e| e.act == Some(Act::SelectAll))
            .expect("select all");
        assert!(select_all.enabled);
    }

    /// The entry text takes the button's state colour (hover, disabled, high
    /// contrast's highlight text), mnemonic underline included.
    #[test]
    fn entry_labels_take_the_buttons_colour() {
        let ctx = Context::default();
        let mut job = None;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            if let egui::WidgetText::LayoutJob(j) = label(ui, "Cu&t", Platform::Linux) {
                job = Some(j);
            }
        });
        out.textures_delta.clear();
        let job = job.expect("a layout job");
        assert_eq!(job.text, "Cut");
        for section in &job.sections {
            assert_eq!(section.format.color, egui::Color32::PLACEHOLDER);
        }
        let underlined: Vec<_> = job
            .sections
            .iter()
            .filter(|s| s.format.underline.width > 0.0)
            .collect();
        assert_eq!(underlined.len(), 1);
        assert_eq!(
            underlined[0].format.underline.color,
            egui::Color32::PLACEHOLDER
        );
    }
}
