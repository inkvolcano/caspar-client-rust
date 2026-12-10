# Context menus from the keyboard (item 423)

Which context menus open from the keyboard in the C++ client, where Qt puts
them, and how the Rust client matches that. Qt facts come from the Qt 6.4.2
sources and from `oracle/context_menu_keys/` (a probe run on Qt 6.4; its
output is `expected.txt`).

## Which key opens a menu

| OS | Menu key | Shift+F10 |
|---|---|---|
| Linux (xcb, wayland) | opens the focused widget's menu | nothing (a plain key press) |
| Windows | opens the focused widget's menu (`VK_APPS`) | Windows turns it into `WM_CONTEXTMENU`, so it opens the menu, unless the application has an enabled shortcut on Shift+F10 |
| macOS | nothing | nothing |

In the C++ client Shift+F10 is a real shortcut with the default settings:
the preview modifier (Shift) adds Shift+F10 (preview Clear) beside F10. So on
Windows Shift+F10 runs that preview action and opens no menu; it opens a
menu only after the preview modifier is changed. The Rust window asks its
shortcut map (`ShortcutMap::has_shortcut`) every frame and does the same.

## Where the menu opens

Qt sends the context menu event to the focus widget at the centre of its
`ImCursorRectangle`. Widgets that don't answer it use `(width/2, 0)`, item
views use the current row's rectangle, so:

| Widget | Point (widget coordinates) | Rust |
|---|---|---|
| Tree (rundown, Library) | x = viewport width / 2, y = middle of the current row (row 0 is current after focus in); a current row scrolled away still gives its off-screen y | `context_key::row_point` |
| Tab bar (rundown tabs) | centre of the bar; the C++ menu is for `tabAt(centre)`, not the current tab | rundown `tab_bar` |
| Line edit | centre of the cursor rectangle | `text_menu` (IME cursor rect) |
| Spin box | cursor x + width/2, height/2 | `text_menu` spin rule |
| Plain text edit | centre of the cursor rectangle | `text_menu` |

## In the open menu (QMenu)

- Nothing is active when it opens. Down picks the first enabled entry, Up
  the last; both wrap and skip disabled entries and separators.
- A letter runs the entry whose `&` mnemonic it is when only one entry has
  it; several entries with the letter are cycled. macOS has no mnemonics.
- Esc closes the menu and the focus goes back to the widget.

## Text fields: Qt's standard menu

`QLineEdit::createStandardContextMenu`: &Undo, &Redo, —, Cu&t, &Copy,
&Paste, Delete, —, Select All. Read-only: &Copy, —, Select All. Shortcuts
are shown only when no enabled application shortcut has that key (Undo and
Redo are window shortcuts in the client, so the Rust menu hides them when
the window has them bound). Redo is Ctrl+Y on Windows, Ctrl+Shift+Z on X11.
macOS shows no shortcuts in these menus. `QAbstractSpinBox` replaces Select
All with its own "&Select All" (`setShortcut(QKeySequence::SelectAll)`, so
QMenu shows Ctrl+A beside it; never disabled) and adds —, &Step up,
Step &down, enabled as `stepEnabled` says.

While a field's own menu is up the field is still being edited: Qt's
focus-out for a popup (`PopupFocusReason`) emits no `editingFinished` and
keeps the selection, and the focus comes back to the field when the menu
closes. In the open menu Tab is Down and Shift+Tab is Up, and Left does
nothing (`QMenu::keyPressEvent`).

Rust: every text field is `caspar_common::text_field::TextField` (Qt's
editing engines), which draws Qt's menu on a right click and, from the Menu
key, at the cursor; `TextFieldOutput::editing_finished` ignores the focus
going to that menu. Spin boxes (egui `DragValue`s) get the spin box menu
from `caspar_common::text_menu` (`text_menu::stepped` after each one), whose
entries run as the keys the egui field takes.

## Every context menu of the C++ client

| Menu | C++ keyboard | Rust keyboard | Test |
|---|---|---|---|
| Rundown rows | Menu key on the tree | same, at the current row | `caspar-panel-rundown` `context_keys`, `caspar-ui/tests/keys.rs` |
| Rundown tab bar (Move Left/Right/Other Pane) | Menu key on a focused tab | same, tab under the bar centre | `context_keys::the_menu_key_on_a_tab_opens_the_menu_of_the_tab_in_the_middle` |
| Library trees (Library, Data, Tools, presets) | Menu key, only with a selected row (not categories) | same | `caspar-panel-library` view tests |
| Text fields (line edits, filters, Inspector text) | Menu key | same | `text_menu` tests, `keys.rs` |
| Spin boxes (Inspector) | Menu key | same, Step up/down change the value | `text_menu::a_spin_box_menu_steps_the_value` |
| NDI viewer | none (widget is `NoFocus`) | none | — |
| Simple Mode shotbox rows | none (`NoFocus`) | none | — |
| Live tool-button dropdown | not a context menu (opens with the button) | same | — |
