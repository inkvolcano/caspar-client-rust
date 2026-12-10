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
  cannot miss the server saying it is connected. <!-- difference: core/signals-queued-not-called -->
- **`fireRundownItemSelectedEvent` does not time its listeners.** The original logs a
  selection whose listeners took 40 ms or more. Listeners no longer run inside the call, so
  there is nothing for it to measure. <!-- difference: core/firerundownitemselectedevent-does-not-time-listeners (no test: a log line that is gone; listeners never run inside fire (core/signals-queued-not-called)) -->
- **No global instances.** `Q_GLOBAL_STATIC` managers are ordinary values the application
  builds once. <!-- difference: core/no-global-instances (no test: code shape) -->
- **Pointers in events are handles.** `QTreeWidgetItem*` is `ItemId`, `QWidget*` is
  `WidgetId`, `AbstractCommand*` is `CommandRef` and `LibraryModel*` is `LibraryModelRef`
  (shared, so the Inspector still writes through it). <!-- difference: core/pointers-events-handles (no test: code shape) -->
- **One `fire` for every event.** The original's hundred one-line `fireXEvent` methods are
  `EventManager::fire(event)`. The ones that did more than emit are still methods. <!-- difference: core/one-fire-every-event (no test: code shape) -->
- **`LibraryManager` is driven, not signalled.** Its slots are methods; `run()` (a tokio
  task) or `pump()` (the caller's own loop) calls them one at a time, as the GUI thread did. <!-- difference: core/librarymanager-driven-not-signalled -->
- **OSC events reach the registry through one dispatcher.** The original's listeners call
  `OscSubscriptionRegistry::getInstance().dispatch` themselves, on the main thread. The
  `caspar-osc` listeners send events down a channel; `osc::OscDispatcher` is its other end and
  calls `dispatch`, driven by `run()` (a tokio task) or `pump()` (the caller's own loop). The
  registry is the one handed to `OscListeners::new`, not a global. <!-- difference: core/osc-events-reach-registry-through-one -->
- **`GpiManager::reinitialize` is async**, because `caspar_gpi::GpiDevice::reset` is. <!-- difference: core/gpimanager-reinitialize-async (no test: code shape) -->

## Behaviour

- **Fixed: library timers due at the same moment fire in Qt's order.** `LibraryManager` fired
  every due `singleShot` refresh, then the automatic refresh timer, then the thumbnail
  workers, whatever their deadlines. Qt fires due timers by deadline, and of two with one
  deadline the one started first; a refresh then clears the workers, so a worker due with it
  asked for its thumbnail in the original and not in the port (found by the bus differential,
  item 350). The port now fires them in that order. <!-- difference: core/fixed-library-timers-due-at-once-fire-in-qt-order -->
- **Kept: a server that reports no channels stores `''` as its channel formats.** The
  original joins an empty list into a null `QString`, which SQLite stores as NULL; the port
  stores an empty string. Both read back as no formats. Same as caspar-db's timecode entry
  (`db/kept-timecode-clip-without-length-c`); the bus differential compares both columns with
  NULL read as `''`. <!-- difference: core/kept-channel-formats-null-when-no-channels -->

- **`AmcpDevice::resolve_ip_address` never blocks for long.** It is
  `caspar_amcp::resolve::SharedResolver`: the lookup runs on its own thread
  and the caller waits at most 250 ms (the original blocked the GUI thread
  on `QHostInfo::fromName`). It also takes every address form `QHostAddress`
  takes (`127.1`, padded, scoped) without a lookup, which the earlier copy
  here did not. `AmcpDevice::spawn_with` / `factory_with` take the
  connection settings and resolver, for tests. <!-- difference: core/amcpdevice-resolve-ip-address-never-blocks -->

- **`ClientCore` is `Main.cpp`'s start and stop** (`client.rs`): the database opened as
  `loadDatabase` does (`--dbmemory`, `--sqlitepath`, `~/.CasparCG/Client/Database.s3db`, the
  folder made if missing), then the event bus, library and device managers on a tokio runtime
  of their own. `start()` is `LibraryManager::initialize` then `DeviceManager::initialize`;
  `shutdown()` (or drop) disconnects every server. A database that cannot be opened is an error
  the window shows; the original logs "Unable to open database" and carries on without one.
  A file that opens but cannot be read (damaged, not a database, locked by another program)
  fails `initialize` at the first schema statement with the original's message ("Failed to
  execute sql query: CREATE TABLE BlendMode ..., Error: file is not a database Unable to execute
  statement"), which `open_database` returns and caspar-db logs. The original stops the client
  there (`qFatal`); the window stays up and shows it on the status bar instead
  (`caspar-e2e/tests/failure_modes`). <!-- difference: core/clientcore-main-cpp-s-start-stop -->
- **Test Connection** (`connection_test.rs`) is `DeviceDialog::testConnection`: a new device per
  press, the first `connectionStateChanged` decides, "Successfully connected to CasparCG server:
  address:port" on success and nothing otherwise. A refused connection reports nothing, as the
  original's socket does, and keeps retrying while the dialog holds the test; dropping it
  disconnects (the original's device lived until the dialog closed). <!-- difference: core/test-connection -->

- **`OscDeviceManager` holds a real sender.** The original sets `oscSender` to a null
  pointer and never creates one; OSC Output items call `send` through null, which works only
  because `OscSender::send` touches no member. <!-- difference: core/oscdevicemanager-holds-real-sender -->
- **A negative `OscRefreshRate` still delivers monitor events.** In the original
  `QTimer::singleShot` refuses a negative time ("Timers cannot have negative timeouts"), the
  batch is never handed over and every monitor subscription (timecode, audio levels) stays
  silent until the setting is put right and the client restarted. Here it is treated like 0:
  `caspar-osc` hands a batch over every millisecond. <!-- difference: core/negative-oscrefreshrate-still-delivers-monitor-events -->
- **Starting an OSC listener that is already running stops the first one.** The original
  leaks it, still bound and still delivering. Nothing starts a listener twice. <!-- difference: core/starting-osc-listener-already-running-stops -->
- **`GpiManager::reinitialize` before `initialize` initializes.** The original dereferences
  a null device. <!-- difference: core/gpimanager-reinitialize-before-initialize-initializes -->
- **An `INFO` line of one word gives no channel format.** The original indexes
  `split(" ")[1]` without looking. The channel is still counted. <!-- difference: core/info-line-one-word-gives-no -->
- **A thumbnail whose server has settings but no connection is dropped** like one whose
  server is gone. The original dereferences null; the two maps are kept together, so this
  cannot be reached in either. <!-- difference: core/thumbnail-whose-server-has-settings-but (no test: unreachable in both clients: the two maps are kept together) -->
- **A media row with no date is stored with a NULL timestamp.** The original stores NULL
  when the listing had no date field and `''` when it had an empty one. `caspar_amcp::CasparMedia`
  has an empty string for both; NULL is by far the usual case and is what is written. <!-- difference: core/media-row-no-date-stored-null -->
- **A removed server is let go of by hand.** The original's connections end when the removed
  `CasparDevice` is destroyed. Here something else may still hold it, so `LibraryManager`
  stops listening when `DeviceRemoved` arrives; signals from it still queued are dropped. <!-- difference: core/removed-server-let-go-hand -->
- **A server's `THUMBNAIL LIST` is compared without the stored pictures.**
  Only the name, date and size of each stored thumbnail are read
  (`Store::get_thumbnail_keys_by_device_address`). The original reads every
  stored picture of the server to compare the lists, on every answer: with
  50,000 clips that is about 2 GB read (4 GB as `QString`) each refresh of
  each server. What is stored and fetched is unchanged. <!-- difference: core/thumbnail-list-compared-without-pictures -->
- **One thumbnail worker per server.** A list that comes while the server's
  worker is still fetching (its connection came back up between refreshes)
  joins that worker: the thumbnails it has not queued are added behind the
  rest, and a stopped worker starts again. The original started a second
  worker, which asked for the same thumbnails again; both took each answer
  as theirs, so one picture was stored under two names. <!-- difference: core/one-thumbnail-worker-per-server -->

## Kept on purpose

- A thumbnail answer that arrives after its two seconds is stored under the name asked for
  next, and the answer to that next request is then not listened for. The reply carries no
  name. The next refresh that finds the file changed puts it right. <!-- difference: core/thumbnail-answer-arrives-after-two-seconds -->
- `DeviceManager::refresh` decides which server is old by address alone and which is new by
  name alone: a changed port is not followed, and a renamed server is connected a second
  time under its new name. <!-- difference: core/devicemanager-refresh-decides-which-server-old -->
- A rundown item of type `FOCUSGATEWAY` cannot be added by type: it is not in the original's
  list. <!-- difference: core/rundown-item-type-focusgateway-cannot-added -->
- An auto-refresh interval of 0 refreshes without pause, as a 0 ms `QTimer` does. Settings
  default to 60 seconds. <!-- difference: core/auto-refresh-interval-0-refreshes-without -->
- `"true"` is the only value that switches a setting on; a port or rate that is not a
  number is 0, not the default. <!-- difference: core/true-only-value-switches-setting-port -->

## GPI glue (gpi_runtime.rs, gpi_output.rs)

- The GPI box is driven by one worker task (`gpi_runtime::run_worker`) that takes
  `GpiCommand`s in order. The original called `GpiDevice` directly from the GUI thread; the
  order of setup, reinitialize and trigger calls is the same, but nothing on the UI thread
  waits for the serial port. <!-- difference: core/gpi-box-driven-one-worker-task -->
- `GpiDevice::trigger` on a GPO port that was never set up threw `std::runtime_error("GPO not
  setup for port")` out of a Qt slot. The port logs it (`tracing::error!`) and carries on. <!-- difference: core/gpidevice-trigger-gpo-port-never-set -->
- `gpiBindings[port]` on a port with no GpiPort row inserted a zero `PlayoutType`, which no
  item acts on. `GpiBindings::get` returns `None` and no pulse is delivered; same visible result. <!-- difference: core/gpibindings-port-port-no-gpiport-row -->
- `isConnected()` is read from the last `ConnectionStateChanged` the UI has pumped, at most one
  frame behind the device's own flag. <!-- difference: core/isconnected-read-from-last-connectionstatechanged-ui -->
- A GPI Output item's delay goes through `schedulePlayAndStop(delay, 0, ...)` without a frame
  rate, so with `DelayType` = Frames the pulse fires at once (and the original logs "When delay
  type is frames, fps must be specified"). Kept. <!-- difference: core/gpi-output-item-s-delay-goes -->

## Fidelity checks

Nothing in this crate writes to a wire or to disk except through caspar-amcp and caspar-db,
which have their own oracles, so there is no Qt oracle here. Three tables are instead taken
from the C++ source with `sed` and compared in `tests/event_manager.rs`:
`tests/golden/signals.golden` (the 89 signals), `new_item_labels.golden` (the label a new item
of each type starts with) and `rundown_types.golden`.

## To move at merge

- Moved: `QtKey` (a `QMap<QString, _>` key ordered by UTF-16 code unit) is
  `qtcompat::Utf16Key` and `to_int` (`QString::toInt()` without `ok`) is
  `qtcompat::to_int_or_zero`; `src/qt.rs` is gone. <!-- difference: core/src-qt-rs-qtkey-qmap-qstring -->
- `CommandRef` is a shared, lockable caspar-commands `Command` (the original's `AbstractCommand*`).
  `interfaces::rundown` and `interfaces::osc_defaults` are caspar-common's (`global::rundown`,
  `global::osc`). The database, server, GPI and OSC traits in `interfaces` are
  implemented for the real crates (`caspar_db::Database`, `AmcpDevice`, `caspar_gpi::GpiDevice`,
  `osc::OscListeners`); `tests/end_to_end.rs` runs all of them together. <!-- difference: core/commandref-shared-lockable-caspar-commands-command -->

## Method parity

Checked by `tools/method-parity-audit.py` (report: `docs/method-parity.md`). Members with no
Rust counterpart, and why:

- `DeviceManager::getInstance`, `EventManager::getInstance`, `GpiManager::getInstance`,
  `LibraryManager::getInstance`, `OscDeviceManager::getInstance`,
  `OscWebSocketManager::getInstance`: no global instances (see *Shape*). `ClientCore` builds
  each manager once and hands out references. <!-- difference: core/devicemanager-getinstance-eventmanager-getinstance-gpimanager-getinstance -->
