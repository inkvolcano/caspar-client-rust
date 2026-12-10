# Known issues in the C++ client

Bugs in the C++ client (`inkvolcano/casparcg-client`) that the Rust port found
while porting. Each note says where the bug is, what it does to a running
client, how to reproduce it against the C++ build, and what the Rust port does
instead. They are here so nick can decide which ones to also fix in the C++
client that is still in production. Nothing in the C++ repository was changed.

Line numbers are at commit `073ece6` (the commit the oracles compile), and
oscpack at `0d6ec378` (the client's submodule pin). "Oracle" means the
original code, compiled unmodified by a program under `oracle/`, showed the
behaviour.

Severity:

- **On-air**: can stop playout, kill the client or send the wrong thing to a
  server during a show.
- **Degraded**: a feature stops working until restart, or shows wrong data.
- **Minor**: wrong but rarely reached, or cosmetic.

## Summary

| # | Area | Severity | Bug | Reachable by |
|---|---|---|---|---|
| 1 | AMCP | On-air | After a `400 ERROR` reply the client never processes another reply from that server | any bad command |
| 2 | AMCP | Degraded | After a one-line failure (`404`, `501`...) the next reply is reported as that failure | any failed command |
| 3 | DB | Degraded | Fresh installs skip change scripts 240-262 and get the preview defaults that script 259 turned off | every new install |
| 4 | OSC | On-air | One UDP datagram hangs the OSC thread for ever at 100% CPU | anyone on the network |
| 5 | GPI | On-air | Client terminates if a GPI box goes away after reporting port counts | unplugging the box |
| 6 | DB | On-air | An unknown `GpiPort.Action` makes the client exit at startup | a database from another version, or a hand edit |
| 7 | Rundown | On-air | Commit item preview dereferences null when its server is unknown | a rundown from another machine |
| 8 | Rundown | Degraded | Grid item "clear" clears the item's own server once per shadow, never the shadows; null dereference if its server is unknown | shadow servers |
| 9 | OSC | Degraded | An OSC output message over 256 bytes ends the client | a long OSC path or string |
| 10 | Layout | Degraded | Same span panel in two columns: the window never finishes building | a layout setting |
| 11 | Layout | Degraded | Right span running into the end of the columns indexes past the list | a layout setting |
| 12 | GPI | Degraded | An I/O error in the first half second after opening means the box never connects until restart | a flaky serial adapter |
| 13 | AMCP | Degraded | A half-read line survives a reconnect and is glued to the new server's first reply | a server dropping mid-reply |
| 14 | AMCP | Degraded | Disconnect does not cancel the pending reconnect | Disconnect within 5 s of Connect |
| 15 | AMCP | Degraded | Malformed replies (bare `200`/`201`/`400`, `THUMBNAIL LIST` row with no size) index past the end | a non-standard server |
| 16 | AMCP | Degraded | `%1`..`%99` inside clip/template/file names are substituted | a file named like `50%2.mov` |
| 17 | Rundown | Minor | Clip and Crop items send the item's *duration* to shadow servers where the main server gets the transition duration | shadow servers |
| 18 | OSC | Minor | An unresolvable OSC output host sends to 0.0.0.0 | a typo in an OSC output |
| 19 | DB | Minor | Library queries paste server addresses into SQL text | an address containing `'` |
| 20 | DB | Minor | Upgrades from below 209 always fail (scripts 208 and 209 are broken) | very old databases only |
| 21 | Readiness | Minor | Check Before Going Live garbles a locked-channel message when the label contains `%1` | a label with `%` |
| 22 | Menu | Minor | Open Recent ignores any path containing "Clear" | a rundown named like that |
| 23 | GPI | Minor | `gpo_switch` reads an uninitialised state | not used by the client today |
| 24 | Rundown | Minor | Channel 0 in a rundown file indexes before the channel list | a hand-edited rundown |
| 25 | Layout | Minor | Span panels at equal positions are ordered by an unstable sort | a layout setting |
| 26 | AMCP | Kept | `loadStill` never sends `AUTO` | always (kept on purpose in the port too) |
| 27 | NDI | Minor | A runtime missing an expected function is called through a null pointer | an old or partial NDI runtime |
| 28 | DB | Minor | `getTypeByValue` always returns an empty name | no caller today |
| 29 | DB | Fixed | Releases 243-257 could not create a new database (fixed 2026-09-10) | first start of those builds |
| 30 | DB | Minor | Databases first made by releases 240-256 store up to 23 settings twice | databases from those builds |
| 31 | DB | Minor | The 2015 release at version 208 wrote no `DatabaseVersion` row | databases from that release only |

## 1. AMCP: the client goes deaf to a server after a `400` reply

- **Where:** `src/Caspar/CasparDevice.cpp:681-692` returns early for codes
  400 and up, so `resetDevice()` at line 853 never runs. The parser stays in
  `ExpectingTwoline` with two lines in `response`
  (`src/Caspar/AmcpDevice.cpp:246-252`), so every later line is appended and
  `count() == 2` is never true again.
- **Effect:** after one `400 ERROR`, nothing from that server reaches the
  client: no `CLS`/`TLS` (empty Library), no `INFO`, no `VERSION`, and even
  connection changes are reported as failures instead (they also go through
  `sendNotification`, which sees the stale code 400). Only a restart fixes it.
  The server still executes commands, so playout carries on, but the client's
  view of that server is frozen.
- **Reproduce:** with a fake server, `printf '400 ERROR\r\nFOO\r\n201 VERSION OK\r\n2.3.3\r\n' | nc -l 5250`,
  add `127.0.0.1:5250` as a server and connect: the version never appears. On
  a real server, send any unknown command (a Custom Command item with `BOGUS`)
  and then refresh the Library. The oracle shows it:
  `crates/caspar-amcp/tests/golden/replies.divergent`.
- **Fix in C++:** call `resetDevice()` before the `return` at line 691.
- **Rust:** resets after every reply.

## 2. AMCP: the reply after a one-line failure is mislabelled

- **Where:** same early return. For one-line failures (`404`, `501`...),
  `parseHeader` leaves the state at `ExpectingHeader` but `response` is never
  cleared, so the next reply's `response.at(0)` is the old failure line.
- **Effect:** after a `501 CLS FAILED`, the next reply is handed out with the
  failed line in front of it, so its first line (what `responseChanged` and
  the log show) is the old failure, and handlers that drop the header drop
  the failure line and read the real header as data.
- **Reproduce:** fake server sending `404 CINF ERROR\r\n201 VERSION OK\r\n2.3.3\r\n`.
  The oracle golden above has the transcript.
- **Fix in C++:** the same one-line `resetDevice()`.

## 3. DB: fresh installs get the defaults change script 259 removed

- **Where:** `src/Core/DatabaseManager.cpp:108-110` stamps a new database
  with `DATABASE_VERSION` (262) right after running `Schema.sql`, which itself
  says version 239 (`src/Core/Sql/Schema.sql:211`). So change scripts 240-262
  never run on a new install, although the comment at line 169 says they do.
- **Effect:** a new install differs from an upgraded one:
  - `PreviewLegacyMode=false`, `PreviewTemplates=true`,
    `PreviewAudioMeters=true` (`Schema.sql:170-173`). Script 259 turns these
    off because "one clip with no audio track took a venue's client down
    (build 222)". New installs still get that preview.
  - `PreviewShowStills`, `PreviewShowMovies`, `MeterPeakHold`,
    `MeterClipIndicator`, `RelayCheckInHeartbeat`, `ShowLegacyPanels`,
    `UpdateSource`, `UpdateToken` rows are missing. The code that reads them
    falls back to the same defaults, and saving inserts the row, so these are
    harmless today.
  - script 260's indexes `IX_Configuration_Name`, `IX_Library_DeviceId_Name`
    and `IX_Library_Name` are missing, so settings and Library lookups do full
    table scans on every new install.
- **Reproduce:** delete the client database, start the client, open
  Settings > Preview: legacy mode is off and templates are on. Without the
  client: build an SQLite database from `Schema.sql`, and another from
  `Schema.sql` plus scripts 240-262, and compare `Configuration`.
- **Fix in C++:** bring `Schema.sql` up to date for new installs, and add a
  `ChangeScript-263.sql` for databases that already exist: delete the
  duplicate rows from item 30 and make `IX_Configuration_Name` unique (in
  that order; see item 30), create the two Library indexes, insert the missing
  rows, and apply 259's preview defaults where the value is still the
  untouched `Schema.sql` default. It changes what is on disk, so it has to land in the C++
  client first and be copied byte for byte into `caspar-db`, so that a
  database stamped 263 means the same thing to both clients.
- **Rust:** `caspar-db` currently matches the C++ exactly
  (`crates/caspar-db/tests/compat.rs::a_new_database_skips_change_scripts_240_to_262`
  pins it). See `crates/caspar-db/COMPATIBILITY.md`.

## 4. OSC: one UDP datagram hangs all OSC input

- **Where:** oscpack `osc/OscReceivedElements.cpp:773-777`:
  `p += osc::OSC_SIZEOF_INT32 + elementSize` is 32-bit, so an element size of
  `0xFFFFFFFC` adds 0 and the loop never advances.
- **Effect:** the OSC receive thread spins at 100% of one core for ever. All
  OSC input (server monitoring on 6250, remote control on 3250, both on by
  default) is dead until restart. Anything that can send UDP to the client
  can do it.
- **Reproduce:**
  `python3 -c "import socket;socket.socket(2,2).sendto(b'#bundle\0'+b'\0'*8+b'\xff\xff\xff\xfc',('CLIENT_IP',6250))"`.
  The OSC oracle records it as `HANG`.
- **Fix in C++:** in oscpack, check `elementSize > (uint32)(end_ - p - 4)`
  before advancing (throw `MalformedBundleException`; the listeners already
  catch it).
- **Rust:** drops the datagram.

## 5. GPI: the client terminates when a GPI box goes away

- **Where:** `src/Gpi/gpio-client.cpp:381-382`. `disconnected()` calls
  `set_value(-1)` on promises already fulfilled at lines 574/579 when the box
  reported its port counts. Boost throws `promise_already_satisfied` on the IO
  thread, nothing catches it, and `std::terminate` ends the client.
- **Effect:** unplugging the GPI box (or a USB-serial hiccup) after it has
  connected kills the client.
- **Reproduce:** connect a GPI box, wait for it to answer `i?`/`o?`, unplug
  it. `oracle/gpi/run.sh` drives the original against a scripted box on a pty.
- **Fix in C++:** only `set_value` while the future is not ready, or wrap it
  in a `try`.
- **Rust:** keeps the known counts and reconnects.

## 6. DB: an unknown GPI action makes the client exit at startup

- **Where:** `src/Core/DatabaseManager.cpp:791` calls `Playout::fromString`,
  which throws `std::invalid_argument` for an unknown name
  (`src/Common/Playout.cpp:35`). It runs from `GpiManager.cpp:48` during
  startup with no `catch`.
- **Effect:** a `GpiPort` row whose `Action` this build does not know (a
  database touched by a newer build, a renamed action, a hand edit) makes the
  client exit at every start.
- **Reproduce:** `sqlite3 <db> "UPDATE GpiPort SET Action='Bogus' WHERE Id=1"`, start the client.
- **Fix in C++:** catch the exception in `getGpiPorts` and skip the row.
- **Rust:** skips the row and logs it.

## 7. Rundown: Commit item preview dereferences null

- **Where:** `src/Widgets/Rundown/RundownCommitWidget.cpp:316-334`.
  `deviceModel` is checked for null at 317, but the shadow loop uses
  `deviceModel->getPreviewChannel()` at 333 without the check. It also sends
  the item's server's preview channel to every shadow instead of each
  shadow's own.
- **Effect:** a Commit item whose server is not in the server list (rundown
  from another machine, renamed server) crashes the client on preview when
  any shadow server has a preview channel.
- **Reproduce:** add a shadow server with a preview channel, load a rundown
  with a Commit item on a server name that does not exist, preview it.
- **Fix in C++:** `if (deviceModel == NULL) return;` before the loop, and use
  `model.getPreviewChannel()`.
- **Rust (`caspar-playout`, in progress):** sends nothing to shadows when the
  item's server is unknown; keeps the "item's preview channel" behaviour.

## 8. Rundown: Grid item clears the wrong server

- **Where:** `src/Widgets/Rundown/RundownGridWidget.cpp:355-377`. Inside the
  shadow loop, line 375 calls `device->clearMixerVideolayer` (the item's own
  server) instead of `deviceShadow->`.
- **Effect:** shadow servers keep the grid after a clear; the item's own
  server is cleared once more per connected shadow. If the item's server is
  unknown (`device` null) and a shadow is connected, the client crashes.
- **Reproduce:** a Grid item with one shadow server, play, then Clear Video
  Layer: the shadow still shows the grid.
- **Fix in C++:** `deviceShadow->clearMixerVideolayer(...)`.
- **Rust (in progress):** keeps the C++ behaviour on purpose (what goes on
  air stays the same) but sends nothing when the server is unknown.

## 9. OSC: a long outgoing OSC message ends the client

- **Where:** `src/Osc/OscSender.cpp:19-38`. The packet is built in a 256 byte
  buffer; a longer one throws oscpack's `OutOfBufferMemoryException`, which
  nothing catches.
- **Effect:** an OSC Output item with a long path or string value kills the
  client when it fires.
- **Reproduce:** an OSC Output item with a 300 character string message.
- **Fix in C++:** a larger buffer and a `try`/`catch` around the stream.
- **Rust:** returns an error at exactly the same lengths and sends nothing.

## 10. Layout: a span panel in two columns hangs the window build

- **Where:** `src/Widgets/MainWindow.cpp:2226-2265`. A span entry is looked
  up by widget id; when the same id is in two columns, only its home column's
  cursor advances (`cursorPos[homeGC]++`), the other column keeps finding it,
  and the `while (true)` never ends.
- **Effect:** the client hangs while building the window, at every start
  until the layout setting is fixed in the database.
- **Reproduce:** put the same spanning panel in two side columns in the
  layout settings and restart.
- **Fix in C++:** advance the column the panel was found in.
- **Rust:** advances the column the panel was found in.

## 11. Layout: right span runs past the end of the columns

- **Where:** `src/Widgets/MainWindow.cpp:1728`: the leftward pass of a
  right span counts `i++` instead of `i--`.
- **Effect:** the panel covers its own column twice (grid wider than the
  group), and when the rightward pass stopped at the end of the list the loop
  reads `columns[columns.size()]`: undefined behaviour, a crash in practice.
- **Reproduce:** a span-right panel in the rightmost side column with a span
  count of 2 or more.
- **Fix in C++:** `i--`.
- **Rust:** walks left.

## 12. GPI: an early I/O error stops the box connecting for good

- **Where:** `src/Gpi/gpio-client.cpp:386-396, 611-645`. `disconnect()`
  returns early while `state == DISCONNECTED`, which is still the state before
  the first keep-alive is answered. A write error in that half second leaves
  `writing = true` and the port open, so nothing is written again.
- **Effect:** the box never connects until the client restarts.
- **Reproduce:** the GPI oracle's pty script can inject the error; with
  hardware, unplug the box within half a second of the client opening it.
- **Fix in C++:** close the port and schedule a reconnect in that state too.
- **Rust:** closes and retries.

## 13. AMCP: a half-read line survives a reconnect

- **Where:** `src/Caspar/AmcpDevice.cpp:134-140`. `fragments` and the UTF-8
  decoder are never reset on connect or disconnect.
- **Effect:** if the server drops mid-reply, the rest of that line is glued to
  the first reply of the next connection, so that reply is lost or misread.
- **Fix in C++:** clear `fragments` and recreate the decoder in
  `setConnected()`.
- **Rust:** fresh state per connection.

## 14. AMCP: Disconnect does not cancel the pending reconnect

- **Where:** `src/Caspar/AmcpDevice.cpp:60-70` does not stop
  `reconnectTimer` (started by `connectDevice` at line 39).
- **Effect:** Disconnect within five seconds of Connect, and the client
  reconnects anyway.
- **Fix in C++:** `if (reconnectTimer) reconnectTimer->stop();` in
  `disconnectDevice`.
- **Rust:** cancels it.

## 15. AMCP: malformed replies index past the end

- **Where:** `src/Caspar/AmcpDevice.cpp:232` reads `tokens.at(1)` for a bare
  `200`/`201`/`400`; `src/Caspar/CasparDevice.cpp:813-814` reads `.at(1)` of a
  `THUMBNAIL LIST` row with no size.
- **Effect:** Qt asserts in a debug build and reads out of bounds in release
  (the oracle crashes on these). Only a non-standard server or proxy sends
  them.
- **Fix in C++:** check `tokens.count()` before reading.
- **Rust:** skips the line.

## 16. AMCP: `%N` in names is substituted

- **Where:** every command built with chained `QString::arg`, e.g.
  `src/Caspar/CasparDevice.cpp:357-359`. Each `.arg()` re-scans the result,
  so a `%2` that came in with the clip name is replaced by a later argument.
- **Effect:** a still named `50%2 LOGO` is sent as
  `PLAY 1-15 "50MIX LOGO" 20 Linear RIGHT %7`, which plays the wrong file or
  nothing. Pinned in `crates/caspar-amcp/tests/golden/commands.divergent`.
- **Fix in C++:** the multi-argument `QString::arg(a, b, c...)` overload, which
  substitutes once.
- **Rust:** sends the name as written.

## 17. Rundown: shadows get the item's duration as transition time

- **Where:** `src/Widgets/Rundown/RundownClipWidget.cpp:335/346` and
  `RundownCropWidget.cpp:335/346, 362/376`: the item's server gets
  `getTransitionDuration()`, shadow servers get `getDuration()`.
- **Effect:** on shadow servers the clip/crop animates over a different time
  (or snaps when the duration is 0).
- **Fix in C++:** use `getTransitionDuration()` in the shadow calls.
- **Rust (in progress):** kept, so the on-air output stays the same until
  nick decides.

## 18. OSC: an unresolvable output host sends to 0.0.0.0

- **Where:** oscpack `ip/posix/NetworkingUtils.cpp:56` and
  `ip/win32/NetworkingUtils.cpp:87` return address 0 when `gethostbyname`
  fails.
- **Effect:** the message goes to 0.0.0.0 (this machine on Linux) with no
  error.
- **Fix in C++:** check the resolved address in `OscSender::send`.
- **Rust:** returns an error.

## 19. DB: server addresses pasted into SQL

- **Where:** `src/Core/DatabaseManager.cpp:1196, 1203, 1236, 1243, 1276, 1283`
  build `d.Address IN ('a', 'b')` by joining addresses into the query text.
- **Effect:** an address containing `'` breaks the query and the Library
  comes back empty. Only the operator can enter addresses, so it is a
  robustness bug, not a remote injection.
- **Fix in C++:** bind the addresses as parameters.
- **Rust:** bound parameters.

## 20. DB: change scripts 208 and 209 cannot apply

- **Where:** `src/Core/Sql/ChangeScript-208.sql` has four `DELETE` lines with
  no `;`, so they reach SQLite as one multi-statement query, which Qt's driver
  refuses. `ChangeScript-209.sql` renames `Chroma.Key`, which the schema does
  not have, and uses `MODIFY`, which SQLite does not support.
- **Effect:** a database older than 209 cannot be upgraded; the client
  `qFatal`s. Databases that old are unlikely to still exist.
- **Fix in C++:** add the semicolons, and make 209 a no-op on SQLite.
- **Rust:** kept as the C++ behaves (the oracle compares every upgrade path).

## 21. Readiness: locked-channel message garbled by `%1` in labels

- **Where:** `src/Common/ReadinessRules.h:89-90`, chained `QString::arg`.
- **Effect:** an item labelled `100% %1` shows a message with the channel and
  server in the wrong places.
- **Fix in C++:** multi-argument `arg`.
- **Rust:** writes the label as typed.

## 22. Menu: Open Recent ignores paths containing "Clear"

- **Where:** `src/Widgets/MainWindow.cpp:634` tells the Clear Menu entry
  apart by `text().contains("Clear")`.
- **Effect:** `Clear weather.xml` in the recent list does nothing when
  clicked.
- **Fix in C++:** compare the action pointer, or use `setData`.
- **Rust:** compares the entry.

## 23. GPI: `gpo_switch` state is never stored

- **Where:** `src/Gpi/gpio-client.cpp:167-214`. `set()` never assigns
  `current_state_`, so `get()`, `toggle()` and the re-send on reconnect read
  an uninitialised member.
- **Effect:** none today: `GpiDevice` uses only pulse outputs.
- **Fix in C++:** assign `current_state_ = state` in `set()`.

## 24. Rundown: channel 0 indexes before the list

- **Where:** 34 places in `src/Widgets/Rundown/*.cpp`, e.g.
  `RundownCommitWidget.cpp:258-266`, check `channel > channelFormats.count()`
  but not `channel < 1` before `channelFormats[channel - 1]`.
- **Effect:** the Inspector's channel box starts at 1, so only a hand-edited
  rundown with channel 0 reaches it; then it is an out-of-range read.
- **Rust:** treats it like a channel past the end and schedules nothing.

## 25. Layout: unstable sort of span panels

- **Where:** `src/Widgets/MainWindow.cpp:2045` uses `std::sort` on entries
  that can compare equal.
- **Effect:** span panels at the same position in different columns can swap
  between runs.
- **Fix in C++:** `std::stable_sort`.

## 26. AMCP: `loadStill` never sends `AUTO` (kept)

- **Where:** `src/Caspar/CasparDevice.cpp:362-369`: seven placeholders, eight
  arguments, so Qt drops the `AUTO`.
- **Effect:** a still loaded in the background with Auto ticked never plays
  automatically. Fixing it changes what goes on air, so both the C++ and the
  port keep it until nick decides.

## 27. NDI: missing runtime functions called through null

- **Where:** `src/Ndi/NdiManager.cpp:185-200` only checks that the
  `NDIlib_v5` table exists, not the functions in it.
- **Effect:** an older or partial runtime with a null slot crashes on first
  use.
- **Rust:** refuses such a runtime at load.

## 28. DB: `getTypeByValue` returns an empty name

- **Where:** `src/Core/DatabaseManager.cpp:865-880` selects only `t.Id` and
  reads `value(1)`.
- **Effect:** none today; nothing calls it.

## 29. DB: releases 243-257 could not create a new database (fixed)

- **Where:** those releases' `Schema.sql` had a comment containing `;`
  (`-- Empty means every pack the relay carries; a list means ...`). The
  split on `;` in `createDatabase()` made a piece that is only a comment, Qt
  refuses it ("No query") and the client `qFatal`s.
- **Effect:** on a machine with no database, those builds exited on first
  start. Fixed in the C++ on 2026-09-10 (`1a96642b`). Venues that installed one
  of them got their database from another release.
- **Reproduce:** check out any release from 243 to 257, delete the database,
  start the client. `oracle/db/` (PR #30) builds each release's schema.
- **Fix in C++:** done. Keeping it fixed: the port's
  `no_statement_is_only_a_comment` test checks every script; the C++ has no
  such check.

## 30. DB: settings stored twice

- **Where:** `Configuration.Name` has no unique index
  (`src/Core/Sql/Schema.sql:2`), so the `INSERT OR IGNORE INTO Configuration`
  in change scripts 229-255 never ignores anything. Script 260's
  `IX_Configuration_Name` is not unique either.
- **Effect:** a database first made by a release from 240 to 256 and upgraded
  since holds a second row for each setting the scripts add that its
  `Schema.sql` already had: up to 23 names, such as `AutoSaveMinutes` and
  `PreviewLegacyMode`. Both rows always hold the same value, because
  `updateConfiguration` updates by name, so nothing visible goes wrong today;
  `getConfigurationByName` returns the first and `getAllConfigurations` the
  last, so it would show as soon as the two ever differed.
- **Reproduce:** `SELECT Name, COUNT(*) FROM Configuration GROUP BY Name HAVING COUNT(*) > 1`
  on a venue database that started on one of those releases.
- **Fix in C++:** in `ChangeScript-263.sql` (see item 3), in this order:
  1. `DELETE FROM Configuration WHERE Id NOT IN (SELECT MIN(Id) FROM Configuration GROUP BY Name);`
     (keeps the row `getConfigurationByName` already answers with);
  2. `DROP INDEX IF EXISTS IX_Configuration_Name;` (a database that ran
     script 260 has it as a non-unique index, and `CREATE ... IF NOT EXISTS`
     would silently keep that one);
  3. `CREATE UNIQUE INDEX IX_Configuration_Name ON Configuration (Name);`.

  `caspar-db` has to copy the script byte for byte.
- **Rust:** matches the C++.

## 31. DB: the 2015 release at version 208 wrote no version row

- **Where:** that release's `Schema.sql` did not insert `DatabaseVersion`.
- **Effect:** its databases read as version 0 and the upgrade stops at
  script 208 (`qFatal`). Together with item 20, no database from 208 or older
  can be upgraded; every release from 209 on upgrades cleanly to 262.
- **Fix in C++:** probably not worth it; databases that old are unlikely to
  still be in use.

## Kept up to date

Add a note here whenever a crate's deliberate differences (in its
`DIFFERENCES.md` or `PORTING.md`) or an oracle reveals a new C++ bug.
