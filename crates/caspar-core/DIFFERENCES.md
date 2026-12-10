# caspar-core: deliberate differences from the C++ client

Ported from `src/Core` at inkvolcano/casparcg-client `073ece65`: `EventManager`, `Core/Events`,
`DeviceManager`, `LibraryManager`, `ThumbnailWorker`, `GpiManager`, `OscDeviceManager`,
`OscWebSocketManager`.

## Shape

- **Signals are queued, not called.** A Qt direct connection runs the slot before `emit`
  returns. Here every subscriber has its own unbounded queue (`bus::Bus`) and reads it when
  it next runs; nothing is dropped and each subscriber sees events in firing order. The one
  place the original depended on the slot having run first is kept synchronous:
  `DeviceManager::on_device_added` runs before the server is told to connect, so the library
  cannot miss the server saying it is connected.
- **`fireRundownItemSelectedEvent` does not time its listeners.** The original logs a
  selection whose listeners took 40 ms or more. Listeners no longer run inside the call, so
  there is nothing for it to measure.
- **No global instances.** `Q_GLOBAL_STATIC` managers are ordinary values the application
  builds once.
- **Pointers in events are handles.** `QTreeWidgetItem*` is `ItemId`, `QWidget*` is
  `WidgetId`, `AbstractCommand*` is `CommandRef` and `LibraryModel*` is `LibraryModelRef`
  (shared, so the Inspector still writes through it).
- **One `fire` for every event.** The original's hundred one-line `fireXEvent` methods are
  `EventManager::fire(event)`. The ones that did more than emit are still methods.
- **`LibraryManager` is driven, not signalled.** Its slots are methods; `run()` (a tokio
  task) or `pump()` (the caller's own loop) calls them one at a time, as the GUI thread did.
- **OSC events reach the registry through one dispatcher.** The original's listeners call
  `OscSubscriptionRegistry::getInstance().dispatch` themselves, on the main thread. The
  `caspar-osc` listeners send events down a channel; `osc::OscDispatcher` is its other end and
  calls `dispatch`, driven by `run()` (a tokio task) or `pump()` (the caller's own loop). The
  registry is the one handed to `OscListeners::new`, not a global.
- **`GpiManager::reinitialize` is async**, because `caspar_gpi::GpiDevice::reset` is.

## Behaviour

- **`OscDeviceManager` holds a real sender.** The original sets `oscSender` to a null
  pointer and never creates one; OSC Output items call `send` through null, which works only
  because `OscSender::send` touches no member.
- **A negative `OscRefreshRate` still delivers monitor events.** In the original
  `QTimer::singleShot` refuses a negative time ("Timers cannot have negative timeouts"), the
  batch is never handed over and every monitor subscription (timecode, audio levels) stays
  silent until the setting is put right and the client restarted. Here it is treated like 0:
  `caspar-osc` hands a batch over every millisecond.
- **Starting an OSC listener that is already running stops the first one.** The original
  leaks it, still bound and still delivering. Nothing starts a listener twice.
- **`GpiManager::reinitialize` before `initialize` initializes.** The original dereferences
  a null device.
- **An `INFO` line of one word gives no channel format.** The original indexes
  `split(" ")[1]` without looking. The channel is still counted.
- **A thumbnail whose server has settings but no connection is dropped** like one whose
  server is gone. The original dereferences null; the two maps are kept together, so this
  cannot be reached in either.
- **A media row with no date is stored with a NULL timestamp.** The original stores NULL
  when the listing had no date field and `''` when it had an empty one. `caspar_amcp::CasparMedia`
  has an empty string for both; NULL is by far the usual case and is what is written.
- **A removed server is let go of by hand.** The original's connections end when the removed
  `CasparDevice` is destroyed. Here something else may still hold it, so `LibraryManager`
  stops listening when `DeviceRemoved` arrives; signals from it still queued are dropped.

## Kept on purpose

- A thumbnail answer that arrives after its two seconds is stored under the name asked for
  next, and the answer to that next request is then not listened for. The reply carries no
  name. The next refresh that finds the file changed puts it right.
- `DeviceManager::refresh` decides which server is old by address alone and which is new by
  name alone: a changed port is not followed, and a renamed server is connected a second
  time under its new name.
- A rundown item of type `FOCUSGATEWAY` cannot be added by type: it is not in the original's
  list.
- An auto-refresh interval of 0 refreshes without pause, as a 0 ms `QTimer` does. Settings
  default to 60 seconds.
- `"true"` is the only value that switches a setting on; a port or rate that is not a
  number is 0, not the default.

## Fidelity checks

Nothing in this crate writes to a wire or to disk except through caspar-amcp and caspar-db,
which have their own oracles, so there is no Qt oracle here. Three tables are instead taken
from the C++ source with `sed` and compared in `tests/event_manager.rs`:
`tests/golden/signals.golden` (the 89 signals), `new_item_labels.golden` (the label a new item
of each type starts with) and `rundown_types.golden`.

## To move at merge

- `src/qt.rs`: `QtKey` (a `QMap<QString, _>` key ordered by UTF-16 code unit) and `to_int`
  (`QString::toInt()` without `ok`) belong in `qtcompat`.
- `CommandRef` stands in for caspar-commands' command type. `deps::rundown` and
  `deps::osc_defaults` are caspar-common's (`global::rundown`, `global::osc`). The database, server, GPI and OSC traits in `deps` are
  implemented for the real crates (`caspar_db::Database`, `AmcpDevice`, `caspar_gpi::GpiDevice`,
  `osc::OscListeners`); `tests/end_to_end.rs` runs all of them together.
