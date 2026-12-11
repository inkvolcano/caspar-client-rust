# Visual parity: Live, Preview, Audio Levels, NDI and Presenter View

The C++ client's Live, Preview, Audio Levels and NDI panels and its
Rundown > Presenter View On A Channel dialog next to the Rust ones, from the
same data (work item 186; every theme at 100 % and 250 % and the states below
added by item 379). Each picture in [media/](media/)`<Theme>-<scale>/` is
three panels: the C++ widget, the Rust one, and their difference (pixels that
differ, in red, over the C++ picture dimmed). The Library and Action panels
are in [library-states.md](library-states.md).

## How the pictures are made

* **Data.** One fixture, [`tests/visual/media/fixture.txt`](../../tests/visual/media/fixture.txt):
  one block per picture (26 scenes) giving the panel, its size, configuration
  rows, servers (never connected), library rows with
  [`thumbnail.png`](../../tests/visual/media/thumbnail.png) as their
  thumbnail, a library selection, OSC audio readings (one, or several with a
  delay between them for falling meters), a server media folder holding a
  real clip ([`media/CLIP.webm`](../../tests/visual/media/media/CLIP.webm),
  2 s of `testsrc2`) for the Preview's movie player, NDI tiles (connecting,
  a frame, signal lost), Safe Start, NDI loaded or not, and Collapse. The
  format is at the top of the file.
* **C++.** [`oracle/visual_media`](../../oracle/visual_media/) builds the
  original's libraries with its own CMake (`hook.cmake` adds the target, no
  change to the original) and links `media_visual.cpp`: fresh database, the
  theme's stylesheets and Open Sans as `Shell/Main.cpp` loads them, the scene's
  rows written into the original's tables, `DeviceManager` started, then the
  original widget is built, shown, given the selection
  (`LibraryItemSelectedEvent`), the reading (`audioSubscriptionReceived` on
  each meter) or Collapse (`toggleExpandCollapse`), and grabbed. One process
  per scene, because the managers are singletons. The original loads NDI on
  Windows only, so for the "NDI loaded" scenes the harness sets the panel's
  `ndiStarted`/`ndiAvailable` and calls its own `restoreConfig()` and
  `rebuildGrid()` (no sources found yet). `VISUAL_GEOMETRY=1` prints every
  child widget's place, for measuring.
* **Rust.** [`tests/visual/media`](../../tests/visual/media/) (`caspar-visual-media`)
  draws `LivePanel`, `PreviewPanel`, `AudioLevelsPanel`, `NdiPanelView` and
  `PresenterOutputDialog` with the shell's theme and fonts, a panel inside a
  `dock::PanelFrame` with the shell's frame style, at the height the shell's layout
  gives it; the picture is the tab's body (the C++ picture has no main-window
  dock title either). Settings are a fresh database's configuration
  (`DbSettings`, `RunSheet` as the shell has them); servers, thumbnails and OSC
  are `caspar-preview`'s in-memory stand-ins holding the scene's rows. The
  dialog is drawn in its own frame (`PresenterOutputDialog::frame`), without
  the egui window's title bar.

```
BUILD=<cmake dir> tests/visual/media/sweep.sh /path/to/casparcg-client   # 3 themes x 100/250 %
RUST_ONLY=1 tests/visual/media/sweep.sh x                                 # Rust side again
THEMES=Curve SCALES=2.5 SCENES="21-levels-falling" ...                    # narrow it
```

`sweep.sh` runs `oracle/visual_media/build.sh` (C++, `QT_SCALE_FACTOR`) and
`tests/visual/media/run.sh` (Rust, `WINIT_X11_SCALE_FACTOR`) for each theme
and scale on a 3200 x 2400 Xvfb screen, and writes `media/<Theme>-<scale>/`
and the score table `media/<Theme>-<scale>.md` (scale `1` or `25`). The
original's commit is in `tests/visual/media/ORIGINAL_COMMIT`. A run with
`SCENES` rewrites that theme's table with only those scenes: run the whole
sweep before committing.

