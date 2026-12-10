# caspar-rundown: what was taken out of `src/Widgets/Rundown`

`src/Widgets/Rundown` is 42k lines, most of it one widget class per item type.
The logic that is about the rundown as a whole (the tree, its rules, autoplay,
undo) lives in two classes that are also the `QTreeWidget`:
`RundownTreeBaseWidget` and `RundownTreeWidget`. This crate is that logic with
no widget, device or event bus under it.

## Shape

- `Rundown<C: RundownCommand>` is one rundown tab: a tree of rows, the
  selection, the lock, the undo stack, the autoplay queues and a handle on the
  trigger banks shared by all tabs.
- A row is an `Item<C>` (type name, label, name, device name, colour, a
  movie's timecode, command). The logic is written against `RundownCommand`,
  which lists what it reads and writes on a command. The client's rundowns are
  `Rundown<caspar_commands::Command>` (`CommandRundown`): `command_impl.rs`
  implements the trait for the real commands. `BasicCommand` is the small
  double this crate's own tests run on.
- Everything the original did to the outside (device calls, `EventManager`
  events, Qt signals, statusbar lines) is an `Effect` value, pushed in the
  order the original made the calls and taken with `take_effects()`.
  `Effect::Execute { item, playout }` stands for
  `AbstractPlayoutCommand::executeCommand` on the row's widget.
- Everything the original asked the outside (preview channel of a device,
  channel locks, the library, configuration switches, the time of day) is the
  `Host` trait.
- Rundown XML is `caspar_commands::rundown_xml`. `file.rs` joins it to the
  tree: a file row and an `ItemData<Command>` convert both ways without loss,
  and `Rundown<Command>` has `open_xml`, `paste_xml`, `save_xml`,
  `snapshot_xml` and `copy_xml`. The generic operations (`Rundown::paste`,
  `Tree::to_data`, `Tree::snapshot`) still work on `ItemData<C>`.

## Where each part went

| C++ | Here |
|---|---|
| `QTreeWidget` items, parents, `indexOfChild`, `itemAbove/Below` | `tree.rs` (`Tree`, `ItemId`; ids are never reused) |
| depth rules (groups at depth 0-1, items at depth 0-2) | `edit.rs`, `clipboard.rs` |
| `removeSelectedItems`, `toggleDisableSelectedItems`, `groupItems`, `ungroupItems`, `moveItemUp/Down`, `moveItemIntoGroup`, `moveItemOutOfGroup`, `insertRundownItem`, watch-folder append | `edit.rs` |
| `selectItemAbove/Below`, Go To Top/Bottom, `setUsed`, `setAllUsed`, effective disabled | `rundown.rs` |
| `RundownUndoCommands.h`, `beginUndoMacro`/`endUndoMacro`, inspector edit capture, `restoreFromSnapshot`, `QUndoStack` limit rules | `undo.rs`, `rundown.rs` |
| `copySelectedItems`, cut, `pasteXml`, `duplicateSelectedItems`, `pasteItemProperties`, `createLinkedClone`, `unlinkClone`, `pasteAsLinkedClones`, Ctrl+drag clones, move drops | `clipboard.rs` |
| `executeCommand` (dropdown groups, GPI, disabled, channel locks, preview redirect, last-fired marks, autostep, group execute) | `playout_engine.rs` |
| `RundownGroupWidget` autoplay: queue building, `autoPlayRundownItem`, `autoPlayNextRundownItem`, loop restart, `chainToNextTopLevelItem`, `autoPlayChanged` | `playout_engine.rs` |
| gateways: `findGatewayExitInTree`, partner lookup, focus jump, command relay, `startAutoPlayFromGatewayExit`, gateway numbering, `addGatewayExit`, `GatewayCommand::getEffectiveExitLabel` | `gateway.rs`, `item.rs` |
| `assignBank`, `bankTriggered`, the table of `TriggerBankRegistry` | `playout_engine.rs`, `banks.rs` |
| `RundownMovieWidget` / `RundownStillWidget` autoplay timing (when a movie reports, end of clip, a still's duration) | `item_state.rs` |
| `Widgets/Utils/ItemScheduler` | `scheduler.rs` |
| `Widgets/Utils/AutoLoopController` | `autoloop.rs` |
| `RundownTimingBar` walk (total, remaining, group lengths) | `timing.rs` |
| `RundownGroupWidget::updateGroupInfo` | `group_info.rs` |
| `addRepositoryChange`, `applyRepositoryChanges` | `repository.rs` |
| `absorbTransforms`, `extractTransforms`, `getTransformFromCommand` | `transforms.rs` (`TransformCommand`; implemented for `caspar_commands::Command` in `transforms/commands_impl.rs`) |
| `/control/...` OSC controls, Allow Remote Triggering | `remote.rs` |
| the mixer rows' `preview(const PreviewEvent&)` slot (selected rows call `executePlay`) | `preview_event.rs` (`Rundown::preview_event`, `Effect::ExecutePlay`) |
| `Playout::PlayoutType`, `logPlayoutAction` names | `playout.rs` (`caspar_common::playout::PlayoutType` plus `PlayoutTypeExt`) |

## Left for the layers above

- **What each item type sends.** The `executeCommand` bodies of the ~45 item
  widgets (LOADBG/PLAY for a movie, CG ADD for a template, mixer calls) need
  the command types and `caspar-amcp`. The layer that has both turns
  `Effect::Execute` into device calls, drives `item_state`, `scheduler` and
  `autoloop` with its timers and OSC, and calls `Rundown::auto_play_item` when
  an item reports.
- **Rundown XML**, and with it the system clipboard format and file open/save.
- `TriggerBankRegistry` as a singleton. The rundown keeps a `TriggerBanks`
  table. (`CloneGroupRegistry` across all open rundowns, syncing edits between
  linked clones and dissolving a group left with one member, is
  `clone_sync.rs`: the host calls `CloneSync::pump` once a frame with every
  open rundown.)
- **What each item type sends** is `caspar-playout`, and the layer that turns
  `Effect::Execute` into device calls, drives the timers and calls
  `Rundown::auto_play_item` when an item reports is `caspar-onair`
  (`Player`, `OnAir`). `crates/caspar-e2e` plays a rundown file saved by the
  C++ client through all of them.
- The system clipboard itself (this crate gives and takes the text).
- `CloneGroupRegistry` (syncing edits between linked clones, dissolving a
  group left with one member) and `TriggerBankRegistry` as a singleton. The
  rundown only keeps clone group ids on commands and a `TriggerBanks` table.
- Cross-tab work: `Effect::CrossTabGateway`, `CrossTabGatewayRelay` and
  `CrossTabFocusGateway` are to be answered by whoever holds all tabs, by
  calling `start_auto_play_from_gateway_exit`,
  `relay_command_to_gateway_exit` or `execute_focus_jump` on the others.
- `Common/DropRules`, `Common/RundownTiming` (per item arithmetic),
  `UndoSnapshot`, `ClipWindow`: ports of `src/Common`, owned by
  `caspar-common`. `Place` here is the result of `DropRules`, not a copy.
- UI only: context menus, colours and badges (`RundownWidgetHelper.h`), the
  item widget factory, OSC subscription wiring, the missing-media scanner,
  Simple Mode and reference image markers, selection de-duplication of Qt.
- `currentPlayingAutoStepItem` is declared in the original and never set; it
  is not ported.

## Testing

The original has no tests for this code: it could only be reached through a
live `QTreeWidget`. The tests here follow the source branch by branch and
CHANGES.md ("Nestable Groups", "AutoPlay System", "Gateways", "Clone
Groups"). Rundowns are written as one line (`a:G[am:x s:y] H(c)`, see
`src/testkit.rs`). Absorb and Extract Transforms are the exception: the
original functions are cut out of `RundownTreeWidget.cpp` and run on real
commands by `oracle/rundown_transforms/build.sh`, and
`tests/transforms_golden.rs` replays its 32 cases on `caspar_commands::Command`.
