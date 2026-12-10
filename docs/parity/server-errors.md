# Server error replies: C++ vs Rust (item 359)

What each client shows when a CasparCG server answers a command with a
failure, for every command the window sends and every listing it asks for:
the AMCP errors 400, 401, 402, 403, 404, 500, 501 and 502, a server that never
answers, and a connection dropped in the middle of a reply. Both whole
applications were driven the same way against the same scripted server and
read back through their accessibility trees and log files.

**Result: the Rust window shows a failure where and as the C++ client does: one
line on the Server Status panel (the newest refusal, with the `_media` advice
for a `501` listing) and one log line per reply; the row still goes on air,
the Activity panel still lists it, the status bar says nothing and no message
box opens.** Every remaining difference comes from three C++ reply-parser
bugs the port fixes on purpose (C++ known issues 1, 2 and 13), two of which
this pass found to do more than was known: a refused `VERSION` rewrites the
server's channels (new issue 68) and a refused listing puts its neighbour's
header into the Library (new issue 69). Nothing had to change in the Rust
window.

## How it is checked

| | |
|---|---|
| Server | `oracle/smoke/fake_server.py` with faults: `FAKE <target> <kind>` (from the driver's own connection) makes it answer every command (`play`) or one listing (`VERSION`, `INFO`, `CLS`, `TLS`, `DATA`, `THUMBNAIL`) with a failure worded as CasparCG writes it (`400 ERROR` + the command, `401/403/404 <CMD> ERROR`, `402/501/502 <CMD> FAILED`, `500 FAILED`), with nothing (`silent`), or with half a reply and a closed connection (`drop`) |
| Scenario | `crates/caspar-e2e/tests/fixtures/server_errors.scenario`, written by `oracle/server_errors/make_scenario.py`: for each kind, a fresh client, then every command below; then every listing refused at once, per kind; then each listing alone refused with 501 and with 404. Rundown: `playout_window.xml` (item 160) |
| Read back | after each step, `oracle/server_errors/surfaces.py` reads the window over AT-SPI: every text naming a failure code, a reply header, `_media` or a lost connection, and every window or dialog besides the main one (C++ message boxes are top-level windows, egui's are inside the main one); plus the client's new log lines that are warnings, errors or non-2xx `Received message` lines |
| C++ | `oracle/server_errors/build.sh <casparcg-client>`: the whole application under Xvfb with an AT-SPI bus, captured twice; the two must agree. Result: `fixtures/server_errors.transcript` |
| Rust | `oracle/server_errors/rust.sh`: the same driver on `target/release/caspar-client`, compared by `oracle/server_errors/compare.py` with the C++ capture, less `fixtures/server_errors.differences` (each excused line names its C++ issue) |
| CI | `crates/caspar-client/tests/e2e/server_errors.rs` (operator e2e, all OSes): a refused F2 shows `404 PLAY ERROR` on the Server Status line, the row still goes on air, no dialog; the next refusal replaces it; after a `400` the window still hears the server |

Commands: `LOADBG`, `PLAY`, `PAUSE`, `RESUME`, `STOP`, `CLEAR` (layer and
channel), `MIXER CLEAR`, `CG ADD`, `CG UPDATE`, `CG NEXT`, `CG STOP`,
`MIXER OPACITY`, `ADD FILE`, `REMOVE` and a Custom Command row (F3, F2, F4,
F4, F1, F10, F12 on a movie; F2, F6, F5, F1 on a template; F2 on an opacity
row; F2 and F1 on a file recorder; F2 on a custom command). The visible
outcome does not depend on the command, only on whether it is a listing.

## What each client shows

| Server answers | Server Status line (tooltip: all standing) | Log | Row, Activity, status bar | Message box | C++ | Rust |
|---|---|---|---|---|---|---|
| 401, 402, 403, 404, 500, 502 to a command | the reply line (`404 PLAY ERROR`), newest replaces older | `[D] Received message from <host>:<port>: 404 PLAY ERROR\r\n` | unchanged: on air / listed as if answered | none | first refusal as shown; later ones keep the first line (issue 2) | each refusal as itself |
| 501 to a command | as above, no advice (it is not a listing) | as above | unchanged | none | as above | same |
| 400 to a command | `400 ERROR` | `... 400 ERROR\r\n` | unchanged | none | after it, nothing from that server is read until restart: no more lines, no Library refresh (issue 1) | keeps reading |
| no reply | nothing | nothing | unchanged | none | same | same |
| connection drops mid-reply | nothing; both reconnect 5 s after the drop, and commands sent meanwhile are dropped | nothing (the half line is not logged) | unchanged | none | the half line is glued to the first line after the reconnect, which logs the `VERSION` reply's second line as a reply (issue 13) | the half line is dropped |
| 501 to `CLS`, `TLS`, `THUMBNAIL LIST` | the line plus " - the server cannot scan its media or template folder, so the Library will be empty. Usually a stale _media cache: ..." | as above | unchanged; that listing empty | none | shown; the next listing is misread (issue 69) | same, next listing read correctly |
| 4xx/5xx to `DATA LIST` alone | the line | as above | unchanged | none | **not shown** (issue 69) | shown |
| 4xx/5xx to `VERSION` or `INFO` alone | the line, cleared when the next listing comes back (the C++ `StandingFailures` rule) | as above | unchanged | none | stays; a refused `VERSION` also saves the server as two channels, channel 1 `INFO` (issue 68) | cleared, channels untouched |
| every listing refused at once | the newest (`THUMBNAIL LIST`) | one line per listing | Library empty | none | every refusal after the first is shown and logged as the first, `VERSION` (issue 2) | each as itself |

In both clients a refusal clears when that server answers the same listing
again or answers any listing (for a non-listing refusal), and the panel asks
again every 30 s while one stands.

## Capture result

32 client runs, 413 steps. `compare.py` compares each run: everything that is
not about a reply exactly (the AMCP lines sent, windows and message boxes,
warnings, other texts), the first failure the Server Status line shows
exactly, and later reply lines by surface and code, because the C++ client
names those after the first failure (issue 2) and stops hearing after a `400`
(issue 1). The two C++ captures agree on that basis; they differ only in
which stale line issue 2 shows, which depends on the C++ refresh timer. The
Rust capture run on its own matches in all 32 runs, with the single-listing cases excused
line by line in `fixtures/server_errors.differences` (issues 68 and 69).

## Not compared

- The text of the Server Status panel's other rows (connection dot, version)
  and of the Activity panel and row badges: their accessibility trees differ
  in shape between Qt and egui, so they are compared by what drives them
  instead. Neither client looks at a reply to change them: C++
  `ActivityPanelWidget` and the rundown widgets listen to the client's own
  `ChannelActivityEvent`s and connection changes, never to
  `responseChanged`/`commandFailed` (whose only listener is
  `ServerStatusPanelWidget::commandFailed`); the e2e test checks the Rust row
  goes on air after a refusal.
- `THUMBNAIL RETRIEVE` and `CINF`, which the window asks only on demand.
- More than one server (the line is then prefixed with the server's name, in
  both: `caspar_common::standing_failures` is the port of `StandingFailures.h`
  and its oracle covers that).

## Harness notes

- The Rust window's arrow keys were ignored for a whole client run in 4 of
  about 80 starts while other captures or a build ran at once (the F-keys
  then acted on row 1), and in none of 54 starts on a quiet machine. Not traced;
  the C++ client never showed it. Run the Rust capture alone.
- Between runs the driver removes `~/.CasparCG/Client/AutoSave`: a client
  stopped by the driver leaves copies, and the C++ client then asks Recover
  Rundowns in a modal box before it connects.
- `pyatspi` is built for the system Python (`SURFACES_PYTHON`, default
  `/usr/bin/python3.12`). Packages: `at-spi2-core dbus python3-pyatspi` on top
  of `oracle/smoke/build.sh`'s list.
