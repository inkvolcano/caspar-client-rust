# Panics and playout

A fault in the window must not stop what is on air. In the C++ client a crash
in any widget ends the process, and with it every timer, autoplay chain and
server connection. The Rust client keeps those running when a panel panics.

## Where things run

| What | Thread | What a panic there does |
|---|---|---|
| The window: menus, dialogs, every panel's `ui()` | main thread (eframe) | caught, see below |
| On-air engine: timers, autoplay, auto-loop, shadows (`caspar-onair`) | its own tokio task | caught per timer, see below |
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
   ending `Caught in the <name> panel; the client keeps running.` A caught
   panic gets no Windows dump: written after the panicking thread has moved
   on, it would show the wrong moment, and writing it on that thread would
   stall it; the entry has the backtrace and the frames block. (A panic
   nothing catches still writes one to `%LOCALAPPDATA%\CrashDumps`.) The entry's frames, as `module+offset`, are read back to
   function and line with `cargo xtask symbolicate` (docs/crash-reports.md). The report is written on a thread of its own
   (`crash-report`): naming a backtrace's frames reads the debug info and
   can take hundreds of milliseconds, and the thread that panicked may be
   the on-air engine's, holding the lock its next timer needs. Only the
   return addresses are taken on the panicking thread, with a lock-free
   walk (`frames::capture`); std's own capture shares a lock with naming
   frames, so a second panic would wait for the first report. A place that panics again is written as one line on its 2nd,
   4th, 8th... time.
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
(`#[cfg(panic = "abort")] compile_error!`), and
`crates/caspar-client/tests/panic_profile.rs` fails if any profile in the
workspace `Cargo.toml` says anything but `unwind` or `dev`/`release` stop
saying it. `test` and `bench` inherit from
`dev` and `release`. The fuzz workspace (`fuzz/`) is separate and keeps
cargo-fuzz's own settings; it never builds the client.

Abort would save a little binary size and make every panic end the client at
once, with a dump from Windows; the dump we already write from the hook, and
ending the client is what this is meant to avoid.

## What happens when the on-air engine panics

The engine catches at three levels, each with `caspar_log::crash::catch`, so
the panic is a `[C]` entry in the log and the rundown goes on:

1. **One timer** (`Engine::poll_with`). A timer is taken out of the queue
   before it runs, so it is never run twice. If it panics, nothing it
   decided is sent (all or nothing), its item is dropped with all its
   timers so its half-changed state is not used again (it starts fresh from
   its row the next time it is executed), and `Output::TimerFailed` goes
   out. The other timers due in the same pass still run.
2. **One output** (`Player::handle`): acting on a hand-over, a group play, a
   mark. What that output added is dropped and the next one is handled.
3. **One server write** (`OnAir`'s deliver): the commands for the other
   servers still go out.

Each comes out of `OnAir`'s event channel as `Event::Fault { item, message }`
for the window to show. Finally the timer task catches anything left in a
pass and moves on to the next deadline, so the task itself does not end.

A hand-over that failed is lost: the autoplay chain stops on the item that
was playing, and the operator plays the next one to go on. Retrying it
automatically could send the same command twice.

## The on-air path should not need any of this

The catches above are a safety net. Item 267 audited every `unwrap`,
`expect`, `unreachable!` and indexing in `caspar-onair`, `caspar-amcp`,
`caspar-core`, `caspar-rundown`, `caspar-rundown-tabs`,
`caspar-ui/src/onair_host.rs` and the window's host modules, and two
random tests play shows while everything that can go wrong does:

- `crates/caspar-onair/tests/no_panics.rs`: one rundown of every item type
  (the e2e fixtures plus rows of all 46 types), every playout action from
  keys and GPI, with or without the preview redirect, while rows are
  removed, moved, grouped, cut, pasted, undone and redone under running
  timers, servers drop and come back with odd frame rates, and OSC values,
  auto-play reports, Auto-Loop changes, bank presses and exit-button clicks
  arrive for rows that are gone.
- `crates/caspar-e2e/tests/no_panics_tabs.rs`: three tabs with autoplay
  chains and all three gateway kinds leading between them, played through
  `TabsPlayout`, while tabs open and close.

Either fails on a panic, and on an `Event::Fault`, which is a panic caught
by the net. For a longer run that lists every distinct place instead of
stopping at the first:
`cargo test -p caspar-onair --test no_panics survey -- --ignored --nocapture`
(`SURVEY_RUNS`, default 2,000), and
`PROPTEST_CASES=30000 cargo test -p caspar-e2e --test no_panics_tabs`.

What they found, all fixed: an exit button clicked on a removed gateway row
and the disabled check on a removed row (panics); a command gateway that
leads back to itself (endless recursion, a stack overflow no catch can
stop); autoplay gateways that lead round in a circle (an endless loop on the
UI thread). See `crates/caspar-rundown/DIFFERENCES.md` for the last two.
The review of #280 added rundown XML nested thousands of levels deep (the
parser recursed per level: now an error past `ptree::MAX_DEPTH`, 256) and an
OSC Output thread that could not start (now tried again with the next cue,
and the operator is told in the status bar). C++ counterparts are in
`docs/known-issues-in-cpp-client.md` 60-62.

What stays, each with the reason it cannot be reached:

- `Tree::node`, `item`, `command` and their `_mut` forms panic on an id that
  is not in the tree. They are for ids just taken from the tree; everything
  that takes an id from outside (a timer, OSC, a button, the Inspector)
  checks with `Tree::get` or `contains` first.
- `CoreRundownVm::rundown` and `edit` expect a tab: the workspace never
  lets the last tab go (`Workspace::finish_close` refuses it too).
- Mutexes are locked with `unwrap_or_else(PoisonError::into_inner)` on the
  on-air path, so a panic elsewhere while a lock was held does not turn
  every later lock into a panic.
- The Help menu's and the repository's own tokio runtimes `expect` to
  start: they are built on first use, off the on-air path, and fail only
  when the system has no threads left.

## Not covered

- A panic in `OnAir::execute` and the other calls the window makes is caught
  by the panel that made the call (above); the engine's lock survives it.
- A hard crash (an access violation in the NDI runtime, a stack overflow, an
  abort) ends the process as before; the Windows exception filter writes a
  dump.

## Tested by

- `crates/caspar-ui/tests/panel_panic_during_autoplay.rs`: an autoplay chain
  plays on a fake AMCP server while the window draws two docked panels; the
  Rundown panel panics while it holds the on-air engine's lock. The chain
  still hands over on time, the other panel keeps drawing, the log has the
  `[C]` report, and after *Try again* the panel reads the rundown again.
- `crates/caspar-onair/tests/recovery.rs` (counted clock): a timer that
  panics while an autoplay chain runs, and a hand-over that panics; the
  other timers fire at the exact millisecond and the failed item plays
  again when pressed.
- `crates/caspar-onair/tests/recovery_onair.rs` (real clock, fake AMCP
  server): a server write that panics; the chain still hands over on time.
- `crates/caspar-log/tests/caught.rs`: the `[C]` entry and the short repeats.
- `caspar_ui::panel_guard` unit tests: the error box, *Try again*, the frame
  guard.
