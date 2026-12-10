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
* **Embedded Transform** puts its values two to a line (X with Y, W with H,
  L with T, R with B) with the tick boxes in a column on the left, each value
  a slider and a spin box, as `InspectorTransformWidget.ui` does. It was one
  value per line, about half as tall again.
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

## Differences accepted

These remain, and are left with a reason:

* **Check box rows beside a label** in the Video and Output sections are
  24 px apart in Rust and 24 to 26 px in the C++ (the .ui grids' spacing);
  rows of check boxes on their own are 22 px in both.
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
| [01-blendmode](inspector/01-blendmode.png) | 771 | 723 | 20% |
| [02-brightness](inspector/02-brightness.png) | 853 | 800 | 19% |
| [03-contrast](inspector/03-contrast.png) | 853 | 800 | 19% |
| [04-clip](inspector/04-clip.png) | 937 | 884 | 17% |
| [05-chromakey](inspector/05-chromakey.png) | 855 | 807 | 20% |
| [06-decklinkinput](inspector/06-decklinkinput.png) | 911 | 863 | 18% |
| [07-ndiinput](inspector/07-ndiinput.png) | 947 | 874 | 21% |
| [08-filerecorder](inspector/08-filerecorder.png) | 842 | 802 | 19% |
| [09-fill](inspector/09-fill.png) | 989 | 932 | 17% |
| [10-grid](inspector/10-grid.png) | 853 | 800 | 19% |
| [11-gpioutput](inspector/11-gpioutput.png) | 797 | 746 | 19% |
| [12-keyer](inspector/12-keyer.png) | 769 | 716 | 19% |
| [13-levels](inspector/13-levels.png) | 965 | 912 | 18% |
| [14-audio](inspector/14-audio.png) | 1336 | 1353 | 18% |
| [15-movie](inspector/15-movie.png) | 1446 | 1461 | 18% |
| [16-still](inspector/16-still.png) | 1364 | 1381 | 19% |
| [17-opacity](inspector/17-opacity.png) | 879 | 824 | 19% |
| [18-saturation](inspector/18-saturation.png) | 853 | 800 | 19% |
| [19-template](inspector/19-template.png) | 1680 | 1716 | 20% |
| [20-volume](inspector/20-volume.png) | 853 | 800 | 19% |
| [21-commit](inspector/21-commit.png) | 703 | 665 | 18% |
| [22-imagescroller](inspector/22-imagescroller.png) | 1254 | 1273 | 19% |
| [23-separator](inspector/23-separator.png) | 703 | 665 | 17% |
| [24-print](inspector/24-print.png) | 771 | 724 | 20% |
| [25-clearoutput](inspector/25-clearoutput.png) | 795 | 742 | 19% |
| [26-solidcolor](inspector/26-solidcolor.png) | 935 | 882 | 18% |
| [27-customcommand](inspector/27-customcommand.png) | 1077 | 1026 | 20% |
| [28-oscoutput](inspector/28-oscoutput.png) | 907 | 852 | 19% |
| [29-playoutcommand](inspector/29-playoutcommand.png) | 771 | 723 | 20% |
| [30-fadetoblack](inspector/30-fadetoblack.png) | 907 | 854 | 19% |
| [31-perspective](inspector/31-perspective.png) | 1101 | 1044 | 17% |
| [32-rotation](inspector/32-rotation.png) | 879 | 824 | 19% |
| [33-anchor](inspector/33-anchor.png) | 907 | 852 | 18% |
| [34-crop](inspector/34-crop.png) | 937 | 884 | 17% |
| [35-httpget](inspector/35-httpget.png) | 1200 | 862 | 39% |
| [36-httppost](inspector/36-httppost.png) | 1200 | 862 | 39% |
| [37-reset](inspector/37-reset.png) | 703 | 665 | 18% |
| [38-html](inspector/38-html.png) | 1338 | 1357 | 18% |
| [39-routechannel](inspector/39-routechannel.png) | 799 | 751 | 20% |
| [40-routevideolayer](inspector/40-routevideolayer.png) | 827 | 779 | 19% |
| [41-autoplaygateway](inspector/41-autoplaygateway.png) | 797 | 748 | 19% |
| [42-focusgateway](inspector/42-focusgateway.png) | 797 | 748 | 19% |
| [43-commandgateway](inspector/43-commandgateway.png) | 797 | 748 | 19% |
| [44-stopautoloops](inspector/44-stopautoloops.png) | 703 | 665 | 18% |
| [45-shellcommand](inspector/45-shellcommand.png) | 915 | 847 | 20% |
| [46-group](inspector/46-group.png) | 1041 | 1014 | 17% |
