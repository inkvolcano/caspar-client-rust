# Visual parity: Server Status, Activity, Performance, HTTP log, Clock, Duration, OSC time

Work item 184. Each panel is drawn twice from the same data fixture: once by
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

## How it is rendered

```sh
tests/visual/status/run.sh ../casparcg-client
```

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
- **Lock grid.** In the C++ panel the style sheet's button minimum width
  stretches the lock buttons to the column (about 76 px), and the lock and
  stopwatch buttons are squeezed into one row and overlap. The Rust panel draws
  them at the sizes the code sets, stacked, so each server's row is about 12 px
  taller.
- **The loop mark** in an Activity row is the `⟳` character in C++ and a drawn
  icon in Rust (the same mark at 10 px).
- **Text rendering.** Qt hints and positions glyphs with FreeType; egui does
  not. Text lands within a pixel or two of the C++ position, and LCD segment
  edges are anti-aliased where Qt's are not.
