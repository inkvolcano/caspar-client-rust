//! One text field for the whole client, edited the way `QLineEdit` and
//! `QPlainTextEdit` edit (item 396).
//!
//! egui's `TextEdit` draws the text, the cursor and the selection, follows
//! the mouse and handles IME; everything else is Qt's: the keys go to
//! [`qtcompat::line_control::LineControl`] (one line) or
//! [`qtcompat::text_control::TextControl`] (several), which port Qt's own
//! editing engines, and egui is handed the result. So Ctrl+Left stops where
//! Qt stops, Ctrl+Backspace deletes what Qt deletes, undo steps are Qt's,
//! a double click selects Qt's word, a triple click selects what Qt selects,
//! and the right-click menu is Qt's (Undo, Redo, Cut, Copy, Paste, Delete,
//! Select All, enabled as Qt enables them). `maxLength`, validators,
//! read-only (still selectable), password echo, placeholder text and
//! `tabChangesFocus` are options of the builder.
//!
//! Two habits differ from egui's own text edit and follow Qt: Return does
//! not take the focus out of a one-line field (it reports
//! [`TextFieldOutput::return_pressed`] and the key still reaches the dialog's
//! default button), and Tab in a multi-line field types a tab unless
//! [`TextField::tab_changes_focus`] is set. Use
//! [`TextFieldOutput::editing_finished`] where Qt connects
//! `editingFinished` (Return or the focus leaving).

use std::sync::{Arc, Mutex};

use egui::text::{CCursor, CCursorRange};
use egui::{Event, EventFilter, Id, Response, TextEdit, Ui, WidgetText};
use qtcompat::edit_menu::{
    line_edit_menu, line_edit_trigger, text_edit_menu, text_edit_trigger, EditAction, MenuItem,
};
use qtcompat::key_bindings::{Key, Mods, Scheme};
use qtcompat::line_control::{EchoMode, KeyOutcome, KeyPress, LineControl, Validity};
use qtcompat::text_control::TextControl;

pub use qtcompat::line_control::Validity as FieldValidity;

/// A validator: Qt's `QValidator::validate` for text that it does not change.
pub type ValidatorFn = Arc<dyn Fn(&str) -> Validity + Send + Sync>;

/// Reads the system clipboard's text, for the context menu's Paste (whether
/// it is enabled, and what it inserts). The window installs one with
/// [`set_clipboard_reader`]; without it Paste stays enabled and asks the
/// window for the clipboard (`ViewportCommand::RequestPaste`).
pub type ClipboardReader = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// Puts text on the system clipboard (Copy, Cut). Without one, fields use
/// egui's `copy_text`.
pub type ClipboardWriter = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Clone)]
struct ClipboardHook(ClipboardReader);

#[derive(Clone)]
struct ClipboardWriteHook(ClipboardWriter);

#[derive(Clone)]
struct SchemeOverride(Scheme);

/// Installs the clipboard reader for every text field in `ctx`.
pub fn set_clipboard_reader(ctx: &egui::Context, reader: ClipboardReader) {
    ctx.data_mut(|d| {
        d.insert_temp(
            Id::NULL.with("caspar_text_field_clipboard"),
            ClipboardHook(reader),
        )
    });
}

/// Installs the clipboard writer for every text field in `ctx`.
pub fn set_clipboard_writer(ctx: &egui::Context, writer: ClipboardWriter) {
    ctx.data_mut(|d| {
        d.insert_temp(
            Id::NULL.with("caspar_text_field_clipboard_write"),
            ClipboardWriteHook(writer),
        )
    });
}

fn copy_out(ctx: &egui::Context, text: String) {
    let hook = ctx.data(|d| {
        d.get_temp::<ClipboardWriteHook>(Id::NULL.with("caspar_text_field_clipboard_write"))
    });
    // The shell's clipboard and egui's both: a Paste event egui-winit
    // makes from its own clipboard then holds the copied text too.
    if let Some(w) = hook {
        (w.0)(&text);
    }
    ctx.copy_text(text);
}

/// Uses `scheme`'s key bindings in every text field of `ctx` (tests; the
/// default is the platform's, as Qt's).
pub fn set_key_scheme(ctx: &egui::Context, scheme: Scheme) {
    ctx.data_mut(|d| {
        d.insert_temp(
            Id::NULL.with("caspar_text_field_scheme"),
            SchemeOverride(scheme),
        )
    });
}

fn key_scheme(ctx: &egui::Context) -> Scheme {
    ctx.data(|d| d.get_temp::<SchemeOverride>(Id::NULL.with("caspar_text_field_scheme")))
        .map_or_else(Scheme::native, |s| s.0)
}

fn clipboard_reader(ctx: &egui::Context) -> Option<ClipboardReader> {
    ctx.data(|d| d.get_temp::<ClipboardHook>(Id::NULL.with("caspar_text_field_clipboard")))
        .map(|h| h.0)
}

enum Engine {
    Line(LineControl),
    Text(TextControl),
}

impl Engine {
    fn text(&self) -> String {
        match self {
            Engine::Line(c) => c.text(),
            Engine::Text(c) => c.text(),
        }
    }

    fn range(&self) -> (usize, usize) {
        match self {
            Engine::Line(c) => (c.anchor(), c.cursor()),
            Engine::Text(c) => (c.anchor(), c.position()),
        }
    }

