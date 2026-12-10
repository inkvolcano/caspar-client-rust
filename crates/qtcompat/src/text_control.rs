//! The editing engine of `QPlainTextEdit` and a plain-text `QTextEdit`
//! (Qt 6.4's `QWidgetTextControl` over a `QTextDocument`): cursor moves,
//! word deletion, Tab, and the document's undo stack, which merges commands
//! the way `QTextDocumentPrivate::appendUndoItem` and
//! `QTextUndoCommand::tryMerge` do. Typing runs merge into one step whatever
//! the cursor did between them, as long as each run continues where the last
//! one ended; a new paragraph (Return) is a step of its own; a run of
//! Backspaces or Deletes is one step; replacing a selection is one step with
//! the typing that follows it.
//!
//! Moves that depend on the laid-out lines (Up, Down, Page Up/Down, Home and
//! End on a wrapped line) are left to the view; [`TextControl::set_cursor`]
//! takes their result. Positions count `char`s; `\n` separates paragraphs and
//! counts one, as in `toPlainText`.

use crate::key_bindings::{matches, Key, Scheme, StandardKey};
use crate::line_control::{is_acceptable_input, KeyOutcome, KeyPress};
use crate::text_boundary::{next_cursor_position, previous_cursor_position, CursorMode};

/// `QChar::LineSeparator`, what Shift+Return inserts.
const LINE_SEPARATOR: char = '\u{2028}';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Inserted,
    Removed,
    BlockInserted,
    BlockRemoved,
}

#[derive(Clone, Debug)]
struct UndoCommand {
    kind: Kind,
    pos: usize,
    str_pos: u32,
    text: Vec<char>,
    block_part: bool,
    block_end: bool,
}

impl UndoCommand {
    fn len(&self) -> usize {
        self.text.len()
    }

    /// `QTextUndoCommand::tryMerge`.
    fn try_merge(&mut self, other: &UndoCommand) -> bool {
        if self.kind != other.kind {
            return false;
        }
        if self.kind == Kind::Inserted
            && self.pos + self.len() == other.pos
            && self.str_pos + self.len() as u32 == other.str_pos
        {
            self.text.extend_from_slice(&other.text);
            return true;
        }
        if self.kind == Kind::Removed
            && self.pos == other.pos
            && self.str_pos + self.len() as u32 == other.str_pos
        {
            self.text.extend_from_slice(&other.text);
            return true;
        }
        if self.kind == Kind::Removed
            && other.pos + other.len() == self.pos
            && other.str_pos + other.len() as u32 == self.str_pos
        {
            let mut text = other.text.clone();
            text.extend_from_slice(&self.text);
            let (block_part, block_end) = (other.block_part, other.block_end);
            *self = UndoCommand {
                text,
                block_part,
                block_end,
                ..other.clone()
            };
            return true;
        }
        false
    }
}

/// A plain-text document with one cursor, edited as `QWidgetTextControl`
/// edits it.
#[derive(Clone, Debug)]
pub struct TextControl {
    chars: Vec<char>,
    str_pos: Vec<u32>,
    next_str_pos: u32,
    position: usize,
    anchor: usize,
    undo_stack: Vec<UndoCommand>,
    undo_state: usize,
    modified_state: i64,
    edit_block: u32,
    modified_at_block: bool,
    read_only: bool,
    keyboard_selectable: bool,
    tab_changes_focus: bool,
}

impl Default for TextControl {
    fn default() -> Self {
        Self::new("")
    }
}

impl TextControl {
    /// A document holding `text` (`setPlainText`), cursor at the start.
    pub fn new(text: &str) -> Self {
        let mut c = TextControl {
            chars: Vec::new(),
            str_pos: Vec::new(),
            next_str_pos: 0,
            position: 0,
            anchor: 0,
            undo_stack: Vec::new(),
            undo_state: 0,
            modified_state: 0,
            edit_block: 0,
            modified_at_block: false,
            read_only: false,
            keyboard_selectable: true,
            tab_changes_focus: false,
        };
        c.set_text(text);
        c
    }

