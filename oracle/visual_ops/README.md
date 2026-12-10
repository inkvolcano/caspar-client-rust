# Visual capture of the show-operation panels (item 187)

`build.sh <client clone>` builds the real C++ client with a capture hook:
`patch_client.py` adds `VisualCapture.cpp` to the shell target and two calls to
`Main.cpp` that do nothing unless `CASPAR_VISUAL_TARGET` is set. With it set,
the client runs the fixture's SQL on its database right after
`DatabaseManager::initialize()` (so the stylesheet, panels and servers read it
as they start), opens the rundown given with `-r`, and 2.5 s after the window
shows grabs one panel or dialog with `QWidget::grab()`:

| Target | What is grabbed |
|---|---|
| `shotbox`, `sheets` | the panel, taken out of the window at the panel width, its own fixed height |
| `trigger-banks` | the banks tab widget, as the layout places it |
| `simple-mode` | the grid after `refresh()` |
| `find-replace` | the dialog after typing `CASPAR_VISUAL_FIND` and pressing Find All |
| `readiness`, `rundown-versions` | the dialog as it opens on the active rundown |
| `as-run` | File > Export As-Run Log: the message box (no logs) or the day picker |
| `window` | the whole main window (to look at a panel in place) |

The grab is the widget's client area: the C++ dialogs' title bars belong to
the window manager and are not in it.

`tests/visual/ops/run.sh <build dir> [panel...]` runs this and the Rust harness
(`tests/visual/ops`, which draws the same panel through the shell's
own hosting code in one dock tab, or the dialog over a magenta backdrop that
is trimmed off) under Xvfb, and writes `docs/visual/<panel>/{cpp,rust,side,diff}.png`.
Each panel's findings are in `docs/visual/<panel>.md`.

Item 391 runs the same in every theme and scale and in more states:
`THEMES="Flat Curve Light" SCALES="1 2.5" tests/visual/ops/run.sh <build dir>`
writes `target/visual/ops/<Theme>@<scale>/<fixture>/` and `summary.md`; a
fixture `<panel>@<state>` is another state of a panel (`shotbox@playing`
presses Play on the rows in its `play` file, `CASPAR_VISUAL_PLAY`). The
findings are in `docs/visual/ops-themes.md`. `patch_client.py` also adds the
Light style sheets to the scratch checkout's CMake resources (left out there,
C++ known issue 51), so Light is compared with the Light the client ships.

Notes:
- Leave `Theme` and `FontSize` alone in a fixture: the C++ client reads the
  stylesheet from them before the window exists, and without a `Theme` row it
  draws unstyled.
- Without gstreamer1.0-plugins-base/good the C++ preview panel can crash on
  start (see oracle/smoke).