Two harness details keep the comparison fair. The C++ Audio Levels readout
redraws only on its monitor's 250 ms tick, so falling-level scenes wait
(`wait 400`) and the Rust harness sends readings only once the panel is on
screen. At 250 % Qt paints on whole logical pixels from the widget's origin,
so the Rust harness puts the panel's body on an even logical point, as the
C++ window places it (otherwise the meter blocks round 17 + 3 px instead of
Qt's 18 + 2).

## What was fixed

The first comparison differed in 5 to 89% of each picture. Fixed:

* **Tab bars** (new `caspar_common::panel_tabs`, used by all four panels).
  Each panel drew its name as an egui selectable label with an egui button
  for "≡". They are now the style sheet's `QTabWidget`: a 23 px bar (22 for
  NDI, which has no rule of its own), tabs padded 10 px, the selected tab
  filled with the theme's tab colour in Audio Levels and NDI and transparent
  in Live and Preview (their `#tabWidget… QTabBar::tab` rules), unselected
  tabs in the dim text colour, the pane's 1 px blue line under the bar, and
  the 22 x 22 `QToolButton` corner button with its border and "≡", flush
  right with its bottom on the line. The tab page starts right under the line
  (egui's item spacing left a 4 px band). The theme stores the colours in the
  egui context (`theme::tab_bar_colors`, read from each theme's style sheet).
  The NDI panel's title was plain bold text with no tab at all.
* **Tab pages** (`panel_tabs::pane`): `#tabWidgetLive::pane`'s background
  with its transparent 1 px side borders and window-coloured bottom border;
  Audio Levels' page widget on the window colour inside it.
* **Live with no stream** was black. It shows the page colour and the
  original's `StreamNotAvailableSmall.png`, centred and cut to the panel, as
  `#labelLiveSmall` does; black only once a stream plays in the panel.
* **Presenter View dialog**: Qt's 11 px dialog margins and 6 px spacing (the
  window had egui's 6 px); the served/not-served line wraps (it ran off the
  dialog when the Serve button was hidden, pushing Close out of sight); the
  form is a `QFormLayout`, fields stretched across the dialog; the buttons are
  `QDialogButtonBox`'s, 80 x 23 at least, at the bottom.
* **NDI notice** (runtime missing, Safe Start): the title is bold, the link
  underlined, and the whole notice centred in the panel; it was at the top.
* **Audio meters**: the "Ch N" labels are 9 px grey (`#labelAudioMeterChannel`,
  lighter in Light), not 11 px text colour; the meters sit in the middle of
  the page's height as `QHBoxLayout` places them; the loudness readout's
  "LOUDNESS" is bold with 1 px letter spacing.

## What was fixed in item 379 (every theme, 100 % and 250 %)

* **Curve and Light tab bars** (`panel_tabs`, `theme::boxed_tabs`): boxed,
  rounded tabs with the sheet's gradients, borders, 20 px padding and the
  selected tab's own bottom padding (3 px with the panel's rule, 5 with the
  default), tabs overlapping by 1 px, the pane's line as a row of its own
  under Live/Preview/Levels and under the tabs in NDI; a gradient corner
  button, and in Live the transparent `#toolButtonLiveDropdown` with its
  `Dropdown.png` drawn 2 px off centre as Qt does. Pane boxes (rounded
  bottom corners) round the pages, NDI's grid included (`framed_page`).
* **Tab text colours**: tab titles were always laid out white, so Light's
  tabs were white on light grey; they now take the theme's colours.
* **Too many tabs**: Audio Levels with tabs wider than the bar shows Qt's two
  16 px scroll buttons left of the menu button and clips the tabs.
* **Collapsed panels**: the bar keeps the pane's line on its last row, as Qt
  does when the panel is one row shorter than the bar.
* **Menu button "≡"**: Qt's DejaVu Sans glyph, three bars with their
  antialiased rows, instead of three solid bars.
