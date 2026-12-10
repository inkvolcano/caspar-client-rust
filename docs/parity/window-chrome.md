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
| X11 `WM_CLASS` | ("casparcg-client", "CasparCG Client") | **was** ("", "CasparCG Client"), matching no desktop entry; now the same as Qt (`native_cursor` sets the property on the window: instance from `RESOURCE_NAME` or `argv[0]`, class the application name) |
| Wayland app id | "casparcg-client" (executable base name) | the same (`window_chrome::app_id`) |

## Minimum size

The C++ window's minimum is its layout's `minimumSizeHint`. Each panel's
share was measured with `chrome_probe.py` (alone beside the rundown, then
under the Library), and the model (`window_chrome::min_window_size`,
`panel_min`) gives the C++ value to the pixel for all 33 layouts measured
(the test `min_window_size_against_the_cpp_client`):

- width: 200 px rundown + each side column's widest panel + 6 px per
  splitter handle + 8 px margins (side column widths: 199 px for most
  panels, Clock 266 with two cards side by side, Sheets 499, Activity /
  HttpLog / Shotbox / Performance 142, StatusBar 23, NDI none);
- height: the tallest column's panel minimums + 4 px between panels + 30 px
  (menu bar, margins), at least 207 px;
- Simple Mode: 876 x 164 whatever the columns hold;
- a panel named in two columns counts in the last one only (a QWidget added
  to a second layout leaves the first).

| Layout | C++ | Rust before | Rust now |
|---|---|---|---|
| default (`panel1,mainwindow,panel2`) | 685 x 762 | none | 685 x 762 |
| rundown only | 208 x 207 | none | 208 x 207 |
| `panel1,mainwindow` | 413 x 556 | none | 413 x 556 |
| `mainwindow,panel2` | 480 x 762 | none | 480 x 762 |
| three side columns | 890 x 556 | none | 890 x 556 |
| Simple Mode | 876 x 164 | none | 876 x 164 |

The panel heights were measured with one server configured; the Server
Status panel grows with each server in both clients. The maximum is the
screen's work area in both (`constrainToScreen`, `window::ScreenClamp`).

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
| Shotbox rows | open hand, arrow over its buttons | arrow | the same as C++ |
| Settings layout lists | arrow | open hand | arrow |
| Library/preset/rundown row drag over a target | `DragCopyCursor` | arrow | `Copy` |
| Rundown tab / Shotbox row / layout list drag over a target | `DragMoveCursor` | closed hand (tabs), arrow | `DragMoveCursor`: Qt's picture on Windows, the theme's "dnd-move" on X11, the arrow on macOS (as Qt's Cocoa drag) |
| Any drag over a place that does not take it | `ForbiddenCursor` | `no-drop` (tabs only), arrow | `not-allowed` |
| Busy | never set | never set | never set |

On Windows, Qt draws its own pictures for the hands, the splitters and the
drag cursors (`qtbase/src/plugins/platforms/windows/images`, 32/48/64 px by
the system cursor size). winit only knows system cursors, so
`caspar_ui::native_cursor` subclasses the window: while the frame asks for
one of those shapes, `WM_SETCURSOR` sets Qt's picture, with Qt's hot spots
and Qt's size choice. The 18 PNGs are in `crates/caspar-ui/assets/qt-cursors`
(LGPL-3.0, THIRD-PARTY-NOTICES). On X11 and Wayland the cursor theme's
names are the ones Qt asks for (winit's `col-resize`/`split_h`,
`grab`/`openhand`, ...), and the move drag gets the theme's "dnd-move" set
on the window.
