# Widget geometry: main window, C++ vs Rust (item 407)

Compares where each widget of the main window is in the two clients, by
numbers rather than pictures: the C++ window's `QWidget` tree and the Rust
window's AccessKit nodes, matched by their text, with every rectangle that is
off by more than 1 px listed.

```sh
tools/visual/geometry/run.sh ../casparcg-client [out-dir] [scene ...]
```

Builds both clients (the C++ one into `oracle/smoke/build`, about 25 minutes
the first time; `CPP=<binary>` uses one you have), starts an Xvfb big enough
for 250 %, runs every scene of `scenes.txt` (or the ones named) in both, and
writes `out-dir/report.md` and `report.json` (default
`target/visual/geometry`). Needs what `tools/acceptance/README.md` installs
for the C++ build, plus Xvfb, xdotool and sqlite3. Twelve scenes take about
ten minutes.

## How each side is read

* **C++**: `probe.cpp`, preloaded into the unchanged client
  (`LD_PRELOAD`, as `tools/layout-probe`), writes `GEOMETRY_OUT`
  `GEOMETRY_MS` after start: every visible widget of the `QMainWindow` with
  class, objectName, parent, text and rectangle (device-independent pixels from
  the window's inside), the layout's contents margins and spacing, a
  `QLabel`'s text box (`text_rect`, where `paintEvent` puts its text), and
  each tab of a `QTabBar`, entry of a `QMenuBar`, section of a `QHeaderView`
  and row of a `QTreeWidget` as entries of their own.
* **Rust**: `CASPAR_GEOMETRY_DUMP=<file>` (`caspar_ui::geometry_dump`) turns
  AccessKit on and writes, whenever it changes, every node with its role,
  label (or value) and rectangle in points from the window's inside.

`compare.py` matches a C++ widget and a Rust node with the same text (Qt's `&`
mnemonics dropped; the Rust names of glyph buttons, "Menu" for "≡", mapped
back), nearest first, no further apart than `MAX_DISTANCE` (120 px). A
`QLabel` is compared by its text box, as an egui label's rectangle is its
text. "In panel" is a widget's offset less its panel tab's: what the panel
itself puts differently, not where the dock put the panel.

Only widgets with text are matched. What one client has and the other has no
text for (meters, pictures, rows drawn by hand) is listed under "Only in".

## What it found and what was ported

Measured on C++ `073ece65c4` (Qt 6.4, Linux, unhinted fonts), 1460x950:

| | C++ | Rust before |
|---|---|---|
| Library column | 200 px (MainWindow.ui's minimum wins over LibraryWidget.ui's 290) | 290 |
| Right column | 267 px (the Clock's two cards + 1 px page margins + 1 px pane) | 271 |
| Column splitter | 5 px (the `QSplitter::handle` image's width) | 6 |
| Tab bar | 22 px Flat, 24 Curve (17 px text + padding 2 + 3, + border) | 21 |
| Tab width | text + 20 Flat, + 42 Curve (`QFontMetrics::size`) | text + 16 |
| Tab widget | 1 px under the panel's top for Clock, Http Log and Performance; page inside the pane's 1 px frame | at the top, 4 px margins |
| Page margins | Clock 1/0, Server Status/Activity/Trigger Banks 4/2, Performance 8/4, Library and Http Log 0 | 4 |
| Corner ≡ | 22x22, right edge on the tab widget's, 1 px under the bar's top | 19 wide, 2 px in |
| Audio Levels, Preview, Live, NDI | one header: the panel's own tab widget (CH 1, ...) | a dock tab over it too |
| Trigger Banks | title in the tab, ≡ in its corner | a title row of its own |
| Menu bar titles | text rounded up to whole pixels + 8 | fractional, drifting 4 px by Help |

These live in `crates/caspar-ui/src/dock.rs` (`qt_page`, `Chrome`,
`COLUMN_HANDLE`, `min_width`), `theme.rs` (`TabGeometry`, `qt_text_width`)
and `theme/menu_chrome.rs`. The report after them is
`docs/parity/main-window-geometry.md`.

## Left for the panels' own threads

The report lists them per scene; the largest:

* The rundown's header (find row, rundown tabs, row positions): item 406.
* Server Status rows 7 px shorter, the lock label 95 px left: the status
  panels (item 380).
* Library's filter row (60 px field where C++ has 139): item 379.
* The Inspector's own header row and field grid: item 378.
* Text 1 px narrow where the last letter reaches past its advance (k, y, w):
  egui's galley does not give the font's bearings.
* Light: the C++ CMake build does not ship Light's stylesheet, so its
  numbers there are Fusion's; Rust uses the sheet's (as Curve).
