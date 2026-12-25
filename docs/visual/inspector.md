# Visual parity: the Inspector

The C++ client's Inspector and the Rust one, side by side, for every item type,
from the same rundown. Each picture in [inspector/](inspector/) is three
panels: the C++ Inspector, the Rust Inspector, and their difference (pixels
that differ, in red, over the C++ picture dimmed).

## How the pictures are made

* **Data.** One fixture, [`tests/visual/inspector/fixture.xml`](../../tests/visual/inspector/fixture.xml):
  the rundown compatibility corpus's `everything.xml` (every one of the 46 item
  types with every property off its default), emoji taken out because the
  virtual display has no colour emoji font for either client. One picture per
  top-level row.
* **C++.** [`oracle/visual_inspector`](../../oracle/visual_inspector/) builds the
  original's libraries with its own CMake and links a small program against
  them: it opens a fresh database, loads the theme's stylesheets and the Open
  Sans fonts as `Shell/Main.cpp` does, makes the original `InspectorWidget`
  400 px wide, reads each row with `RundownTreeBaseWidget::readProperties` and
  fires `RundownItemSelectedEvent`, then grabs the widget.
* **Rust.** [`tests/visual/inspector`](../../tests/visual/inspector/) renders
  `InspectorPanel` in a `dock::PanelFrame` with the shell's theme, fonts and
  frame style, its properties through `command_props` (what the shell's
  `Inspected for Command` calls), lists and formats from a fresh database.
* **Both** expand every section (Embedded Transform, Simple Mode and Template
  Settings start collapsed in both clients) and cut the picture below the last
  one. Neither has a server: a fresh database on Linux has none, so Server is
  empty and red in both.

```
oracle/visual_inspector/build.sh /path/to/casparcg-client   # C++ pictures, target/visual/inspector/cpp
tests/visual/inspector/run.sh                               # Rust pictures, then docs/visual/inspector/*.png
```

Both run under Xvfb. The original's commit is in
`tests/visual/inspector/ORIGINAL_COMMIT`. Flat theme, 400 px; both scripts
take a width and theme (`Flat`, `Curve`, `Light`).

## What was fixed

