//! Talking AMCP to a CasparCG server, ported from `src/Caspar` of the C++
//! client (`AmcpDevice`, `CasparDevice` and their models).
//!
//! The crate is split so that everything but the socket can be tested without
//! one:
//!
//! * [`commands`] builds every command the client sends, character for
//!   character as the original does.
//! * [`parser`] turns the bytes a server sends into replies.
//! * [`notify`] turns a reply into the events the rest of the client listens
//!   to - the original's Qt signals.
//! * [`connection`] is the TCP connection itself, with the original's
//!   five-second reconnect.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod commands;
pub mod connection;
pub mod models;
pub mod notify;
pub mod parser;
pub mod resolve;

pub use connection::{AmcpConnection, ConnectionEvent};
pub use models::{CasparData, CasparMedia, CasparTemplate, CasparThumbnail};
pub use notify::DeviceEvent;
pub use parser::{AmcpCommand, LineDecoder, Reply, ReplyParser};

/// The port a CasparCG server listens on unless told otherwise.
pub const DEFAULT_PORT: u16 = 5250;
