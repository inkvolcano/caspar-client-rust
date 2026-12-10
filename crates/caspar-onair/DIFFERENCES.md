# caspar-onair: differences from the original

`caspar-onair` is the layer that makes a rundown item reach a server. The
original has no such layer: each item widget calls its devices and owns its
timers. See `src/lib.rs` for how the pieces map.

## Deliberate differences

- **An Auto-Loop starts when the item is played, not when the rundown is
  opened.** In the original, reading a group (or movie, still or template)
  with Auto-Loop on calls its `autoLoopChanged(true)` slot, which starts the
  loop's countdown: the moment the rundown is opened, the item starts playing
  to air by itself, again and again, before anyone presses Play
  (`docs/known-issues-in-cpp-client.md` #55, captured from the C++ app in
  item 221). The port starts the loop on Play only. Waiting for nick's
  decision (keep, or match the original). <!-- difference: onair/auto-loop-starts-when-item-played -->
  (`docs/known-issues-in-cpp-client.md` #56, captured from the C++ app in
  item 221). The port starts the loop on Play only. nick
  chose to keep this (2026-12-10).

- **The Auto-Loop ticks exactly once a second.** `AutoLoopController`'s 1 Hz
  timer is a default (coarse) `QTimer`, which Qt lets run up to 5% off so it
  can share wake-ups: on the oracle's run a two second loop fired after
  1900 ms, 1950 ms or 2000 ms depending on where in the second it was
  started. The port counts 1000 ms per tick. The Delay and Duration timers
  (`ItemScheduler`) are precise timers in the original and are matched to the
  millisecond. <!-- difference: onair/auto-loop-ticks-exactly-once-second -->
- **A rundown plays on its own task, not on the window's thread.** The
  original's timers are served by the GUI event loop, so a slow repaint or a
  modal dialog delays a scheduled play. Here the timers of a rundown are
  served by a tokio task and are not held up by drawing. The order of
  commands is unchanged: they are decided and written under one lock. <!-- difference: onair/rundown-plays-own-task-not-window -->

