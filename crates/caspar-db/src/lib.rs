//! The client's SQLite database, ported from `src/Core/Sql`,
//! `src/Core/DatabaseManager` and `src/Core/Models` of the C++ client.
//!
//! A database written by the C++ client opens and upgrades here unchanged, and
//! one written here opens in the C++ client: the schema, the change scripts and
//! every statement are the original text, and the oracle in
//! `oracle/db_oracle.cpp` checks the results against the original code.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod dump;
pub mod manager;
pub mod models;
pub mod playout;
pub mod scripts;
mod value;

pub use manager::{Database, SqlError, Stage, WriteFailure, BUSY_TIMEOUT};
pub use models::*;
pub use playout::PlayoutType;
pub use scripts::DATABASE_VERSION;

// Regenerating the golden files after a change to the C++ side:
//     oracle/db_oracle.sh <path to a casparcg-client checkout>
// (needs `apt install qt6-base-dev libqt6sql6-sqlite`).
