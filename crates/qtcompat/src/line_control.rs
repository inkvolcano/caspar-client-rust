//! `QWidgetLineControl` (Qt 6.4), the editing engine inside `QLineEdit`:
//! text, cursor and selection, the undo history with its separators,
//! `maxLength`, a validator, read-only and password echo, and
//! `processKeyEvent`'s handling of every editing key.
//!
//! Ported from `qwidgetlinecontrol.cpp` function by function, so undo groups
//! the way Qt's does: typing is one step until the cursor moves (a click or an
//! arrow key starts a new step, a space does not), each word deletion is a
//! step, a paste is a step, and undoing a deleted selection selects it again.
//! The oracle `oracle/text_fields` records the real `QLineEdit` on the same
//! cases (`crates/caspar-common/tests/golden/text_fields/`).
//!
//! Input masks and completers are not ported: no field of the client uses one.
//! Positions count `char`s (see [`crate::text_boundary`]).

use crate::key_bindings::{matches, Key, Mods, Scheme, StandardKey};
use crate::text_boundary::{next_cursor_position, previous_cursor_position, CursorMode};

/// `QLineEdit::EchoMode`, the two the client uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EchoMode {
    /// The text is shown.
    #[default]
    Normal,
    /// Bullets are shown; copy, cut and word moves are refused.
    Password,
}

/// `QValidator::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Validity {
    /// Refused: the edit that made it is undone.
    Invalid,
    /// Could become acceptable with more typing.
    Intermediate,
    /// Acceptable as it stands.
    Acceptable,
}

/// A `QValidator::validate` that does not change the text (as
/// `QRegularExpressionValidator` and `QIntValidator` in range do not).
pub type Validator = Box<dyn Fn(&str) -> Validity + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum CommandType {
    Separator,
    Insert,
    Remove,
    Delete,
    RemoveSelection,
    DeleteSelection,
    SetSelection,
}

#[derive(Clone, Copy, Debug)]
struct Command {
    kind: CommandType,
    pos: i32,
    uc: char,
    sel_start: i32,
    sel_end: i32,
}

impl Command {
    fn new(kind: CommandType, pos: i32, uc: char, sel_start: i32, sel_end: i32) -> Self {
        Command {
            kind,
            pos,
            uc,
            sel_start,
            sel_end,
        }
    }
}

/// What a key press did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyOutcome {
    /// The field took the key (`event->accept()`); otherwise it goes on to
    /// the parent (Return, Tab, Esc, F-keys and unknown combinations).
    pub accepted: bool,
    /// Text to put on the clipboard (Copy, Cut, Ctrl+K on X11).
    pub copied: Option<String>,
    /// Return or Enter was pressed (`returnPressed`/`editingFinished` when
    /// the text is acceptable).
    pub return_pressed: bool,
}

/// A key press as the line control sees it.
#[derive(Clone, Debug)]
pub struct KeyPress<'a> {
    /// The key.
    pub key: Key,
    /// Its modifiers.
    pub mods: Mods,
    /// The text it types (`QKeyEvent::text`), if any.
    pub text: &'a str,
}

/// `QWidgetLineControl`.
pub struct LineControl {
    text: Vec<char>,
    cursor: i32,
    sel_start: i32,
    sel_end: i32,
    history: Vec<Command>,
    undo_state: i32,
    modified_state: i32,
    separator: bool,
    text_dirty: bool,
    valid_input: bool,
    max_length: i32,
    read_only: bool,
    echo: EchoMode,
    validator: Option<Validator>,
}

impl Default for LineControl {
    fn default() -> Self {
        Self::new("")
    }
}

impl std::fmt::Debug for LineControl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LineControl")
            .field("text", &self.text())
            .field("cursor", &self.cursor)
            .field("selection", &(self.sel_start, self.sel_end))
            .field("undo_state", &self.undo_state)
            .finish()
    }
}

impl LineControl {
    /// A control holding `text`, cursor at its end (`QLineEdit(text)`).
    pub fn new(text: &str) -> Self {
        let mut control = LineControl {
            text: Vec::new(),
            cursor: 0,
            sel_start: 0,
            sel_end: 0,
            history: Vec::new(),
            undo_state: 0,
            modified_state: 0,
            separator: false,
            text_dirty: false,
            valid_input: true,
            max_length: 32767,
            read_only: false,
            echo: EchoMode::Normal,
            validator: None,
        };
        control.set_text(text);
        control
    }

