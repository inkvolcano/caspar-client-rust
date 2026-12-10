# What reopens at start (item 401)

What each client shows when it starts again, after a normal quit and after a
crash, read from the C++ sources (`Shell/Main.cpp`, `Widgets/MainWindow.cpp`,
`Widgets/Rundown/RundownWidget.cpp`, the panels) and checked against the Rust
window. Layout rows (panel order, heights, collapsed panels, Simple Mode) are
covered by [layout-carryover.md](layout-carryover.md) and not repeated here.

| What | C++ client | Rust client |
|---|---|---|
| Rundowns and tabs | One empty "New Rundown" tab. Nothing the last session had open is reopened; Open Recent lists them. `-r <file>` opens that one (`loadConfiguration`). | The same (`host/rundown_file.rs`, `caspar-client` `--rundown`). |
| After a crash | The auto-save copies left behind are offered 500 ms after start (Open / Delete / Not Now); Open puts each in a new tab, so the last one is the current tab. 1.5 s after start the status bar says the client did not close normally. Not in a safe start. | The same (`RECOVERY_AFTER`, `startup::NOTICE_AFTER`); see `caspar-rundown-io.md` notes for the C++ bugs fixed there. |
| Current tab, split view | The first tab, not split. | The same. |
| Window size | `MainWindow.ui`'s 1460x950, cut to the work area (`constrainToScreen`); never stored. | The same (`window::DEFAULT_SIZE`, `ScreenClamp`). |
| Window position | Not stored. Qt places it (`QPlatformWindow::initialGeometry`): on Windows and macOS centred in the work area of the primary screen, or of the screen under the mouse pointer when there are several; when it is 8/9 of the work area or more across or down, at 0,0 instead (on a 1080p screen, or at 150 % and up on 1440p), which `constrainToScreen` then moves below or right of a task bar at the top or left. On X11 the window manager places it. | The same (`caspar_screens::opening`, applied by `ScreenClamp` on its first placement; X11 is left to the window manager as Qt does). Checked against Qt itself: `oracle/opening_geometry/build.sh` → `crates/caspar-screens/tests/golden/opening.golden` (28 desks, 1 to 3 screens, 100-250 %). |
| Maximised, fullscreen | Never maximised. Fullscreen with `-f` or Settings > Start in fullscreen: the window is created at Qt's spot first, so it fills that screen and comes back to that spot when it leaves fullscreen. | The same: the clamp moves the window to Qt's spot on its first frame and then asks for fullscreen (`ScreenClamp::start_fullscreen`). |
| Screen | As above: primary, or the pointer's screen. | The same. |
| Panel sizes | Stored heights (`<id>PanelHeight`), fitted to the screen; column widths are not stored. | The same (layout-carryover.md). |
| Library | Sort order (`LibrarySortBy`) and collapsed state are stored. The search text, the server filter and which groups are open are not: they start empty and closed. | The same (`caspar-panel-library` stores only `LibrarySortBy`). |
| Inspector | Every section open except Embedded Transform, Simple Mode and Template Settings; what an operator opens or closes lasts the session only. Duration and delay units are settings. | The same (`caspar-panel-inspector` `panel.rs`). |
| Settings dialog | A new dialog each time, on its first section (`setCurrentRow(0)`), unless opened for a section. | The same (`SettingsDialog::open` builds it fresh). |
| What's New | 10 s after start, when on (`WhatsNewDialog::showOnStartupIfEnabled`). | The same (`WHATS_NEW_AFTER`). |

## Window position in detail

`initialGeometry` works in device-independent pixels (egui points): the
window's inside (1460x950) is centred with `QRect::moveCenter` in the
screen's work area, converted to device-independent pixels around the
screen's top-left corner, when it is smaller than 8/9 of it both ways; the
result goes back to the screen's pixels. A window that does not fit keeps
0,0, which on a screen other than the primary can be off to one side
(`-960,100` for a 150 % screen right of a 100 % one); `constrainToScreen`
then moves it to the work area's top or left edge. On Windows a window whose
inside comes to 0,0 gets its *frame* at 0,0 (`QWindowCreationContext` treats
0,0 as "default"), otherwise the frame is out by its borders.

The pointer only matters with more than one screen (`effectiveScreen`).
`caspar_screens::cursor` reads it from `GetCursorPos` and
`NSEvent.mouseLocation`.