* **Preview transport bar**: Qt's 22 px bar with 2 px margins, 22 x 22 tool
  buttons, the theme's `QSlider` groove, sub-page and handle, and the time
  right-aligned in 90 px; no gap above the bar.
* **Loudness readout**: Qt's monospace (`Consolas, monospace`: Consolas on
  Windows, DejaVu Sans Mono (Bold) on Linux, Menlo on macOS) at the C++
  label heights 13/26/12/13 px, the readout as tall as the row with its text
  at the top, refreshed only on the monitor's tick like the C++ labels.

## Accepted

* **Font rasterisation**: most of what is left in every picture is glyph
  edges (Qt's FreeType hinting vs egui's).
* **Placeholder arrow**: the C++ Preview's "Settings → Servers" draws "→" from
  a fallback font that looks like "➔"; Rust draws Open Sans's own "→". Lines
  break in slightly different places.
* **Presenter View form**: egui drag values (centred numbers, no arrows)
  instead of spin boxes and egui's combo arrow, as in the Inspector
  ([inspector.md](inspector.md)). With no server Qt spreads the dialog's spare
  height between the form's rows; Rust keeps them together and puts the space
  above the buttons. The Close button has no icon.
* **NDI grid**: tiles land a pixel or two apart from the C++ grid (rounding
  of the 16:9 cell sizes).
* **Presenter View controls** (17-19, 12-25 %): spin boxes and combo boxes
  are egui's until the Qt-style controls of PR #272 (`caspar-widgets`) land;
  the rest of the dialog matches.
* **Preview movie** (20): the clip's colours differ by decoder (Qt Multimedia
  vs FFmpeg) and by the frame each shows after 1.5 s.
* **Preview placeholder text** (05): line breaks and Qt's fallback "→".
* **Not compared**: Live with a playing stream (the C++ Live draws through
  libVLC into its own X window, which `QWidget::grab` cannot capture), a
  template in the web view, and the 1280 x 720 Live window.

Left for the shell: nothing in these panels; for the Library see
[library-states.md](library-states.md).

## Results (item 379: share of pixels that differ)

