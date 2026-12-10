# Beeps and window attention: C++ vs Rust (item 428)

Every sound, taskbar flash, dock bounce, raise and activate of the C++ client
(inkvolcano/casparcg-client `main` at `073ece65`, Qt 6.5.3), when it happens,
and what the Rust window does at the same moment.

## What the C++ client calls

A search of `src/` for `QApplication::beep`, `QApplication::alert`,
`QSound`/`QSoundEffect`, `QSystemTrayIcon`, `FlashWindow`,
`requestUserAttention`, `activateWindow`, `raise()`, `setWindowState` and
`showNormal` finds:

- **No `beep()` and no `alert()`.** The client never beeps on invalid input,
  never flashes its taskbar button or bounces its dock icon on a remote
  trigger, an error or a finished download. The Rust client does not either.
- **Three one-window dialogs raise themselves.** `LogViewerDialog::openFor`
  (Help > Show Log...), `ServerConfigDialog::openFor` and
  `ServerDownloadDialog::openFor` (Server Status ≡ menu) keep a static
  `QPointer`; asking again while it is open calls `raise()` and
  `activateWindow()` (Server Config and Download also `show()`) and opens
  nothing new, whichever server was asked for.
- **Readiness Show activates the main window.** `ReadinessDialog::showSelected`
  (Show, or a double click on a finding) selects the row, scrolls to it and
  calls `tree->window()->activateWindow()`, so the keys go to the rundown
  while the check stays open over it.
- Every other `raise()` is a child widget's stacking order (badges, overlays,
  the clock's digits), not window attention. `setWindowState` is the full
  screen toggles of the main window and Live (not attention either).

## What Qt adds by itself

Read from Qt 6.5.3 (`qwindowsuiaaccessibility.cpp`, `qmessagebox.cpp`,
`qmenu.cpp`, `qwindowswindow.cpp`, `qwindowscontext.cpp`):

- **Message boxes play a system sound on Windows.** `QMessageBox::showEvent`
  sends `QAccessible::Alert`, and the Windows plugin plays
  `SystemAsterisk` (Information), `SystemExclamation` (Warning) or
  `SystemHand` (Critical). Question boxes, boxes without an icon and boxes with
  a picture (`setIconPixmap` sets the icon to `NoIcon`: the client's
  Attention.png and Information.png boxes) are silent.
- **Menus play "MenuPopup" on Windows.** `QMenu::popup` sends
  `PopupMenuStart`, for each menu bar menu, context menu, tool button menu and
  submenu. Combo box lists are not `QMenu`s and are silent. Windows' sound
  schemes leave "Menu pop-up" empty, so only an operator who set a sound hears
  it.
- **Both are gated twice.** Qt plays nothing until a UI Automation client has
  asked for the window's tree (`m_accessibleActive`: Narrator, the touch
  keyboard, other assistive tools), and passes `SND_NODEFAULT` after checking
  `HKCU\AppEvents\Schemes\Apps\.Default\<alias>\.Current`, so a sound set to
  "(None)" stays silent rather than falling back to the default ding.
- **The message box is an alert to screen readers** on every OS
  (`QAccessibleMessageBox` has the `AlertMessage` role).
- **`activateWindow()` on Windows** is `SetForegroundWindow` (no
  `AlwaysActivateWindow` option in the client), so when another application
  is in front Windows flashes the taskbar button instead of activating.
- **A window blocked by a modal dialog** is disabled (`WS_DISABLED`); when it
  is activated anyway (taskbar, Alt+Tab), Qt flashes the modal dialog's
  taskbar entry (`alertWindow`, `FLASHW_TRAY`, 10 times at the caret blink
  rate). A click on the disabled window makes Windows itself ding and flash
  the dialog.
- Linux and macOS: Qt plays no sounds and requests no attention for any of
  these.

## The Rust window