    /// `setPlainText`: new text, empty history, cursor at the start.
    pub fn set_text(&mut self, text: &str) {
        self.chars = text
            .chars()
            .map(|c| if c == '\r' { '\n' } else { c })
            .collect();
        self.str_pos = (0..self.chars.len() as u32)
            .map(|i| self.next_str_pos + i)
            .collect();
        self.next_str_pos += self.chars.len() as u32;
        self.undo_stack.clear();
        self.undo_state = 0;
        self.modified_state = 0;
        self.position = 0;
        self.anchor = 0;
    }

    /// `toPlainText` (line separators become `\n`).
    pub fn text(&self) -> String {
        self.chars
            .iter()
            .map(|&c| if c == LINE_SEPARATOR { '\n' } else { c })
            .collect()
    }

    /// The cursor position.
    pub fn position(&self) -> usize {
        self.position
    }

    /// The selection's other end (the position when nothing is selected).
    pub fn anchor(&self) -> usize {
        self.anchor
    }

    /// Moves the cursor (and the anchor unless `keep_anchor`), as a click,
    /// a drag or a move by the view does.
    pub fn set_cursor(&mut self, position: usize, keep_anchor: bool) {
        self.position = position.min(self.chars.len());
        if !keep_anchor {
            self.anchor = self.position;
        }
        self.anchor = self.anchor.min(self.chars.len());
    }

    /// `hasSelection`.
    pub fn has_selection(&self) -> bool {
        self.position != self.anchor
    }

    fn selection(&self) -> (usize, usize) {
        (
            self.position.min(self.anchor),
            self.position.max(self.anchor),
        )
    }

    /// `selectedText` as plain text.
    pub fn selected_text(&self) -> String {
        let (a, b) = self.selection();
        self.chars[a..b]
            .iter()
            .map(|&c| if c == LINE_SEPARATOR { '\n' } else { c })
            .collect()
    }

    /// `setReadOnly`: Qt's read-only text fields are selectable by mouse only
    /// (`Qt::TextSelectableByMouse`), so keys do not move the cursor.
    pub fn set_read_only(&mut self, read_only: bool) {
        self.read_only = read_only;
        self.keyboard_selectable = !read_only;
    }

    /// `isReadOnly`.
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// `setTabChangesFocus`.
    pub fn set_tab_changes_focus(&mut self, on: bool) {
        self.tab_changes_focus = on;
    }

    /// `tabChangesFocus`.
    pub fn tab_changes_focus(&self) -> bool {
        self.tab_changes_focus
    }

    /// `isUndoAvailable`.
    pub fn is_undo_available(&self) -> bool {
        self.undo_state > 0
    }

    /// `isRedoAvailable`.
    pub fn is_redo_available(&self) -> bool {
        self.undo_state < self.undo_stack.len()
    }

    fn modified(&self) -> bool {
        self.modified_state != self.undo_state as i64
    }

    // ---- the document --------------------------------------------------------

    fn begin_edit_block(&mut self) {
        if self.edit_block == 0 {
            self.modified_at_block = self.modified();
        }
        self.edit_block += 1;
    }

    fn end_edit_block(&mut self) {
        self.edit_block -= 1;
        if self.edit_block > 0 {
            return;
        }
        if self.undo_state > 0 && self.undo_stack[self.undo_state - 1].block_part {
            self.undo_stack[self.undo_state - 1].block_end = true;
        }
    }

    fn append_undo_item(&mut self, c: UndoCommand) {
        if self.undo_state < self.undo_stack.len() {
            self.undo_stack.truncate(self.undo_state);
            if self.modified_state > self.undo_state as i64 {
                self.modified_state = -1;
            }
        }
        let modified = if self.edit_block > 0 {
            self.modified_at_block
        } else {
            self.modified()
        };
        if !self.undo_stack.is_empty() && modified && self.undo_state > 0 {
            let last = &self.undo_stack[self.undo_state - 1];
            let can = (last.block_part && c.block_part && !last.block_end)
                || (!c.block_part && !last.block_part)
                || (c.kind == Kind::Inserted
                    && last.kind == c.kind
                    && last.block_part
                    && !c.block_part);
            if can && self.undo_stack[self.undo_state - 1].try_merge(&c) {
                return;
            }
        }
        if self.modified_state > self.undo_state as i64 {
            self.modified_state = -1;
        }
        self.undo_stack.push(c);
        self.undo_state += 1;
    }

