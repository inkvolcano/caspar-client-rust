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
this and puts the table on the job summary. A run over budget is run once
more on the same build and fails only if it is over again: on a busy shared
runner a phase can land a few ms over its p95 budget with no change in the
code.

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
  tab again, which also starts the on-air row caches afresh (Both
  fixed since: see "Round of 2026-12-25".)

## Start, auto-save, recovery and search at this size (items 287-289)

### How to run these

* **Cold start** is a CI performance gate (`caspar-perf-gates`, workload
  `coldstart`, `docs/performance-gates.md`): a home with the eight stress
  servers in its database (each listing 6,250 clips, 50,000 in all) and ten
  Open Recent rundowns. The window writes when it reached each point to
  `CASPAR_PERF_MILESTONES_FILE` (`caspar-ui` `perf::Milestones`).
* **Search, Find All, Replace All and the Library filter**:
  `stress_show --phases search,find,replace` times them as the operator
  meets them (input to the end of the frame), inside the run's budgets;
  `stress_show --probe <file>` lists what each one finds, for comparing.
  The C++ client lists the same with `oracle/stress_probe` (built into the
  client by `patch_client.py`, then run against `stress_show --serve <dir>`
  with `CASPAR_PROBE_DIR=<dir>/probe CASPAR_PROBE_OUT=<file>`), and
  `python3 tools/perf/stress-probe-compare.py cpp.txt rust.txt` checks that
  both found the same rows in the same order.
* **Auto-save** is the `autosave` phase: every tab is edited and the timer
  fires two frames later, so every tab is written while the frames are
  timed.
* **Recovery after a crash**: `stress_show --crash <dir>` opens the ten
  rundowns, edits the first and last row of each, waits for the auto-save
  and kills itself with SIGKILL; `stress_show --recover <dir>` starts on the
  same home, recovers and compares every tab with what it saved before the
  crash. The nightly `Stress` workflow runs both.

### Results

Same machine as above. C++ figures are its own timings of the same calls,
from the call to the end of the paint after it; it holds nine of the
rundowns (ten need more than the container's 16 GB).

| | C++ | Rust |
|---|---:|---:|
| Window up (first frame) | 2.0 s | 0.22 s |
| All eight servers connected | 2.8 s | 0.21 s |
| Library listing all 50,000 clips | 4.4 s | 0.32 s |
| Rundown search, one key (median) | 150-320 ms (up to 2.2 s) | 2-3 ms |
| Find All, all open rundowns | 280-410 ms | 55-57 ms |
| Replace All, 1,145 / 1,258 rows | 1.1-1.3 s | 90-105 ms |
| Library filter "OPENER" (2,176 videos) | 405-570 ms | 27 ms, on another thread |
| Library filter cleared (34,752 videos) | 650-790 ms | 75 ms |
| Auto-save tick, nothing changed | 430 ms, window held | none on the window |
| Auto-save tick, every tab written | 500 ms, window held | frames 33 ms p95, input 11 ms p95 |
| Recovery after kill -9, ten tabs open | nine back, one lost (known issue 66) | all ten, row for row |

* **The same rows, in the same order.** Every rundown search lists the same
  hits in both clients, the Library filter the same videos, and Find All
  the same rows within each rundown.
  The rundowns themselves come in another order: the C++ dialog lists the
  rundowns in `QObject` child order, which `raise()` changes each time a
  tab is brought forward, so its "All open rundowns" order depends on which
  tabs were looked at (here 0, 1, 2, 4, 5, 6, 8, 3, 7). Rust lists them in
  the order the tabs were made, with the one on screen first, which is what
  the C++ dialog shows before any tab is switched to.
* **Startup** reads only the server list and settings before the first
  frame; the Library is read from the database on a "library-read" thread
  once it holds 5,000 rows or more
  (`panel-library/big-library-read-on-another-thread`).

### What these found, and this PR fixed

* **Find and Replace "All open rundowns" looked only in the tab on screen.**
  It now goes through every tab (`OpsHost::with_find_rundowns`), reads each
  row's fields only when something asks for them (half of Find All's time
  was reading every command up front), and rebuilds only the tabs Replace
  All changed.
* **A search key rebuilt every tab's rows** (17 ms a key): showing a hit in
  another tab marked every tab changed. Showing a row is now a selection.
  The search folds its needle once per key instead of once per row, with a
  byte-wise path for ASCII text (`qtcompat::CaseInsensitiveNeedle`).
