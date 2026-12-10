# Visual parity: Library and Action, every state (item 379)

The Library and Action panels in every state the harness of
[library.md](library.md) knows, in the three themes, at 100 % and 250 %,
against the C++ `LibraryWidget` and `ActionWidget` built from the same commit
(`library/cpp/ORIGINAL_COMMIT`). New states: `filter-none` (a search that
finds nothing). Pictures: [`library/compare/`](library/compare/) (C++ |
Rust | difference, 100 %), C++ renders for every theme and scale in
[`library/cpp/`](library/cpp/) (`<Theme>-25-<state>` is 250 %).

```
tests/visual/library/run.sh /path/to/casparcg-client [cmake-build-dir]   # all themes, 100 and 250 %
RUST_ONLY=1 THEMES=Curve SCALES=1 STATES="tools presets" tests/visual/library/run.sh x
```

## Fixed

* **Tool box**: the `QToolBox` frame (1 px, rounded in Curve and Light),
  page buttons 25 px with their borders inside (a top border on all but the
  first in Curve and Light, a bottom border on all but the last and on the
  open one), the brush spread over the whole button as Qt does, the title
  `padding-left` + 4 px in and on Qt's baseline. The pages started 3 px late
  and the title 3 px too far right.
* **Pane**: the tab widget's pane round the page (Flat: transparent sides
  showing `#tabWidgetLibrary::pane`'s background, a 45 grey bottom border;
  Curve and Light: the 42/190 border with rounded bottom corners).
* **Rows**: no egui spacing between the channel row, the tool box and the
  filter row (`QVBoxLayout` spacing 0); the channel row was 2 px low and
  the tool box 3 px.
* **Tree branch arrows**: the original's `ArrowDown.png`/`ArrowRight.png`
  (`QTreeWidget::branch:open/closed:has-children`), placed as Qt centres
  them, instead of text triangles; pixel for pixel the same now.

* **Title tab and page (item 418)**: the Library draws `tabWidgetLibrary`
  itself (`caspar_common::panel_tabs::TabBar`, flush with the panel's top:
  Flat's transparent 22 px tab over the blue pane line, Curve's and Light's
  boxed tab, 3 px under the title, the ≡ corner button) and the window's
  dock gives it a bare box, without its generic title tab or 4 px page
  margins. The page used to sit 4-5 px right and lower, under a filled blue
  tab. In the window the Library column is 200 px wide, as the C++ one
  (MainWindow.ui's minimum replaces LibraryWidget.ui's 290), and Audio Levels
  above it lost its extra "Audio Levels" dock tab, so the Library starts at
  the C++ height too (tests/visual/sweep `window`).

## Left, with where it belongs

* **CH/L spin boxes, sort and device combo boxes**: egui controls until PR
  #272 (`caspar-widgets` QSpinBox/QComboBox).
* **Trees' vertical scroll bar**: Qt always shows it when the list is longer
  than the tree; egui's floats. Item 385 / EL-3 (`caspar_widgets::ScrollArea`).
* **Sort combo shown**: approved difference `panel-library/sort-control-shown`
  (it narrows the filter field).
* Font rasterisation (see [text.md](text.md)).

## Scores (share of pixels differing by more than 10 %, page offset included)

| State | Flat | Curve | Light | Flat 250 % | Curve 250 % | Light 250 % |
|---|---|---|---|---|---|---|
| tools | [6.1%](library/compare/Flat-tools.png) | [5.6%](library/compare/Curve-tools.png) | [6.8%](library/compare/Light-tools.png) | 6.5% | 5.5% | 6.9% |
| audio | [2.3%](library/compare/Flat-audio.png) | [2.6%](library/compare/Curve-audio.png) | [2.7%](library/compare/Light-audio.png) | 2.7% | 2.5% | 3.1% |
| images | [3.0%](library/compare/Flat-images.png) | [3.2%](library/compare/Curve-images.png) | [3.4%](library/compare/Light-images.png) | 3.3% | 3.1% | 3.6% |
| templates | [2.4%](library/compare/Flat-templates.png) | [2.7%](library/compare/Curve-templates.png) | [2.8%](library/compare/Light-templates.png) | 2.8% | 2.6% | 3.2% |
| videos | [5.4%](library/compare/Flat-videos.png) | [5.5%](library/compare/Curve-videos.png) | [5.7%](library/compare/Light-videos.png) | 5.4% | 5.1% | 5.5% |
| data | [1.9%](library/compare/Flat-data.png) | [2.2%](library/compare/Curve-data.png) | [2.3%](library/compare/Light-data.png) | 2.3% | 2.2% | 2.8% |
| presets | [1.8%](library/compare/Flat-presets.png) | [2.2%](library/compare/Curve-presets.png) | [2.4%](library/compare/Light-presets.png) | 2.4% | 2.2% | 2.8% |
| filter | [3.1%](library/compare/Flat-filter.png) | [3.3%](library/compare/Curve-filter.png) | [3.5%](library/compare/Light-filter.png) | 3.4% | 3.2% | 3.7% |
| filter-none | [1.5%](library/compare/Flat-filter-none.png) | [1.8%](library/compare/Curve-filter-none.png) | [2.0%](library/compare/Light-filter-none.png) | 2.0% | 1.8% | 2.4% |
| device | [2.6%](library/compare/Flat-device.png) | [2.9%](library/compare/Curve-device.png) | [3.0%](library/compare/Light-device.png) | 2.9% | 2.7% | 3.2% |
| selected | [5.8%](library/compare/Flat-selected.png) | [5.9%](library/compare/Curve-selected.png) | [6.1%](library/compare/Light-selected.png) | 5.8% | 5.5% | 5.9% |
| action-empty | [0.0%](library/compare/Flat-action-empty.png) | [0.1%](library/compare/Curve-action-empty.png) | [0.1%](library/compare/Light-action-empty.png) | 0.1% | 0.1% | 0.1% |
| action-tiles | [2.4%](library/compare/Flat-action-tiles.png) | [2.4%](library/compare/Curve-action-tiles.png) | [2.4%](library/compare/Light-action-tiles.png) | 1.1% | 1.1% | 1.5% |