# Dialog behaviour: C++ vs Rust (item 400)

How every dialog of the C++ client (inkvolcano/casparcg-client `main` at
`073ece65`) behaves when it opens and while it is open, and what the Rust
client does. The C++ half is recorded, not read from the source:
`oracle/dialog_behaviour/build.sh <casparcg-client checkout>` builds each
dialog from the client's own libraries, opens it the way the client does
(`exec()` or `show()`, the real `QInputDialog::get*` calls, Edit Action from
inside the Sheets actions dialog), with Main.cpp's style sheets and fonts,
under Xvfb at 1920x1080, and writes
`crates/caspar-common/tests/golden/dialog_behaviour.golden`: size, minimum
and maximum size, size grip, title-bar buttons, where it lands against its
parent and the screen, the focused widget, the default button, the whole Tab
chain, what Enter and Esc do, and whether a moved and resized dialog opens
there again. Buttons and message boxes are in
[message-boxes.md](message-boxes.md); the system windows themselves (owner
window, modality at the OS level) are item EL-2 in
[../egui-limits.md](../egui-limits.md). Fixes made in this pass are marked
**FIXED**.

## Rules every dialog follows (Qt), and where they live in Rust

- **Modal or not** is how the client opens it: `exec()` dialogs block the
  window behind (and every other window of the application), `show()`
  dialogs do not. Rust: `caspar_common::dialog_behaviour` (one row per
  dialog, `modal`), applied by `OsWindow::behaviour`.
- **Size.** A dialog opens at its `resize()` / `.ui` geometry, or at its
  layout's size hint when it has neither. It can be dragged down to the
  larger of `minimumSize()` and the layout's `minimumSizeHint()`, and never
  below it; a `setFixedSize` / fixed layout dialog cannot be resized at all.
  When something in it is shown later (the Update dialog's release notes) the
  layout's minimum grows and Qt enlarges the window to it. No dialog has a
  size grip, none has minimise or context-help buttons. Rust: the same
  table, checked against the golden file by
  `crates/caspar-common/tests/dialog_behaviour.rs`;
  `OsWindow::grow_to_content` for the growing ones.
- **Position** is `QDialog::adjustPosition`, run once when the dialog is
  first shown: its contents are centred on the contents of the window that
  opened it (the main window, or the Settings dialog for the server and OSC
  dialogs, or the Sheets actions dialog for Edit Action), shifted by the
  frame Qt reads off the windows already open (left border and title bar;
  10 and 40 when it cannot tell, as under Xvfb), then kept inside the work
  area of that window's screen (right and bottom edge first, then left and
  top, so a dialog taller than the screen sits at the top). Rust:
  `os_window::adjust_position`, a line-for-line port, checked against all 28
  recorded placements; the work area is the opener's own screen's
  (`os_window::desk_of` over the screens `window::ScreenClamp` sets each
  pass), so a dialog opened from Settings on another monitor stays there. **FIXED**: the Rust window was
  centred on the opener's outer frame and kept inside the opener, not the
  screen.
- **Nothing is remembered.** Every opening builds a new `QDialog`: it is
  centred again and at its own size again, however it was moved or resized
  last time (the oracle moves and resizes each one, closes it and opens it
  again). Rust: **FIXED**, `OsWindow` forgets where a dialog was whenever it
  was not drawn in the pass before (it used to forget only when closed with
  the title bar, so a dialog closed with OK or Esc came back where it first
  opened even after the main window moved).
- **Focus on open** is the widget the dialog's constructor gives it
  (`setFocus`), or else the first widget of its focus chain. Rust:
  `os_window::focus_on_open(response)` / `os_window::opening(ctx)`.
- **Enter** presses the default button: the one `setDefault(true)` made so,
  else the first auto-default push button of the focus chain (every
  `QPushButton` in a `QDialog` is auto-default), else nothing; a focused push
  button is the default while it has the focus; a disabled default does
  nothing. The client's `.ui` OK buttons are `Qt::NoFocus`, so those dialogs
  have no default and Enter does nothing. Check boxes and combo boxes do not
  take Enter. Rust: `ButtonBox` / `fixed_row` (message-boxes.md), and per
  dialog below.