* **The Find and Replace list laid out every row**; it now lays out only
  the rows in view.
* **Auto-save serialised every tab on the window's thread.** It now copies
  two tabs a frame, without marking them changed, and serialises, compares
  and writes on an "auto-save" thread (`ui/auto-save-on-another-thread`).
* **Recovery with a full window lost a rundown**, as in the C++ client: the
  empty start tab is now used for a copy when no tab can be added
  (`ui/recovery-fills-the-empty-tab`).
* **A Library of 50,000 rows was read on the window's thread** at start and
  on every change: now on a "library-read" thread with its own database
  connection.
* **The time triggers read every row of every tab once a second** (all
  20,000 rows' fields, 10 ms): they now read only the rows that have a
  time.
* **A playing clip's time display rebuilt its tab's rows** at every OSC
  time message (12 ms for a 2,000-item tab, 50 times a second): the
  display is now put into the built row in place.

## Not fixed here (follow-ups)

* **Filtering the Library** takes 77 ms at p95 with 50,000 clips (inside
  its 250 ms budget), mostly rebuilding the Library tree.
* **Every movie row now hears its layer's OSC** from the moment its rundown
  is open, as the original's row widgets do (item 205, merged after this
  stress was first measured). With ten 2,000-item rundowns that is most of
  a frame every few frames: the OSC-only phase went from 13.5 to about
  25 ms window time at p95, over its 16.7 ms budget. Coalescing a row's
  messages per frame, or handing each layer's messages to the rows once
  rather than once per row, would bring it back.
* **Replace All keeps an undo step per rundown** holding the rundown as it
  was: about 47 MB more for each Replace All over ten 2,000-item rundowns,
  until the undo limit drops old steps.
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

## Round of 2026-12-25

Three runs of 6 s a phase for each build, old and new in turns on one
4-core container with software rendering; the medians of the runs. The
machine is slower than the one of the tables above, so compare the columns
with each other only. Much of the input latency is llvmpipe drawing the
frame.

| Phase (p95) | Window ui ms, before | After | Input latency ms, before | After |
|---|---:|---:|---:|---:|
| OSC only | 21.0 | 12.6 | - | - |
| Down arrow | 36.7 | 14.4 | 72.8 | 52.4 |
| Typing | 22.3 | 14.2 | 59.8 | 50.3 |
| Library filter | 31.6 | 22.1 | 55.5 | 46.2 |
| Rundown search | 25.5 | 15.7 | 64.4 | 52.4 |
| Next rundown tab | 25.6 | 14.4 | 59.0 | 46.8 |
| Groups collapsed and expanded | 37.6 | 14.9 | 81.8 | 46.3 |
| Find All | 74.4 | 50.8 | 145.7 | 136.6 |
| Replace All | 291.3 | 166.7 | 407.4 | 251.1 |

Opening the ten rundowns took 4.0 s (was 4.8 s), and the most memory the
run used is 500 MB (was 794 MB).

* **Each movie OSC message was queued once per row listening to it**, with
  its text copied, and the on-air engine looked each row up three times for
  it. A message is now queued once with the list of its rows, and a row is
  looked up once (`OnAirHost::frame`, `Engine::movie_osc_ref`).
* **Rows out of view still cost a widget each.** A run of them is now one
  empty space (`tree_ui`), and the rundown's tables by row number use a
  hasher made for them (`caspar_common::id_hash`).
* **Opening or closing a group built every row of the tab again.** It now
  sets the flag on the built row (`CoreRundownVm::fold`), so nothing that
  waits for changed rows starts afresh.
* **An undo step copied every row twice**, before and after the edit. Rows
  are now shared between the rundown and its undo steps until they change
  (`caspar_rundown::Shared`). A row whose signals nobody has taken yet is
  still copied: `Clone` leaves the signals behind, and a shared row would
  lose them (`Share::copy_differs`).
* **Selecting a row on another server read that server's whole Library** to
  list its clips; it now reads the names alone
  (`Database::get_library_names`).
* **The time triggers copied four texts of every row each second**, with or
  without a "Fire at" time. Only the rows with one are read now.
* **The icon cache was cloned for every icon drawn**, the pane frame was
  read from the stylesheet on every frame, and the OSC monitor decoded both
  addresses to UTF-16 for each comparison (29 % of the OSC thread).
