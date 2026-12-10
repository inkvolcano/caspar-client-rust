# Tables: C++ vs Rust (item 398)

The Inspector's template data table and the Settings tables (CasparCG servers, OSC outputs)
recorded in the real Qt widgets and replayed in Rust. GPI in Settings is not a table in the
original (eight action/edge combo boxes), and "devices" is the servers table
(`treeWidgetDevice`), so those are the three tables. The Inspector's HTTP tables share the
template table's code (no stepper column, drag to reorder).

## How it is checked

| | C++ (oracle) | Rust (tests) |
|---|---|---|
| Driver | `oracle/tables/tables_oracle.cpp` links the real `SettingsDialog` and `InspectorTemplateWidget` and drives their trees with `QTest` (offscreen): the steps in `oracle/tables/cases.txt` | `caspar-common/tests/qt_table.rs` (the logic), `caspar-panel-settings/tests/settings_tables.rs` and `caspar-panel-inspector/tests/template_table.rs` (real egui frames through `SettingsDialog::ui` and `TemplateSection`) |
| Per step | current cell, selection, top row, horizontal scroll, focus; dialogs opened, keys passed on to the parent, Esc closing Settings, clipboard, template rows written, column widths and order | the same, compared step by step |
| Output | `crates/caspar-common/tests/golden/tables.golden` (169 steps, Qt 6.4.2) | |

Run it: `oracle/tables/build.sh <casparcg-client clone>` rewrites the golden file;
`cargo test -p caspar-common --test qt_table`, `-p caspar-panel-settings --test settings_tables`,
`-p caspar-panel-inspector --test template_table` compare. Both sides of the Rust tables use one
widget, `caspar_common::qt_table` (QTreeView/QHeaderView rules, no egui) and
`caspar_common::qt_table_ui` (drawing and input).

## What the original does (and the port now does)

**No table edits in place.** None of the three sets `ItemIsEditable`; double click, F2 and typing
never open a cell editor.

- *Double click*: servers → "Edit CasparCG Server", OSC → "Edit OSC Output", template Key/Value →
  "Edit Template Data"; the template stepper column opens nothing.
- *F2, Del, Backspace, Ins, Esc, Ctrl+V, Ctrl+X*: the tree ignores them and they go to the parent.
  In Settings, Esc closes the dialog (rejected); Enter does nothing (no default button).
- *Template keys* (its event filter): Return/Enter → "New Template Data", Shift+Return → "Edit
  Template Data", Delete → removes the current row (current moves to the row taking its place),
  Ctrl+D (exactly) duplicates, Ctrl+C copies the selected row as `key#value#mode#cycle`, Ctrl+V
  pastes after the current row without moving the current row.
- *Typing* is `keyboardSearch`: 400 ms between keys, case-insensitive prefix in the current
  column, repeating one letter steps through matches. With no current row it searches column 0,
  which in Settings is the hidden Id column, so nothing matches.
- *Keys*: single row selection. Up/Down/Home/End/PgUp/PgDown move (Qt's page rule:
  the row one viewport height away, else the last/first); a key that moves nothing goes on to the
  parent. Left/Right scroll a quarter of the viewport (horizontal scroll is per pixel, vertical
  per row). Space and Ctrl+A are used up. Ctrl+C in Settings copies the current cell's text and
  still goes on. Tab leaves the table (`tabKeyNavigation` off); tabbing in with no current row
  makes the first shown column current without selecting.
- *Mouse*: Ctrl+click on the selected row deselects (current stays); a click below the rows
  clears the selection; right click selects; the stepper column's press is the delegate's and
  does not move the current row.
- *Header*: not clickable (no sorting); sections resize by their right edge (±4 px grip, 36 px
  minimum) and move by drag (10 px start distance; the first section stays put), the last
  section stretches (`max(room, 36, its own size)`, and keeps its size when there is no room).

**Changed in the port by this item:** the template Value column is 44 px (the stepper column
stretches, as in the original); the Settings Remove buttons are always enabled and do nothing
without a selected row; rows show `ServerSmall.png` in column 1; all of the key, mouse and header
behaviour above now comes from the one shared widget, checked step by step against the golden.

**Also matched (deep review of PR #388):** the colour picker is modal like `QColorDialog::getColor`;
after a dialog the focus goes back where it was (the window's focus return); a press or key on a
data table starts an Inspector undo step; a key after Delete/Enter/Ctrl+C in the same frame waits
for the next frame, so each acts on the row current when it was pressed; column widths and order
survive selecting another item and reloading the Settings lists, which reload only on open, add,
edit, remove and import; an HTTP row dropped within 3 px of a row's edge goes to the end
(`QAbstractItemView::dropOn` Above/Below); Ctrl+C on a cell with no text leaves the clipboard.

