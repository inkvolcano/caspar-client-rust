# Large-show stress in the window

Work item 149. `docs/performance.md` compares the two clients on the
workloads of the C++ client's `PERFORMANCE.md`. This page goes past them, to
see what gives first in the window itself:

* ten open rundowns of 2,000 items each, every one with 100 linked clones
  and inner groups (items two deep, which is as deep as the original reads a
  rundown file);
* 50,000 clips in the Library, from eight servers;
* all eight servers connected and sending OSC at full rate: 50 bundles a
  second each, four channels of four playing layers, 56,000 messages a
  second in all.

The show is built by `caspar_perf::stress`, the same way every run.

## How to run it

The Rust window, driven from inside (frame time, input latency, memory per
phase; `--budget` fails the run when a phase is over budget):

```
cargo build --release -p caspar-ui --example stress_show
HOME=$(mktemp -d) xvfb-run -s "-screen 0 1920x1080x24" \
    target/release/examples/stress_show --seconds 12 --out report.md --budget
```

The nightly `Stress` workflow (`.github/workflows/stress.yml`) runs exactly
this and puts the table on the job summary.

Both clients against the same show, measured the same way from outside
(needs the C++ client built, see `venue-acceptance`, plus `xdotool`,
`openbox`, `imagemagick` and GStreamer's base plugins, without which the C++
client crashes at start):

```
python3 tools/perf/stress-compare.py --cpp <build>/Shell/casparcg-client
```

`stress_show --serve <dir>` runs the eight fake servers, writes the database
with them in it and the ten rundown files, for the C++ client. The script
opens the rundowns there with Ctrl+O, waits for each "Building N rundown
items took" line, and then times a Down arrow (XTest) to the first change of
the rundown's pixels on screen (XGetImage), 60 times, 250 ms apart.

## Results

4-core cloud container, Xvfb with Mesa's software GL (llvmpipe) for the Rust
window and Qt's raster engine for the C++ one, Rust stable release profile,
C++ at `073ece65` built Release with g++ 13.

### The two clients, measured from outside

| Client | CPU, OSC only | CPU, arrow keys | Memory | Arrow key to pixels (median / p95 / max) | Keys over 1 s | Tabs | Opening one 2,000-item rundown |
|---|---:|---:|---:|---:|---:|---:|---:|
| C++ | 103 % | 107 % | 11,681 MB | 216 / 359 / 422 ms | 14 of 60 | 9 (its limit, beside the empty tab) | 17 s for the first, 41 s median over nine |
| Rust | 263 % | 243 % | 273 MB | 97 / 124 / 132 ms | 0 of 60 | 10 | 40 ms for all ten (from the same rows, not from the file: the window does not open files yet) |

* **Memory** is the largest difference: the original builds a widget per
  row, about 1.27 GB per 2,000-item rundown, so nine tabs take 11.7 GB. The
  Rust window holds all ten, the Library and the OSC state in 273 MB.
* **The C++ client is saturated**: one core flat out on the OSC stream alone
  (its UI thread), so an arrow key waits a fifth of a second and one in four
  waits more than a second.
* **The Rust CPU figure is mostly software rendering.** The window repaints
  continuously on `main` today (about 65 frames a second even with OSC off;
  the "Cut idle CPU and frame time" work, item 119, removes that), and each
  frame is rasterised on the CPU by llvmpipe at 1460x950. On a machine with a
  GPU that work leaves the CPU. The same is why the outside key-to-pixels
  time (97 ms, which includes Mesa drawing the frame and the X server taking
  it) is four times the window's own latency below.

### The Rust window from inside, before and after this work

Per phase, 8 s each; window ui time per frame is `CasparApp::ui` (layout and
all panels), input latency is from an input arriving to the end of the frame
that handled it.

| Phase | Window ui ms, before (med / p95) | After (med / p95) | Input latency ms, before (med / p95) | After (med / p95) |
|---|---:|---:|---:|---:|
| OSC only | 12.3 / 15.9 | 2.2 / 3.8 | - | - |
| Down arrow every 120 ms | 12.2 / 15.0 (keys did nothing, see below) | 3.2 / 18.8 | 26.6 / 36.2 | 25.4 / 37.1 |
| Library filter (Enter) every 400 ms | 12.0 / 45.3 | 2.4 / 7.2 | 84.4 / 101.7 | 74.7 / 101.3 |
| Another 2,000-item rundown shown every 400 ms | 12.5 / 22.9 | 2.5 / 4.5 | 34.8 / 50.1 | 13.1 / 26.5 |
| Groups collapsed and expanded every 200 ms | 12.2 / 15.4 | 2.2 / 3.6 | 28.4 / 40.6 | 11.9 / 17.5 |

All 50,000 clips are listed under a second after the window opens; memory
stays at 255-280 MB throughout.

## What the stress found, and this PR fixed

* **The rundown drew every row on every frame.** All 2,000 rows were laid
  out, their text shaped and painted (then clipped) each frame: 70 % of the
  window's time. Rows off screen now only take their height
  (`caspar-panel-rundown` `tree_ui`): 12 ms to 2 ms a frame.
* **The arrow keys did nothing in the rundown** with a real keyboard. A click
  gave the tree the focus, but nothing registered the tree as a focus widget,
  so egui dropped the focus at the end of the frame; and once kept, egui's own
  arrow-key navigation moved it to the next widget on the first Down. The
  tree is now a focusable widget with a focus-lock filter for the arrows, as
  the Library's lists are. Found by the outside probe; the in-window driver
  now checks that the current row really moves.
* **The current row was not followed.** Moving it past the bottom of the
  window (arrow keys, Next, a search hit) left it off screen; the panel now
  scrolls to it at once when it changes, as `QTreeWidget` does
  (`QAbstractItemView::scrollTo` on `currentChanged`).
* **The timing bar was quadratic.** `timing::compute` runs every frame and
  walked the whole tree once per item before the current one: with the
  current row far down a 2,000-row rundown, milliseconds a frame. It now
  walks it once.
* **The shell copied the whole rundown into `caspar-ops` every frame** for
  the Find, Readiness and Versions dialogs, open or not. Only when one is
  open now (item 119 found and fixed the same; whichever merges second keeps
  one copy).

## Not fixed here (follow-ups)

* **Selecting a group reads the whole Library from the database.** The
  Inspector's `GroupSection::fill_folders` asks the host for the library's
  names (`watch_library_names` -> `Database::get_library_by_device_id`) on
  every selection; with 50,000 clips that is most of the ~15 ms extra a
  frame that handles an arrow key costs. Cache it until the Library changes
  (`caspar-panel-inspector` / `caspar-ui::host::inspector`).
* **CJK labels draw as boxes** in the rundown (`テロップ` in the stress
  show): the bundled fonts have no CJK glyphs, Qt falls back to the system's.
* **The window repaints continuously** (item 119).
* **Rundown tabs** are not in the window yet, so the nine other rundowns are
  held in memory and swapped in to time a tab switch.
* **Thumbnails** are not part of the show: the fake servers list none. A
  real server with 50,000 clips would have the client fetch each one.
