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

On a Mac, with each client's app copied out of its dmg into a folder of its
own (both bundles are called "CasparCG Client.app", and both executables
`casparcg-client`):

```sh
python3 -m venv /tmp/sbs && /tmp/sbs/bin/pip install pillow
/tmp/sbs/bin/python tests/visual/macos/driver.py --kind cpp \
  --exe ~/sbs/cpp/"CasparCG Client.app"/Contents/MacOS/casparcg-client \
  --out /tmp/shots-cpp --scale 2
/tmp/sbs/bin/python tests/visual/macos/driver.py --kind rust \
  --exe ~/sbs/rust/"CasparCG Client.app"/Contents/MacOS/casparcg-client \
  --out /tmp/shots-rust --scale 2
/tmp/sbs/bin/python tests/visual/macos/compare.py /tmp/shots-cpp /tmp/shots-rust /tmp/compare "macOS, 2x"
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
  pressed by name in the native menu bar (both clients), with alternatives for the names Qt changes on macOS (About,
  Preferences). The whole main display is grabbed with `screencapture`.
- After a scene, Escape twice, then the close button of any window left beside
  the main one, then the client is brought to the front again.
- A run fails rather than compare nothing: without Accessibility it stops at
  once; when the first picture's window area is still the bare desktop (no
  Screen Recording) it stops; when a client exits during a scene it stops
  after writing what it has. Each scene records how much it changed the screen
  from the plain window (about 0 when the menu or dialog did not open) and
  notes an entry that was not found or was disabled; the summary shows both,
  and each side's display mode, and says so when the two sides ran at
  different modes or scales.
- The C++ dmg is checked against its release's SHA256SUMS.txt before it runs,
  as the C++ updater does.

## Scenes

The window, the window behind another app (inactive title bar), the pointer
on the close button (the buttons' symbols), the application menu and the
eight menus, every dialog the menus open (Settings, About, What's New, Show
Log, Check for Updates, Find and Replace, Open Rundown, Open from repository,
Save As, Import Preset, Rundown Versions, Export Run Sheet, Export
As-Run Log, Check Before Going Live, Presenter View) and full screen.
Export Preset is not among them: both clients keep it disabled until a
preset is the current item on the Library's Preset page, and the fixture has
none.

## What the runs showed

See the pull request of item 389 for the runs' sheets.
