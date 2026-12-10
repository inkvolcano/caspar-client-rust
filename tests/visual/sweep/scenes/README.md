# Sweep scenes

One file per scene, `<name>.scene`; `sweep.py <name>` (or a glob such as
`dialog-*`) runs it in both clients, in every theme and at 100 % and 250 %.
Name a scene after its area (`dialog-…`, `menu-…`, `rundown-…`,
`inspector-…`, `library-…`, `status-…`), so each sweep item can add its own
files without touching another's.

Each line is one word and its arguments; `#` starts a comment. Settings
lines first, then the steps, which run in order after the client has opened,
its window is placed at 0,0, sized and has settled (8 s, `SETTLE`):

| Line | What it does |
|---|---|
| `rows Name=Value ...` | Configuration rows written before the start (no spaces in values). The theme row is the sweep's. |
| `rundown <path>` / `rundown none` | rundown opened at start, relative to the repository (default the smoke rundown, crates/caspar-e2e/tests/fixtures/smoke.xml) |
| `size <w>x<h>` | window size in logical pixels (default 1460x950, the C++ form) |
| `themes Flat Curve` / `scales 1` | run only in these themes / at these scales |
| `settle <seconds>` | wait this long after the start instead of 8 s |
| `key <key> ...` | xdotool key names, one after the other (`ctrl+comma`, `F2`, `Down`, `alt+f`) |
| `type <text>` | types the text |
| `click <point>` / `rclick` / `dclick` | left, right or double click |
| `move <point>` | moves the pointer (hover) |
| `drag <point> <point> [hold]` | drags; `hold` keeps the button down for the shot |
| `focus` | focuses the main window again |
| `wait <seconds>` | waits |
| `shot <kind> [suffix]` | one picture, `<scene>[-suffix].png`: `window` (the main window's rectangle, with any menu or popup over it), `dialog` (the dialog alone: the C++ dialog's own window, the Rust egui window or modal), `screen`, or `region=x,y,w,h` (logical, from the window's corner). A scene with no shot gets `shot window` at the end. |

A `<point>` is `x,y` in logical pixels from the window's top left corner, or
a name from targets.json, which holds each client's own coordinates for the
same thing (menu titles, menu entries, rows, buttons), because the two
layouts are not pixel-identical yet. Add a name there when a scene needs a
point that differs; measure it on the 100 % pictures.
