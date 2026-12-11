# Item view keys oracle (work item 395)

`item_view_oracle` records what Qt 6's `QTreeWidget` and `QListWidget` do
with keys and clicks, so `caspar_common::item_view` can be checked against
them step by step (`crates/caspar-common/tests/item_view.rs`).

Each case builds one view the way the C++ client sets up its lists, fills it
with random rows (some disabled, some nested and collapsed, some checkable),
gives it the focus and then sends random steps: arrows, Home/End, Space,
Return, Ctrl+A, letters, digits and `+ - *` (with Shift or Ctrl now and
then), clicks (with Shift or Ctrl) on rows or below the last one, and pauses
longer than the type-ahead interval. After every step it writes the current
row, the selected rows, the expanded rows, the ticked rows, which row
`activated` named and whether the view took the key or let it go to its
parent.

The four shapes, and the lists of the client they stand for:

| Shape | Set up as | Lists in the C++ client |
|---|---|---|
| tree, extended, drag | `ExtendedSelection`, `dragEnabled` | Library trees (Tools, Audio, Stills, Templates, Videos, Stored Data) (`LibraryWidget.ui`) |
| tree, single, nested | the default | (Qt's tree rules for any nested single-selection tree) |
| tree, single, flat | `rootIsDecorated` false | Settings servers and OSC outputs, Open Rundown, Find and Replace results, Readiness, Rundown Versions, Library Presets |
| list, single | `QListWidget` | Settings sections, settings search results, relay packs (checkable) |

Keys go to the window (`QWindowSystemInterface`), as a real keyboard's do,
so `QGuiApplication::keyboardModifiers()` holds Shift while a capital is
typed (type-ahead reads it). The Fusion style is used; the two style hints
the views read (`SH_ItemView_ArrowKeysNavigateIntoChildren` and
`SH_ItemView_MovementWithoutUpdatingSelection`) answer the same in the
Windows style. The macOS style answers both the other way; `Config::new`
follows that on macOS.

    oracle/item_view_keys/build.sh [/path/to/casparcg-client]

writes `crates/caspar-common/tests/golden/item_view/keys.golden`
(`CASES`, `STEPS` and `SEED` change the run; the committed file is 240 cases
of 40 steps, seed 395). Needs `qt6-base-dev`; runs offscreen in about three
minutes, most of it the pauses.

What Qt does that the port follows (found by this oracle):

- Tab focus with no current row makes the first enabled row current, not
  selected; a click's focus does not.
- A Shift range whose top or bottom row is disabled selects nothing.
- A press on a disabled row, or below the rows, commits the selection so
  far, so a later Shift range adds to it instead of replacing it.
- Children of a disabled `QTreeWidgetItem` are disabled.
- `*` marks every row under the current one expanded, leaves too; Left on
  such a leaf then "collapses" it instead of going to the parent.
- `+ - *` work with Ctrl held too, and are then also typed ahead.
- In a list, a repeated letter searches the whole input (`aa`), in a tree it
  steps through the rows starting with that letter.
- List Home/End go to the first and last row even when disabled (and then
  do not move); tree Home/End skip disabled rows.
- Type-ahead searches the current index's column: after a click that is
  the clicked column, from the keyboard alone the first visible one. In the
  Open Rundown dialog and the Settings server and OSC output tables that is
  the icon column, which has no text, so typing finds nothing until a name
  has been clicked.
