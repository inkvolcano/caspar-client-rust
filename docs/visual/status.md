# Visual parity: Server Status, Activity, Performance, HTTP log, Clock, Duration, OSC time, status bar, Log Viewer

Work items 184 and 380. Item 380 added the sweep over the three themes (Flat,
Curve, Light) at 100 % and 250 %, every Server Status state (locks, timed
locks counting, locks on every server, a frozen output flashing), paused and
looping Activity rows, the status bar (a message, an error longer than the
line, the history open) and the Log Viewer. The whole sweep, 14 fixtures x 3
themes x 2 scales, is in [status-sweep.md](status-sweep.md). Each panel is drawn twice from the same data fixture: once by
the C++ client's own widgets and once by the Rust panels as the shell hosts
them. The two pictures are put side by side with a difference image (red where
they differ by more than 10%). Everything a user would notice was fixed. The
rest is listed under [Accepted](#accepted) with the reason.

| Panel | Fixture | Side by side (C++ · Rust · difference) |
|---|---|---|
| Server Status | [server-status](../../tests/visual/status/fixtures/server-status.fixture) | ![](status/server-status-side.png) |
| Activity | [activity](../../tests/visual/status/fixtures/activity.fixture) | ![](status/activity-side.png) |
| Performance | [performance](../../tests/visual/status/fixtures/performance.fixture) | ![](status/performance-side.png) |
| Http Log | [http-log](../../tests/visual/status/fixtures/http-log.fixture) | ![](status/http-log-side.png) |
| Clock | [clock](../../tests/visual/status/fixtures/clock.fixture) | ![](status/clock-side.png) |
| Duration (`iNews`) | [duration](../../tests/visual/status/fixtures/duration.fixture) | ![](status/duration-side.png) |
| OSC time (a rundown row's timecode) | [osc-time](../../tests/visual/status/fixtures/osc-time.fixture) | ![](status/osc-time-side.png) |
| Server Status, locks and a timed lock counting | [server-status-locks](../../tests/visual/status/fixtures/server-status-locks.fixture) | ![](status/server-status-locks-side.png) |
| Server Status, frozen output flashing | [server-status-frozen](../../tests/visual/status/fixtures/server-status-frozen.fixture) | ![](status/server-status-frozen-side.png) |
| Activity, paused and looping, no headers | [activity-paused](../../tests/visual/status/fixtures/activity-paused.fixture) | ![](status/activity-paused-side.png) |
| Status bar | [status-bar](../../tests/visual/status/fixtures/status-bar.fixture) | ![](status/status-bar-side.png) |
| Status bar, a long error | [status-bar-error](../../tests/visual/status/fixtures/status-bar-error.fixture) | ![](status/status-bar-error-side.png) |
| Status bar, history open | [status-bar-expanded](../../tests/visual/status/fixtures/status-bar-expanded.fixture) | ![](status/status-bar-expanded-side.png) |
| Log Viewer (Help > Show Log...) | [log-viewer](../../tests/visual/status/fixtures/log-viewer.fixture) | ![](status/log-viewer-side.png) |

Curve, Light and 250 % pictures of every row: [status-sweep.md](status-sweep.md).

## How it is rendered

```sh
tests/visual/status/run.sh ../casparcg-client
# one theme, one scale, some fixtures:
THEMES=Curve SCALES=2.5 FIXTURES='server-status*' tests/visual/status/run.sh ../casparcg-client
```

- **Themes and scales.** `VISUAL_THEME` sets Settings > Appearance > Theme in
  both renderers. The C++ build leaves the Light style sheets out of its
  resources (known issue 54), so the harness reads all three from the
  client's source (`STYLESHEETS`). The scale is `QT_SCALE_FACTOR` for Qt and
  `WINIT_X11_SCALE_FACTOR` for the Rust window: 2.5 is Windows' 250 %.
- **Heights.** `size | <w> | hint` makes the panel as high as its size hint
  (as the main window's column makes it): a fixed height taller than the hint
  spreads the spare height through the C++ layout. The C++ renderer writes the
  height it used and the Rust window takes the same.

- **C++**: `oracle/visual_status` is one more target added to the original
  client's own CMake project (`hook.cmake` is passed as
  `CMAKE_PROJECT_Solution_INCLUDE`, so the client's source is not touched). It
  links the client's real libraries and makes the panel widget the way
  `Main.cpp` and `MainWindow` do: an in-memory database with the fixture's
  settings, the theme's style sheets, Open Sans, `AppearanceSettings::load`,
  then the events. It grabs the widget with `QWidget::grab` on Qt's offscreen
  platform. The wall clock is frozen at the fixture's time with libfaketime;
  Qt's timers keep running. The one live server is
  `oracle/smoke/fake_server.py`. The oracle also writes every visible text
  with its rectangle (`golden/<panel>.txt`).
- **Rust**: `cargo run -p caspar-ui --example visual_status -- <fixture>
  <out.ppm>` builds the same `HostedPanels`, `ShellHost` and dock tab
  (`panels::draw`, the shell's dock style and theme, the fixture's time) and
  takes an eframe screenshot under Xvfb.
- The fixture format (`verb | field | ...`) is read by both. Each panel is
  300 px wide, the width of a side column. The OSC time is 220x31, its form's
  size.

## Fixed

| # | Panel | What differed | Now |
|---|---|---|---|
| 1 | Clock, Server Status, Activity, Performance, Http Log | Every panel drew a second title row under its dock tab ("Clock", "Server", ...) with the ≡ menu on it. In the original the tab is the only title and the ≡ is the tab widget's corner widget. | The ≡ sits in the right-hand corner of the tab bar and the content starts right under the tab (`caspar_panel_status::style::{in_tab, panel_header}`, called by the shell's tab viewer). A panel drawn on its own, outside a dock, keeps the title row. |
| 2 | Performance | CPU and MEM were packed next to the row names. | The three columns share the width as `QGridLayout` shares it, so the figures line up at the right as in the original. |
| 3 | Server Status | Lock and stopwatch buttons grew to the theme's button height, so each server's lock row was about 46 px high and PVW/STEP fell out of a 230 px panel. | Fixed 28x20 and 28x16 buttons as in the original's code. |
| 4 | Activity, Server Status | Text the style sheets make `font-weight: bold` (channel headers, times, layer badges, "All", PVW/STEP, timed lock) was regular weight: egui's `strong()` only brightens the colour. | Drawn in Open Sans Bold (`style::bold_family`). |
| 5 | Http Log | Monospace text straight on the panel background. | The body font in a dark field with a 1 px border, as the read-only `QPlainTextEdit` looks. |
| 6 | Activity | Rows without progress had no top and bottom margin, and channel headers had no bottom padding, so the list was tighter than the original's. | 2 px row margins and the header's `padding: 4px 0 2px 0`. |
| 7 | Clock, Duration | The digits were the port's own thin seven-segment strokes, with `:` as a narrow cell. | `lcd::qt_number` draws `QLCDNumber`'s Flat segments: the same polygons, segment length and centring, with `:` taking a whole digit. The clock card uses `createClockCard`'s geometry (LCDs at x 3, 45 and 87, bold 14 px colons 2 px wide). Item 429 went further (segments half a pixel off, the Duration panel's theme colours and layout, the Clock at every width): [clocks.md](clocks.md). |
| 8 | OSC time | Timecode and in/out points on a monospace row, with a full-width rounded bar under them. | The form's layout: an 89x24 bar at (64, 3) with a lime border and a green chunk, the time centred over it at 13 px, and the in and out points at 11 px either side. |
| 9 | OSC time | Without a database the window showed in and out points: `DisableInAndOutPoints` was missing from the shell's schema defaults (`true` in `Schema.sql`). | Added to `Config::schema_defaults`. |
| 10 | Server Status | The lock grid packed the channel columns next to the server names. In the original the names take a column as wide as the widest and every channel column stretches to an equal share of the rest, with "ChN" and the buttons centred in it. | Laid out as the `QGridLayout` does (top margin 4, spacing 2, minimum 30 px a column). |
| 11 | Server Status (Flat) | Lock and stopwatch buttons were 28 x 20 and 28 x 16, as the code fixes them. Flat's `QPushButton` rule (`min-width: 55px`, `min-height` = `max-height` = `14px`, 10/10/3/4 padding, 1 px border) wins over a fixed size in Qt, so in the original both are 77 x 23. | `LockSizes::for_rule` reads the theme's rule (`hosted.rs`); Curve and Light keep 28 x 20 / 28 x 16. |
| 12 | Server Status (Curve, Light) | A timed lock's countdown wrapped onto two lines in the 28 px button. Qt centres the text in the content box (inside the padding) and clips it: the original shows ":0". | Centred and clipped in the content box, no wrapping. |
| 13 | Server Status | PVW and STEP had their text at the left, were 24 px high in every theme, and the lock grid's spacing leaked into them, so STEP sat right under PVW. | Text centred, 23 px under Flat's rule (24 otherwise), 4 px apart. |
| 14 | Status bar | The expand button was a bare triangle. The original's auto-raise `QToolButton` still gets a frame from the theme's `QToolButton` rule: a 20 px square, 1 px border, Qt's open chevron. | Framed square in the theme's tool-button colours, chevron arrow. |
| 15 | Status bar | A message longer than the line ended in "…". `QLabel` neither wraps nor elides there: the line is cut at the label's padding, mid-letter. | Clipped, no ellipsis. |
| 16 | Log Viewer | The log was drawn straight on the window. In the original it is a read-only `QPlainTextEdit`: a dark field with a 1 px border, the text 4 px in. | Drawn in the text-field frame (as the HTTP log's). |
| 17 | Server Status (Flat) | With 77 px lock buttons the grid is wider than the panel's usual minimum (four channels: about 360 px) and ran past the panel's edge. The C++ QSplitter never makes the column narrower than the grid's minimum size. | `ServerStatusPanel::min_width` (margins, name column, each channel at its minimum) widens the column (`PanelDock::server_status_min_width`), as two side-by-side clocks do. |

## Accepted

- **Tab bars and the tab body margin.** The original's tab is taller (24 px
  against 21 px), not every panel's tab is drawn in the accent colour, and the
  dock adds a 6 px margin inside every tab, which moves each panel's content
  about 6 px right and down. These are the window's chrome and are
  compared in item 188.
- **"No Activity" above live rows (C++ bug).** The C++ panel only updates
  "No Activity" when a row is removed or the menu changes, so it stays on
  screen above the rows that just started. The Rust panel hides it while
  there are rows. See known issue 51.
- **The C++ Duration counter never counts (C++ bug).** `DurationWidget`
  builds its start time with `QTime::fromString("00:00:00:00")`, which Qt
  reads as invalid (the default format is `HH:mm:ss`), so the LCD stays at
  zero and the total reads `:00`. The Rust panel counts down. See known
  issue 52.
- **Lock grid squeezed.** When the Server Status panel is given less height
  than its size hint (the original `server-status` fixture, 230 px), Qt shrinks
  the grid's rows and the lock and stopwatch buttons overlap. The Rust panel
  keeps the rows at their size, so STEP falls below the panel's edge. In the window the column
  gives the panel its size hint (`dock::ColumnFit`), where both match (fixed
  in item 380: the button sizes and the grid's columns).
- **About 2 px lower.** Rust panel content sits 1-2 px lower than the
  original's (the dock's tab body margin, item 188's chrome, plus egui row
  heights), most visible at 250 %.
- **Lock, stopwatch, pause and loop glyphs.** The original types 🔒 🔓 ⏱ ⏸ ⟳
  and the system's emoji font draws them (Segoe UI Emoji on Windows, in colour;
  under Linux without an emoji font they are small boxes, as in these
  pictures). The Rust panels paint them as line icons (`icons.rs`, difference
  `panel-status/symbols-drawn-not-typed`). Listed for the custom-widget items
  384-386: colour emoji need a bundled emoji picture set.
- **Log Viewer margins.** The pictures compare the dialog's contents (the
  Rust dialog is its own window, as the `QDialog` is); the dialog's layout
  margin belongs to the dialogs sweep (item 381).
- **The loop mark** in an Activity row is the `⟳` character in C++ and a drawn
  icon in Rust (the same mark at 10 px).
- **Text rendering.** Qt hints and positions glyphs with FreeType; egui does
  not. Text lands within a pixel or two of the C++ position, and LCD segment
  edges are anti-aliased where Qt's are not.
