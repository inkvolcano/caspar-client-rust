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
| 29 | Rundown | Degraded | Each edit to a linked clone duplicates the template data / HTTP key-value rows of its siblings | clone groups with Template, HTTP GET or HTTP POST items |
| 30 | Rundown | Minor | A carriage return inside a saved value is lost the next time the file opens | a value containing `&#13;` or a pasted CR |
| 31 | Server config | Minor | Saving a server config turns tabs and line breaks written as `&#9;`/`&#10;`/`&#13;` in attribute values (and `&#13;` in text) into spaces or line feeds | a hand-edited config |
| 32 | Server config | Minor | Saving a server config that uses a namespace prefix writes a file that no longer opens | a config with `xmlns:` declarations |
| 35 | Updater | Degraded | Update, Put Back and Restart scripts cannot find a client, download or profile under a non-ASCII folder name | a user name such as Jürgen, or a show folder in another script |
| 37 | Updater | Degraded | `%`, `&` or `'` in the installation, download or profile path breaks the update scripts | a folder such as `100% Show` or `O'Brien` |
| 38 | Rundown | Minor | A rundown named close to the 255-character limit never gets a recovery copy | a very long rundown name |
| 36 | Packaging | Minor | CasparCG Template Push is in no release package, though the docs say it sits beside the client | every release |
| 33 | DB | On-air | A damaged database, or one another program has locked, closes the client at startup with only a log line, and the next start offers Safe Start, which does not help | a disk error, a copy taken mid-write, two clients started on one file |
| 34 | Rundown | On-air | On a full disk, File > Save marks the rundown saved and leaves an empty file, and auto-save replaces the last good recovery copy with an empty one | a full disk or quota |
| 40 | DB | Minor | Reopening a rundown already in Open Recent logs a critical SQL error every time | daily use: any recent rundown opened again |
| 45 | Time triggers | On-air | In the repeated autumn hour a "Fire at" time fires twice, an hour apart, or once, depending on hidden C library state | a Fire at time inside the hour the clock shows twice |
| 46 | Time triggers | Degraded | A "Fire at" time inside the skipped spring hour does not fire that night | a Fire at time inside the hour the clock skips |
| 47 | Versions | Minor | Rundown versions saved in the repeated autumn hour are ordered by wall clock, so Keep N can delete the version just saved | saves in the hour the clock shows twice |
| 51 | Activity | Minor | "No Activity" stays on screen above the rows that are playing | playing anything after a start or a clear |
| 52 | Duration | Degraded | The Duration (iNews) counter never counts down; its total reads `:00` | any item with a duration |
| 53 | OSC | Degraded | On 59.94/29.97 channels the frame rate is read as 60000/30000, so end-of-clip AutoPlay waits for the clip's last report | any AutoPlay chain after a clip on a 59.94 or 29.97 channel |
| 66 | Inspector | On-air | After Edit > Undo or Redo the Inspector keeps the deleted item; the next edit in it writes freed memory and usually closes the client | an Inspector edit right after an undo, without clicking the row first |
| 67 | Inspector | Minor | Selecting a Crop item can move its Left crop one pixel to the left (and rewrites it) | a Crop item opened from a file or brought back by undo |
| 59 | DB | Degraded | A new database has no `DurationUnit` row: rows show a Duration in frames that plays in milliseconds | every new install, until the unit is chosen once |
| 103 | Clock | Minor | The clocks change up to a second after the real second, and now and then skip or repeat a second | always |
| 65 | Rundown | Degraded | A 2,000-item rundown takes 1.27 GB and 17-41 s to open; under full OSC an arrow key takes 216 ms to show, one in four over a second | large shows (many rows, many servers sending OSC) |
| 66 | Recovery | Degraded | After a crash with ten rundowns open, the tenth recovered rundown is read over the ninth and the copies are deleted | ten tabs open at a crash |
| 67 | Auto-save | Degraded | Every auto-save holds the window 430-500 ms with nine 2,000-item rundowns, even when nothing changed | large shows with auto-save on |
| 55 | Auto-Loop | On-air | An item with Auto-Loop on starts looping to air as soon as the rundown is opened, before Play | opening any rundown with an Auto-Loop movie, still, template or group |
| 68 | AMCP | Degraded | A refused `VERSION` makes the client save the server with two channels, channel 1's format `INFO` | a server that refuses `VERSION` |
| 69 | AMCP | Minor | A refused listing turns the next listing's header into an item (a `CLS` refusal adds a template named `200 TLS OK`), and a refused `DATA LIST` never shows on the Server Status line | a server with a stale `_media` cache, or one refusing a listing |
| 71 | Shadow | On-air | Route Video Layer sends shadow servers `PLAY <layer>-<layer>` on Play after Load | any loaded Route Video Layer row with a shadow server |
| 73 | Preview | On-air | With PVW on, an auto-play group plays its later rows on program, and Stop leaves them there | F2 on an auto-play group in preview mode |
| 74 | Preview | On-air | Load on the preview channel, then Play, sends a bare `PLAY` to an empty program layer | Shift+F3 then F2 on a media row |
| 78 | Network | Degraded | On Linux with `http_proxy` set, server connections are tunnelled through the web proxy and usually never connect | a proxy in the environment |
| 79 | Rundown | Degraded | A clock set back while a clip plays hides its frozen-clip alarm | NTP correction, setting the time |
| 75 | Rundown | Degraded | A movie row never shows its time display (in point, time, out point, bar): it is laid out at zero width | every movie that plays |
| 76 | Rundown | Minor | Output and control rows show channel badge 1-10 (or layer 10) until first deselected | opening any rundown with those rows |
| 77 | Rundown | Minor | A linked clone keeps showing its old notes and bank badge after it was synced | linked clones that differ, e.g. after open |
| 95 | Rundown | On-air | Ctrl+Left on a group inside a group (with rows) crashes the client | moving an inner group out |
| 96 | Rundown | On-air | Delete, Ctrl+X or a drag with a group and a row inside it both selected crashes the client | Ctrl+clicking a group and one of its rows |
| 97 | Rundown | Degraded | Ctrl+Up/Down on a group empties every group inside it | moving a group that holds a group |
| 99 | Layout | Minor | The Audio Levels loudness readout is cut to "LO"/"LU" in a column under 392 px | Audio Levels in a narrow side column, with a server |
| 107 | DB | Fixed | Releases 243-257 could not create a new database (fixed 2026-09-10) | first start of those builds |
| 108 | DB | Minor | Databases first made by releases 240-256 store up to 23 settings twice | databases from those builds |
| 109 | DB | Minor | The 2015 release at version 208 wrote no `DatabaseVersion` row | databases from that release only |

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
  duplicate rows from item 108 and make `IX_Configuration_Name` unique (in
  that order; see item 108), create the two Library indexes, insert the missing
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
- **Decided (Q4b, fix both):** the Rust client clears the grid's layers on
  every connected server, shadows included, also when the item's server is
  unknown. `oracle/decided_fixes/apply.py` holds the C++ fix (the oracles build with it).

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
- **Decided (Q4a, fix both):** the Rust client sends shadows the transition
  duration. Commit's Preview, which sent every shadow the main server's
  preview channel (`RundownCommitWidget::executePlayPreview`), is fixed with
  it (Q4c). `oracle/decided_fixes/apply.py` holds the C++ fix (the oracles build with it).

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

## 29. Rundown: clone sync duplicates template data and HTTP rows

- **Where:** `src/Core/Commands/TemplateCommand.cpp`, `HttpGetCommand.cpp` and
  `HttpPostCommand.cpp` `readProperties` append each `<templatedata>` /
  `<httpdata>` row to the models they already hold (`push_back`, no clear).
  `src/Core/CloneGroupRegistry.cpp:76-98` syncs a clone group by writing the
  edited command and calling `readProperties` on each sibling.
- **Effect:** every edit to a linked Template clone adds another copy of all
  its template data rows to the other members, so after a few edits a clone
  sends the same `<componentData>` fields several times; HTTP items send their
  key/value pairs several times. Opening, pasting or undoing also triggers it:
  every row read with a clone group id queues a sync of its group
  (`RundownWidgetHelper::setupCloneSupport` hooks `propertyChanged` before
  `readProperties` runs), so opening a rundown with two linked Template clones
  holding one data row each leaves them with three and two rows
  (`oracle/clone_sync`, case `opening-two-template-clones`).
- **Decided (Q2a, fix both):** reading `<templatedata>` / `<httpdata>` now
  replaces the rows a command has (caspar-commands DIFFERENCES.md), so a sync
  no longer repeats them; Paste Item Properties with data gets the source's
  rows instead of both. Rundowns already saved with copies keep them until
  edited. `oracle/decided_fixes/apply.py` holds the C++ fix (the oracles build with it).

## 30. Rundown: a carriage return inside a value does not survive save and open

- **Where:** `src/Widgets/Rundown/RundownTreeWidget.cpp:1504` opens rundowns
  with `QIODevice::Text`, which drops every `\r` byte before the XML is
  parsed (`LibraryWidget::importPreset` does the same for presets).
  `QXmlStreamWriter` writes a `\r` inside element text raw, not as `&#13;`.
- **Effect:** a label, note, custom command, template data value... holding a
  carriage return (from `&#13;` in a hand-edited or generated file, or text
  pasted from Windows) is saved with it, and loses it on the next open; a
  Custom Command `a\r\nb` becomes `a\nb`. The same file therefore saves to
  different bytes once more after reopening.
- **Reproduce:** open `crates/caspar-commands/tests/compat/edited/carriage-return-escapes.xml`
  in the C++ client, save it, reopen it and save again: the second save
  differs (oracle `oracle/rundown`, file
  `edited/carriage-return-escapes.saved.xml`).
- **Rust:** kept as the original does it (`caspar_commands::rundown_file`), so
  both clients read each other's files the same way. A fix would be writing
  `\r` as `&#13;` in both.
## 31. Server config: whitespace character references lost on save

- **Where:** `src/Common/ServerConfigXml.h:404-417` (`escapeText`,
  `escapeAttribute`) escape only `&`, `<`, `>` and `"`.
- **Effect:** `QXmlStreamReader` gives `&#10;` in an attribute as a line feed;
  `write` puts it back as a raw line feed, and the next read normalises it to
  a space (likewise tab and carriage return; in element text a raw carriage
  return comes back as a line feed). Each save of the config editor can
  change values the user did not touch. Shipped configs hold no such values.
