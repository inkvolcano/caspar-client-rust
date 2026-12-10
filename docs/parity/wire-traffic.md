# Wire traffic on connect and at idle: C++ vs Rust (item 413)

Everything each client sends while it connects to a server and then sits
untouched, recorded from the outside and compared byte for byte. The C++
client is inkvolcano/casparcg-client `main` built with its own CMake; the
Rust client is `target/release/caspar-client`.

```
oracle/wire/build.sh /path/to/casparcg-client            # every scene, ~25 min
oracle/wire/build.sh /path/to/casparcg-client late reconnect
CPP_BINARY=/path/to/Shell/casparcg-client oracle/wire/build.sh /path/to/casparcg-client
```

The oracle nightly runs it (`wire`). It needs what `oracle/smoke/build.sh`
needs, plus `tcpdump` and `strace`.

## How it is recorded

Each client gets a fresh home and database (created by a first start), one
server `Server` at 127.0.0.1 on a free port, and free ports for its OSC
listeners. Nothing else is set: auto refresh, thumbnails and the rest are a
fresh database's defaults unless the scene says otherwise. Both clients run
at once, each on its own Xvfb display, against their own servers.

- `oracle/wire/wire_server.py` is the server. It writes down every byte the
  client sends on each AMCP connection, line by line with the terminator
  (`conn 1 > VERSION SERVER\r\n`), and answers as a 2.3 server with one
  channel, two clips, one template and, in the idle scenes, two thumbnails.
  It also serves an HTTP proxy that the client is given in `http_proxy`,
  `https_proxy` and `all_proxy`, which records each request head and refuses
  it, so the update check is recorded without reaching the internet.
- tcpdump on loopback records every connection attempt (`SYN`) and refusal
  (`RST`), including attempts at a port nobody listens on.
- strace records the client's network system calls: which sockets it opens,
  where they connect or bind, and every socket option it sets.

`oracle/wire/compare.py` turns the three into one transcript per client
(`compare.py transcript <dir>`) and compares two of them:

- the events must be the same, with the same bytes, in the same order;
- each event's gap from the client's previous event must agree within 0.4 s
  or 1 % (4 s for the first, which depends on how long each program takes
  to start). Server-side events (`up`, `down`, the closes that go with
  them) keep their place in the order but are no client's timing;