- **Esc** rejects every dialog (`QDialog::keyPressEvent`), unless an open
  popup (a combo box list) takes it first. All 27 do. Rust: `ButtonBox` /
  `fixed_row`, or `OsWindow::esc_rejects` for a dialog without either.
- **Another dialog on top.** A dialog opened from a dialog is centred on
  that dialog and blocks it while it is up (Settings > Add Server). A modal
  dialog also blocks the modeless ones already open (Find and Replace under
  Settings takes no clicks). Rust: the nested dialog is drawn in its
  opener's window, so it is centred on it; blocking the opener is
  `OsWindow::modal`. Still different: a Rust modal dialog blocks only the
  main window, not the other dialog windows (EL-2, "Make dialogs real modal
  system windows").
- **Main window minimised.** Each dialog is a transient window of the main
  window (its parent): Windows hides owned windows with their owner and
  shows them again with it, as most X11 window managers do; macOS leaves
  them. A dialog opened while the main window is minimised is placed against
  the main window's restored geometry. Rust: today the dialog windows have no
  owner, so they stay on screen while the main window is minimised and have
  their own taskbar entries; owner windows are EL-2 (same thread).

- **Position and size are not remembered**, but an open dialog keeps
  them: a dialog counts as opened anew only when the window drew a whole
  frame without it (`os_window::frame_drawn`). The minimized window's logic
  passes and a frame whose drawing panicked draw no dialogs and do not
  re-centre them, resize them or move their focus, as Qt's dialogs stay put
  across a minimize and restore.

## Every dialog

Recorded with the main window at 60,40, 1200x700 on a 1920x1080 screen.
"Opens at" and "Smallest" are Qt pixels (egui points at 100 %). "Focus on
open" and "Default" name the widget's class and object name or text (`*` is
the default button). Enter and Esc are what pressing them in the focused
widget did. The full Tab chains are in the golden file.

