# Status bar, Server Status and window chrome: C++ vs Rust (item 163)

Re-audit of everything the C++ client (inkvolcano/casparcg-client `main`) writes to the status bar
(`StatusbarEvent` -> `StatusBarWidget`), to the Server Status panel (`ServerStatusPanelWidget`) and to
the window title (`MainWindow`), checked against the Rust shell (`caspar-ui`) after the shell wiring
merged. Fixes made in this pass are marked **FIXED**; what is still missing is listed under
[Open gaps](#open-gaps) for the main thread.

## How the status bar works (both sides)

| | C++ | Rust |
|---|---|---|
| Event | `StatusbarEvent(message, timeout = 3000, isError = false)` | `caspar_core::events::StatusbarEvent` (bus), `caspar_ui::shell::StatusMessage` (window), `caspar_rundown::Effect::Statusbar` (rundown) |
| Default timeout | 3000 ms | `StatusMessage::new` / `StatusbarEvent::new` / `Effect::status` = 3000 ms |
| Timeout 0 or less | stays until the next message (`clearTimer->stop()`) | `StatusMessage::sticky` / `with_timeout_ms(<=0)`; the panel model treats `timeout <= 0` the same |
| Who decides the clear | the newest message: its timeout restarts the timer | same (`StatusBarModel::message`) |
| Clear | label emptied, history kept, style back to normal | same |
| Error styling | `isError`: `#ff4444` bold on the line, `#ff4444` in history | `important` / `is_error`: same colours (PR #157) |
| Text | Qt rich text: `<span style='color: rgba(100,100,100,180);'>HH:mm:ss</span>  message` | `status_bar::shown_message` + `rich_text_plain`, checked against Qt by `oracle/status_bar` |
| History | newest first, 10 kept, shown when expanded | same; the panel grows while open (`dock::PanelDock::set_fixed_height`) |
| Empty message | a real message: the line shows only the time, history gets an empty row | same (the file host no longer drops it) |

The rule this audit enforces: **a C++ call with no timeout is 3000 ms in Rust, never 0.** Several Rust
call sites passed `0` meaning "the default", which the window reads as "until replaced", so the message
stayed up for good. `caspar_panel_settings::DEFAULT_STATUS_TIMEOUT_MS` now names the default for the
Settings services.

## Every status bar message

Timeout and error columns are the C++ arguments (`on` = the time triggers' armed state).

| C++ | Message | Timeout | Error | Rust | Result |
|---|---|---:|---|---|---|
| `Widgets/RundownVersionsDialog.cpp:197` | `"Version put back"` | 4000 |  | caspar-ops rundown_versions.rs `put_back` -> host/ops.rs pump | OK, fixed: Put Back now reloads the rundown first (was a no-op `reload`) |
| `Widgets/MainWindow.cpp:388` | `"Run sheet saved to " + QDir::toNativeSeparators(path)` | 6000 |  | host/sheets.rs `run_sheet_saved` | FIXED: was missing; suggested file name now `Run sheet.pdf` / `<name> run sheet.pdf` as in C++ |
| `Widgets/MainWindow.cpp:815` | `QString("As-run log for %1 saved to %2").arg(day, QDir::toNativeSeparators(target))` | 4000 |  | host/as_run_export.rs | OK |
| `Widgets/MainWindow.cpp:900` | `"Press Esc again to CLEAR ALL outputs"` | 2000 |  | shell.rs `Shell::panic` | OK |
| `Widgets/MainWindow.cpp:934` | `kept.isEmpty() ? QString("PANIC: Cleared all outputs") : QString("PANIC: Cleared all outputs except the loc...` | 5000 | yes | shell.rs `Shell::panic` | OK (important) |
| `Widgets/MainWindow.cpp:1241` | `"The client was not restarted."` | 4000 |  | app.rs `begin_restart` / `restart_cancelled` | FIXED (G1): `Restart the Client?` after Settings; Windows only, as in C++ |
| `Widgets/MainWindow.cpp:1268` | `QString("PVW toggle: %1 → %2").arg(current).arg(!current)` | 3000 |  | shell.rs `TogglePreviewMode` | OK (`arg(bool)` = 0/1) |
| `Widgets/MainWindow.cpp:1276` | `QString("STEP toggle: %1 → %2").arg(current).arg(!current)` | 3000 |  | shell.rs `ToggleAutostepMode` | OK |
| `Widgets/MainWindow.cpp:1492` | `"Hotkey cancelled: nothing was sent"` | 2000 |  | shortcuts.rs `ReleaseOutcome::Cancelled` | OK |
| `Widgets/SettingsDialog.cpp:638` | `"The sheet cache is already empty"` | 3000 |  | caspar-panel-settings settings_dialog.rs | FIXED: passed 0 (stayed until replaced) |
| `Widgets/SettingsDialog.cpp:658` | `error` | 8000 | yes | settings_dialog.rs Clear Sheet Cache error | OK |
| `Widgets/SettingsDialog.cpp:664` | `QString("Cleared %1 cached sheet file(s)").arg(removed)` | 3000 |  | settings_dialog.rs Clear Sheet Cache | FIXED: passed 0 |
| `Widgets/SettingsDialog.cpp:4191` | `"Deleting thumbnails..."` | 3000 |  | settings_dialog.rs Delete Now! | FIXED: passed 0 |
| `Widgets/SettingsDialog.cpp:4195` | `""` | 3000 |  | settings_dialog.rs Delete Now! | FIXED: passed 0 |
| `Widgets/SettingsDialog.cpp:4648` | `error` | 6000 | yes | settings_dialog.rs Sheets project local flag | OK |
| `Widgets/SettingsDialog.cpp:4664` | `QString("%1: local = %2").arg(name, checked ? "true" : "false")` | 3000 |  | settings_dialog.rs Sheets project local flag | FIXED: passed 0 |
| `Widgets/SettingsDialog.cpp:4670` | `error` | 6000 | yes | settings_dialog.rs Sheets project local flag | OK |
| `Widgets/TimeTriggers.cpp:46` | `on ? QString("Time triggers ARMED: items with a Fire at time play when it comes") : QString("Time triggers ...` | 6000 | on | caspar-ops time_triggers.rs `set_armed` | OK (highlight = armed) |
| `Widgets/TimeTriggers.cpp:138` | `QString("Time trigger: '%1' fired at %2").arg(label, at.toString("HH:mm:ss"))` | 6000 |  | time_triggers.rs `tick` | OK |
| `Widgets/ShotboxPanelWidget.cpp:512` | `QString("%1 is disabled").arg(label)` | 3000 |  | caspar-ops shotbox.rs `fire` | OK |
| `Widgets/ShotboxPanelWidget.cpp:530` | `QString("Channel %1 is locked on %2").arg(channel).arg(deviceName)` | 3000 | yes | shotbox.rs `fire` | OK (important) |
| `Widgets/ShotboxPanelWidget.cpp:650` | `notice` | 4000 |  | shotbox.rs drop | OK |
| `Widgets/WatchFolders.cpp:180` | `QString("Watch folder %1: %2 new item%3 in %4").arg(WatchFolderRules::normaliseFolder(folder)).arg(added) ....` | 5000 |  | caspar-ops watch_folders.rs | OK (watch folders not polled yet, see memory/item 77) |
| `Widgets/LayoutPresetBar.cpp:157` | `QString("Saved layout \"%1\" (%2 settings)").arg(name).arg(values.size())` | 3000 |  | caspar-panel-settings layout_editor.rs `save_as` | FIXED: passed 0 |
| `Widgets/LayoutPresetBar.cpp:207` | `QString("Applied layout \"%1\"").arg(selected.getName())` | 3000 |  | layout_editor.rs `apply` | FIXED: passed 0 |
| `Widgets/Inspector/InspectorTemplateWidget.cpp:656` | `"Load debug data: no device assigned to this item"` | 3000 |  | caspar-panel-inspector template.rs | OK |
| `Widgets/Inspector/InspectorTemplateWidget.cpp:666` | `"No template path configured for device: " + deviceName` | 3000 |  | template.rs | OK |
| `Widgets/Inspector/InspectorTemplateWidget.cpp:674` | `"Load debug data: no template name set"` | 3000 |  | template.rs | OK |
| `Widgets/Inspector/InspectorTemplateWidget.cpp:698` | `"Could not open template file: " + filePath` | 3000 |  | template.rs | OK |
| `Widgets/Inspector/InspectorTemplateWidget.cpp:707` | `"No window.debugData found in: " + filePath` | 3000 |  | template.rs | OK |
| `Widgets/Inspector/InspectorTemplateWidget.cpp:783` | `"window.debugData found but no key-value pairs parsed in: " + filePath` | 3000 |  | template.rs | OK |
| `Widgets/Inspector/InspectorTemplateWidget.cpp:790` | `QString("Imported %1 fields (%2 new) from: %3").arg(parsedCount).arg(addedCount).arg(filePath)` | 3000 |  | template.rs | OK |
| `Widgets/Inspector/InspectorTemplateWidget.cpp:795` | `"Load debug data: unexpected error occurred"` | 3000 |  | - | N/A: `catch (...)`; the Rust parser returns errors, nothing throws |
| `Widgets/Inspector/InspectorTemplateWidget.cpp:808` | `QString("OGraf manifest could not be read: %1").arg(manifest.error)` | 3000 |  | template.rs | OK |
| `Widgets/Inspector/InspectorTemplateWidget.cpp:817` | `QString("\"%1\" declares no editable fields.").arg(manifest.name)` | 3000 |  | template.rs | OK |
| `Widgets/Inspector/InspectorTemplateWidget.cpp:861` | `QString("Imported %1 fields (%2 new) from OGraf graphic \"%3\"") .arg(fields.size()).arg(addedCount).arg(ma...` | 3000 |  | template.rs | OK |
| `Widgets/Inspector/InspectorInvokeWidget.cpp:212` | `TemplateScan::skippedNotice(this->scanSkippedBytes)` | 3000 |  | caspar-panel-inspector invoke.rs | OK |
| `Widgets/Inspector/InspectorInvokeWidget.cpp:512` | `filePath.isEmpty() ? QString("Discover functions: no device/template path set for this item") : QString("No...` | 3000 |  | invoke.rs | OK |
| `Widgets/Inspector/InspectorInvokeWidget.cpp:531` | `QString("Discovered %1 functions in: %2 \xe2\x80\x94 pick them from the Function dropdowns").arg(discovered...` | 3000 |  | invoke.rs | OK |
| `Widgets/Inspector/InspectorMetadataWidget.cpp:251` | `QString("Reference picture taken from %1").arg(how)` | 4000 |  | caspar-panel-inspector sections.rs | OK |
| `Widgets/Rundown/RundownTreeWidget.cpp:1499` | `"Opening rundown..."` | 3000 |  | caspar-rundown-io file.rs `open` -> host/rundown_file.rs | FIXED: shown 4 s instead of 3 s |
| `Widgets/Rundown/RundownTreeWidget.cpp:1533` | `QString("Could not read %1").arg(QFileInfo(path).fileName())` | 3000 |  | file.rs `open` | FIXED: shown 4 s instead of 3 s |
| `Widgets/Rundown/RundownTreeWidget.cpp:1561` | `""` | 3000 |  | file.rs `open` | FIXED: the empty message was dropped |
| `Widgets/Rundown/RundownTreeWidget.cpp:1566` | `"Opening rundown..."` | 3000 |  | host/repository.rs `open` | OK |
| `Widgets/Rundown/RundownTreeWidget.cpp:1604` | `""` | 3000 |  | host/repository.rs pump | OK |
| `Widgets/Rundown/RundownTreeWidget.cpp:1697` | `"Saving rundown..."` | 3000 |  | file.rs `save` | FIXED: shown 4 s instead of 3 s |
| `Widgets/Rundown/RundownTreeWidget.cpp:1724` | `""` | 3000 |  | file.rs `save` | FIXED: the empty message was dropped |
| `Widgets/Rundown/RundownTreeWidget.cpp:1836` | `QString("%1 of %2 item%3 point at media that was not found - hover a warning mark to see why") .arg(result....` | 3000 |  | `caspar-ui/src/host/missing_media.rs` `run_queued` | Same: next frame after a file is read (open, reload, recovery) or a watch folder's missing files change; only when something is missing; skipped while `WarnMissingMedia` is false |
| `Widgets/Rundown/RundownTreeWidget.cpp:2503` | `QString("Absorbed %1 transform(s) into item").arg(absorbed)` | 3000 |  | caspar-rundown transforms.rs | OK |
| `Widgets/Rundown/RundownTreeWidget.cpp:2629` | `QString("Extracted %1 transform(s) from item").arg(extracted)` | 3000 |  | transforms.rs | OK |
| `Widgets/Rundown/RundownTreeWidget.cpp:2966` | `QString("PVW: override ch→%1 (dev=%2)") .arg(deviceModel->getPreviewChannel()).arg(deviceName)` | 3000 |  | caspar-rundown playout_engine.rs `apply_preview_override` | OK |
| `Widgets/Rundown/RundownTreeWidget.cpp:2973` | `QString("PVW: no preview channel on '%1'").arg(deviceName)` | 3000 |  | playout_engine.rs | OK |
| `Widgets/Rundown/RundownTreeWidget.cpp:3073` | `QString("Channel %1 is locked on %2").arg(ch).arg(deviceName)` | 3000 | yes | playout_engine.rs | OK (important) |
| `Widgets/Rundown/RundownTreeWidget.cpp:3215` | `QString("%1: %2 on %3 CH%4-L%5").arg(action, label, device).arg(ch).arg(vl)` | 0 |  | playout_engine.rs (Show last action) | OK (0 = until replaced) |
| `Widgets/Rundown/RundownTreeWidget.cpp:3575` | `QString("Channel %1 is locked on %2 (skipped)").arg(childCh).arg(childDevice)` | 3000 | yes | playout_engine.rs group child | OK (important) |
| `Widgets/Rundown/RundownTreeWidget.cpp:3666` | `QString("Channel %1 is locked on %2 (skipped)").arg(childCh).arg(childDevice)` | 3000 | yes | playout_engine.rs group child | OK (important) |
| `Widgets/Rundown/RundownWidget.cpp:268` | `QString("Auto-saved %1 rundown%2").arg(written).arg(written == 1 ? "" : "s")` | 3000 |  | caspar-rundown-io autosave.rs | FIXED: shown 4 s instead of 3 s |
| `Widgets/Rundown/RundownWidget.cpp:1221` | `"Reloading rundown..."` | 3000 |  | host/rundown_file.rs `reload`, app.rs (repository) | FIXED: 4 s, no trailing empty message |
| `Widgets/Rundown/RundownWidget.cpp:1225` | `""` | 3000 |  | host/rundown_file.rs `reload`, app.rs (repository) | FIXED: was missing |
| `Widgets/Rundown/RundownMovieWidget.cpp:1253` | `QString("FROZEN: %1 on %2 channel %3 has not moved for three seconds") .arg(this->model.getLabel().isEmpty(...` | 8000 | yes | caspar-onair engine `FrozenCheck` -> `Output::Frozen` -> hosted.rs `frozen` | FIXED (G3) |
| `Widgets/Rundown/RundownTreeBaseWidget.cpp:2155` | `QString("Could not read %1 as a picture").arg(QFileInfo(imagePath).fileName())` | 4000 | yes | rundown_vm.rs `set_reference_image` | FIXED (G4) |
| `Widgets/Rundown/RundownTreeBaseWidget.cpp:2166` | `QString("Reference image set from %1").arg(QFileInfo(imagePath).fileName())` | 3000 |  | rundown_vm.rs `set_reference_image` | FIXED (G4) |
| `Widgets/Rundown/RundownTreeBaseWidget.cpp:2254` | `reason` | 3000 |  | host/drag_drop.rs -> rundown_vm messages | OK |
| `Widgets/Rundown/RundownTreeBaseWidget.cpp:2367` | `DropRules::nothingLandedNotice()` | 3000 |  | host/drag_drop.rs | OK |
| `Widgets/Rundown/RundownTreeBaseWidget.cpp:2377` | `DropRules::copiedNotice(true)` | 3000 |  | host/drag_drop.rs | OK |
| `Widgets/Rundown/RundownTreeBaseWidget.cpp:2425` | `DropRules::nothingLandedNotice()` | 3000 |  | host/drag_drop.rs | OK |
| `Widgets/Rundown/RundownTreeBaseWidget.cpp:2561` | `"Updating rundown..."` | 3000 |  | caspar-rundown repository.rs | OK |
| `Widgets/Rundown/RundownTreeBaseWidget.cpp:2596` | `""` | 3000 |  | caspar-rundown repository.rs | OK |
| `Widgets/Rundown/RundownShellCommandWidget.cpp:295` | `QString("Shell: killed \"%1\"").arg(this->command.getCommandLine())` | 3000 |  | caspar-playout shell_command.rs -> onair_host.rs | FIXED: passed 0; but GAP G5 (shell items do not run) |
| `Widgets/Rundown/RundownShellCommandWidget.cpp:311` | `QString("Shell commands are turned off \xe2\x80\x94 refused \"%1\"").arg(commandLine)` | 3000 |  | shell_command.rs | FIXED timeout; GAP G5 |
| `Widgets/Rundown/RundownShellCommandWidget.cpp:350` | `QString("Shell: \"%1\" exited %2").arg(commandLine).arg(exitCode)` | 3000 |  | shell_command.rs | FIXED timeout; GAP G5 |
| `Widgets/Rundown/RundownShellCommandWidget.cpp:370` | `QString("Shell: %1").arg(message)` | 3000 |  | shell_command.rs | FIXED timeout; GAP G5 |
| `Widgets/Rundown/RundownShellCommandWidget.cpp:392` | `QString("Shell: \"%1\" timed out after %2s and was killed") .arg(commandLine).arg(this->command.getTimeout())` | 3000 |  | shell_command.rs | FIXED timeout; GAP G5 |
| `Core/LibraryManager.cpp:77` | `"Refreshing library..."` | 3000 |  | caspar-core library_manager.rs -> bus -> services.rs | OK |
| `Core/ThumbnailWorker.cpp:66` | `QString("Retrieving thumbnail %1...").arg(this->currentName)` | 3000 |  | caspar-core thumbnail_worker.rs -> bus | OK |
| `Shell/Main.cpp:530` | `QString("SAFE START: %1 are off. Start the client normally to have them back.") .arg(StartupGuard::safeStar...` | 30000 | yes | app.rs startup | OK (important) |
| `Shell/Main.cpp:534` | `"The client did not close normally last time. Help > Collect a Bug Report includes what Windows recorded ab...` | 20000 | yes | app.rs startup | OK (important) |

### Messages only the Rust shell shows

| Rust | Message | Why |
|---|---|---|
| `app.rs` startup | `Unable to open database: ...` (sticky, important) | C++ logs `qCritical` and goes on without saying so on screen; kept (an operator should see it) |
| `host/rundown_file.rs` recovery | `N more recovered rundowns need a tab of their own: kept for the next start` (20 s, important) | the Rust window has one rundown tab for now; goes when tabs land (`caspar-rundown-tabs`) |
| `host/repository.rs` | repository download that does not parse (5 s, important) | C++ only leaves the paste error in `lastParseError` and shows an empty rundown; kept as a visible warning |
| `hosted.rs`, `rundown_vm.rs`, `host/inspector.rs` | `<what>: waits for the part of the client that does it` (3 s) | stand-ins for wiring not done yet; each is a gap below. **Removed** in this pass: `Opening <path> needs the rundown file port; not opened.` (Rundown Versions' Open in a New Tab now opens the file) |

## Server Status panel

The C++ panel is driven by signals; the Rust panel (`caspar_panel_status::server_status`) reads its
host (`hosted.rs` `ServerStatusHost for ShellHost`) every frame and is fed device events by
`server_status_feed.rs`. Pull instead of push changes nothing visible except where noted.

| C++ slot / timer | What it shows | Rust | Result |
|---|---|---|---|
| `deviceAdded` / `deviceRemoved` | one row per server, channel lock grid rebuilt | `ServerStatusFeed` -> `servers_changed`; rows from `host.servers()` | OK |
| `deviceConnectionStateChanged` | green/red AMCP dot, Connect/Disconnect text, media dot red on loss | `connection_changed` (drops the media light) | OK |
| `deviceConnectionStateChanged` + 5 s | release mark re-read (server reports its version late) | release mark is computed every frame from the version | OK (shows as soon as the version is known) |
| `deviceMediaChanged` | media dot green, CLS listing succeeded | `listing_succeeded(.., "CLS")` | OK |
| `deviceTemplateChanged` / `DataChanged` / `ThumbnailChanged` | listing succeeded (clears a standing refusal) | `listing_succeeded` with TLS / DATA LIST / THUMBNAIL LIST | OK |
| `commandFailed` | refusal banner + tooltip (`StandingFailures`) | `command_failed`, `failure_banner` | OK |
| `recheckTimer` (30 s) | re-sends refused listings | `due_rechecks` | OK |
| Connect button, `DisconnectMode` ask/hidden | confirm box, hidden button | `ServerStatusSettings::disconnect_mode` | OK |
| `channelLockChanged` / `timedLockTick` | lock button 🔒/🔓, `m:ss` countdown | `lock_look` from `host.is_locked` / timed locks | OK |
| `frozenFlash` (`FrozenOutputs::changed`) | `!` flashing on a frozen channel, tooltip | `set_frozen(host.frozen_channels())`, `frozen_look` | OK: lit by the movie rows since G3 was fixed |
| `previewModeChanged` / `previewModifierHeld` | PVW button colour, lighter while the modifier is held | `pvw_look` | OK |
| `autostepModeChanged` | STEP button colour | `step_look` | OK |
| `cacheStatusTimer` -> `updateCacheStatus` | cache row dot, label, tooltip, Bypass/Serve/Off | `cache_row(host.cache_status())` (PR #136) | OK |
| `cacheStatusTimer` -> `updateRelayStatus` | relay row: checking / not checked yet / ago | `relay_row(host.relay_status())` (PR #136) | OK |
| `ServerReleaseWatcher::changed` | ≡ button highlighted, "newer release" tooltip | `newer_release`, `process_tooltip` (PR #90) | OK |
| process menu, `setProcessBusy` | start/stop/restart, busy tooltip | `run_process_action`, `busy_text`, `poll_stops` | OK |
| `rebuildLayout` -> `updatePlacement` | which rows show (PVW, servers, locks, STEP) | `ServerStatusSettings::from_config` on rebuild | OK |
| collapse action | Expand / Collapse | `collapsed` | OK |

## Window title

| C++ | Text | Rust | Result |
|---|---|---|---|
| `MainWindow` constructor | `CasparCG Client v2.3.1 build <DEV_BUILD_ID>` (+ ` - SAFE START`) | `shell::window_title(safe_start)` | differs on purpose: ` - RUST` after the build (`ui/title-says-rust`) |
| `activeRundownChanged` | the bare title while the rundown's `baseName()` is `New Rundown`, else `<title> - <path>` | `window::title_with_rundown`, recomputed every frame in `app.rs` from the focused tab | OK (pull: follows the focused tab, which is when C++ fires the event too) |
| Fired from | open, save, save as, new, recovery, tab switch | the focused tab's path | OK |

## Gaps found by this audit

Fixed in the follow-up (same PR branch):

- **G1. Restart after Settings.** `Restart the Client?` with the restart keys; Yes closes the window the
  ordinary way (unsaved rundowns asked about) and starts the client again once it has closed
  (`caspar_updater::restart`). A cancelled close, or any OS but Windows, says `The client was not
  restarted.` (4 s).
- **G3. Frozen clips.** `caspar-onair` watches each movie's OSC time as `RundownMovieWidget` does
  (`FrozenCheck` timer, Settings > Frozen clip alarm, `caspar_common::frozen_rules`) and reports
  `Output::Frozen`; the window sets the row's FROZEN badge, reports the channel to `FrozenOutputs` (the
  Server Status `!` flash) and shows `FROZEN: ...` (8 s, error). A row deleted while frozen is forgotten.
- **G4. Reference image drop on a row.** `Set Reference Image` undo step, `Reference image set from
  <file>` (3 s) or `Could not read <file> as a picture` (4 s, error); a locked rundown ignores it.
- **G6. Rundown Versions on an unsaved rundown** shows the information box (`Shell::notices`, drawn by
  the window one at a time).

Left to other threads:

- **G2. Missing-media scan** (`checkMissingMedia` and its status line): FIXED (item 194), `caspar-ui/src/host/missing_media.rs`. Check Before Going Live uses the same scan and marks the rows. As in the original a Library refresh does not scan again.
- **G5. HTTP and Shell Command items** do not run in the window yet (`hosted.rs` says `... waits for
  ...`); their status messages, whose timeouts are fixed here, show once they run: PR #159.
- Other `waits for ...` stand-ins still in the window: dragging between rundowns, dropping presets,
  stored data on a template row, rundown tab moves (`rundown_vm.rs`), Inspector Invoke/Update without a
  playout taker (`host/inspector.rs`). Menu commands and hotkey actions (`app.rs`): **removed** in item 200; every command and action has a handler, which `app::sweep_tests::every_command_and_action_has_a_handler` checks, and one added without a handler is a log warning, not a status line.

## Through a show (item 412)

[`status-show.md`](status-show.md) plays one scripted show on both clients and compares, step by step,
what the status line shows and for how long, the window title and the tab titles, read over AT-SPI
(`tools/acceptance/status-show.txt`, `tools/acceptance/surfaces.py`). Against a C++ build with the
decided fixes everything matches, FROZEN alarms included. An unpatched C++ build also raises the FROZEN
alarm on a clip that ended on its last frame (known issue 72, decided "fix both"); only
`--cpp-without-decided-fixes` reads those C++ lines as cleared.

Status messages that come while the window is minimized are posted as they come, with their own time
and timeout, as `StatusBarWidget::statusbar` does (the show does not minimize; tested by
`a_status_message_while_minimized_is_posted_when_it_comes`).