    // ---- state -------------------------------------------------------------

    /// The text.
    pub fn text(&self) -> String {
        self.text.iter().collect()
    }

    /// The text as `char`s.
    pub fn chars(&self) -> &[char] {
        &self.text
    }

    /// The cursor position.
    pub fn cursor(&self) -> usize {
        self.cursor.max(0) as usize
    }

    /// The other end of the selection, or the cursor when nothing is selected.
    pub fn anchor(&self) -> usize {
        if self.has_selected_text() {
            if self.cursor == self.sel_start {
                self.sel_end as usize
            } else {
                self.sel_start as usize
            }
        } else {
            self.cursor()
        }
    }

    /// `hasSelectedText`.
    pub fn has_selected_text(&self) -> bool {
        !self.text.is_empty() && self.sel_end > self.sel_start
    }

    /// `selectedText`.
    pub fn selected_text(&self) -> String {
        if self.has_selected_text() {
            let start = self.sel_start.max(0) as usize;
            let end = (self.sel_end as usize).min(self.text.len());
            self.text[start..end].iter().collect()
        } else {
            String::new()
        }
    }

    /// `allSelected`.
    pub fn all_selected(&self) -> bool {
        !self.text.is_empty() && self.sel_start == 0 && self.sel_end == self.text.len() as i32
    }

    /// `isReadOnly`.
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// `setReadOnly`.
    pub fn set_read_only(&mut self, read_only: bool) {
        self.read_only = read_only;
    }

    /// `echoMode`.
    pub fn echo_mode(&self) -> EchoMode {
        self.echo
    }

    /// `setEchoMode`.
    pub fn set_echo_mode(&mut self, mode: EchoMode) {
        self.echo = mode;
    }

    /// `maxLength` in UTF-16 units (Qt's default is 32767).
    pub fn max_length(&self) -> usize {
        self.max_length as usize
    }

    /// `setMaxLength`: cuts the text and clears the history, as Qt calls
    /// `setText(m_text)`.
    pub fn set_max_length(&mut self, max: usize) {
        self.max_length = max.min(i32::MAX as usize) as i32;
        let text = self.text();
        self.set_text(&text);
    }

    /// `setValidator`.
    pub fn set_validator(&mut self, validator: Option<Validator>) {
        self.validator = validator;
    }

    /// `hasAcceptableInput` (no validator: always).
    pub fn has_acceptable_input(&self) -> bool {
        match &self.validator {
            Some(v) => v(&self.text()) == Validity::Acceptable,
            None => true,
        }
    }

    /// `isUndoAvailable`: never when read-only; in password mode only to
    /// clear typed text.
    pub fn is_undo_available(&self) -> bool {
        !self.read_only
            && self.undo_state != 0
            && (self.echo == EchoMode::Normal
                || self.history[(self.undo_state - 1) as usize].kind == CommandType::Insert)
    }

    /// `isRedoAvailable`.
    pub fn is_redo_available(&self) -> bool {
        !self.read_only
            && self.echo == EchoMode::Normal
            && (self.undo_state as usize) < self.history.len()
    }

    /// `isModified`.
    pub fn is_modified(&self) -> bool {
        self.modified_state != self.undo_state
    }

    // ---- editing -----------------------------------------------------------

    /// `setText`: replaces the text, clears the history, cursor to the end.
    pub fn set_text(&mut self, text: &str) {
        self.internal_set_text(text, -1);
    }

    fn internal_set_text(&mut self, txt: &str, pos: i32) {
        self.internal_deselect();
        let old = self.text.clone();
        let mut units = 0;
        let max = self.max_length.max(0);
        let chars: Vec<char> = txt
            .chars()
            .take_while(|c| {
                units += c.len_utf16() as i32;
                units <= max
            })
            .collect();
        self.text = chars;
        self.history.clear();
        self.modified_state = 0;
        self.undo_state = 0;
        self.cursor = if pos < 0 || pos > self.text.len() as i32 {
            self.text.len() as i32
        } else {
            pos
        };
        self.text_dirty = old != self.text;
        self.finish_change(-1);
    }

