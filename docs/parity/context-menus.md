# Context menus: C++ client vs Rust (item 232)

Every right-click menu of the C++ client (commit 073ece65) next to its Rust
counterpart: entries, order, separators, shortcuts shown, disabled states and
checkable entries. Qt facts that apply to all of them:

- No context menu in the C++ client shows a shortcut: the actions are built
  with `new QAction(text)` or `addAction(text)` and get no `setShortcut`, so
  the Rust menus show none either.
- QMenu collapses consecutive separators and hides a leading or trailing one
  (`QMenu::setSeparatorsCollapsible(true)` is the default style hint).
- A checkable QAction draws its check mark in a column left of the text, and
  every entry of that menu is indented by that column. Rust draws checkable
  entries with `caspar_common::menu::check_entry` (16 px check column, a
  painted check) and plain entries of the same menu with
  `entry_in_checked_menu`, so the texts line up as they do in Qt.

## Rundown rows (`RundownTreeWidget::customContextMenuRequested`)

Rust: `caspar-panel-rundown` `menus.rs` (`context_menu_state`) and
`panel.rs` (`context_menu`).

| # | C++ entry | Rust |
|---|---|---|
| 0 | Tools (submenus Library, Mixer, Other, ... of item types) | same |
| | — | — |
| 2-3 | Group, Ungroup | same, same enable rules |
| | — | — |
| 5 | Mark Item (submenu: As Used, As Unused, All as Used, All as Unused) | same |
| | — | — |
| 7-9 | Copy Properties, Paste Properties, Paste Properties (No Data) | same |
| | — | — |
| 11-12 | Create Linked Clone, Unlink Clone | same |
| | — | — |
| 14-15 | Absorb Transforms, Extract Transforms | same |
| | — | — |
| 17 | Add Gateway Exit | same |
| | — | — |
| 19 | Colorize Item (checkable colours, current one checked) | same, check look fixed |
| | — | — |
| 21 | Auto-Loop (groups only; checkable Enable Auto-Loop, separator, delays) | same, check look fixed |
| | — | — |
| 23 | Save as Preset... | same |
| | — | — |
| 25 | Remove | same |

**C++ bug, kept out of the port.** The slot disables entries with
`actions().at(n)`; when Add Gateway Exit and its separator were inserted the
indexes were not moved on, so `at(16)`, `at(18)` and `at(20)` now hit
separators. In the C++ client Colorize Item, Save as Preset... and Remove stay
enabled with nothing selected and in a repository rundown (where Remove then
removes rows the repository owns). Rust disables them, as the slot's comments
say it means to. Recorded as `panel-rundown/colorize-item-save-preset-remove-follow`
in `crates/caspar-panel-rundown/DIFFERENCES.md`, tested in `menus.rs`.

## Rundown tab bar (`RundownWidget` tab context menu)

Rust: `caspar-panel-rundown` `tabs.rs` (`tab_menu`). Move Left, Move Right,
separator, Move to Other Pane; the first two are disabled at the ends, the last
only shows with the split view open. Same in Rust.

## Library trees (`LibraryWidget::contextMenu*`)

Rust: `caspar-panel-library` `panel.rs` (`context_menu`).

| Tree | C++ entries | Rust |
|---|---|---|
| Tools | Add item | same |
| Audio, Video, Template | Add item | same |
| Image | Add image, Add as image scroller | same |
| Data | Add stored data, separator, Delete | same |
| Presets | Add item, separator, Delete | same |
| Locked library | no menu | no menu |

## Shotbox (`ShotboxWidget`)

Rust: `caspar-ops` `ui/shotbox.rs`. One entry, `Remove "<label>"`. Same.

## Simple Mode (`SimpleModeWidget`)

Rust: `caspar-ops` `ui/simple_mode.rs`.

- Heading or empty box: Remove from Grid.
- Shotbox row: Take out of Shotbox.
- Grid cell: Label Size (checkable: Small, Normal (default), Large,
  Extra Large, Huge), Button Size > Width (Single, Double) / Height
  (Auto (fit content), Single, Double), Set Icon..., separator, Remove from
  Grid. Same entries and order; the checkable look is fixed.

## NDI viewer (`NdiViewerWidget`)

Rust: `caspar-panel-ndi` `ui.rs`. Set Source (one checkable entry per source,
the current one checked; "(No sources found)" disabled when empty),
Disconnect, separator, Mute (checkable). Same; the checkable look is fixed.

## Menus that are not right-click menus

- Inspector tables, Server Status and Sheets have no right-click menu in the
  C++ client. Server Status' process menu and Server Config's Add menu are
  button menus, and each panel's ≡ menu is a dock menu; those belong to the
  window chrome work (item 208, docs/visual).
- Qt gives every `QLineEdit`/`QTextEdit` its standard menu: &Undo, &Redo,
  Cu&t, &Copy, &Paste, Delete and Select All, with their shortcuts and
  enabled as the field's state allows (`tests/visual/menus` scene
  `Flat-field`). egui text fields have none; the keyboard shortcuts do the
  same. Still open after item 382: egui keeps a field's text outside the
  widget, so a window-wide menu cannot tell whether Undo or Select All
  applies; it needs a shared field widget (see `docs/visual/menus.md`).

## Fixed here

- Checkable entries (Colorize Item, Auto-Loop delays, Simple Mode label and
  button sizes, NDI sources and Mute) were drawn as egui checkboxes or
  radio buttons; they are now drawn as QMenu draws a checkable action.

## Item 382: every menu drawn as QMenu draws it

All of these menus (and the menu bar's, and every panel's ≡ menu) now go
through `caspar_common::menu`: the theme's `QMenu` look (fill, frame,
highlight, 20/19 px item padding, separators) for every popup, the check
column, Qt's shortcut column, the chevron submenu arrow, `&` mnemonics, no
highlight under the pointer until it moves, and the menu one pixel above the
pointer. Pictures: `docs/visual/menus.md`.
