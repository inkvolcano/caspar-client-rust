# Network resilience tests

`caspar-resilience` is a test-only crate: a fake CasparCG server
(`src/lib.rs`) that answers, goes silent, stops reading, hangs up, drops
every connection, closes its port and restarts on the same port, and the
tests that run the client against it.

| Test file | What it covers |
|---|---|
| `tests/connection.rs` | `AmcpConnection`: drop and reconnect one interval later, refused attempts (one retry chain however often Connect is pressed), a server that never replies (no reply timeout, late replies still handled), a half reply then a drop, a server that stops reading (writes, replies and Disconnect still work), a write just before Disconnect still sent, a name that stops resolving, a lookup that hangs (attempt limit), keepalive armed |
| `tests/client.rs` | `ClientCore` on the original's real five-second retry: the Server Status data goes down on a drop and up on the reconnect, the library reloads everything, a server restart, and every call the UI thread makes returns at once; `resolve_ip_address` against a hanging DNS server |
| `tests/playout.rs` | `caspar_onair::OnAir` playing an autoplay group while its server restarts: only what was due while it was down is lost, the rest plays on the new connection on time, and the group plays again afterwards |
| `tests/osc.rs` | OSC monitor listener through lost, truncated and rubbish datagrams and a silent gap |

What the client does in each case, and where it differs from the C++
client on purpose, is in `crates/caspar-amcp/DIFFERENCES.md` and
`crates/caspar-core/DIFFERENCES.md`.

Not covered here: a real network path (keepalive probes and the TCP user
timeout cannot be exercised on loopback, where the kernel answers for the
peer; the test checks they are armed), and the repository connection
(`caspar-repository`), which has its own reconnect.

Run with `cargo test -p caspar-resilience`. About 20 seconds, most of it the
five-second retries in `tests/client.rs`.
