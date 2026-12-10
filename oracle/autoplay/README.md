# Autoplay timeline oracle

The proof that the port plays a rundown with the original's timing: the
original rundown and `caspar-onair`'s `Player` play the same random rundowns
against the same servers and the same OSC, and the AMCP each server receives
is compared command for command, to the millisecond
(`crates/caspar-onair/tests/timeline_oracle.rs`, work item 205).

- `build.sh <casparcg-client> [--no-golden]` builds `autoplay_oracle` with the
  original's CMake (`hook.cmake` adds the target) and, unless `--no-golden`,
  writes `crates/caspar-onair/tests/golden/timeline.{cases,transcript,ORIGINAL_COMMIT}`.
- `AUTOPLAY_ORACLE=oracle/autoplay/build/autoplay_oracle cargo test -p caspar-onair --test timeline_oracle`
  also runs fresh random cases (`DIFF_CASES`, default 40; `DIFF_SEED` to
  replay; `DIFF_REQUIRE_ORACLE=1` in CI).

## What runs

`autoplay_oracle.cpp` is what `Shell/Main.cpp` does before the window (a
fresh database, the event and device managers) and then, per case, what a
rundown tab does: `RundownTreeWidget::openRundown`, `setActive(true)`, and
`executeCommand(type, KeyPress, row)` for each step. Every item widget,
`ItemScheduler`, `AutoLoopController` and the autoplay queue code are the
original's, unchanged.

**The clock.** `clock_gettime` (monotonic clocks) and `ppoll`/`poll` are
defined in the executable, so they replace the C library's for Qt. The clock
stands still while anything is ready; when Qt's Unix event dispatcher would
wait, the clock jumps to the first due timer (or the next step of the case)
instead. Timer order, zero timers waiting for the next pass, timers started
from slots: all Qt's own code. Needs `QT_NO_GLIB=1` (set by the oracle).

**Coarse timers are made precise** when they are started (the dispatcher's
private timer list, `qt6-base-private-dev`). The original's Auto-Loop tick is
a coarse timer that Qt may move by up to 5%; the port ticks exactly, a
deliberate difference (`crates/caspar-onair/DIFFERENCES.md`). With the tick
exact here, the rest of the timeline can be held to the millisecond. If a
coarse and a precise timer end up due in the same millisecond, the coarse
one is ordered as if started after the precise ones started in the same
pass; the generator's timings make that rare.

**The servers** run in the oracle's process on loopback: "Studio A" (the
rows' server) and "Backup" (a shadow). Both answer the connect-time queries
(`VERSION`, `INFO`, `CLS`, `TLS`, `DATA`, `THUMBNAIL`, which are not written
down) and acknowledge the rest. Studio A also plays:

- a clip named `..._<n>` is a movie of n frames at 25 fps; anything else is
  a still (reports nothing);
- `PLAY` with a clip starts it; `PLAY` without one plays the background or
  resumes; `LOADBG ... AUTO` queues a clip that takes over when the one
  playing is `<transition duration>` frames from its end; `LOOP` loops;
  `LOAD` loads paused; `PAUSE`/`RESUME`; `STOP` ends the foreground; `CLEAR`
  a layer or channel.

Every 200 ms of the case (the client's `OscMonitorListener` batch) it reports
each playing movie: `.../foreground/file/clip` `[0, length]`,
`.../file/name` `[<clip>.mov]`, `.../file/time` `[time, length]` (frames
played / 25, as floats), and `/channel/N/framerate` `[25, 1]`, dispatched
through `OscSubscriptionRegistry` in the order of a `QMap` of the addresses,
as the listener does. A batch at the same millisecond as a step goes first.

## Case file

```
case <name>
units <DelayType> <DurationUnit>      Frames or Milliseconds
xml <the rundown file, one line>
at <ms> <action> <row>                play, stop, next, playnow, load, pause,
                                      clear, clearvideolayer, clearchannel, update
end <ms>
```

A row is its path of indexes from the top: `1` is the second top-level row,
`1.0` its first child.

## Transcript

```
case <name>
pre <server> <command>                read before the case began (expected: none)
do <ms> <action> <row>                a step, when it was taken
osc <ms> <address> f:<float>|s:<text>...   a dispatched OSC message
amcp <ms> <server> <command>          a command a server read
end <name>
```

Times are milliseconds from the start of the case. The rundown is opened and
given a second of the clock (the rows subscribe their OSC addresses from
zero timers) before the case starts.