    /// Inserts `text` at `pos` (paragraph separators as block commands).
    fn insert_at(&mut self, pos: usize, text: &[char]) {
        let mut pos = pos;
        let mut run: Vec<char> = Vec::new();
        let flush = |this: &mut Self, pos: &mut usize, run: &mut Vec<char>| {
            if run.is_empty() {
                return;
            }
            let start = this.next_str_pos;
            this.next_str_pos += run.len() as u32;
            let at = *pos;
            this.chars.splice(at..at, run.iter().copied());
            this.str_pos
                .splice(at..at, (0..run.len() as u32).map(|i| start + i));
            let c = UndoCommand {
                kind: Kind::Inserted,
                pos: at,
                str_pos: start,
                text: std::mem::take(run),
                block_part: this.edit_block > 0,
                block_end: false,
            };
            *pos += c.len();
            this.append_undo_item(c);
        };
        for &ch in text {
            if ch == '\n' {
                flush(self, &mut pos, &mut run);
                let sp = self.next_str_pos;
                self.next_str_pos += 1;
                self.chars.insert(pos, '\n');
                self.str_pos.insert(pos, sp);
                self.append_undo_item(UndoCommand {
                    kind: Kind::BlockInserted,
                    pos,
                    str_pos: sp,
                    text: vec!['\n'],
                    block_part: self.edit_block > 0,
                    block_end: false,
                });
                pos += 1;
            } else {
                run.push(ch);
            }
        }
        flush(self, &mut pos, &mut run);
    }

    /// Removes `from..to`, one command per run of contiguous buffer text.
    fn remove_range(&mut self, from: usize, to: usize) {
        let mut remaining = to.saturating_sub(from);
        while remaining > 0 {
            let first = self.chars[from];
            let mut n = 1;
            if first != '\n' {
                while n < remaining
                    && self.chars[from + n] != '\n'
                    && self.str_pos[from + n] == self.str_pos[from + n - 1] + 1
                {
                    n += 1;
                }
            }
            let text: Vec<char> = self.chars.drain(from..from + n).collect();
            let sps: Vec<u32> = self.str_pos.drain(from..from + n).collect();
            self.append_undo_item(UndoCommand {
                kind: if first == '\n' {
                    Kind::BlockRemoved
                } else {
                    Kind::Removed
                },
                pos: from,
                str_pos: sps[0],
                text,
                block_part: self.edit_block > 0,
                block_end: false,
            });
            remaining -= n;
        }
    }

    fn remove_selected(&mut self) {
        if !self.has_selection() {
            return;
        }
        let (a, b) = self.selection();
        self.begin_edit_block();
        self.remove_range(a, b);
        self.end_edit_block();
        self.position = a;
        self.anchor = a;
    }

    /// `QTextCursor::insertText`: replaces the selection with `text`.
    pub fn insert_text(&mut self, text: &str) {
        let chars: Vec<char> = text
            .chars()
            .map(|c| if c == '\r' { '\n' } else { c })
            .collect();
        let mut block = false;
        if self.has_selection() {
            block = true;
            self.begin_edit_block();
            let (a, b) = self.selection();
            self.remove_range(a, b);
            self.position = a;
            self.anchor = a;
        }
        if chars.contains(&'\n') && !block {
            block = true;
            self.begin_edit_block();
        }
        let at = self.position;
        self.insert_at(at, &chars);
        self.position = at + chars.len();
        self.anchor = self.position;
        if block {
            self.end_edit_block();
        }
    }

    /// `QTextCursor::insertBlock` (Return).
    pub fn insert_block(&mut self) {
        self.begin_edit_block();
        if self.has_selection() {
            let (a, b) = self.selection();
            self.remove_range(a, b);
            self.position = a;
        }
        let at = self.position;
        self.insert_at(at, &['\n']);
        self.position = at + 1;
        self.anchor = self.position;
        self.end_edit_block();
    }

    /// `QTextCursor::deleteChar` (Delete).
    pub fn delete_char(&mut self) {
        if self.has_selection() {
            self.remove_selected();
            return;
        }
        if self.position >= self.chars.len() {
            return;
        }
        let next = self.next_char_position(self.position);
        self.remove_range(self.position, next);
        self.anchor = self.position;
    }

