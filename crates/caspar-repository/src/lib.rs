//! Port of `src/Repository` from the C++ client: the rundown repository
//! client. A rundown opened from a URL subscribes, over a TCP connection to
//! port 8250 of the same host, to changes to that rundown; the repository
//! pushes ADD and REMOVE messages for its stories.
//!
//! `protocol` is the wire format without I/O, `device` the self-reconnecting
//! tokio client (`RrupDevice` + `RepositoryDevice`), `model` the change
//! record (`RepositoryChangeModel`).
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod device;
pub mod model;
pub mod protocol;
pub mod resolve;

pub use device::{RepositoryDevice, RepositoryEvent, DEFAULT_PORT};
pub use model::{ChangeKind, RepositoryChange};
