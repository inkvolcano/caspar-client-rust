# Window sizes: minimum to 4K

Work item 409. The C++ client (casparcg-client `main`, Qt 6.4, CMake build)
and the Rust client were started on the same database under Xvfb on four
screens, 1280x720, 1920x1080, 2560x1440 and 3840x2160, at 100 % and 250 %
(`QT_SCALE_FACTOR` / `WINIT_X11_SCALE_FACTOR`), the window filling the
screen. Each screen was also taken at the C++ window's own minimum size for
the layout (its `minimumSize`, read from the running window). Four layouts:
the default one, four columns, all sixteen panels in one column, and mixed
size modes (Library fixed, Inspector resizable, Activity fixed, Preview
expanding). That is 56 scenes per client.

## How to run it

```sh
git clone --recurse-submodules https://github.com/inkvolcano/casparcg-client ../casparcg-client
tests/visual/window-sizes/run.sh ../casparcg-client [out-dir] [scene ...]
```

`run.sh` starts one Xvfb per screen, because the C++ layout scales its side
columns to the screen's available height (`panelColumnScale`), and reuses
`tests/visual/window-chrome/capture.py` and `compare.py`. The minimum-size
scenes are written after the 4K run, from the `PROBE topmin` lines of the C++
logs (`gen_scenes.py min`). `sizes.py` compares, scene by scene, the window
size, every column of the main splitter and every panel box:

- C++: `tools/layout-probe` preloaded into the client. It now also prints the
  window's minimum (`PROBE topmin`), the screen's available size
  (`PROBE screen`), each column's minimum width and splitter name, and each
  panel's minimum width, `minimumSizeHint` width, vertical size policy and
  vertical stretch.
- Rust: the file named by `CASPAR_LAYOUT_PROBE`, which now also has
  `PROBE window WxH` and one `PROBE column <i> at x,y WxH` line per column.

`RUST_ONLY=1` keeps the C++ pictures and logs of an earlier run. The result
is `compare/sizes.md`; the copy in [window-sizes/sizes.md](window-sizes/sizes.md)
is the run after the fixes below.

| | Before | After |
|---|---:|---:|
| Column boxes within 3 px | 11 of 108 | 103 of 120 |
| Panel boxes within 3 px | 2 of 450 | 73 of 500 |

(The first run missed the Rust 4K-at-100 % scenes, hence the smaller totals.)

## What the C++ window does

- **Columns.** `splitterVertical` asks for 200 px per side column and gives
  only the main column a stretch factor, so the side columns stay at 200 (or
  their minimum, if wider) on every screen and the rundown gets every other
  pixel, up to 4K. The handle between columns is 5 px in all three themes:
  each stylesheet (Flat, Curve and Light) sets the 5 px wide
  `SplitterHorizontal.png` as the `QSplitter::handle:horizontal` image and
  `QStyleSheetStyle` takes it as `PM_SplitterWidth`. Spanned columns' own splitters call `setHandleWidth(6)`.
- **Minimum widths** (each panel alone in a column, the column's
  `minimumSizeHint`): Audio Levels, Preview, Library, Duration, Live and
  Inspector 200 (MainWindow.ui; the Library's own 290 is overwritten by
  `setupUi`), Sheets 500, Simple Inspector 184, Trigger Banks 161, Server
  Status 155, Activity, Performance, Http Log and Shotbox 143, Status Bar 24,
  NDI 0, the Clock 267 with two cards side by side and 143 otherwise. The main
  column's minimum is 200 (868 in Simple Mode). The window's minimum width is
  the sum, with the handles and the 4 px margins: 685 for the default layout.
- **Narrower than that** (no window manager, or a screen too small at 250 %):
  `QSplitter::doResize` hands `qGeomCalc` the columns and handles, and below
  every minimum `qGeomCalc` cuts the biggest minimums first, down to the same
  width each. 512 px wide (1280x720 at 250 %) gives 165, 165 and 164.
- **Heights.** The column scale depends on the screen, not the window, so
  panel heights do not change between 1080p, 1440p and 4K. On 1280x720 the
  default layout's right column needs 732 px, and the C++ window's minimum
  height (762) wins over its maximum (the screen): the window is taller than
  the screen. All sixteen panels in one column make it 2,323 to 2,834 px tall.
- **Size policies.** A panel the layout gives no height keeps its widget's
  vertical policy: Inspector `MinimumExpanding` with vertical stretch 1, so a
  resizable Inspector with nothing stored takes all the spare room (434 px on
  1080p, the column's trailing stretch gets none); Library `Expanding`;
  Server Status, Activity and Trigger Banks `Maximum` (never taller than
  their hint); Audio Levels, Preview, Duration, Live and Status Bar `Fixed`.

## Fixed here (`crates/caspar-ui/src/dock.rs`)

- The column handle is 5 px in every theme (`COLUMN_HANDLE`).
- Every panel's minimum width is the measured C++ one (`min_width`): the
  Library column is 200 px wide, not 290; a Shotbox column no longer forces
  500; the Clock column is 267 with two cards, not 271.
- Column widths come from `box_layout` (the `qGeomCalc` port) fed as
  `QSplitter::doResize` feeds it, hidden first handle included, instead of a
  hand-written rule: short of room the rundown goes to its 200 px minimum
  first, then the side columns give up the same each; below every minimum
  the biggest are cut first.
- `box_layout` follows Qt 6.4's `qGeomCalc` in its two other branches too:
  below the minimums it cuts the biggest first (it shared in proportion), and
  with room to spare it shares among expanding items only when no item has a
  stretch (the Qt 5 rule it had settled every non-expanding item first).
- Panels the layout gives no height keep their C++ size policy
  (`v_policy`), and a content-sized Maximum panel (Server Status) is capped
  at the height it reports.

## Kept different on purpose

- **A screen smaller than the layout's minimum**: nick chose to keep the Rust
  window inside the screen (DIFFERENCES `ui/window-fits-screen-below-layout-minimum`).
  The columns are squeezed by Qt's own rule instead of running off the screen.

## Left for other work

- Most of the remaining panel differences are the same few pixels on every
  screen, from the title rows: Audio Levels and Trigger Banks have a Rust title
  tab over their own header (+29 px), the Clock is 4 px taller. Those belong to
  the borders/title-tab work (PRs #342 and #272), not to window size.
- The C++ widgets with a fixed height keep it when their column is squeezed
  below its minimum and overlap the next panel; Rust draws them at the
  squeezed size.
- `tools/layout-probe` cannot see a spanning Inspector in C++ (see
  layouts.md), so span layouts were not part of this sweep.

C++ left, Rust middle, difference right:

![1280x720, default](window-sizes/default-1280x720-100.png)
![4K at 250 %, default](window-sizes/default-3840x2160-250.png)
![1920x1080 at 250 %, four columns below the minimum](window-sizes/four-columns-1920x1080-250.png)
![1920x1080, size modes](window-sizes/size-modes-1920x1080-100.png)
![At the C++ minimum, 685x762](window-sizes/default-min-100.png)
