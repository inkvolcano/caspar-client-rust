# Long shows and live changes (work items 300-303)

What happens over a long show and when Settings change under a running
window, in the C++ client (read at the ORIGINAL_COMMIT pin, 073ece65) and in
the Rust client, with the tests that hold the Rust side to it.

## 300. Log files over a long show

| | C++ (`messageHandler`, `LogRetention.h`, `LogViewerDialog`) | Rust |
|---|---|---|
| Name | `~/.CasparCG/Client/Logs/Client_yyyy-MM-dd.log`, local date | the same (`caspar_log::file`) |
| Day rollover | the open file is closed and the new day's opened at the first line after midnight (the date is read for every line) | the same; the date is the line's own timestamp's |
| Old logs | deleted when older than `LogDays` (30 unless set): once the setting is read at start, and at each new day's first line. Only `Client_<real date>.log` names; a file dated in the future stays | the same |
| Size | not limited. Every AMCP command and the first line of every reply (`qDebug` in `AmcpDevice::writeMessage` and `CasparDevice::sendNotification`) and every OSC control message is a line; OSC monitor messages are not logged | the same lines (docs/log-messages.md) |
| Log Viewer, today's file | re-read every 2 s from where it stopped; a file that got shorter is read from the top | the same |
| Log Viewer over midnight | `follow` decides "today" by the clock and `fillDays` runs only when the dialog opens: the viewer keeps yesterday's file, no longer followed, and today's is not listed until Show Log is opened again | the same (`log_viewer::tests::at_midnight_...`) |
| Log Viewer, a character cut by a read | each read decoded alone (`QString::fromUtf8`): `�` marks | held for the next read (difference `panel-status/log-viewer-reads-split-characters-whole`) |

**How big a day's log gets.** A command and its reply are about 230 bytes of
log. The soak (`crates/caspar-soak`, now with the client's own logger
installed) measured 235 bytes per AMCP command early in a run and 227 late,
at 7.5 commands a second: 143 MiB a day at that rate. A show's rate is far
lower; a library auto-refresh adds six commands per server per interval
(about 1.4 KB each time, 2 MB a day per server at the default 60 s). The
soak's **Log growth** check fails when the log grows faster than the
traffic (more than 1.5 times the bytes per command late as early) or
projects past 4 GiB a day; the CSV has a `log_bytes` column.

## 301. Renaming or deleting a server that rundowns use

`DeviceManager::refresh` (run by every `RefreshLibraryEvent`, which Settings
fires after a server is added, edited or removed) drops a connection only
when no server in Settings has its **address**, and connects a server when no
connection has its **name**. So in both clients:

- **Renamed** (same address): the old name keeps its connection until the
  client restarts, and a second connection is made under the new name. Items
  naming either play on that server; an item on air under the old name stops
  over the old connection. After a restart only the new name connects, and
  items still naming the old one send nothing.
- **Deleted**: the connection closes. Items naming it send nothing and say
  nothing (`getDeviceByName` is null in every item's `executePlay`); the
  playout log line is still written. Their rows show the disconnected icon.
  The server's Library rows and thumbnails are deleted with it.
- **Added under a deleted server's name**: a new connection; items naming it
  play there.
- **Two servers on one address** (different ports): deleting one keeps its
  connection, because the other still has the address; a changed port is not
  followed until restart (kept, `core/devicemanager-refresh-decides-which-server-old`).

The same lookups serve the Shotbox, presets and trigger banks, which hold
server names as rundown rows do. `crates/caspar-e2e/tests/server_rename.rs`
plays all of this on two fake servers and compares with
`fixtures/server_rename.transcript`, which was checked against the C++ code
step by step.

## 302. Appearance changes while running

| Setting | C++ | Rust |
|---|---|---|
| Font size | at once (`qApp->setStyleSheet`, 150 ms after the last spin) | at once |
| Header colours | at once (`WidgetHeaderCSS::generate()`) | at once |
| Button and indicator colours | at once (`ColorCache`) | at once |
| Channel colours | new rows at once; rows already open keep their badge until reopened (`setupChannelBadge` styles it once) | every row at once (difference `ui/channel-colours-recolour-every-row`) |
| Theme | after a restart (`restartKeys`); OK offers one | after a restart; before this item the Rust window switched at once, which left the Shotbox and Simple Mode button sizes of the old theme |

`crates/caspar-ui/tests/appearance_live.rs` changes each through Settings in
the real window and compares everything the window paints (rectangles,
lines, text, colours, sizes, places) with a window started with the new
settings; nothing stale is left. It found one thing: the first dock was
planned for a guessed 900 px height, so the side panels moved by a pixel the
first time Settings (or anything else that rebuilds the layout) closed. The
first frame now plans it for the real height.

## 303. Library thumbnails at scale

- **Requests while scrolling: none in either client.** The Library and the
  Inspector never ask for a thumbnail. `THUMBNAIL RETRIEVE` is sent only by
  the thumbnail worker after a refresh finds thumbnails missing or changed
  (`StoreThumbnailsInDatabase`, on by default): one request at a time per
  server, the next 250 ms after an answer or 2 s after an unanswered one.
- **Thumbnails in memory: one.** The Preview panel shows the selected clip's
  thumbnail, read from the database when the selection changes; nothing is
  cached. The C++ rundown rows held a picture each when thumbnails were shown;
  the Rust rows show none.
- **Comparing a server's list read every stored picture** (C++
  `getThumbnailByDeviceAddress` selects `Data`), on every `THUMBNAIL LIST`
  answer. Measured on the Rust database with 50,000 clips, 25,000 of them
  with a stored 40 KB thumbnail: 1.5 s and 1,000 MB of pictures read, per
  server per refresh (the C++ client holds them as `QString`, twice that).
  The Rust client now reads only name, date and size: 0.5 s and nothing of
  the pictures (difference `core/thumbnail-list-compared-without-pictures`).
- **A second list from a server whose worker is still fetching** (its
  connection came back up between refreshes) started a second worker in C++:
  the same thumbnails were asked for twice, and both workers stored each
  answer under their own name. The Rust client gives each server one worker
  and adds the new list to it (difference `core/one-thumbnail-worker-per-server`).

`crates/caspar-core/tests/thumbnails_at_scale.rs` runs 2,000 clips by default
and the 50,000-clip show with `--ignored`: never two requests out at once to
one server, never one clip asked for twice.