    fn process(&mut self, scheme: Scheme, press: &KeyPress<'_>, clip: Option<&str>) -> KeyOutcome {
        match self {
            Engine::Line(c) => c.process_key(scheme, press, clip),
            Engine::Text(c) => c.process_key(scheme, press, clip),
        }
    }

    /// Removes the selected text, if any.
    fn remove_selection(&mut self) {
        match self {
            Engine::Line(c) => c.remove_selection_for_input(),
            Engine::Text(c) => c.remove_selected_text(),
        }
    }

    /// An input method's committed text, inserted as one edit.
    fn commit(&mut self, text: &str) {
        match self {
            Engine::Line(c) => c.insert(text),
            Engine::Text(c) => c.insert_text(text),
        }
    }

    /// Moves to what the mouse (or the view) selected.
    fn select(&mut self, anchor: usize, cursor: usize) {
        match self {
            Engine::Line(c) => {
                c.move_cursor(anchor, false);
                c.move_cursor(cursor, true);
            }
            Engine::Text(c) => {
                c.set_cursor(anchor, false);
                c.set_cursor(cursor, true);
            }
        }
    }

    /// Text egui changed by itself (an IME commit, a screen reader's edit):
    /// replace the changed span through the engine, so it reaches undo and
    /// the validator.
    fn absorb(&mut self, new: &str) {
        let old: Vec<char> = self.text().chars().collect();
        let new_chars: Vec<char> = new.chars().collect();
        let prefix = old
            .iter()
            .zip(&new_chars)
            .take_while(|(a, b)| a == b)
            .count();
        let suffix = old[prefix..]
            .iter()
            .rev()
            .zip(new_chars[prefix..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let inserted: String = new_chars[prefix..new_chars.len() - suffix].iter().collect();
        let end = old.len() - suffix;
        match self {
            Engine::Line(c) => {
                c.move_cursor(prefix, false);
                c.move_cursor(end, true);
                c.insert(&inserted);
            }
            Engine::Text(c) => {
                c.set_cursor(prefix, false);
                c.set_cursor(end, true);
                c.insert_text(&inserted);
            }
        }
    }
}

struct FieldState {
    engine: Engine,
    /// The text the engine and the caller last agreed on.
    known: String,
    max_length: Option<usize>,
    validator: Option<ValidatorFn>,
    /// The field had the focus at the end of its last draw.
    focused: bool,
    /// The input method's composition in progress, drawn at the cursor
    /// (Qt's preedit area), and the caret's place inside it.
    preedit: String,
    preedit_caret: usize,
}

impl FieldState {
    /// The text and the selection egui shows: the engine's, with the
    /// composition in progress inserted at the cursor.
    fn shown(&self) -> (Option<String>, usize, usize) {
        let (anchor, cursor) = self.engine.range();
        if self.preedit.is_empty() {
            return (None, anchor, cursor);
        }
        let text = self.engine.text();
        let at = text
            .char_indices()
            .nth(cursor)
            .map_or(text.len(), |(i, _)| i);
        let mut shown = String::with_capacity(text.len() + self.preedit.len());
        shown.push_str(&text[..at]);
        shown.push_str(&self.preedit);
        shown.push_str(&text[at..]);
        let caret = cursor + self.preedit_caret;
        (Some(shown), caret, caret)
    }
}

type Shared = Arc<Mutex<FieldState>>;

/// Every field's state, with the pass it was last drawn in. A field that is
/// no longer drawn (its dialog closed, its panel gone) is forgotten a few
/// passes later, as Qt deletes a closed dialog's widgets; reopened, it starts
/// fresh, as a new dialog's fields do.
#[derive(Clone, Default)]
struct Registry {
    fields: std::collections::HashMap<Id, (Shared, u64)>,
    pruned_at: u64,
}

impl Registry {
    /// Passes a field may go undrawn before it is forgotten.
    const KEEP: u64 = 4;

    fn prune(&mut self, pass: u64) {
        if pass > self.pruned_at {
            self.pruned_at = pass;
            self.fields
                .retain(|_, (_, seen)| *seen + Self::KEEP >= pass);
        }
    }
}

/// What [`TextField::show`] reports.
pub struct TextFieldOutput {
    /// The field's response; `changed()` is true when the user edited the
    /// text this frame (Qt's `textEdited`).
    pub response: Response,
    /// Return or Enter was pressed in a one-line field whose text the
    /// validator accepts (`returnPressed`).
    pub return_pressed: bool,
    /// The clear button emptied the field.
    pub cleared: bool,
}

impl TextFieldOutput {
    /// The text changed by typing, pasting, undo or the clear button.
    pub fn changed(&self) -> bool {
        self.response.changed() || self.cleared
    }

    /// Qt's `editingFinished`: Return was pressed or the focus left (not
    /// to the field's own context menu: Qt's `PopupFocusReason`).
    pub fn editing_finished(&self) -> bool {
        self.return_pressed || left(&self.response)
    }
}

/// The builder. `TextField::singleline(&mut text)` is a `QLineEdit`,
/// `TextField::multiline(&mut text)` a `QPlainTextEdit`.
pub struct TextField<'t> {
    text: Buffer<'t>,
    multiline: bool,
    id: Option<Id>,
    id_salt: Option<egui::IdSalt>,
    hint: Option<WidgetText>,
    desired_width: Option<f32>,
    desired_rows: Option<usize>,
    read_only: bool,
    selectable: bool,
    password: bool,
    max_length: Option<usize>,
    validator: Option<ValidatorFn>,
    tab_changes_focus: bool,
    select_all: bool,
    clear_button: bool,
    enabled: bool,
    #[allow(clippy::type_complexity)]
    configure: Option<Box<dyn FnOnce(TextEdit<'_>) -> TextEdit<'_> + 't>>,
}

/// Width kept free inside the field for the clear button
/// (`QLineEdit::setClearButtonEnabled`).
pub const CLEAR_BUTTON_WIDTH: f32 = 18.0;

enum Buffer<'t> {
    Owned(&'t mut String),
    Borrowed(&'t str),
}

impl Buffer<'_> {
    fn as_str(&self) -> &str {
        match self {
            Buffer::Owned(s) => s,
            Buffer::Borrowed(s) => s,
        }
    }

    fn set(&mut self, text: String) {
        if let Buffer::Owned(s) = self {
            **s = text;
        }
    }
}

impl<'t> TextField<'t> {
    fn new(text: Buffer<'t>, multiline: bool) -> Self {
        TextField {
            text,
            multiline,
            id: None,
            id_salt: None,
            hint: None,
            desired_width: None,
            desired_rows: None,
            read_only: false,
            selectable: true,
            password: false,
            max_length: None,
            validator: None,
            tab_changes_focus: false,
            select_all: false,
            clear_button: false,
            enabled: true,
            configure: None,
        }
    }

    /// A one-line field (`QLineEdit`).
    pub fn singleline(text: &'t mut String) -> Self {
        Self::new(Buffer::Owned(text), false)
    }

    /// A multi-line plain text field (`QPlainTextEdit`).
    pub fn multiline(text: &'t mut String) -> Self {
        Self::new(Buffer::Owned(text), true)
    }

    /// A read-only one-line field showing `text` (selectable, copyable).
    pub fn singleline_read_only(text: &'t str) -> Self {
        let mut f = Self::new(Buffer::Borrowed(text), false);
        f.read_only = true;
        f
    }

    /// A read-only multi-line field showing `text` (`QPlainTextEdit` with
    /// `setReadOnly(true)`: selectable by mouse, copyable).
    pub fn multiline_read_only(text: &'t str) -> Self {
        let mut f = Self::new(Buffer::Borrowed(text), true);
        f.read_only = true;
        f
    }

    /// The widget's id (keeps the field's undo history across frames).
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }

    /// An id made from `salt` within the parent's id.
    pub fn id_salt(mut self, salt: impl egui::AsIdSalt) -> Self {
        self.id_salt = Some(egui::IdSalt::new(salt));
        self
    }

    /// Placeholder text (`setPlaceholderText`), shown while the field is empty.
    pub fn hint_text(mut self, hint: impl Into<WidgetText>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Width.
    pub fn desired_width(mut self, width: f32) -> Self {
        self.desired_width = Some(width);
        self
    }

    /// Rows shown by a multi-line field.
    pub fn desired_rows(mut self, rows: usize) -> Self {
        self.desired_rows = Some(rows);
        self
    }

    /// `setReadOnly(true)`: the text can be selected and copied, not changed.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// `Qt::NoTextInteraction` on a multi-line field: no selecting either.
    pub fn selectable(mut self, selectable: bool) -> Self {
        self.selectable = selectable;
        self
    }

    /// `QLineEdit::Password` echo.
    pub fn password(mut self, password: bool) -> Self {
        self.password = password;
        self
    }

    /// `setMaxLength`.
    pub fn max_length(mut self, max: usize) -> Self {
        self.max_length = Some(max);
        self
    }

    /// `setValidator`: edits that make the text [`Validity::Invalid`] are
    /// undone as they happen. Keep the same `Arc` from frame to frame.
    pub fn validator(mut self, validator: ValidatorFn) -> Self {
        self.validator = Some(validator);
        self
    }

    /// `setTabChangesFocus(true)` on a multi-line field.
    pub fn tab_changes_focus(mut self, on: bool) -> Self {
        self.tab_changes_focus = on;
        self
    }

    /// `selectAll()` this frame, after any text the caller set (dialogs that
    /// call `setPlainText` then `selectAll`, so typing replaces the value).
    pub fn select_all(mut self, on: bool) -> Self {
        self.select_all = on;
        self
    }

    /// `setClearButtonEnabled(true)`: a button inside the right edge that
    /// empties the field, shown while there is text, never in the Tab order.
    pub fn clear_button(mut self, on: bool) -> Self {
        self.clear_button = on;
        self
    }

    /// `setEnabled`.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Any other `TextEdit` setting (margin, alignment); several calls add up.
    pub fn configure(mut self, f: impl FnOnce(TextEdit<'_>) -> TextEdit<'_> + 't) -> Self {
        let before = self.configure.take();
        self.configure = Some(Box::new(move |e| {
            let e = match before {
                Some(b) => b(e),
                None => e,
            };
            f(e)
        }));
        self
    }

    /// The font.
    pub fn font(self, font: impl Into<egui::FontSelection>) -> Self {
        let font = font.into();
        self.configure(move |e| e.font(font))
    }

    /// Monospace, as a code view.
    pub fn code_editor(self) -> Self {
        self.configure(|e| e.code_editor())
    }

    /// The field's background colour.
    pub fn background_color(self, colour: egui::Color32) -> Self {
        self.configure(move |e| e.background_color(colour))
    }

    /// The field's text colour.
    pub fn text_color(self, colour: egui::Color32) -> Self {
        self.configure(move |e| e.text_color(colour))
    }

    /// The field's smallest size.
    pub fn min_size(self, size: egui::Vec2) -> Self {
        self.configure(move |e| e.min_size(size))
    }

    /// The field's frame.
    pub fn frame(self, frame: egui::Frame) -> Self {
        self.configure(move |e| e.frame(frame))
    }

    /// The margin inside the frame.
    pub fn margin(self, margin: impl Into<egui::Margin>) -> Self {
        let margin = margin.into();
        self.configure(move |e| e.margin(margin))
    }

    /// Adds the field.
    pub fn show(mut self, ui: &mut Ui) -> TextFieldOutput {
        if matches!(self.text, Buffer::Borrowed(_)) {
            self.read_only = true;
        }
        let id = match (self.id, self.id_salt) {
            (Some(id), _) => id,
            (None, Some(salt)) => ui.make_persistent_id(salt),
            (None, None) => ui.next_auto_id(),
        };
        let ctx = ui.ctx().clone();
        let scheme = key_scheme(&ctx);
        let multiline = self.multiline;
        let pass = ctx.cumulative_pass_nr();
        // Tab and Shift+Tab: egui moves the focus forward in the pass of the
        // press but backward only in the next one, when the press is gone,
        // so the pass of the last one is kept for every field to see.
        let tab_key = Id::NULL.with("caspar_text_field_last_tab");
        if ui.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    Event::Key {
                        key: egui::Key::Tab,
                        pressed: true,
                        ..
                    }
                )
            })
        }) {
            ctx.data_mut(|d| d.insert_temp(tab_key, pass));
        }
        let last_tab = ctx.data(|d| d.get_temp::<u64>(tab_key));
        let shared: Shared = ctx.data_mut(|d| {
            let registry =
                d.get_temp_mut_or_default::<Registry>(Id::NULL.with("caspar_text_fields"));
            registry.prune(pass);
            let entry = registry.fields.entry(id).or_insert_with(|| {
                let engine = if multiline {
                    Engine::Text(TextControl::new(self.text.as_str()))
                } else {
                    Engine::Line(LineControl::new(self.text.as_str()))
                };
                let state = Arc::new(Mutex::new(FieldState {
                    engine,
                    known: self.text.as_str().to_string(),
                    max_length: None,
                    validator: None,
                    focused: false,
                    preedit: String::new(),
                    preedit_caret: 0,
                }));
                (state, pass)
            });
            entry.1 = pass;
            entry.0.clone()
        });
        let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
        let st = &mut *st;

        // Options, applied only when they change (setMaxLength clears undo).
        match &mut st.engine {
            Engine::Line(c) => {
                if st.max_length != self.max_length {
                    st.max_length = self.max_length;
                    c.set_max_length(self.max_length.unwrap_or(32767));
                    st.known = c.text();
                }
                let same = match (&st.validator, &self.validator) {
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                };
                if !same {
                    st.validator = self.validator.clone();
                    c.set_validator(self.validator.clone().map(|v| {
                        Box::new(move |t: &str| v(t)) as qtcompat::line_control::Validator
                    }));
                }
                c.set_read_only(self.read_only || !self.enabled);
                c.set_echo_mode(if self.password {
                    EchoMode::Password
                } else {
                    EchoMode::Normal
                });
            }
            Engine::Text(c) => {
                c.set_read_only(self.read_only || !self.enabled);
                c.set_tab_changes_focus(self.tab_changes_focus);
            }
        }

        // The caller replaced the text: Qt's setText/setPlainText.
        if self.text.as_str() != st.known {
            match &mut st.engine {
                Engine::Line(c) => c.set_text(self.text.as_str()),
                Engine::Text(c) => c.set_text(self.text.as_str()),
            }
            st.known = st.engine.text();
        }
        if self.select_all {
            match &mut st.engine {
                Engine::Line(c) => c.select_all(),
                Engine::Text(c) => c.select_all(),
            }
        }

        let focused = ctx.memory(|m| m.has_focus(id));
        let mut return_pressed = false;
        let mut edited = false;
        let editable = !self.read_only && self.enabled;
        // While the field has the focus, egui's TextEdit sees only what Qt
        // would leave to the view (IME, screen reader edits, and in a
        // multi-line field the moves by laid-out lines); the engine takes the
        // rest. Keys the engine does not take stay for the window afterwards,
        // as Qt passes an ignored key to the parent.
        let mut after: Option<Vec<Event>> = None;
        if focused && self.enabled {
            let clip_reader = clipboard_reader(&ctx);
            let before = st.engine.text();
            let mut copied: Option<String> = None;
            let events = ui.input_mut(|i| std::mem::take(&mut i.events));
            let mods_now = ui.input(|i| i.modifiers);
            let mut for_egui = Vec::new();
            let mut rest = Vec::new();
            for event in events {
                let (key, mods, paste_text) = match &event {
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => match map_key(*key, *modifiers) {
                        Some((k, m)) => (k, m, None),
                        None => {
                            rest.push(event);
                            continue;
                        }
                    },
                    Event::Text(t) => {
                        // Each character is a key press of its own, validated
                        // on its own.
                        for ch in t.chars() {
                            let s = ch.to_string();
                            let press = KeyPress {
                                key: Key::Other,
                                mods: Mods::default(),
                                text: &s,
                            };
                            st.engine.process(scheme, &press, None);
                        }
                        continue;
                    }
                    Event::Copy => (Key::Letter('C'), ctrl(mods_now), None),
                    Event::Cut => (Key::Letter('X'), ctrl(mods_now), None),
                    Event::Paste(t) => (Key::Letter('V'), ctrl(mods_now), Some(t.clone())),
                    // Only committed text goes in, as one insert (Qt's
                    // `commitString`); the composition in progress is the
                    // input method's own, never the field's text.
                    Event::Ime(egui::ImeEvent::Commit(t)) => {
                        st.preedit.clear();
                        if editable {
                            st.engine.commit(t);
                        }
                        continue;
                    }
                    // The composition is drawn at the cursor but is not the
                    // field's text. Starting one removes the selection
                    // (QWidgetLineControl::processInputMethodEvent).
                    Event::Ime(egui::ImeEvent::Preedit {
                        text,
                        active_range_chars,
                    }) => {
                        if editable && !self.password {
                            if !text.is_empty() && st.preedit.is_empty() {
                                st.engine.remove_selection();
                            }
                            st.preedit_caret = active_range_chars
                                .as_ref()
                                .map_or(text.chars().count(), |r| r.end)
                                .min(text.chars().count());
                            st.preedit = text.clone();
                        }
                        continue;
                    }
                    Event::Ime(_) => {
                        for_egui.push(event);
                        continue;
                    }
                    Event::AccessKitActionRequest(_) => {
                        // It may be for another widget (a check box clicked
                        // by a screen reader while the field has the focus).
                        for_egui.push(event.clone());
                        rest.push(event);
                        continue;
                    }
                    _ => {
                        rest.push(event);
                        continue;
                    }
                };
                // The clipboard is read only for a paste key.
                let clip = match paste_text {
                    Some(t) => Some(t),
                    None if qtcompat::key_bindings::matches(
                        scheme,
                        qtcompat::key_bindings::StandardKey::Paste,
                        key,
                        mods,
                    ) =>
                    {
                        clip_reader.as_ref().and_then(|r| r())
                    }
                    None => None,
                };
                let press = KeyPress {
                    key,
                    mods,
                    text: "",
                };
                let out = st.engine.process(scheme, &press, clip.as_deref());
                if out.copied.is_some() {
                    copied = out.copied;
                }
                if out.return_pressed {
                    if let Engine::Line(c) = &st.engine {
                        return_pressed = c.has_acceptable_input();
                    }
                }
                if out.accepted {
                    continue;
                }
                let view_key = matches!(
                    key,
                    Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End
                );
                if multiline && view_key && !self.read_only {
                    for_egui.push(event);
                } else {
                    rest.push(event);
                }
            }
            ui.input_mut(|i| i.events = for_egui);
            after = Some(rest);
            if let Some(t) = copied {
                copy_out(&ctx, t);
            }
            if st.engine.text() != before {
                edited = true;
            }
        }

        // Hand egui the engine's text and selection.
        if edited {
            self.text.set(st.engine.text());
            st.known = self.text.as_str().to_string();
        }
        let (composed, anchor, cursor) = st.shown();
        let mut egui_state = TextEdit::load_state(&ctx, id).unwrap_or_default();
        egui_state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(anchor),
            CCursor::new(cursor),
        )));
        egui_state.store(&ctx, id);
        let preedit_span = composed.as_ref().map(|_| {
            let start = cursor - st.preedit_caret;
            (start, start + st.preedit.chars().count())
        });

        let margin = ui.spacing().button_padding;
        let tab_inserts = multiline && editable && !self.tab_changes_focus;
        // A read-only field gets an immutable buffer, so egui cannot change
        // it either (IME, a screen reader).
        // While composing, egui shows the text with the composition in it,
        // in a buffer of its own that nothing reads back. It must be a
        // mutable one: egui asks the window for the input method only for
        // a mutable text, and the window ends the composition without it.
        let mut scratch = composed.clone().unwrap_or_default();
        let (mut owned, mut borrowed): (Option<&mut String>, &str) = match &mut self.text {
            _ if composed.is_some() => (Some(&mut scratch), ""),
            Buffer::Owned(s) if editable => (Some(&mut **s), ""),
            Buffer::Owned(s) => (None, s.as_str()),
            Buffer::Borrowed(s) => (None, *s),
        };
        let mut edit = match (&mut owned, multiline) {
            (Some(s), true) => TextEdit::multiline(&mut **s),
            (Some(s), false) => TextEdit::singleline(&mut **s),
            (None, true) => TextEdit::multiline(&mut borrowed),
            (None, false) => TextEdit::singleline(&mut borrowed),
        };
        edit = edit
            .id(id)
            .password(self.password)
            .return_key(None)
            .event_filter(EventFilter {
                tab: tab_inserts,
                // No arrow moves the focus out of a field (Qt): a line
                // edit's Up and Down go to the window, unfocused.
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: false,
            })
            .lock_focus(tab_inserts);
        if !self.selectable && multiline && !editable {
            edit = edit.interactive(false);
        }
        if let Some(h) = self.hint {
            edit = edit.hint_text(h);
        }
        if let Some(w) = self.desired_width {
            edit = edit.desired_width(w);
        }
        if let Some(r) = self.desired_rows {
            edit = edit.desired_rows(r);
        }
        if self.clear_button {
            edit = edit.margin(egui::Margin {
                left: margin.x as i8,
                right: (margin.x + CLEAR_BUTTON_WIDTH) as i8,
                top: margin.y as i8,
                bottom: margin.y as i8,
            });
        }
        if let Some(f) = self.configure {
            edit = f(edit);
        }
        let output = if self.enabled {
            edit.show(ui)
        } else {
            ui.add_enabled_ui(false, |ui| edit.show(ui)).inner
        };
        if let Some(rest) = after {
            ui.input_mut(|i| i.events = rest);
        }
        let mut response = output.response.response;
        let galley = output.galley;
        let galley_pos = output.galley_pos;
        // Qt underlines the composition (the preedit's
        // QTextCharFormat::SingleUnderline).
        if let Some((start, end)) = preedit_span {
            let color = ui.visuals().text_color();
            let painter = ui.painter_at(response.rect);
            for i in start..end {
                let a = galley.pos_from_cursor(CCursor::new(i));
                let b = galley.pos_from_cursor(CCursor::new(i + 1));
                if (a.top() - b.top()).abs() < 0.5 {
                    let y = galley_pos.y + a.bottom() - 1.0;
                    painter.line_segment(
                        [
                            egui::pos2(galley_pos.x + a.left(), y),
                            egui::pos2(galley_pos.x + b.left(), y),
                        ],
                        egui::Stroke::new(1.0, color),
                    );
                }
            }
        }

        // egui changed the text itself (IME, a screen reader): through the engine.
        if editable && self.text.as_str() != st.known {
            let new = self.text.as_str().to_string();
            st.engine.absorb(&new);
            edited = true;
        }

        // The mouse: egui placed the cursor; Qt's rules for double and triple
        // clicks replace egui's word and line selection.
        let pointer_pos = || {
            ui.input(|i| i.pointer.interact_pos())
                .map(|p| galley.cursor_from_pos(p - galley_pos).index.0)
        };
        // egui moves the cursor on a press of any button; Qt only on the left
        // one (QLineEdit::mousePressEvent returns on a right press). egui also
        // drops the selection when a click in the open menu takes the focus,
        // so only a focused field's cursor is taken over.
        let other_button_press = ui.input(|i| {
            i.pointer.button_pressed(egui::PointerButton::Secondary)
                || i.pointer.button_pressed(egui::PointerButton::Middle)
        });
        if response.triple_clicked() {
            if let Some(pos) = pointer_pos() {
                match &mut st.engine {
                    Engine::Line(c) => c.select_all(),
                    Engine::Text(c) => c.triple_click(pos),
                }
            }
        } else if response.double_clicked() {
            if let Some(pos) = pointer_pos() {
                match &mut st.engine {
                    Engine::Line(c) => {
                        c.move_cursor(pos, false);
                        c.double_click(pos);
                    }
                    Engine::Text(c) => {
                        c.set_cursor(pos, false);
                        c.double_click(pos);
                    }
                }
            }
        } else if let Some(range) = output
            .state
            .cursor
            .char_range()
            .filter(|_| !other_button_press && response.has_focus() && preedit_span.is_none())
        {
            let (a, c) = (range.secondary.index.0, range.primary.index.0);
            if (a, c) != st.engine.range() && !edited {
                st.engine.select(a, c);
            }
        }

        // The context menu, Qt's.
        if response.secondary_clicked() && self.enabled {
            response.request_focus();
        }
        let mut menu_action: Option<EditAction> = None;
        let shows_menu = match &st.engine {
            Engine::Line(_) => true,
            Engine::Text(c) => !c.is_read_only() || self.selectable,
        };
        if self.enabled && shows_menu {
            let reader = clipboard_reader(&ctx);
            // Built only while the menu is open: the clipboard is read then.
            {
                let engine = &st.engine;
                let selectable = self.selectable;
                let items = || {
                    let clip_text = reader.as_ref().and_then(|r| r());
                    let has_clip =
                        reader.is_none() || clip_text.as_deref().is_some_and(|t| !t.is_empty());
                    let items = match engine {
                        Engine::Line(c) => Some(line_edit_menu(c, scheme, has_clip)),
                        Engine::Text(c) => text_edit_menu(c, scheme, has_clip, selectable),
                    };
                    items.map(|items| without_window_keys(&ctx, items))
                };
                crate::menu::context_menu(&response, |ui| {
                    let letters = crate::text_menu::typed_letters(ui.ctx());
                    if let Some(a) = items().and_then(|items| draw_menu(ui, &items, &letters)) {
                        menu_action = Some(a);
                    }
                });
                // The Menu key (Shift+F10 on Windows): the same menu at the
                // cursor (`ImCursorRectangle`, work item 423).
                let menu_key = crate::context_key::opens(ui, id);
                let (_, cursor) = engine.range();
                let at = galley
                    .pos_from_cursor(CCursor::new(cursor))
                    .translate(galley_pos.to_vec2())
                    .center();
                crate::context_key::show(ui, id, menu_key, at, |ui| {
                    let letters = crate::text_menu::typed_letters(ui.ctx());
                    if let Some(a) = items().and_then(|items| draw_menu(ui, &items, &letters)) {
                        menu_action = Some(a);
                    }
                });
            }
            if let Some(action) = menu_action {
                let clip_text = if action == EditAction::Paste {
                    reader.as_ref().and_then(|r| r())
                } else {
                    None
                };
                if action == EditAction::Paste && reader.is_none() {
                    // Ask the window for the clipboard; it arrives as a Paste
                    // event while the field has the focus.
                    ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                } else {
                    let before = st.engine.text();
                    let out = match &mut st.engine {
                        Engine::Line(c) => line_edit_trigger(c, action, clip_text.as_deref()),
                        Engine::Text(c) => text_edit_trigger(c, action, clip_text.as_deref()),
                    };
                    if let Some(t) = out.copied {
                        copy_out(&ctx, t);
                    }
                    if st.engine.text() != before {
                        edited = true;
                    }
                }
                response.request_focus();
            }
        }

        // The clear button.
        let mut cleared = false;
        if self.clear_button && editable && !self.text.as_str().is_empty() {
            let rect = response.rect;
            let button = egui::Rect::from_center_size(
                egui::pos2(
                    rect.right() - margin.x - CLEAR_BUTTON_WIDTH / 2.0,
                    rect.center().y,
                ),
                egui::vec2(CLEAR_BUTTON_WIDTH, CLEAR_BUTTON_WIDTH.min(rect.height())),
            );
            // CLICK without FOCUSABLE: not in the Tab order (Qt::NoFocus).
            let hit = ui.interact(button, id.with("clear"), egui::Sense::CLICK);
            let visuals = ui.style().interact(&hit);
            let r = 3.5;
            let c = button.center();
            let stroke = egui::Stroke::new(1.5, visuals.fg_stroke.color);
            ui.painter()
                .line_segment([c + egui::vec2(-r, -r), c + egui::vec2(r, r)], stroke);
            ui.painter()
                .line_segment([c + egui::vec2(-r, r), c + egui::vec2(r, -r)], stroke);
            // Qt's button is Qt::NoFocus: a click leaves the field focused if
            // it was. egui gives a text field's focus up on a click that
            // lands on another widget, so the focus the field had when the
            // button went down is put back.
            let had_focus = hit.id.with("had-focus");
            if hit.is_pointer_button_down_on() && !hit.clicked() {
                let focused = response.has_focus();
                ui.data_mut(|d| d.insert_temp(had_focus, focused));
            }
            if hit.clicked() {
                // QLineEdit's button calls clear(): one undo step.
                if let Engine::Line(c) = &mut st.engine {
                    c.clear();
                }
                cleared = true;
                edited = true;
                if ui.data_mut(|d| d.remove_temp::<bool>(had_focus)) == Some(true) {
                    response.request_focus();
                }
            }
        }

        // Focus gone mid-composition: Qt's focus-out commits it
        // (QInputMethod::commit), so the half-typed text stays.
        if !response.has_focus() && !st.preedit.is_empty() {
            let text = std::mem::take(&mut st.preedit);
            if editable {
                st.engine.commit(&text);
                edited = true;
            }
        }

        // QLineEdit::focusInEvent: focus that came by Tab or Backtab
        // selects all of the text, unless some of it is selected already.
        let tabbed_in =
            !st.focused && response.has_focus() && last_tab.is_some_and(|p| p + 1 >= pass);
        if tabbed_in {
            if let Engine::Line(c) = &mut st.engine {
                if !c.has_selected_text() {
                    c.select_all();
                }
            }
        }
        st.focused = response.has_focus();

        if edited {
            self.text.set(st.engine.text());
            st.known = self.text.as_str().to_string();
            response.mark_changed();
        }
        let (_, anchor, cursor) = st.shown();
        let mut egui_state = TextEdit::load_state(&ctx, id).unwrap_or_default();
        egui_state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(anchor),
            CCursor::new(cursor),
        )));
        egui_state.store(&ctx, id);

        // The focus went to the field's own context menu: no editingFinished
        // then; it comes when the focus goes elsewhere after the menu.
        let to_menu = id.with("caspar_left_to_menu");
        if response.has_focus() {
            ctx.data_mut(|d| d.remove::<bool>(to_menu));
        } else if menu_open(&ctx, id) {
            if response.lost_focus() {
                ctx.data_mut(|d| d.insert_temp(to_menu, true));
            }
        } else if ctx.data_mut(|d| d.remove_temp::<bool>(to_menu)).is_some() {
            let pass = ctx.cumulative_pass_nr();
            ctx.data_mut(|d| d.insert_temp(id.with("caspar_finished"), ReturnedOn(pass)));
        }

        if return_pressed {
            let pass = ctx.cumulative_pass_nr();
            ctx.data_mut(|d| d.insert_temp(response.id.with("caspar_returned"), ReturnedOn(pass)));
        }
        TextFieldOutput {
            response,
            return_pressed,
            cleared,
        }
    }
}

