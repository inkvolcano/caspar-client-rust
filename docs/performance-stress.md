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

| Client | CPU, OSC only | CPU, arrow keys | Memory | Arrow key to pixels (median / p95 / max) | Keys over 1 s | Tabs | Opening a 2,000-item rundown |
|---|---:|---:|---:|---:|---:|---:|---:|
| C++ | 103 % | 107 % | 11,681 MB | 216 / 359 / 422 ms | 14 of 60 | 9 files beside the empty tab (its limit is ten tabs) | 17 s for the first, 41 s median over nine |
| Rust | 125 % | 151 % | 325 MB | 83 / 119 / 133 ms | 1 of 60 | 10 files (the empty tab closed first, same limit) | 3.0 s for all ten, one a frame through File > Open |

* **Memory** is the largest difference: the original builds a widget per
  row, about 1.27 GB per 2,000-item rundown, so nine tabs take 11.7 GB. The
  Rust window holds all ten, the Library and the OSC state in about 320 MB.
* **The C++ client is saturated**: one core flat out on the OSC stream alone
  (its UI thread), so an arrow key waits a fifth of a second and one in four
  waits more than a second.
* **Most of the Rust CPU figure is software rendering**: each frame is
  rasterised on the CPU by llvmpipe at 1460x950 (on a machine with a GPU
  that work leaves the CPU), and the OSC listeners decode 56,000 messages a
  second on their own threads. The same rendering is most of the outside
  key-to-pixels time (it includes Mesa drawing the frame and the X server
  taking it); the window's own latency is below.

### The Rust window from inside

Per phase, 8 s each, all ten tabs open from their files; window ui time per
frame is `CasparApp::ui` (layout and all panels), input latency is from an
input arriving to the end of the frame that handled it. "Before" is the
window as it was on `main` when this work started; "after" is this branch.

| Phase | Window ui ms, before (med / p95) | After (med / p95) | Input latency ms, before (med / p95) | After (med / p95) | Budget (ui p95 / latency p95) |
|---|---:|---:|---:|---:|---:|
| OSC only | 245 / 314 | 4.0 / 13.5 | - | - | 16.7 / - |
| Down arrow every 120 ms | 334 / 403 (the row moved 21 times for 64 keys) | 3.7 / 16.3 | 532 / 728 | 16.2 / 35.6 | 33.3 / 50 |
| Library filter (Enter) every 400 ms | 429 / 518 | 4.1 / 78.9 | 661 / 895 | 80 / 93 | 250 / 250 |
| Next rundown tab every 400 ms | 283 / 341 | 2.9 / 16.2 | 453 / 551 | 14.5 / 26.7 | 33.3 / 50 |
| Groups collapsed and expanded every 200 ms | 283 / 335 | 3.4 / 17.5 | 452 / 618 | 23.8 / 35.8 | 33.3 / 50 |

All 50,000 clips are listed, and the ten rundowns open, about three seconds
after the window opens; memory stays at 320-345 MB throughout.

## What the stress found, and this PR fixed

* **Every row of every tab was rebuilt for the panel on every frame.**
  (`main` has since made a frame at rest skip the rebuild when nothing
  changed, by a fingerprint of each tab; this goes further, because any
  change, a selection included, still rebuilt every tab: 250 ms a key.) The
  rundown view model (`caspar-ui` `CoreRundownVm`) turned all 20,000 rows
  into view rows each frame, because the window's per-frame pump settled the
  workspace unconditionally: 250 ms a frame with ten tabs. The view model now
  keeps each tab's rows until something touches that tab (its rundown
  borrowed mutably, a panel action on it, an effect it raised, a cross-tab
  gateway, the rundown menu, a fingerprint that moved in row count or undo
  history); a selection changes no row and rebuilds none. Tabs with
  gateway rows are rebuilt once a second for the clock in their exit
  buttons. The cross-tab linked-clone pass (a walk of every row) runs after
  an edit, not after a selection or a fold, and rebuilds the tabs only when
  it found a changed row.
