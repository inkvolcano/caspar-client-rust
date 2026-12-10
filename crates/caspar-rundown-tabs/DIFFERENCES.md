# caspar-rundown-tabs: differences from the original

The crate is `src/Widgets/Rundown/RundownWidget.{h,cpp}` without its widgets,
plus the parts of `RundownTreeWidget` and `RundownTreeBaseWidget` that only
make sense with every tab in hand: the system clipboard, Save as Preset and
adding a preset, and Open Rundown from repository's tab handling. The
clipboard text and a preset's value are written by the command types
(`caspar-commands`, checked by `oracle/commands`) through `XmlCodec`.

Oracle (work item 221): `oracle/rundown_tabs/build.sh` cuts
`RundownTreeBaseWidget::copySelectedItems`, `writeProperties` and
`pasteAsLinkedClones` out of the original unchanged and runs them on
`tests/golden/clipboard.cases`; `tests/clipboard_oracle.rs` holds Copy and
Save as Preset to the original's clipboard text byte for byte, and Paste as
Linked Clones to the clone group ids it gives. It showed that the original
copies rows in the order they were picked (`selectedItems()` is in selection
order, not document order); the port did not, and now does
(`Rundown::selected_in_pick_order`).

## Deliberate differences

- **Closing the split leaves one rundown active.** `closeSplitView` moves the
  secondary pane's tabs to the primary pane and then calls `setActive(true)`
  on the primary pane's current tab. It never deactivates the tab that was
  active in the secondary pane: that tab was taken out of its pane before the
  pane's `currentChanged` handler ran its "deactivate all tabs in this pane"
  loop, and the primary pane's handler does not run when a tab is added to a
  pane that already has one. So after closing the split from the secondary
  pane (its last tab's close button, Close Split, or the same Split entry
  again while the focus is there), two rundowns had `active == true`, and
  every slot guarded by `if (!this->active) return;` ran in both: F2 played
  the current row of each. It lasted until the next change of tab in the
  primary pane. This was found by reading the source, not by running the
  original. The port deactivates every other rundown before it activates the
  primary pane's current one. Test:
  `closing_the_split_leaves_exactly_one_rundown_active`. <!-- difference: rundown-tabs/closing-split-leaves-one-rundown-active -->
- **Cross-tab gateway loops are cut.** Two autoplay or command gateways that
  lead into each other across tabs call each other without end in the
  original (direct signal connections) until the stack overflows.
  `Workspace::pump` follows 64 hand-overs and then stops with a warning. <!-- difference: rundown-tabs/cross-tab-gateway-loops-cut -->
- **A focus jump to a tab that was closed is dropped.** The original's
  `QTimer::singleShot(0, ...)` lambda holds raw pointers to the pane and tab
  and would use them after free. The window for it is one event loop turn. <!-- difference: rundown-tabs/focus-jump-tab-closed-dropped (no test: the jump runs inside the same Workspace::pump that queued it, so no tab can close in between; the check is defensive) -->
- **Paste as Linked Clones rewrites the clipboard in the copy format.** The
  original writes the clipboard back with Boost's `write_xml` (no
  indentation), the port with the same writer Copy uses. Both read back the
  same; only the text's layout differs. <!-- difference: rundown-tabs/paste-linked-clones-rewrites-clipboard-copy -->
- **A damaged row inside pasted data.** The original stops at the row whose
  value cannot be read, keeps the rows before it, and skips the trigger bank
  restore, `checkEmptyRundown` and `itemsChanged` for that paste. The port
  pastes the rows before the damaged one as a normal paste (banks restored,
  `ItemsChanged` sent) and then reports the same error. <!-- difference: rundown-tabs/damaged-row-inside-pasted-data -->
- **Search matches whose row has gone.** `navigateToSearchResult` checks that
  the tab is still in its pane and then uses the row pointer unchecked. The
  port also checks the row. <!-- difference: rundown-tabs/search-matches-whose-row-has-gone -->
- **Shift held while landing on a search match, after a selection made
  some other way.** Qt's selection model keeps the last selection change
  apart (`currentSelection`) until a command without `Current`, and Shift
  (`SelectCurrent`) replaces that change. The port keeps it for its own
  landings and for a plain click or arrow key (one row selected and
  current); after a Ctrl-click or Shift range made in the tree it keeps
  every selected row and adds the match. <!-- difference: rundown-tabs/search-shift-after-other-selection -->
- **Tab drag log lines.** `Tab drag started from <pane>, tab <n>` and
  `Tab drag ended: moved` are logged when a tab is dropped on the other pane.
  The original also logs every drag-enter with the Qt class of the widget
  under the cursor and drags that end nowhere; those belong to the view. <!-- difference: rundown-tabs/tab-drag-log-lines -->

