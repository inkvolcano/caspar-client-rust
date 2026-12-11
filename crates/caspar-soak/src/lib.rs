//! Soak test for the client (work item 97): hours of a rundown looping on a
//! fake CasparCG server, OSC at 50 Hz, GPI toggles and Library refreshes,
//! while memory, threads, handles and AMCP latency are sampled and checked
//! for growth. See `README.md` beside this crate's `Cargo.toml`.
#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod args;
pub mod fake_server;
pub mod gpi_box;
pub mod metrics;
pub mod soak;
pub mod verdict;
pub mod window;
