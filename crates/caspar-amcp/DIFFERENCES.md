# caspar-amcp: differences from the original

The original is `src/Caspar` (AmcpDevice, CasparDevice) and the AMCP command
builders. The workspace-wide list is in PORTING.md, *Deliberate differences*;
this file repeats the ones that are about the connection so they sit next to
caspar-repository's.

## Deliberate

- **Disconnect cancels a pending reconnect.** The original's five-second
  timer kept running after `disconnectDevice()`, so a device disconnected
  within five seconds of a Connect (or while retrying) connected again by
  itself. caspar-repository follows the same rule
  (`crates/caspar-repository/DIFFERENCES.md`).
- **Each connection starts with fresh line and decoder state.** The original
  kept a half-read line across a reconnect and glued it to the new server's
  first reply.

## Kept

- `resolveIpAddress()` returns anything `QHostAddress` accepts as it was
  written (`127.1`, ` 10.0.0.5 `, `fe80::1%eth0`) without a lookup, and
  "localhost" as `127.0.0.1`. The check is `qtcompat::ip::HostAddress`, not
  Rust's `IpAddr` parser, which rejects those forms and would send them to
  DNS.

## Method parity

Checked by `tools/method-parity-audit.py` (report: `docs/method-parity.md`). `AmcpDevice` is
`AmcpConnection`; `CasparDevice`'s command methods are the builders in `commands`, its signals
`notify::DeviceEvent`. Members with no Rust counterpart, and why:

- `CasparDevice::mediaInfoChanged`: declared in the original but never emitted (no `MINFO`
  reply is parsed), so nothing could listen to it.
