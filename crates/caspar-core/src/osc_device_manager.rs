//! `Core/OscDeviceManager`: owns the OSC sender and the two UDP listeners,
//! and starts the listeners Settings has switched on.

use std::sync::{Arc, Mutex};

use crate::interfaces::{osc_defaults, OscControlListener, OscFactory, OscMonitorListener, Store};
use crate::sync::lock;
use qtcompat::to_int_or_zero as to_int;

struct Parts<F: OscFactory> {
    sender: Arc<F::Sender>,
    monitor_listener: Arc<F::Monitor>,
    control_listener: Arc<F::Control>,
}

/// `OscDeviceManager`: owns the OSC sender and the two UDP listeners.
pub struct OscDeviceManager<F: OscFactory> {
    database: Arc<dyn Store>,
    factory: F,
    parts: Mutex<Option<Parts<F>>>,
}

impl<F: OscFactory> OscDeviceManager<F> {
    /// Creates an `OscDeviceManager` from the given parts.
    pub fn new(database: Arc<dyn Store>, factory: F) -> Self {
        Self {
            database,
            factory,
            parts: Mutex::new(None),
        }
    }

    /// Reads the OSC settings and starts the listeners that are switched on.
    pub fn initialize(&self) {
        // Bulk-load all config values in a single DB query (replaces 5
        // individual SELECTs).
        let cfg = self.database.get_all_configurations();
        let value = |name: &str| cfg.get(name).map(String::as_str).unwrap_or("");

        let refresh_str = value("OscRefreshRate");
        let refresh_rate = if refresh_str.is_empty() {
            osc_defaults::DEFAULT_REFRESH_RATE
        } else {
            to_int(refresh_str)
        };

        let osc_monitor_port = value("OscMonitorPort");
        let monitor_listener = self.factory.monitor_listener();
        if value("EnableOscInputMonitor") == "true" {
            monitor_listener.start(
                if osc_monitor_port.is_empty() {
                    osc_defaults::DEFAULT_MONITOR_PORT
                } else {
                    to_int(osc_monitor_port)
                },
                refresh_rate,
            );
        }

        let osc_control_port = value("OscControlPort");
        let control_listener = self.factory.control_listener();
        if value("EnableOscInputControl") == "true" {
            control_listener.start(
                if osc_control_port.is_empty() {
                    osc_defaults::DEFAULT_CONTROL_PORT
                } else {
                    to_int(osc_control_port)
                },
                refresh_rate.wrapping_mul(2),
            );
        }

        *lock(&self.parts) = Some(Parts {
            sender: self.factory.sender(),
            monitor_listener,
            control_listener,
        });
    }

    /// The original's `uninitialize()`, which does nothing.
    pub fn uninitialize(&self) {}

    /// The sender OSC Output items send through; `None` before
    /// [`initialize`](Self::initialize).
    ///
    /// The original sets its sender to a null pointer here and never makes
    /// one: its callers send through null, which works only because
    /// `OscSender::send` touches no member. The port holds a real sender.
    pub fn osc_sender(&self) -> Option<Arc<F::Sender>> {
        lock(&self.parts)
            .as_ref()
            .map(|parts| Arc::clone(&parts.sender))
    }

    /// The OSC monitor listener.
    pub fn osc_monitor_listener(&self) -> Option<Arc<F::Monitor>> {
        lock(&self.parts)
            .as_ref()
            .map(|parts| Arc::clone(&parts.monitor_listener))
    }

    /// The OSC control listener.
    pub fn osc_control_listener(&self) -> Option<Arc<F::Control>> {
        lock(&self.parts)
            .as_ref()
            .map(|parts| Arc::clone(&parts.control_listener))
    }
}
