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
| Rundown | A `caspar_rundown::Rundown` with two groups on AutoPlay and Loop (movies, stills, a collapsed group played as a batch) on two channels, and a still the GPI box fires. The `soak-rundown` thread is the window's frame loop: it feeds the rundown OSC, GPI pulses and the time, and turns its `Execute` effects into AMCP. |
| OSC | The fake server sends a bundle every 20 ms (50 Hz): per channel the frame rate, eight dBFS meters and the volume; per playing layer name, time, clip, paused and loop. Every movie item subscribes to its layer's name and time while it plays, as its widget does, and unsubscribes when it is gone. A movie reports when OSC shows it running, and again near its end when the rundown asks. |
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
refreshes and AMCP commands written. Plot RSS against elapsed time to see the
trend the verdict judged.

## Not covered

The window itself (egui, the panels, their per-frame allocation) and the item
widgets' own command building: the rundown's `Execute` effects are turned into
`PLAY`/`LOADBG`/`STOP` here, by a stand-in for the item layer. When the on-air
crate (`caspar-onair`) is merged, the driver should use it instead, and the
soak will cover that layer too.
