# Dialog chrome and message boxes: C++ vs Rust (items 230, 231)

Every `QMessageBox`, `QInputDialog` and `QDialogButtonBox` of the C++ client
(inkvolcano/casparcg-client `main` at `073ece65`), and how the Rust client
draws it. Qt decides the button order, the default button, where the focus
starts and what Enter and Esc do; those rules are ported once, in
`caspar_common::button_box` (data, no egui) and `caspar_common::dialog` (the
egui drawing), and every Rust dialog goes through them. Fixes made in this
pass are marked **FIXED**.

## How Qt does it, and how it is checked

`oracle/dialogs/build.sh` builds every button set-up the client uses
(`crates/caspar-common/tests/golden/dialogs.cases`) in Qt 6 itself, offscreen,
in all four platform layouts, and records the row, the default button, the
focus, and what Enter and Esc press. `crates/caspar-common/tests/dialogs_oracle.rs`
replays all 100 lines through the Rust rules; they match.

- **Order.** `QDialogButtonBox` lays buttons out by role, per platform
  (`QPlatformDialogHelper::buttonRoleLayouts`): Windows and unknown Linux
  desktops put OK before Cancel, macOS and GNOME put Cancel before OK (the
  accept button rightmost), KDE has its own. Actions go left of the stretch on
  macOS. On Linux the layout comes from the desktop exactly as Qt's Unix theme
  picks it (`XDG_CURRENT_DESKTOP`: only exactly `KDE` is KDE; GNOME, Cinnamon,
  Unity, MATE, Xfce and LXDE are GNOME; anything else Windows).
  `ButtonLayout::current()`.
- **Texts.** Standard buttons take the platform theme's texts: GNOME says
  "Close without Saving" for Discard, macOS "Don't Save". Mnemonics (`&Yes`)
  are drawn without the `&`.
