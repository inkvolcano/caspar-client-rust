# Performance gates in CI

Work item 189. `docs/performance.md` compares the port with the C++ client
once, on one machine. The gates keep it there: every pull request is
measured against main on the same runner, and fails when it makes the
client measurably slower or bigger, or goes over a budget taken from the
C++ client's own figures. Main and a nightly run are recorded, so a slow
drift shows too.

* Crate: `crates/caspar-perf-gates` (binary `perf-gates`). The gates, their
  margins and budgets are the `GATES` table in `src/gates.rs`.
* Workflow: `.github/workflows/perf.yml` (Linux, `ubuntu-latest`, under
  Xvfb).
* History: `history.jsonl` and `HISTORY.md` on the `perf-history` branch.

## What is measured

| Gate | What | Budget | Where the budget comes from |
|---|---|---:|---|
| `startup_first_frame_ms` | Start of the process to the first frame, database already made, no rundown | 1,000 ms | the C++ logs it (P22b, build 271) but has no figure; about 8x the port today |
| `startup_rundown_2000_ms` | The same with a 2,000-item rundown on the command line | 1,000 ms | about 4x the port today |
| `coldstart_first_frame_ms` | Cold start of the stress show (`caspar_perf::stress`): eight servers listing 50,000 clips, all of them already in the database from an earlier start, ten 2,000-item rundowns in Open Recent; start to first frame | 1,000 ms | the C++ client on the same show: 2.0-2.4 s to its first window; the port 220-400 ms (item 287) |
| `coldstart_servers_ms` | The same start: until every server is connected | 2,000 ms | the C++ connects after its window, 2-3 s in |
| `coldstart_library_ms` | The same start: until the Library lists all 50,000 clips | 3,000 ms | the C++ client's last Library reload comes about 5 s after launch |
| `rundown_open_2000_ms` | File > Open of the 2,000-item rundown: read, decode, rows built, hard out read | 150 ms | the C++ logs "Building N rundown items took M ms" from 150 ms (build 269) |
| `library_load_10k_ms` | The real core (DeviceManager, AmcpDevice, LibraryManager, SQLite) connecting to a server with 10,000 clips, until the Library is stored | 401 ms | the C++ on the same machine: CLS to list 254 + DB write 143 + compare 4 ms (P5) |
| `library_read_10k_ms` | The 10,000 rows read back for the Library panel | 53 ms | the C++ `get_library_media_10k`, 53.2 ms (P2: 26-29 ms) |
| `osc_50hz_dropped` | OSC updates lost: 200 paths at 50 Hz (10,000 messages a second, P38's load) into the real monitor listener and registry, 60 subscriptions (P27c) | 0 | none may be lost |
| `osc_50hz_cpu_ms_per_s` | CPU spent receiving, batching and dispatching that OSC | 37.4 ms/s | P38: 33 ms/s at 10,000 messages/s, plus P27c's 4.4 ms/s |
| `idle_cpu_percent` | The window with the 2,000-item rundown, left alone: CPU over the idle period | 75 % | no C++ figure; see "Idle CPU" below |
| `idle_rss_mb` | Its resident memory at the end | 400 MB | about 2x the port today |
| `idle_rss_growth_mb` | Its memory growth over the idle period | 16 MB | no leaks (PERFORMANCE.md); same budget for the hour-long nightly run |
| `idle_long_frames` | Frames over 50 ms the window's frame watchdog wrote in the idle period | 3 | nothing may block the window's thread (item 268, [ui-thread.md](ui-thread.md)); a busy runner may preempt the odd frame |
| `frame_allocs_idle` | Heap allocations per frame: the real window (headless) with the 2,000-item rundown and three servers, left alone | 6,400 | the port's figure on 2026-12-11 plus runner noise (was 6,000, then 6,200; nick raised it); see "Allocations per frame" below |
| `frame_allocs_scroll` | The same while the mouse wheel scrolls the rundown | 7,900 | the port's figure on 2026-12-11 before #472's scroll-bar fix (about 7,100 after; was 6,500, nick raised it) |
| `client_binary_mib` | The client binary, stripped as the packages strip it (`size` workload) | 63 MiB | no C++ figure for the binary alone; 62.1 MiB on 2026-12-21 with resvg 0.51 (was 62 MiB; nick raised it), see [binary-size.md](binary-size.md) |
| `frame_allocs_osc` | The same with 36 clips playing on each of the three servers and their OSC at 50 Hz | 9,000 | about 1.3x the port's 7,000 |

The workloads are `caspar_perf`'s, the ones the Criterion benches and the C++
timing oracle use. The window figures come from the built `caspar-client`,
started in a home folder of its own; it reports its first frame through
`CASPAR_PERF_FIRST_FRAME_FILE` (caspar-ui `src/perf.rs`, which also logs the
C++ client's "Starting the client took N ms" line). The cold start also
reads `CASPAR_PERF_MILESTONES_FILE`, where the window notes the frame at
which every server is connected and the one at which the Library lists
`CASPAR_PERF_LIBRARY_CLIPS` clips; its eight fake servers each listen on
their own loopback address (127.0.0.2-9), since the client tells servers
apart by address.

## How a pull request is judged

A gate fails when this build's figure is

* over the gate's **budget**, or
* worse than main's by more than its **margin**: above
  `main * (1 + margin) + slack`. The slack keeps figures near zero from
  failing on noise.

Main is the merge base, built in the same job. `tools/perf/pr-gates.sh` runs
main and the PR in turns (main, PR, main, PR) and pools each side's rounds.
Work done inside `perf-gates` on fixed input (the rundown and Library gates)
is compared by its fastest round, since every slower round is the runner's
noise; the window, idle and OSC figures by their median. When a gate fails,
the workloads behind it are run once more on both sides and compared again:
one noisy round does not fail a PR, a real regression fails twice. The table
is in the job summary, and the JSON files are kept as the run's artifact.

Until main has the gates (the PR that adds them), a PR is judged on the
budgets only.

## Main and nightly

Every push to main is measured once and appended to `history.jsonl` on the
`perf-history` branch, with `HISTORY.md` (the last 60 runs) rendered from it.
The nightly run (02:41 UTC, or by hand with any idle period) leaves the window
idle for an hour, so `idle_rss_growth_mb` covers "after an hour", and is
compared with the last five nightly runs. Both record their run even when a
gate fails.

A push is compared with the last five pushes. Those ran on other machines, and
GitHub's differ by up to 80 % on the same build, far more than the margins
allow. So a push that fails there is measured again the way a pull request is:
the oldest of those five commits is built in the same job, and
`tools/perf/pr-gates.sh` runs the failed workloads of both builds in turns on
that runner. The job fails when that comparison (or a budget) fails too. A
nightly failure fails the job at once: confirming its idle hour would take
four hours more.

## Running it yourself

```
sudo apt install xvfb libxkbcommon-x11-0 libgl1-mesa-dri
cargo build --release -p caspar-client -p caspar-perf-gates
xvfb-run -a -s "-screen 0 1920x1080x24" target/release/perf-gates run --out mine.json
target/release/perf-gates run --out quick.json --only rundown,library,osc   # no window
target/release/perf-gates compare --head mine.json [--base main.json]
```

`--only` takes `rundown`, `library`, `osc`, `startup`, `idle`, `coldstart`, `alloc` and `size`;
`--rounds`, `--quick-rounds`, `--osc-seconds` and `--idle-seconds` change
how long each runs; `--alloc-rounds` (2) how many times the allocation
workload runs. A whole PR run, both sides:
`xvfb-run -a tools/perf/pr-gates.sh <pr-bin-dir> <main-bin-dir> out/`.

## Changing a gate

Budgets and margins live in `GATES` (`src/gates.rs`) with the reason for
each, and the report prints that reason. Raise a budget only with the
reason written there: a slower figure that is the price of a fix is a fine
reason, "CI was red" is not. A new gate needs a workload in `src/work/`, an
entry in `GATES` and a row in the table above.

## What the gates found when they were added

* **Opening a 2,000-item rundown took 2.6-3.5 s in the window** against
  0.05 s for the same rows in `caspar-rundown`: the shell rebuilt the whole
  rundown view once per row while remembering each row's colour. The
  rundown tabs rewrite that landed on main at the same time keeps the colour
  on the item and builds the view once; with it, starting with that rundown
  takes about 0.27 s. The gate keeps it there.
* **An idle window redrew nonstop** (230 % CPU under Xvfb): the window
  title was sent to egui every frame, and every viewport command asks egui
  for another frame. Item 119 (window performance) fixed the same thing at
  the same time and replaced the fixed 50 ms redraw with a waker; with both,
  the idle window is about 30 % of a core under Xvfb.

## Idle CPU

The runner has no GPU: under Xvfb every frame is drawn in software
(llvmpipe), so the idle figure (about 30 % of a core) is mostly the cost of
drawing the frames the window still asks for (clock, timers). A GPU draws
the same frames for far less. The budget leaves room for that; the margin
against main is what catches a new redraw loop.

## Allocations per frame

`perf-gates` counts every heap allocation of the thread that calls it
(`caspar_perf::counting_alloc`, its global allocator). The `alloc` workload
starts `perf-gates alloc-window` as a child: the real `CasparApp`, drawn
headless (no GPU, no X server) at 25 frames a second for 1600x1000 points,
with three fake servers of 10,000 clips (each on its own loopback address,
127.0.0.2-4, as the client tells servers apart by address) and the
2,000-item rundown open. After 250 warm-up frames it counts the UI
thread's allocations over 100 frames each: idle, the wheel scrolling the
rundown, and 36 clips playing on each server with their OSC
(`/channel/n/stage/layer/n/file/...`) sent at 50 Hz from that server's
address to the window's OSC monitor port. Allocations of other threads (the AMCP devices,
the OSC listener) are not counted: they do not hold the frame.

What is left (about 5,000 a frame) is mostly egui's own: tessellation,
`LayoutJob`s for each label, `Ui::new_child`. To see where a frame's
allocations come from:

```
target/release/perf-gates alloc-window --sample 200   # every 200th allocation's stack, grouped
PERF_ALLOC_SITE=1 target/release/perf-gates alloc-window --sample 2000   # three whole stacks
```

When the gate was added, an idle frame made 15,400 allocations (3.3 MB)
and a frame with OSC 140,000 (25 MB): every OSC progress update rebuilt
the whole rundown view, the movie OSC subscriptions were worked out again
every 500 ms, two database queries ran every frame for the channel frame
rates, and the rundown's timing walked each row's parents. The time
triggers still copy every row's label, name and Fire at once a second
(`TabTriggers::all`, about 6,000 allocations a second with the 2,000-row
rundown, some 250 a frame in these figures).
