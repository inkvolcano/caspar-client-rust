//! OSC for the CasparCG client: the port of `src/Osc`, of the vendored
//! `lib/oscpack` it used, and of `Core/OscSubscription*`.
//!
//! - [`packet`] and [`outbound`]: the OSC 1.0 codec, matching oscpack byte for
//!   byte, including what it accepts and refuses.
//! - [`listener`]: the control (3250) and monitor (6250) UDP listeners.
//! - [`websocket`]: OSC as JSON over WebSocket.
//! - [`sender`]: `OscSender`, one message per UDP datagram.
//! - [`loaded_behind`]: what a server's report says is loaded behind each
//!   layer.
//! - [`registry`]: who is subscribed to which path, and dispatch.
//!
//! Wiring the listeners to the registry and to settings (`OscDeviceManager`,
//! `OscWebSocketManager`) belongs to the core crate.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod listener;
pub mod loaded_behind;
pub mod outbound;
pub mod packet;
pub mod registry;
pub mod sender;
pub mod value;
pub mod websocket;

pub use listener::{bind_control, bind_monitor, ListenerHandle, OscEvent};
pub use loaded_behind::LoadedBehind;
pub use registry::{OscSubscription, OscSubscriptionRegistry, ReportSubscription};
pub use sender::OscSender;
pub use value::OscValue;
pub use websocket::{bind_websocket, bind_websocket_with_limits, WebSocketLimits};
