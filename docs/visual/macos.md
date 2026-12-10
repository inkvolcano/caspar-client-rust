# Visual parity: macOS, side by side

Work item 389, the macOS counterpart of the Windows run (item 373). The
newest C++ dmg from `inkvolcano/casparcg-builds` (below build 322) and this
commit's Rust dmg are each installed as a venue installs them (the app copied
out of the dmg) on a GitHub macOS runner, started on the same fixture home and
database, and photographed scene by scene, at 1x and at Retina 2x. macOS draws
much of what the operator sees itself: the menu bar at the top of the screen,
the title bar and its three buttons, full screen in its own space, and the
open and save panels. This is where those show.

## How to run it

The workflow `macos-side-by-side` runs on a pull request that touches it or
`tests/visual/macos`, and by hand (Actions > macos-side-by-side > Run
workflow, optionally with a `casparcg-builds` tag of the C++ client). Its
artifact `macos-side-by-side` holds one sheet per scene: C++ left, Rust in
the middle, the difference right (magenta where a pixel differs by more than
24 in any channel); `shots-<client>-<scale>` hold the full-size pictures, the
clients' logs, `display.json` (what the display was set to) and
`scenes.json` (what each scene could not find).

On a Mac with both apps installed:

```sh
python3 tests/visual/macos/driver.py --kind cpp \
  --exe "/Applications/CasparCG Client.app/Contents/MacOS/CasparCG Client" \
  --out /tmp/shots-cpp --scale 2
python3 tests/visual/macos/driver.py --kind rust \
  --exe "/Applications/CasparCG Client.app/Contents/MacOS/casparcg-client" \
  --out /tmp/shots-rust --scale 2
python3 tests/visual/macos/compare.py /tmp/shots-cpp /tmp/shots-rust /tmp/compare "macOS, 2x"
```

The Terminal running it needs Accessibility and Screen Recording (System
Settings > Privacy & Security). It changes the display mode for the session
when the screen is not already at the scale; log out to undo that.

## How it works

- `driver.py` compiles `Driver.swift` (the Accessibility API, CGEvent and
  CoreGraphics display calls) and runs one command of it per step.
- The scale: a mode of the main display drawn at that many pixels per point
  that still holds the window (1500x1000 points); if the display has none, a
  virtual display (CoreGraphics' `CGVirtualDisplay`) at 1600x1050 points and
  that scale, made the main display; if that fails too, the display stays and
  both clients get `QT_SCALE_FACTOR` (Qt's own; the Rust client reads it as Qt
  does, `caspar_ui::app::qt_scale_factor`). The last one draws the clients at
  2x but leaves the native parts (menu bar, title bar, panels) at 1x, so the
  job summary says which was used.
- Per theme (Flat, Curve, Light): `seed.py` points the database at the
  scripted server of `oracle/smoke` and sets the theme, the client starts with
  the smoke rundown, the window goes to the top left at the original form's
  1460x950 points, and each line of `scenes.txt` runs. Menus and entries are
  pressed by name, in the native menu bar (C++) or in the window (Rust, through
  AccessKit), with alternatives for the names Qt changes on macOS (About,
  Preferences). The whole main display is grabbed with `screencapture`.
- After a scene, Escape twice, then the close button of any window left beside
  the main one, then the client is brought to the front again.

## Scenes

The window, the window behind another app (inactive title bar), the pointer
on the close button (the buttons' symbols), the application menu and the
eight menus, every dialog the menus open (Settings, About, What's New, Show
Log, Check for Updates, Find and Replace, Open Rundown, Open from repository,
Save As, Import and Export Preset, Rundown Versions, Export Run Sheet, Export
As-Run Log, Check Before Going Live, Presenter View) and full screen.

## What the runs showed

See the pull request of item 389 for the first runs' sheets. Known before the
first run:

- The native menu bar for the Rust client (item 280) is not on `main` yet
  (PR #343): until it merges the Rust client's menus are in the window, so the
  menu scenes differ by design of that gap, not by drawing.