    fn internal_deselect(&mut self) {
        self.sel_start = 0;
        self.sel_end = 0;
    }

    fn separate(&mut self) {
        self.separator = true;
    }

    fn add_command(&mut self, cmd: Command) {
        self.history.truncate(self.undo_state as usize);
        if self.separator
            && self.undo_state != 0
            && self.history[(self.undo_state - 1) as usize].kind != CommandType::Separator
        {
            self.history.push(Command::new(
                CommandType::Separator,
                self.cursor,
                '\0',
                self.sel_start,
                self.sel_end,
            ));
        }
        self.separator = false;
        self.history.push(cmd);
        self.undo_state = self.history.len() as i32;
    }

    fn internal_insert(&mut self, s: &[char]) {
        if self.has_selected_text() {
            self.add_command(Command::new(
                CommandType::SetSelection,
                self.cursor,
                '\0',
                self.sel_start,
                self.sel_end,
            ));
        }
        // maxLength counts UTF-16 units, as QString::size does; a character
        // outside the BMP that would only half fit is left out.
        let remaining = self.max_length - utf16_len(&self.text) as i32;
        if remaining != 0 {
            let mut units = 0;
            let take = s
                .iter()
                .take_while(|c| {
                    units += c.len_utf16() as i32;
                    units <= remaining
                })
                .count();
            let at = self.cursor as usize;
            self.text.splice(at..at, s[..take].iter().copied());
            for &c in &s[..take] {
                // `addCommand(Command(Insert, m_cursor++, ...))`: the cursor
                // has moved on before addCommand stamps a separator with it.
                let pos = self.cursor;
                self.cursor += 1;
                self.add_command(Command::new(CommandType::Insert, pos, c, -1, -1));
            }
            self.text_dirty = true;
        }
    }

    fn internal_delete(&mut self, was_backspace: bool) {
        if (self.cursor as usize) < self.text.len() {
            if self.has_selected_text() {
                self.add_command(Command::new(
                    CommandType::SetSelection,
                    self.cursor,
                    '\0',
                    self.sel_start,
                    self.sel_end,
                ));
            }
            let kind = if was_backspace {
                CommandType::Remove
            } else {
                CommandType::Delete
            };
            let c = self.text[self.cursor as usize];
            self.add_command(Command::new(kind, self.cursor, c, -1, -1));
            self.text.remove(self.cursor as usize);
            self.text_dirty = true;
        }
    }

    fn remove_selected_text(&mut self) {
        if self.sel_start < self.sel_end && self.sel_end <= self.text.len() as i32 {
            self.separate();
            self.add_command(Command::new(
                CommandType::SetSelection,
                self.cursor,
                '\0',
                self.sel_start,
                self.sel_end,
            ));
            if self.sel_start <= self.cursor && self.cursor < self.sel_end {
                let mut i = self.cursor;
                while i >= self.sel_start {
                    let c = self.text[i as usize];
                    self.add_command(Command::new(CommandType::DeleteSelection, i, c, -1, 1));
                    i -= 1;
                }
                let mut i = self.sel_end - 1;
                while i > self.cursor {
                    let c = self.text[i as usize];
                    let pos = i - self.cursor + self.sel_start - 1;
                    self.add_command(Command::new(CommandType::DeleteSelection, pos, c, -1, -1));
                    i -= 1;
                }
            } else {
                let mut i = self.sel_end - 1;
                while i >= self.sel_start {
                    let c = self.text[i as usize];
                    self.add_command(Command::new(CommandType::RemoveSelection, i, c, -1, -1));
                    i -= 1;
                }
            }
            self.text
                .drain(self.sel_start as usize..self.sel_end as usize);
            if self.cursor > self.sel_start {
                self.cursor -= self.cursor.min(self.sel_end) - self.sel_start;
            }
            self.internal_deselect();
            self.text_dirty = true;
        }
    }

    fn finish_change(&mut self, validate_from_state: i32) -> bool {
        if self.text_dirty {
            let was_valid = self.valid_input;
            self.valid_input = true;
            if let Some(v) = &self.validator {
                self.valid_input = v(&self.text()) != Validity::Invalid;
            }
            if validate_from_state >= 0 && was_valid && !self.valid_input {
                self.internal_undo(validate_from_state);
                self.history.truncate(self.undo_state as usize);
                if self.modified_state > self.undo_state {
                    self.modified_state = -1;
                }
                self.valid_input = true;
                self.text_dirty = false;
            }
            self.text_dirty = false;
        }
        true
    }

