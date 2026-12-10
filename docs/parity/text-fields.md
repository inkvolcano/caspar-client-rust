# Text fields: QLineEdit and QPlainTextEdit vs Rust (item 396)

Every text field of the C++ client is a plain `QLineEdit`, `QPlainTextEdit`
or `QTextEdit`, so Qt itself decides what the keys, the mouse and the
right-click menu do. The Rust client draws every text field through one
widget, `caspar_common::text_field::TextField`, which runs Qt's editing rules
ported into `qtcompat` and leaves egui only the drawing, the IME and screen
reader edits.

## Where the rules live

| Qt | Port | What it covers |
|---|---|---|
| `QWidgetLineControl` (qwidgetlinecontrol.cpp) | `qtcompat::line_control` | single-line editing, its undo history (Qt's separators, merging and validator rollback), max length in UTF-16 units, password echo, `processKeyEvent` order |
| `QTextDocument` undo and `QTextCursor` editing | `qtcompat::text_control` | multi-line editing, edit blocks, undo merging (`appendUndoItem`/`tryMerge`), double and triple click, read-only selection, Tab inserting or moving the focus |
| `QTextLayout` `SkipWords`/`SkipCharacters` | `qtcompat::text_boundary` | Ctrl+arrows and Ctrl+Backspace/Delete: Qt's 29 ASCII separators, `QChar::isSpace`, grapheme clusters |
| `QPlatformTheme` key bindings | `qtcompat::key_bindings` | which key is which `QKeySequence::StandardKey`, per scheme: Windows (Ctrl+Y and Ctrl+Shift+Z redo, Alt+Backspace undo), macOS, X11 (no Ctrl+Y, Emacs Ctrl+K/U/E/D) |
| `QLineEdit::createStandardContextMenu`, `QWidgetTextControl::createStandardContextMenu` | `qtcompat::edit_menu` | the right-click menu entries, their shortcuts and Qt's enabling |

`caspar_common::line_edit::line_edit_with_clear` is now a thin wrapper over
`TextField` (the `QLineEdit::setClearButtonEnabled` fields).

## How it is checked

`oracle/text_fields/build.sh` drives real `QLineEdit`, `QPlainTextEdit` and
`QTextEdit` widgets in Qt 6.4.2 through `crates/qtcompat/tests/golden/text_fields/cases.txt`
(typing, every editing key, clicks, double and triple clicks, shift clicks,
menu entries and their enabled states, undo/redo, max length, validators,
password fields, read-only fields, Tab) and records the text, cursor, anchor,
undo/redo availability, menu and focus after each case, offscreen (Windows
key scheme, `windows.golden`) and on xcb under Xvfb (X11 scheme,
`x11.golden`).

- `crates/qtcompat/tests/text_fields.rs` replays every case on the ported
  engines in both schemes.
- `crates/caspar-common/tests/text_field.rs` replays every keyboard case in
  a real egui window through `TextField` (key events, Copy/Cut/Paste events
  as egui-winit sends them), and drives the mouse cases: Qt's word on a
  double click (`new_world` whole, `foo.bar` only `foo`), select all on a
  triple click, and the right-click menu with Qt's enabling, its entries
  working, and Delete undone by Ctrl+Z as one step.

## Qt behaviour worth knowing

- `QLineEdit`: Ctrl+Home/End do nothing; a triple click selects everything;
  Ctrl+Delete with a selection first extends it by a word, then deletes.
  A right press does not move the cursor (egui's does: the widget ignores it).
- The line edit menu has Select All off when everything is selected; a
  read-only line edit shows only Copy and Select All; a password field has no
  Cut or Copy. The text edit menu has Select All on unless the text is empty,
  and a read-only, non-selectable text edit shows no menu.
- `QPlainTextEdit`: a triple click selects the block and the line break
  after it; read-only text is selectable by mouse only (keys do not move the
  cursor) and Tab leaves it; in an editable one Tab and Backtab insert a tab
  unless `tabChangesFocus` is set (the Inspector note and the key/value
  dialog set it, as the C++ does).
- Focus that arrives by Tab or Backtab selects all of a line edit's text,
  unless part of it is selected already (`QLineEdit::focusInEvent`).
- An input method's text goes in only when it is committed, as one insert;
  the composition in progress never reaches the field's text or the item
  behind it. It is drawn at the cursor, underlined, as Qt's preedit area,
  and leaving the field mid-composition commits it (Qt's focus-out
  `QInputMethod::commit`).
  Starting a composition over a selection removes the selection: a line
  edit undoes that and the commit as one step, a plain text edit as two
  (Qt 6.4.2, probed with `QInputMethodEvent`).
- Typing with Ctrl or Ctrl+Shift held inserts nothing
  (`QInputControl::isAcceptableInput`).
- Enter keeps the focus in a line edit (`returnPressed`); `editingFinished`
  is Enter or losing the focus, which is what the C++ connects for the
  Inspector, Settings and Simple Inspector fields
  (`TextFieldOutput::editing_finished`, `text_field::editing_finished`).

## Left to do

- The menu is drawn with plain egui buttons until `caspar_common::menu`'s
  QMenu drawing (PR #366) is on main; then `draw_menu` should use
  `menu::context_menu` and `menu::Item`. `docs/visual/menus.md` lists it.
- Ctrl+V from the keyboard reaches the field only once eframe's `clipboard`
  feature is on (PR #343): without it egui-winit sends no Paste event. The
  menu's Paste and Copy/Cut work through the shell clipboard hooks
  (`set_clipboard_reader`/`set_clipboard_writer`, installed by caspar-ui).
- Up/Down/Page Up/Page Down/Home/End in a multi-line field move by egui's
  laid-out rows; the rest of the keys are Qt's.
- A field's undo history is kept by its id; a field whose id changes (a row
  that moves in a filtered list) starts a fresh history, where a Qt widget
  keeps its own.
