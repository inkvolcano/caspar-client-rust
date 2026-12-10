# Window chrome, icons and cursors (item 383)

What the C++ `MainWindow` gives the desktop, against the Rust window. The X11
values come from `tests/visual/window-chrome/chrome_probe.py`, which starts a
client per layout under Xvfb (the same data as `capture.py`) and reads the
window's properties:

    DISPLAY=:91 python3 tests/visual/window-chrome/chrome_probe.py <binary> [layout ...]

## Title

| State | C++ (`MainWindow`) | Rust |
|---|---|---|
| Start | "CasparCG Client v2.3.1 build N" | the same (`shell::window_title`), plus " - RUST" once PR #342 is in (nick's decision) |
| Safe start | " - SAFE START" after it | the same |
| A saved rundown is the active tab | "<title> - <full path>" (`activeRundownChanged`) | the same (`window::title_with_rundown`) |
| "New Rundown" (any extension) | the title alone (`baseName` check) | the same |
| Unsaved changes | no mark (no `[*]`, no `setWindowModified`) | no mark |

## Icon

| Where | C++ | Rust |
|---|---|---|
| Title bar, task bar, Alt+Tab (`setWindowIcon`) | `src/Widgets/Images/CasparCG.png`, 512 x 512 with transparency (the "2.0" picture) | **was** the 200 px `src/Shell/Images/CasparCG.png`; now the same 512 px file (`caspar-ui/assets/CasparCG.png`, `window_chrome::window_icon`) |
| X11 `_NET_WM_ICON` | one 512 x 512 image | one 512 x 512 image |
| About box (`labelLogo`, 128 x 128 at 50, 18) | that picture, scaled | **was** missing; now drawn at the same place (`info_dialogs::about_ui_with_logo`); the rest of the About layout is item 381's |
| Windows exe (Explorer, pinned task bar) | `CasparCG.ico` in the resource | the same file (`caspar-client/build.rs`) |
| macOS Dock | `CasparCG.icns` in the bundle | the same file |
| Linux desktop entry | `/usr/share/icons/casparcg-client/CasparCG.png` (Shell picture) | the same |

`packaging/check-parity.py` checks that every one of these is the C++ file
byte for byte.

## Application id

| | C++ | Rust |
|---|---|---|
| X11 `WM_CLASS` | ("casparcg-client", "CasparCG Client") | **was** ("", "CasparCG Client"), matching no desktop entry; now ("", "casparcg-client") (DIFFERENCES ui/x11-wm-class) |
| Wayland app id | "casparcg-client" (executable base name) | the same (`window_chrome::app_id`) |

## Minimum size

The C++ window's minimum is its layout's `minimumSizeHint`. Measured
(`WM_NORMAL_HINTS`, one server configured):

| Layout | C++ | Rust before | Rust now |
|---|---|---|---|
| default (`panel1,mainwindow,panel2`) | 685 x 762 | none | 685 x 598 |
| rundown only | 208 x 207 | none | 208 x 207 |
| `panel1,mainwindow` | 413 x 556 | none | 413 x 436 |
| `mainwindow,panel2` | 480 x 762 | none | 480 x 598 |
| `mainwindow,panel1,panel2` | 685 x 762 | none | 685 x 598 |
| Simple Mode | 876 x 164 | none | not modelled |

Widths match for every layout: side columns 199 px (266 px with the Clock's
two cards side by side), the rundown 200 px, 6 px splitter handles, 8 px
margins. Heights add up the panels' measured `minimumSizeHint`s and come out
lower than the C++ (ui/min-window-height-lower), so the Rust window never
refuses a size the C++ allows. The maximum is the screen's work area in both
(`constrainToScreen`, `window::ScreenClamp`).

## Full screen

View > Toggle Fullscreen, `-f`/`--fullscreen` and Settings > Start in
fullscreen do what the C++ does (`toggleFullscreen`, `loadConfiguration`);
unchanged here.

## Cursors

`caspar_common::cursor::QtCursor` names the Qt shapes the C++ widgets show;
panels set cursors through it.

| Where | C++ | Rust before | Rust now |
|---|---|---|---|
| Labels | arrow (QLabel is not selectable) | text cursor over every label (egui selectable labels) | arrow; the six C++ `TextSelectableByMouse` labels (Inspector Media, Server Config file and result, server download current, Presenter status, logs) stay selectable |
| Column and panel splitters | `SplitHCursor` / `SplitVCursor` | `ResizeHorizontal` / `ResizeVertical` (`ew-resize`), `Move` where two meet | `ResizeColumn` / `ResizeRow` (`col-resize`/`row-resize`, macOS resizeLeftRight/UpDown) |
| Panel title tabs | arrow, not draggable | open hand, draggable | arrow, not draggable (`draggable_tabs(false)`) |
| Text fields | I-beam | I-beam | I-beam |
| Links, gateway buttons, colour swatches | pointing hand | pointing hand | pointing hand |
| Preview zoomed (pan) | open hand, closed while dragging | the same | the same |
| Inspector invoke grip | open hand, closed while held | open hand only | open hand, closed while held |
| Shotbox rows | open hand | arrow | open hand (also over its buttons: ui/shotbox-hand-over-buttons) |
| Settings layout lists | arrow | open hand | arrow |
| Library/preset/rundown row drag over a target | `DragCopyCursor` | arrow | `Copy` |
| Rundown tab / Shotbox row / layout list drag over a target | `DragMoveCursor` | closed hand (tabs), arrow | arrow (ui/move-drag-arrow) |
| Any drag over a place that does not take it | `ForbiddenCursor` | `no-drop` (tabs only), arrow | `not-allowed` |
| Busy | never set | never set | never set |

On Windows, Qt draws its own pictures for the hands, the splitters and the
drag cursors; winit can only show system cursors there
(ui/windows-qt-cursor-pictures). That and the X11 instance name are listed
for item 384 (egui limits).
