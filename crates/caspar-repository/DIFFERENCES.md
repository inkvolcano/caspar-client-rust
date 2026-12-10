# caspar-repository: differences from the original

The original is `src/Repository` (RrupDevice, RepositoryDevice,
RepositoryChangeModel). `tests/rrup_oracle.rs` replays the script the
original was run through (`oracle/repository/`) and compares every signal and
every byte the server received. `tests/differential.rs` runs random RRUP
streams (UTF-8 and separators split across reads, cut-off messages, unknown
and malformed commands, invalid UTF-8, Unicode white space, payloads up to
2 MB, dropped connections) through the port and through the original
(`oracle/repository/differential_oracle.cpp`); every change, its order, and
every SUBSCRIBE line match, apart from the differences below.

## Deliberate

- **A malformed ADD or REMOVE is skipped.** The original reads lines 1 and 2
  of the message without checking they exist, and crashes on `ADD\r\nid`
  or `REMOVE` alone. The port logs a warning and carries on. <!-- difference: repository/malformed-add-or-remove-skipped -->
- **A message cut off by a lost connection is dropped on reconnect.** The
  original keeps the unfinished bytes and glues them to the front of the
  first message on the new connection, which turns that message into
  garbage (an ADD the rundown would then insert). The port starts each
  connection with an empty buffer. <!-- difference: repository/message-cut-off-lost-connection-dropped -->
- **Each connection is decoded as a new stream.** The original keeps one
  UTF-8 decoder for the device's life, so it drops a byte order mark only at
  the start of the first connection: a server that starts every connection
  with one has the first message of each later connection ignored
  (`\u{FEFF}ADD` is not `ADD`). The port drops the mark at the start of every
  connection. Found by the differential test. <!-- difference: repository/each-connection-decoded-new-stream -->
- **`SUBSCRIBE` does not re-substitute `%1`/`%2` inside the rundown name.**
  The original uses chained `QString::arg`, so a rundown named `a%1b` sent
  the profile name in place of `%1`. Same rule as the AMCP command builders
  (PORTING.md, *Deliberate differences*). <!-- difference: repository/subscribe-does-not-re-substitute-1 -->

- **Disconnect cancels a pending retry.** The original's `disconnectDevice()`
  left the five-second retry timer running, so a device disconnected while it
  was retrying (or within five seconds of a Connect) connected again by
  itself. The port cancels the retry, the same rule caspar-amcp follows
  (`crates/caspar-amcp/DIFFERENCES.md`), so both kinds of device stay down
  once told to disconnect. <!-- difference: repository/disconnect-cancels-pending-retry -->

## Kept

- `disconnectDevice()` reports a connection change even when it was not
  connected, as the original does. <!-- difference: repository/disconnectdevice-reports-connection-change-even-when -->