    fn internal_undo(&mut self, until: i32) {
        if !self.is_undo_available() {
            return;
        }
        self.internal_deselect();
        while self.undo_state != 0 && self.undo_state > until {
            self.undo_state -= 1;
            let cmd = self.history[self.undo_state as usize];
            match cmd.kind {
                CommandType::Insert => {
                    self.text.remove(cmd.pos as usize);
                    self.cursor = cmd.pos;
                }
                CommandType::SetSelection => {
                    self.sel_start = cmd.sel_start;
                    self.sel_end = cmd.sel_end;
                    self.cursor = cmd.pos;
                }
                CommandType::Remove | CommandType::RemoveSelection => {
                    self.text.insert(cmd.pos as usize, cmd.uc);
                    self.cursor = cmd.pos + 1;
                }
                CommandType::Delete | CommandType::DeleteSelection => {
                    self.text.insert(cmd.pos as usize, cmd.uc);
                    self.cursor = cmd.pos;
                }
                CommandType::Separator => continue,
            }
            if until < 0 && self.undo_state != 0 {
                let next = self.history[(self.undo_state - 1) as usize];
                if next.kind != cmd.kind
                    && next.kind < CommandType::RemoveSelection
                    && (cmd.kind < CommandType::RemoveSelection
                        || next.kind == CommandType::Separator)
                {
                    break;
                }
            }
        }
        self.clamp_to_text();
        self.text_dirty = true;
    }

    fn internal_redo(&mut self) {
        if !self.is_redo_available() {
            return;
        }
        self.internal_deselect();
        while (self.undo_state as usize) < self.history.len() {
            let cmd = self.history[self.undo_state as usize];
            self.undo_state += 1;
            match cmd.kind {
                CommandType::Insert => {
                    self.text.insert(cmd.pos as usize, cmd.uc);
                    self.cursor = cmd.pos + 1;
                }
                CommandType::SetSelection | CommandType::Separator => {
                    self.sel_start = cmd.sel_start;
                    self.sel_end = cmd.sel_end;
                    self.cursor = cmd.pos;
                }
                CommandType::Remove
                | CommandType::Delete
                | CommandType::RemoveSelection
                | CommandType::DeleteSelection => {
                    self.text.remove(cmd.pos as usize);
                    self.sel_start = cmd.sel_start;
                    self.sel_end = cmd.sel_end;
                    self.cursor = cmd.pos;
                }
            }
            if (self.undo_state as usize) < self.history.len() {
                let next = self.history[self.undo_state as usize];
                if next.kind != cmd.kind
                    && cmd.kind < CommandType::RemoveSelection
                    && next.kind != CommandType::Separator
                    && (next.kind < CommandType::RemoveSelection
                        || cmd.kind == CommandType::Separator)
                {
                    break;
                }
            }
        }
        self.clamp_to_text();
        self.text_dirty = true;
    }

    /// Keeps the cursor and the selection inside the text after a redo or an
    /// undo. Qt can leave them past the end: a separator records the cursor
    /// after `Command(Insert, m_cursor++, ..)` already moved it, so redoing a
    /// paste ends one past the text, where Qt's next insert pads the string
    /// (difference qtcompat/line-control-redo-cursor-clamped).
    fn clamp_to_text(&mut self) {
        let len = self.text.len() as i32;
        self.cursor = self.cursor.clamp(0, len);
        if self.sel_start < 0 || self.sel_end > len || self.sel_start >= self.sel_end {
            self.sel_start = 0;
            self.sel_end = 0;
        }
    }

    /// `insert`: replaces the selection with `text` (cut to `maxLength`),
    /// undone if the validator refuses the result.
    pub fn insert(&mut self, text: &str) {
        let prior = self.undo_state;
        self.remove_selected_text();
        let chars: Vec<char> = text.chars().collect();
        self.internal_insert(&chars);
        self.finish_change(prior);
    }

