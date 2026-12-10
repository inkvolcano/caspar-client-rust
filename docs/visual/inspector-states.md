# Visual parity: the Inspector in every state (item 378)

[inspector.md](inspector.md) compares every item type with every property
set. This page adds the states an operator meets: each item type as a new
row on a server with no target, targets that are in the Library, missing
from it or on no server, a server with a locked channel, a Library row
selected, nothing selected, and several rows selected (the multi-selection
banner). Every scene in the three themes at 100 % and 250 %.

## How the pictures are made

The same two harnesses as [inspector.md](inspector.md), with a scenes file:

* [`tests/visual/inspector/states.xml`](../../tests/visual/inspector/states.xml):
  rows 1-46 are each item type as the Library makes it (type, server,
  label only), rows 47-55 the target and multi-selection cases.
* [`tests/visual/inspector/scenes.txt`](../../tests/visual/inspector/scenes.txt):
  `@sql` lines both harnesses run on the fresh database (two servers,
  "Server" and "Locked" with channel 1 locked, and six Library entries), then
  one line per picture: `select N[,M...]`, `library N` or `empty`.
* C++: `oracle/visual_inspector/inspector_visual.cpp` runs the SQL, starts the
  original `DeviceManager` after the Inspector exists (so its `deviceAdded`
  fills the Server box, as in the client), and fires the original's
  `RundownItemSelectedEvent` (with `allCommands` for several rows),
  `LibraryItemSelectedEvent` or `EmptyRundownEvent`. `DUMP_GEOMETRY=1` prints
  every visible widget's rectangle and size hints, which is how the fixes
  below were measured.
* Rust: the harness host answers servers and Library names from the same
  database, and the Media line as the C++ one shows it with no scanner
  running.
* 250 %: `QT_SCALE_FACTOR=2.5` for Qt, `WINIT_X11_SCALE_FACTOR=2.5` for egui.

```
FIXTURE=$PWD/tests/visual/inspector/states.xml SCALE=2.5 \
  oracle/visual_inspector/build.sh <casparcg-client> target/visual/states/cpp-Flat-2.5 400 Flat \
  $PWD/tests/visual/inspector/scenes.txt
RUST=target/visual/states/rust-Flat-2.5 DOCS=target/visual/states/cmp-Flat-2.5 SCALE=2.5 THEME=Flat \
  SCENES=tests/visual/inspector/scenes.txt FIXTURE=tests/visual/inspector/states.xml \
  tests/visual/inspector/run.sh target/visual/states/cpp-Flat-2.5
```

## What was fixed

Measured against the C++ widgets' geometry at 400 px (Flat), in
`caspar-panel-inspector` and `caspar-widgets` (this branch carries PR #272's
Qt-style spin, combo and check boxes, merged with main):

* **Reference picture row** is the C++ QHBoxLayout squeezed: the buttons are
  77 px each, start 81 px apart and overlap the picture, the last runs off the
  row, and a squeezed button cuts its text at both ends ("om Previe"), as
  Qt's do. The row has the style sheet's QWidget fill, the empty picture its
  own rgba(0,0,0,60) box, and the "Reference" label sits at the top.
* **Push buttons**: Qt's `min-width` is the contents box, so a Flat button is
  at least 77 px (55 + padding + border), not 57.
