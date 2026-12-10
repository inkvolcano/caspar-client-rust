# Between rundowns: row drags, preset drops and tab moves, C++ vs Rust (item 201)

Checked against `RundownTreeBaseWidget::dropMimeData`, `RundownTreeWidget::insertPresetItem` and
`RundownWidget` (tab moves, `QUndoGroup`) in the C++ client (inkvolcano/casparcg-client `main`), after the
tabs host (PR #148), the Library window (PR #183) and the tabs re-audit (PR #207) merged. Those PRs wired
every path; this pass tests them end to end through `CoreRundownVm` and fixes the one gap left.

| C++ | What it does | Rust | Result |
|---|---|---|---|
| cross-tree drop (`dragSourceWidget != this`) | pasted at the drop under `UndoScope "Drag & Drop"`, `selectItemBelow`, then taken from the source | `drop_payload` → `drag_drop::drop_between` | OK. Test `rows_dragged_to_the_other_pane_are_one_undo_step_in_each_rundown` |
| locked source / locked target | copy with "copied" notice; refusal reason, nothing lands | `drop_rules` | OK. `a_locked_rundown_gives_copies_and_refuses_drops` |
| Ctrl+drag (`application/rundown-clone`) to the other pane | linked clones at the drop, originals kept, same clone group id | `Rundown::drop_linked_clones` | OK. `ctrl_dragged_rows_land_in_the_other_rundown_as_linked_clones`. Keeping them in sync across tabs is PR #197 |
| `<treeWidgetPreset>` drop → `presetItemDropped` → `insertPresetItem` | `pasteXml` at the drop, nested in the drop's scope: one "Drag & Drop" step | `drag_drop::drop_preset` | OK. `a_preset_dropped_from_the_library_is_one_undo_step_at_the_drop` |
| Library rows drop → `libraryItemDropped` | one row per Library row, one "Drag & Drop" step | `drag_drop::drop_library_items` | OK. `library_rows_dropped_on_a_rundown_are_one_undo_step` |
| `setMovable`, Move Left/Right, Move to Other Pane, tab dragged to the other pane | the tab's widget moves; rows and undo stack go with it | `Workspace::move_tab`, `move_tab_to_other_pane`, `drop_tab_on_other_pane` | OK. `moved_tabs_keep_their_rows_and_histories` (and PR #207's tests) |
| Edit > Undo / Redo (`QUndoGroup::createUndoAction`) | the group's **active stack**: set by `currentChanged` in the focused pane, `setFocusedPane`, and `connectRundownTreeSignals` (every new rundown, even one made for the other pane) | `host/undo.rs` acted on the tab in front | **FIXED**: `undo`, `redo` and the menu labels (`window_menu_state`) take `CoreRundownVm::undo_tab` (`Workspace::undo_tab`); with no active stack both entries are off. `edit_undo_follows_the_undo_groups_active_stack` |

## Deliberate differences (kept, see crates/caspar-ui/DIFFERENCES.md)

- A drop from another rundown is one "Drag & Drop" step in **each** rundown. The original took the rows
  from the source outside any undo scope, so the source's history no longer matched its rows.
- A linked clone moved by dragging stays linked; several Library rows on an upper half keep their order.

## Open gaps

- Linked clones and gateways played and synced across tabs in the window: PR #197.