    /// `backspace`.
    pub fn backspace(&mut self) {
        let prior = self.undo_state;
        if self.has_selected_text() {
            self.remove_selected_text();
        } else if self.cursor != 0 {
            self.cursor -= 1;
            self.internal_delete(true);
        }
        self.finish_change(prior);
    }

    /// `del`.
    pub fn del(&mut self) {
        let prior = self.undo_state;
        if self.has_selected_text() {
            self.remove_selected_text();
        } else {
            let n =
                next_cursor_position(&self.text, self.cursor as usize, CursorMode::SkipCharacters)
                    as i32
                    - self.cursor;
            for _ in 0..n {
                self.internal_delete(false);
            }
        }
        self.finish_change(prior);
    }

    /// `clear` (what undo does in password mode).
    pub fn clear(&mut self) {
        let prior = self.undo_state;
        self.sel_start = 0;
        self.sel_end = self.text.len() as i32;
        self.remove_selected_text();
        self.separate();
        self.finish_change(prior);
    }

    /// `undo`.
    pub fn undo(&mut self) {
        if self.echo == EchoMode::Normal {
            self.internal_undo(-1);
            self.finish_change(-1);
        } else {
            self.clear();
        }
    }

    /// `redo`.
    pub fn redo(&mut self) {
        self.internal_redo();
        self.finish_change(-1);
    }

    /// `_q_deleteSelected` (the context menu's Delete).
    pub fn delete_selected(&mut self) {
        if !self.has_selected_text() {
            return;
        }
        let prior = self.undo_state;
        self.remove_selected_text();
        self.separate();
        self.finish_change(prior);
    }

    /// An input method starting a composition over a selection
    /// (`processInputMethodEvent`): the selection goes without a separator,
    /// so the committed text and the removal undo as one step.
    pub fn remove_selection_for_input(&mut self) {
        if !self.has_selected_text() {
            return;
        }
        let prior = self.undo_state;
        self.remove_selected_text();
        self.finish_change(prior);
    }

    /// `copy`: the selected text, unless it is a password.
    pub fn copy(&self) -> Option<String> {
        let t = self.selected_text();
        (!t.is_empty() && self.echo == EchoMode::Normal).then_some(t)
    }

    /// `cut` as `QLineEdit::cut`: copy, then delete the selection.
    pub fn cut(&mut self) -> Option<String> {
        let copied = self.copy();
        if copied.is_some() {
            self.del();
        }
        copied
    }

    /// `paste` with the clipboard's text: one undo step of its own.
    pub fn paste(&mut self, clip: &str) {
        if !clip.is_empty() || self.has_selected_text() {
            self.separate();
            self.insert(clip);
            self.separate();
        }
    }

    // ---- cursor ------------------------------------------------------------

    /// `moveCursor`: to `pos`, extending the selection when `mark`.
    pub fn move_cursor(&mut self, pos: usize, mark: bool) {
        let pos = (pos.min(self.text.len())) as i32;
        if pos != self.cursor {
            self.separate();
        }
        if mark {
            let anchor = if self.sel_end > self.sel_start && self.cursor == self.sel_start {
                self.sel_end
            } else if self.sel_end > self.sel_start && self.cursor == self.sel_end {
                self.sel_start
            } else {
                self.cursor
            };
            self.sel_start = anchor.min(pos);
            self.sel_end = anchor.max(pos);
        } else {
            self.internal_deselect();
        }
        self.cursor = pos;
    }

    /// `home`.
    pub fn home(&mut self, mark: bool) {
        self.move_cursor(0, mark);
    }

    /// `end`.
    pub fn end(&mut self, mark: bool) {
        self.move_cursor(self.text.len(), mark);
    }

    /// `cursorForward` by `steps` grapheme clusters (negative: back).
    pub fn cursor_forward(&mut self, mark: bool, steps: i32) {
        let mut c = self.cursor as usize;
        if steps > 0 {
            for _ in 0..steps {
                c = next_cursor_position(&self.text, c, CursorMode::SkipCharacters);
            }
        } else {
            for _ in 0..(-steps) {
                c = previous_cursor_position(&self.text, c, CursorMode::SkipCharacters);
            }
        }
        self.move_cursor(c, mark);
    }

    /// `cursorWordForward`.
    pub fn cursor_word_forward(&mut self, mark: bool) {
        let p = next_cursor_position(&self.text, self.cursor as usize, CursorMode::SkipWords);
        self.move_cursor(p, mark);
    }