* **Sliders** are a new `caspar_widgets::Slider` from the `QSlider` rules:
  5 px groove, blue sub-page, 8 x 15 px handle (egui's was a white block).
* **Embedded Transform** is the .ui grid: 22 px rows 2 apart, a 70 px tick
  box column, 30 px name column (names left-aligned), value pairs of a slider
  and a 58 px spin box on the QWidget fill.
* **Section headers** are 17 px (were 20); each page leaves the C++ layout's
  margins above and below (9 and 20 for the .ui grids; Simple Mode 6/6,
  Transform 2/2, File Recorder 9/9, Gateway 4/4, Shell Command 10/10).
* **Label + check box rows** (Loop, Freeze on load...) are 26 px apart as in
  the grids, not 24.
* The Media line shows in the harness as it does in the C++.

The mean share of differing pixels went from 19.5% to 16.3% (Flat, 100 %)
over these scenes, and from 19.6% to 15.9% over [inspector.md](inspector.md)'s
pictures. The Inspector window audit stays at 233/233.

## Light (item 417)

The 41% Light figure was mostly the C++ side: the client's CMake build
leaves `Stylesheets/Light` out of its resources (known issue 54), so the C++
Light pictures were unstyled Fusion. `oracle/visual_inspector` now reads a
missing theme's files from `STYLESHEETS=<client>/src/Widgets/Stylesheets`
(`build.sh` sets it), as the Library harness does, which alone brought Light
to 24%. Light's input rules (`QLineEdit`/`QSpinBox`/`QComboBox` `min-height:
20px`, 1 px borders, combo `padding-left: 5px`) are Curve's, so the fields
already had Curve's geometry; what differed, now fixed in all three themes:

* **Header bars** take `QTreeView::item:has-children` (Flat 45, Curve 55,
  Light white): the style sheet's brush wins over the items' rgb(45, 45, 45).
  Headers from the .ui file (Metadata, Output, Video...) have a `NoBrush`
  foreground, so their titles are the tree's `color` (190 in Flat/Curve, 100
  in Light), not white; the five the code adds (Simple Mode, Template
  Settings, Embedded Transform, Shell Command, NDI Input) are white, except in
  Light, where white on white cannot be read (DIFFERENCES.md,
  `panel-inspector/light-code-added-headers-readable`).
* **Labels** are `#treeWidgetInspector QLabel` (Light rgb(100, 100, 100));
  fields, check boxes and buttons keep the theme's text colour
  (`caspar_widgets::style::control_text`).
* **Placeholder text** is the text colour at half alpha, as Qt 6's
  PlaceholderText (rgb(144, 144, 144) on Light's white fields).
* **Line edits** are 22 px boxes with the text 4 px in (they were 24 px with
  egui's 10 x 3 button padding), and as wide as the field column (they and
  the Notes boxes were 8 px short).

| Theme | Scale | Before | After |
|---|---|---|---|
| Flat | 100 % | 16.3% | 15.9% |
| Flat | 250 % | 15.1% | 14.8% |
| Curve | 100 % | 13.9% | 13.2% |
| Curve | 250 % | 12.9% | 12.0% |
| Light | 100 % | 41.1% (24.0% with the C++ side styled) | 17.4% |
| Light | 250 % | 40.0% | 17.2% |

No scene got worse in any theme. The Light pictures in the table below are
against the styled C++ Light.

## Results

| Theme | Scale | Mean differing | Pictures |
|---|---|---|---|
| Flat | 100 % | 15.9% | [01-empty](inspector-states/Flat-100/01-empty.png) [49-movie-target](inspector-states/Flat-100/49-movie-target.png) [54-template-target](inspector-states/Flat-100/54-template-target.png) [56-multi-movies](inspector-states/Flat-100/56-multi-movies.png) |
| Flat | 250 % | 14.8% | [01-empty](inspector-states/Flat-250/01-empty.png) [49-movie-target](inspector-states/Flat-250/49-movie-target.png) [54-template-target](inspector-states/Flat-250/54-template-target.png) [56-multi-movies](inspector-states/Flat-250/56-multi-movies.png) |
| Curve | 100 % | 13.2% | [01-empty](inspector-states/Curve-100/01-empty.png) [49-movie-target](inspector-states/Curve-100/49-movie-target.png) [54-template-target](inspector-states/Curve-100/54-template-target.png) [56-multi-movies](inspector-states/Curve-100/56-multi-movies.png) |
| Curve | 250 % | 12.0% | [01-empty](inspector-states/Curve-250/01-empty.png) [49-movie-target](inspector-states/Curve-250/49-movie-target.png) [54-template-target](inspector-states/Curve-250/54-template-target.png) [56-multi-movies](inspector-states/Curve-250/56-multi-movies.png) |
| Light | 100 % | 17.4% | [01-empty](inspector-states/Light-100/01-empty.png) [49-movie-target](inspector-states/Light-100/49-movie-target.png) [54-template-target](inspector-states/Light-100/54-template-target.png) [56-multi-movies](inspector-states/Light-100/56-multi-movies.png) |
| Light | 250 % | 17.2% | [01-empty](inspector-states/Light-250/01-empty.png) [49-movie-target](inspector-states/Light-250/49-movie-target.png) [54-template-target](inspector-states/Light-250/54-template-target.png) [56-multi-movies](inspector-states/Light-250/56-multi-movies.png) |

All 57 Flat 100 % pictures are in [inspector-states/Flat-100](inspector-states/Flat-100/);
the other combinations keep four each (run the commands above for all).
At 250 % neither client clips or overflows, and both draw text and controls
sharp (egui and Qt both lay out in logical pixels); the differences are the
same as at 100 %.

## What is left

* **Dock margin**: egui_dock's tab body is 6 px in from the sides and 4 under
  the tab bar; the C++ tree fills its pane (item 375, PR #342).
* **Tab**: the Rust dock tab is drawn selected (blue); the C++ one is the
  plain QTabBar tab (window chrome, item 382/383).
* **HTTP GET/POST data table** is as tall as its rows; the C++ table is a
  fixed 400 px (37%/38%).
* **Field rows** are 24 px with 4 px spacing in Rust against Qt's 22 px
  with 6: the same 28 px pitch, the 22 px boxes centred in the row (1 px
  lower than Qt's).
* **Light tab bar**: Light has no `Linux.css`, so on Linux its `QTabBar::tab`
  keeps Default.css's 17 px min-height and the C++ tab bar is 24 px against
  the dock's 21 (Flat and Curve's Linux.css make it 21 in both). That is the
  dock's chrome (`caspar_ui::theme::tab_bar_height`), not the Inspector's;
  it moves the whole Light panel 3 px, about 1% of the Light pictures.
* **Multi-selection banner** wraps a word earlier in Rust.
* **Text rendering** (hinting, sub-pixel placement): see
  [text.md](text.md).

## Flat, 100 %

| Item | C++ height | Rust height | Differing pixels |
|---|---|---|---|
| [01-empty](inspector-states/Flat-100/01-empty.png) | 400 | 384 | 15% |
| [02-library-movie](inspector-states/Flat-100/02-library-movie.png) | 400 | 384 | 15% |
| [03-new-blendmode](inspector-states/Flat-100/03-new-blendmode.png) | 771 | 756 | 13% |
| [04-new-brightness](inspector-states/Flat-100/04-new-brightness.png) | 853 | 834 | 14% |
| [05-new-contrast](inspector-states/Flat-100/05-new-contrast.png) | 853 | 834 | 14% |
| [06-new-clip](inspector-states/Flat-100/06-new-clip.png) | 937 | 918 | 15% |
| [07-new-chromakey](inspector-states/Flat-100/07-new-chromakey.png) | 855 | 840 | 14% |
| [08-new-decklinkinput](inspector-states/Flat-100/08-new-decklinkinput.png) | 911 | 896 | 14% |
| [09-new-ndiinput](inspector-states/Flat-100/09-new-ndiinput.png) | 964 | 907 | 17% |
| [10-new-filerecorder](inspector-states/Flat-100/10-new-filerecorder.png) | 842 | 836 | 13% |
| [11-new-fill](inspector-states/Flat-100/11-new-fill.png) | 989 | 970 | 14% |
| [12-new-grid](inspector-states/Flat-100/12-new-grid.png) | 853 | 834 | 14% |
| [13-new-gpioutput](inspector-states/Flat-100/13-new-gpioutput.png) | 797 | 780 | 13% |
| [14-new-keyer](inspector-states/Flat-100/14-new-keyer.png) | 769 | 750 | 13% |
| [15-new-levels](inspector-states/Flat-100/15-new-levels.png) | 965 | 946 | 15% |
| [16-new-audio](inspector-states/Flat-100/16-new-audio.png) | 1336 | 1340 | 17% |
| [17-new-movie](inspector-states/Flat-100/17-new-movie.png) | 1446 | 1474 | 22% |
| [18-new-still](inspector-states/Flat-100/18-new-still.png) | 1364 | 1392 | 23% |
| [19-new-opacity](inspector-states/Flat-100/19-new-opacity.png) | 879 | 860 | 14% |
| [20-new-saturation](inspector-states/Flat-100/20-new-saturation.png) | 853 | 834 | 14% |
| [21-new-template](inspector-states/Flat-100/21-new-template.png) | 1581 | 1614 | 20% |
| [22-new-volume](inspector-states/Flat-100/22-new-volume.png) | 853 | 834 | 14% |
| [23-new-commit](inspector-states/Flat-100/23-new-commit.png) | 703 | 682 | 15% |
| [24-new-imagescroller](inspector-states/Flat-100/24-new-imagescroller.png) | 1254 | 1258 | 17% |
| [25-new-separator](inspector-states/Flat-100/25-new-separator.png) | 703 | 682 | 15% |
| [26-new-print](inspector-states/Flat-100/26-new-print.png) | 771 | 756 | 13% |
| [27-new-clearoutput](inspector-states/Flat-100/27-new-clearoutput.png) | 795 | 778 | 13% |
| [28-new-solidcolor](inspector-states/Flat-100/28-new-solidcolor.png) | 935 | 918 | 14% |
| [29-new-customcommand](inspector-states/Flat-100/29-new-customcommand.png) | 1077 | 1060 | 13% |
| [30-new-oscoutput](inspector-states/Flat-100/30-new-oscoutput.png) | 907 | 888 | 13% |
| [31-new-playoutcommand](inspector-states/Flat-100/31-new-playoutcommand.png) | 771 | 756 | 14% |
| [32-new-fadetoblack](inspector-states/Flat-100/32-new-fadetoblack.png) | 907 | 890 | 13% |
| [33-new-perspective](inspector-states/Flat-100/33-new-perspective.png) | 1101 | 1082 | 15% |
| [34-new-rotation](inspector-states/Flat-100/34-new-rotation.png) | 879 | 860 | 14% |
| [35-new-anchor](inspector-states/Flat-100/35-new-anchor.png) | 907 | 888 | 14% |
| [36-new-crop](inspector-states/Flat-100/36-new-crop.png) | 937 | 918 | 15% |
| [37-new-httpget](inspector-states/Flat-100/37-new-httpget.png) | 1200 | 855 | 37% |
| [38-new-httppost](inspector-states/Flat-100/38-new-httppost.png) | 1200 | 855 | 37% |
| [39-new-reset](inspector-states/Flat-100/39-new-reset.png) | 703 | 682 | 15% |
| [40-new-html](inspector-states/Flat-100/40-new-html.png) | 1338 | 1342 | 17% |
| [41-new-routechannel](inspector-states/Flat-100/41-new-routechannel.png) | 799 | 784 | 14% |
| [42-new-routevideolayer](inspector-states/Flat-100/42-new-routevideolayer.png) | 827 | 812 | 14% |
| [43-new-autoplaygateway](inspector-states/Flat-100/43-new-autoplaygateway.png) | 800 | 794 | 12% |
| [44-new-focusgateway](inspector-states/Flat-100/44-new-focusgateway.png) | 800 | 794 | 12% |
| [45-new-commandgateway](inspector-states/Flat-100/45-new-commandgateway.png) | 800 | 794 | 12% |
| [46-new-stopautoloops](inspector-states/Flat-100/46-new-stopautoloops.png) | 703 | 682 | 15% |
| [47-new-shellcommand](inspector-states/Flat-100/47-new-shellcommand.png) | 915 | 885 | 15% |
| [48-new-group](inspector-states/Flat-100/48-new-group.png) | 1024 | 1023 | 12% |
| [49-movie-target](inspector-states/Flat-100/49-movie-target.png) | 1469 | 1474 | 17% |
| [50-movie-target-missing](inspector-states/Flat-100/50-movie-target-missing.png) | 1469 | 1474 | 17% |
| [51-movie-no-server](inspector-states/Flat-100/51-movie-no-server.png) | 1446 | 1450 | 17% |
| [52-movie-locked-channel](inspector-states/Flat-100/52-movie-locked-channel.png) | 1469 | 1474 | 17% |
| [53-still-target](inspector-states/Flat-100/53-still-target.png) | 1387 | 1392 | 18% |
| [54-template-target](inspector-states/Flat-100/54-template-target.png) | 1680 | 1728 | 21% |
| [55-audio-target](inspector-states/Flat-100/55-audio-target.png) | 1336 | 1340 | 17% |
| [56-multi-movies](inspector-states/Flat-100/56-multi-movies.png) | 1521 | 1528 | 19% |
| [57-multi-mixed](inspector-states/Flat-100/57-multi-mixed.png) | 1521 | 1528 | 19% |
