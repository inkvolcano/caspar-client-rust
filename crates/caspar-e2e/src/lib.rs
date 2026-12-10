//! End-to-end tests across the crates of the client; see `tests/`.
//!
//! This crate has no code. Its tests join crates that do not depend on each
//! other on their own account: a rundown file as the C++ client saves it
//! (`caspar-commands`), opened into a rundown (`caspar-rundown`), played
//! (`caspar-onair`, `caspar-playout`) on servers (`caspar-core`,
//! `caspar-amcp`) that the test plays itself on local sockets.
//!
//! `tests/onair_smoke.rs` plays a show with hotkeys, GPI and OSC through the
//! client's core, keyboard, GPI and remote-trigger parts and compares every
//! command with a capture of the C++ application playing the same show
//! (`oracle/smoke`).
#![deny(missing_docs)]
#![forbid(unsafe_code)]