    /// `cursorWordBackward`.
    pub fn cursor_word_backward(&mut self, mark: bool) {
        let p = previous_cursor_position(&self.text, self.cursor as usize, CursorMode::SkipWords);
        self.move_cursor(p, mark);
    }

    /// `selectAll`.
    pub fn select_all(&mut self) {
        self.sel_start = 0;
        self.sel_end = 0;
        self.cursor = 0;
        self.move_cursor(self.text.len(), true);
    }

    /// `setSelection(start, length)`: cursor at the far end.
    pub fn set_selection(&mut self, start: usize, length: i32) {
        let start = start.min(self.text.len()) as i32;
        if length > 0 {
            self.sel_start = start;
            self.sel_end = (start + length).min(self.text.len() as i32);
            self.cursor = self.sel_end;
        } else if length < 0 {
            self.sel_start = (start + length).max(0);
            self.sel_end = start;
            self.cursor = self.sel_start;
        } else {
            self.sel_start = 0;
            self.sel_end = 0;
            self.cursor = start;
        }
    }

    /// `selectWordAtPos`: what a double click on the character at `pos` does
    /// (`QLineEdit` selects everything in password mode instead).
    pub fn select_word_at_pos(&mut self, pos: usize) {
        let pos = pos.min(self.text.len());
        let mut next = pos + 1;
        if next > self.text.len() {
            next -= 1;
        }
        let c = previous_cursor_position(&self.text, next, CursorMode::SkipWords);
        self.move_cursor(c, false);
        let mut end = next_cursor_position(&self.text, c, CursorMode::SkipWords);
        while end > pos && crate::qchar::is_space(self.text[end - 1]) {
            end -= 1;
        }
        self.move_cursor(end, true);
    }

    /// `QLineEdit::mouseDoubleClickEvent` at character `pos`.
    pub fn double_click(&mut self, pos: usize) {
        if self.echo == EchoMode::Normal {
            self.select_word_at_pos(pos);
        } else {
            self.select_all();
        }
    }

    // ---- keys --------------------------------------------------------------