- **Reproduce:** the oracle record
  `<a b="x\ty\nz\r\nw &#10; &amp;"/>` in
  `crates/caspar-common/tests/golden/batch_c.jsonl.gz`: the original writes
  `b="x y z w ` + line feed + ` &amp;"`, which reads back as `x y z w   &`.
- **Fix in C++:** in `escapeAttribute` also replace `\t`, `\n`, `\r` with
  `&#9;`, `&#10;`, `&#13;`; in `escapeText` replace `\r` with `&#13;`.
- **Rust:** does that; found by the `server_config_xml` fuzz target.

## 32. Server config: namespace prefixes make a saved config unreadable

- **Where:** `src/Common/ServerConfigXml.h:336-340` builds the node from
  `reader.name()` (local name) and `reader.attributes()`, which does not
  include namespace declarations.
- **Effect:** `<a xmlns:p="v" p:c="1"><p:e/></a>` is saved as
  `<a p:c="1"><e /></a>`: the declaration is gone but the prefixed attribute
  stays, so the next open fails with "Namespace prefix 'p' not declared" and
  the editor shows the config as damaged. Shipped configs use no namespaces;
  a hand-edited one (for example with an `xsi:` schema hint) can.
- **Reproduce:** the oracle record
  `<a xmlns="u" xmlns:p="v" p:c="1" d="2"><p:e/></a>` in
  `crates/caspar-common/tests/golden/batch_c.jsonl.gz`.
- **Fix in C++:** also append `reader.namespaceDeclarations()` (as
  `xmlns`/`xmlns:prefix` attributes) and keep `reader.qualifiedName()` for
  writing.
- **Rust:** keeps both; found by the `server_config_xml` fuzz target.

## 35. Updater: non-ASCII folder names break the update scripts

- **Where:** `src/Widgets/UpdateDialog.cpp:720` and `:828` write
  `apply-update.cmd` and `restore-previous.cmd` with `text.toUtf8()`;
  `src/Widgets/ClientRestart.cpp:39` writes the restart script with
  `toLocal8Bit()` (the ANSI code page).
- **Effect:** `cmd.exe` reads a batch file in the console's OEM code page
  (437, 850, ...), which is neither. A path such as `C:\Users\Jürgen\...`
  is read as `C:\Users\J├╝rgen\...`: the download is not found, the update
  stops at "Could not unpack the download", and a profile under such a name
  never gets its `Database-at-update.s3db` copy. Restart does not find the
  client.
- **Reproduce:** install the client under `C:\Temp\Jürgen\` and run Check for
  Updates; or run `the_original_encoding_misses_a_non_ascii_installation` in
  `crates/caspar-client/tests/windows_paths/updater.rs` on Windows, which runs
  the original's bytes.
- **Fix in C++:** when the text is not ASCII, insert `chcp 65001 >nul` after
  `@echo off` and write UTF-8 (also in `ClientRestart`).
- **Rust:** does that (`caspar_updater::scripts::to_cmd_file`).

## 37. Updater: `%`, `&` and `'` in paths break the update scripts

- **Where:** the same functions insert paths into the script text unescaped.
- **Effect:** `%` is expanded by `cmd.exe` (`100% Show` loses text); `&` in
  the "run this file again" `echo` line runs the rest of the path as a
  command; `'` in the download's path ends PowerShell's `-LiteralPath '...'`
  early, so unpacking fails.
- **Fix in C++:** double `%` everywhere a path is written, escape
  `& | < > ^` with `^` in the `echo` line, and pass the zip and work folder to
  PowerShell as `$env:ZIP` / `$env:WORK` when a path holds `'`.
- **Rust:** does that; checked by `crates/caspar-client/tests/windows_paths`.

## 38. Rundown: very long names get no recovery copy

- **Where:** `RundownTreeWidget::writeAutoSaveCopy` names the copy
  `<AutoSaveNaming::stemFor(path)>.xml.part` with the whole stem.
- **Effect:** for a rundown name of about 246 characters or more the name is
  past the 255 limit, the write fails, and nothing is recoverable after a
  crash. Nothing is shown.
- **Fix in C++:** cut the stem (the Rust port cuts it to 200 bytes).
- **Rust:** `caspar_rundown_io::auto_save_stem_for`.
## 36. Packaging: Template Push is in no release package

- **Where:** `src/Push/CMakeLists.txt` has no `install()` rule, so CPack
  leaves the tool out of the deb, and `tools/build-macos.sh` moves only
  `casparcg-client.app` into the dmg. On Windows `tools/build-windows.bat` and
  `tools/publish-build.ps1` zip `build\Release`, while the tool builds to
  `build\Push\Release`.
- **Effect:** README, CHANGES and `tools/php/SETUP.md` tell users to open
  CasparCG Template Push "beside the client", but no download has it; it has
  to be built from source.
- **Fix in C++:** an `install(TARGETS templatepush ...)` rule and copying
  `build\Push\Release\CasparCG Template Push.exe` into the zip folder.
- **Rust port:** ships it in the Windows zip, the deb and the dmgs, beside the
  client (`packaging/push/`, `crates/caspar-push/DIFFERENCES.md`).
## 33. Database: a damaged or locked database closes the client

- **Where:** `src/Core/DatabaseManager.cpp:31` asks `QSqlDatabase::tables()`,
  which answers an empty list when the file cannot be read, so
  `createDatabase()` runs and its first statement fails into
  `qFatal` (`DatabaseManager.cpp:96`).
- **Effect:** the client closes before the window is up. The log has
  "Failed to execute sql query: CREATE TABLE BlendMode (Id INTEGER PRIMARY
  KEY, Value TEXT), Error: file is not a database Unable to execute
  statement" (or "database disk image is malformed", or after a 5 s wait
  "database is locked"). The next start offers Safe Start, which still opens
  the same file and closes again. Locked happens when a second client, a
  backup tool or a DB browser holds a write transaction on
  `Database.s3db` at that moment.
- **Reproduce:** `oracle/failure_modes/build.sh <client>`, cases `db
  db-garbage`, `db db-truncated`, `db-locked existing`, `db-locked new` in
  `crates/caspar-e2e/tests/failure_modes/golden/original.txt`.
- **Fix in C++:** in `loadDatabase`/`initialize`, check
  `QSqlDatabase::lastError()` after `tables()` and show a message box naming
  the file and the error instead of creating the schema in it; offer to move
  the file aside and start fresh.
- **Rust:** fails with the same message, then opens with default settings and
  says "Unable to open database: <message>" on the status bar. The file is
  not touched.

## 34. Rundown: a full disk empties the saved rundown and the recovery copy

- **Where:** `src/Widgets/Rundown/RundownTreeWidget.cpp:1704-1720`
  (`saveRundown`) and `:1906-1924` (`writeAutoSaveCopy`). Both write with
  `QFile`, which buffers: `write()` of a rundown under 16 KB returns its full
  size on a full disk and the error only comes at `close()`, which neither
  checks.
- **Effect:** File > Save removes the old file, writes nothing, records the
  new hash (the tab shows as saved) and adds the file to Open Recent; the file
  on disk is empty. An auto-save renames the empty `.part` over the last good
  recovery copy, so a crash after that recovers nothing.
- **Reproduce:** `oracle/failure_modes/build.sh`, case `qfile-full 200`:
  `QFile("/dev/full")`, `write()` of 200 bytes returns 200, `close()` leaves
  "No space left on device".
- **Fix in C++:** `file.flush()` and check it, or use `QSaveFile` and check
  `commit()` (the server config editor already does), in both places; on
  failure keep the hash and say so.
- **Rust:** writes unbuffered and checks each write: the save says it failed
  and the tab stays unsaved; the auto-save keeps the old copy
  (`caspar-e2e/tests/failure_modes/disk_full.rs`).

## 45. Time triggers: the repeated autumn hour fires twice, or once

- **Where:** `src/Common/TimeTriggerRules.h` (`due`, `next`), called from
  `src/Widgets/TimeTriggers.cpp:57-140` once a second.
- **Effect:** `QDateTime(date, time)` for a wall time the clock shows twice
  asks the C library (`mktime` with `tm_isdst = -1` on Linux) which of the two
  moments it is. glibc answers with the offset of whatever local time it
  converted last, so the answer changes with the rows above the trigger, the
  badges just drawn and anything else that touched local time. A trigger at
  02:30 in Amsterdam on the last Sunday of October fires at 02:30 summer time
  and again an hour later at 02:30 winter time, so the item plays twice on
  air. A trigger at exactly the first second of the hour (02:00:00 in
  Amsterdam, 02:00:00 in Sydney and Auckland, 23:00:00 in Santiago, 01:30:00
  on Lord Howe) fired only at the first moment in every oracle run. Windows'
  C runtime answers differently again, so the C++ client has no single
  behaviour.
