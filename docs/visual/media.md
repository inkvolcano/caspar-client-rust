# Visual parity: Live, Preview, Audio Levels, NDI and Presenter View

The C++ client's Live, Preview, Audio Levels and NDI panels and its
Rundown > Presenter View On A Channel dialog next to the Rust ones, from the
same data (work item 186). Each picture in [media/](media/) is three panels:
the C++ widget, the Rust one, and their difference (pixels that differ, in red,
over the C++ picture dimmed).

## How the pictures are made

* **Data.** One fixture, [`tests/visual/media/fixture.txt`](../../tests/visual/media/fixture.txt):
  one block per picture (19 scenes) giving the panel, its size, configuration
  rows, servers (never connected), library rows with
  [`thumbnail.png`](../../tests/visual/media/thumbnail.png) as their
  thumbnail, a library selection, one OSC audio reading, Safe Start, NDI
  loaded or not, and Collapse. The format is at the top of the file.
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
oracle/visual_media/build.sh /path/to/casparcg-client   # C++ pictures, target/visual/media/cpp
tests/visual/media/run.sh                               # Rust pictures, then docs/visual/media/*.png
```

Both run under Xvfb (`BUILD=` lets the C++ script reuse another build folder,
such as the Inspector oracle's). The original's commit is in
`tests/visual/media/ORIGINAL_COMMIT`. Flat theme; both scripts take a theme
(`Flat`, `Curve`, `Light`).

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
* **Loudness readout** large value: Qt asks for Consolas and gets DejaVu Sans
  Mono Bold on Linux; Rust uses egui's monospace face.
* **NDI grid**: tiles land a pixel or two apart from the C++ grid (rounding
  of the 16:9 cell sizes).
* **Not compared**: a playing stream or clip, a template in the web view, and
  NDI video (nothing to play in the harness); NDI tiles with a source; the
  1280 x 720 Live window (plain black in both).

## Results (Flat)

| Scene | C++ size | Rust size | Differing pixels before | after |
|---|---|---|---|---|
| [01-live](media/01-live.png) | 300x188 | 300x188 | 89% | 0% |
| [02-live-collapsed](media/02-live-collapsed.png) | 300x25 | 300x25 | 18% | 1% |
| [03-preview-empty](media/03-preview-empty.png) | 300x188 | 300x188 | 5% | 0% |
| [04-preview-thumbnail](media/04-preview-thumbnail.png) | 300x188 | 300x188 | 8% | 0% |
| [05-preview-movie-not-found](media/05-preview-movie-not-found.png) | 300x188 | 300x188 | 12% | 7% |
| [06-preview-collapsed](media/06-preview-collapsed.png) | 300x25 | 300x25 | 24% | 3% |
| [07-levels-no-server](media/07-levels-no-server.png) | 386x147 | 386x147 | 4% | 1% |
| [08-levels-one-server](media/08-levels-one-server.png) | 386x147 | 386x147 | 16% | 3% |
| [09-levels-reading](media/09-levels-reading.png) | 386x147 | 386x147 | 23% | 3% |
| [10-levels-two-servers](media/10-levels-two-servers.png) | 386x147 | 386x147 | 19% | 4% |
| [11-levels-collapsed](media/11-levels-collapsed.png) | 386x25 | 386x25 | 26% | 3% |
| [12-ndi-runtime-missing](media/12-ndi-runtime-missing.png) | 300x188 | 300x188 | 10% | 6% |
| [13-ndi-safe-start](media/13-ndi-safe-start.png) | 300x188 | 300x188 | 8% | 6% |
| [14-ndi-one-output](media/14-ndi-one-output.png) | 300x188 | 300x188 | 6% | 2% |
| [15-ndi-four-outputs](media/15-ndi-four-outputs.png) | 300x188 | 300x188 | 9% | 4% |
| [16-ndi-collapsed](media/16-ndi-collapsed.png) | 300x25 | 300x25 | 18% | 4% |
| [17-presenter-no-server](media/17-presenter-no-server.png) | 560x260 | 560x260 | 34% | 13% |
| [18-presenter-not-connected](media/18-presenter-not-connected.png) | 560x260 | 560x260 | 34% | 13% |
| [19-presenter-on](media/19-presenter-on.png) | 560x260 | 560x260 | 33% | 12% |