| Scene | [Flat 100 %](media/Flat-1.md) | [Flat 250 %](media/Flat-25.md) | [Curve 100 %](media/Curve-1.md) | [Curve 250 %](media/Curve-25.md) | [Light 100 %](media/Light-1.md) | [Light 250 %](media/Light-25.md) |
|---|---|---|---|---|---|---|
| 01-live | [0%](media/Flat-1/01-live.png) | [0%](media/Flat-25/01-live.png) | [0%](media/Curve-1/01-live.png) | [0%](media/Curve-25/01-live.png) | [0%](media/Light-1/01-live.png) | [2%](media/Light-25/01-live.png) |
| 02-live-collapsed | [1%](media/Flat-1/02-live-collapsed.png) | [3%](media/Flat-25/02-live-collapsed.png) | [2%](media/Curve-1/02-live-collapsed.png) | [2%](media/Curve-25/02-live-collapsed.png) | [1%](media/Light-1/02-live-collapsed.png) | [4%](media/Light-25/02-live-collapsed.png) |
| 03-preview-empty | [0%](media/Flat-1/03-preview-empty.png) | [1%](media/Flat-25/03-preview-empty.png) | [1%](media/Curve-1/03-preview-empty.png) | [1%](media/Curve-25/03-preview-empty.png) | [1%](media/Light-1/03-preview-empty.png) | [1%](media/Light-25/03-preview-empty.png) |
| 04-preview-thumbnail | [0%](media/Flat-1/04-preview-thumbnail.png) | [1%](media/Flat-25/04-preview-thumbnail.png) | [1%](media/Curve-1/04-preview-thumbnail.png) | [1%](media/Curve-25/04-preview-thumbnail.png) | [1%](media/Light-1/04-preview-thumbnail.png) | [1%](media/Light-25/04-preview-thumbnail.png) |
| 05-preview-movie-not-found | [7%](media/Flat-1/05-preview-movie-not-found.png) | [5%](media/Flat-25/05-preview-movie-not-found.png) | [7%](media/Curve-1/05-preview-movie-not-found.png) | [5%](media/Curve-25/05-preview-movie-not-found.png) | [6%](media/Light-1/05-preview-movie-not-found.png) | [5%](media/Light-25/05-preview-movie-not-found.png) |
| 06-preview-collapsed | [3%](media/Flat-1/06-preview-collapsed.png) | [5%](media/Flat-25/06-preview-collapsed.png) | [6%](media/Curve-1/06-preview-collapsed.png) | [5%](media/Curve-25/06-preview-collapsed.png) | [4%](media/Light-1/06-preview-collapsed.png) | [6%](media/Light-25/06-preview-collapsed.png) |
| 07-levels-no-server | [1%](media/Flat-1/07-levels-no-server.png) | [1%](media/Flat-25/07-levels-no-server.png) | [1%](media/Curve-1/07-levels-no-server.png) | [1%](media/Curve-25/07-levels-no-server.png) | [0%](media/Light-1/07-levels-no-server.png) | [1%](media/Light-25/07-levels-no-server.png) |
| 08-levels-one-server | [2%](media/Flat-1/08-levels-one-server.png) | [2%](media/Flat-25/08-levels-one-server.png) | [2%](media/Curve-1/08-levels-one-server.png) | [2%](media/Curve-25/08-levels-one-server.png) | [1%](media/Light-1/08-levels-one-server.png) | [2%](media/Light-25/08-levels-one-server.png) |
| 09-levels-reading | [2%](media/Flat-1/09-levels-reading.png) | [2%](media/Flat-25/09-levels-reading.png) | [2%](media/Curve-1/09-levels-reading.png) | [2%](media/Curve-25/09-levels-reading.png) | [1%](media/Light-1/09-levels-reading.png) | [2%](media/Light-25/09-levels-reading.png) |
| 10-levels-two-servers | [3%](media/Flat-1/10-levels-two-servers.png) | [3%](media/Flat-25/10-levels-two-servers.png) | [3%](media/Curve-1/10-levels-two-servers.png) | [3%](media/Curve-25/10-levels-two-servers.png) | [3%](media/Light-1/10-levels-two-servers.png) | [3%](media/Light-25/10-levels-two-servers.png) |
| 11-levels-collapsed | [3%](media/Flat-1/11-levels-collapsed.png) | [4%](media/Flat-25/11-levels-collapsed.png) | [4%](media/Curve-1/11-levels-collapsed.png) | [4%](media/Curve-25/11-levels-collapsed.png) | [2%](media/Light-1/11-levels-collapsed.png) | [4%](media/Light-25/11-levels-collapsed.png) |
| 12-ndi-runtime-missing | [6%](media/Flat-1/12-ndi-runtime-missing.png) | [6%](media/Flat-25/12-ndi-runtime-missing.png) | [6%](media/Curve-1/12-ndi-runtime-missing.png) | [5%](media/Curve-25/12-ndi-runtime-missing.png) | [4%](media/Light-1/12-ndi-runtime-missing.png) | [5%](media/Light-25/12-ndi-runtime-missing.png) |
| 13-ndi-safe-start | [6%](media/Flat-1/13-ndi-safe-start.png) | [5%](media/Flat-25/13-ndi-safe-start.png) | [6%](media/Curve-1/13-ndi-safe-start.png) | [5%](media/Curve-25/13-ndi-safe-start.png) | [5%](media/Light-1/13-ndi-safe-start.png) | [4%](media/Light-25/13-ndi-safe-start.png) |
| 14-ndi-one-output | [2%](media/Flat-1/14-ndi-one-output.png) | [2%](media/Flat-25/14-ndi-one-output.png) | [2%](media/Curve-1/14-ndi-one-output.png) | [2%](media/Curve-25/14-ndi-one-output.png) | [2%](media/Light-1/14-ndi-one-output.png) | [2%](media/Light-25/14-ndi-one-output.png) |
| 15-ndi-four-outputs | [4%](media/Flat-1/15-ndi-four-outputs.png) | [3%](media/Flat-25/15-ndi-four-outputs.png) | [3%](media/Curve-1/15-ndi-four-outputs.png) | [3%](media/Curve-25/15-ndi-four-outputs.png) | [4%](media/Light-1/15-ndi-four-outputs.png) | [4%](media/Light-25/15-ndi-four-outputs.png) |
| 16-ndi-collapsed | [4%](media/Flat-1/16-ndi-collapsed.png) | [6%](media/Flat-25/16-ndi-collapsed.png) | [7%](media/Curve-1/16-ndi-collapsed.png) | [5%](media/Curve-25/16-ndi-collapsed.png) | [4%](media/Light-1/16-ndi-collapsed.png) | [4%](media/Light-25/16-ndi-collapsed.png) |
| 17-presenter-no-server | [13%](media/Flat-1/17-presenter-no-server.png) | [12%](media/Flat-25/17-presenter-no-server.png) | [19%](media/Curve-1/17-presenter-no-server.png) | [18%](media/Curve-25/17-presenter-no-server.png) | [25%](media/Light-1/17-presenter-no-server.png) | [24%](media/Light-25/17-presenter-no-server.png) |
| 18-presenter-not-connected | [13%](media/Flat-1/18-presenter-not-connected.png) | [11%](media/Flat-25/18-presenter-not-connected.png) | [19%](media/Curve-1/18-presenter-not-connected.png) | [17%](media/Curve-25/18-presenter-not-connected.png) | [25%](media/Light-1/18-presenter-not-connected.png) | [24%](media/Light-25/18-presenter-not-connected.png) |
| 19-presenter-on | [12%](media/Flat-1/19-presenter-on.png) | [12%](media/Flat-25/19-presenter-on.png) | [23%](media/Curve-1/19-presenter-on.png) | [23%](media/Curve-25/19-presenter-on.png) | [24%](media/Light-1/19-presenter-on.png) | [23%](media/Light-25/19-presenter-on.png) |
| 20-preview-movie | [4%](media/Flat-1/20-preview-movie.png) | [4%](media/Flat-25/20-preview-movie.png) | [5%](media/Curve-1/20-preview-movie.png) | [4%](media/Curve-25/20-preview-movie.png) | [4%](media/Light-1/20-preview-movie.png) | [5%](media/Light-25/20-preview-movie.png) |
| 21-levels-falling | [3%](media/Flat-1/21-levels-falling.png) | [3%](media/Flat-25/21-levels-falling.png) | [3%](media/Curve-1/21-levels-falling.png) | [3%](media/Curve-25/21-levels-falling.png) | [2%](media/Light-1/21-levels-falling.png) | [3%](media/Light-25/21-levels-falling.png) |
| 22-levels-two-servers-reading | [4%](media/Flat-1/22-levels-two-servers-reading.png) | [4%](media/Flat-25/22-levels-two-servers-reading.png) | [3%](media/Curve-1/22-levels-two-servers-reading.png) | [3%](media/Curve-25/22-levels-two-servers-reading.png) | [2%](media/Light-1/22-levels-two-servers-reading.png) | [3%](media/Light-25/22-levels-two-servers-reading.png) |
| 23-ndi-connecting | [2%](media/Flat-1/23-ndi-connecting.png) | [2%](media/Flat-25/23-ndi-connecting.png) | [2%](media/Curve-1/23-ndi-connecting.png) | [2%](media/Curve-25/23-ndi-connecting.png) | [2%](media/Light-1/23-ndi-connecting.png) | [2%](media/Light-25/23-ndi-connecting.png) |
| 24-ndi-frame | [5%](media/Flat-1/24-ndi-frame.png) | [5%](media/Flat-25/24-ndi-frame.png) | [5%](media/Curve-1/24-ndi-frame.png) | [5%](media/Curve-25/24-ndi-frame.png) | [5%](media/Light-1/24-ndi-frame.png) | [5%](media/Light-25/24-ndi-frame.png) |
| 25-ndi-signal-lost | [4%](media/Flat-1/25-ndi-signal-lost.png) | [5%](media/Flat-25/25-ndi-signal-lost.png) | [4%](media/Curve-1/25-ndi-signal-lost.png) | [5%](media/Curve-25/25-ndi-signal-lost.png) | [4%](media/Light-1/25-ndi-signal-lost.png) | [5%](media/Light-25/25-ndi-signal-lost.png) |
| 26-ndi-four-mixed | [8%](media/Flat-1/26-ndi-four-mixed.png) | [7%](media/Flat-25/26-ndi-four-mixed.png) | [6%](media/Curve-1/26-ndi-four-mixed.png) | [7%](media/Curve-25/26-ndi-four-mixed.png) | [8%](media/Light-1/26-ndi-four-mixed.png) | [8%](media/Light-25/26-ndi-four-mixed.png) |

