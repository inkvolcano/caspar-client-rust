# caspar-soak

Hours of the client doing what it does on air, against a fake CasparCG server,
while the process is watched for anything that grows.

```sh
cargo run --release -p caspar-soak -- --duration 20m   # a quick look
crates/caspar-soak/soak.sh                              # the 8-hour run
crates/caspar-soak/soak.sh 12h                          # or any length
```

The nightly workflow (`.github/workflows/soak.yml`) runs one hour, puts the
verdict in the job summary and uploads the samples as `soak-<run>/samples.csv`.
Start it by hand from the Actions tab with another duration (up to GitHub's
6-hour job limit).

## What runs

| Part | How |
|---|---|
| Server | `caspar-soak fake-server`, a child process, so its memory and sockets are not counted. Answers AMCP like a 2.4 server: `PLAY`, `LOADBG ... AUTO` (the next clip takes over when the current one ends), `STOP`, `CLEAR`, `VERSION`, `INFO`, `CLS`, `TLS`, `DATA LIST`, `THUMBNAIL LIST/RETRIEVE`. One Library clip and two thumbnails change on every refresh, so the Library always has work, while the lists keep their size. |
| Managers | Started in `Shell/Main.cpp`'s order on the runtime `ClientCore` makes: `EventManager`, GPI (`GpiRuntime`), `LibraryManager`, `DeviceManager` with a real `AmcpDevice`, `OscDeviceManager`, `OscWebSocketManager`. |
| Rundown | The soak rundown as rundown XML, opened into `Rundown<Command>` and played by the client's on-air engine (`caspar_onair::OnAir`): two groups on AutoPlay and Loop (movies, stills with durations, a collapsed group played as a batch) on two channels, and a still the GPI box fires. The engine builds every AMCP line and runs every timer. The `soak-rundown` thread is the window's frame loop: it hands OSC to the movie rows, GPI pulses to the rundown, and drains what the engine reports. |
| OSC | The fake server sends a bundle every 20 ms (50 Hz): per channel the frame rate, eight dBFS meters and the volume; per playing layer name, time, clip, paused and loop. Every movie row subscribes to its layer's time, clip, frame rate and name for as long as it exists, as its widget does; the engine starts the next item from those reports. |
| GPI | An in-memory GPI box on the client's serial-port seam: it answers keep-alives and port counts, and every 2 s raises input 1 (Play) or 0 (Stop) by turns. |
| Library | A `RefreshLibraryEvent` every 30 s. |
| Latency | A `PING soak-<n>` every 250 ms, timed from the write to the reply event. |

## What is checked

Samples are taken every 10 s. Those in the warm-up (5 minutes, at most a
quarter of the run) are left out; the rest are split into quarters and the
last quarter is held against the first.

| Check | Fails when |
|---|---|
| Memory (RSS) | the last quarter's median is more than 16 MiB over the first's, or memory climbs faster than 4 MiB an hour and has grown by more than 2 MiB |
| Threads, Handles | the last quarter's highest count is more than 2 threads / 4 file descriptors over the first's |
| AMCP latency | the last quarter's typical p99 is more than twice the first's, and more than 5 ms over it |
| AMCP worst case | any probe took more than a second |
| AMCP answers | fewer than 99% of the probes were answered |
| Log growth | the client's log (`Client_<day>.log`, written by the client's own logger, not to stderr) took more than 1.5 times as many bytes per AMCP command late in the run as early, or would pass 4 GiB in a day at the run's rate. Skipped when another logger was installed first |
| Rundown loops, OSC delivered, GPI pulses, Library refreshes, AMCP commands | it stopped (none in the last quarter where three were due), or ran at less than half its early rate |

Memory, threads and handles are read from `/proc/self`, so they are measured
on Linux only; elsewhere those checks say "skipped". The run exits with 1 when
any check fails, 2 when it could not run.

The limits are in `src/verdict.rs` (`Limits::default`); its tests show a
5 MiB-an-hour leak, a thread a minute, a latency climb and a stalled rundown
each failing, and a one-off step in memory passing.

## Reading a run

`samples.csv` has one row per sample: elapsed seconds, RSS (KiB), threads,
handles, the window's probe p50/p99/max (ms), then running totals of probes
sent and answered, loops, OSC messages delivered, GPI pulses, Library
refreshes and AMCP commands written, and the bytes in the log folder. Plot RSS against elapsed time to see the
trend the verdict judged.

## The whole window

`caspar-soak window` runs the real `caspar-client` window instead of the core
alone (work item 345):

```sh
sudo apt install xvfb socat libxkbcommon-x11-0 libgl1-mesa-dri
cargo build --release -p caspar-client -p caspar-soak
xvfb-run -a -s "-screen 0 1920x1080x24" target/release/caspar-soak window \
    --client target/release/caspar-client --duration 12h --out window-soak
```

It starts three fake servers (`caspar-soak fake-server`, AMCP plus OSC at
50 Hz for what plays), a GPI box on a `socat` pty pair that moves an input
every 10 s, and the client in a home of its own with auto-save every minute
and a rundown (`window-soak.xml`) that has an autoplay chain, two Auto-Loop
groups, two groups that fire at a time and a "Tick" still for every minute
of the run (Rundown > Arm Time Triggers is run at start through
`CASPAR_SMOKE_COMMANDS`). Every minute it samples the client's RSS, threads,
handles, frame times (`CASPARCG_FRAME_STATS`), log folder and AutoSave
folder sizes, time triggers fired (from the log) and the servers' command
counts, into `samples.csv`. At the end it asks the client to save and quit
(`CASPAR_SMOKE_QUIT_FILE`) and writes `summary.md`.

After a 10-minute warm-up the run fails when RSS grows more than 8 MiB an
hour (past 4 MiB), threads by more than 2, handles by more than 4, the
frame p99 doubles (and by 10 ms), a frame takes over 2 s, more than 1 % of
frames are over 50 ms, the log grows more than 32 MiB an hour or speeds up,
the AutoSave folder passes 4 MiB, anything stops happening (frames, AMCP
commands, plays, time triggers, GPI traffic) or the client does not quit
cleanly. The budgets are `WindowLimits` in `src/window.rs`.

`.github/workflows/window-soak.yml` runs it weekly for 5 h 30 min (GitHub's
job limit is 6 h); run the 12-hour one on a machine of your own.

The first run (40 min, 4-core container, Xvfb with llvmpipe, 2026-12-10)
passed: RSS 145-148 MiB after the warm-up (+2 MiB in 30 min, mostly
allocator settling), 13 threads and 21 handles throughout, frame p50
6-9 ms and p99 10-27 ms, slowest frame 55 ms, 2 of 68,623 frames over
50 ms, log 1.2 MiB an hour, AutoSave folder 49 KiB, about 94 AMCP commands
and 90 plays a minute, a time trigger every minute, 24 GPI box exchanges a
minute, and a clean quit.
The log folder (`caspar-soak-<pid>-logs` in the temp folder) is kept after
the run so a failed run's log can be read; the next run removes the folders
earlier runs left, unless one was written in the last ten minutes (a soak
still running).

## Not covered

The core soak above leaves out the window; the window soak leaves out a
real GPU (Xvfb draws in software) and real CasparCG servers.
