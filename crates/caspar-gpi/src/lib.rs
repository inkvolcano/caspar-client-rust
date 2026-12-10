//! GPI/GPO boxes on a serial port, ported from `src/Gpi` of the C++ client.
//!
//! The box (an Arduino, IoCore or similar) speaks a four-byte ASCII protocol,
//! described in [`protocol`]. [`engine`] is the connection and port state
//! machine with no I/O; [`serial`] drives it over a serial port on tokio;
//! [`gpi_device`] is the client-facing `GpiDevice` on top.
//!
//! The glue to the client's event bus and settings (`Core/GpiManager`) is not
//! part of this crate.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod engine;
pub mod gpi_device;
pub mod protocol;
pub mod serial;

pub use engine::DeviceEvent;
pub use gpi_device::{GpiDevice, GpiEvent, TriggerError};
pub use protocol::Voltage;
pub use serial::{
    GpoHandleExpired, GpoSwitch, GpoTrigger, SerialOpener, SerialPortDevice, SystemSerial,
};