## Kept on purpose, though odd

- An `OpenRundownFromUrlEvent` that carries a path opens nothing: the slot
  only shows the dialog for an empty path and never reads the event's path
  otherwise. Nothing in the original fires one with a path. <!-- difference: rundown-tabs/openrundownfromurlevent-carries-path-opens-nothing-slot -->
- A tab made by New Rundown has no tooltip; the first tab and the one a split
  creates have "New Rundown". <!-- difference: rundown-tabs/tab-made-new-rundown-has-no -->
- A rundown downloaded from the repository is not pasted as a repository
  paste (`pasteXml(data, false, true)`), so it is locked when it next becomes
  active (which announces `RepositoryRundownEvent(true)`), not on arrival. <!-- difference: rundown-tabs/rundown-downloaded-from-repository-not-pasted -->
- `AllowRemoteTriggeringEvent` and the Compact View toggle act on whichever
  rundown is active when they are delivered, not on the rundown whose paste
  or menu caused them. Compact View is a toggle whatever the event carries,
  and does nothing for a rundown with no rows. <!-- difference: rundown-tabs/allowremotetriggeringevent-compact-view-toggle-act-whichever -->
- The tab is renamed after a file before the file has been read
  (`ActiveRundownChangedEvent(path)` precedes `openRundown(path)`), so a file
  that cannot be opened still leaves its name on the tab. <!-- difference: rundown-tabs/tab-renamed-after-file-before-file -->
- Closing a tab re-enables New and Open whenever the count is at or under
  the maximum (`<=`), that is, always. <!-- difference: rundown-tabs/closing-tab-re-enables-new-open -->
- A split's new rundown takes the undo group's active stack although the
  focus stays in the primary pane, until the focus next settles. <!-- difference: rundown-tabs/split-s-new-rundown-takes-undo -->
- Activating and deactivating a tab both announce its current row
  (`RundownItemSelectedEvent`) or `EmptyRundownEvent`. <!-- difference: rundown-tabs/activating-deactivating-tab-both-announce-current -->
- Duplicate leaves the clipboard text as it was but not the window's memory
  of the last copy, so Paste as Linked Clones after a Duplicate links to the
  duplicated rows. <!-- difference: rundown-tabs/duplicate-leaves-clipboard-text-but-not -->
- Save as Preset replaces what the operator had on the clipboard. (Adding a
  preset does not: the original fixed that one.) <!-- difference: rundown-tabs/save-preset-replaces-what-operator-had -->

## Done by other layers

What this crate hands on, and where it is done now.

- **Files** (`caspar-rundown-io`, item 49): reading a file into a tab
  (`Out::OpenFile`), saving (`Out::Save`), the change hash, auto-save, the
  unsaved-changes questions (`Out::CloseRequested` is answered with
  `Workspace::finish_close`), the Open dialog's start folder and the recent
  list. `src/file_tab.rs` is the file layer's view of a tab; the window runs
  it in `caspar-ui/src/host/rundown_file.rs` and `host/workspace_files.rs`,
  which call `Tab::set_active_rundown` after a file has opened or was saved
  under a new name. <!-- difference: rundown-tabs/files -->
- **The view** (`caspar-panel-rundown`): drawing the panes and tabs, the tab
  context menu (`tabs::tab_menu`), which keys mean copy or paste and the lock
  check in front of them, the tab drag itself, equal splitter sizes on a new
  split, and the search field. The panel's `RundownAction`s map onto
  `Workspace` methods one to one. <!-- difference: rundown-tabs/view -->
- **The shell** (`caspar-ui/src/rundown_vm.rs`): the Inspector reads
  `Workspace::gateway_entrances` and `gateway_exit_labels`
  (`host/inspector.rs`), every `Out::Fire` goes on the bus, the dialogs for
  `Out::ShowOpenFromUrlDialog` and `Out::ShowPresetDialog` are drawn, the
  repository device answers `Out::OpenUrl` (`host/repository.rs`), and
  `ShellClipboard` is the OS clipboard behind `SystemClipboard`.
  `Out::ItemSelected` is not turned into a `RundownItemSelectedEvent`: the
  panels that follow the selection read the current row each frame. <!-- difference: rundown-tabs/shell -->
- **GPI**: `Workspace::gpi_binding_changed` keeps the binding on every tab;
  executing a pulse on every rundown is `caspar_ui::gpi::ShellGpi`. <!-- difference: rundown-tabs/gpi -->
- `XmlCodec<caspar_commands::Command>` is `CommandCodec` (`src/command_codec.rs`):
  `read` = `file::read`, `write_items` = `rundown_xml::copy_items`,
  `write_rundown` = `rundown_xml::serialise_rundown`. <!-- difference: rundown-tabs/xmlcodec-caspar-commands-command-one-small -->
