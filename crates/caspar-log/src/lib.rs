//! The client's own log: `messageHandler` in `src/Shell/Main.cpp`, the
//! retention it applies, and what the client leaves behind when it crashes.
//!
//! Every line goes to stderr and to `~/.CasparCG/Client/Logs/Client_<day>.log`
//! as
//!
//! ```text
//! [2026-11-15 09:38:20.246] [7f3a2c1fe640] [W] message
//! ```
//!
//! which is what `caspar_common::log_lines` (Help > Show Log) reads back.
//!
//! The rest of the workspace logs through the `log` facade, or `tracing`
//! (whose `log` feature this crate turns on), and [`init`] installs the logger
//! that writes the file: `log::error!` is `qCritical`, `warn!` `qWarning`,
//! `info!` `qInfo`, `debug!` `qDebug`. `qFatal` is [`fatal`]. A panic is
//! written as an `[F]` line by [`crash::install`], which on Windows also
//! writes a crash dump where Windows would.
#![deny(
    unsafe_code,
    unsafe_op_in_unsafe_fn,
    clippy::undocumented_unsafe_blocks
)]
#![deny(missing_docs)]

pub mod capture;
pub mod crash;
pub mod file;
pub mod frames;
pub mod line;
pub mod logger;
pub mod watchdog;

pub use file::{log_folder, prune, DailyLog};
pub use line::{format_line, Level};
pub use logger::{fatal, init, set_keep_days, write, Logger};
