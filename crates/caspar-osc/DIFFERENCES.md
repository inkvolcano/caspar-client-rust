# caspar-osc: deliberate differences from the original

- **A bundle element size of `0xFFFFFFFC` hung the OSC thread.** oscpack's
  `ReceivedBundle::Init` computes `p += 4 + elementSize` in 32 bits, which wraps
  to `p += 0`, so the receive thread spun for ever on one core with all OSC
  input dead. One UDP datagram from anything on the network did it (the
  oracle records it as `HANG`). The port drops that datagram like any other
  element that runs past the end ("packet too short for bundle element"). <!-- difference: osc/bundle-element-size-0xfffffffc-hung-osc -->
- **Two blobs, the first running past the end, crashed the client.**
  oscpack never throws the exception it builds for the first blob, then reads
  the second blob's size up to 4 GB past the datagram (SIGSEGV; C++ known
  issue 49). The port reads nothing past the datagram; the outcome is the
  same as oscpack's wherever oscpack survives, and the differential test
  accepts the oracle's `CRASH` only for such datagrams. <!-- difference: osc/two-blobs-first-running-past-end -->
- **A message too long for `OscSender`'s 256 byte buffer ended the client.**
  oscpack threw `OutOfBufferMemoryException` out of `send`, uncaught. The port
  returns `SendError::Encode` at exactly the same lengths and sends nothing. <!-- difference: osc/message-too-long-oscsender-s-256 -->
- **A host name that did not resolve was sent to 0.0.0.0.** `gethostbyname`
  failing left the address 0, which reaches this machine on Linux. The port
  returns `SendError::Resolve`. <!-- difference: osc/host-name-did-not-resolve-sent -->
- **The control listener's 400 ms batch timer is not ported.** Since upstream
  #195 control messages are dispatched at once and nothing fills that batch. <!-- difference: osc/control-listener-s-400-ms-batch -->
- **Subscription handlers run on a snapshot of the subscribers**, after the
  registry's lock is released, so a handler may subscribe or unsubscribe. A
  subscription dropped by an earlier handler in the same dispatch is not
  called. In the original either invalidated the iterator `dispatch` was
  using (a use-after-free for the dropped one). <!-- difference: osc/subscription-handlers-run-snapshot-subscribers -->
- **A monitor batch interval of 0 (or less) is 1 ms.** `OscRefreshRate` is
  `toInt()` of a setting; Qt's `singleShot(0)` flushed on every event-loop
  pass, and tokio's interval cannot be zero. <!-- difference: osc/monitor-batch-interval-0-or-less -->
- **The WebSocket listener has limits.** `QWebSocketServer` took any number
  of connections, waited for a handshake as long as the client liked and
  accepted messages up to 2 GB, so one machine on the network could hold
  every handle or all memory. The port (item 371) drops a handshake not
  complete within 10 seconds, serves at most 256 connections (32 from one
  address) and closes more as they arrive, and closes a connection that
  sends a message or frame over 1 MiB (fragments count together). Other
  connections are not affected. A failed accept waits 100 ms instead of
  spinning. On purpose there is **no idle timeout** after the handshake:
  a connected client may stay quiet as long as it likes, as
  `QWebSocketServer` allowed, so a quiet controller (Companion, say) is
  never dropped mid-show. Do not add one; the per-address cap bounds idle
  connections. <!-- difference: osc/websocket-limits -->
- **A monitor batch holds at most 65,536 paths.** Every datagram from
  anywhere added its paths to the batch, so a flood of distinct paths grew
  it without bound until the next flush (and `OscRefreshRate` can be large).
  Past the limit, messages for paths already in the batch still update it;
  others are dropped and counted in one log line per batch (a server sends
  every path again each frame, so the next batch has them). A server
  reports a few thousand paths. <!-- difference: osc/monitor-batch-path-cap -->

Kept on purpose, though odd: a blob whose declared size runs past the end of
its message is accepted (oscpack builds the exception and never throws it);
only the last byte of each four is checked for a string's terminating NUL;
a bundle stops at its first bad element after the messages before it were
delivered; `/controller...` counts as `/control`.

## Method parity

Checked by `tools/method-parity-audit.py` (report: `docs/method-parity.md`). Members with no
Rust counterpart, and why:

- `OscThread::*`: the QThread that ran oscpack's `SocketReceiveMultiplexer`. Each listener is a
  tokio task (`listener::bind_control`, `bind_monitor`, `websocket::bind_websocket`), stopped by dropping its `ListenerHandle`. <!-- difference: osc/oscthread-qthread-ran-oscpack-s-socketreceivemultiplexer -->
- `OscSubscription::notifySubscriber`, `OscSubscription::subscriptionReceived`: the registry
  called `notifySubscriber`, which emitted `subscriptionReceived` to the widget's slot. Here the
  widget hands its handler to `OscSubscription::new` and `OscSubscriptionRegistry::dispatch`
  calls it directly, with the same path and arguments. <!-- difference: osc/oscsubscription-notifysubscriber-oscsubscription-subscriptionreceived-registry-called -->
