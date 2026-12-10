# Keys and type-ahead in lists and trees (work item 395)

Every list of the C++ client is a plain `QTreeWidget` or `QListWidget`, so
its keys are Qt 6.4's `QTreeView::keyPressEvent` /
`QAbstractItemView::keyPressEvent`. The port has one copy of those rules,
`caspar_common::item_view`, and every list below uses it. Its behaviour is
checked against real Qt views by `oracle/item_view_keys` (240 random cases,
9,600 steps in the committed golden; a 400-case, 24,000-step run with seed 7
matched too).

| Key | What it does |
|---|---|
| Up / Down | previous / next enabled row shown |
| Home / End | first / last enabled row shown (a list: first / last row, which may not be enabled) |
| Page Up / Down | a viewport height away (`caspar_common::page_keys`, item 340) |
| Left / Right (trees) | collapse an expanded row, else go to the parent; expand a collapsed row with children, else go to its first child (macOS: collapse/expand only) |
| `+` `-` `*` (trees) | expand, collapse, expand everything under the current row; then typed ahead like any other character |
| Shift + move | extended selection (Library media trees): select from the anchor to the new row |
| Ctrl + move | extended selection: move the current row only |
| Space / Ctrl+Space | select the current row / toggle it; on a checkable row (relay packs) tick it instead; then a space is typed ahead |
| Ctrl+A | select every row shown (extended selection only) |
| Enter / Return | `activated` on the current row (Settings search results jump; the Open Rundown dialog accepts), then left for the dialog's default button |
| letters, digits | type-ahead: within 400 ms one search; the next row (wrapping) whose text starts with it, case folded |
| Tab into the list | with no current row yet, the first row becomes current, not selected |

| List | Qt set-up | Notes |
|---|---|---|
| Library trees | `ExtendedSelection` + drag (Stored Data, Presets: single) | Tools categories open and close by keys; Delete removes presets |
| Settings section list | `QListWidget` | the current row shows its page |
| Settings search results | `QListWidget` | Enter or a click jumps (`itemActivated`, `itemClicked`) |
| Settings relay packs | `QListWidget`, checkable rows | Space ticks |
| Settings servers, OSC outputs | `QTreeWidget`, id column hidden, icon column | type-ahead only after a click on a name (below) |
| Open Rundown | `QTreeWidget`, icon column | Return accepts; type-ahead only after a click on a name |
| Find and Replace, Readiness, Rundown Versions | `QTreeWidget`, flat | type-ahead in the column last clicked |

Type-ahead searches the column of the current index. A click makes the
clicked column current; keyboard moves keep it; with nothing clicked it is
the first visible column. Where that column is an icon with no text (Open
Rundown, the Settings server and OSC output tables) typing finds nothing
until a name has been clicked. That is what Qt does with the C++ dialogs,
and the port does the same.

Not lists, so not here:

- The Log Viewer's text is a read-only `QPlainTextEdit` (item 396, text
  fields).
- The NDI Input source is an editable `QComboBox` (item 397).
- The rundown tree has its own key handling (`RundownTreeWidget`), covered
  by the rundown key and playout work.

Not checked yet: the order `selectedItems()` returns several selected
Library rows in (it follows `QItemSelection`'s ranges; the port keeps the
order rows were selected), and Ctrl+C, which Qt's views answer by copying
the current row's text but which the main window's Copy shortcut takes first
in the Library.
