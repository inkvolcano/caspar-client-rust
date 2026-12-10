//! Show operations, ported from the CasparCG client's `src/Widgets`:
//! time triggers, watch folders, find and replace, the readiness check,
//! rundown versions, the as-run log, media info, the template installer,
//! safe start and keep awake, and the Simple Mode, Shotbox and Trigger Banks
//! panels.
//!
//! The logic modules are UI-free and tested on their own. The egui panels and
//! dialogs are in [`ui`] (feature `ui`, on by default). What this crate needs
//! from crates that are not merged yet is in [`deps`] and [`rules`].
#![deny(
    unsafe_code,
    unsafe_op_in_unsafe_fn,
    clippy::undocumented_unsafe_blocks
)]
#![deny(missing_docs)]

pub mod as_run_writer;
pub mod deps;
pub mod find_replace;
pub mod keep_awake;
pub mod media_info_client;
#[cfg(any(test, feature = "mock"))]
pub mod mock;
pub mod readiness;
pub mod rules;
pub mod rundown_versions;
pub mod safe_start;
pub mod shotbox;
pub mod simple_mode;
pub mod template_installer;
pub mod time_triggers;
pub mod trigger_banks;
pub mod watch_folders;

#[cfg(feature = "ui")]
pub mod ui;