    /// `QTextCursor::deletePreviousChar` (Backspace): one `char`, not a
    /// whole grapheme cluster.
    pub fn delete_previous_char(&mut self) {
        if self.has_selection() {
            self.remove_selected();
            return;
        }
        if self.position == 0 {
            return;
        }
        let p = self.position - 1;
        self.remove_range(p, p + 1);
        self.position = p;
        self.anchor = p;
    }

    /// `removeSelectedText` (the context menu's Delete).
    pub fn remove_selected_text(&mut self) {
        self.remove_selected();
    }

    /// `QTextDocumentPrivate::undoRedo`.
    fn undo_redo(&mut self, undo: bool) -> Option<usize> {
        if (undo && self.undo_state == 0) || (!undo && self.undo_state == self.undo_stack.len()) {
            return None;
        }
        let mut edit_pos: i64 = -1;
        let mut edit_len: i64 = -1;
        loop {
            if undo {
                self.undo_state -= 1;
            }
            let idx = self.undo_state;
            let c = self.undo_stack[idx].clone();
            match c.kind {
                Kind::Inserted | Kind::BlockInserted => {
                    self.chars.drain(c.pos..c.pos + c.len());
                    self.str_pos.drain(c.pos..c.pos + c.len());
                    self.undo_stack[idx].kind = if c.kind == Kind::Inserted {
                        Kind::Removed
                    } else {
                        Kind::BlockRemoved
                    };
                    edit_pos = c.pos as i64;
                    edit_len = 0;
                }
                Kind::Removed | Kind::BlockRemoved => {
                    self.chars.splice(c.pos..c.pos, c.text.iter().copied());
                    self.str_pos
                        .splice(c.pos..c.pos, (0..c.len() as u32).map(|i| c.str_pos + i));
                    self.undo_stack[idx].kind = if c.kind == Kind::Removed {
                        Kind::Inserted
                    } else {
                        Kind::BlockInserted
                    };
                    if edit_pos != c.pos as i64 {
                        edit_len = 0;
                    }
                    edit_pos = c.pos as i64;
                    edit_len += c.len() as i64;
                }
            }
            if !undo {
                self.undo_state += 1;
            }
            let s = self.undo_state;
            let in_block = s > 0
                && s < self.undo_stack.len()
                && self.undo_stack[s].block_part
                && self.undo_stack[s - 1].block_part
                && !self.undo_stack[s - 1].block_end;
            if !in_block {
                break;
            }
        }
        (edit_pos >= 0).then(|| (edit_pos + edit_len) as usize)
    }

    /// `QTextDocument::undo(cursor)`.
    pub fn undo(&mut self) {
        if let Some(p) = self.undo_redo(true) {
            self.position = p.min(self.chars.len());
            self.anchor = self.position;
        }
    }

    /// `QTextDocument::redo(cursor)`.
    pub fn redo(&mut self) {
        if let Some(p) = self.undo_redo(false) {
            self.position = p.min(self.chars.len());
            self.anchor = self.position;
        }
    }