    /// `QLineEdit::keyPressEvent` → `QWidgetLineControl::processKeyEvent` on
    /// `scheme`'s bindings. `clipboard` is the clipboard's text for Paste.
    pub fn process_key(
        &mut self,
        scheme: Scheme,
        press: &KeyPress<'_>,
        clipboard: Option<&str>,
    ) -> KeyOutcome {
        let is = |k: StandardKey| matches(scheme, k, press.key, press.mods);
        let mut out = KeyOutcome {
            accepted: true,
            ..KeyOutcome::default()
        };
        if matches!(press.key, Key::Return | Key::Enter) {
            out.accepted = false;
            out.return_pressed = true;
            return out;
        }
        let mut unknown = false;
        let normal = self.echo == EchoMode::Normal;
        let windows = scheme == Scheme::Windows;
        if is(StandardKey::Undo) {
            if !self.read_only {
                self.undo();
            }
        } else if is(StandardKey::Redo) {
            if !self.read_only {
                self.redo();
            }
        } else if is(StandardKey::SelectAll) {
            self.select_all();
        } else if is(StandardKey::Copy) {
            out.copied = self.copy();
        } else if is(StandardKey::Paste) {
            if !self.read_only {
                if let Some(clip) = clipboard {
                    self.paste(clip);
                }
            }
        } else if is(StandardKey::Cut) {
            if !self.read_only && self.has_selected_text() {
                out.copied = self.copy();
                self.del();
            }
        } else if is(StandardKey::DeleteEndOfLine) {
            if !self.read_only {
                let len = self.text.len() as i32 - self.cursor;
                self.set_selection(self.cursor as usize, len);
                out.copied = self.copy();
                self.del();
            }
        } else if is(StandardKey::MoveToStartOfLine) || is(StandardKey::MoveToStartOfBlock) {
            self.home(false);
        } else if is(StandardKey::MoveToEndOfLine) || is(StandardKey::MoveToEndOfBlock) {
            self.end(false);
        } else if is(StandardKey::SelectStartOfLine) || is(StandardKey::SelectStartOfBlock) {
            self.home(true);
        } else if is(StandardKey::SelectEndOfLine) || is(StandardKey::SelectEndOfBlock) {
            self.end(true);
        } else if is(StandardKey::MoveToNextChar) {
            if self.has_selected_text() && !windows {
                self.move_cursor(self.sel_end as usize, false);
            } else {
                self.cursor_forward(false, 1);
            }
        } else if is(StandardKey::SelectNextChar) {
            self.cursor_forward(true, 1);
        } else if is(StandardKey::MoveToPreviousChar) {
            if self.has_selected_text() && !windows {
                self.move_cursor(self.sel_start as usize, false);
            } else {
                self.cursor_forward(false, -1);
            }
        } else if is(StandardKey::SelectPreviousChar) {
            self.cursor_forward(true, -1);
        } else if is(StandardKey::MoveToNextWord) {
            if normal {
                self.cursor_word_forward(false);
            } else {
                self.end(false);
            }
        } else if is(StandardKey::MoveToPreviousWord) {
            if normal {
                self.cursor_word_backward(false);
            } else if !self.read_only {
                self.home(false);
            }
        } else if is(StandardKey::SelectNextWord) {
            if normal {
                self.cursor_word_forward(true);
            } else {
                self.end(true);
            }
        } else if is(StandardKey::SelectPreviousWord) {
            if normal {
                self.cursor_word_backward(true);
            } else {
                self.home(true);
            }
        } else if is(StandardKey::Delete) {
            if !self.read_only {
                self.del();
            }
        } else if is(StandardKey::DeleteEndOfWord) {
            if !self.read_only {
                self.cursor_word_forward(true);
                self.del();
            }
        } else if is(StandardKey::DeleteStartOfWord) {
            if !self.read_only {
                self.cursor_word_backward(true);
                if self.has_selected_text() {
                    self.del();
                }
            }
        } else if is(StandardKey::DeleteCompleteLine) {
            if !self.read_only {
                self.set_selection(0, self.text.len() as i32);
                out.copied = self.copy();
                self.del();
            }
        } else {
            let mut handled = false;
            if scheme == Scheme::Mac && matches!(press.key, Key::Up | Key::Down) {
                let m = press.mods;
                let up = press.key == Key::Up;
                if m.shift {
                    let others = (m.ctrl as u8) + (m.alt as u8) + (m.meta as u8);
                    if others == 0 || (others == 1 && !m.meta) {
                        if up {
                            self.home(true)
                        } else {
                            self.end(true)
                        }
                    }
                } else if !m.shift && !m.meta && !(m.ctrl && m.alt) {
                    if up {
                        self.home(false)
                    } else {
                        self.end(false)
                    }
                }
                handled = true;
            }
            if press.mods.ctrl {
                if press.key == Key::Backspace {
                    if !self.read_only {
                        self.cursor_word_backward(true);
                        self.del();
                    }
                } else if !handled {
                    unknown = true;
                }
            } else if press.key == Key::Backspace {
                if !self.read_only {
                    self.backspace();
                }
            } else if !handled {
                unknown = true;
            }
        }
        if unknown && !self.read_only && is_acceptable_input(press, false) {
            self.insert(press.text);
            return out;
        }
        out.accepted = !unknown;
        out
    }
}

fn utf16_len(text: &[char]) -> usize {
    text.iter().map(|c| c.len_utf16()).sum()
}

/// `QInputControl::isAcceptableInput` for a key press. `text_edit` is
/// true for multi-line fields, which also take a Tab.
pub fn is_acceptable_input(press: &KeyPress<'_>, text_edit: bool) -> bool {
    let Some(first) = press.text.chars().next() else {
        return false;
    };
    // Formatting characters (ZWNJ, ZWJ, RLM, ...): QChar::Other_Format.
    if matches!(first as u32, 0xAD | 0x600..=0x605 | 0x61C | 0x6DD | 0x70F | 0x180E
        | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F | 0xFEFF
        | 0xFFF9..=0xFFFB)
    {
        return true;
    }
    let m = press.mods;
    if m.ctrl && !m.alt && !m.meta {
        return false;
    }
    if text_edit && first == '\t' {
        return true;
    }
    // QChar::isPrint: not a control, separator line/paragraph or surrogate.
    !first.is_control() && first != '\u{2028}' && first != '\u{2029}'
}
