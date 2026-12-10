# Panics and playout

A fault in the window must not stop what is on air. In the C++ client a crash
in any widget ends the process, and with it every timer, autoplay chain and
server connection. The Rust client keeps those running when a panel panics.

## Where things run

| What | Thread | What a panic there does |
|---|---|---|
| The window: menus, dialogs, every panel's `ui()` | main thread (eframe) | caught, see below |
| On-air engine: timers, autoplay, auto-loop, shadows (`caspar-onair`) | its own tokio task | not caught (see *Not covered*) |
| Server connections (`caspar-amcp`), OSC, GPI, web (`caspar-core` managers) | tokio worker threads | ends that task only |

The on-air engine and the connections never run on the window's thread, so a
panel that panics cannot stall them. What they share with the window is
behind mutexes that survive a panic: `OnAir` and `caspar-core` take a
poisoned lock and carry on (`caspar_onair::onair::Shared::lock`,
`caspar_core::sync::lock`), so a panel that panics while it reads the rundown
does not lock the engine out.

## What happens when a panel panics

`caspar_ui::panel_guard::PanelGuard` draws every docked panel (and the
Rundown and Simple Mode tabs) under `caspar_log::crash::catch`:

1. The panic hook (`caspar_log::crash::install`) writes the report to the
   client log: a `[C]` entry with the thread, place, message and backtrace,
   ending `Caught in the <name> panel; the client keeps running.` On Windows
   it also writes a dump to `%LOCALAPPDATA%\CrashDumps`, for Help > Collect a
   Bug Report. The entry's frames, as `module+offset`, are read back to
   function and line with `cargo xtask symbolicate` (docs/crash-reports.md). A place that panics again is written as one line on its 2nd,
   4th, 8th... time, and gets no second dump.
2. The panel shows the error in place of its contents: when, how many times,
   that playout carries on, and the message. It is not drawn again, because
   its state may be half changed and it would otherwise panic on every frame.
3. *Try again* in the panel draws it again.

A panic elsewhere in a frame (a menu, a dialog, the dock itself) is caught
around the whole frame: the rest of that frame is skipped, a red line over the
window says so, and the next frame is drawn as normal.

A panic nothing catches is still an `[F]` entry, and on the main thread it ends
the process with exit code 101, as before.

## `panic = "unwind"` in every profile

Catching a panic needs unwinding, so the workspace sets `panic = "unwind"` for
`dev` and `release` (the default, written down so nobody changes it for size)
and `caspar-client` refuses to compile with `abort`
(`#[cfg(panic = "abort")] compile_error!`). `test` and `bench` inherit from
`dev` and `release`. The fuzz workspace (`fuzz/`) is separate and keeps
cargo-fuzz's own settings; it never builds the client.

Abort would save a little binary size and make every panic end the client at
once, with a dump from Windows; the dump we already write from the hook, and
ending the client is what this is meant to avoid.

## Not covered

- A panic inside the on-air engine's own timer task ends that task, so the
  rundown's timers stop until it is opened again. Its code is not UI code and
  is tested on its own; making the task restart would need the engine to
  prove its timer state is consistent after a half-run timer.
- A hard crash (an access violation in the NDI runtime, a stack overflow, an
  abort) ends the process as before; the Windows exception filter writes a
  dump.

## Tested by

- `crates/caspar-ui/tests/panel_panic_during_autoplay.rs`: an autoplay chain
  plays on a fake AMCP server while the window draws two docked panels; the
  Rundown panel panics while it holds the on-air engine's lock. The chain
  still hands over on time, the other panel keeps drawing, the log has the
  `[C]` report, and after *Try again* the panel reads the rundown again.
- `crates/caspar-log/tests/caught.rs`: the `[C]` entry and the short repeats.
- `caspar_ui::panel_guard` unit tests: the error box, *Try again*, the frame
  guard.
