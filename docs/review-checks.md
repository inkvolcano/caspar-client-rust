# Review checks: the bugs reviews kept finding, made compile or CI errors

The deep reviews of the rewrite kept finding three kinds of bug in the
window (caspar-ui and the panel crates). Items 321-323 turned each kind into
a check, so a new case fails CI instead of waiting for the next review.

| Kind of bug | Check | Where |
|---|---|---|
| An event or effect dropped by a `_ =>` arm | `clippy::wildcard_enum_match_arm` denied in every module that matches on one | `tools/ci/exhaustive-matches.py` (CI `review-checks`) |
| A row id of one tab used in another tab | `TabItem { tab, item }` for every id that outlives one tab's call | `crates/caspar-ui/src/tab_item.rs` (the compiler) |
| A blocking call on the UI thread | `disallowed-methods` in every UI crate's `clippy.toml` | CI clippy step; `tools/ci/ui-thread-calls.py` keeps the lists the same |

## 1. No dropped events (item 321)

Every module of caspar-ui and of the panel crates that matches on an event or
effect enum starts with

```rust
#![deny(clippy::wildcard_enum_match_arm)]
```

The watched enums are listed in `tools/ci/exhaustive-matches.py` (`WATCHED`):
caspar-rundown `Effect`, caspar-onair `Output`/`Event`/`WindowEvent`,
caspar-playout `ControlEffect`, caspar-rundown-tabs `Out`/`Changed`,
caspar-ops `OpsEvent`, the bus `Event`, `DeviceManagerEvent`, `DeviceEvent`,
and the panels' own events. The script fails when a module that has an arm
on one of them lacks the attribute.

In such a module, write every variant: handle it, or name it in an arm that
does nothing, with a comment that says why it is ignored there. A new
variant then fails to compile in each place that has to decide about it.

A match on a large outside enum that is not an event (egui keys and events,
`io::ErrorKind`, the menu `Command` dispatch, item kinds) uses `if let`
instead, or `#[allow(clippy::wildcard_enum_match_arm, reason = "...")]` on
the function; the script refuses an allow without a reason. Menu commands
are covered by the menu sweep test instead (`docs/method-parity`, item 200).

What the first pass found dropped, now fixed with tests:

- `ChannelCleared` (F10-F12, the Playout menu's clears) stopped only the
  clearing tab's loops; the other tabs and the Shotbox never heard it
  (`HostedPanels::channel_cleared_elsewhere`).
- `ItemFired`/`ItemStopped` never reached Simple Mode: no key ever lit
  (`OpsHost::tally`).
- `TemplatePlayed` never reached `SheetDataResolver::noteTemplatePlayed`.
- A looping Shotbox copy's countdown never reached the Activity panel.

## 2. Tab-scoped row ids (item 322)

`caspar_rundown::ItemId` names a row of one rundown, and every tab counts
its rows from 1. In caspar-ui, anything that outlives one call into one tab
(a field, a map key, a queued message, a value handed back to the window)
names a row with `caspar_ui::tab_item::TabItem`. A bare `ItemId` stays inside
one rundown's call, or inside a map that is itself keyed by tab
(`HashMap<TabId, HashMap<ItemId, _>>`). `TabItem::in_tab(tab)` is the way
back to a bare id, and gives `None` for another tab's row.

Using it now: `OpsPlayout` (Simple Mode, time triggers, invoke buttons),
Simple Mode tallies, frozen badges and their `FrozenOutputs` key, STOPPED
marks, movie progress, the gateway badge cache.

Not in caspar-ui, so still bare ids (left for their crates):

- caspar-panel-rundown `PanelState::flashes` and `play_counts` are keyed by
  the view's `ItemId` only, so a row of another tab with the same id can
  flash, or miss its flash, after a tab switch. They need `(TabId, ItemId)`.
- caspar-onair `Event`/`Output` carry a bare `ItemId`; the window keeps the
  tab beside them (`HostedPanels::onair_events`). A `TabItem` there would
  need caspar-onair to know tabs.
- Find in all rundowns (caspar-ops find/replace) keys results by tab index;
  item 318 (PR #285) changes it.

## 3. No blocking calls on the UI thread (item 323)

`crates/caspar-ui/clippy.toml` (the same file in every `caspar-panel-*`
crate) refuses calls that wait: DNS (`to_socket_addrs`), thread joins,
`sleep`, child processes (`wait`, `wait_with_output`, `Command::output`,
`status`), blocking channel receives, `block_on`, blocking sockets, the
synchronous rfd dialogs, and caspar-playout's waiting Shell Command calls.
Clippy's `disallowed_methods` lint is on by default and CI runs clippy with
`-D warnings`.

Move the work off the frame (a thread, tokio, `TrackedChild`, the async
file dialog) or, where waiting is the point, put
`#[allow(clippy::disallowed_methods, reason = "...")]` on the smallest item.
Tests and examples allow it for the whole file or test module.

Allowed today, each with its reason in the code:

- Native file dialogs (rundown open/save, Inspector file pickers, Settings
  folder/file pickers, server config, As-Run and run sheet export): PR #291
  moves them off the frame; drop the allows when it merges.
- `ndi_list` (NDI LIST on the server's AMCP port): runs on its own thread.
- Safe Start's message box: shown before the window exists, as `Main.cpp`.
- A Shell Command row with Wait for finish: blocks the window on purpose, as
  the original blocks its GUI thread.
- The Templates tab's `block_on`, on the thread it spawns.
- `build.rs`'s `git` call.

Limits: the lint sees only calls made in these crates. A call into another
crate that waits inside (as `ShellProcess::finish` once joined its reader)
is caught only when that crate's function is on the list; add such
functions to the list when a review finds one. A plain `Read::read` on a
pipe or socket cannot be told apart from a read of a file or a buffer, so
it is not on the list. The frame watchdog (item 268, PR #288) catches what
the list misses at run time: once it merges, a long frame in a test names
the panel or section it was in.

Change the list in `crates/caspar-ui/clippy.toml`, then run
`python3 tools/ci/ui-thread-calls.py --sync` to copy it to the panel crates.
