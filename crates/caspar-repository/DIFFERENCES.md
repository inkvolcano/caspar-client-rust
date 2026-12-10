# caspar-repository: differences from the original

The original is `src/Repository` (RrupDevice, RepositoryDevice,
RepositoryChangeModel). `tests/rrup_oracle.rs` replays the script the
original was run through (`oracle/repository/`) and compares every signal and
every byte the server received.

## Deliberate

- **A malformed ADD or REMOVE is skipped.** The original reads lines 1 and 2
  of the message without checking they exist, and crashes on `ADD\r\nid`
  or `REMOVE` alone. The port logs a warning and carries on.
- **A message cut off by a lost connection is dropped on reconnect.** The
  original keeps the unfinished bytes and glues them to the front of the
  first message on the new connection, which turns that message into
  garbage (an ADD the rundown would then insert). The port starts each
  connection with an empty buffer.
- **`SUBSCRIBE` does not re-substitute `%1`/`%2` inside the rundown name.**
  The original uses chained `QString::arg`, so a rundown named `a%1b` sent
  the profile name in place of `%1`. Same rule as the AMCP command builders
  (PORTING.md, *Deliberate differences*).

## Kept

- `disconnectDevice()` reports a connection change even when it was not
  connected, and leaves a pending five-second retry running, so a device
  disconnected while it was retrying connects again. The original does the
  same; the rundown that owns the device drops it rather than disconnecting.
