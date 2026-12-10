# Visual parity: Library and Action panel (item 183)

The original client's `LibraryWidget` and `ActionWidget` and the Rust panels,
rendered from the same data on the same Xvfb display, side by side with a
difference image. Each image in [`library/compare/`](library/compare/) is
**C++ | Rust | difference** (red where a pixel differs by more than 10%).

## How the images are made

```sh
git clone --recurse-submodules https://github.com/inkvolcano/casparcg-client /tmp/casparcg-client
tests/visual/library/run.sh /tmp/casparcg-client          # C++ build + both renders, ~12 min the first time
RUST_ONLY=1 tests/visual/library/run.sh /tmp/casparcg-client   # Rust side only, reuses library/cpp/
```

- **Data:** one fixture, [`tests/visual/library/fixture.sql`](../../tests/visual/library/fixture.sql),
  applied to a fresh client database by both sides: three servers (one a
  shadow, which the device filter leaves out), 21 library rows over all five
  types (folders, a long name, accented names, a 01:12:03:24 clip) and three
  presets. The server addresses answer nobody, so the lists hold exactly
  these rows.
- **C++:** [`tests/visual/library/cpp/harness.cpp`](../../tests/visual/library/cpp/harness.cpp)
  is linked with every object of the client's own `shell` target and
  `#include`s `Shell/Main.cpp` (its `main` renamed), so the stylesheets,
  fonts (Open Sans from the client's resources) and database set-up are the
  client's own code. Each state is set through the widgets' own signals
  (`returnPressed`, `itemPressed`, `QToolBox::setCurrentIndex`) and grabbed
  with `QWidget::grab`. Pinned commit: `library/cpp/ORIGINAL_COMMIT`.
- **Rust:** `tests/visual/library` (`cargo run -p caspar-visual-library`) draws the
  Library the way `hosted::Library` puts it in the window (one-tab dock with
  the shell's dock style, theme colours from `host::library_style`, the ≡
  menu in the tab bar) and the Action panel as `HostedAction` does, then
  saves egui's own screenshot.
- **Size:** 290 x 640, LibraryWidget.ui's own minimum width (in the window MainWindow.ui overrides it to 200, item 226).
- **States:** every tool box page open (Tools, Audio, Images, Templates,
  Videos, Stored Data, Presets), a filter applied ("clip"), the device filter
  on one server, a selected row, and the Action panel empty and with the
  original's commented-out thirteen tiles, all in Flat (the default theme);
  Tools, Videos and the Action tiles in Curve and Light too.
- **Scores:** [`library/scores.txt`](library/scores.txt) has the share of
  differing pixels per shot. It is for spotting a change between runs, not a
  pass mark: the two font rasterisers alone differ by a few percent on text.

## Fixed in this pass

| What a user saw | Before | Now |
|---|---|---|
| Two headers on the Library: the dock tab "Library" and, under it, the panel's own "Library ≡" row | 35 px of extra header | One header. The panel's row is off in the window (`LibraryPanel::set_own_header`) and the ≡ menu sits at the right end of the dock tab bar (`dock::tab_bar_corner`), where Qt's `setCornerWidget` puts it |
| No icons in any tree | text only | The original's 43 `*Small.png` resources are embedded in caspar-panel-library (`icons.rs`) and drawn as Qt does |
| Rows too tall | 24 px rows (20 + egui spacing) | 17 px in Tools, 19 px elsewhere, as measured in Qt; still grow with large fonts |
| Tree and tool box colours were egui's | window grey, egui selection blue, hover highlight | `#treeWidget…`, `QTreeView::item:selected`, `QToolBox` and `QToolBox::tab` rules of the theme (`host::library_style`): 35 grey trees, translucent blue selection with white text, no hover highlight, header lines with the green `LibrarySectionLineColor` under the open page, Curve/Light gradients and 20 px title padding |
| Videos timecode | bold monospace, clipped to `00:00:10:0` | the body font, right-aligned 10 px from the edge |
| Action panel | the list started 5 px below the tab, no frame line in Curve/Light | straight under the tab with the theme's 1 px frame |

## Accepted differences

- **Dock tab and margin (whole window).** The Rust tab is `dock::PanelFrame`'s
  (it was egui_dock's until EL-10): a 21 px bar with a filled blue tab, where
  Qt's `QTabWidget` has a 22 px tab with a blue underline; and the frame pads
  every page by 4 px, where
  the Qt panels start at the pane's edge. This is the window chrome of every
  panel (item 188), not the Library's.
- **CH and L spin boxes** are egui drag values (type, drag or arrow keys)
  without Qt's up/down arrow buttons.
- **The sort combo** is shown in the filter row, so the filter field is
  narrower and its placeholder reads "Fil…". Deliberate: the original's sort
  control never appears because of a bug (`caspar-panel-library/DIFFERENCES.md`).
- **The Tools category rows in Light** read dark on white. The original's
  labels are white (from `LibraryWidget.ui`) on the white
  `QTreeView::item:has-children` of Light, so "Library" and "Mixer" are
  invisible there (see `Light-tools`).
- **Branch arrows and the tree frame** are drawn by the port (▾/▸, no
  scroll bar until the pointer is over the list), not by Qt's style.
- **Focus frame** on the selected row in `Flat-selected`: the Rust render
  selects with a click, which focuses the tree; the harness's
  `setCurrentItem` does not.
- **Thumbnails** are not part of the Library in either client: the tree's
  thumbnail column is hidden (`setColumnHidden(5)`) and only feeds the
  Inspector and Preview.

## Found in the original

- **The Light theme is unstyled in CMake builds.** `Widgets/CMakeLists.txt`
  lists the Curve and Flat stylesheets as resources but not Light's
  (`Widgets.qrc` has all three), so choosing Light gives a 29-character
  stylesheet and plain Fusion widgets. The harness reads Light's files from
  the source tree (`STYLESHEETS=`) so the comparison shows what the theme
  asks for. Logged as finding 51 in `docs/known-issues-in-cpp-client.md`.