## Results (item 186, Flat 100 %, before item 379)

| Scene | C++ size | Rust size | Differing pixels before | after |
|---|---|---|---|---|
| [01-live](media/Flat-1/01-live.png) | 300x188 | 300x188 | 89% | 0% |
| [02-live-collapsed](media/Flat-1/02-live-collapsed.png) | 300x25 | 300x25 | 18% | 1% |
| [03-preview-empty](media/Flat-1/03-preview-empty.png) | 300x188 | 300x188 | 5% | 0% |
| [04-preview-thumbnail](media/Flat-1/04-preview-thumbnail.png) | 300x188 | 300x188 | 8% | 0% |
| [05-preview-movie-not-found](media/Flat-1/05-preview-movie-not-found.png) | 300x188 | 300x188 | 12% | 7% |
| [06-preview-collapsed](media/Flat-1/06-preview-collapsed.png) | 300x25 | 300x25 | 24% | 3% |
| [07-levels-no-server](media/Flat-1/07-levels-no-server.png) | 386x147 | 386x147 | 4% | 1% |
| [08-levels-one-server](media/Flat-1/08-levels-one-server.png) | 386x147 | 386x147 | 16% | 3% |
| [09-levels-reading](media/Flat-1/09-levels-reading.png) | 386x147 | 386x147 | 23% | 3% |
| [10-levels-two-servers](media/Flat-1/10-levels-two-servers.png) | 386x147 | 386x147 | 19% | 4% |
| [11-levels-collapsed](media/Flat-1/11-levels-collapsed.png) | 386x25 | 386x25 | 26% | 3% |
| [12-ndi-runtime-missing](media/Flat-1/12-ndi-runtime-missing.png) | 300x188 | 300x188 | 10% | 6% |
| [13-ndi-safe-start](media/Flat-1/13-ndi-safe-start.png) | 300x188 | 300x188 | 8% | 6% |
| [14-ndi-one-output](media/Flat-1/14-ndi-one-output.png) | 300x188 | 300x188 | 6% | 2% |
| [15-ndi-four-outputs](media/Flat-1/15-ndi-four-outputs.png) | 300x188 | 300x188 | 9% | 4% |
| [16-ndi-collapsed](media/Flat-1/16-ndi-collapsed.png) | 300x25 | 300x25 | 18% | 4% |
| [17-presenter-no-server](media/Flat-1/17-presenter-no-server.png) | 560x260 | 560x260 | 34% | 13% |
| [18-presenter-not-connected](media/Flat-1/18-presenter-not-connected.png) | 560x260 | 560x260 | 34% | 13% |
| [19-presenter-on](media/Flat-1/19-presenter-on.png) | 560x260 | 560x260 | 33% | 12% |