- the two must open the same distinct sockets with the same options.
  Options approved in DIFFERENCES.md (AMCP keepalive) are named in
  `ALLOWED`; options that put nothing different on the wire (setting the
  default, keepalive with the system's two-hour idle time on an HTTP socket)
  in `NO_WIRE_EFFECT`; open differences in `KNOWN`.

## Scenes

| Scene | What happens | Length |
|---|---|---|
| `idle` | connect, then nothing, auto refresh off (the default) | 630 s |
| `autorefresh` | the same with Auto Refresh Library on, every 60 s | 630 s |
| `reconnect` | the server closes every connection 20 s after the client connected and refuses for 12 s | 75 s |
| `late` | the server starts listening 12.5 s after the client's first attempt | 40 s |

630 s rather than 600 so that no 60-second timer falls on the end of the
recording.

## What both clients send

On connect, in one burst, on the one AMCP connection:

```
VERSION SERVER\r\n
INFO\r\n
CLS\r\n
TLS\r\n
DATA LIST\r\n
THUMBNAIL LIST\r\n
```

Then, for every thumbnail the database does not hold yet, one
`THUMBNAIL RETRIEVE "<name>"\r\n`: the first 2 s after the listing, each
next one 250 ms after the previous answer (`ThumbnailWorker`).

At idle, with auto refresh off: nothing at all on the AMCP connection for
the ten minutes. No keep-alive command, no polling, no OSC subscription
(the server sends OSC to every AMCP client on its own; neither client sends
anything to ask for it). The OSC and OSC WebSocket ports are only bound.

With auto refresh on: the same six commands every 60 s, counted from the
start of the program (`LibraryManager::initialize` starts the timer), and the
two thumbnails fetched again after each, by both clients alike (with this
server's listing; why the stored rows do not match it was not looked into).

About 60 s after start, the update check: one connection to the proxy with
`CONNECT api.github.com:443 HTTP/1.1` (see below for the head).

When the server goes away: the next attempt 5 s after the drop, then one
every 5 s from the start of the previous attempt. Each attempt tries every
address the name resolves to, and then the whole list again, so a refused
attempt is two SYNs.

## Differences found, and what became of them

| # | Difference | Now |
|---|---|---|
| 1 | Each attempt: C++ tries every address twice (`QAbstractSocketPrivate::_q_startConnecting`, "Try all addresses twice"), so a refused server sees two SYNs 1 ms apart every 5 s; Rust tried once | **Fixed**: `qtcompat::socket::connect_order`, used by `caspar-amcp` and `caspar-repository` |
| 2 | AMCP and repository sockets: Rust set `TCP_NODELAY`; `QTcpSocket` leaves Nagle on (the original sets no socket option anywhere) | Repository: **fixed**, Nagle on. AMCP: kept as `amcp/tcp-nodelay` (pending nick's call): with Nagle a command written while an earlier one is unanswered waits for the server's ACK, up to its reply or delayed-ACK timer (40-200 ms), which would hold on-air commands. Same bytes and order either way. On loopback no hold shows (measured: 0.1 ms with a 100/300 ms slow reply), so the cost is only against a real server over the network |
| 3 | HTTP sockets (`caspar-web`, the updater, the Sheets reads and relay): Rust set `TCP_NODELAY`, and reqwest's keepalive (first probe after 15 s, every 15 s, 3 probes, 30 s user timeout) or none; QNAM sets keepalive with the system's timings and leaves Nagle on (`QHttpNetworkConnectionChannel::_q_connected`, its `LowDelayOption` line is commented out) | **Fixed**: `caspar-web` switches keepalive on and leaves Nagle on; reqwest clients go through `qnam_sockets` (Nagle on, keepalive at 7200 s, no interval, count or user timeout) |
| 4 | Through a proxy the update check's `CONNECT` head: C++ `Proxy-Connection: keep-alive`, `Host: api.github.com`, `User-Agent: CasparCG-Client`; Rust only `Host: api.github.com:443` | **Open**: reqwest's tunnel cannot write Qt's head. DIFFERENCES.md `updater/connect-head-through-proxy-reqwest`. Closing it means the update check on an HTTP client of the port's own (caspar-web speaks QNAM's bytes) |
| - | AMCP keepalive (10 s / 2 s / 5, 20 s user timeout) | Deliberate, approved: `amcp/tcp-keepalive` |
| - | AMCP `TCP_NODELAY` | Deliberate: `amcp/tcp-nodelay` (see 2) |

Not differences, though they look like ones:

- Qt's coarse timers fire up to 5 % early, so the C++ reconnect attempts
  come 4.75 s to 5.25 s apart where Rust's come at 5.0 s. Within the
  comparison's tolerance.
- Qt connects again on the same socket and tokio opens a new one per
  attempt; what reaches the wire (one SYN per address and try) is the same.
- reqwest arms keepalive before connecting, QNAM after a proxy tunnel is
  up; at a two-hour idle time no probe is sent in either case within any
  connection the update check makes.

## Left out

- Requests inside TLS (the update check's own GET to api.github.com) are
  not seen: the proxy refuses the tunnel. That reqwest writes header names
  in lower case where QNAM writes `User-Agent` is expected there too; it
  belongs with difference 4.
- A server reached by name with several addresses (IPv6 first, then IPv4)
  is not a scene: the container has no IPv6. The order rule is the same
  function and is covered by its unit test.
- The repository connection (RRUP) and GPI are not configured in a fresh
  database, so they are not in these scenes; the repository gets the same
  attempt order and Nagle rule as AMCP.

## Last run

2026-12-10, casparcg-client `073ece65`, this branch's release build, on
Linux under Xvfb:

```
late: same
reconnect: same
idle: same
autorefresh: same
```

(The open difference 4 is in `KNOWN`, so the proxy stream is compared up to
it.)
