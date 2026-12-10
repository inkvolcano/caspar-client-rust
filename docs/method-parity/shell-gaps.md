# Method-level parity: what the shell still misses (work item 94)

The audit (`python3 tools/method-parity-shell.py <casparcg-client> > docs/method-parity/shell.md`)
accounts for every method, slot, signal and Qt event handler of `src/Widgets/*.h` (not Rundown,
Inspector or Library), `src/Widgets/Utils`, `src/Widgets/Action`, `src/Shell` and `src/Push`, and for
every menu entry, timer, hidden action, handled event and event-bus subscription in `MainWindow.cpp`.
Each one has a Rust counterpart or a stated reason in `shell.map`. Private helpers of widgets other
than `MainWindow` are left out: what they do is reached through a public method or slot.

The ported crates themselves are close to complete. What is missing is mostly wiring in the shell,
and most of that has an owner already. This page lists every reason in `shell.map` that is "not yet".

## Fixed by this item

| C++ | Now |
|---|---|
| Edit > Undo / Redo (`createUndoAction` on the `QUndoGroup`) | `host/commands.rs` runs `Rundown::undo`/`redo`; they were only queued |
| `copyItemProperties`, `pasteItemProperties` | `host/commands.rs`, through the rundown's own Copy/Paste Item Properties |
| `compactView(bool)` and `compactView(CompactViewEvent)` | the rundown's dropdown now sets View > Compact View's check; the menu no longer says "waits for ..." |
| `allowRemoteTriggering(bool)` and `(AllowRemoteTriggeringEvent)`, `RundownTreeWidget::allowRemoteTriggering` | both menus set `Rundown::set_allow_remote_triggering`, so the OSC `/control/...` subscriptions follow it (it was a check mark only); the main menu's check follows the tab |
| `openRecentMenuHovered`, `clearOpenRecent` | Open Recent reads `Database::get_open_recent` each time it opens (it showed a fixed example path); Clear Menu calls `delete_open_recent` |
| `loadConfiguration` (Shell/Main.cpp) | Settings > Start in fullscreen is honoured, not only `-f` |
| `ServerConfigFile::load`, `ServerConfigFile::scannerPort` | new `caspar_common::server_config_file` (config beside the executable, then the ScannerPort setting, then 8000, remembered a minute); nothing had ported it, and `MediaInfoClient` took the port as an argument with no one to work it out |

## Owned by a thread that is working on it

| Gap | C++ | Owner |
|---|---|---|
| G2 | `offerAutoSaveRecovery` (Recover Rundowns box 500 ms after start), `-r <rundown>` at start, opening an Open Recent entry, File > New/Open/Save/Save As/Reload, `*MenuEvent` enabling of Reload | item 49, rundown saving, autosave and recovery |
| | File > New Rundown, Close Rundown, Import/Export/Save as Preset, View > Split Horizontal/Vertical, `emptyRundown` / `exportPresetMenu` / `saveAsPresetMenu` / `newRundownMenu` enabling | item 50, rundown tabs and presets |
| G4 | Playout menu (Stop ... Play Now, 12 entries); `DurationWidget::executePlayoutCommand` resetting the Duration panel on the F1/F10/F11/F12 `ExecutePlayoutCommand` events that Playout Command items send (`ControlEffect::ExecutePlayoutCommand` is not routed to `Duration::reset`) | item 61, play wiring (PR #91) |
| | Find and Replace, Rundown Versions, Check Before Going Live, Arm Time Triggers (check mark only today), Export As-Run Log; the host's `MediaInfoClient` should now take its port from `server_config_file::ScannerPorts` | item 77, show-operations panels |
| | Presenter View On A Channel, Other > Disconnect Stream, `CloseApplicationEvent` to the Live panel | item 78, live, preview and audio |
| G6 | Other > Sheet Cache Bypass (check mark only, and the menu does not re-read the state as it opens), File > Export Run Sheet; Server Status's cache and relay rows (`ShellHost::cache_status`, `relay_status`, `set_cache_bypassing`, `relay_check_now` are stubs) | item 79, Sheets and Action panels, with item 65 |
| | Server Status process control (`NoProcesses`), newer-release badge, frozen channels, Server Download and Server Config from the panel | item 65, Server Status live data, with item 81 |
| | Open Rundown from repository, Insert Repository Changes, `repositoryRundown` / `openRundownFromUrlMenu` enabling | item 80, Repository in the shell (PR in review) |
| G3 | Help menu (View Help, What's New, Check for Updates, Show Log, Collect a Bug Report) | item 81, PR #90 |

## Not owned by anyone yet (new items for the main thread)

1. **Close and quit go through the unsaved-changes prompt (G1).** `MainWindow::closeEvent` asks
   `RundownWidget::checkForSaveBeforeQuit` and only then fires `CloseApplicationEvent` and accepts.
   The shell closes at once: File > Quit sends `ViewportCommand::Close`, and the window's close
   button is not intercepted (`ViewportInfo::close_requested` + `ViewportCommand::CancelClose`).
   caspar-panel-rundown `unsaved.rs` draws the prompt and item 49 owns the texts, but nothing
   connects them to closing. Owns: caspar-ui app.rs close handling. Needs item 49's API.
2. **What's New 10 seconds after start (G3).** `MainWindow` runs
   `WhatsNewDialog::showOnStartupIfEnabled` 10 s after the window is up. After PR #90, `Help` has
   `whats_new_on_startup`, but nothing calls it. Belongs in `startup_timers` (app.rs) next to the
   1.5 s notices. Small; do it after #90 merges.
3. **Menu entries enabled and disabled as the original does (G8).** The original turns entries on
   and off from events: Save as Preset (`emptyRundown`, `saveAsPresetMenu`), Export Preset,
   New Rundown, Open Rundown, Open Rundown from repository, Reload Rundown (`*MenuEvent`) and
   Insert Repository Changes (`repositoryRundown`), and Other > Sheet Cache Bypass is greyed when the
   cache is off (`aboutToShow`). Today only Save as Preset is fixed off and every other entry is
   always on. Needs an `enabled` set on `Shell` (like `checked`) that `menu_entries` reads, fed by
   the owners above. Owns: caspar-ui menu.rs/shell.rs/app.rs.

## Not ported on purpose

Each has its reason in `shell.map` and, where it changes behaviour, in the crate's DIFFERENCES.md:
`MainWindow::nativeEvent` (Windows top resize zone), `PanelResizeHandle`, `WheelGuard` (caspar-ui),
`Application::notify` (caspar-log), the hide/show timers of Performance and the audio meters (egui only
runs what is drawn), `SheetCacheServer::forgetSocket` (one tokio task per connection).
