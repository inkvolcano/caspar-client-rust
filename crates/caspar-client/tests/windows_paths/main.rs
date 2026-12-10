//! Item 132: rundowns, recovery copies, rundown versions, the recent list,
//! the settings database and the updater's scripts in folders the ordinary
//! tests never use: non-ASCII names (including characters outside the BMP),
//! paths longer than `MAX_PATH` (260), UNC shares, OneDrive-style folders,
//! names that mean something to `cmd.exe`, read-only files and files another
//! program holds open.
//!
//! Each test runs the same flows once per [`places::Place`]. Everything runs
//! on every OS; the UNC share, the Windows read-only attribute, sharing locks
//! and running the batch scripts run on Windows only (CI: windows-latest).
//! What the C++ client does in the same place, and where the port does
//! better, is in `docs/windows-paths.md`.

mod database;
mod places;
mod rundowns;
mod updater;
