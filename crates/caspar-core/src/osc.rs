//! OSC for the managers, on `caspar-osc`.
//!
//! In the original each listener is an object that binds its socket in
//! `start` and, on the Qt main thread, hands every event to
//! `OscSubscriptionRegistry::getInstance().dispatch`. In `caspar-osc` a
//! listener is a function (`bind_monitor`, `bind_control`, `bind_websocket`)
//! that sends [`OscEvent`]s down a channel. This puts the two back together:
//!
//! * [`UdpMonitorListener`], [`UdpControlListener`] and [`WebSocketListener`]
//!   are the objects the managers own and start;
//! * [`OscListeners`] makes them, all feeding one queue;
//! * [`OscDispatcher`] is the other end of that queue: it hands each event to
//!   the registry, from one place, as the main thread did. Drive it with
//!   [`run`](OscDispatcher::run) (a tokio task) or
//!   [`pump`](OscDispatcher::pump) (the caller's own loop).

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use caspar_osc::{ListenerHandle, OscEvent, OscSender, OscSubscriptionRegistry};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

use crate::interfaces::{OscControlListener, OscFactory, OscMonitorListener, OscWebSocketListener};
use crate::sync::lock;

/// A port as the socket calls take it. The setting is `toInt()` of free
/// text; oscpack's `Bind` and `QWebSocketServer::listen` both keep its low 16
/// bits, so 0 (the text was not a number) asks the system for any free port
/// and 65536 + n is n.
fn port_number(port: i32) -> u16 {
    port as u16
}

/// A listener that may be running: the handle `start` got, if the socket
/// could be bound.
#[derive(Debug, Default)]
struct Running(Mutex<Option<ListenerHandle>>);

impl Running {
    /// Keep the listener `start` made. One that was already running is
    /// stopped: the original leaks it, still bound, and the new bind then
    /// shares the port with it.
    fn set(&self, started: std::io::Result<ListenerHandle>) {
        // A bind that failed was logged where it failed, as the original
        // logs it and carries on without the listener.
        *lock(&self.0) = started.ok();
    }

    fn local_addr(&self) -> Option<SocketAddr> {
        lock(&self.0).as_ref().map(ListenerHandle::local_addr)
    }
}

/// Where the servers' reports go as they arrive, past the queue.
#[derive(Clone)]
struct Registry(Arc<OscSubscriptionRegistry>);

impl std::fmt::Debug for Registry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Registry")
    }
}

/// `OscMonitorListener`: what the servers report about themselves, in
/// batches.
#[derive(Debug)]
pub struct UdpMonitorListener {
    events: UnboundedSender<OscEvent>,
    registry: Registry,
    running: Running,
}

impl UdpMonitorListener {
    /// Where it listens; `None` before `start` or if the port was taken.
    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.running.local_addr()
    }
}

impl OscMonitorListener for UdpMonitorListener {
    /// `batch_interval` is `OscRefreshRate` in milliseconds. Zero or less
    /// is handed on as zero, which `caspar-osc` runs as its shortest interval.
    fn start(&self, port: i32, batch_interval: i32) {
        let batch_interval = Duration::from_millis(u64::try_from(batch_interval).unwrap_or(0));
        let registry = Arc::clone(&self.registry.0);
        self.running.set(caspar_osc::bind_monitor(
            port_number(port),
            batch_interval,
            self.events.clone(),
            move |address, behind| registry.report(address, behind),
        ));
    }
}

/// `OscControlListener`: remote triggering over UDP.
#[derive(Debug)]
pub struct UdpControlListener {
    events: UnboundedSender<OscEvent>,
    running: Running,
}

impl UdpControlListener {
    /// Where it listens; `None` before `start` or if the port was taken.
    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.running.local_addr()
    }
}

impl OscControlListener for UdpControlListener {
    /// The interval is not used: control messages are passed on as they
    /// arrive (upstream #195), and the timer that remains in the original
    /// only ever sends an empty batch.
    fn start(&self, port: i32, _batch_interval: i32) {
        self.running.set(caspar_osc::bind_control(
            port_number(port),
            self.events.clone(),
        ));
    }
}

/// `OscWebSocketListener`: remote triggering as JSON over a WebSocket.
#[derive(Debug)]
pub struct WebSocketListener {
    events: UnboundedSender<OscEvent>,
    running: Running,
}

impl WebSocketListener {
    /// Where it listens; `None` before `start` or if the port was taken.
    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.running.local_addr()
    }
}

impl OscWebSocketListener for WebSocketListener {
    fn start(&self, port: i32) {
        self.running.set(caspar_osc::bind_websocket(
            port_number(port),
            self.events.clone(),
        ));
    }
}

/// Makes the real sender and listeners. Every listener it makes feeds the
/// [`OscDispatcher`] it was created with. Starting a listener must happen
/// inside a tokio runtime.
#[derive(Debug, Clone)]
pub struct OscListeners {
    events: UnboundedSender<OscEvent>,
    registry: Registry,
}

impl OscListeners {
    /// The factory, and the dispatcher that hands what its listeners hear to
    /// `registry`.
    pub fn new(registry: Arc<OscSubscriptionRegistry>) -> (Self, OscDispatcher) {
        let (events, queue) = mpsc::unbounded_channel();
        let listeners = Self {
            events,
            registry: Registry(Arc::clone(&registry)),
        };
        (listeners, OscDispatcher { registry, queue })
    }

    /// `new OscWebSocketListener(parent)`.
    pub fn web_socket_listener(&self) -> Arc<WebSocketListener> {
        Arc::new(WebSocketListener {
            events: self.events.clone(),
            running: Running::default(),
        })
    }
}

impl OscFactory for OscListeners {
    type Sender = OscSender;
    type Monitor = UdpMonitorListener;
    type Control = UdpControlListener;

    fn sender(&self) -> Arc<OscSender> {
        Arc::new(OscSender::new())
    }

    fn monitor_listener(&self) -> Arc<UdpMonitorListener> {
        Arc::new(UdpMonitorListener {
            events: self.events.clone(),
            registry: self.registry.clone(),
            running: Running::default(),
        })
    }

    fn control_listener(&self) -> Arc<UdpControlListener> {
        Arc::new(UdpControlListener {
            events: self.events.clone(),
            running: Running::default(),
        })
    }
}

/// Hands what the listeners hear to the subscription registry, one event at
/// a time and in the order heard: the original's queued call onto the main
/// thread.
pub struct OscDispatcher {
    registry: Arc<OscSubscriptionRegistry>,
    queue: UnboundedReceiver<OscEvent>,
}

impl std::fmt::Debug for OscDispatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OscDispatcher")
            .field("waiting", &self.queue.len())
            .finish_non_exhaustive()
    }
}

impl OscDispatcher {
    /// The registry events are handed to.
    pub fn registry(&self) -> &Arc<OscSubscriptionRegistry> {
        &self.registry
    }

    /// Dispatch until the task is dropped or aborted, or every listener and
    /// its factory are gone.
    pub async fn run(mut self) {
        while let Some(event) = self.queue.recv().await {
            self.registry.dispatch(&event.path, &event.arguments);
            // The subscribers' queues are read on the window's thread.
            crate::wake::wake();
        }
    }

    /// Dispatch everything heard so far. Returns whether there was anything.
    pub fn pump(&mut self) -> bool {
        let mut worked = false;
        while let Ok(event) = self.queue.try_recv() {
            self.registry.dispatch(&event.path, &event.arguments);
            worked = true;
        }
        worked
    }
}
