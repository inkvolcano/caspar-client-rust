//! Failure-mode parity (work item 144): what the client logs, shows and does
//! when the database is damaged or locked, a rundown file is truncated or holds
//! item types this build does not know, media is missing, a server's config
//! cannot be read, the disk fills up during a save or an auto-save, the NDI
//! runtime is missing, or ffmpeg is.
//!
//! The original's side is `golden/original.txt`, written by
//! `oracle/failure_modes/build.sh`, which runs the C++ client's own code on the
//! files in `fixtures/`. Where the port does something else on purpose, the
//! test says so and the difference is listed in `README.md` here.

mod child;
mod database;
mod disk_full;
mod ffmpeg;
mod golden;
mod logs;
mod media;
mod ndi;
mod permissions;
mod rundown;
mod server_config;

use std::path::PathBuf;

/// A file in `fixtures/`.
pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/failure_modes/fixtures")
        .join(name)
}