- **Default and focus.** An explicit `setDefaultButton` also takes the focus.
  Otherwise the first focusable button in tab (layout) order gets the focus and
  is the default while it has it; with no focusable button the first
  accept-role button is the default; failing that there is none. So
  `QMessageBox::question(Yes | No)` defaults to **Yes on Windows/KDE and No on
  macOS/GNOME**, and a box whose buttons are all `Qt::NoFocus` with no accept
  button (the client's unsaved-changes prompts) has no default: **Enter does
  nothing there**.
- **Esc.** In a message box Esc presses the escape button: the explicit one,
  else Cancel, else the only button, else the one reject-role (then the one
  no-role) button; with none, Esc does nothing. In any other dialog Esc
  rejects (`QDialog::reject`).
- **Plain push-button rows** (the `.ui` dialogs, Readiness, Rundown Versions,
  Server Download, Settings) keep their order on every platform
  (`FixedRow`). Every `.ui` OK button is `&OK` with `Qt::NoFocus`: Enter does
  nothing in those dialogs, Alt+O presses OK, Esc closes them. Checked by the
  oracle's `fx` cases.

## Dialogs on the helper

| C++ dialog | Buttons | Rust | Result |
|---|---|---|---|
| FindReplaceDialog | QDialogButtonBox: Show, Find All (setDefault), Replace All + Close | caspar-ops `ui/dialogs.rs` FindReplaceWindow | **FIXED**: Close was always rightmost and the actions in reverse; Enter did nothing, Esc did nothing. Now the platform order, Enter = Find All, Esc closes (while the window is the active one) |
| ReadinessDialog | Show, Check Again, stretch, Close | ReadinessWindow | **FIXED**: Esc and Enter (Show) |
| RundownVersionsDialog | Open in a New Tab, Put Back..., stretch, Open Folder, Close; Put Back asks Yes/No (No default) | RundownVersionsWindow | **FIXED**: Esc; the Put Back question and its warning answered no key (Qt: No is the default and Esc presses No) |
| UpdateDialog | QDialogButtonBox: 5 actions + Close | caspar-updater `ui.rs` | **FIXED**: platform order (macOS: actions left), Esc closes |
| install / roll back / put back confirmations | Cancel \| OK (renamed), Cancel default, Question icon, informative text | `ui.rs` confirm() | **FIXED**: was "Cancel, OK" with no default and no Esc |
| ServerDownloadDialog | Refresh List, Open Folder, stretch, Download and Install (setDefault), Close | `ui.rs` | **FIXED**: no stretch, no default, no Esc |
| Download/Switch/Stop questions | Yes \| No (Switch: No default) | `ui.rs` question() | **FIXED**: buttons read "Cancel, Yes" |
| Bug report box | Open Folder (action) + Close; nothing collected: warning with OK | BugReportDialog | **FIXED**: order, Esc; the warning shows OK as Qt adds it |
| PresenterOutputDialog | QDialogButtonBox: Put On, Take Off + Close | caspar-preview `presenter_output.rs` | **FIXED**: platform order, Esc |
| SheetsActionsDialog | Save \| Cancel; Edit Action: OK \| Cancel | caspar-sheets `actions_dialog.rs` | **FIXED**: platform order, Enter, Esc |
| SimpleIconDialog | OK \| Cancel | caspar-panel-settings `info_dialogs.rs`, caspar-ops Simple Mode | **FIXED**: platform order, Enter, Esc |
| QInputDialog (Save/Rename Layout, Push to the source, Timed Channel Lock, Auto-Loop Delay, Export As-Run Log, Add machine) | OK \| Cancel, field focused | modal.rs `input_dialog`, server_status.rs, panel.rs, as_run_export.rs, caspar-push | **FIXED**: platform order, Esc cancels, Enter = OK everywhere |
| DeviceDialog, OscOutputDialog, ImportDeviceDialog | `&OK` only (NoFocus) | caspar-panel-settings `device_dialog.rs` | **FIXED**: the Rust dialogs had an extra Cancel button. Now OK alone on the right, Alt+O, Esc cancels (the title bar close box too) |
| AboutDialog, HelpDialog | `&OK` (NoFocus) | `info_dialogs.rs` ok_row | **FIXED**: Alt+O, Esc |
| PresetDialog | `&OK` (NoFocus) | caspar-panel-library `presets.rs` | **FIXED**: Enter in the name accepted; in Qt it does nothing (no default button). Alt+O and Esc as Qt |
| KeyValueDialog | `&OK` (focusable) | caspar-panel-inspector `key_value_dialog.rs` | **FIXED**: Enter in a field now presses OK, as the dialog's default |
| SettingsDialog | Reset Section..., stretch, Cancel, `&OK` (all NoFocus) | `settings_dialog.rs` | **FIXED**: Alt+O. Enter does nothing, Esc cancels (already), except while a combo list is open (the list closes) |
| OpenRundownFromUrlDialog | `&OK` (NoFocus) | caspar-panel-rundown `open_from_url.rs` | OK: its own key handling is checked by `oracle/open_from_url` |

## Every message box

Generated by `python3 tools/message-box-audit.py <casparcg-client>` (`--check`
fails CI-style when a box has no Rust counterpart on the helper). "Rust" is
where the title literal lives; "see note" rows are drawn elsewhere, as noted.

| C++ | Kind | Title | Buttons | Default | Esc | Notes | Rust | Helper |
|---|---|---|---|---|---|---|---|---|
| src/Push/AssignmentsDialog.cpp:423 | question | Machines taking nothing | Yes|No | No |  |  | crates/caspar-push/src/assignments.rs | see note |
| src/Push/AssignmentsDialog.cpp:539 | input getText | Add machine | Ok|Cancel |  |  | QInputDialog | crates/caspar-push/src/main.rs | yes |
| src/Push/PushWindow.cpp:1161 | question | Clear from the relay | Yes|No | No |  |  | crates/caspar-push/src/window.rs | see note |
| src/Shell/Main.cpp:441 | warning | CasparCG Client | Safe Start:Accept|Start Normally:Reject | safeButton |  | informative text | crates/caspar-ndi/src/receiver.rs, crates/caspar-ops/src/template_installer.rs, crates/caspar-sheets/src/run_sheet.rs, crates/caspar-ui/src/shell.rs | see note |
| src/Widgets/BugReport.cpp:416 | warning | Bug Report | (Ok added by Qt) |  |  |  | crates/caspar-ui/src/host/help.rs, crates/caspar-ui/src/menu.rs | see note |
| src/Widgets/DeviceDialog.cpp:174 | warning (Attention.png) | Add Device | Ok |  |  | buttons Qt::NoFocus | crates/caspar-panel-settings/src/device_dialog.rs, crates/caspar-panel-settings/src/settings_dialog.rs | yes |
| src/Widgets/DeviceDialog.cpp:193 | warning (Attention.png) | Add Device | Ok |  |  | buttons Qt::NoFocus | crates/caspar-panel-settings/src/device_dialog.rs, crates/caspar-panel-settings/src/settings_dialog.rs | yes |
| src/Widgets/DeviceDialog.cpp:280 | information (Information.png) | Test Connection | Ok |  |  | buttons Qt::NoFocus | crates/caspar-core/src/connection_test.rs, crates/caspar-panel-settings/src/device_dialog.rs | yes |
| src/Widgets/Inspector/InspectorMetadataWidget.cpp:244 | warning | Reference Picture | Ok |  |  |  | crates/caspar-panel-inspector/src/sections.rs | yes |
| src/Widgets/Inspector/InspectorMetadataWidget.cpp:278 | warning | Reference Image | Ok |  |  |  | crates/caspar-panel-inspector/src/sections.rs | yes |
| src/Widgets/LayoutPresetBar.cpp:106 | input getText | Save Layout | Ok|Cancel |  |  | QInputDialog | crates/caspar-panel-settings/src/layout_editor.rs | yes |
| src/Widgets/LayoutPresetBar.cpp:115 | information | Save Layout | Ok |  |  |  | crates/caspar-panel-settings/src/layout_editor.rs | yes |
| src/Widgets/LayoutPresetBar.cpp:126 | question | Save Layout | Yes|No | No |  |  | crates/caspar-panel-settings/src/layout_editor.rs | yes |
| src/Widgets/LayoutPresetBar.cpp:190 | information | Apply Layout | Ok |  |  |  | crates/caspar-panel-settings/src/layout_editor.rs | yes |
| src/Widgets/LayoutPresetBar.cpp:221 | input getText | Rename Layout | Ok|Cancel |  |  | QInputDialog | crates/caspar-panel-settings/src/layout_editor.rs | yes |
| src/Widgets/LayoutPresetBar.cpp:236 | information | Rename Layout | Ok |  |  |  | crates/caspar-panel-settings/src/layout_editor.rs | yes |
| src/Widgets/LayoutPresetBar.cpp:255 | question | Delete Layout | Yes|No | No |  |  | crates/caspar-panel-settings/src/layout_editor.rs | yes |
| src/Widgets/MainWindow.cpp:295 | warning (Attention.png) | Recover Rundowns | Open:Accept|Delete:Destructive|Not Now:Reject | open | later | informative text, buttons Qt::NoFocus | crates/caspar-rundown-io/src/recovery.rs, crates/caspar-ui/src/host/rundown_file.rs | yes |
| src/Widgets/MainWindow.cpp:390 | warning | Export Run Sheet | Ok |  |  |  | crates/caspar-ui/src/host/sheets.rs | yes |
| src/Widgets/MainWindow.cpp:784 | information | Export As-Run Log | Ok |  |  |  | crates/caspar-ui/src/host/as_run_export.rs | yes |
| src/Widgets/MainWindow.cpp:792 | input getItem | Export As-Run Log | Ok|Cancel |  |  | QInputDialog | crates/caspar-ui/src/host/as_run_export.rs | yes |
| src/Widgets/MainWindow.cpp:809 | warning | Export As-Run Log | Ok |  |  |  | crates/caspar-ui/src/host/as_run_export.rs | yes |
| src/Widgets/MainWindow.cpp:1235 | question | Restart the Client? | Yes|No | No |  |  | crates/caspar-ui/src/app.rs | yes |
| src/Widgets/OscOutputDialog.cpp:84 | warning (Attention.png) | Add OSC Output | Ok |  |  | buttons Qt::NoFocus | crates/caspar-panel-settings/src/catalog.rs, crates/caspar-panel-settings/src/device_dialog.rs, crates/caspar-panel-settings/src/settings_dialog.rs | yes |
| src/Widgets/OscOutputDialog.cpp:103 | warning (Attention.png) | Add OSC Output | Ok |  |  | buttons Qt::NoFocus | crates/caspar-panel-settings/src/catalog.rs, crates/caspar-panel-settings/src/device_dialog.rs, crates/caspar-panel-settings/src/settings_dialog.rs | yes |
| src/Widgets/Rundown/RundownTreeWidget.cpp:1535 | warning | Could not open rundown | Ok |  |  |  | crates/caspar-rundown-io/src/file.rs | see note |
| src/Widgets/Rundown/RundownTreeWidget.cpp:2286 | input getInt | Auto-Loop Delay | Ok|Cancel |  |  | QInputDialog | crates/caspar-panel-rundown/src/menus.rs | see note |
| src/Widgets/Rundown/RundownWidget.cpp:737 | warning (Attention.png) | Close Rundown | Yes|No|Cancel |  |  | buttons Qt::NoFocus | crates/caspar-panel-rundown/src/panel.rs, crates/caspar-panel-rundown/src/unsaved.rs, crates/caspar-rundown-io/src/prompts.rs, crates/caspar-ui/src/host/rundown_file.rs, crates/caspar-ui/src/menu.rs | yes |
| src/Widgets/Rundown/RundownWidget.cpp:967 | warning (Attention.png) | Quit Application | Yes|No|Cancel |  |  | buttons Qt::NoFocus | crates/caspar-panel-rundown/src/unsaved.rs, crates/caspar-rundown-io/src/prompts.rs, crates/caspar-ui/src/host/rundown_file.rs | yes |
| src/Widgets/RundownVersionsDialog.cpp:68 | information | Rundown Versions | Ok |  |  |  | crates/caspar-ui/src/host/ops.rs | see note |
| src/Widgets/RundownVersionsDialog.cpp:170 | question | Put Back | Yes|No | No |  |  | crates/caspar-ops/src/ui/dialogs.rs | yes |
| src/Widgets/RundownVersionsDialog.cpp:180 | warning | Put Back | Ok |  |  |  | crates/caspar-ops/src/ui/dialogs.rs | yes |
| src/Widgets/RundownVersionsDialog.cpp:191 | warning | Put Back | Ok |  |  |  | crates/caspar-ops/src/ui/dialogs.rs | yes |
| src/Widgets/ServerConfigDialog.cpp:249 | question | Open Other File | Yes|No |  |  |  | crates/caspar-panel-settings/src/server_config.rs | yes |
| src/Widgets/ServerConfigDialog.cpp:261 | question | Reload | Yes|No |  |  |  | crates/caspar-panel-settings/src/server_config.rs, crates/caspar-push/src/main.rs, crates/caspar-ui/src/shortcuts/key_names.rs | yes |
| src/Widgets/ServerConfigDialog.cpp:306 | question | Server Config | Save|Discard|Cancel | Save |  |  | crates/caspar-panel-settings/src/server_config.rs | yes |
| src/Widgets/ServerConfigDialog.cpp:593 | question | Remove | Yes|No |  |  |  | crates/caspar-ops/src/ui/simple_mode.rs, crates/caspar-panel-rundown/src/panel.rs, crates/caspar-panel-settings/src/server_config.rs, crates/caspar-push/src/main.rs, crates/caspar-sheets/src/actions_dialog.rs | yes |
| src/Widgets/ServerConfigDialog.cpp:944 | question | Save | Yes|No | No |  |  | crates/caspar-common/src/button_box.rs, crates/caspar-panel-rundown/src/panel.rs, crates/caspar-panel-settings/src/server_config.rs, crates/caspar-push/src/main.rs, crates/caspar-settings/src/layout.rs, crates/caspar-ui/src/menu.rs, crates/caspar-ui/src/shortcuts/key_names.rs | yes |
| src/Widgets/ServerConfigDialog.cpp:987 | question | Restart Server | Yes|No | No |  |  | crates/caspar-panel-settings/src/server_config.rs, crates/caspar-panel-status/src/server_status.rs | yes |
| src/Widgets/ServerDownloadDialog.cpp:230 | question | Stop Download | Yes|No |  |  |  | crates/caspar-updater/src/ui.rs | yes |
| src/Widgets/ServerDownloadDialog.cpp:530 | question | Download and Install | Yes|No |  |  |  | crates/caspar-updater/src/ui.rs | yes |
| src/Widgets/ServerDownloadDialog.cpp:841 | question | Switch Server | Yes|No | No |  |  | crates/caspar-updater/src/ui.rs | yes |
| src/Widgets/ServerStatusPanelWidget.cpp:530 | question | Disconnect? | Yes|No |  |  |  | crates/caspar-panel-status/src/server_status.rs | yes |
| src/Widgets/ServerStatusPanelWidget.cpp:825 | question | title | Yes|No |  |  |  | crates/caspar-common/src/ograf_manifest.rs, crates/caspar-common/src/ograf_manifest/tests.rs, crates/caspar-sheets/src/panel.rs | see note |
| src/Widgets/ServerStatusPanelWidget.cpp:829 | warning | Not Stopped | Ok |  |  |  | crates/caspar-panel-status/src/server_status.rs | yes |
| src/Widgets/ServerStatusPanelWidget.cpp:868 | warning | Not Started | Ok |  |  |  | crates/caspar-panel-status/src/server_status.rs | yes |
| src/Widgets/ServerStatusPanelWidget.cpp:908 | warning | Not Started | Ok |  |  |  | crates/caspar-panel-status/src/server_status.rs | yes |
| src/Widgets/ServerStatusPanelWidget.cpp:932 | warning | Not Started | Ok |  |  |  | crates/caspar-panel-status/src/server_status.rs | yes |
| src/Widgets/ServerStatusPanelWidget.cpp:1103 | input getInt | Timed Channel Lock | Ok|Cancel |  |  | QInputDialog | crates/caspar-panel-status/src/server_status.rs | yes |
| src/Widgets/SettingsDialog.cpp:642 | question | Clear Sheet Cache | Cancel|Yes | Cancel |  | informative text | crates/caspar-panel-settings/src/settings_dialog.rs | yes |
| src/Widgets/SettingsDialog.cpp:1157 | input getText | Push to the source | Ok|Cancel |  |  | QInputDialog | crates/caspar-panel-settings/src/settings_dialog.rs | yes |
| src/Widgets/SettingsDialog.cpp:1889 | question | Reset Section to Defaults | Yes|Cancel |  |  |  | crates/caspar-panel-settings/src/settings_dialog.rs | yes |
| src/Widgets/SettingsDialog.cpp:3666 | warning | Add Device | Ok |  |  |  | crates/caspar-panel-settings/src/device_dialog.rs, crates/caspar-panel-settings/src/settings_dialog.rs | yes |
| src/Widgets/SettingsDialog.cpp:4197 | information (Information.png) | Database | Ok |  |  | buttons Qt::NoFocus | crates/caspar-panel-settings/src/catalog.rs, crates/caspar-panel-settings/src/settings_dialog.rs | yes |
| src/Widgets/ShotboxPanelWidget.cpp:466 | question | Clear Shotbox | Yes|No |  |  |  | crates/caspar-ops/src/ui/shotbox.rs | yes |
| src/Widgets/UpdateDialog.cpp:857 | question | Roll back and restart | Cancel|Ok | Cancel |  | informative text, OK renamed | crates/caspar-updater/src/client_update.rs | see note |
| src/Widgets/UpdateDialog.cpp:948 | question | Put back the previous build | Cancel|Ok | Cancel |  | informative text, OK renamed | crates/caspar-updater/src/client_update.rs | see note |

57 boxes, 0 without a counterpart on the shared helper.

## Findings fixed in the boxes

- Unsaved changes (Close Rundown / Quit Application): Rust drew Cancel, No,
  Yes on every platform and pressed Yes (save) on Enter. Qt: Yes, No, Cancel
  on Windows/KDE (Cancel, No, Yes on macOS/GNOME), and with every button
  `Qt::NoFocus` there is no default, so **Enter does nothing**. **FIXED**.
- Recover Rundowns: the order was fixed to Windows'; macOS reads Delete, gap,
  Not Now, Open. Enter = Open, Esc = Not Now as before. **FIXED**.
- Question boxes with a default of No (Restart the Client?, Save with
  stopping problems, Restart Server, Replace/Delete Layout, Put Back, Push's
  two) defaulted to Yes in Rust. **FIXED**: `Prompt::with_default`.
- Clear Sheet Cache: Cancel is the default and the cache folder is
  informative text, not part of the question. **FIXED**.
- Icons: Add Device / Add OSC Output name and address clashes use the
  client's Attention picture (a warning), "Failed to add device" is a
  `QMessageBox::warning`; Rust showed them as information. **FIXED**.
- Esc in Rust's own modals often did nothing (Shotbox Clear, Server Status
  confirm, Rundown Versions); clicking outside some of them answered No. Qt
  ignores clicks outside a modal box. **FIXED**: Esc follows the escape-button
  rule, outside clicks do nothing.

## Not the same, on purpose or for now

- Window title bars: egui draws message boxes inside the main window, with
  the title as a bold first line, not as a separate OS window. On Windows Qt
  greys the title bar close box of a box without an escape button; there is no
  such box here.
- The GNOME theme puts icons on standard buttons; the Rust buttons have none.
- On macOS Qt 6.4 draws `QMessageBox` itself (the native NSAlert came in 6.5),
  which is what the Rust box copies.
- The safe-start question is the one box with a window of its own: the client
  window opens as the box (its size, title, Fusion's light look and Qt's own
  warning triangle) and becomes the main window once it is answered
  (`caspar_ui::Starting`, item 392). Its picture is in
  [docs/parity/empty-error-first-start.md](empty-error-first-start.md).
- Message box text is not selectable or copyable with Ctrl+C as Qt's is.
