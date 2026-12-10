# Autoplay timeline oracle

The proof that the port plays a rundown with the original's timing: the
original rundown and `caspar-onair`'s `Player` play the same random rundowns
against the same servers and the same OSC, and the AMCP each server receives
is compared command for command, to the millisecond
(`crates/caspar-onair/tests/timeline_oracle.rs`, work item 205).

- `build.sh <casparcg-client> [--no-golden]` builds `autoplay_oracle` with the
  original's CMake (`hook.cmake` adds the target) and, unless `--no-golden`,
  writes `crates/caspar-onair/tests/golden/timeline.{cases,transcript,ORIGINAL_COMMIT}`
  and the edit matrix's `edits.{cases,transcript}`.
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
                                      clear, clearvideolayer, clearchannel, update,
                                      autoloop, autoloopoff (the row menu's switch)
end <ms>
```

A row is its path of indexes from the top: `1` is the second top-level row,
`1.0` its first child.

Two more steps take a server down and up again (work item 325): `at <ms>
down main|backup` closes every connection of that server, stops it
listening (an attempt is refused) and forgets what it played; `at <ms> up
main|backup` listens on the same port again, with nothing playing. The
client's own reconnect timer brings it back.

**Edits** (work item 324, `crates/caspar-onair/tests/timeline_oracle/edits.rs`):
the operator changing rows while they play. `<rows>` is one path or several
joined by commas (the first is current); each edit selects them first.

```
at <ms> set <row> <property> <value>  an Inspector field: channel, videolayer,
                                      delay, duration, target (the clip, as
                                      TargetChangedEvent), loop, autoPlay
at <ms> delete <rows>                 Delete (removeSelectedItems)
at <ms> group <rows>                  Ctrl+G
at <ms> ungroup <row>                 Ctrl+U
at <ms> into <row> / outof <row>      Ctrl+Right / Ctrl+Left
at <ms> copy <rows>                   Ctrl+C
at <ms> paste <row>                   Ctrl+V after that row
at <ms> pasteprops <rows>             Paste Item Properties
at <ms> undo / redo                   the rundown's undo stack
at <ms> reload                        Reload Rundown (the file as saved)
at <ms> close                         the tab closes: its widget is deleted
```

The rows the original moves are copies of the old ones (`cloneItem`), so
their timers die; the port keeps them. Those cases are held to a twin case
without the move (`KEPT` in `edits.rs`, `onair/moved-row-keeps-its-timers`).

## Transcript

```
case <name>
pre <server> <command>                read before the case began (expected: none)
do <ms> <action> <row>                a step, when it was taken
osc <ms> <address> f:<float>|s:<text>...   a dispatched OSC message
amcp <ms> <server> <command>          a command a server read
state <ms> main|backup up|down        the client saw that server's connection
                                      change (CasparDevice::connectionStateChanged)
end <name>
```

Times are milliseconds from the start of the case. The rundown is opened and
given a second of the clock (the rows subscribe their OSC addresses from
zero timers) before the case starts. `AUTOPLAY_ORACLE_TRACE=1` adds `trace`
lines (each autoplay event the rundown handles), which the test skips.

Each case runs in its own oracle process (four at a time), so nothing a case
left running (a timer, a queued autoplay) reaches the next one.

## What the comparison allows

- **Rows saved with Auto-Loop on.** The original arms them while it reads the
  file, so the rundown starts playing as it opens; the port does not
  (`opening_a_rundown_with_auto_loop_rows`). The generator writes every row
  with Auto-Loop off and switches it on with an `autoloop` step instead.
- **Reports of an earlier run** (issue #194). Where the server reports a
  file on a layer as further on than the time since its last command allows,
  the original takes it as the new run's and the port deliberately does not.
  A case that parts from the original after such a report is counted apart
  and listed, not failed; at most a fifth of a batch may be (about 5 % are).

## C++ behaviour this found

Kept in the port on purpose (`crates/caspar-onair/DIFFERENCES.md`):

- A looping group whose only child is a still stops that still on its
  second round; one whose only child is a movie restarts it once and then
  stops looping. The item widget writes its autoplay flags after the
  rundown's handler has set them.
- A movie row collects OSC from the moment the rundown opens, so its end of
  clip is seen one report (200 ms) after a fresh row would see it.

## Server restarts

`random_restarts_match_the_oracle` and the golden
`tests/golden/restart.{cases,transcript,ORIGINAL_COMMIT}` are random cases
with one or two outages of Studio A (and now and then of Backup) while the
rundown plays. The port's player is told what the original saw of each
connection (the `state` lines: every row's `executePlay` checks
`isConnected()`) and must send the same commands; `expected_states` checks
the original's `state` lines against the reconnect rule the port's
connection follows (one 5 s timer started with each attempt, never
restarted while it runs). A connect is counted at the oracle's next event
(at most 200 ms on), as it takes a moment of real time. What the original
does:

- the rundown's timers run on through the outage (AutoPlay hand-overs,
  Duration STOP, Auto-Loop, group loops, gateways); a command due while the
  server is down is not sent, and nothing is sent later to make up for it;
- after the reconnect the client asks only its usual connect questions and
  the rows carry on from where their timers are;
- a movie chain waiting for its clip's end over OSC waits on, as the
  restarted server (which forgot its layers here) reports nothing for that
  layer.
