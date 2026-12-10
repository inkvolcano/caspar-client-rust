//! `Core/OscWebSocketManager`: owns the OSC WebSocket listener and starts it
//! if Settings has it switched on.

use std::sync::{Arc, Mutex};

use crate::interfaces::{osc_defaults, OscWebSocketListener, Store};
use crate::sync::lock;
use qtcompat::to_int_or_zero as to_int;

/// `new OscWebSocketListener(parent)`.
pub type OscWebSocketListenerFactory<L> = Box<dyn Fn() -> Arc<L> + Send + Sync>;

/// `OscWebSocketManager`: owns the OSC WebSocket listener.
pub struct OscWebSocketManager<L: OscWebSocketListener> {
    database: Arc<dyn Store>,
    factory: OscWebSocketListenerFactory<L>,
    listener: Mutex<Option<Arc<L>>>,
}

impl<L: OscWebSocketListener> OscWebSocketManager<L> {
    /// Creates an `OscWebSocketManager` from the given parts.
    pub fn new(
        database: Arc<dyn Store>,
        factory: impl Fn() -> Arc<L> + Send + Sync + 'static,
    ) -> Self {
        Self {
            database,
            factory: Box::new(factory),
            listener: Mutex::new(None),
        }
    }

    /// Starts the WebSocket listener if Settings has it switched on.
    pub fn initialize(&self) {
        let osc_web_socket_port = self.database.get_configuration_by_name("OscWebSocketPort");
        let listener = (self.factory)();
        if self
            .database
            .get_configuration_by_name("EnableOscInputWebSocket")
            == "true"
        {
            listener.start(if osc_web_socket_port.is_empty() {
                osc_defaults::DEFAULT_WEBSOCKET_PORT
            } else {
                to_int(&osc_web_socket_port)
            });
        }
        *lock(&self.listener) = Some(listener);
    }

    /// The original's `uninitialize()`, which does nothing.
    pub fn uninitialize(&self) {}

    /// The listener; `None` before [`initialize`](Self::initialize).
    pub fn osc_web_socket_listener(&self) -> Option<Arc<L>> {
        lock(&self.listener).clone()
    }
}