    /// `selectAll`.
    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.position = self.chars.len();
    }

    /// The text to put on the clipboard for Copy (none without a selection).
    pub fn copy(&self) -> Option<String> {
        self.has_selection().then(|| self.selected_text())
    }

    /// `cut`.
    pub fn cut(&mut self) -> Option<String> {
        if self.read_only || !self.has_selection() {
            return None;
        }
        let t = self.copy();
        self.remove_selected();
        t
    }

    /// `paste` with the clipboard's text.
    pub fn paste(&mut self, clip: &str) {
        if self.read_only || clip.is_empty() {
            return;
        }
        self.insert_text(clip);
    }

    // ---- positions -------------------------------------------------------------

    fn block_bounds(&self, pos: usize) -> (usize, usize) {
        let start = self.chars[..pos]
            .iter()
            .rposition(|&c| c == '\n')
            .map_or(0, |i| i + 1);
        let end = self.chars[pos..]
            .iter()
            .position(|&c| c == '\n')
            .map_or(self.chars.len(), |i| pos + i);
        (start, end)
    }

    fn next_char_position(&self, pos: usize) -> usize {
        let (start, end) = self.block_bounds(pos);
        if pos >= end {
            return (pos + 1).min(self.chars.len());
        }
        start
            + next_cursor_position(
                &self.chars[start..end],
                pos - start,
                CursorMode::SkipCharacters,
            )
    }

    fn previous_char_position(&self, pos: usize) -> usize {
        let (start, end) = self.block_bounds(pos);
        if pos <= start {
            return pos.saturating_sub(1);
        }
        start
            + previous_cursor_position(
                &self.chars[start..end],
                pos - start,
                CursorMode::SkipCharacters,
            )
    }

    fn next_word(&self, pos: usize) -> usize {
        let (start, end) = self.block_bounds(pos);
        if pos >= end {
            return (pos + 1).min(self.chars.len());
        }
        start + next_cursor_position(&self.chars[start..end], pos - start, CursorMode::SkipWords)
    }

    fn previous_word(&self, pos: usize) -> usize {
        let (start, end) = self.block_bounds(pos);
        if pos <= start {
            return pos.saturating_sub(1);
        }
        start
            + previous_cursor_position(&self.chars[start..end], pos - start, CursorMode::SkipWords)
    }

    fn move_to(&mut self, pos: usize, keep: bool) {
        self.position = pos;
        if !keep {
            self.anchor = pos;
        }
    }

    /// A double click at `pos`: `select(WordUnderCursor)`.
    pub fn double_click(&mut self, pos: usize) {
        let pos = pos.min(self.chars.len());
        let (start, end) = self.block_bounds(pos);
        let block = &self.chars[start..end];
        let rel = pos - start;
        let len = block.len();
        // StartOfWord.
        let mut word_start = rel;
        let at_end_after_space = rel == len
            && rel > 0
            && (crate::text_boundary::is_white_space(block[rel - 1])
                || crate::text_boundary::is_word_separator(block[rel - 1]));
        if rel != 0 && !at_end_after_space {
            let from = if rel < len { rel + 1 } else { rel };
            word_start = previous_cursor_position(block, from, CursorMode::SkipWords);
        }
        // EndOfWord from there.
        let mut e = word_start;
        if e < len {
            if crate::text_boundary::is_word_separator(block[e]) {
                e += 1;
                while e < len && crate::text_boundary::is_word_separator(block[e]) {
                    e += 1;
                }
            } else {
                while e < len
                    && !crate::text_boundary::is_white_space(block[e])
                    && !crate::text_boundary::is_word_separator(block[e])
                {
                    e += 1;
                }
            }
        }
        self.anchor = start + word_start;
        self.position = start + e;
    }

    /// A triple click at `pos`: the paragraph and the separator after it
    /// (StartOfBlock, EndOfBlock, NextBlock).
    pub fn triple_click(&mut self, pos: usize) {
        let (start, end) = self.block_bounds(pos.min(self.chars.len()));
        self.anchor = start;
        self.position = if end < self.chars.len() { end + 1 } else { end };
    }

    /// Home or End on a line that does not wrap (StartOfLine/EndOfLine are
    /// the paragraph's ends then). A view with wrapped lines moves by its
    /// own rows and calls [`TextControl::set_cursor`].
    pub fn move_to_block_edge(&mut self, end: bool, keep_anchor: bool) {
        let (s, e) = self.block_bounds(self.position);
        self.move_to(if end { e } else { s }, keep_anchor);
    }

    // ---- keys ----------------------------------------------------------------

    /// `QWidgetTextControlPrivate::keyPressEvent` on `scheme`'s bindings, for
    /// the keys that do not need the laid-out lines. Returns `accepted:
    /// false` for keys the field leaves to the view or its parent (Up, Down,
    /// Home, End, Page keys; Tab when it changes focus).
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
        if is(StandardKey::SelectAll) {
            self.select_all();
            return out;
        }
        if is(StandardKey::Copy) {
            out.copied = self.copy();
            return out;
        }
        if self.keyboard_selectable {
            let len = self.chars.len();
            let p = self.position;
            let moved = if is(StandardKey::MoveToNextChar) {
                Some((
                    if self.has_selection() {
                        self.selection().1
                    } else {
                        self.next_char_position(p)
                    },
                    false,
                ))
            } else if is(StandardKey::MoveToPreviousChar) {
                Some((
                    if self.has_selection() {
                        self.selection().0
                    } else {
                        self.previous_char_position(p)
                    },
                    false,
                ))
            } else if is(StandardKey::SelectNextChar) {
                Some((self.next_char_position(p), true))
            } else if is(StandardKey::SelectPreviousChar) {
                Some((self.previous_char_position(p), true))
            } else if is(StandardKey::SelectNextWord) {
                Some((self.next_word(p), true))
            } else if is(StandardKey::SelectPreviousWord) {
                Some((self.previous_word(p), true))
            } else if is(StandardKey::MoveToNextWord) {
                Some((self.next_word(p), false))
            } else if is(StandardKey::MoveToPreviousWord) {
                Some((self.previous_word(p), false))
            } else if is(StandardKey::SelectStartOfBlock) {
                Some((self.block_bounds(p).0, true))
            } else if is(StandardKey::SelectEndOfBlock) {
                Some((self.block_bounds(p).1, true))
            } else if is(StandardKey::MoveToStartOfBlock) {
                Some((self.block_bounds(p).0, false))
            } else if is(StandardKey::MoveToEndOfBlock) {
                Some((self.block_bounds(p).1, false))
            } else if is(StandardKey::SelectStartOfDocument) {
                Some((0, true))
            } else if is(StandardKey::SelectEndOfDocument) {
                Some((len, true))
            } else if is(StandardKey::MoveToStartOfDocument) {
                Some((0, false))
            } else if is(StandardKey::MoveToEndOfDocument) {
                Some((len, false))
            } else {
                None
            };
            if let Some((pos, keep)) = moved {
                self.move_to(pos, keep);
                return out;
            }
            let by_view = [
                StandardKey::MoveToNextLine,
                StandardKey::MoveToPreviousLine,
                StandardKey::SelectNextLine,
                StandardKey::SelectPreviousLine,
                StandardKey::MoveToNextPage,
                StandardKey::MoveToPreviousPage,
                StandardKey::SelectNextPage,
                StandardKey::SelectPreviousPage,
                StandardKey::MoveToStartOfLine,
                StandardKey::MoveToEndOfLine,
                StandardKey::SelectStartOfLine,
                StandardKey::SelectEndOfLine,
            ];
            if by_view.iter().any(|&k| is(k)) {
                out.accepted = false;
                return out;
            }
        }
        if self.read_only {
            out.accepted = false;
            return out;
        }
        if press.key == Key::Tab && self.tab_changes_focus {
            out.accepted = false;
            return out;
        }
        let m = press.mods;
        if press.key == Key::Backspace && !m.ctrl && !m.alt && !m.meta {
            self.delete_previous_char();
        } else if is(StandardKey::InsertParagraphSeparator) {
            self.insert_block();
        } else if is(StandardKey::InsertLineSeparator) {
            self.insert_text(&LINE_SEPARATOR.to_string());
        } else if is(StandardKey::Undo) {
            self.undo();
        } else if is(StandardKey::Redo) {
            self.redo();
        } else if is(StandardKey::Cut) {
            out.copied = self.cut();
        } else if is(StandardKey::Paste) {
            if let Some(clip) = clipboard {
                self.paste(clip);
            }
        } else if is(StandardKey::Delete) {
            self.delete_char();
        } else if is(StandardKey::Backspace) {
            self.delete_previous_char();
        } else if is(StandardKey::DeleteEndOfWord) {
            if !self.has_selection() {
                let p = self.next_word(self.position);
                self.move_to(p, true);
            }
            self.remove_selected();
        } else if is(StandardKey::DeleteStartOfWord) {
            if !self.has_selection() {
                let p = self.previous_word(self.position);
                self.move_to(p, true);
            }
            self.remove_selected();
        } else if is(StandardKey::DeleteEndOfLine) {
            let (_, end) = self.block_bounds(self.position);
            let to = if self.position == end {
                self.next_char_position(self.position)
            } else {
                end
            };
            self.move_to(to, true);
            self.remove_selected();
        } else {
            let text = if press.key == Key::Tab && !press.mods.ctrl && !press.mods.alt {
                "\t"
            } else {
                press.text
            };
            let press = KeyPress {
                text,
                ..press.clone()
            };
            if is_acceptable_input(&press, true) {
                self.insert_text(text);
            } else {
                out.accepted = false;
            }
        }
        out
    }
}
