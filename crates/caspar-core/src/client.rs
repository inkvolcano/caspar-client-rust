//! The managers put together the way `src/Shell/Main.cpp` starts them, for a
//! window (or a test) to hold: the database, the event bus, the servers and
//! the library, on a tokio runtime of their own.
//!
//! `Main.cpp` calls `DatabaseManager::initialize`, then `EventManager`, then
//! builds the window, then `LibraryManager::initialize`,
//! `DeviceManager::initialize`, `OscDeviceManager::initialize` and
//! `OscWebSocketManager::initialize`; on the way out it uninitializes them. Here
//! [`ClientCore::open`] is everything before the window and
//! [`ClientCore::start`] everything after it, and dropping the core (or
//! [`ClientCore::shutdown`]) is the way out.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::runtime::Runtime;

use crate::amcp_device::AmcpDevice;
use crate::bus::Subscription;
use crate::device_manager::DeviceManager;
use crate::event_manager::EventManager;
use crate::events::{Event, StatusbarEvent};
use crate::interfaces::{DeviceModel, SharedDevice, Store};
use crate::library_manager::{LibraryManager, Services};
use crate::osc::{OscListeners, WebSocketListener};
use crate::osc_device_manager::OscDeviceManager;
use crate::osc_websocket_manager::OscWebSocketManager;
use caspar_osc::OscSubscriptionRegistry;

/// How long quitting waits for the server connections to close (each has
/// `caspar_amcp`'s flush budget, and they close side by side).
const DISCONNECT_WAIT: std::time::Duration = std::time::Duration::from_millis(500);
/// How long shutdown waits for stopped tasks to end before the runtime
/// cancels what is left.
const TASK_END_WAIT: std::time::Duration = std::time::Duration::from_millis(100);

/// The user's home folder, as `QDir::homePath` gives it.
///
/// The database (and in it the recent-rundowns list), the logs and the
/// recovery copies are all found from this, so it must be the folder the
/// C++ client uses even when `$HOME` is empty, unset or untidy (item 221:
/// it used to fall back to the working folder where Qt uses `/`).
pub fn home_dir() -> PathBuf {
    PathBuf::from(caspar_settings::paths::home_path())
}

/// `loadDatabase`: `~/.CasparCG/Client`, made if it is not there.
pub fn client_directory(home: &Path) -> PathBuf {
    home.join(".CasparCG").join("Client")
}

/// `loadDatabase`: `--sqlitepath` when given, else `Database.s3db` in the
/// client directory.
pub fn database_location(home: &Path, sqlitepath: Option<&str>) -> PathBuf {
    match sqlitepath {
        Some(path) if !path.is_empty() => PathBuf::from(path),
        _ => client_directory(home).join("Database.s3db"),
    }
}

/// Where the database is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DatabaseSource {
    /// `--dbmemory`.
    Memory,
    /// A database file at this path.
    File(PathBuf),
}

/// Opens and initializes the database, as `loadDatabase` and
/// `DatabaseManager::initialize` do. `~/.CasparCG/Client` is made first
/// whatever the source, as the original does (logs, autosaves and the as-run
/// log live under it), and so is the folder of a database file elsewhere.
pub fn open_database_in(
    home: &Path,
    source: &DatabaseSource,
) -> Result<caspar_db::Database, String> {
    let _ = std::fs::create_dir_all(client_directory(home));
    open_database(source)
}

/// [`open_database_in`] without making the client directory (tests).
pub fn open_database(source: &DatabaseSource) -> Result<caspar_db::Database, String> {
    let database = match source {
        DatabaseSource::Memory => {
            tracing::debug!("Using SQLite in memory database");
            caspar_db::Database::from_connection(
                rusqlite::Connection::open_in_memory().map_err(|e| e.to_string())?,
            )
        }
        DatabaseSource::File(path) => {
            tracing::debug!("Using SQLite database");
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    let _ = std::fs::create_dir_all(parent);
                }
            }
            caspar_db::Database::open(path).map_err(|e| {
                tracing::error!("Unable to open database");
                e.to_string()
            })?
        }
    };
    database.initialize().map_err(|e| e.to_string())?;
    Ok(database)
}

