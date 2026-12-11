# Memory and handle growth tests

`caspar-leaks` is a test-only crate. Each test opens and closes one kind of
thing 1,000 times and checks that the process comes back to where it
started:

| Reading | How | Limit after 1,000 cycles |
|---|---|---|
| Live heap | Every allocation counted (`stats_alloc` as the global allocator of each test binary), so it is exact | +64 KiB (64 bytes a cycle) |
| Resident memory | `VmRSS` in `/proc/self/status` | +8 MiB (glibc keeps freed pages; the heap is the exact check) |
| Threads | `Threads` in `/proc/self/status` | none |
| File descriptors | `/proc/self/fd` (sockets, pipes, files, epoll) | none |
| Child processes | `/proc/*/stat` whose parent is the test, zombies included | none |
| egui textures | What egui told the renderer to create and not yet to free | none |

The run warms up for 50 cycles, and at least 3 s, first (caches, fonts, the first allocation
of every pool), then reads a baseline, runs the cycles with a reading every
tenth of the way, and reads again once threads and sockets have had up to
ten seconds to go. Within its limit a reading still fails as "still
climbing" when its floor rises over the second half (the 500 to 1,000
readings and the settled one). The floor at a reading is the lowest level
from there to the end, so only memory kept for good raises it. It fails
when the floor rises by more than an eighth of the limit at two or more
readings (a leak that starts late, a staircase), or its median rise is
more than a sixteenth of the limit (a steady leak: about 41 heap bytes a
cycle or more; not applied to RSS, which swings by a megabyte a tenth). A
single step part way through, a little creep around it, or a buffer that
comes and goes, even at every other reading, passes.

The window runs with What's New's start-up offer off and the daily server
release check off (`ServerReleaseCheck=false`): both fire on timers (10 s,
60 s) part way through a run. The release check's request to GitHub, through
the client's shared HTTP client, is the likely source of a one-off step seen
in CI (about 50 KB kept, a thread and a descriptor that came and went); what
kept the 50 KB was not found. The check itself keeps only a version string.

The table of readings is printed and written to
`target/leaks/<scenario>.md` (the CI job puts it in the run's summary).

| Test | What opens and closes |
|---|---|
| `shell_rundowns.rs` | The real window (`CasparApp` on a fresh database): File > Open of a rundown with a row of every item type (137 rows), then File > New Rundown, which closes it |
| `tabs.rs` | The tabs workspace on real commands: open the file into a new tab, add a New Rundown tab, split, unsplit, close both |
| `dialogs.rs` | In the real window, 11 dialogs and tool windows from the menus, each closed with its own button or title-bar close box: Settings, Find and Replace, Check Before Going Live, Presenter View, Export As-Run Log, Open Rundown from repository, Help, What's New, Show Log, Check for Updates, About |
| `preview_live.rs` | The Live panel on the real FFmpeg backend: connect, draw while an x264 transport stream arrives over UDP, disconnect. Every tenth time it waits for pictures on screen; the others disconnect while ffmpeg is starting. Skipped without `ffmpeg` |
| `reconnect_window.rs` | The real window with a server (the fake one from `tests/resilience`): Disconnect and Connect from Server Status, each reconnect asking for everything and reloading the Library |
| `reconnect_drops.rs` | The server drops the connection and the client reconnects on its own (`AmcpDevice`, 20 ms retry instead of five seconds), then sends a command |
| `whats_new.rs` | What's New holds less than 16 MiB while open (about 3 MB in a release build) (it held 54 MB before it learned to lay out only what is in view) |

## Running

    cargo test --release -p caspar-leaks -- --test-threads=1 --nocapture

About 10 minutes on a 4-core machine, most of it the window drawing. A
debug build (`cargo test --workspace`) runs 10 cycles after a 10-cycle warm-up of each so it stays
quick; `LEAKS_CYCLES=n` sets any count. Each test is its own binary, so one
scenario's threads never show up in another's readings.

On Windows and macOS only the heap and texture readings are taken (the
others come from `/proc`); the CI job runs on Linux.

## Adding a scenario

Write a test file with a struct that implements `caspar_leaks::Scenario`
(`cycle` opens and closes the thing once; `settle` draws a frame or two and
returns the texture count, for scenarios that draw) and call
`caspar_leaks::cycle(name, cycles(), Limits::default(), &mut scenario)`.
One test per file. Whatever the test keeps for itself (a fake server's
record of what it read, a mock's list of sent commands) must be drained each
cycle, or it counts as growth. `caspar_leaks::window::Window` is the real
window without a screen: `command`, `click_text`, `close_window`, `frames`.

## What it does not cover

- The window's own pieces of the operating system (GL context, X11/Wayland
  surfaces, native file dialogs): it draws without a window.
- NDI receivers (no NDI runtime on the build machines; `caspar-ndi`'s fake
  runtime checks every capture is freed).
- The HTML template preview (wry, feature `webview`).
- Opening and closing many rundown tabs in the window itself: the window
  hosts one tab until the tabs workspace is wired in, so `tabs.rs` drives the
  workspace directly.
