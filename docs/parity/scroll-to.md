# Where lists scroll to: C++ client vs Rust client (work item 424)

When the rundown plays, autoplays, selects by hotkey, finds a search hit,
pastes, undoes or opens a file, the C++ client moves its lists in a
particular way. This page records how, and what the Rust client does to match.
The rules live in `caspar_common::scroll_to`; `oracle/scroll_to/build.sh`
records Qt 6.4.2 doing them (3,045 cases, about 20 s, offscreen) and
`crates/caspar-common/tests/scroll_to.rs` replays every case.

## Where the C++ client scrolls

Every place in `src/` that moves a list, by search for `scrollTo`,
`ensureVisible`, `verticalScrollBar` and `moveCursor`:

| Where | What it calls | Hint |
|---|---|---|
| Rundown: any new current row (play, autoplay, hotkeys, keys, paste, add, open) | `setCurrentItem` → `QAbstractItemView::currentChanged` → `scrollTo` | `EnsureVisible` |
| Rundown: gateway focus jumps (`RundownTreeWidget.cpp` 3091, 3112, 3173, 5489, 5522) | `setCurrentItem` then `scrollToItem` | `EnsureVisible` |
| Rundown: first/last row by hotkey (`selectEdgeItem`) | `setCurrentItem` then `scrollToItem` | `PositionAtTop` / `PositionAtBottom` |
| Rundown: search hit (`RundownWidget.cpp` 1627) | `scrollToItem` | `EnsureVisible` |
| Find and Replace, Readiness results | `scrollToItem` | `EnsureVisible` |
| Library: keys and clicks | `currentChanged` → `scrollTo` | `EnsureVisible` |
| Library: refresh and search (`mediaChanged` etc.) | `clear()`, `addTopLevelItems()` | none |
| Rundown: undo/redo (`restoreFromSnapshot`) | rows deleted and made again | none |
| Log Viewer (`refreshView`) | `setPlainText`, `moveCursor(End)` when within 2 lines of the end | end or top |
| HTTP Log | `appendPlainText`, `setValue(maximum())` | bottom |
| Activity panel | no scroll area: rows grow the panel | none |
| Settings search, Simple Mode | `ensureWidgetVisible` | (widgets, not lists) |

`PositionAtCenter` is used nowhere in the client.

## What Qt does with them

Both are `QTreeWidget`s. The rundown is in `ScrollPerPixel` mode (set in its
constructor), and so is the Library's Tools tree (`LibraryWidget.ui`). The
Library's media trees (audio, stills, templates, videos, data, presets) keep
Qt's default `ScrollPerItem` mode, which works in whole rows, below.

- **`EnsureVisible`** moves the view as little as shows the row. A row above
  the top goes to the top. A row below the bottom goes to the bottom, but one
  pixel short: `QTreeView::scrollTo` uses `QRect::bottom()`, a pixel inside
  the row, so the row's last pixel line sits just under the view's edge. A row
  taller than the view goes to the top.
- **`PositionAtTop` / `PositionAtBottom`** put the row there (the bottom with
  the same pixel), within the scroll range.
- **`ScrollPerItem`** (the Library's media trees): the scroll value is the
  top row. Its page is the rows that fit whole counted back from the last row,
  and the maximum is the row count less that page. `EnsureVisible` leaves a
  row inside the page alone and puts a row above at the top; a row below, or
  `PositionAtBottom`, counts back from the row while the rows still fill the
  view, so the row ends whole at the bottom (no pixel rule here).
- **A hidden view** (a rundown tab not in front) does not move; it scrolls to
  its current row when it is shown.
- **A mouse press** sets the current row with auto-scroll off, so a row only
  partly in view is not moved under the pointer. `doubleClickInterval() + 100`
  ms later (500 ms on Linux, 600 ms on Windows and macOS by default), if the
  pressed row is still current, the view scrolls it into view. Any key press
  on the view in between stops that, and so does a double click: its second
  press is `mouseDoubleClickEvent`, which clears `pressedIndex` (the delay is
  there to leave double clicks alone). A press on another row is an ordinary
  press.
- **Rows made again** (undo/redo, a Library refresh or search) keep the scroll
  value, clamped to the new range: the layout is deferred, so the range never
  drops to nothing in between. No row is current after a Library refill.
- **Log Viewer**: `atEnd = value >= maximum - 2` (lines). At the end it
  follows the new end. Anywhere else, `setPlainText` puts the view back at the
  top on every refresh (each time the followed log grows, or the filter or
  search changes): kept, as the C++ client does it.
- **HTTP Log**: every new line scrolls to the bottom, even when the operator
  had scrolled up to read.

## What the Rust client does

- Rundown (`caspar-panel-rundown` `panel.rs` `scroll_target`): the scroll
  offset is worked out before the tree is drawn, with
  `caspar_common::scroll_to::tree_offset`, for a new current row (on a tab
  coming into view too), for the delayed scroll after a press, and for the
  rundown's own `Effect::ScrollTo { item, hint }`, which now carries Qt's hint.
  The window's on-air host hands those to the tab
  (`CoreRundownVm::request_scroll`, `RundownTab::scroll_request`), so Go to
  Top/Bottom and gateway jumps scroll even when the row was current already.
  A request made while the tab was not drawn, with the current row moved on
  since, is acted on before the current row's scroll, as Qt scrolls at once
  and then to the current row when the tree is shown. Check Before Going
  Live's Show opens the row's groups and asks for the scroll too
  (`ShellRundown::show_row`), as `ReadinessDialog::showSelected` calls
  `scrollToItem`.
  The tree no longer has 40 px of empty space under the last row when the rows
  fill the view: it scrolls no further than its last row, as a QTreeView.
- Library (`caspar-panel-library` `view.rs`): keyboard moves use the
  per-item rule on the media trees (`tree_offset_per_item`) and the per-pixel
  rule on Tools; a click scrolls its row into view after the same delay
  (not a double click). egui's wheel can leave a media tree between rows,
  which Qt's per-item scroll bar never does; a row the edge cuts then counts
  as out of view and comes in whole. A refresh
  keeps the scroll offset (egui keeps it, clamped).
- Log Viewer: follows the end from within two lines of it, otherwise goes to
  the top after each refresh.
- HTTP Log: every new entry scrolls to the bottom.
- Both logs scroll to the end of the text as laid out (`scroll_to_cursor`),
  never to an offset past it, which egui shows as empty space while it
  springs back. The move shows from the next frame, asked for at once.
- The trees read their offset where egui's scroll area keeps it
  (`caspar_common::scroll_to::area_offset`: `ScrollArea::id_salt` hashes the
  salt a second time).

Not matched: the delay uses the default double-click interval of each OS
rather than the system setting (`common/delayed-scroll-default-double-click`
in `crates/caspar-common/DIFFERENCES.md`). Horizontal scrolling is not
recorded: neither tree scrolls sideways.