- **A panic in the engine does not stop the rundown.** In the original a
  crash in an item's timer slot ends the client. Here each timer runs under
  `caspar_log::crash::catch` (`Engine::poll_with`): one that panics sends
  nothing of what it decided, its item is dropped with all its timers (it
  starts fresh the next time it is executed), it comes out as
  `Output::TimerFailed` / `Event::Fault`, and every other timer runs when
  due. Each output the player acts on (`Player::handle`) and each server
  write (`OnAir`'s deliver) is caught the same way, and the timer task
  catches whatever is left, so it never ends. A hand-over that failed is
  lost: an autoplay chain stops on the item that was playing, as if Stop
  had been pressed on the rest. Tests: `tests/recovery.rs`,
  `tests/recovery_onair.rs`. <!-- difference: onair/panic-engine-does-not-stop-rundown -->
- **A report of an earlier run does not move the AutoPlay chain** (issue #194).
  `RundownMovieWidget::updateOscWidget` takes any complete set for the item's file as the
  current run's, so batches of an earlier run of the same file on that layer, still on their
  way or read in the same pass as the new `PLAY`, could fire the start report and then the
  end-of-clip hand-over at once. The engine notes when each run starts (`Movie::runs`, counted
  by `executePlay` and `executeNext`) and acts on a set for AutoPlay only when the clip has not
  played longer than it has been since then, with half a second and 1 % of slack
  (`osc::from_this_run`). The time played is counted from the in point, as `file/time` counts from
  the start of the file: `file/clip`'s in point, or the Seek sent with the file (`Movie::sent_seek`; a negative Seek counts as 0) before the run's first
  `file/clip` and from a server that sends none. Such a set still shows as progress. A new run also starts the
  half-collected set afresh, where the widget's `FileModel` kept the last run's values.
  `tests/autoplay_handover.rs` pins it. <!-- difference: onair/report-earlier-run-does-not-move -->
- **Frozen clips follow the item's own file.** `RundownMovieWidget::timeSubscriptionReceived` counts
  every time message on the item's layer, whatever file is playing there, so a row whose clip was
  replaced by another file on the same layer is neither flagged nor cleared by its own clip. The
  engine counts a time only while the layer's last name message names the item's file
  (`osc::names_file`, the same rule the movie's progress and autoplay use), and another file taking
  the layer clears the row's FROZEN state. <!-- difference: onair/frozen-clips-follow-item-s-own -->
- **The frame rate is the server's fraction.** `RundownMovieWidget::fpsSubscriptionReceived` reads
  only the first value of `/channel/N/framerate`, which a 2.x server sends as
  `[numerator * field_count, denominator]`. On a 59.94 channel that is 60000, so the end-of-clip
  AutoPlay window ("two frames before the end") is 33 µs and the next item waits for the clip's
  last report. The port divides by the second value when there is one (`osc::frames_per_second`,
  also used by the window's movie rows and caspar-soak). 50 and 25 fps channels read the same as
  before. C++ known issue 53. <!-- difference: onair/frame-rate-server-s-fraction -->

- **Opening a rundown does not start Auto-Loop rows.** The original arms
  a row's Auto-Loop while it reads the row from the file (`autoLoopChanged`
  is emitted from `readProperties`), so a rundown saved with Auto-Loop on
  starts playing those rows as soon as it is opened. The port opens it
  quietly; Auto-Loop runs once the operator switches it on or plays the
  row. Undo and Redo read every row again from the snapshot, so in the
  original a looping row loops on after an undo (counting afresh), and here
  it stops with the rest of the rundown's timers (`edit-loop-undo-delete` in
  the edit matrix). Tests: `opening_a_rundown_with_auto_loop_rows` and
  `golden_edits_match_the_original` in `tests/timeline_oracle.rs`. <!-- difference: onair/autoloop-on-open -->
- **A row moved while on air keeps its timers.** The original moves a row
  (Move Into Group, Move Out of Group, Group, Ungroup) by building a new
  widget from a copy of it and deleting the old one, so a still or template
  moved while it waits for its Duration STOP stays on air for good, a delayed
  command never goes out, an Auto-Loop countdown starts again, and every
  playing movie that is moved sends `CALL <channel>-<layer> LOOP <its Loop>`.
  The port moves the row itself: its timers run on as if it had not moved,
  and nothing is sent. What a move changes in both (an autoplay group that is
  ungrouped stops handing over, a movie moved out of a playing group is
  played again after it) is the same. C++ known issue 63. Test:
  `golden_edits_match_the_original` (`timeline_oracle/edits.rs`, `KEPT`). <!-- difference: onair/moved-row-keeps-its-timers -->
- **Paste Item Properties and the Inspector act on what changed.** Pasting
  properties onto a playing movie reads the copy into its command, and the
  Inspector's Loop box sets Loop on every selected movie
  (`InspectorSelection::apply`); the command's setters signal even when a
  value stays the same, so the original sends `CALL ... LOOP` with an
  unchanged Loop (for each playing row, the Inspector's row first, then in
  selection order) and starts the row's Auto-Loop countdown again. The port
  sends the CALL only for rows whose Loop changed (in row order) and keeps
  the countdown. Test:
  `golden_edits_match_the_original` (`edit-loop-paste-props`). <!-- difference: onair/paste-properties-acts-on-changes -->

- **A running Auto-Loop is not started over by switching it on again.**
  Enable Auto-Loop over a selection, or a multi-row Inspector tick, sets
  the switch of every row, and the C++ widget answers each `autoLoopChanged(true)`
  with `restartCountdown`, so a row whose loop was already counting down had
  its next fire pushed back by up to a whole delay. Here `Player` leaves a
  countdown that is running alone; a row whose box is ticked but whose loop
  is stopped (after Stop, Clear, or opened from a file) starts it, as in the
  C++. `Engine::set_auto_loop` itself restarts like the original (the
  `timer_order` golden). <!-- difference: onair/running-auto-loop-not-restarted -->

## Original behaviour kept on purpose

- **Editing a row on air** (work item 324, `tests/timeline_oracle/edits.rs`,
  69 cases against the original's widgets): a pending Duration STOP, delayed
  command, Auto-Loop restart or AutoPlay hand-over reads the row as it is
  when it fires, so a layer, channel or clip changed in between is where the
  STOP or the replay goes; a Duration changed after Play does not move the
  STOP already timed; switching a playing movie's Loop sends
  `CALL <channel>-<layer> LOOP` at once (`Engine::loop_changed`); a playing
  movie given another clip no longer hands over at the end of the clip on
  air (its file is not the row's any more); deleting a row, deleting its
  group, closing its tab, reloading the rundown and Undo/Redo (which rebuild
  every row) drop every pending timer of the rows they take away, and the
  rows that come back are not playing. Test: `golden_edits_match_the_original`. <!-- difference: onair/editing-on-air-matches -->
- **A delay of 0 is not "now".** Play on an item with no delay starts a
  zero-interval timer; the command goes out on the next pass of the event
  loop, after every other item the same key press reached has been
  scheduled. `Player::execute` therefore returns no command for it and the
  next `poll` does. Play Now, and Play on a movie with AutoPlay, send inside
  the call. <!-- difference: onair/delay-0-not-now -->
- **Timers due at the same moment fire in the order they were started**, and
  starting a timer again moves it behind the others
  (`tests/golden/timers.golden`). <!-- difference: onair/timers-due-same-moment-fire-order -->
- **A timer started by another timer's slot waits for the next pass of the
  event loop**, even with nothing to wait for: when a still's Duration ends
  and autoplay schedules the next item, timers that were already due are
  served first. `Engine::poll` is one pass; `OnAir` runs the next at once. <!-- difference: onair/timer-started-another-timer-s-slot -->
- **A stop is due Delay + Duration after the item was scheduled**, not
  Duration after it actually played. <!-- difference: onair/stop-due-delay-duration-after-item -->
- **The scheduler reads `DelayType` and `DurationUnit` when it is called**,
  not what the item passes it, so the two units are independent and a
  change of setting does not move a timer that is already running. <!-- difference: onair/scheduler-reads-delaytype-durationunit-when-called -->
- **Frames are converted at the channel's rate truncated to a whole
  number** (29.97 is 29), and with no rate at all a delay in frames is 0. <!-- difference: onair/frames-converted-channel-s-rate-truncated -->
- **Every command is offered to every shadow** whether or not the item's
  own server is connected, and a server that is its own shadow gets it
  twice. <!-- difference: onair/every-command-offered-every-shadow -->
- **Servers and settings are read again for every command and every
  timer.** A shadow that connects between an item's play and its stop gets
  the stop. <!-- difference: onair/servers-settings-read-again-every-command -->
- **A stop from the Duration timer does not end an Auto-Loop**; only the
  operator's Stop, a Clear, Stop All Auto-Loops, or a Clear Output on the
  item's channel does. <!-- difference: onair/stop-from-duration-timer-does-not -->
- **`clearDelayedCommands` differs per item type** (see
  `caspar-playout/src/clear_delayed.rs`): a movie keeps its autoplay flags,
  a template keeps its hand-over, a solid colour keeps "playing". In the
  original it is only ever called by the Shotbox when a row is removed;
  `EventManager::fireClearDelayedCommands` has no caller and
  `RundownTreeWidget::clearDelayedCommands` walks an item that is never
  set. <!-- difference: onair/cleardelayedcommands-differs-per-item-type -->

- **A removed row sends no "loop ended" event.** Destroying an item widget
  whose Auto-Loop is running leaves its row in the Activity panel showing
  the last countdown; `Engine::remove` sends nothing either. <!-- difference: onair/removed-row-sends-no-loop-ended -->

- **A movie row follows its OSC from the moment the rundown is open**, not
  from its first play: the widget stores time, clip and frame rate for any
  file on its layer, and which report completes a set depends on that
  history, so the end of a clip is seen one report (200 ms) later than a
  fresh start would see it. `Playout::movie_osc` takes the row on before
  the first message. Test: `tests/timeline_oracle.rs`. <!-- difference: onair/movie-osc-followed-from-open -->
- **An item writes its own autoplay flags after the rundown's handler.**
  The widget sets them once the handler returns (`AfterAutoPlay`), overwriting what the handler set
  for the same item. So a looping group whose only child is a still stops
  that still on its second round, and one whose only child is a movie
  restarts it once and then stops looping; both happen in the original.
  Test: `tests/timeline_oracle.rs`. <!-- difference: onair/autoplay-flags-written-after-handler -->
- **A timer's slot runs to its end before the next timer of the same pass**:
  a group's Auto-Loop tick plays its children, which restarts their own
  Auto-Loop timers, so a child tick due at the same millisecond does not
  fire. `Playout::poll` acts on each timer's outputs before taking the next
  (`Engine::fire_one`). Test: `tests/timeline_oracle.rs`. <!-- difference: onair/slot-runs-to-end-before-next-timer -->

## Gateways across tabs

- **Order of the other tab's commands.** In the original the cross-tab
  signals (`requestCrossTabGateway`, `requestCrossTabGatewayRelay`) are
  direct connections, so the other tab plays inside the call that emitted
  them. `TabsPlayout` lets the emitting tab finish its call first. The
  rundown emits a cross-tab gateway as the last thing it does for that
  action, so nothing is sent between the two in either client and the
  commands reach the servers in the same order. <!-- difference: onair/order-other-tab-s-commands -->
- **Endless chains are cut.** Two autoplay gateways whose exits lead into
  each other's tab with nothing playable between them recurse in the
  original until the stack runs out; `TabsPlayout` stops after 32 rounds
  (and `Workspace::pump` after its own bound) and logs a warning. <!-- difference: onair/endless-chains-cut -->
- **The row flash.** A gateway widget's `executeCommand` only flashes the
  row when it is active (its `animation`), which is the rundown panel's to
  draw; nothing is sent, here or there. <!-- difference: onair/row-flash -->

## Done by the layers above

What this crate hands on, and where it is done now.

- **The command type.** `PlayoutSource` is implemented for the real
  `caspar_commands::Command` in `src/from_commands.rs` (item 28); this
  crate's tests use their own command type. <!-- difference: onair/command-type -->
- **OSC subscriptions.** `osc::filters` gives the four addresses a movie
  listens to and `Player::movie_osc` takes the values. The window's
  `OnAirHost` (`caspar-ui/src/onair_host.rs`) subscribes them in the
  `OscSubscriptionRegistry` for each movie row's server, channel and layer. <!-- difference: onair/osc-subscriptions -->
- **What control items ask for besides AMCP** (GPO pulse, OSC out, HTTP,
  programs, key presses, Go To Top/Bottom) comes out as
  `Event::Item(Output::Control { .. })`; `OnAirHost` carries it out. Stop
  All Auto-Loops is carried out here for this rundown and passed on for the
  others, which the window stops in every tab and the Shotbox. <!-- difference: onair/what-control-items-ask-besides-amcp -->
- **Events for the panels** (activity, countdown, playback progress, the
  still's progress bar, status bar lines) come out as `Event`s, which the
  window's `HostedPanels` (`caspar-ui/src/hosted.rs`) hands to the panels. <!-- difference: onair/events-panels -->
- **Cross-tab autoplay and gateways**: `Player` and `Playout` pass
  `Effect::CrossTabGateway*` on untouched. `gateway::TabsPlayout` (item 139)
  answers them with one `Playout` per tab of a
  `caspar_rundown_tabs::Workspace` (used by `caspar-e2e`'s gateway tests).
  The window does the same without it: each tab has its own `OnAirHost`,
  and `HostedPanels::played` hands the cross-tab effects to the window's
  `Workspace`, which executes them in the other tab at its next pump, where
  that tab's own player plays them. <!-- difference: onair/cross-tab-autoplay-gateways -->
  is the layer that answers them: one `Playout` per tab of a
  `caspar_rundown_tabs::Workspace`, which finds the other tab; what that
  tab then plays goes through its own `Playout`. The window (caspar-ui)
  keeps a player of its own per tab, which also carries movie OSC, the panic
  guard and the run sheet's feed, and runs the same loop over those
  (`HostedPanels::follow_gateways`); its tests (`gateway_parity.rs`) check
  it against `TabsPlayout` for every cross-tab case. <!-- difference: onair/cross-tab-autoplay-gateways -->

- **A report of an earlier run does not move the AutoPlay chain** (issue #194).
  `RundownMovieWidget::updateOscWidget` takes any complete set for the item's file as the
  current run's, so batches of an earlier run of the same file on that layer, still on their
  way or read in the same pass as the new `PLAY`, could fire the start report and then the
  end-of-clip hand-over at once. The engine notes when each run starts (`Movie::runs`, counted
  by `executePlay` and `executeNext`) and acts on a set for AutoPlay only when the clip has not
  played longer than it has been since then, with half a second and 1 % of slack
  (`osc::from_this_run`). The time played is counted from the in point, as `file/time` counts from
  the start of the file: `file/clip`'s in point, or the Seek sent with the file (`Movie::sent_seek`; a negative Seek counts as 0) before the run's first
  `file/clip` and from a server that sends none. Such a set still shows as progress. The half-collected set is kept across runs, as the
  widget's `FileModel` keeps it, so reports fire in the same batch as in the original. A set
  whose time came while the layer named another file (the clip before, until this file's name
  arrives in the same batch) is not of an earlier run of this file and moves the chain as in
  the original. `tests/autoplay_handover.rs` pins it; `tests/timeline_oracle.rs` excuses a
  case that parts from the original after such a report, and only then. <!-- difference: onair/report-earlier-run-does-not-move -->

## The oracle

`oracle/caspar-onair/build.sh <casparcg-client>` compiles the original
`ItemScheduler.cpp` and `AutoLoopController.cpp` (with `DatabaseManager` and
`EventManager` replaced by two small headers) and runs them on real
`QTimer`s through `tests/golden/timers.cases`. `tests/timer_order.rs` runs
the same scenarios on the engine with a counted clock. It needs only
`qt6-base-dev` and takes about half a minute, because the timers are real.