#[derive(Clone, Copy)]
struct ReturnedOn(u64);

/// Qt's `editingFinished` for a field added with `ui.add(TextField::..)`:
/// Return was pressed in it this frame (with acceptable text) or the focus
/// left it. Same as [`TextFieldOutput::editing_finished`].
pub fn editing_finished(response: &Response) -> bool {
    left(response) || returned(response)
}

/// The focus left the field, other than to its own context menu: Qt's
/// `focusOutEvent` emits no `editingFinished` for `PopupFocusReason`.
fn left(response: &Response) -> bool {
    let pass = response.ctx.cumulative_pass_nr();
    let after_menu = response
        .ctx
        .data(|d| d.get_temp::<ReturnedOn>(response.id.with("caspar_finished")))
        .is_some_and(|ReturnedOn(at)| at == pass);
    (response.lost_focus() && !menu_open(&response.ctx, response.id)) || after_menu
}

/// Whether the field `id`'s own context menu (opened from the keyboard) is
/// up, or just closed with the focus on its way back: the field is still
/// being edited then, as in Qt.
pub fn menu_open(ctx: &egui::Context, id: Id) -> bool {
    crate::context_key::holds_focus(ctx, id)
}

/// Whether `id` is a [`TextField`] drawn in this or the last frame.
pub fn is_text_field(ctx: &egui::Context, id: Id) -> bool {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| {
        d.get_temp::<Registry>(Id::NULL.with("caspar_text_fields"))
            .and_then(|r| r.fields.get(&id).map(|(_, seen)| *seen + 1 >= pass))
            .unwrap_or(false)
    })
}

