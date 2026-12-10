# The window's thread: what may run there (item 268)

The window draws on one thread, and that thread also runs playout's frame
work: GPI pulses and OSC reach the rundowns there, the on-air engine's
reports are drained there, and the time triggers tick there. Anything that
waits on that thread (a file on a share, a name lookup, a join, a sleep, a
lock held across I/O) holds the picture **and** those triggers. The Qt client
got away with more of this, because a modal Qt dialog runs a nested event
loop; an egui frame cannot be re-entered.

The rule: **nothing on the window's thread waits on the outside world.**
File and network I/O, joins, process waits and device opens go to a thread of
their own and come back through a channel the next frame reads (and the
worker calls `caspar_core::wake::wake()` so that frame comes at once).

## The frame watchdog

`caspar_log::watchdog::FrameWatchdog` times every frame of a frame loop and
logs any frame over **50 ms** with the part that ran long and the panel inside
it, for example

```text
long frame: window took 89 ms (budget 50 ms), longest in dock 87 ms (Rundown 82 ms); sections: screen 0.0 ms, core-pump 0.0 ms, ...; details: Rundown 82 ms, Library 1.6 ms, ...
```

A frame still running after a second is logged while it runs
(`stalled frame: window has been running for 1.2 s, after rundown-files`), so
a hang names where it hangs.

| Variable | Effect |
|---|---|
| `CASPARCG_FRAME_WATCHDOG` | `1` turns it on in a release build, `0` off in a debug build (debug builds have it on) |
| `CASPARCG_FRAME_WATCHDOG_MS` | another budget, in ms |
| `CASPARCG_FRAME_WATCHDOG_FILE` | every long and stalled frame appended to this file (and turns it on) |

The log gets at most one long-frame line a second (with a count of those not
logged); the file gets every one.

Where the parts come from: `CasparApp::logic` and `ui` mark them with
`frame_stats::section` and `frame_stats::mark` (the same marks the
`CASPARCG_FRAME_STATS` record uses), and each panel's `PanelTimer` adds the
panel as a detail. To find out what a new piece of frame work costs, mark it:
`crate::frame_stats::section("my-thing")` after it.

### Where it runs

- **The window**, every frame, in debug builds and whenever the variables ask.
- **The soak test** (`crates/caspar-soak`, nightly 1 h and `soak.sh`): its
  stand-in frame loop is timed; the verdict's *Frame watchdog* check fails
  when more than 0.1 % of the frames after the warm-up go over 50 ms or any
  takes over 250 ms. The workflow keeps `soak/long-frames.txt`.
- **The performance gates** (`perf-gates`, every PR): the idle window with
  the 2,000-item rundown counts its frames over 50 ms in the idle period
  (`idle_long_frames`, budget 3).
- **The shell stress scenarios** (`tools/perf/shell-scenario.py`): a
  "Frames > 50 ms" column per scenario, each long frame printed, and
  `--fail-on-long-frames N`.

## The audit

Everything reachable from `CasparApp::logic`/`ui` that can wait was looked at
(`std::fs`, `Command::output/status/wait`, `JoinHandle::join`, `sleep`,
`recv`, `block_on`, `to_socket_addrs`/`connect`, locks held across I/O).

### Moved off the frame in this change