/// One server as the Server Status panel shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerState {
    /// Name.
    pub name: String,
    /// Address.
    pub address: String,
    /// Port.
    pub port: i32,
    /// Channels the server last reported (the `Device` table's), 0 before it has.
    pub channels: i32,
    /// Whether the server is connected.
    pub connected: bool,
    /// The version it last reported, empty before it has.
    pub version: String,
    /// Whether this is a shadow server: one that gets a copy of the commands
    /// sent to the others.
    pub shadow: bool,
}

/// The database, the event bus, the servers and the library, running.
pub struct ClientCore {
    runtime: Option<Runtime>,
    /// Database.
    pub database: Arc<caspar_db::Database>,
    /// Events.
    pub events: Arc<EventManager>,
    /// Devices.
    pub devices: DeviceManager,
    library: Option<LibraryManager>,
    library_task: Option<tokio::task::JoinHandle<()>>,
    /// [`ClientCore::shutdown_devices`] has run.
    devices_down: bool,
    /// [`ClientCore::tasks_left_at_shutdown`].
    tasks_left: Option<usize>,
    osc: Option<Osc>,
    started: bool,
}

/// `OscDeviceManager` and `OscWebSocketManager`, and the task that hands what
/// their listeners hear to the subscription registry (the original's queued
/// call onto the main thread).
struct Osc {
    devices: OscDeviceManager<OscListeners>,
    web_socket: OscWebSocketManager<WebSocketListener>,
    dispatcher: tokio::task::JoinHandle<()>,
}

impl ClientCore {
    /// The managers over an initialized database. Nothing connects until
    /// [`start`](Self::start).
    pub fn open(database: caspar_db::Database) -> std::io::Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("caspar-core")
            .enable_all()
            .build()?;
        let database = Arc::new(database);
        let store: Arc<dyn Store> = database.clone();
        let events = Arc::new(EventManager::new());
        events.initialize();

        // A server is spawned on whatever runtime is current when the device
        // manager makes it, so the factory enters this one.
        let handle = runtime.handle().clone();
        let devices = DeviceManager::new(store.clone(), move |address: &str, port: i32| {
            let _guard = handle.enter();
            AmcpDevice::spawn(address, port) as SharedDevice
        });

        // Built before the device manager starts, as the original does, so it
        // hears every server added.
        let library = {
            let _guard = runtime.enter();
            LibraryManager::new(Services {
                events: events.clone(),
                devices: devices.clone(),
                database: store,
            })
        };

