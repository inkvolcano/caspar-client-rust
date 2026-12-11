# Visual sweep: any scene, both clients, every theme, 100 % and 250 %

Work item 372. One command starts the C++ client and the Rust client on the
same data, plays a scene script in each (keys, clicks, menus, dialogs),
photographs the result, and does that in Flat, Curve and Light at 100 % and
250 %. It writes C++ | Rust | difference pictures and a summary table. The
sweep items 374-383 add their own scenes and run it for their area; the
older per-area harnesses (window-chrome, rundown, status, ops, ...) keep
working, and their scenes can move here when an item touches them.

## How to run it

```sh
git clone --recurse-submodules https://github.com/inkvolcano/casparcg-client ../casparcg-client
tests/visual/sweep/run.sh ../casparcg-client --jobs 3                 # every scene
tests/visual/sweep/run.sh ../casparcg-client --jobs 3 'dialog-*'      # some scenes
tests/visual/sweep/run.sh ../casparcg-client --themes Flat --scales 2.5 window
tests/visual/sweep/run.sh ../casparcg-client --only rust 'menu-*'     # after a Rust fix
```

`run.sh` builds the C++ client with its own CMake into `oracle/smoke/build`
(the packages are listed in `oracle/smoke/build.sh`; the first build takes
about 25 minutes on 4 cores and is reused afterwards) and the Rust client
with cargo, then runs `tests/visual/sweep/sweep.py`, which can also be run on
its own (`sweep.py --help`). It needs Xvfb, xdotool, ImageMagick (`import`),
Pillow and, for a fixed clock, libfaketime.

Out (default `target/visual/sweep/`):