- **Reproduce:** `oracle/dst_triggers/build.sh <client>`; the golden in
  `crates/caspar-ops/tests/golden/dst_triggers/` has 16 runs across five zones
  where 02:00:00 (or the zone's first repeated second) fires once while every
  later second of the hour fires twice. A short program shows the hidden
  state: with `TZ=Europe/Amsterdam`, `QDateTime(QDate(2026,10,25), QTime(2,30))`
  has offset +2 when built after summer-time conversions and +1 once a
  winter-time instant has been converted, and keeps +1 after that.
- **Fix in C++:** decide what a daily time means on that night and build the
  moment from `QTimeZone::systemTimeZone()` transitions instead of from
  `QDateTime(date, time)`: either fire once (at the first moment) or at both,
  but the same for every second and every OS.
- **Rust:** fires at each moment the clock shows the time, every second of the
  hour alike, on every OS (`caspar_common::time_trigger_rules`;
  `crates/caspar-ops/DIFFERENCES.md`, "Daylight saving"). nick decided
  (2026-12-10) to keep firing at both moments.

## 46. Time triggers: the skipped spring hour waits a day

- **Where:** `src/Common/TimeTriggerRules.h` (`next`, `due`).
- **Effect:** a time inside the hour the clock skips (02:00-02:59 in
  Amsterdam on the last Sunday of March, 02:00-02:59 in Sydney on the first
  Sunday of October) is an invalid `QDateTime` that day, so nothing fires that
  night and the badge counts to the next day. When the change is at midnight
  (Santiago, São Paulo until 2019) `addDays` moves it to the first moment after
  the gap and it fires there.
- **Reproduce:** `oracle/dst_triggers/build.sh` and `oracle/locale_time/build.sh`.
- **Fix in C++:** fire at the end of the gap (03:00) when the time is in it.
- **Decided (Q7, fix both):** the Rust client fires a time in the gap at the
  first moment after it (03:00:00 in Amsterdam), once; a midnight change fires
  at the end of that gap too. `oracle/decided_fixes/apply.py` holds the C++ fix (the oracles build with it) (`TimeTriggerRules::onDay`, which
  also covers Qt 6.7+, where the gap moment is valid but moved on).

## 47. Versions: the repeated autumn hour is ordered by wall clock

- **Where:** `src/Common/RundownVersions.h` (`versionName`, `versionsAmong`,
  `beyondKept`), `src/Widgets/RundownVersionsDialog.cpp:52-61`.
- **Effect:** version names carry local wall time with no offset. A version
  saved at 02:10 winter time sorts older than one saved at 02:50 summer time
  forty minutes earlier, so the dialog lists them in the wrong order, and when
  the folder is at its limit the save can delete the version it just wrote.
  Two saves at the same wall second an hour apart overwrite each other.
- **Reproduce:** `oracle/dst_triggers/build.sh`, `versions` cases.
- **Fix in C++:** order by file time, or write the UTC offset into the name.
- **Rust:** the same as the C++ client (names are read back by other
  installations).

## 40. Database: reopening a recent rundown logs a critical error

- **Where:** `DatabaseManager::insertOpenRecent` runs a plain
  `INSERT INTO OpenRecent (Value) VALUES(:Value)`; `OpenRecent.Value` is
  `UNIQUE`.
- **Effect:** each time a rundown already in File > Open Recent is opened
  again (from the menu, the command line or File > Open), the insert fails
  and the log gets `[C] Failed to execute sql query: INSERT INTO OpenRecent
  (Value) VALUES(:Value), Error: UNIQUE constraint failed: OpenRecent.Value
  Unable to fetch row`. Nothing else goes wrong (the list is unchanged and the
  path keeps its place), but the log fills with critical lines that operators
  report as faults.
- **Reproduce:** open a rundown, close the client, open the same rundown
  again; or `tests/smoke/smoke.py`, whose second start does exactly that.
- **Fix in C++:** `INSERT OR IGNORE`, or delete the path first and insert it
  again so it moves to the top of the list.
- **Rust:** `INSERT OR IGNORE` (caspar-db `DIFFERENCES.md`): same list, no
  log line.

## 39. Rundown: deleting a linked row can crash the client

- **Severity:** On-air (the client exits).
- **Where:** `CloneGroupRegistry::unregisterCommand` (`src/Core/CloneGroupRegistry.cpp`),
  run from `QObject::destroyed` when a command is deleted. When the deleted
  command's group drops to one member it calls `setCloneGroupId("")` on the
  survivor, which calls `unregisterCommand` again while the outer loop is
  still walking `groups`. The inner call erases every other group that has
  one member left, and the outer iterator is then left pointing at freed
  memory.
- **Effect:** with any clone group that has a single member (a rundown file
  with a `<clonegroupid>` on one row only, as a hand-edited or older file
  can have), deleting one row of a two-row linked pair ends the client with
  a segmentation fault. Deleting from a pair with no single-member group
  elsewhere is fine.
- **Reproduce:** the oracle reproduces it with the original's classes:
  three commands, `a` and `b` in group `g`, `c` alone in group `h`; `delete a`
  crashes (signal 11). In the client: open a rundown whose rows carry
  `<clonegroupid>g</clonegroupid>` twice and `<clonegroupid>h</clonegroupid>`
  once, then delete one of the `g` rows. Found by the rundown XML
  differential oracle (`oracle/rundown_diff`), which leaves its commands
  alive for this reason.
- **Fix in C++:** collect the groups to dissolve first and clear their
  survivors after the loop, or block the re-entrant call (the `syncing`
  flag pattern the class already uses).
- **Rust:** `caspar_commands::clone_group::CloneGroupRegistry::unregister`
  walks its groups by index, so the nested call is safe: the row is deleted,
  the pair dissolves and, as the nested call in the original does, the
  single-member group dissolves too.
- **More ways in** (found by `oracle/clone_factory`, item 206): anything that
  unregisters a command while a single-member group exists, not only a
  delete: Unlink Clone, a plain paste of a linked row (it joins the group on
  reading and leaves it when its link is cleared), and closing the rundown
  (every row is deleted). Single-member groups arise in normal use too:
  Paste as Linked Clones after the copied row was deleted pastes a row
  linked to a group nobody else is in. The oracle skips such steps and says
  "skipped (#39)"; the port runs them.

## 48. Repository: a byte order mark after a reconnect hides a message

- **Where:** `RrupDevice` creates its UTF-8 `QTextDecoder` once and keeps it
  across reconnects; the decoder drops a byte order mark only as the very
  first character it ever decodes.
- **Effect:** a repository server that starts every connection with a BOM has
  the first message of each later connection read as `\uFEFFADD` (or
  `\uFEFFREMOVE`), which is not a command, so that story change is lost.
- **Reproduce:** `oracle/repository/differential_oracle` on a case that sends
  `REMOVE`, reconnects, and sends `EF BB BF REMOVE`: the second is `ignored`.
- **Fix in C++:** create a new decoder (and clear `fragments`) in
  `setConnected`.
- **Rust:** each connection gets a new decoder (caspar-repository
  `DIFFERENCES.md`). Found by the differential test (item 177).
## 50. Readiness: a name with %1 in it reads wrong in Check Before Going Live

- **What happens:** the locked-channel finding is built with
  `QString(...).arg(item.label).arg(item.channel).arg(item.device)`. Each
  `.arg()` fills the lowest `%N` left, so a label like `%1` or `Promo %2`
  (or a server name with `%N`) is filled again by the next call: an item
  labelled `%1` on channel 2 of `Main` reads "'2' goes to channel Main on
  %3, which is locked".
- **Reproduce:** label an item `%1`, lock its channel, Rundown > Check
  Before Going Live. Found by `oracle/ops_differential` (item 175), 81 of
  600 random readiness cases.
- **Fix in C++:** one call, `.arg(item.label, QString::number(item.channel), item.device)`.
- **Rust:** names are written as typed (caspar-ops `DIFFERENCES.md`).

## 49. OSC: one UDP datagram crashes the client

- **Where:** oscpack `osc/OscReceivedElements.cpp:690-700`
  (`ReceivedMessage::Init`, the `BLOB_TYPE_TAG` case). When a blob's declared
  size runs past the end of the message, oscpack builds
  `MalformedMessageException("arguments exceed message size")` without
  `throw`, so the check does nothing. A second `b` tag then reads its size
  with `ToUInt32(argument)` at wherever the first size pointed, up to 4 GB past
  the datagram.
- **Effect:** the client dies with SIGSEGV (no exception the listeners'
  guard could catch). Anything that can send UDP to the OSC monitor (6250) or
  control (3250) port can do it, both on by default. Smallest form, 20 bytes:
  address `/a`, tags `,bb`, first blob size `0x80000000`.
- **Reproduce:**
  `python3 -c "import socket;socket.socket(2,2).sendto(bytes.fromhex('2f6100002c626200800000000000000000000000'),('CLIENT_IP',6250))"`.
  The OSC differential oracle (`oracle/osc/differential.sh`) records it as
  `CRASH 11`; AddressSanitizer points at `OscReceivedElements.cpp:696`.
- **Fix in C++:** add the missing `throw` on both lines in the blob case
  (or check `argument > end` before reading the next size).
- **Rust:** never reads past the datagram; a blob past the end makes any
  later argument with data fail as "arguments exceed message size". Found by
  the differential test (item 167).

## 51. Activity: "No Activity" stays above the rows that are playing

- **Where:** `ActivityPanelWidget::channelActivity` and `playbackProgress`
  add rows without calling `updateNoActivityLabel`; only removing a row, the
  setup and the menu's show/hide call it.
- **Effect:** after a start or after the last row went away, the grey
  "No Activity" line stays at the top of the panel while items play under it,
  until a row is removed.
- **Reproduce:** `tests/visual/status/run.sh` (fixture `activity`): the C++
  capture shows "No Activity" above three rows.
- **Fix in C++:** call `updateNoActivityLabel()` at the end of both
  handlers.
- **Rust:** the label shows only while there are no rows
  (`ActivityModel::shows_no_activity`). Listed in `docs/visual/status.md`.

## 52. Duration: the counter never counts down

- **Where:** `DurationWidget::durationChanged` sets its start with
  `QTime::fromString("00:00:00:00")` (or `"00:00:00.00"`). The default
  `Qt::TextDate` format is `HH:mm:ss`, so the time is invalid, every
  `addMSecs` on it stays invalid, and `Timecode::fromTime` of it gives
  `":00"`.
- **Effect:** the Duration (iNews) panel's LCD stays at zero, the progress
  bar runs, and the total under it reads `:00` instead of the item's length.
- **Reproduce:** `tests/visual/status/run.sh` (fixture `duration`, a
  1 min 23 s item); the oracle's log prints
  `DurationWidget::durationChanged :00`.
- **Fix in C++:** start from `QTime(0, 0)`.
- **Rust:** counts down from the duration and shows the total
  (`caspar_panel_status::duration`).

## 53. OSC: a 59.94 channel's frame rate is read as 60000

- **What happens:** `RundownMovieWidget::fpsSubscriptionReceived`
  (`src/Widgets/Rundown/RundownMovieWidget.cpp`) sets the frame rate from
  `arguments.at(0)` of `/channel/N/framerate`. CasparCG 2.4 sends
  `[numerator * field_count, denominator]` (`src/core/video_channel.cpp`),
  so a 59.94 channel reports `[60000, 1001]` and the widget takes 60000
  frames a second (29.97: 30000). `updateOscWidget` fires the end-of-clip
  AutoPlay when `remaining <= 2 / fps`: 33 µs instead of 33 ms. The
  hand-over then comes only when the server's last report shows no time
  left, one or more frames late. `RundownAudioWidget` reads the rate the
  same way. 50 and 25 fps channels (`[50, 1]`, `[25, 1]`) are not affected.
- **Reproduce:** a 1080p5994 channel, a group with AutoPlay holding a clip
  and a still with a duration; play it and compare when the still's `PLAY`
  goes out with the clip's length. Found reading the 2.4.3 server source
  for issue #194.
- **Fix in C++:** `arguments.at(0).toDouble() / arguments.at(1).toDouble()`
  when there are two arguments and the second is above zero.
- **Rust:** divides (`caspar_onair::osc::frames_per_second`, caspar-onair
  `DIFFERENCES.md`).

## 54. Light theme: the stylesheets are not in the build

- **Where:** `src/Widgets/CMakeLists.txt` adds `Stylesheets/Curve/*` and
  `Stylesheets/Flat/*` to the widgets resources but not `Stylesheets/Light/*`
  (`Widgets.qrc`, which the CMake build does not use, lists all three).
- **Effect:** with Theme = Light, `loadStyleSheets` finds no Light files and
  applies only the `QWidget { font-size }` line: the client is drawn in plain
  Fusion, not the Light theme.
- **Reproduce:** `tests/visual/library/cpp/harness.cpp` with
  `HARNESS_DEBUG=1` and theme Light prints a 29-character stylesheet (Flat:
  36,458).
- **Fix in C++:** add the three `Stylesheets/Light/*.css` files to the
  resource list in `Widgets/CMakeLists.txt`.
- **Rust:** the stylesheets are embedded for all three themes, so Light looks
  as its stylesheets say. Even with the files in, Light draws the Library's
  Tools category labels white on white (`docs/visual/library.md`), and the
  Inspector's 22 white section titles (the five added in code, such as Simple
  Mode, and the 17 .ui items with a white foreground, such as Group and
  Gateway) white on Light's white header bars (`docs/visual/inspector-states.md`, item 417). Found by the visual
  parity run (item 183).

