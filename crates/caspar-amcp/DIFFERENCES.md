# caspar-amcp: differences from the original

The original is `src/Caspar` (AmcpDevice, CasparDevice) and the AMCP command
builders. The workspace-wide list is in PORTING.md, *Deliberate differences*;
this file repeats the ones that are about the connection so they sit next to
caspar-repository's.

## Deliberate

- **The reply parser resets after every reply, failed ones included.** The
  original returns early for codes 400 and up and skips `resetDevice()`
  (`CasparDevice.cpp:681-692`; C++ known issues 1 and 2). After a `400` it
  hears nothing more from that server until restarted, so the Server Status
  line keeps the `400 ERROR` and the Library stops refreshing; after any
  one-line failure every later reply is logged, and every later refusal is
  shown, with the first failure's line, until a listing comes in. Here each
  reply is logged and shown as itself (docs/parity/server-errors.md). <!-- difference: amcp/parser-resets-after-failed-reply -->
- **Disconnect cancels a pending reconnect.** The original's five-second
  timer kept running after `disconnectDevice()`, so a device disconnected
  within five seconds of a Connect (or while retrying) connected again by
  itself. caspar-repository follows the same rule
  (`crates/caspar-repository/DIFFERENCES.md`). <!-- difference: amcp/disconnect-cancels-pending-reconnect -->
- **Each connection starts with fresh line and decoder state.** The original
  kept a half-read line across a reconnect and glued it to the new server's
  first reply. <!-- difference: amcp/each-connection-starts-fresh-line-decoder -->

- **A write never waits for the server** (`connection.rs`). Commands go into
  a buffer that the connection task drains while it goes on reading replies
  and answering Connect/Disconnect, as `QTcpSocket` buffers. A server that
  stops reading (hung, or a half-open socket) used to stall the whole task
  in the port; the original's GUI thread did not wait either. <!-- difference: amcp/write-never-waits-server -->
- **Disconnect drops what a stalled server has not taken.** The original's
  `disconnectFromHost` waited for pending bytes to go out first; with a
  server that never read them, the socket stayed in its closing state and,
  because `connectDevice` only connects an idle socket, never connected
  again. Here Disconnect closes at once and the next Connect works. <!-- difference: amcp/disconnect-drops-what-stalled-server-has -->
- **Each try of an address is given up after five seconds**
  (`CONNECT_TIMEOUT`, which also bounds the name lookup). Qt gives each try
  30 s (`QT_CONNECT_TIMEOUT`), so a server whose packets vanish (powered off,
  unplugged, a firewall that drops) held each attempt for a minute (one
  address, tried twice) before the five-second retry could try again. Here a
  one-address server holds an attempt for 10 s (two tries of 5 s), a
  two-address name for 20 s. The next attempt starts five seconds after the
  start of the last one, as the original's timer does, or at once when the
  last one took longer. <!-- difference: amcp/one-attempt-given-up-after-five -->
- **Each address of a name gets the attempt limit, then the next is tried**
  (item 297). Qt tries the addresses a name resolves to in order and gives
  one up after `QT_CONNECT_TIMEOUT` (30 s); the port gives each five seconds.
  Before item 297 the five seconds covered the whole attempt, so a name whose
  first address never answers (an AAAA record for a server that only listens
  on IPv4, an unplugged second network card) never reached the second. <!-- difference: amcp/each-address-given-up-after-five -->
- **Server connections never go through a proxy** (item 298). Qt 6 asks the
  system for a proxy for every `QTcpSocket`; on Linux with `http_proxy` set the
  original tunnelled AMCP through it as `CONNECT host:5250`, which most proxies
  refuse, so servers never connected (known issue 78). The port always
  connects directly. <!-- difference: amcp/server-connections-never-go-through (no test: the connection has no proxy path to exercise; Qt's choice is pinned in crates/qtcompat/tests/golden/proxy.txt) -->
- **TCP keepalive is on** (`Keepalive`: first probe after 10 s of silence,
  then every 2 s, dropped after 5 unanswered; on Linux also after 20 s of
  unacknowledged writes). The original left it off, so a server that
  vanished without closing (power cut, cable pulled) looked connected for
  about fifteen minutes, and commands written meanwhile were delivered late
  in a burst if the cable came back. Now the drop is seen within about 20 s,
  shown, and retried every five seconds. A server that is alive but slow to
  answer AMCP is not affected: there is still no reply timeout, as in the
  original. <!-- difference: amcp/tcp-keepalive -->
- **`resolveIpAddress` waits at most 250 ms** (`resolve::SharedResolver`,
  used by caspar-core's `AmcpDevice`). The lookup runs on a thread of its
  own; a slower one returns empty for now and its answer is kept for the
  next call. The original looked up on the GUI thread, for each OSC filter
  it built, as long as the resolver took. <!-- difference: amcp/resolveipaddress-waits-most-250-ms -->

## Kept

- No AMCP reply timeout: a server that accepts commands and never answers is
  still connected, and an answer that comes late is handled as any other. <!-- difference: amcp/no-amcp-reply-timeout-server-accepts -->
- Commands written while a server is disconnected are dropped, not kept for
  the next connection. <!-- difference: amcp/commands-written-while-server-disconnected-dropped -->
- After a drop the next attempt is five seconds later; Connect pressed again
  while retrying does not start a second chain. "Five seconds later" is the
  original's one reconnect timer, started with each attempt and not
  restarted while it runs: when a server drops the client less than five
  seconds after the attempt that connected, the next attempt comes five
  seconds after that attempt, not five seconds after the drop (seen by the
  autoplay oracle's restart cases, work item 325). <!-- difference: amcp/after-drop-next-attempt-five-seconds -->

- `resolveIpAddress()` returns anything `QHostAddress` accepts as it was
  written (`127.1`, ` 10.0.0.5 `, `fe80::1%eth0`) without a lookup, and
  "localhost" as `127.0.0.1`. The check is `qtcompat::ip::HostAddress`, not
  Rust's `IpAddr` parser, which rejects those forms and would send them to
  DNS. <!-- difference: amcp/resolveipaddress-returns-anything-qhostaddress-accepts-written -->

## Method parity

Checked by `tools/method-parity-audit.py` (report: `docs/method-parity.md`). `AmcpDevice` is
`AmcpConnection`; `CasparDevice`'s command methods are the builders in `commands`, its signals
`notify::DeviceEvent`. Members with no Rust counterpart, and why:

- `CasparDevice::mediaInfoChanged`: declared in the original but never emitted (no `MINFO`
  reply is parsed), so nothing could listen to it. <!-- difference: amcp/caspardevice-mediainfochanged-declared-original-but-never -->