- `cpp/<theme>@<scale>/<shot>.png` and `rust/...`: the pictures, each with a
  `.json` beside it (the rectangle taken, the window's) and a `.log` of the
  client per scene;
- `compare/<theme>@<scale>/<shot>.png`: C++ left, Rust middle, difference
  right (magenta where a pixel differs by more than 24 in any channel; grey
  padding where one picture is larger);
- `summary.md` / `summary.json`: one row per picture.

`--only rust` keeps the C++ pictures already in the folder and compares them
with fresh Rust ones, so a fix can be checked without starting the C++ client
again. `--compare-only` (or `compare.py OUT`) redoes only the comparison.
`--jobs N` runs N client/theme/scale runs at once, each on its own Xvfb; 3
fits a 4-core machine. Every scene is one start of each client per theme and
scale (about 15 s), so 17 scenes take about 20 minutes with 3 jobs.

## What both clients get

- A fresh home and database per client, theme and scale, written by the
  client's own first start; then one server, "Server", on the scripted
  server of `oracle/smoke/fake_server.py` (one channel, two clips, one
  template), What's New hidden, fresh OSC ports, the scene's `Configuration`
  rows and the theme row (`Theme` = `Flat`, `Curve` or `Light`, what Settings
  > General > Theme writes; Flat is the C++ default).
- The smoke rundown (`crates/caspar-e2e/tests/fixtures/smoke.xml`) open, unless
  the scene says otherwise.
- The clock at 2026-12-10 20:00:00 UTC through libfaketime (both clocks then
  read the same), `LANG=C.UTF-8`, `TZ=UTC`.
- The window at 0,0 and 1460x950 logical pixels (the C++ form), times the
  scale; the pointer parked on the empty part of the rundown (egui keeps the
  hover of a pointer that left the window).

### Scale

250 % is each toolkit's own device-pixel-ratio path, the one Windows display
scaling drives: `QT_SCALE_FACTOR=2.5` for Qt (with
`QT_AUTO_SCREEN_SCALE_FACTOR=0`) and `WINIT_X11_SCALE_FACTOR=2.5` for the
Rust window, whose egui `pixels_per_point` follows winit's scale factor. The
Xvfb screen is 3800x2500 so the 3650x2375 window fits. Scene coordinates are
logical pixels and are multiplied by the scale. Windows' own scaling and
ClearType are item 373's harness.

The `sharpness` column catches blur at 250 %: for each client it divides the
picture's edge energy at 250 % by the same picture's at 100 %, then Rust's
ratio by C++'s. Panel content differences cancel out; a value well under 1
(flagged under 0.85) means Rust got less sharp than Qt did, typically a
bitmap drawn at 1x and scaled up where Qt uses a @2x asset or a vector.

### Dialogs

`shot dialog` takes the dialog alone. The C++ dialog is a window of its own:
the largest other visible window of the client's process. The Rust dialog is
an egui window or modal inside the main window; the Rust client writes the
rectangles of its visible egui areas to the file named by
`CASPAR_VISUAL_AREAS` (`crates/caspar-ui/src/visual_areas.rs`, a test-only
hook like the smoke test's quit file), and the harness takes the largest one.
The summary gives both sizes when they differ, and *moved* says where the Rust
dialog sits against the C++ one, relative to each main window, in logical
pixels. Under Xvfb there is no window manager, so the C++ picture has no
title bar while an egui window draws its own; item 381 decides how to compare
titles (item 373's Windows harness has the real title bars).

## Scenes

Scene scripts are `tests/visual/sweep/scenes/<name>.scene`, one file per
scene, named by area (`menu-…`, `dialog-…`, `rundown-…`), so each sweep item
adds files without touching another item's. The grammar is in
[scenes/README.md](../../tests/visual/sweep/scenes/README.md): settings lines
(`rows`, `rundown`, `size`, `themes`, `scales`, `settle`), then steps (`key`,
`type`, `click`, `rclick`, `dclick`, `move`, `drag`, `focus`, `wait`, `shot`).
Points are `x,y` or a name from `tests/visual/sweep/targets.json`, which
holds each client's own coordinates for the same thing (the two layouts are
not pixel-identical yet: the Rust rundown rows start 34 px lower, for one).

The first scenes:

| Scene | Shows |
|---|---|
| `window` | the main window as it opens |
| `menu-File` … `menu-Help` | each menu bar menu open |
| `dialog-settings` | Settings (Ctrl+,), General |
| `dialog-find-replace` | Find and Replace (Ctrl+Shift+F) |
| `dialog-about` | Help > About |
| `rundown-search` | the rundown search bar with a search typed |
| `rundown-context-menu` | the first row's context menu |
| `rundown-onair` | a row played (F2) and the next loaded (F3) |
| `simple-mode` | Simple Mode at start |

## First run

The C++ client at casparcg-client `073ece65`, every scene above, 3 themes x 2
scales: see the table below (the share of differing pixels is mostly the
panel content the sweep items own). Pictures of a few scenes are in
`docs/visual/sweep/`.

| Shot | Flat 100 % | Flat 250 % | Curve 100 % | Curve 250 % | Light 100 % | Light 250 % | Flags at 100 % / 250 % |
|---|---|---|---|---|---|---|---|
| dialog-about | 51.5 | 50.3 | 50.6 | 49.6 | 51.4 | 50.3 | moved +110,+26; moved +110,+27; size C++ 541x278, Rust 340x305 |
| dialog-find-replace | 7.6 | 6.1 | 3.8 | 3.0 | 7.6 | 6.2 | moved -59,+73 |
| dialog-settings | 6.5 | 5.9 | 4.7 | 4.4 | 6.9 | 6.4 | moved +51,+145; size C++ 1000x740, Rust 1000x739 |
| menu-Edit | 7.6 | 7.1 | 10.6 | 10.2 | 15.5 | 14.8 |  |
| menu-File | 5.8 | 5.3 | 8.7 | 8.4 | 13.5 | 12.9 |  |
| menu-Help | 7.8 | 7.3 | 10.3 | 9.9 | 15.3 | 14.6 |  |
| menu-Library | 8.2 | 7.8 | 11.2 | 10.9 | 16.2 | 15.4 |  |
| menu-Other | 8.0 | 7.5 | 11.0 | 10.6 | 16.0 | 15.3 |  |
| menu-Playout | 6.7 | 6.2 | 9.4 | 8.9 | 14.2 | 13.5 |  |
| menu-Rundown | 6.3 | 5.7 | 8.9 | 8.4 | 13.8 | 13.0 |  |
| menu-View | 7.5 | 7.1 | 10.5 | 10.1 | 15.5 | 14.9 |  |
| rundown-context-menu | 8.8 | 8.3 | 11.3 | 10.8 | 16.8 | 16.0 |  |
| rundown-onair | 12.9 | 12.3 | 11.8 | 11.4 | 16.5 | 15.8 |  |
| rundown-search | 12.4 | 7.8 | 11.3 | 8.1 | 16.1 | 14.5 |  |
| simple-mode | 1.8 | 1.6 | 0.8 | 0.8 | 15.3 | 15.5 | blurry? sharpness 0.76; blurry? sharpness 0.79 |
| window | 8.5 | 8.0 | 11.3 | 11.0 | 16.2 | 15.6 |  |

Differ is the share of pixels that differ (%). What the first run shows, for
the sweep items to take up:

- `window`, menus, `rundown-*`: 6-16 % per picture, nearly all panel content
  and layout (the Rust rundown starts 34 px lower, the Library and Audio
  Levels columns differ, extra dock tab rows): items 375-380 and 382.
  Light differs most everywhere: the C++ CMake build leaves out the Light
  style sheet (known issue 54), so that C++ client draws Light as plain
  Fusion; compare Light against a C++ build with the sheet (item 373's
  Windows release build has it).
- `dialog-about`: the Rust About box is 340x305 against Qt's 541x278, has no
  picture and lays out differently: item 381.
- `dialog-settings`, `dialog-find-replace`: same size give or take a row,
  but placed elsewhere over the main window (51,145 and -59,73 logical pixels
  off) and with an egui title row Qt does not draw here: item 381.
- `simple-mode`: the C++ client draws a smaller 4x3 grid ghosted over the
  real one at both scales (a stale paint from before the window was resized)
  under Xvfb; check on Windows (item 373) before matching it. The blur flag
  on this scene comes from that ghost.
- No scene showed a real 250 % blur: every other sharpness ratio is 0.88 or
  more.

![Main window, Flat, 100 %](sweep/Flat_1-window.png)
![Main window, Flat, 250 %](sweep/Flat_2.5-window.png)
![About, Flat, 100 %](sweep/Flat_1-dialog-about.png)
![Settings, Curve, 250 %](sweep/Curve_2.5-dialog-settings.png)
![File menu, Light, 100 %](sweep/Light_1-menu-File.png)
![Simple Mode, Flat, 250 %](sweep/Flat_2.5-simple-mode.png)