## 57. Library: a refresh holds back hotkeys and OSC triggers for up to half a second

- **Where:** `CasparDevice::sendNotification` parses the `CLS` reply on the
  GUI thread, line by line through `MediaListing::parseLine`, which builds a
  `QRegularExpression("\\s+")` for every line (`docs/performance.md`:
  249 ms for 10,000 clips). `AutoRefreshLibrary` repeats it every interval.
- **Effect:** while a refresh is being parsed, nothing else on the GUI thread
  runs: an F2 or an OSC remote trigger that arrives then reaches the server
  only afterwards. Measured with `tools/latency/run.py` (10,000 clips,
  refreshing every second, 2,000-item rundown): F2 to the first AMCP byte
  10 ms median but 452 ms at the 95th percentile, OSC 1.5 ms median and
  385 ms at the 95th percentile.
- **Fix in C++:** a static regular expression in `parseLine` (or splitting by
  hand), and parsing the reply off the GUI thread.
- **Rust:** the same reply takes 11.5 ms to parse
  (`amcp/cls_10k_clips_to_media_list`) and a refresh does not hold up a
  play: 95th percentile 39 ms (F2) and 22 ms (OSC) on the same machine.
  Found by item 190.

## 104. Inspector: an edit after Undo writes into a deleted item

- **Where:** `RundownTreeBaseWidget::restoreFromSnapshot`
  (`src/Widgets/Rundown/RundownTreeBaseWidget.cpp:133-252`) deletes every row
  widget and its command and builds new ones with the tree's signals blocked,
  so no `rundownItemSelected` goes out. It fires
  `rundownStructureChanged`, which the Inspector does not listen to
  (only Simple Mode and the reference marker do). Every Inspector section
  keeps its `command` pointer to the deleted command.
