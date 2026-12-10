# Where the rundown's first row starts (item 406)

The sweep (`tests/visual/sweep`, scene `window`) put the Rust rundown's first
row 34 px lower than the C++ client's in Flat. Two things added up:

- **A title tab the original does not have.** `RundownWidget` sits straight in
  the main column: its search bar is the first thing under the menu bar.
  `caspar_ui::dock::has_title_tab` is now false for the rundown and Simple
  Mode, and Audio Levels joins the Status Bar in `NO_TITLE_TAB` (its only
  tab row is its channels'). Settings > Appearance's header colours go to the
  panel's own tab row instead (`app.rs`, `Viewer::panel`). 23 px.
- **A taller tab row.** The rundown's tabs were egui buttons with a separate
  × box. They are drawn as `QTabBar` draws them under the theme's style
  sheets: `caspar_ui::theme::rundown_tab_row` reads `#tabWidgetRundown
  QTabBar::tab` over `QTabBar::tab` (margins, borders, padding, `min-height`,
  the platform file) into `DisplaySettings::tab_row`; Curve and Light box each
  tab (`panel_tabs::BoxedTabs`); the close button is `Close.png` /
  `CloseHover.png`. Flat on Linux is 22 px over the tree's line, Curve and
  Light 27 px. The search bar is its fixed 26 px row under a 1 px margin
  (`RundownWidget.ui`), and nothing has a gap between it (spacing 0). 11 px.

Measured with the sweep against the C++ client (Light built with its style
sheet, known issue 51): the first row starts at the same pixel in Flat,
Curve and Light at 100 % and 250 %. Tab widths, the icon and the close button
are within 1 px (text widths differ by a pixel between the font engines).

| Theme | 100 % C++ / Rust | 250 % C++ / Rust |
|---|---|---|
| Flat | 78 / 78 | 195 / 195 |
| Curve | 83 / 83 | 208 / 208 |
| Light | 83 / 83 | 208 / 208 |

(y of the first row's channel badge in the 1460x950 window.)

![C++ left, Rust right, 100 %](rundown-rows/cpp-vs-rust-1x.png)

![Flat at 250 %](rundown-rows/cpp-vs-rust-flat-2.5x.png)

The content height of a tab (20 px with Open Sans 12 px) is measured on
Linux (`palette::TAB_CONTENT_HEIGHT`). On Windows the C++ client has no
`Linux.css`, so Flat's tabs keep the 3 px its Linux rules take away (25 px);
the Rust client reads the same platform file, so it follows.
