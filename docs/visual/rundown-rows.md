# Rundown rows: where the first row starts (item 406)

The sweep (`tests/visual/sweep/sweep.py window`) put the first rundown row
32-35 px lower than the C++ client's. Now it starts on the same pixel row in
Flat, Curve and Light at 100 % and 250 % (first badge top: Flat 78/195,
Curve and Light 83/208, C++ = Rust), x within 1 px.

What made the difference:

- The dock drew a title tab and page margins over the rundown and Simple
  Mode. The C++ `RundownWidget` and `SimpleModeWidget` sit in the main
  column in containers with no margins (`dock::bare`). Simple Mode keeps
  its own 4 px layout margins (`dock::SIMPLE_MODE_MARGIN`).
- `RundownWidget.ui`'s layout: 1 px top margin, spacing 0; the search bar
  is its fixed 26 px row (`setupSearchBar`).
- The rundown's tab row is as tall as the theme's style sheets make
  `#tabWidgetRundown QTabBar::tab` (`theme::rundown_tab_row`: Flat 22 px on
  Linux, 25 on Windows; Curve and Light 27), over the tree's 1 px top border.
- Settings > Appearance header colours for the rundown (`WidgetHeaderCSS`:
  `#tabWidgetRundown QTabBar::tab:selected`, `#treeWidgetRundown
  { border-top-color }`) reach the tab row through `panel_tabs::with_header`,
  as for the panels that draw their own tab widget; high contrast keeps the
  theme's.

Pictures (C++ left, Rust right; Flat, Curve, Light at 100 %):

![](rundown-rows/cpp-vs-rust-1x.png)

Flat at 250 % (C++ over Rust):

![](rundown-rows/cpp-vs-rust-flat-2.5x.png)

Left: the tabs themselves (widths, Curve/Light boxes, the selected fill) are
the tab row's own look, not where the rows start.

The sweep now runs the Rust client with `WINIT_X11_SCALE_FACTOR=1`: since
d7f67236 it reads `QT_SCALE_FACTOR` as Qt does, and winit's factor on top
scaled it twice.
