//! The client's event bus and managers, ported from `src/Core` of the C++
//! client: `EventManager` and every type under `Core/Events`, `DeviceManager`,
//! `LibraryManager`, `ThumbnailWorker`, `GpiManager`, `OscDeviceManager` and
//! `OscWebSocketManager`, and the repository rundown's device
//! ([`repository::RepositoryLink`]).
//!
//! What changed shape in the port:
//!
//! * **Qt signals are a typed bus.** [`bus::Bus`] hands every subscriber its
//!   own unbounded queue, so nothing is dropped and each subscriber sees the
//!   events in the order they were fired. A Qt direct connection runs the slot
//!   before `emit` returns; a subscriber here reads its queue when it next
//!   runs. Where the original leaned on that (a listener that must be attached
//!   to a server before it is told to connect), the port keeps a synchronous
//!   hook: see [`device_manager::DeviceManager::on_device_added`].
//! * **No process-wide singletons.** `Q_GLOBAL_STATIC` instances are ordinary
//!   values the application builds once and shares.
//! * **Pointers in events are handles.** `QTreeWidgetItem*` and `QWidget*`
//!   become [`events::ItemId`] and [`events::WidgetId`]; `AbstractCommand*`
//!   and `LibraryModel*` become shared references.
//! * **Timers are tokio's.** `QTimer` and `QElapsedTimer` are
//!   `tokio::time`, so tests run against a paused clock.
//!
//! [`interfaces`] is what this crate uses of the crates beneath it: the database,
//! a server, the GPI box and the OSC listeners as traits (implemented for the
//! real types: see [`amcp_device`] and [`osc`]), and the shared command an
//! event carries (caspar-commands' `Command`).
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod amcp_device;
pub mod bus;
pub mod client;
pub mod connection_test;
pub mod device_manager;
pub mod event_manager;
pub mod events;
pub mod gpi_manager;
pub mod gpi_output;
pub mod gpi_runtime;
pub mod interfaces;
pub mod library_manager;
pub mod osc;
pub mod osc_device_manager;
pub mod osc_websocket_manager;
pub mod repository;
pub mod thumbnail_worker;
pub mod wake;

mod sync;
#[cfg(caspar_loom)]
#[doc(hidden)]
pub use sync::loom_mpsc;

pub use amcp_device::AmcpDevice;
pub use bus::{Bus, Subscription};
pub use client::{ClientCore, ServerState};
pub use connection_test::{ConnectionTest, TestOutcome};
pub use device_manager::{DeviceManager, DeviceManagerEvent};
pub use event_manager::EventManager;
pub use events::Event;
pub use gpi_manager::GpiManager;
pub use gpi_output::{GpiOutputAction, GpiOutputFields, GpiOutputItem, GpiOutputs};
pub use gpi_runtime::{GpiBindings, GpiCommand, GpiHandle, GpiRuntime, GpiUpdate};
pub use library_manager::LibraryManager;
pub use osc::{
    OscDispatcher, OscListeners, UdpControlListener, UdpMonitorListener, WebSocketListener,
};
pub use osc_device_manager::OscDeviceManager;
pub use osc_websocket_manager::OscWebSocketManager;
pub use repository::RepositoryLink;
pub use thumbnail_worker::ThumbnailWorker;
