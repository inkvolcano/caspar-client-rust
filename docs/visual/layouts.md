# Visual parity: main window and dock layouts

Work item 376. The C++ client (casparcg-client `main`, the whole application
built with CMake against Qt 6.4) and the Rust client were started on the same
database and data under Xvfb, one start per layout, and photographed: every
column configuration (1 to 5 columns, spans left and right), anchors, size
modes, collapsed panels, empty columns shown and hidden, all sixteen panels in
one column, a panel listed in two columns, the window maximised (1920x1080)
and at a minimum size, the Status Bar expanded, and the rundown split side by
side and one above the other. Each layout is taken in Flat, Curve and Light;
five of them also at 250 %. 75 scenes in all.

The pictures below are C++ on the left, Rust in the middle and the difference
on the right (magenta where a pixel differs by more than 24 in any channel).

## How to run it

```sh
git clone --recurse-submodules https://github.com/inkvolcano/casparcg-client ../casparcg-client
tests/visual/layouts/run.sh ../casparcg-client [out-dir] [scene ...]
```

`run.sh` reuses the window-chrome harness: `capture.py` and `compare.py` of
`tests/visual/window-chrome` and the C++ build under `oracle/smoke/build`. The
scene list is `tests/visual/layouts/scenes.txt`, written by `gen_scenes.py`
(edit the generator, not the list). A scene line may now also say `size=WxH`
(window size), `scale=F` (QT_SCALE_FACTOR / WINIT_X11_SCALE_FACTOR; the screen
is 3840x2400 so 250 % fits), `keys=` (real XTEST key presses, e.g.
`ctrl+backslash` for Split Horizontal) and `click=X,Y`. `RUST_ONLY=1` keeps
the C++ pictures of an earlier run.

Two harness fixes came with this item, and they also apply to window-chrome:

- Every scene now starts from the database as the first start left it. Before,
  the rows a scene set stayed for the next ones, so later scenes (for example
  window-chrome's `Flat-preset-reordered` after `Flat-preset-four-columns`)
  showed a mix of layouts.
- Keys go through XTEST to the focused window. `xdotool key --window` sends
  synthetic events, which both Qt and winit ignore.

### Panel geometry

`geometry.py` compares where each panel sits, panel by panel: the C++ boxes
come from `tools/layout-probe` preloaded into the C++ client (no change to
it), the Rust boxes from the lines the window writes to the file named by
`CASPAR_LAYOUT_PROBE` (`PROBE leaf <id> at x,y WxH`, from the Qt-style panel
layout of PR #373). The result is `compare/geometry.md`: every panel's C++ and
Rust box and how far each edge is off. The first full run (main + PR #281 and
#342, egui_dock) matched 43 of 684 panel boxes within 3 px. What it found was
handed to the panel layout rewrite (PR #373), which owns `dock.rs`.

## What was compared, and where it stands

| Layout | Scene | Result |
|---|---|---|
| Default (panel1, rundown, panel2) | `default` | Column widths, title rows and side-column heights differ: PR #373 (Qt panel layout), #281 (widths), #342 (title tabs). |
| One column | `one-column` | Rundown only: matches apart from the rundown tab row (item 377). |
| Two columns, left/right | `two-columns`, `two-columns-right` | As default. |
| Four and five columns | `four-columns`, `five-columns` | C++ leaves the space under Live/NDI/Performance empty and makes a Sheets/Shotbox column 500 px wide; the dock stretched the last panel. PR #373. |
| Span right / left | `span-right`, `span-left` | Compound columns: PR #373. |
| Anchors down | `anchors-down` | C++ pushes the anchored panels to the bottom with empty space above; PR #373. |
| Size modes | `size-modes` | Fixed panels stay at their size hint in C++; PR #373. |
| Collapsed | `collapsed` | C++ shows only the 25 px header; PR #373 (`layout.rs` already computes it). |
| Empty columns shown / hidden | `empty-panels`, `empty-panels-hidden` | Same columns in both. |
| All panels in one column | `all-panels-one-column` | C++ widens the column to its widest panel minimum (500 px) and overflows; PR #373. |
| A panel listed twice | `listed-twice`, `listed-twice-column-emptied` | **Fixed here**: shown only where it is listed last, a column left with no panel stays as an empty 200 px column. |
| Maximised | `maximised` | C++ gives all extra width to the rundown; PR #373. |
| Minimum size | `minimum` | Both shrink to 400x300 under Xvfb (no window manager to enforce a minimum); the C++ minimum size is item 383's. |
| Status Bar expanded | `status-bar-expanded` | The click lands on the C++ arrow; the Rust arrow is elsewhere until the Library column is 200 px (PR #281/#373). |
| Split side by side / one above the other | `split-horizontal`, `split-vertical` | **Fixed here**, see below. |

Light: the C++ CMake build has no Light stylesheet (known issue 51), so Light
compares against plain Fusion and its numbers are high for that reason.

## Fixed in this item

- **Split view** (View > Split Horizontal / Split Vertical): the panes now sit
  either side of a 5 px `QSplitter` handle with the original grip
  (`SplitterHorizontal.png`, `SplitterVertical.png`: 64 one-pixel lines,
  centred), open at half each and can be dragged, as in C++. Before, the panes
  were egui columns with no handle and could not be resized.
- **Ctrl+Shift+\\** (Split Vertical) did nothing on a real keyboard: egui
  reports the key as `|` with Shift, and only Qt's `possibleKeys` also tries
  the unshifted key. The shortcut map now does the same.
- **Empty rundown frame**: an empty rundown's tree is framed in firebrick
  (`RundownTreeBaseWidget::checkEmptyRundown`), a rundown with repository
  changes waiting in dark orange (`checRepositoryChanges`). The Rust client
  drew neither; this is the red line in the split pictures.
- **A panel named in two columns** is shown only in the last place it is
  named (`rebuildLayout` reparents the one widget each time), found by
  item 383.

![Split side by side](layouts/Flat-split-horizontal.png)
![Split one above the other](layouts/Flat-split-vertical.png)
![A panel listed in two columns](layouts/Flat-listed-twice-column-emptied.png)

## For PR #373 (panel layout)

![Default](layouts/Flat-default.png)
![Four columns](layouts/Flat-four-columns.png)
![Collapsed](layouts/Flat-collapsed.png)
![Size modes](layouts/Flat-size-modes.png)

`layouts/scores.txt` has the share of pixels that differ per Flat scene on
this branch (main without #281, #342 and #373).