* **Bus events rebuilt every row of every tab.** Each event on the bus
  settled the whole workspace, though most (the Library's filter alone
  fires six a keypress: filter, media, template, data, preset changed)
  never reach a rundown. `Workspace::handles` now says which events the
  rundowns act on, and the rest pass by: Library filter p95 313 to 77 ms.
* **Every frame looked up the server name of every row** for the rows'
  connection icons; the names are now kept until some tab's rows change.
* **The on-air engine ran on every tab every frame** while OSC was coming
  in for its movie rows, and each run marked the tab changed. It now goes
  through `CoreRundownVm::play_on`, which rebuilds a tab only when the run
  played something and a row's active, used or expanded flag differs from
  when its rows were built.
* **Twice a second, each tab's movie OSC subscriptions walked every row**
  and resolved the server address once per movie row (a DNS lookup on the
  UI thread when the server is a name). They now reuse the movie rows until
  the tab's rows change, and resolve each server and build each address set
  once per resync.
* **The remote-trigger subscriptions walked every row of every tab every
  frame.** They are now made again only when some tab's rows changed
  (`CoreRundownVm::rows_generation`).
* **The rundown drew every row on every frame.** All 2,000 rows were laid
  out, their text shaped and painted (then clipped) each frame. Rows off
  screen now only take their height (`caspar-panel-rundown` `tree_ui`).
* **The arrow keys did nothing in the rundown** with a real keyboard: the
  tree registered its focus id with two widgets. Found by the outside probe
  and fixed here, then fixed the same way on `main` (one widget, before the
  rows); the in-window driver also checks that the current row really
  moves.
* **The current row was not followed.** Moving it past the bottom of the
  window (arrow keys, Next, a search hit) left it off screen; the panel now
  scrolls to it at once when it changes, as `QTreeWidget` does
  (`QAbstractItemView::scrollTo` on `currentChanged`).
* **The timing bar was quadratic.** `timing::compute` runs every frame and
  walked the whole tree once per item before the current one. It now walks
  it once.
* **The shell copied the whole rundown into `caspar-ops` every frame** for
  the Find, Readiness and Versions dialogs, open or not. Only when one is
  open now (item 119 found and fixed the same).
* **Every movie OSC message copied its row for the on-air engine.** Editing
  rows on air (item 324) brings the engine's copy of a row up to date
  before each message; at full OSC rate that put the OSC phase back at
  37 ms p95. `Playout::movie_osc_all` now copies a row once per pass, and
  not again until the tab's rows change (`CoreRundownVm::tab_rows_settled`
  and `tab_rows_generation`): 18 ms p95. After the latest `main` the OSC
  phase sits just over its 16.7 ms budget (18-19 ms) and collapsing groups
  just over its 50 ms latency budget (52-57 ms): each collapse builds its
  tab again, which also starts the on-air row caches afresh.

## Not fixed here (follow-ups)

* **Filtering the Library** takes 77 ms at p95 with 50,000 clips (inside
  its 250 ms budget), mostly rebuilding the Library tree.
* **Selecting a group reads the whole Library from the database.** The
  Inspector's `GroupSection::fill_folders` asks the host for the library's
  names (`watch_library_names` -> `Database::get_library_by_device_id`) on
  every selection; with 50,000 clips that is most of the extra a frame that
  handles an arrow key costs. Cache it until the Library changes
  (`caspar-panel-inspector` / `caspar-ui::host::inspector`).
* **A tab opened by an `OpenRundownEvent` with a path** (Open Recent from
  the rundown's own menu, `FileRequest::Open` in `CasparApp::rundown_tabs`)
  is read into the tab without the path being made the tab's own, so it
  stays "New Rundown". File > Open and the main Open Recent go through the
  file host and are named.
* **CJK labels draw as boxes** in the rundown (`テロップ` in the stress
  show): the bundled fonts have no CJK glyphs, Qt falls back to the system's.
* **Thumbnails** are not part of the show: the fake servers list none. A
  real server with 50,000 clips would have the client fetch each one.
