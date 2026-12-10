# Method-level parity: what the shell still misses (work item 94)

The audit (`python3 tools/method-parity-shell.py <casparcg-client> > docs/method-parity/shell.md`)
accounts for every public method, slot, signal and Qt event handler of `src/Widgets/*.h` (not Rundown,
Inspector or Library, which are item 93's), `src/Widgets/Utils`, `src/Widgets/Action`, `src/Shell` and
`src/Push`, and for every menu entry, timer, hidden action, handled event and event-bus subscription
in `MainWindow.cpp`: 502 in all. Each has a Rust counterpart or a stated reason in `shell.map`.
Private helpers of widgets other than `MainWindow` are left out: what they do is reached through a
public method or slot. The script fails when a mapped Rust name disappears or when `MainWindow.cpp`
gains a timer the map does not know.

Re-run on 2026-12-10 (item 343) against main at 01a91686 and the original at 073ece65: no gaps
and no map errors. Every item the first run left for the main thread (N1 to N7 below) has since been
wired in caspar-ui, and `shell.map` now points each of them at its Rust counterpart.

## Fixed by this item

| C++ | Now |
|---|---|
| Edit > Undo / Redo (`createUndoAction` on the `QUndoGroup`) | `host/commands.rs` runs `Rundown::undo`/`redo`; they were only queued |
| `copyItemProperties`, `pasteItemProperties` | `host/commands.rs`, through the rundown's own Copy/Paste Item Properties |
| `compactView(bool)` and `compactView(CompactViewEvent)` | the rundown's dropdown now sets View > Compact View's check; the menu no longer says "waits for ..." |
| `allowRemoteTriggering(bool)` and `(AllowRemoteTriggeringEvent)`, `RundownTreeWidget::allowRemoteTriggering` | both menus set `Rundown::set_allow_remote_triggering`, so the OSC `/control/...` subscriptions follow it (it was a check mark only, and the rundown's dropdown said "waits"); the main menu's check follows the tab |
| `openRecentMenuHovered`, `clearOpenRecent` | Open Recent reads `Database::get_open_recent` each time it opens (it showed a fixed example path); Clear Menu calls `delete_open_recent` |
| `loadConfiguration` (Shell/Main.cpp) | Settings > Start in fullscreen is honoured, not only `-f` |
| What's New 10 s after start (`WhatsNewDialog::showOnStartupIfEnabled`) | `startup_timers` calls `Help::whats_new_on_startup` after `WHATS_NEW_AFTER`; nothing called it |
| `ServerConfigFile::load`, `ServerConfigFile::scannerPort` | new `caspar_common::server_config_file` (config beside the executable, then the ScannerPort setting, then 8000, remembered a minute); nothing had ported it |

## Items the first run left for the main thread (all done)

| Item | Where it is now |
|---|---|
| N1. File menu on caspar-rundown-io (Open, Save, Save As, Reload, Open Recent, `-r`, Recover Rundowns 500 ms after start) | `app.rs` runs the File commands through `host/rundown_file.rs` `RundownFiles`; `RECOVERY_AFTER` and `RecoveryOffer` |
| N2. Tabs, presets and split panes on caspar-rundown-tabs (New/Close Rundown, Import/Export/Save as Preset, Split) | `app.rs` and `rundown_vm.rs` on the `Workspace`; `host/presets.rs` |
| N3. Playout menu and hotkeys on caspar-onair; keyed `ExecutePlayoutCommand` resets Duration | `host/commands.rs` `PLAYOUT` / `playout_of` -> `HostedPanels::execute_playout`; `hosted.rs` resets the Duration through `duration_resets` (F1/F10/F11/F12 only) |
| N4. Menu entries enabled as the original does | `host/main_menu.rs` |
| N5. Close and quit through the unsaved-changes prompt, `CloseApplicationEvent` | `app.rs` intercepts `close_requested` and asks `RundownFiles::close_requested`; `shutdown.rs` stage `CloseApplication` |
| N6. File > Export As-Run Log | `host/as_run_export.rs` |
| N7. Server Status host stubs (cache, relay, Server Config, scanner port) | `host/sheets.rs`, `host/help.rs` `open_server_config`, the Inspector's `scanner_port` |

## Not ported on purpose

Each has its reason in `shell.map` and, where behaviour differs, in the crate's DIFFERENCES.md:
`MainWindow::nativeEvent` (Windows top resize zone), `PanelResizeHandle`, `WheelGuard` (caspar-ui),
`Application::notify` (caspar-log), the hide/show timers of Performance and the audio meters (egui only
runs what is drawn), `SheetCacheServer::forgetSocket` (one tokio task per connection).
