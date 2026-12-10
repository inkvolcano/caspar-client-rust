# Pointer habits and where the focus goes (items 282, 283)

## Wheel, double click, drag distance (`src/pointer.rs`)

Qt 6.4 reads from the OS:

| | Windows | macOS | Linux |
|---|---|---|---|
| wheelScrollLines | `SPI_GETWHEELSCROLLLINES` | 3 | 3 |
| doubleClickInterval | `GetDoubleClickTime()` | `NSEvent.doubleClickInterval` | 400 ms |
| startDragDistance | 10 | 10 | 10 |

The client's trees are `ScrollPerPixel`; Qt's step is
`max(viewport / (rows in view + 1), 2)` and a notch moves
`wheelScrollLines x step`, at once, at most a page. Shift+wheel and Ctrl+wheel
move a page; Alt+wheel scrolls sideways. `QListWidget` (Settings sections)
moves whole rows.

| List (600 px view) | Row | Qt per notch | Rust before | Rust now |
|---|---|---|---|---|
| Rundown | 36 | 105 px (2.9 rows) | 40 px, eased | 105 px, at once |
| Rundown, compact | 21 | 60 px | 40 px | 60 px |
| Library media | 19 | 54 px | 40 px | 54 px |
| Library tools | 17 | 48 px | 40 px | 48 px |
| Settings sections | 20 | 3 rows | 40 px | 3 rows |

egui also eased each notch over 0.1 s, made Shift+wheel sideways and
Ctrl+wheel a zoom, and took a 0.3 s double click and a 6 px click. The window
now gives egui Qt's numbers (`Habits::apply`) and rewrites each wheel notch in
eframe's raw-input hook (`Habits::rewrite_wheel`); each list scales the notch
for its rows (`caspar_common::wheel`). Trackpads (pixel deltas) pass through.
`CASPAR_WHEEL_SCROLL_LINES` overrides the line count for tests.

Tests: `pointer::tests::each_list_scrolls_a_notch_as_qt` (headless egui, one
case per list), `caspar_common::wheel` tests.

## Focus after dialogs, menus and playout keys (`src/focus_return.rs`)

`oracle/focus` builds a Qt window shaped like MainWindow (menu bar, the
rundown tree, an Inspector field, F2/F3 actions) and records
`QApplication::focusWidget()` after a modal dialog, a message box, a modeless
Find/Replace, a menu closed with Esc, a menu command and F2/F3, from the
rundown and from an Inspector field (`tests/golden/focus.golden`; run with a
window manager: `oracle/focus/run.sh`). Qt always gives the focus back to the
widget that had it.

The Rust window did not: a dialog left the rundown with the keys while open
(arrows moved rows under the dialog), and a click on the menu bar surrendered
the focus, so after the menu nothing had it. `FocusReturn` now remembers the
main window's focus widget, takes the keys away while a dialog is open, and
gives them back when nothing has them. Test:
`app::window_prompt_tests::focus_returns_where_qt_puts_it` (the real window,
against the golden).
