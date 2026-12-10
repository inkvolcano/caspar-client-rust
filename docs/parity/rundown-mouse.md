# The mouse on the rundown: C++ vs Rust (item 394)

Every click with every modifier on the rundown tree, recorded in the C++
client and played on the Rust window. The C++ side is
`oracle/rundown_mouse/build.sh`: the original's own `RundownTreeWidget`
(inkvolcano/casparcg-client `main` at `073ece65`, Qt 6.4.2) opens
`oracle/rundown_mouse/rundown.xml` (A, B, an open group G with G1 and G2, an
empty group E, C, D) and the mouse goes through Qt's own input path
(`QTest` on the `QWindow`, so focus on press, double-click detection and
delivery to the item widget under the cursor are Qt's). 413 cases
(`gen_cases.py`): left, right and middle button; no modifier, Ctrl, Shift,
Ctrl+Shift; on a row, a group, a row in a group, its indentation, the right
edge of a row and the space under the rows; from four starting selections;
double clicks; longer sequences. After each step it writes the selection
(in `selectedItems()` order, which is the order Copy writes rows in), the
current row, whether the tree has the keyboard focus, which groups are open,
what the Inspector was last sent (`RundownItemSelectedEvent`: its row and
how many commands) and whether the context menu opened.

`crates/caspar-ui/tests/rundown_mouse.rs` opens the same rundown in the real
window (`CasparApp`), clicks the same points (found from the rows' AccessKit
nodes) and must write the same 2,492 lines. It runs in the ordinary
`cargo test`; the oracle nightly regenerates the golden file.

The tree is a `QTreeWidget` in `ExtendedSelection` with drags on;
`RundownTreeBaseWidget` replaces `mouseMoveEvent` (no drag-select, no rubber
band) and adds nothing for the buttons, so what a click does is Qt 6's
`QAbstractItemView` and `QItemSelectionModel`. The port is
`caspar_rundown::mouse` (`MouseSelection`, one per tab in `CoreRundownVm`);
the panel sends every press and release (`RundownAction::MousePress`,
`MouseRelease`).

| Gesture | C++ (Qt) | Rust before | Now |
|---|---|---|---|
| Click a row | selected on the **press**; current row; tree takes the focus on the press | selected on the release | as Qt (press) |
| Press on a row and drag | the row is selected by the press, the drag carries the selection | an unselected row was dragged without being selected | as Qt |
| Click a row that is already selected among several | nothing on the press (so the selection can be dragged), only that row on the release | the same end result | as Qt |
| Ctrl+click | toggles the row; current row moves to it even when it is taken out; on a selected row the toggle waits for the release | toggled | as Qt |
| Shift+click | range from the **anchor** (the last press without Shift, the empty space included; with none, the current row) to the row; the current row moves to the row; rows picked with Ctrl before stay selected | range from the current row, the current row stayed put; everything else deselected | as Qt |
| Shift range across a group | listed per parent: the group's rows first (`QTreeViewPrivate::select`), so Copy writes them first | document order | as Qt |
| Ctrl+Shift+click | as Shift (Shift wins); on an already selected row: that row alone, on the release | toggled | as Qt |
| Middle click | as a left click: selects, Ctrl toggles, Shift ranges, focuses | nothing | as Qt |
| Right-click a row | unselected: only that row; selected: selection kept; the current row moves to it either way; menu | on a selected row the current row did not move | as Qt |
| Ctrl/Shift+right-click | the selection is left alone, only the current row (and the anchor) moves; menu | selected only that row | as Qt |
| Click under the rows | the selection is cleared (left, right, middle); the current row stays; with Ctrl or Shift nothing; focus to the tree | nothing happened (focus only) | as Qt |
| Right-click under the rows | the context menu opens (the tree's `customContextMenuRequested`) | no menu | as Qt |
| Click in a group row's indentation | the row, as on its label | the same | as Qt |
| Double click a group with rows | opens or closes it, with **any** button | left button only | as Qt |
| Double click an empty group | nothing (`hasVisibleChildren`) | flipped its open state | as Qt |
| Ctrl+double click | toggles the row **once** (the second press is no press) | toggled twice (back) | as Qt |
| Double click a row or under the rows | nothing more than the first click | the same | as Qt |
| Inspector after a click | `getAllCommands()` is the selected rows, without the current row when it is not selected (Ctrl took it out, right-click with Ctrl/Shift); a selection emptied under the same current row sends nothing until a left click on the row (`itemClicked`) | the current row was always put in, in document order | as Qt (selection order) |
| Keyboard focus | to the tree on every press, any button | on the release of a left or right click | as Qt |

Platform note: on Windows Qt opens the context menu on the release, after
the press has selected; the selection and the menu end the same as on X11.

Not in this item: drags (the drop side is `docs/parity/between-rundowns.md`,
drag-and-drop glue PR #151) and keyboard selection (`keyboard-show.md`).
The original copies the selection to the system clipboard when a drag
starts (`RundownTreeBaseWidget::mouseMoveEvent`); that belongs to the drag
work.
