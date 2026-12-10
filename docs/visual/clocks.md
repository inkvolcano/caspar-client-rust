# Visual parity: the Clock and Duration displays

Work item 429. The Clock panel (`ClockWidget`) and the Duration counter
(`DurationWidget`, the legacy iNews panel) draw their digits with Qt's
`QLCDNumber`; the port draws them with `caspar_panel_status::lcd`. This page
says how the two are compared, what was fixed and what is left.

## How it is checked

- **The digits, pixel for pixel.** `oracle/lcd/build.sh` draws 90 cases with a
  real `QLCDNumber` (Flat, no frame, as both panels set it up): the clock's
  40x44 digits and 40x36 shadows, the Duration's 430x100 11-digit counter
  and 84x84 shadows, each at 100, 125, 150, 200 and 250 %, then 60 seeded
  random sizes, digit counts and texts using every character Qt draws.
  It keeps each picture's coverage in
  `crates/caspar-panel-status/tests/golden/lcd/`. The test
  `cargo test -p caspar-panel-status --test lcd_oracle` draws the same cases
  with `lcd::qt_number`, fills egui's triangles on the CPU at the case's
  scale, and fails on any pixel lit in one and dark in the other, or a mean
  difference over 8 (of 255) over the lit pixels. Every case passes; the mean
  difference is 0.1 to 6, all of it in the anti-aliased edges. The oracle
  nightly reruns the oracle (`tools/ci/run-oracles.sh` runs every
  `oracle/*/build.sh`).
- **The Clock's layout.** `tests/visual/status/run.sh` grabs the real
  `ClockWidget` for every `tests/visual/status/fixtures/clock*.fixture` (two
  clocks at 200, 300 and 520 px, stacked, one clock without labels) and
  writes every digit and label rectangle to `tests/visual/status/golden/`.
  `cargo test -p caspar-panel-status --test clock_layout` checks that
  `clock::card_layout` puts each one at the same place.
- **The panels in every theme and scale.** `tests/visual/clocks/run.sh
  <casparcg-client>` draws the clock and duration fixtures with the C++
  widgets and the Rust panels in Flat, Curve and Light at 100 % and 250 %
  and writes [clocks-sweep.md](clocks-sweep.md) with the pictures (C++, Rust,
  difference) in [clocks/](clocks/).

## Fixed

| # | What differed | Now |
|---|---|---|
| 1 | Every segment was drawn half a pixel right and down of where `QLCDNumber` draws it (Qt fills the polygon at whole-pixel corners; the port added 0.5), so at 100 % each edge was a grey half pixel and the digits looked soft and thin. Mean coverage difference against Qt: 92 to 205 of 255. | The polygons sit where Qt puts them: 0.1 to 3 at 100 %, crisp edges. |
| 2 | Letters (`A`-`F`, `h`, `H`, `L`, `o`, `P`, `r`, `u`, `U`, `Y`, `'`) were blank. Nothing in the client shows them yet. | Qt's whole `getSegments` table, in both cases where Qt takes either. |
| 3 | The Duration counter was drawn in the Clock's colours (light grey on a dark grey "88" shadow) in every theme. | The theme's style sheet: `#lcdNumber` red `rgba(200, 65, 65)`, the `#lcdNumberShadow*` colour (35, 55 or 220 grey by theme), `#labelZero` 13 px Open Sans in the theme's grey, and the progress bar's `QProgressBar` background, `#progressBarDuration` 1 px border and green-to-lime chunk (`panels::duration_style`). |
| 4 | The Duration shadows were one "88:88:88:88" row at the counter's size. | Four two-digit 84x84 `QLCDNumber`s at x 11, 125, 239 and 353, y 18, as `DurationWidget.ui` places them (their segments line up with the counter's digits; the colons have no shadow). |
| 5 | The Duration row (zero label, bar, total label) was 451 px wide whatever the panel's width, so in a 300 px column the total was cut off; the labels were 10 px monospace. | The row is as wide as the panel up to the frame's 451 px, the labels take their text's width, the bar the rest; under the minimum the three share the room as `qGeomCalc` does (54, 53 and 53 px at 200 px). The block is centred with Qt's spacer rounding (measured at 460 and 640 px). |
| 6 | The Duration panel had a title tab ("iNews") with a menu. `DurationWidget` is a bare widget in its column, with no tab widget. | No title tab (`dock::NO_TITLE_TAB`), so the counter sits where the C++ one does. |
| 7 | The two clocks always kept 130 px each, so in a column under 263 px the second clock was pushed out of the panel. | `ClockWidget::rebuildLayout`'s layout (`clock::card_layout`): the halves share the width, the first takes the odd pixel, and a card narrower than its 130 px frame shows the frame cut to its half, as Qt does. Stacked cards share the height and overlap by 2 px as in C++ (`expandedHeight` counts 14 px for a 17 px label). |
| 8 | A grey 1 px line was drawn between side-by-side clocks. The C++ divider (`QFrame::VLine` with only `color` in its style sheet) is not painted in any theme. | The divider keeps its pixel and draws nothing. |
| 9 | The clocks turned over on the second, but the wait was counted in whole milliseconds. | Counted in nanoseconds (`clock::until_next_second`), so a wake-up a hair early asks again for the rest. The C++ clocks tick from whenever the panel was made (known issue 103). |
| 10 | Side-by-side clocks were inset twice (the dock's page frame and again in the card layout), so each half was 2 px narrower and the cards 1 to 2 px off. | The card layout takes the page as the dock gives it; side-by-side Clock pictures went from 6-17 % to 1-10 % different, the rest text. |
| 11 | Squeezed under its minimum, the Duration row gave the odd pixels to its first item; `qGeomCalc` spreads them over all five (labels, the two 20 px spacers and the bar), so at 201 px the bar, not the total, is a pixel short. | Qt's loop ported (`duration::row_layout`), checked at 200 and 201 px. |

## Accepted

- **The tab bar and text.** The cards and digits sit where the C++ ones
  do (the dock's `qt_page("Clock")` gives the page its 1 px pane and
  margins, and `clock::card_layout` adds nothing on top). What is left in
  the Clock pictures, 1 to 10 % of their pixels, is the tab bar's and the
  zone labels' text anti-aliasing and the Light tab bar's shading (dock
  chrome, items 418 and 188).
- **The Duration counter without drop-frame notation (C++ bug).** The C++
  counter never counts and its total reads `:00` (known issue 52); the port
  counts down, so the `duration` fixture differs by 8 % in every theme. With
  drop-frame notation (`duration-counting`, `-wide`, `-narrow`, `-idle`) the
  two differ in under 2 % of their pixels, all of it text anti-aliasing and
  the last digits, which both counters read from a real timer at the
  moment of the grab.
- **The colons on the clock** are a bold 14 px ":" text label in both; egui
  and Qt anti-alias the dots a little differently (see
  [text.md](text.md)).
