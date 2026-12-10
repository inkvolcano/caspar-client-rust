# Method-level parity: what the shell still misses (work item 94)

The audit (`python3 tools/method-parity-shell.py <casparcg-client> > docs/method-parity/shell.md`)
accounts for every public method, slot, signal and Qt event handler of `src/Widgets/*.h` (not Rundown,
Inspector or Library, which are item 93's), `src/Widgets/Utils`, `src/Widgets/Action`, `src/Shell` and
`src/Push`, and for every menu entry, timer, hidden action, handled event and event-bus subscription
in `MainWindow.cpp`: 502 in all. Each has a Rust counterpart or a stated reason in `shell.map`.
Private helpers of widgets other than `MainWindow` are left out: what they do is reached through a
public method or slot. The script fails when a mapped Rust name disappears or when `MainWindow.cpp`
gains a timer the map does not know.

The ported crates themselves are complete at this level. What is left is wiring in the shell
(caspar-ui): the crates for rundown files, tabs and playout merged, but nothing in the window calls
them yet. Checked against main at 5a9d0b6.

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

## New items for the main thread

None of these has an owner that I could find. Check with the "Integrate rundown, commands and
playout" thread (item 28) first: N1 to N3 may be on its list.

- **N1. File menu on caspar-rundown-io.** File > Open, Save, Save As, Rundown > Reload, opening an
  Open Recent entry, `-r <rundown>` at start ("needs the rundown port; not opened" today) and the
  Recover Rundowns box 500 ms after start (`offerAutoSaveRecovery`, not in a safe start). The crate
  (item 49, PR #98) has all of it; caspar-ui does not depend on it. Owns caspar-ui app.rs and a new
  host/files.rs.
- **N2. Tabs, presets and split panes on caspar-rundown-tabs.** File > New Rundown, Rundown > Close
  Rundown, Import/Export/Save as Preset, View > Split Horizontal/Vertical. The crate (item 50, PR
  #102) has them; the shell hosts one `CoreRundownVm` tab. Owns caspar-ui rundown_vm.rs/hosted.rs.
- **N3. Playout menu and hotkeys on caspar-onair.** Stop, Play, Load, Pause/Resume, Next, Update,
  Invoke, Preview, Clear, Clear Video Layer, Clear Channel, Play Now (menu and F-keys) are queued.
  Same wiring should route the keyed `ExecutePlayoutCommand` events from Playout Command items to
  `Duration::reset` (`DurationWidget::executePlayoutCommand` resets on F1/F10/F11/F12 only; the menu's
  own type-only events carry key 0 and do not reset it, keep that).
- **N4. Menu entries enabled and disabled as the original does.** Done: `host/main_menu.rs`
  maps each `MainWindow` slot (`newRundownMenu`, `openRundownMenu`, `openRundownFromUrlMenu`,
  `exportPresetMenu`, `saveAsPresetMenu`, `emptyRundown`, `reloadRundownMenu`,
  `repositoryRundown`) to its entries, and the window applies them from the bus. The Library
  fires Export Preset; the repository host fires Reload Rundown; Sheet Cache Bypass greys with
  the setting. New/Open Rundown follow once the tabs workspace (N2) puts its
  `*MenuEvent`s on the bus; until then `SelectionFollower` stands in for Save as Preset.
- **N5. Close and quit through the unsaved-changes prompt.** `MainWindow::closeEvent` asks
  `checkForSaveBeforeQuit` and only then fires `CloseApplicationEvent` and accepts. Here File > Quit
  sends `ViewportCommand::Close` and the window's close button is not intercepted
  (`close_requested` + `ViewportCommand::CancelClose`), and nothing fires `CloseApplicationEvent`,
  so host/preview.rs never stops the Live stream on quit. caspar-panel-rundown `unsaved.rs` draws the
  prompt. Needs N1.
- **N6. File > Export As-Run Log.** Done: `host/as_run_export.rs` (pick a day, newest
  first; save box; copy; status line or warning).
- **N7. Server Status host stubs.** Cache and relay done: `ShellHost` reads
  `host/sheets.rs` `SheetStatus` (the cache server and the `RelayClient`, whose poll now starts
  with the window unless in a safe start and restarts after Settings), and the rows' Bypass and
  Check buttons work. Server Status's config button opens the Server Config dialog
  (`host/server_config.rs`, PR #114). The Inspector's media line now asks the scanner through
  `host/media_info.rs` on the port from `server_config_file::ScannerPorts` (nothing called the
  `MediaInfoClient` before). Still open: the bug report's about.txt could read the relay's last
  poll from `SheetStatus`.

## Not ported on purpose

Each has its reason in `shell.map` and, where behaviour differs, in the crate's DIFFERENCES.md:
`MainWindow::nativeEvent` (Windows top resize zone), `PanelResizeHandle`, `WheelGuard` (caspar-ui),
`Application::notify` (caspar-log), the hide/show timers of Performance and the audio meters (egui only
runs what is drawn), `SheetCacheServer::forgetSocket` (one tokio task per connection).