| What | Was | Now |
|---|---|---|
| As-run log (`caspar_ops::as_run_writer`) | every PLAY/STOP/... wrote and flushed a line on the window's thread; at midnight it also opened the new file and listed the folder to prune. The folder may be a NAS | `AsRunThread`: the line is built when the command is sent, written on an `as-run-log` thread, in order |
| Missing-media scan (`host/missing_media.rs`) | after each rundown open / watch-folder change, every row not in the Library was looked for on disk (often a share), a name and extension at a time | rows, Library and folders read on the window's thread, the disk looked at on a `missing-media` thread; marks and status line the frame it ends |
| Letting go of a program (`caspar_common::child_process::TrackedChild`) | kill, then wait up to 30 s (Shell Command rows removed, preview decoders on seek/stop) | waits 20 ms, the rest on a `child-reaper` thread; still tracked for the quit |
| Stopping a Live stream (`caspar-preview` ffmpeg) | joined its reader, which looks at the stop flag every 100 ms (socket timeout) | `caspar_common::join_later` |
| Letting go of an NDI receiver (`caspar-ndi`) | joined its capture loop (100 ms capture timeout) | joined on an `NdiReceiverStop` thread; `ReceiverHandle::stop` still waits |
| Preview clip sound (`caspar-preview` ffmpeg) | opened the sound device on the window's thread and waited for it (a few hundred ms on some systems) | opened on the `PreviewAudio` thread that plays it |
| Server address as an IP (`caspar_amcp::resolve::SharedResolver`) | the first `resolve_ip_address` from a panel (OSC filters) waited up to 250 ms for DNS | looked up as the server is added (`prefetch`); the panels find it kept |
| Movie rows' OSC filters (`onair_host.rs` `MovieOsc::sync`) | an uncached name lookup per movie row on every resync | PR 291: the device's kept answer |

Already off the frame before this item (checked, nothing to do): Shell
Command output and exit (PR 246), OSC Output sends (`osc-output` thread),
HTTP items, NDI LIST and media-info queries (`std::thread::spawn` per
request), the Library and AMCP (tokio), template scans, the updater.

### Kept on the window's thread, on purpose

| What | Why it stays |
|---|---|
| SQLite reads and writes (`caspar_db`) | a local file; the original does the same on the GUI thread; writes come from operator edits, not from the frame loop |
| Rundown open/save, presets, exports | operator actions with an answer to show; local or chosen by the operator; as the original |
| Auto-save | local `~/.CasparCG/Client/AutoSave`, written to a `.part` and renamed, no `fsync`; runs on its timer only with unsaved changes |
| Check Before Going Live's scan | the dialog shows the answer as it opens, as the original's did |
| `ffmpeg -version` at start | once, while the window is built, not in a frame |
| Reading `casparcg.config` / OGraf manifests on a selection | one small file per selection change, as the original; a candidate for the next round if a server folder is on a share |

### Left for later

- **A native file dialog stops playout (high priority, before any venue
  runs a Rust build).** `rfd::FileDialog` is synchronous: while File > Open,
  Save As, Export Run Sheet, the Settings folder pickers, the Inspector's
  file picker, Server Config or As-Run export is open, no frame runs. Item
  timers run from the frame (`App::logic`, `OnAirHost`), so a running
  AutoPlay chain does not hand over, a delayed item does not fire, Duration
  does not stop its clip, and GPI pulses and OSC triggers are not delivered
  until the dialog closes. Qt's `QFileDialog::get*FileName` runs a nested
  event loop, so in the C++ client all of that carries on; saving mid-show
  is normal. Stop-gap: run the on-air pump (`OnAirHost::frame` without the
  UI) on a timer thread while a native dialog is open, so only drawing
  stops, as with Qt's modal dialog; then `rfd::AsyncFileDialog` with a
  two-step (ask, answer a frame later) API in `FileDialogs`, the Settings
  and Inspector panel traits and Server Config. Test: a fake blocking
  dialog opened during an AutoPlay chain must not move the hand-over time.
- **The Rundown panel at 2,000 rows** is the long part of every long frame
  the stress scenarios see (26 ms median, up to 80 ms under llvmpipe). It is
  CPU, not waiting, and drawing only the visible rows is on its way in PRs
  238 and 268 (item 149).
- **Time triggers** tick every row once a second (`ops-pump`, 8-12 ms at
  2,000 rows) and **row connections** (`gpi-connections`, 1-6 ms) walk the
  rundown each frame: CPU costs to look at with the large-show stress run.

### Measured (4-core container, Xvfb + llvmpipe, release build, 20 s each)

| Scenario | Window ms/frame (med / p95 / max) | Frames > 50 ms |
|---|---:|---:|
| empty | 1.75 / 2.48 / 4.4 | 0 |
| loaded (2,000 rows, 10,000 clips) | 26.2 / 35.6 / 45.1 | 0 |
| osc (as loaded, OSC at 50 Hz) | 22.4 / 32.4 / 53.3 | 2 (Rundown panel) |
