//! Updates, server management and bug reports, ported from the C++ client's
//! UpdateDialog, ServerDownloadDialog, ServerReleaseWatcher,
//! ServerProcessControl, ClientRestart, RepoPublisher and BugReport.
//!
//! Everything below the dialogs is UI-free and tested without a window or a
//! network: requests go through [`http::Http`], which the tests script. The
//! egui dialogs are behind the `ui` feature.
#![deny(
    unsafe_code,
    unsafe_op_in_unsafe_fn,
    clippy::undocumented_unsafe_blocks
)]
#![deny(missing_docs)]

pub mod bug_report;
pub mod client_update;
pub mod deps;
pub mod http;
mod json;
pub mod platform;
pub mod process_control;
pub mod release_watcher;
pub mod repo_publisher;
pub mod restart;
pub mod scripts;
pub mod server_download;
#[cfg(feature = "ui")]
pub mod ui;