- **Effect:** select a row, edit a field in the Inspector, press Ctrl+Z (or
  Edit > Undo), then change any field in the Inspector without clicking the
  row first: the section calls the deleted command (`setTween`,
  `setRotation`, ...), a use-after-free. In the oracle it is a segmentation
  fault in `QObjectPrivate::maybeSignalConnected` from
  `RotationCommand::tweenChanged`. Undoing the open of a rundown ("Paste
  Items") leaves the Inspector on a row that no longer exists at all, with
  no row to click.
- **Reproduce:** `oracle/inspector_window/build.sh`, then remove the
  `clickRow` after undo in `inspector_sequence_oracle.cpp` and run
  sequence 1 of `sequences.txt`.
- **Fix in C++:** send the current row again after a restore (or have the
  Inspector clear its sections on `rundownStructureChanged`).
- **Rust:** the Inspector holds no pointer into the rundown (it reads and
  writes the current item through its host), so an undo cannot leave it on
  freed memory. The
  random sequence test (item 349) clicks the row after each undo so that the
  C++ side can go on. Found by item 349.

## 105. Inspector: selecting a Crop item can move its Left crop by a pixel

- **Where:** `InspectorCropWidget::blockAllSignals`
  (`src/Widgets/Inspector/InspectorCropWidget.cpp:114-129`) blocks
  `sliderLeft` twice and never `spinBoxLeft`. `setPositionValues` then sets
  the spin box from `QString("%1").arg(left * width).toFloat()`, which
  `setValue(int)` truncates.
- **Effect:** when a Crop row is selected and its Left in pixels is not what
  the spin box showed before, `spinBoxLeftChanged` runs and writes the
  truncated value back. A Left of 97 px on a 1920 channel is stored as
  `0.0505208`; read back from a file or an undo snapshot that is
  96.9999 px, so selecting the row stores 96 px (`0.05`). The rundown
  changes just by being looked at.
- **Reproduce:** set a Crop item's Left to 97, save, open the file again and
  select the row; or set it to 97, change another field and undo.
- **Fix in C++:** block `spinBoxLeft` in `blockAllSignals`, and round rather
  than truncate in `setPositionValues`.
- **Rust:** selecting a row never writes it. The random sequence test found it
  (seed 7, sequence 104); `crop_left_is_kept_when_the_row_is_selected_again`
  pins the Rust behaviour. Found by item 349.

## 58. Recover Rundowns: Not Now loses the copies at the next quit

- **Where:** `MainWindow::offerAutoSaveRecovery` (Not Now returns and keeps
  the files) and `RundownWidget::checkForSaveBeforeQuit`, which ends with
  `clearAutoSaves()` on every clean quit.
- **Effect:** the box says "Not Now keeps the copies and asks again at the
  next start", but the first normal quit deletes them. The same happens to
  the copies a safe start leaves "for the next normal one", and to any copy
  that would not open after Open. The crash's work is gone without a word.
- **Reproduce:** leave a copy in `~/.CasparCG/Client/AutoSave`, start the
  client, press Not Now, quit (nothing unsaved): the folder is empty.
- **Fix in C++:** remember `pendingAutoSaves()` at startup and leave those
  files in `clearAutoSaves()` until Open or Delete deals with them.
- **Rust:** kept until Open or Delete (caspar-ui
  `ui/crash-copies-kept-until-dealt-with`).

## 56. Close/Quit prompts: Yes loses the rundown when the save fails

- **Where:** `RundownWidget::deleteTabFromPane` and
  `RundownWidget::checkForSaveBeforeQuit` call `saveRundown(false)` and go
  on whatever came of it (`saveRundown` returns nothing).
- **Effect:** Yes with the Save dialog cancelled, or a save that cannot be
  written (read-only folder, full disk), closes the rundown or quits the
  client, and with the quit the recovery copies are cleared too: the
  changes are lost.
- **Fix in C++:** have `saveRundown` return whether it wrote the file and
  keep the tab, or return `false` from `checkForSaveBeforeQuit`, when not.
- **Rust:** the tab stays, the quit stops (caspar-ui
  `ui/unsaved-yes-not-saved-stays-open`).

## 59. Database: a new install has no DurationUnit, so durations read in frames

- **Where:** `src/Core/Sql/Schema.sql` says version 239 (line 211) but has no
  `DurationUnit` row; `ChangeScript-232.sql` adds it, and a new database
  never runs scripts at or below the version it starts at (see also 3).
  `RundownWidgetHelper::formatDuration` (`RundownWidgetHelper.h:668`) counts
  anything other than `Milliseconds` as frames, while
  `ItemScheduler::schedulePlayAndStop` (`ItemScheduler.cpp:50`) counts
  anything other than `Frames` as milliseconds, and the Inspector's unit
  button (`InspectorOutputWidget.cpp:106`) says "ms".
- **Effect:** on a new install a row given a Duration of 700 in the Inspector
  (which says "ms") shows "⏱ 14s" (700 frames at 50 fps) and is taken off
  after 0.7 s. Group totals and the Duration column disagree with what plays
  until the unit is chosen in Settings ("Duration in:") or with the
  Inspector's unit button, either of which writes the row.
- **Reproduce:** delete the client database, start the client, drop an image
  into a rundown, set its Duration to 700: the row reads 14s. Found by the
  operator tests (`crates/caspar-client/tests/e2e/group_autoplay.rs`).
- **Fix in C++:** add `INSERT INTO Configuration (Name, Value)
  VALUES('DurationUnit', 'Milliseconds');` to `Schema.sql`, or have
  `formatDuration` treat an empty unit as milliseconds as the scheduler does.
- **Decided (Q12, fix both):** a new database gets `DurationUnit =
  Milliseconds` (written by `createDatabase` after `Schema.sql`, no change
  script), and the row texts, the timing bar and the Inspector's unit button
  take only `Frames` as frames, as the scheduler does. Existing databases
  that never chose a unit show milliseconds where they showed frames.
  `oracle/decided_fixes/apply.py` holds the C++ fix (the oracles build with it).

## 55. Auto-Loop: an item starts looping as soon as the rundown opens

- **Where:** `RundownGroupWidget` (and the movie, still and template
  widgets) connect `autoLoopChanged(bool)` to a slot that calls
  `autoLoopController.restartCountdown()`. Reading the rundown file sets
  Auto-Loop through the same setter, so the slot runs while the file opens.
- **Effect:** a rundown with an Auto-Loop group plays that group to air by
  itself, every Delay seconds, from the moment it is opened, before anyone
  presses Play. Stop ends it.
- **Reproduce:** a rundown with one GROUP (Auto-Loop on, Delay 1) of a
  still and a movie, opened in the client under `oracle/smoke/capture.py`
  against the fake server: `PLAY 1-40 ...` and `PLAY 1-41 ...` arrive about
  once a second with no key pressed (seen in item 221, 2026-12-10).
- **Fix in C++:** start the countdown in `autoLoopChanged` only when the
  item is playing, or not while reading properties.
- **Rust:** the loop starts on Play, kept by nick's choice (`crates/caspar-onair/DIFFERENCES.md`).

## 60. Command gateway: an exit followed by its own entrance crashes the client (suspected, unconfirmed)

- **Status:** suspected from reading the source; the C++ client was not run.
- **Where:** `RundownTreeWidget::executeCommand` (RundownTreeWidget.cpp:3148-3153)
  calls itself on the row after a command gateway's exit with no guard.
- **Effect:** when that row is the entrance itself (exit above entrance, nothing
  between), or another command gateway whose exit leads back, the call recurses
  until the stack overflows and the client aborts mid-show.
- **Reproduce:** a rundown `COMMANDGATEWAY exit "1"`, then `COMMANDGATEWAY
  entrance "1"`; press Play (F2) on the entrance.
- **Fix in C++:** keep the entrances followed during one `executeCommand` and
  stop at the second visit.
- **Rust:** stops with `Gateway "<label>" leads back to itself; stopped` in the
  status bar (caspar-rundown `DIFFERENCES.md`, PR #280).

## 61. Autoplay gateways in a circle freeze the window (suspected, unconfirmed)

- **Status:** suspected from the port of the autoplay hand-over; the C++ client
  was not run.
- **Where:** the autoplay hand-over in `RundownTreeWidget` that replaces the
  queue with what follows an entrance's exit. It skips an entrance whose exit
  is above it only when nothing playable lies between them.
- **Effect:** with two autoplay gateways whose jumps step over each other's
  playable rows (`exit 2, entrance 1, movie, exit 1, entrance 2` inside an
  autoplay group), the hand-over loops for ever on the GUI thread and the window
  stops responding.
- **Reproduce:** that group, with AutoPlay on and an autoplay movie before it;
  play the group and let the first movie hand over.
- **Fix in C++:** skip an entrance met a second time in one hand-over.
- **Rust:** skips it, so the chain goes on with the row after it
  (caspar-rundown `DIFFERENCES.md`, PR #280).

## 62. Rundown XML nested thousands of levels deep crashes the client (suspected, unconfirmed)

- **Status:** from reading the parser; the C++ client was not run.
- **Where:** `boost::property_tree::xml_parser::read_xml` (RapidXML) recurses
  once per element level with no limit, for paste, Open, Open from URL and
  presets alike.
- **Effect:** a few hundred kilobytes of nested `<item>` tags overflow the
  stack (Windows main thread: 1 MB) and the client aborts.
- **Fix in C++:** check nesting depth before parsing, or parse with a limit.
- **Rust:** XML nested deeper than 256 elements is a parse error
  (caspar-commands `DIFFERENCES.md`, PR #280).
## 63. Rundown: a row moved while on air loses its Duration STOP

- **Where:** `RundownTreeBaseWidget::moveItemIntoGroup`, `moveItemOutOfGroup`,
  `groupItems` and `ungroupItems` put a copy of the row in its new place
  (`AbstractRundownWidget::cloneItem`) and delete the old widget, and with it
  the row's `ItemScheduler` and `AutoLoopController` timers.
- **Effect:** a still or template moved into or out of a group (Ctrl+Right,
  Ctrl+Left, Ctrl+G, Ctrl+U) while it waits for its Duration STOP stays on
  air until someone clears it; a delayed command that has not gone out yet
  never does; an Auto-Loop countdown starts again. A playing movie's copy
  sends `CALL <channel>-<layer> LOOP <its Loop>` as its command is filled in.
- **Fix in C++:** move the `QTreeWidgetItem` (take it and insert it, keeping
  its widget) instead of building a copy, or hand the old widget's pending
  timers to the copy.
- **Rust:** rows are moved, not copied: the timers run on and nothing is sent
  (`onair/moved-row-keeps-its-timers`). Found by the edit-on-air matrix
  (item 324, `crates/caspar-onair/tests/timeline_oracle/edits.rs`).
## 64. Library: two servers with one name share one server-filter entry's meaning

- **Where:** `DeviceManager::initialize` keeps servers in a `QMap` keyed by
  name and emits `deviceAdded` for every Device row while filling it;
  `DeviceFilterWidget::deviceAdded` names the first server (in the map's
  UTF-16 order) with that row's address, and `getDeviceFilter` turns a
  checked entry back into an address with `getDeviceModelByName`.
- **Effect:** with two servers called the same (Settings allows it), the
  server filter shows the name twice, but both entries mean the server added
  last, so the first one's media cannot be picked on its own; it also stops
  being a server for everything else keyed by name. Two servers at one
  address show the first one's name twice. A row whose name sorts before
  another's in the table but after it in UTF-16 (a name starting above
  U+FFFF against one starting at U+E000-U+FFFF) is named after the other.
- **Fix in C++:** key the servers by address (or refuse duplicate names in
  Settings).
- **Rust:** the server filter is built the same way
  (`LibraryPanel::on_devices_at_start`), so a show file and an operator's
  habits carry over; the duplicate-name refusal belongs with the Settings
  decision. Found by the Library differential test (item 366).

## 65. Large shows: a widget per rundown row, and a UI thread saturated by OSC

- **Where:** `src/Widgets/Rundown/RundownTreeBaseWidget.cpp` (`readRundown`
  and `pasteSelectedItems` make an `AbstractRundownWidget` per row, set with
  `QTreeWidget::setItemWidget`); OSC is handled on the same UI thread.
- **Effect:** in the stress show of work item 149 (2,000-item rundowns,
  50,000 clips on eight servers, OSC at 50 Hz from each), each rundown takes
  about 1.27 GB and 17 s to open (41 s once a few are open), so nine tabs
  use 11.7 GB; the OSC stream alone keeps one core busy, and a Down arrow in
  the rundown takes 216 ms to show (median), with one key in four waiting
  over a second.
- **Reproduce:** `python3 tools/perf/stress-compare.py --cpp <client>`
  (`docs/performance-stress.md`).
- **Fix in C++:** a model/view rundown (`QTreeView` with a delegate that
  paints rows) instead of a widget per row; OSC parsing off the UI thread
  with coalesced updates.
- **Rust:** paints only the rows on screen from a plain model and rebuilds
  a tab's rows only when they change: about 320 MB for ten such rundowns,
  opened in about 3 s, an arrow key handled within 17 ms (median, 35 ms
  p95).

## 66. Recovery: with a full window the last rundown is lost

- **Where:** `MainWindow::offerAutoSaveRecovery`. Each copy fires a
  `NewRundownEvent` and is read into `activeTreeWidget()`; the copies are
  deleted afterwards with `RundownWidget::clearAutoSaves()`.
- **Effect:** the window holds ten tabs. After a crash with ten rundowns
  open, the empty start tab plus nine recovered ones fill it, so the tenth
  `NewRundownEvent` opens nothing and the tenth copy is read over the ninth
  recovered rundown. Both are gone once the copies are deleted: one of the
  ten rundowns is lost, with no message.
- **Fix in C++:** check that a tab was opened before reading into it, and
  read into the empty start tab first; keep a copy that was not opened.
- **Rust:** reads a copy into an empty untitled tab when the window is full
  (`ui/recovery-fills-the-empty-tab`). The nightly stress workflow kills the
  window with ten 2,000-item rundowns open and checks that all ten come back
  exactly (`stress_show --crash` / `--recover`). Found by item 288.

## 67. Auto-save: every tick freezes the window to serialise every rundown

- **Where:** `RundownWidget::autoSaveTick` calls
  `RundownTreeWidget::writeAutoSaveCopy` for every tab on the GUI thread;
  each serialises its whole rundown to compare it with the last copy.
- **Effect:** with nine 2,000-item rundowns open, each auto-save holds the
  window (and with it keys, hotkeys and OSC triggers) for 430 ms when
  nothing changed and 500 ms when every rundown is written
  (`oracle/stress_probe`).
- **Fix in C++:** remember whether the rundown changed since the last copy
  (the undo stack's clean index) instead of serialising it, and write the
  copy on another thread.
- **Rust:** copies two tabs' rows a frame and serialises, compares and
  writes them on an "auto-save" thread: input is handled within 11 ms
  (p95) while ten such rundowns are saved (`ui/auto-save-on-another-thread`). Found by
  item 288.
## 68. AMCP: a refused VERSION rewrites the server's channels

- **Where:** issue 2's missing `resetDevice()` (`CasparDevice.cpp:681-692`),
  then `CasparDevice.cpp:757-760` and `LibraryManager::infoChanged`
  (`src/Core/LibraryManager.cpp:123-131`).
- **Effect:** on connect the client asks `VERSION SERVER` then `INFO`. When
  `VERSION` is refused, the `INFO` reply is read with the refusal in front
  of it, so the `INFO` handler drops the refusal as "the header" and reads
  `200 INFO OK` as channel 1. The server is saved with one channel too many
  and channel 1's format `INFO` (`Device.Channels` 2,
  `ChannelFormats` `INFO,1080i5000` for a one-channel server), every lookup of
  that format logs `QSqlQuery::value: not positioned on a valid record`, and
  the refusal stays on the Server Status line although the listings that
  follow succeed. It is put right at the next connect whose `VERSION` is
  answered.
- **Reproduce:** `oracle/server_errors` (block "only VERSION answered with
  501"), or any fake server that answers `VERSION SERVER` with
  `404 VERSION ERROR`; then `SELECT Channels, ChannelFormats FROM Device`.
- **Fix in C++:** issue 2's `resetDevice()`.
- **Rust:** every reply is read as itself (`amcp/parser-resets-after-failed-reply`);
  the channels are not touched and the line clears when the next listing
  comes in (docs/parity/server-errors.md).

## 69. AMCP: a refused listing turns the next listing's header into an item

- **Where:** as issue 68, in the `CLS`, `TLS`, `DATA LIST` and
  `THUMBNAIL LIST` handlers (`CasparDevice.cpp:693-822`), which each drop the
  first line as the header.
- **Effect:** after a refused listing the next one's header becomes its first
  item. A server with a stale `_media` cache (`501 CLS FAILED`, the case the
  Server Status advice was written for) gives the Library a template named
  `200 TLS OK`, kept in the database until `TLS` is next answered. After a
  refused `DATA LIST` the next reply is the `THUMBNAIL LIST`, whose handler
  splits `200 THUMBNAIL LIST OK` and reads past the end of the parts
  (`.at(1)`), and the `DATA LIST` refusal never shows on the Server Status
  line (seen in the capture; the path from one to the other was not traced).
- **Reproduce:** `oracle/server_errors`, blocks "only CLS/DATA answered with
  501".
- **Fix in C++:** issue 2's `resetDevice()`.
- **Rust:** listings are read as themselves and a refused `DATA LIST` is shown
  like any other refusal (docs/parity/server-errors.md).
## 70. Preview: full-range clips show too much red and too little blue

- **Where:** Qt Multimedia, `qvideotexturehelper.cpp` `colorMatrix()` (6.5.3,
  and still in Qt's development branch, December 2026): the full-range BT.601
  matrix has red 1.772 and blue 1.42 times the colour difference where the
  standard has 1.402 and 1.772, and green weights of -0.1646/-0.57135 for
  -0.344/-0.714; full-range BT.2020's green is off the same way.
  `QVideoFrame::toImage()` uses it, and `PreviewWidget` draws that image.
- **Effect:** every MJPEG or other full-range (`yuvj`) clip in the Preview
  panel has red about 18 % too strong and blue about 18 % too weak. Video-range
  clips (almost all broadcast material) are right.
- **Fix in C++:** not in the client: Qt's bug. Converting the frame itself
  (`QVideoFrame::map()` and the standard matrix) would avoid it.
- **Rust:** matches the C++ client's colours on purpose
  (`media::picture::qt_full_range_mix`), so both clients' previews look the
  same; dropping the mix gives the correct colours. Found by item 393
  ([docs/visual/video-drawing.md](visual/video-drawing.md)).
## 72. A clip that ends on its last frame raises the FROZEN alarm

- **Where:** `RundownMovieWidget::updateOscWidget` sets
  `fileModel.setTotalTime(0)` (with the name, time and frame rate) every time
  it has used a full set of OSC values, and `checkFrozen` passes
  `fileModel.getTotalTime()` to `FrozenRules::isFrozen`.
- **Effect:** the rule's "not at its end, where a clip that has finished holds
  its last frame" never applies, because the total it sees is 0 almost all
  the time. Three seconds after every clip that ends without another item
  taking its layer, the row shows FROZEN, the status line shows
  `FROZEN: <clip> on <server> channel <n> has not moved for three seconds`
  in red for 8 s, and the channel's lock button flashes `!` in Server Status.
  A reload of the rundown raises it again. Seen in the status bar show
  (`tools/acceptance/status-show.txt`, item 412) with the fake server holding
  the last frame as a 2.x server does.
- **Fix in C++ (decided, nick 2026-12-10: fix both):** keep the last
  reported total for the frozen check (a `lastTotal` member set in
  `timeSubscriptionReceived` next to `lastTime`) and pass `isFrozen` the
  clip's out point, `ClipWindow::from(lastTime, lastTotal, getClip(),
  getTotalClip()).out`, instead of `fileModel.getTotalTime()`. The total
  alone is the file's length, so a row with a Length (out point before the
  file's end) would still alarm when it stops on its out point. In
  `oracle/decided_fixes/apply.py`.
- **Rust:** keeps the last reported total (`FrozenWatch::total`) and judges
  the end against the same out point, so neither a finished clip nor a
  trimmed one alarms (`onair/finished-clip-is-not-frozen`).

## 71. Shadow servers: Route Video Layer plays the wrong channel after a Load

- **Where:** `RundownRouteVideolayerWidget::executePlay`
  (`RundownRouteVideolayerWidget.cpp:340`) sends each shadow server
  `deviceShadow->play(getVideolayer(), getVideolayer())`: the video layer
  where the channel belongs. The item's own server gets
  `play(getChannel(), getVideolayer())`.
- **Effect:** a Route Video Layer row that was loaded (F3) and then played
  (F2) plays layer 49 of channel 2 on the main server but sends the backup
  `PLAY 49-49`, which a server with fewer channels refuses and one with
  enough channels plays on the wrong one. Route Channel does not have it.
- **Reproduce:** a shadow server, a Route Video Layer row on layer 49; Load,
  then Play. `oracle/playout_window/build.sh <client> playout_window_pvw`
  records it (`shadow: PLAY 49-49`).
- **Fix in C++:** `deviceShadow->play(this->command.getChannel(), this->command.getVideolayer())`.
- **Rust:** fixed: every server gets `PLAY <channel>-<layer>`
  (`playout/route-videolayer-shadow-play-after-load`). Found by item 160.

## 73. Preview mode: an auto-play group plays all but its first row on program

- **Where:** `RundownTreeWidget::executeCommand` sets the channel override
  (`applyPreviewOverride`) on the row it plays; `autoPlayRundownItem` hands
  over to the next row without it.
- **Effect:** with PVW on (Ctrl+P), F2 on an auto-play group of three stills
  plays the first on the preview channel (`PLAY 2-71`) and the next two on
  program (`PLAY 1-72`, `PLAY 1-73`): a check on preview goes to air. F1
  then stops all three on the preview channel (`STOP 2-71..2-73`), so the two
  on air stay. A looping group's second row likewise plays on program every
  round.
- **Reproduce:** `oracle/playout_window/build.sh <client> playout_window_pvw`,
  the "Auto-play group" and "Looping auto-play group" timing rows.
- **Fix in C++:** apply the override to each row `autoPlayRundownItem` plays
  when the chain was started with the redirect.
- **Rust:** fixed (`rundown/pvw-auto-play-chain-stays-on-preview`). Found by
  item 160.

## 74. Preview mode: Load on preview, then Play, plays nothing

- **Where:** the media widgets (`RundownStillWidget::executePlay` and the
  others with a `loaded` flag) remember that they were loaded, not on which
  channel.
- **Effect:** Shift+F3 (Load with the preview modifier) sends
  `LOADBG 2-10 "IMAGE"`; F2 then clears the preview layer (`CLEAR 2-10`) and
  sends a bare `PLAY 1-10` to program, where nothing was loaded: the take
  shows nothing, on the main server and the backup.
- **Reproduce:** `oracle/playout_window/build.sh <client> playout_window_more`,
  any media row's `keyheld shift F3` then `key F2`.
- **Fix in C++:** remember the channel of the Load, and send the full `PLAY`
  when the Play goes to another channel.
- **Rust:** fixed (`playout/play-after-load-on-another-channel-sends-full-play`).
  Found by item 160.

## 80. Database: a save that times out locks the other client out

- **Where:** `DatabaseManager` runs each change in a transaction and ignores
  a failed `COMMIT`. When another program (such as a second client) is
  reading the database for longer than the 5 s busy timeout, `COMMIT`
  fails with "database is locked" and the transaction stays open, holding
  SQLite's PENDING lock.
- **Effect:** the change is not saved and only the log says so. Until this
  client's next change, the other client cannot even read the database:
  its own reads and writes fail.
- **Reproduce:** `oracle/two_clients_db/build.sh <client>` (`cpp-cpp.txt`).
- **Fix in C++:** check `commit()`, and on failure roll back and tell the
  operator.
- **Rust:** rolled back at once and shown on the status bar
  (caspar-db `db/failed-commit-rolled-back-shown`).

## 81. Two clients on one home: a clean quit deletes the other's recovery copies

- **Where:** `RundownWidget::checkForSaveBeforeQuit` ends with
  `clearAutoSaves()`, which deletes every file in
  `~/.CasparCG/Client/AutoSave`; `autoSaveTick()` names a copy after the
  rundown alone; `offerAutoSaveRecovery` offers every copy it finds.
- **Effect:** with two clients running for one user, quitting one deletes
  the other's recovery copies; two rundowns of the same name overwrite each
  other's copy; a client started next to a running one offers that client's
  live copies for recovery and deletes them after Open.
- **Fix in C++:** mark each running client's copies (a lock file per
  session) and leave those of a client that is still running.
- **Rust:** each client claims its copies with a locked session file
  (caspar-rundown-io `rundown-io/two-clients-keep-their-copies`, PR #292).

## 78. Linux proxy: server connections go through the web proxy

- **Where:** Qt 6 asks the system for a proxy for every `QTcpSocket`
  (`QT_USE_SYSTEM_PROXIES`, on by default). With the distribution's Qt on
  Linux that is libproxy, which answers `http_proxy` for a TCP connection too.
  `AmcpDevice`, `RepositoryDevice` and the Inspector's NDI LIST never set a
  proxy of their own.
- **Effect:** on a Linux machine with `http_proxy` set (common on managed
  desktops), every server connection is sent as `CONNECT host:5250` to the
  web proxy. Most proxies only tunnel port 443, so the servers never connect,
  unless each is listed in `no_proxy`.
- **Reproduce:** `oracle/network_env/build.sh` (the `proxy` golden shows
  `tcp=http ...`); by hand, `http_proxy=http://127.0.0.1:3128 casparcg-client`
  with a recording proxy on 3128 sees `CONNECT <server>:5250 HTTP/1.1`.
- **Fix in C++:** `socket->setProxy(QNetworkProxy::NoProxy)` in `AmcpDevice`,
  `RrupDevice` and the NDI LIST socket.
- **Rust:** server, repository and NDI LIST connections never use a proxy;
  web requests use the system proxy as Qt does (`docs/network-environment.md`).

## 79. Frozen-clip alarm: a clock set back hides a freeze

- **Where:** `RundownMovieWidget::checkFrozen` compares
  `QDateTime::currentMSecsSinceEpoch()` with the wall time of the clip's last
  time change (`FrozenRules::isFrozen`), while the check itself runs on a
  monotonic `QTimer`.
- **Effect:** if the clock is set back (NTP correction, an operator fixing
  the time) between a clip's last time change and the check, the check finds
  less than the alarm time has passed, does not raise the alarm and is not
  looked at again: a frozen clip is never flagged.
- **Fix in C++:** keep the last change as a `QElapsedTimer`.
- **Rust:** the on-air engine's clock is monotonic for every timer, the frozen
  check included (`docs/clocks.md`).
## 75. Rundown: a movie row never shows its time display

- **Where:** `RundownWidgetHelper::setupChannelBadge` turns `frameStatus` into
  an overlay with a `QHBoxLayout` and sizes it to its `sizeHint()`
  (`FrameStatusOverlay::reposition`). `OscTimeWidget` (`OscTimeWidget.ui`)
  has no layout of its own, so its size hint is invalid and the layout gives
  it zero width; its labels and bar are clipped away.
- **Effect:** while a movie plays, `updateOscWidget` fills in the in point,
  the time and the out point and shows the widget, but nothing of it is seen.
  Only the Duration label changes (to the OSC length).
- **Fix in C++:** give `OscTimeWidget` a fixed width (or a `sizeHint`
  override), e.g. `widgetOscTime->setFixedWidth(220)`.
- **Rust:** the row draws its time display
  (`panel-rundown/movie-time-display-shown`). Found by the row text oracle
  (item 411, `oracle/row_text`): the widget measured 0 by 36 px.

## 76. Rundown: output and control rows show a wrong channel badge until deselected

- **Where:** Custom Command, GPI Output, HTTP GET/POST, OSC Output, Playout
  Command and Shell Command widgets call `setupChannelBadge(..., 1, 10)` in
  their constructor and have no `channelChanged` slot; Clear Output, Commit,
  File Recorder, Print and Reset update the channel but not the layer.
  `RundownTreeWidget::currentItemChanged` rewrites a badge to the command's
  channel and layer only when its row leaves the selection.
- **Effect:** after opening a rundown those rows read "1-10" (or "<channel>-10")
  whatever their channel, until each has been selected and deselected once.
- **Fix in C++:** call `updateChannelBadge` with the command's channel and
  layer when the row is filled in.
- **Rust:** the badge shows the command's channel and layer from the start
  (`panel-rundown/badge-channel-from-start`). Found by the row text oracle
  (item 411).

## 77. Rundown: a linked clone keeps showing its old notes and bank badge

- **Where:** `CloneGroupRegistry::syncFromSource` calls
  `sibling->blockSignals(true)` around `readProperties`, so the sibling's
  widget never hears `notesChanged`, `triggerBankChanged` and the rest.
- **Effect:** a row synced to its linked clone (on open, or after an edit to
  the other row) keeps showing its old notes, bank badge and other labels
  until something else redraws them; what it plays is the new values.
- **Fix in C++:** after the sync, have each sibling's widget re-read its
  command (or emit the signals the widget listens to).
- **Rust:** rows are drawn from the command every frame
  (`panel-rundown/linked-clone-rows-show-synced`). Found by the row text
  oracle (item 411).
## 95. Rundown: Ctrl+Left on a group inside a group crashes the client

- **Severity:** On-air (the client exits).
- **Where:** `RundownTreeBaseWidget::moveItemOutOfGroup`
  (`src/Widgets/Rundown/RundownTreeBaseWidget.cpp`). For an inner group it
  takes the row out of its parent with `takeChild`, then clones its rows
  from `itemWidget(child, 0)`. A row taken out of the tree has no item
  widgets any more, so the clone is made from a null widget.
- **Effect:** with a group inside a group current, Ctrl+Left (Move Item Out
  of Group) ends the client with a segmentation fault, whenever the inner
  group has rows. An empty inner group moves out fine.
- **Reproduce:** group two rows (Ctrl+G), select both rows inside it and
  group them again, make the inner group current and press Ctrl+Left. Found
  by the selection oracle (`oracle/selection`, item 425), which skips the
  step and prints "skipped (crash)".
- **Fix in C++:** read the item widgets before `takeChild`, as the top-level
  branch does, or clone from the command XML.
- **Rust:** `Rundown::move_item_out_of_group` moves the inner group with its
  rows, and the selection and current row follow the rules the oracle shows
  for every other row.

## 96. Rundown: deleting a group together with a row in it crashes the client

- **Severity:** On-air (the client exits).
- **Where:** `RundownTreeBaseWidget::removeSelectedItems` (Delete, Ctrl+X,
  Remove, and Group, which calls it) and the same-rundown branch of
  `dropMimeData` (a drag inside the rundown). Both walk the selected rows
  (`selectedItems()`, in the order they were picked; the drag walks it
  backwards) and delete each one; a group deletes its rows with it. A row
  that was picked after its group (before it, for a drag) is then deleted a
  second time from freed memory.
- **Effect:** with a group and a row inside it both selected (Ctrl+click the
  group, then a row in it), Delete or Ctrl+X ends the client with a
  segmentation fault. A drag of a row and then its group does the same. The
  other order works.
- **Reproduce:** group two rows, Ctrl+click the group and then its first
  row, press Delete. Found by the selection oracle (`oracle/selection`, item
  425), which skips such steps and prints "skipped (crash)".
- **Fix in C++:** skip rows whose group is also selected (or delete groups
  last).
- **Rust:** `Rundown::remove_selected_items` and the drop path skip rows that
  are already gone, so the group and its rows are deleted once.

## 97. Rundown: moving a group up or down empties the groups inside it

- **Severity:** Degraded (rows lost from the rundown; Undo brings them back).
- **Where:** the group branch of `RundownTreeBaseWidget::moveItemUp` and
  `moveItemDown` (`src/Widgets/Rundown/RundownTreeBaseWidget.cpp`). The group
  is rebuilt one row above or below by cloning its widget and the widgets of
  its direct rows; the rows of a group inside it are never cloned, and the
  old group is then deleted with them.
- **Effect:** Ctrl+Up or Ctrl+Down on a group that holds a group with rows
  leaves the inner group empty and closed. The lost rows are gone from the
  rundown and from the next save.
- **Reproduce:** group two rows (Ctrl+G), group the first row inside it
  again, make the outer group current and press Ctrl+Up. Found by the
  selection oracle (`oracle/selection`, item 425), which skips such steps
  and prints "skipped (#97)".
- **Fix in C++:** clone the inner groups' rows too, as `groupItems` does
  for inner groups, or move the item with `takeChild`/`insertChild`.
- **Rust:** `Rundown::move_item` moves the group with everything in it.

## 100. Rows dropped from another program delete the rows selected where they land

- **Status:** confirmed: the C++ client (main, Linux, Xvfb) and the Rust
  client side by side, rows dragged from the Rust window onto the C++ one
  (`crates/caspar-dnd/README.md`); a second C++ client as the source does the
  same.
- **Where:** `RundownTreeBaseWidget::dropMimeData` (`application/rundown-item`
  branch). A drag from another program has no `dragSourceWidget`, so the drop
  takes the "same-tree drop" branch: it pastes the clipboard (the source
  program put the rows there) and then deletes `selectedItems()` of the
  rundown it was dropped on, as if those were the rows being moved.
- **Effect:** the rows the operator had selected in the target rundown are
  gone, along with any of them on air or queued for autoplay. One Ctrl+Z
  undoes the whole drop, the paste with it.
- **Reproduce:** two clients side by side; select a row in the first; drag a
  row from the second onto the first.
- **Fix in C++:** when `dragSourceWidget` is null, paste and stop (a copy
  from another program), as the cross-tree branch does for a locked source.
- **Under Wayland nothing lands at all** (item 419, `tools/wayland/dnd.py`
  with sway 1.9 and Qt 6.4.2, from the Rust client and from a second C++
  client alike): Wayland tells a program what is on the clipboard only while
  it has the keyboard, and the window a drag is dropped on does not, so the
  paste finds no rows and the drop stops before the delete. The rows were in
  the drag's own `application/rundown-item` data all along; reading those
  instead of the clipboard fixes this too.
- **Rust:** rows from another program land as a copy and nothing of the
  target's is removed (`ui/rows-from-another-program-land-copy`), under
  Wayland too: it reads the drag's data.

## 101. Ctrl-drop from another program clones the target's own selection

- **Status:** suspected from reading the source; follows from KI 71.
- **Where:** the same branch with `application/rundown-clone`: with no
  `dragSourceWidget`, `sourceTree` is the rundown dropped on, so the clones
  are made of its own selected rows, not of the rows dragged.
- **Effect:** Ctrl+drag from another client places linked clones of whatever
  was selected in the target, and nothing of what was dragged.
- **Fix in C++:** treat a Ctrl drop from another program as a plain paste:
  rows cannot stay linked to rows in another program.
- **Rust:** a Ctrl drop from another program lands as a copy
  (`ui/rows-from-another-program-land-copy`).
## 98. Light theme: a ticked check box looks empty

- **Where:** `src/Widgets/Stylesheets/Light/Default.css`:
  `QCheckBox::indicator` has `background-color: rgba(255, 255, 255, 255)`, and
  `QCheckBox::indicator:checked` sets `image: url(:/Graphics/Images/CheckboxChecked.png)`.
  That image is an 11 x 11 white tick (every pixel 255, 255, 255).
- **Effect:** in Light, every ticked check box looks unticked, for example
  Find and Replace's "Item labels", "Template field values" and "Operator
  notes", the Settings dialog and the Inspector. Flat and Curve draw the
  same tick on a dark box and are fine.
- **Fix in C++:** a dark tick image for Light, or a darker indicator
  background when checked.
- **Rust:** shows the tick in every theme, on purpose (nick, 2026-12-10;
  difference `ui/light-check-box-tick-shows`). Found by item 391
  ([docs/visual/ops-themes.md](visual/ops-themes.md)).
## 99. Layout: the Audio Levels loudness readout is cut off in a narrow column

- **Severity:** Minor (cosmetic: the loudness numbers can't be read).
- **Where:** `src/Widgets/MainWindow.ui` gives `widgetAudioLevels` an
  explicit `minimumSize` of 200 px. An explicit minimum takes the place of
  the layout's own (`qSmartMinSize`), so the QSplitter column can be
  narrower than the tab page that `AudioLevelsWidget::rebuildTabs` builds
  (`src/Widgets/AudioLevelsWidget.cpp`): margins of 4, eight
  `setFixedSize(32, 100)` meters and the 118 px `LoudnessReadout`, 382 px
  in all (392 with the tab pane and panel margins). Sheets and Shotbox,
  created in code with no such minimum, keep their 500 px for that reason.
- **Effect:** with a server connected and the Audio Levels column under
  about 392 px, the meters push the readout past the column's right edge,
  so "LOUDNESS" and "LUFS S · ..." show as "LO" and "LU". Seen in the Rust
  client on nick's PC at 250% (PR #344), which now lays the column out as
  the C++ client does.
- **Reproduce:** connect a server, put Audio Levels in a side column and drag
  the column down to its 200 px minimum.
- **Fix in C++:** drop the `minimumSize` width for `widgetAudioLevels` in
  MainWindow.ui (or set it to 392), so the page's own minimum holds the
  column open.
- **Rust:** matches the C++ client (`dock::min_width` gives Audio Levels 200
  px). If the C++ client is fixed, give Audio Levels the page's width in
  `dock::min_width` too.
## 102. Server Status: Download Server for another server raises the first one's window

- **Severity:** Cosmetic (confusing; nothing is lost).
- **Where:** `ServerDownloadDialog::openFor`
  (`src/Widgets/ServerDownloadDialog.cpp`). One static `QPointer` holds the
  window for every server; while it is open, asking for any server only
  calls `show()`, `raise()` and `activateWindow()` on it.
- **Effect:** with Server A's Download window open (perhaps mid-download),
  Download CasparCG Server... on Server B brings back the window titled
  "Download CasparCG Server - Server A" and opens nothing for B.
  `ServerConfigDialog::openFor` does the same for Server Config, where it is
  less surprising.
- **Reproduce:** two servers in Server Status; ≡ > Download CasparCG
  Server... on the first, then on the second.
- **Fix in C++:** keep one window per server name (a `QHash<QString,
  QPointer<ServerDownloadDialog>>`), or close the open one and open the one
  asked for. A candidate for the C++ decisions list.
- **Rust:** does the same as C++ (item 428, `Help::open_server_download`,
  docs/parity/attention.md).
## 103. Clock: the digits change anywhere in the second, and skip or repeat one

- **Where:** `ClockWidget`'s constructor starts `clockTimer` with
  `start(1000)` once, whenever the panel is built, and `updateClocks` shows
  the second it reads at each timeout.
- **Effect:** the digits turn over at the panel's own phase, up to a second
  after the real second (a clock beside a studio clock lags it by a
  different amount on every start). A 1000 ms `QTimer` is a coarse timer
  (Qt lets it fire up to 5 % early or late), so a tick that lands just
  either side of a second boundary shows that second twice and the next
  never.
- **Fix in C++:** start a single-shot timer for the time left to the next
  whole second at every update (or use a `Qt::PreciseTimer` re-aligned each
  tick).
- **Rust:** the panel redraws at each whole second
  (`panel-status/clocks-turn-over-on-the-second`). Found by item 429.

## 106. View > Split: the keyboard focus jumps to a Server Status button

- **Where:** `RundownWidget::splitHorizontal` / `splitVertical` move the
  focused rundown's tab page into the new splitter. Qt hides the tree while
  its page is reparented, so the focus moves on along the window's focus
  chain and lands on the first `QPushButton` of the Server Status panel
  (`widgetServer`).
- **Effect:** after View > Split Horizontal or Split Vertical, the arrow keys,
  Space and Enter act on a server button instead of the rundown; F2 still
  plays (it is a window shortcut).
- **Fix in C++:** `treeWidgetRundown->setFocus()` after the split, as
  `RundownWidget` does after an add.
- **Rust:** the rundown keeps the keys (`command_states.differences`, found
  by item 387's command matrix).

## Kept up to date

Add a note here whenever a crate's deliberate differences (in its
`DIFFERENCES.md` or `PORTING.md`) or an oracle reveals a new C++ bug.

## 107. DB: releases 243-257 could not create a new database (fixed)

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

## 108. DB: settings stored twice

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

## 109. DB: the 2015 release at version 208 wrote no version row

- **Where:** that release's `Schema.sql` did not insert `DatabaseVersion`.
- **Effect:** its databases read as version 0 and the upgrade stops at
  script 208 (`qFatal`). Together with item 20, no database from 208 or older
  can be upgraded; every release from 209 on upgrades cleanly to 262.
- **Fix in C++:** probably not worth it; databases that old are unlikely to
  still be in use.

## 110. Fill and Perspective: MIXER MIPMAP gets 400 on CasparCG 2.4

- **Where:** `CasparDevice::setFill` and `setPerspective` (both overloads)
  write `MIXER c-l MIPMAP 0` (or `1`) before every FILL or PERSPECTIVE, also
  from the Stop/Clear resets and the movie/still transform.
- **Effect:** CasparCG 2.4 has no MIPMAP command: every Fill or Perspective
  item, and every clip with a transform, gets a `400 MIXER ERROR` reply
  first. The FILL that follows still works. Seen on a real 2.4.3 server
  (live run, 2026-12-11).
- **Fix in C++ (decided, nick 2026-12-11: fix both):** send `MIPMAP 1` only
  when the item has Use Mipmap on, never `MIPMAP 0`. In
  `oracle/decided_fixes/apply.py`. A 2.0 server that had mipmapping on keeps
  it after the item's Stop.
- **Rust:** the same (`caspar_amcp::commands::with_mipmap`).

## 111. File Recorder: the recorded frames are shown as seconds

- **Where:** `RundownFileRecorderWidget::updateOscWidget` passes
  `fileModel.getTime()`, which `frameSubscriptionReceived` set from the
  server's `file/frame` (a frame count), to `OscTimeWidget::setTime` and to
  the Activity panel's `PlaybackProgressEvent` as seconds.
- **Effect:** after 1.3 s of recording at 25 fps the row shows 00:00:32:00;
  the time runs 25 (or 50) times too fast.
- **Fix in C++ (decided, nick 2026-12-11: fix both):** pass frames / fps.
  In `oracle/decided_fixes/apply.py`.
- **Rust:** the same (`RecorderOscUpdate::seconds`).

## 112. Clear Output: a clip cleared while it plays shows FROZEN

- **Where:** the movie widget's `channelCleared` handler only stops its
  auto-loop; `playing` stays true and the frozen timer keeps running.
- **Effect:** three seconds after Clear Output (or a layer clear) on a clip
  that was playing, the row shows FROZEN, the status line shows the red
  FROZEN message and Server Status flashes the channel's lock button.
- **Fix in C++ (decided, nick 2026-12-11: fix both):** the handler also stops
  `frozenTimer`, forgets the last time change, clears a raised FROZEN and
  marks the clip `cleared` until the next play: a 2.4.3 server's last report
  comes about 20 ms after the CLEAR and would otherwise arm the watch again.
  In `oracle/decided_fixes/apply.py`.
- **Rust:** the same (`Engine::channel_cleared`, `FrozenWatch::cleared_run`).

## 113. Embedded transform: an item with a rotation is mostly off the screen

- **Where:** `TransformData::applyDeferred` sends `ANCHOR 0.5 0.5` with a
  rotation, and `FILL 0 0 1 1` when Fill is not ticked.
- **Effect:** the server puts the anchor point at the fill's position, so
  the middle of the picture lands in the top left corner of the screen and
  three quarters of it are gone. The same with Anchor alone. Seen in
  pictures taken off 2.4.3 and 2.5.0.
- **Fixed in C++** (`oracle/decided_fixes/apply.py`, nick 2026-12-22):
  without a fill of its own, send the fill at the anchor (`FILL 0.5 0.5 1
  1`).
- **Rust:** the same (`TransformData::placement`).

## 114. Embedded transform: an entrance never starts from its From value

- **Where:** `TransformData::applyEntrance` sends only `To`; nothing sends
  `entrance.from`.
- **Effect:** a fade from 0 to 1 does nothing unless Opacity is ticked and
  set to 0 as well.
- **Fixed in C++** (`oracle/decided_fixes/apply.py`, nick 2026-12-22): send
  From before the content, in the deferred block in place of the item's own
  value, or alone when nothing else is set.
- **Rust:** the same (`Entrance::start`).

## 115. Five easing curves are refused, and the item does not play

- **Where:** the entrance's tween list in `InspectorTransformWidget` offers
  `EaseInExponential`, `EaseOutExponential`, `EaseInOutExponential` and
  `EaseOutInExponential`; the server's names end in `Expo`. `EaseOutInBack`,
  in this list and in the `Tween` table every other item uses, is
  `EaseOutIntBack` on the server (a slip in `common/tweener.cpp`, 2.3 to
  2.5).
- **Effect:** the server answers `403`. An entrance does not run. A clip or
  still played with a transition and `EaseOutInBack` is **not played at
  all** (`PLAY 1-10 X MIX 25 EaseOutInBack RIGHT` gives `403 PLAY FAILED`).
- **Fixed in C++** (`oracle/decided_fixes/apply.py`, nick 2026-12-22): every
  command translates the name on its way out (`Common/TweenNames.h`); the
  lists and the rundown files keep the client's names.
- **Rust:** the same (`caspar_common::tween_names`).

## 116. Embedded transform: blend modes of two words are Normal

- **Where:** `TransformData`'s blend mode names have no underscore
  (`SoftLight`); the server's do (`Soft_Light`), as the `BlendMode` table
  has them.
- **Effect:** ten of the 29 modes play as Normal, with a `202` reply. Only a
  rundown file can set an embedded blend mode; the Inspector has no field.
- **Fixed in C++** (`oracle/decided_fixes/apply.py`, nick 2026-12-22): use
  the server's names.
- **Rust:** the same (`BLEND_NAMES`). `Soft_Light` itself is not implemented
  by the server, 2.4 and 2.5 alike: it draws Normal.

## 117. Extract Transforms: clip, crop and anchor are lost

- **Where:** `RundownTreeWidget::extractTransforms` makes no rows for clip,
  crop and anchor, then clears the item's whole `TransformData`.
- **Effect:** those three are deleted with no row to show for it, and an
  extracted rotation has no anchor row to turn about.
- **Fixed in C++** (`oracle/decided_fixes/apply.py`, nick 2026-12-22): make
  rows for them, and for the anchor and fill an item with a rotation plays
  with (item 113); keep a Fill's mipmap, and leave on the item what has no
  row (perspective, levels, blend mode, keyer, entrance).
- **Rust:** the same.

## 118. Embedded transforms leak out of their item

- **Where:** `RundownXWidget::executePlay` sends an item's `MIXER` commands
  and then its `PLAY`; an item without transforms sends no `MIXER` at all.
- **Effect:** three leaks. The settings stay on the layer for whatever plays
  there next (`CLEAR` does not take them away either). They reach the picture
  on air as well, which jumps for a frame or more before the new clip is
  there. An AutoPlay clip that waits behind another (`LOADBG ... AUTO`) sends
  its settings at once, so the clip in front wears them to its end. Seen frame
  by frame in recordings of 2.4.3 and 2.5.0.
- **Fixed in C++** (`oracle/decided_fixes/apply.py`, nick 2026-12-22: "we want
  to have the embedded transforms behave just like their name. contained
  within the object"): `Caspar/LayerTakes.h`, between the items and the
  device. Every item clears the layer's mixer first. When the settings change
  under a picture, the new content is loaded behind it (`LOADBG`) and taken
  together with its settings once the server's OSC report shows it there (a
  clip 40 ms after that). They go out as the report arrives: the server sends
  it just before it draws the next frame, so they have nearly a whole frame to
  land in. Without reports they go 100 ms after the `LOADBG`. The settings of an item that waits
  with AUTO wait until 60 ms before the clip in front ends. A mixer row works
  on what is on air when it is played, so Extract Transforms puts its rows
  below the item, the Commit last.
- **Not covered:** a template (`CG ADD` cannot be loaded behind) and an AUTO
  item whose clip in front has reported no time. During a MIX, PUSH, SLIDE or
  WIPE the server draws both pictures as one layer with one set of settings.
  The settings and the `PLAY` are separate commands: without OSC reports about
  one hand-over in fifty shows a single frame between them. With them there was
  none in over 2,000 on 2.4.3 and 2.5.0, on a server on the same machine.
- **Rust:** the same (`caspar_playout::Takes`).
