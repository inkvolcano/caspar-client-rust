# Concurrency checks (item 355)

The client runs one UI thread (egui) and one tokio runtime (`ClientCore`'s)
for the servers, OSC, GPI, the library and the sheets. This page says how
the parts they share are checked, and what is not.

## Loom models: `crates/caspar-core/tests/loom.rs`

[Loom](https://docs.rs/loom) runs a model under every interleaving of its
threads, up to a preemption bound. The models run the real code: built with
`--cfg caspar_loom`, the primitives of the checked modules come from
`caspar_core::sync::shim` as loom's (`Arc`, `Mutex`, atomics, and an
unbounded channel with tokio's API built on them, `sync::loom_mpsc`).
Without the cfg they are std's and tokio's, and the test file is empty.

```text
RUSTFLAGS="--cfg caspar_loom" CARGO_TARGET_DIR=target/loom \
  cargo test -p caspar-core --test loom --release
LOOM_MAX_PREEMPTIONS=5 ...   # deeper; the default is 3 (under 1 s)
```

Use a separate target directory: the cfg rebuilds every crate.

| Model | Checks |
|---|---|
| `concurrent_publishers_reach_every_subscriber_in_one_order` | `Bus<T>`: two publishing threads, two subscribers; every event reaches both, each publisher's in order, and both subscribers see one order |
| `subscribing_and_dropping_while_publishing` | `Bus<T>`: a subscription dropped and one made while another thread publishes; the late one gets a suffix, nothing twice, the same relative order |
| `a_waiting_subscriber_wakes_for_each_event_and_ends_with_the_bus` | `Subscription::recv` wakes for each event and ends with `None` when the bus goes |
| `gpi_events_and_the_connected_flag_under_pumping` | `GpiRuntime::pump` against the device task: pulses and connection changes once each, in order; `is_connected` answers the last change |
| `gpi_commands_keep_their_order_and_the_worker_ends_with_the_handles` | `GpiHandle` commands from two threads arrive whole and in each thread's order; the worker's queue ends once every handle is gone |

A model that breaks the bus's locking (sending outside the lock) fails the
first two models; this was checked when they were written.

## Real-thread tests

* `crates/caspar-amcp/tests/connection.rs`
  `writes_from_many_threads_arrive_whole_and_in_each_threads_order`: six OS
  threads write 300 long commands each on one `AmcpConnection` while the
  server reads slowly; every line arrives once, whole, in each thread's
  order. The connection's write buffer lives inside its task and is never
  shared, so the handle-to-task channel is the only shared part; loom is not
  used for it because the task is tokio I/O.
* `close_ends_the_task_in_every_state` (same file): `AmcpConnection::close`
  ends the task when idle, between attempts and connected (after flushing a
  last write).

## Task-leak check: every task ends on quit

`crates/caspar-ui/tests/shutdown.rs` asserts
`ClientCore::tasks_left_at_shutdown() == Some(0)`: after every shutdown
stage has run (caspar-shutdown order), no task is left on the runtime for
`shutdown_timeout` to cancel. `shutdown_library` waits up to 100 ms for
stopped tasks to end and logs `N task(s) still running at shutdown`
otherwise.

Four tasks used to be left; each now ends:

| Task | Why it stayed | Now |
|---|---|---|
| Sheet resolver's 10-second tick | an endless loop holding a clone of the resolver | `SheetDataResolver::stop`, in the SheetCache stage |
| Sheet resolver's warm queue | the same | the same |
| Each server connection's task | idle after the disconnect, kept by the device manager's handles | `DeviceManager::close` -> `CasparDevice::close_device` -> `AmcpConnection::close` |
| Each server's event forwarder | waited on the connection's events | ends when the connection task ends |

`DeviceManager::close` also stops the timed-lock ticker. The server hears
the same as before (a disconnect, after the buffered writes).

To find a task that stays: the simplest way is a drop guard printing at the
end of each candidate `spawn(async move { ... })` and running the shutdown
test with `--nocapture`.

## Not modelled

* The tokio internals themselves (channels, timers, I/O): trusted.
* `wake::wake` (a std `RwLock` around the window's waker): read-mostly,
  written once at startup.
* The Mutex/channel pairs inside the window's hosts (`OnAirHost`'s OSC
  Output queue, the relay and repository hosts) run on the UI thread with
  results coming back over channels; they are covered by their own tests
  and the soak run, not by loom.