/// Return or Enter was pressed in the field this frame (`returnPressed`).
pub fn returned(response: &Response) -> bool {
    let pass = response.ctx.cumulative_pass_nr();
    response
        .ctx
        .data(|d| d.get_temp::<ReturnedOn>(response.id.with("caspar_returned")))
        .is_some_and(|r| r.0 == pass)
}

impl egui::Widget for TextField<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        self.show(ui).response
    }
}

fn ctrl(_now: egui::Modifiers) -> Mods {
    Mods {
        ctrl: true,
        ..Mods::default()
    }
}

/// egui's key and modifiers as Qt names them (Qt's Ctrl is the Command key
/// on a Mac, its Meta the Control key there).
fn map_key(key: egui::Key, m: egui::Modifiers) -> Option<(Key, Mods)> {
    use egui::Key as E;
    let k = match key {
        E::Backspace => Key::Backspace,
        E::Delete => Key::Delete,
        E::Insert => Key::Insert,
        E::Home => Key::Home,
        E::End => Key::End,
        E::ArrowLeft => Key::Left,
        E::ArrowRight => Key::Right,
        E::ArrowUp => Key::Up,
        E::ArrowDown => Key::Down,
        E::PageUp => Key::PageUp,
        E::PageDown => Key::PageDown,
        E::Enter => Key::Return,
        E::Tab => Key::Tab,
        other => {
            let name = other.name();
            let mut chars = name.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if c.is_ascii_alphabetic() => Key::Letter(c.to_ascii_uppercase()),
                _ => return None,
            }
        }
    };
    let mac = cfg!(target_os = "macos");
    let mods = Mods {
        ctrl: m.command,
        shift: m.shift,
        alt: m.alt,
        meta: mac && m.ctrl && !m.command,
    };
    // Plain letters arrive as Text events; a letter only matters with Ctrl or Meta.
    if matches!(k, Key::Letter(_)) && !mods.ctrl && !mods.meta {
        return None;
    }
    Some((k, mods))
}

