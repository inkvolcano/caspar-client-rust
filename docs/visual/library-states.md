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

## Left, with where it belongs

* **Panel title tab and the dock's 4 px body margin** (shell, PR #342 and
  #281): Rust draws the "Library" title with egui_dock's tab (blue selected
  tab; the C++ `#tabWidgetLibrary` tab is transparent with the pane line
  under it) and egui_dock leaves 4 px round every panel body. The whole page
  therefore sits about 5 px right and 4 px lower, and is 8 px shorter, which
  is most of the score below. Inside the page the layout matches.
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
| tools | [10.0%](library/compare/Flat-tools.png) | [10.0%](library/compare/Curve-tools.png) | [16.3%](library/compare/Light-tools.png) | 8.9% | 8.6% | 14.5% |
| audio | [5.1%](library/compare/Flat-audio.png) | [6.0%](library/compare/Curve-audio.png) | [11.9%](library/compare/Light-audio.png) | 4.4% | 5.0% | 10.3% |
| images | [6.0%](library/compare/Flat-images.png) | [6.8%](library/compare/Curve-images.png) | [12.7%](library/compare/Light-images.png) | 5.2% | 5.8% | 10.9% |
| templates | [5.3%](library/compare/Flat-templates.png) | [6.2%](library/compare/Curve-templates.png) | [12.1%](library/compare/Light-templates.png) | 4.6% | 5.3% | 10.4% |
| videos | [8.9%](library/compare/Flat-videos.png) | [9.5%](library/compare/Curve-videos.png) | [15.5%](library/compare/Light-videos.png) | 7.6% | 8.2% | 13.1% |
| data | [4.6%](library/compare/Flat-data.png) | [5.6%](library/compare/Curve-data.png) | [11.4%](library/compare/Light-data.png) | 4.1% | 4.9% | 9.8% |
| presets | [4.7%](library/compare/Flat-presets.png) | [5.6%](library/compare/Curve-presets.png) | [11.9%](library/compare/Light-presets.png) | 4.2% | 5.1% | 10.2% |
| filter | [5.9%](library/compare/Flat-filter.png) | [6.8%](library/compare/Curve-filter.png) | [12.5%](library/compare/Light-filter.png) | 5.2% | 5.9% | 10.7% |
| filter-none | [4.0%](library/compare/Flat-filter-none.png) | [5.0%](library/compare/Curve-filter-none.png) | [10.7%](library/compare/Light-filter-none.png) | 3.6% | 4.4% | 9.1% |
| device | [5.3%](library/compare/Flat-device.png) | [6.2%](library/compare/Curve-device.png) | [11.9%](library/compare/Light-device.png) | 4.6% | 5.4% | 10.2% |
| selected | [10.3%](library/compare/Flat-selected.png) | [9.8%](library/compare/Curve-selected.png) | [16.6%](library/compare/Light-selected.png) | 9.1% | 8.6% | 14.3% |
| action-empty | [0.0%](library/compare/Flat-action-empty.png) | [0.1%](library/compare/Curve-action-empty.png) | [0.1%](library/compare/Light-action-empty.png) | 0.1% | 0.1% | 0.1% |
| action-tiles | [2.4%](library/compare/Flat-action-tiles.png) | [2.4%](library/compare/Curve-action-tiles.png) | [2.4%](library/compare/Light-action-tiles.png) | 1.1% | 1.1% | 1.5% |