| Moment | C++ | Rust | Where |
|---|---|---|---|
| Information box appears | `SystemAsterisk` (Windows) | same | `caspar_common::dialog::MessageBox::show` → `caspar_common::attention::message_box_shown` |
| Warning box appears | `SystemExclamation` (Windows) | same | same |
| Critical box appears | `SystemHand` (Windows) | same (the client has none) | same |
| Question / picture / no-icon box | silent | silent | same |
| Bug report result (Warning or Information box) | its sound, an alert to screen readers | same (`attention::alert_window`) | `caspar_updater::ui::BugReportDialog::ui` |
| Any menu or submenu opens | `MenuPopup` (Windows, if set) | same | `caspar_common::attention::watch_menus` (egui popups whose role is Menu; combo lists are list boxes) |
| Combo box list opens | silent | silent | same; the Inspector's Output Target, Invoke function, watch Folder and NDI Source lists (QComboBoxes in the C++, egui menus in Rust) are marked list boxes by `attention::combo_list` |
| Before an accessibility client asked | silent | silent | `attention::accessibility_active` (AccessKit turns on at the same first request) |
| Sound set to "(None)" in the scheme | silent | silent | `caspar_screens::sound` (registry check + `SND_NODEFAULT`) |
| Message box, screen readers | alert | alert (`Role::AlertDialog`) | `MessageBox::show` |
| Show Log... while the viewer is open | raise + activate | same | `caspar_ui::host::help::Help::open_log` → `attention::raise_window` |
| Server Config... while one is open (any server) | raise + activate | same | `Help::open_server_config` → `ServerConfigWindow::raise` |
| Download Server... while one is open (any server) | raise + activate, still one window | same (**FIXED**: Rust opened one window per server) | `Help::open_server_download` |
| Readiness Show / double click | select, scroll, activate main window: the window shortcuts (F2) work at once, the focus goes back to the main window's focus widget | same: the check stops holding the keys (`dialog::deactivate_window`), the widget focused when the check opened gets the focus back (the rundown tree when none was) | `caspar_ui::host::ops::OpsHost::windows` → `attention::activate_main_window` |
| Activate while another app is in front | Windows flashes the taskbar | eframe's `ViewportCommand::Focus` (winit `focus_window`) | `attention::activate_main_window` |
| beep / alert / flash / bounce elsewhere | never | never | |

The sounds are queued in egui's memory while the frame draws and played once a
frame after it by `caspar_ui::attention::pump` (called from
`CasparApp::ui`), through `caspar_screens::sound::play_system_sound`
(`PlaySoundW` with `SND_ALIAS | SND_ASYNC | SND_NODEFAULT | SND_NOWAIT`, as
Qt). On Linux and macOS that is a no-op, as in Qt. `watch_menus` allocates
nothing while no popup is up and no accessibility client has asked: it looks
only at layers that drew this pass (the per-frame allocation gates, item 344).

## Left, and why

- **Safe Start box.** The C++ `QMessageBox` in `main` follows the rules above;
  the Rust one is the system's own message box (`rfd`, shown before the
  window exists), which on Windows plays "Exclamation" whether or not an
  accessibility client has asked. `ui/safe-start-native-sound` in
  crates/caspar-ui/DIFFERENCES.md.
- **Activating from behind.** Qt's `SetForegroundWindow` lets Windows flash
  the taskbar instead; winit's `focus_window` forces the window to the front.
  None of the moments above can happen from behind (each is the operator's
  own click in the client), so the difference is not visible.
- **Blocked-window flash.** On `main` the dialogs are drawn inside the main
  window, so nothing is blocked at the OS level. When dialogs become owned OS
  windows (EL-2, PR #380, `caspar_screens::modal` with `EnableWindow`),
  Windows gives the ding and dialog flash on a click by itself; Qt's extra
  `FLASHW_TRAY` on the modal when the blocked window is activated (taskbar,
  Alt+Tab) should go there, on the root viewport's `Focused(true)` while a
  modal OS window is open.
- **Own menus.** A menu drawn without egui's `Popup` (item 382's `QMenu`
  drawing) must give its area the Menu role for `watch_menus` to hear it.

## Tests

- `caspar-common` `attention::tests`: Qt's `alertSound` table, the
  accessibility gate, one `MenuPopup` per menu and submenu that opens, combo
  lists silent, activate only when another window is active.
- `caspar-common` `dialog::tests`: a message box sounds once when it
  appears, a question box is silent, the box is an AlertDialog.
- `caspar-ui` `host::help::tests::asking_again_raises_the_open_window` and
  `commands_open_their_windows_once` (one Download window).
- `caspar-screens` `sound::tests` (Windows CI: the registry check and
  `PlaySoundW` return at once; an alias with no sound has none).