/// Draws Qt's menu; returns the entry chosen.
fn draw_menu(ui: &mut Ui, items: &[MenuItem], letters: &[char]) -> Option<EditAction> {
    use crate::text_menu::{draw_lines, MenuLine};
    let platform = crate::context_key::platform(ui.ctx());
    let lines: Vec<Option<MenuLine<'_>>> = items
        .iter()
        .map(|item| match item {
            MenuItem::Separator => None,
            MenuItem::Action {
                action,
                shortcut,
                enabled,
            } => Some(MenuLine {
                text: action.label(),
                shortcut: shortcut.as_deref(),
                enabled: *enabled,
            }),
        })
        .collect();
    let index = draw_lines(ui, &lines, letters, platform)?;
    match &items[index] {
        MenuItem::Action { action, .. } => Some(*action),
        MenuItem::Separator => None,
    }
}

/// `ACCEL_KEY`: an entry shows no key when an enabled shortcut of the
/// window has it (Undo and Redo are the client's Edit menu keys).
fn without_window_keys(ctx: &egui::Context, mut items: Vec<MenuItem>) -> Vec<MenuItem> {
    let bound = crate::context_key::bound(ctx);
    for item in &mut items {
        if let MenuItem::Action {
            action, shortcut, ..
        } = item
        {
            let taken = match action {
                EditAction::Undo => bound.undo,
                EditAction::Redo => bound.redo,
                EditAction::Cut => bound.cut,
                EditAction::Copy => bound.copy,
                EditAction::Paste => bound.paste,
                EditAction::SelectAll => bound.select_all,
                EditAction::Delete => false,
            };
            if taken {
                *shortcut = None;
            }
        }
    }
    items
}