| Dialog | Shown | Opens at | Smallest | Focus on open | Default | Enter | Tab stops | Rust |
|---|---|---|---|---|---|---|---:|---|
| about | exec | 541x278 | fixed | QLabel "labelLicense" | none | nothing; open yes | 1 | Same size, fixed. The first link has the focus after Tab (Qt focuses the label holding them). Esc closes (fixed_row). |
| help | exec | 540x460 | 124x153 | QPlainTextEdit "plainTextEdit" | none | nothing; open yes | 1 | Same size and min. Esc closes. |
| whats-new | exec | 700x740 | 249x153 | QCheckBox "Don't show on startup" | QPushButton* "OK" | finished accepted, clicked "OK"; open no | 3 | Same size and min. **FIXED**: the check box has the focus on open, Enter is OK (taken before the check box, which does not take Enter in Qt), Esc closes. |
| update | exec | 600x159 | 600x159 | QPushButton* "Check Now" | QPushButton* "Check Now" | clicked "Check Now"; open yes | 2 | **FIXED**: opens 600x159 (was 600x420) and grows when the release notes appear, as the Qt layout does. Enter is Check Now (ButtonBox default). |
| settings | exec | 1000x740 | 500x400 | QScrollArea "" | none | nothing; open yes | 8 | Same size and min. Nothing focused; Enter does nothing; Esc cancels (not while a hotkey is being captured). |
| device | exec | 472x370 | fixed | QLineEdit "lineEditDeviceName" | none | nothing; open yes | 11 | Same size, fixed. **FIXED**: the Name field has the focus on open. Enter does nothing (OK is NoFocus), Esc cancels. |
| osc-output | exec | 450x147 | fixed | QLineEdit "lineEditDeviceName" | none | nothing; open yes | 3 | Same size, fixed. **FIXED**: Name has the focus on open. Enter does nothing, Esc cancels. |
| import-device | exec | 680x520 | 124x153 | QTreeWidget "treeWidgetDevice" | none | nothing; open yes | 1 | Same size; **FIXED** smallest size; **FIXED**: the list is one Tab stop with the focus on open. Esc cancels. |
| live | exec | 1280x720 | 7x17 | none | none | nothing; open yes | 0 | The Live panel's own full-size window: owned by the Live panel work, not in the table. |
| preset | exec | 290x98 | fixed | QLineEdit "lineEditName" | none | nothing; open yes | 1 | Same size, fixed. **FIXED**: the name takes the focus when it opens only (it was forced back every frame). Enter does nothing. |
| key-value | exec | 400x400 | 163x209 | QLineEdit "lineEditKey" | QPushButton* "OK" | clicked "OK"; open yes | 4 | Same size; **FIXED** smallest size; **FIXED**: Key has the focus on open (Value when editing, setKey). Enter is OK. |
| open-from-url | exec | 679x521 | 124x153 | QTreeWidget "treeWidgetRundowns" | none | finished accepted; open no | 1 | Same size; **FIXED** smallest size. Enter opens, Esc cancels. |
| simple-icon | exec | 504x238 | 504x238 | QLineEdit "text or emoji" | QPushButton* "OK" | finished accepted, clicked "OK"; open no | 3 | **FIXED**: opens 504x238 with that as its smallest size (was 300x120); the field has the focus on open. Enter is OK. |
| sheets-actions | exec | 620x420 | 446x216 | QTreeWidget "" | QPushButton* "Save" | finished accepted, clicked "Save"; open no | 7 | Same size; **FIXED** smallest size. Enter is Save. |
| sheets-edit-action | exec | 274x270 | 274x270 | QLineEdit "Label:" | QPushButton* "OK" | finished accepted, clicked "OK"; open no | 10 | **FIXED**: opens 274x270, resizable, that as its smallest size (was 320x150 fixed); Label has the focus on open. Enter is OK. |
| find-replace | show | 780x520 | 511x336 | QLineEdit "Find" | QPushButton* "Find All" | clicked "Find All"; open yes | 15 | Same size; **FIXED** smallest size; **FIXED**: Find has the focus on open. Enter is Find All. |
| readiness | show | 760x420 | 265x176 | QTreeWidget "" | QPushButton* "Show" | nothing; open yes | 3 | Same size; **FIXED** smallest size. Enter does nothing until Show is enabled. |
| log-viewer | show | 980x600 | 416x181 | QComboBox "" | QPushButton* "Open Folder" | clicked "Open Folder"; open yes | 7 | Same size; **FIXED** smallest size; **FIXED**: Day has the focus on open, Enter opens the folder (Qt's first auto-default button) except on Close, Esc closes (it did nothing). |
| presenter-output | show | 560x204 | 265x204 | QPushButton* "Serve The Live Run Sheet" | QPushButton* "Serve The Live Run Sheet" | clicked "Serve The Live Run Sheet"; open yes | 5 | **FIXED**: opens 560x204 (was 560x330 fixed), resizable from 265x204; Serve has the focus on open and Enter serves; Esc closes. |
| server-config | show | 1000x760 | 514x366 | QComboBox "" | QPushButton* "Remove" | nothing; open yes | 8 | Same size; **FIXED** smallest size; **FIXED**: Esc closes (it did nothing). **FIXED**: the version combo box has the focus on open. |
| server-download | show | 760x640 | 523x408 | QTreeWidget "" | QPushButton* "Download and Install" | nothing; open yes | 7 | Same size; **FIXED** smallest size. Esc closes unless a download runs. |
| input-timed-lock | exec | 207x96 | 207x96, height fixed | QInputDialogSpinBox "Lock Ch1 for how many minutes?" | QPushButton* "OK" | finished accepted, clicked "OK"; open no | 3 | `caspar_common::dialog::input_box` (one for every QInputDialog): sized to its contents, field focused, Enter OK, Esc Cancel. **FIXED**: its width can be dragged wider and its height is fixed, as Qt's; Tab: field, OK, Cancel. |
| input-auto-loop-delay | exec | 200x96 | 182x96, height fixed | QInputDialogSpinBox "Seconds between fires:" | QPushButton* "OK" | finished accepted, clicked "OK"; open no | 3 | `caspar_common::dialog::input_box` (one for every QInputDialog): sized to its contents, field focused, Enter OK, Esc Cancel. **FIXED**: its width can be dragged wider and its height is fixed, as Qt's; Tab: field, OK, Cancel. |
| input-save-layout | exec | 200x96 | 182x96, height fixed | QLineEdit "Name this layout:" | QPushButton* "OK" | finished accepted, clicked "OK"; open no | 3 | `caspar_common::dialog::input_box` (one for every QInputDialog): sized to its contents, field focused, Enter OK, Esc Cancel. **FIXED**: its width can be dragged wider and its height is fixed, as Qt's; Tab: field, OK, Cancel. |
| input-rename-layout | exec | 200x96 | 182x96, height fixed | QLineEdit "New name:" | QPushButton* "OK" | finished accepted, clicked "OK"; open no | 3 | `caspar_common::dialog::input_box` (one for every QInputDialog): sized to its contents, field focused, Enter OK, Esc Cancel. **FIXED**: its width can be dragged wider and its height is fixed, as Qt's; Tab: field, OK, Cancel. |
| input-as-run-day | exec | 200x96 | 182x96, height fixed | QComboBox "Day to export:" | QPushButton* "OK" | finished accepted, clicked "OK"; open no | 3 | `caspar_common::dialog::input_box` (one for every QInputDialog): sized to its contents, field focused, Enter OK, Esc Cancel. **FIXED**: its width can be dragged wider and its height is fixed, as Qt's; Tab: field, OK, Cancel. |
| input-push-message | exec | 223x164 | 223x164, height fixed | QLineEdit "1 file(s) will be committed to source: file Comm" | QPushButton* "OK" | finished accepted, clicked "OK"; open no | 3 | `caspar_common::dialog::input_box` (one for every QInputDialog): sized to its contents, field focused, Enter OK, Esc Cancel. **FIXED**: its width can be dragged wider and its height is fixed, as Qt's; Tab: field, OK, Cancel. |

Readiness's and Server Config's defaults are buttons that are disabled when
the dialog opens (Show, Remove), so Enter does nothing there. Two dialogs
are not recorded: Rundown Versions needs a saved rundown in a live rundown
widget (560x380 by `resize()`, modeless, same rules), and Assignments is the
Push tool's own (760x460 by `resize()`, modal).

## Tab order

**FIXED** for every dialog but two. `caspar_common::focus` gives egui Qt's
focus policies: `no_focus_button` / `images::no_focus_tool_button` for
`Qt::NoFocus` buttons (Test Connection, the Browse buttons; the `.ui` OK
buttons already were), `click_focus` for `Qt::ClickFocus` fields (the
server's and OSC output's Port, the Edit Action template list button),
`tab_stop` to make a tree, list or text view one stop as Qt's are (Import,
Sheets actions, Download Server's builds and notes, the Client Log text),
with the focus on open where Qt gives it there. Button rows are drawn in
their visual order, and dialogs draw their bottom rows last, so Tab goes
the way Qt's layout order does. `focus::tab_chain` presses Tab through a
dialog; a test per dialog checks the chain against the golden file (Device,
OSC output, Import, Preset, Key-Value, Edit Action, Sheets actions, Find
and Replace, Client Log, Presenter Output, the Help menu dialogs, input
boxes). Find and Replace, Readiness, Versions and Open from URL lists are
one stop through `caspar_common::item_view` (item 395).

Left: in Qt a label or text browser with links is one stop that Tab then
walks link by link (About, What's New); here each link is its own stop,
which Tab walks the same way. Settings and Server Config still have more
stops than Qt's 8 (their pages' fields are stops; Qt's page scroll area is
one stop).

## Still different

- **Owner windows and application-wide modality**: above, EL-2.