        Ok(Self {
            runtime: Some(runtime),
            database,
            events,
            devices,
            library: Some(library),
            library_task: None,
            devices_down: false,
            tasks_left: None,
            osc: None,
            started: false,
        })
    }

    /// `LibraryManager::initialize`, `DeviceManager::initialize`,
    /// `OscDeviceManager::initialize` and `OscWebSocketManager::initialize`,
    /// in that order: connect to every server Settings lists, refresh the
    /// library, and listen for OSC (monitor, control and WebSocket ports from
    /// Settings). What the OSC listeners hear goes to
    /// [`ClientCore::osc_registry`]. Once only.
    ///
    /// The servers are told to connect last. In the original the connection
    /// is made by the event loop, so nothing reaches a server before all
    /// four have run and the OSC ports are listening; here a connection runs
    /// on its own task and could send (and log) its first commands while the
    /// OSC ports are still being opened. Which comes first changes nothing
    /// but the order of the log, which then reads as the original's.
    pub fn start(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        let Some(runtime) = self.runtime.as_ref() else {
            return;
        };
        // The library's first refresh is queued now and handled once its
        // task runs, which is after the servers are added below: as in the
        // original, where it is a singleShot(0) the event loop only gets to
        // after DeviceManager::initialize. Handled earlier, its
        // DeviceManager::refresh would add the servers itself.
        let library = self.library.take();
        if let Some(library) = &library {
            library.initialize();
        }
        let _guard = runtime.enter();

        let store: Arc<dyn Store> = self.database.clone();
        let (listeners, dispatcher) = OscListeners::new(Arc::clone(Self::osc_registry()));
        let devices = OscDeviceManager::new(store.clone(), listeners.clone());
        let web_socket = OscWebSocketManager::new(store, move || listeners.web_socket_listener());
        devices.initialize();
        web_socket.initialize();
        self.osc = Some(Osc {
            devices,
            web_socket,
            dispatcher: runtime.spawn(dispatcher.run()),
        });
        self.devices.initialize();
        if let Some(library) = library {
            self.library_task = Some(runtime.spawn(library.run()));
        }
    }

    /// The registry the OSC listeners dispatch to: the process-wide one
    /// (`OscSubscriptionRegistry::getInstance()`), as in the original, so a
    /// subscription made anywhere hears the client's listeners.
    pub fn osc_registry() -> &'static Arc<OscSubscriptionRegistry> {
        OscSubscriptionRegistry::instance()
    }

    /// `OscDeviceManager`, once [`start`](Self::start) has run: its sender
    /// and listeners.
    pub fn osc_devices(&self) -> Option<&OscDeviceManager<OscListeners>> {
        self.osc.as_ref().map(|osc| &osc.devices)
    }

    /// `OscWebSocketManager`, once [`start`](Self::start) has run.
    pub fn osc_web_socket(&self) -> Option<&OscWebSocketManager<WebSocketListener>> {
        self.osc.as_ref().map(|osc| &osc.web_socket)
    }

    /// The runtime the servers run on, for work that has to run beside them.
    pub fn handle(&self) -> Option<tokio::runtime::Handle> {
        self.runtime.as_ref().map(|r| r.handle().clone())
    }

    /// Every event fired from now on.
    pub fn subscribe(&self) -> Subscription<Event> {
        self.events.subscribe()
    }

    /// Only the status bar's messages, from now on.
    pub fn subscribe_statusbar(&self) -> Subscription<Event> {
        self.events
            .subscribe_where(|event| matches!(event, Event::Statusbar(_)))
    }

    /// `fireStatusbarEvent`.
    pub fn status(&self, event: StatusbarEvent) {
        self.events.fire(event);
    }

    /// The servers that have a connection, in the order Settings lists them,
    /// with what they last reported.
    pub fn servers(&self) -> Vec<ServerState> {
        server_states(&*self.database, &self.devices)
    }

    /// The Server Status connect button.
    pub fn connect(&self, name: &str) {
        if let Some(device) = self.devices.device_by_name(name) {
            let _guard = self.runtime.as_ref().map(|r| r.enter());
            device.connect_device();
        }
    }

    /// The Server Status disconnect button.
    pub fn disconnect(&self, name: &str) {
        if let Some(device) = self.devices.device_by_name(name) {
            let _guard = self.runtime.as_ref().map(|r| r.enter());
            device.disconnect_device();
        }
    }

    /// How many tasks the managers' runtime still has; `None` once it is
    /// gone. A task still alive when the runtime shuts down is one that
    /// nothing ended (see [`ClientCore::tasks_left_at_shutdown`]).
    pub fn alive_tasks(&self) -> Option<usize> {
        self.runtime.as_ref().map(|r| r.metrics().num_alive_tasks())
    }

    /// How many tasks were still alive when [`shutdown_library`](Self::shutdown_library)
    /// let the runtime go, after the library task was stopped and the
    /// others had a moment to end. 0 when every part ended its own tasks.
    pub fn tasks_left_at_shutdown(&self) -> Option<usize> {
        self.tasks_left
    }

    /// The device manager's `refresh`: follow Settings now rather than with
    /// the next library refresh.
    pub fn refresh_devices(&self) {
        let _guard = self.runtime.as_ref().map(|r| r.enter());
        self.devices.refresh();
    }

    /// `main` after `application.exec()`: disconnect from every server and
    /// stop the library. The same as [`shutdown_osc`](Self::shutdown_osc),
    /// [`shutdown_devices`](Self::shutdown_devices) and
    /// [`shutdown_library`](Self::shutdown_library) in that order; each
    /// does its part once.
    pub fn shutdown(&mut self) {
        self.events.uninitialize();
        self.shutdown_osc();
        self.shutdown_devices();
        self.shutdown_library();
    }

    /// `OscWebSocketManager::uninitialize`, then
    /// `OscDeviceManager::uninitialize`, as `Main.cpp` does after the relay
    /// and the sheet cache. The listeners close with their managers.
    pub fn shutdown_osc(&mut self) {
        let Some(runtime) = self.runtime.as_ref() else {
            return;
        };
        let _guard = runtime.enter();
        if let Some(osc) = self.osc.take() {
            osc.web_socket.uninitialize();
            osc.devices.uninitialize();
            osc.dispatcher.abort();
        }
    }

    /// `DeviceManager::uninitialize`: every server connection closed. Items
    /// on air are left playing, as the original leaves them.
    pub fn shutdown_devices(&mut self) {
        if self.devices_down {
            return;
        }
        self.devices_down = true;
        let _guard = self.runtime.as_ref().map(|r| r.enter());
        if self.runtime.is_some() {
            // `DeviceManager::uninitialize`, and the connections' tasks end.
            self.devices.close();
            // The connections close on the runtime, which the next stage
            // shuts down, cancelling every task it still has. Wait for them
            // (each writes what it still holds first, the Live panel's
            // REMOVE among it), as `disconnectFromHost` let the event loop
            // write it out.
            let end = std::time::Instant::now() + DISCONNECT_WAIT;
            while self.devices.connected_count() > 0 && std::time::Instant::now() < end {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    }

    /// `LibraryManager::uninitialize`, last; then the runtime the managers
    /// ran on is let go, waiting at most half a second for its tasks.
    pub fn shutdown_library(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            if let Some(task) = self.library_task.take() {
                task.abort();
            }
            // Every part has stopped its tasks by now; an aborted task ends
            // at its next poll. What is still alive after a moment is a
            // task nothing ended: logged, and cancelled below.
            let end = std::time::Instant::now() + TASK_END_WAIT;
            while runtime.metrics().num_alive_tasks() > 0 && std::time::Instant::now() < end {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            let left = runtime.metrics().num_alive_tasks();
            if left > 0 {
                tracing::warn!("{left} task(s) still running at shutdown");
            }
            self.tasks_left = Some(left);
            runtime.shutdown_timeout(std::time::Duration::from_millis(500));
        }
    }
}

impl Drop for ClientCore {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// [`ClientCore::servers`] for any store and device manager.
pub fn server_states(store: &dyn Store, devices: &DeviceManager) -> Vec<ServerState> {
    store
        .get_devices()
        .into_iter()
        .filter_map(|model: DeviceModel| {
            let device = devices.device_by_name(&model.name)?;
            Some(ServerState {
                connected: device.is_connected(),
                shadow: model.shadow == "Yes",
                name: model.name,
                address: model.address,
                port: model.port,
                channels: model.channels,
                version: model.version,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_client_directory_is_made_even_for_a_memory_database() {
        let home = std::env::temp_dir().join(format!("caspar-home-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        open_database_in(&home, &DatabaseSource::Memory).unwrap();
        assert!(client_directory(&home).is_dir());
        let _ = std::fs::remove_dir_all(&home);
    }

    // difference: core/clientcore-main-cpp-s-start-stop
    #[test]
    fn the_database_is_where_load_database_puts_it() {
        let home = Path::new("/home/op");
        assert_eq!(
            database_location(home, None),
            PathBuf::from("/home/op/.CasparCG/Client/Database.s3db")
        );
        assert_eq!(
            database_location(home, Some("")),
            PathBuf::from("/home/op/.CasparCG/Client/Database.s3db")
        );
        assert_eq!(
            database_location(home, Some("/tmp/x.s3db")),
            PathBuf::from("/tmp/x.s3db")
        );
    }
}