The first comparison differed in about a third of every picture. Fixed in
`caspar-panel-inspector` (and the shell's hosting of it):

* **Section headers** were rounded buttons with a border. They are the tree's
  flat full-width rgb(45, 45, 45) bar with the title on the left.
* **Background and labels.** The sections drew on the window colour; they now
  draw on `#treeWidgetInspector`'s background and labels in its
  `QLabel` colour (rgb(35, 35, 35) and rgb(190, 190, 190) in Flat), read from
  the theme's stylesheet by the shell (`host::inspector::inspector_colors`).
  Before, the headers did not show against the background at all.
* **Field rows** (`section::FormLayout`): labels right-aligned in a column as
  wide as the section's widest, as the .ui files' grids do; spin boxes, combo
  boxes and line edits stretched over the rest of the width; units ("ms",
  "frm") in a column of their own; a row without a unit spans that column too.
  Before, labels were left-aligned and fields as narrow as their contents.
* **Overflow.** Rows drawn too wide (the reference picture's buttons) widened
  every row after them in the same frame, and the panel grew past its edge
  over a few frames. Fields are now laid out from the panel's own width, and
  the reference buttons share what the picture leaves and cut their text, as
  Qt's do.
* **Reference picture.** An empty picture is the 128 by 72 framed box with
  "No picture" in it, as in the C++, not a bare label.
* **Sliders** show their filled groove (`trailing_fill`).
* **Embedded Transform** followed `InspectorTransformWidget.ui` here (values
  two to a line, each a slider and a spin box). Since 2026-12-21 it has a
  layout of its own at nick's request, so its pictures no longer match the
  C++'s; see *Redesigned* in the panel's `DIFFERENCES.md`.
* **HTTP GET/POST**: Trigger on next comes before the data table, as in the
  .ui file, and the table has its Key/Value header and full-width columns.
* **Template**: add and remove sit above the table on the right, Update,
  Import Fields and "+ values" below it; the table has its header. Template
  Settings labels are right-aligned with the combo box stretched.
* **Group**: labels right-aligned, fields stretched, the watch status wraps
  under the fields.

## Controls and chrome (items 208-210)

* **One header.** The "Inspector" line under the dock tab is gone: the ≡ menu
  sits in the tab bar's corner, as the original's `setCornerWidget` puts it
  (`caspar_widgets::panel_header`; the harness draws the panel inside
  `caspar_widgets::in_tab` as the shell does). Every Rust picture is about
  26 px shorter for it.
* **Spin boxes** are `caspar_widgets::SpinBox`: the number on the left, the
  style sheet's up and down arrow images on the right (the `:off` image at the
  minimum or maximum), the wheel, arrow and page keys stepping as `QSpinBox`.
* **Combo boxes** are `caspar_widgets::ComboBox` with the sheet's chevron
  (`ArrowDown.png`) in a 16 px drop-down; Target is an editable combo box in
  one frame, as the original's, instead of a line edit and a separate button.
* **Check boxes** are `caspar_widgets::CheckBox`: the sheet's 13 px indicator
  (rgb 28 inside a 65 grey border in Flat, blue border on hover) with the
  original tick image, text 19 px from the box, rows 22 px apart.

Item 378 (see [inspector-states.md](inspector-states.md)) measured the C++
widgets' geometry and fixed the reference picture row, the Embedded
Transform grid, the sliders, header height, section margins, button widths
and check-box row pitch: the mean difference here went from 19.6% to 15.9%.

## Differences accepted

These remain, and are left with a reason:

* **Dock margin.** egui_dock draws the tab body 6 px in from the panel's
  sides and 4 px under the tab bar; the C++ tree starts at the pane's edge.
  This belongs to the window's frames (item 375, PR #342), not the panel, and
  costs the Rust value columns 12 px of width.
* **Text rendering.** egui and Qt rasterise Open Sans differently (hinting and
  sub-pixel placement), which is most of the red left in every difference
  picture, and why no picture can match to the pixel.
* **Invoke table** is egui widgets in a grid; the C++ is a `QTreeWidget` with a
  header and full-width combo boxes. Its columns are narrower in Rust.
* **Key/value cells** centre their text; the C++ tree left-aligns it.
* **HTTP data table** is as tall as its rows (up to 8); the C++ table fills a
  fixed 400 px.
* **Watch folder interval.** The Group section's status line says "every 10 s"
  in Rust and "every 15 s" in the C++: the harness host does not implement
  `watch_interval_seconds`, so it shows the trait default. The shell's own
  value comes from the watch-folder poller ("Play rundown items from the
  window"), not this panel.

## Results

Heights are the picture heights in pixels; differing pixels are over the area
both pictures cover (a picture taller than the other counts its extra rows as
different).

| Item | C++ height | Rust height | Differing pixels |
|---|---|---|---|
| [01-blendmode](inspector/01-blendmode.png) | 771 | 756 | 14% |
| [02-brightness](inspector/02-brightness.png) | 853 | 834 | 15% |
| [03-contrast](inspector/03-contrast.png) | 853 | 834 | 14% |
| [04-clip](inspector/04-clip.png) | 937 | 918 | 14% |
| [05-chromakey](inspector/05-chromakey.png) | 855 | 840 | 15% |
| [06-decklinkinput](inspector/06-decklinkinput.png) | 911 | 896 | 15% |
| [07-ndiinput](inspector/07-ndiinput.png) | 947 | 907 | 17% |
| [08-filerecorder](inspector/08-filerecorder.png) | 842 | 836 | 13% |
| [09-fill](inspector/09-fill.png) | 989 | 970 | 14% |
| [10-grid](inspector/10-grid.png) | 853 | 834 | 14% |
| [11-gpioutput](inspector/11-gpioutput.png) | 797 | 780 | 14% |
| [12-keyer](inspector/12-keyer.png) | 769 | 750 | 14% |
| [13-levels](inspector/13-levels.png) | 965 | 946 | 15% |
| [14-audio](inspector/14-audio.png) | 1336 | 1340 | 18% |
| [15-movie](inspector/15-movie.png) | 1446 | 1450 | 18% |
| [16-still](inspector/16-still.png) | 1364 | 1368 | 18% |
| [17-opacity](inspector/17-opacity.png) | 879 | 860 | 14% |
| [18-saturation](inspector/18-saturation.png) | 853 | 834 | 15% |
| [19-template](inspector/19-template.png) | 1680 | 1729 | 21% |
| [20-volume](inspector/20-volume.png) | 853 | 834 | 14% |
| [21-commit](inspector/21-commit.png) | 703 | 682 | 15% |
| [22-imagescroller](inspector/22-imagescroller.png) | 1254 | 1258 | 18% |
| [23-separator](inspector/23-separator.png) | 703 | 682 | 15% |
| [24-print](inspector/24-print.png) | 771 | 757 | 14% |
| [25-clearoutput](inspector/25-clearoutput.png) | 795 | 778 | 14% |
| [26-solidcolor](inspector/26-solidcolor.png) | 935 | 918 | 14% |
| [27-customcommand](inspector/27-customcommand.png) | 1077 | 1060 | 15% |
| [28-oscoutput](inspector/28-oscoutput.png) | 907 | 888 | 14% |
| [29-playoutcommand](inspector/29-playoutcommand.png) | 771 | 756 | 14% |
| [30-fadetoblack](inspector/30-fadetoblack.png) | 907 | 890 | 14% |
| [31-perspective](inspector/31-perspective.png) | 1101 | 1082 | 15% |
| [32-rotation](inspector/32-rotation.png) | 879 | 860 | 14% |
| [33-anchor](inspector/33-anchor.png) | 907 | 888 | 14% |
| [34-crop](inspector/34-crop.png) | 937 | 918 | 14% |
| [35-httpget](inspector/35-httpget.png) | 1200 | 895 | 36% |
| [36-httppost](inspector/36-httppost.png) | 1200 | 895 | 36% |
| [37-reset](inspector/37-reset.png) | 703 | 682 | 15% |
| [38-html](inspector/38-html.png) | 1338 | 1342 | 18% |
| [39-routechannel](inspector/39-routechannel.png) | 799 | 784 | 14% |
| [40-routevideolayer](inspector/40-routevideolayer.png) | 827 | 812 | 14% |
| [41-autoplaygateway](inspector/41-autoplaygateway.png) | 797 | 776 | 15% |
| [42-focusgateway](inspector/42-focusgateway.png) | 797 | 776 | 15% |
| [43-commandgateway](inspector/43-commandgateway.png) | 797 | 776 | 15% |
| [44-stopautoloops](inspector/44-stopautoloops.png) | 703 | 682 | 15% |
| [45-shellcommand](inspector/45-shellcommand.png) | 915 | 885 | 16% |
| [46-group](inspector/46-group.png) | 1041 | 1047 | 14% |
