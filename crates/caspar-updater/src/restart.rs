//! Starts the client again. Ported from src/Widgets/ClientRestart.{h,cpp}.
//!
//! The main window is closed the ordinary way first, so unsaved rundowns are
//! asked about; only once it has closed does a small script start that waits
//! for this process (by its id: another client may be running) and then runs
//! the client. Windows only; elsewhere it does nothing and says so by
//! returning false.

use crate::platform;
use crate::scripts;

/// `close_main_window` is the shell's ordinary close: false when the operator
/// cancelled a save question. True means the caller quits the application.
pub fn restart(close_main_window: impl FnOnce() -> bool) -> bool {
    if !cfg!(windows) {
        return false;
    }
    if !close_main_window() {
        return false;
    }

    let exe = platform::to_native_separators(&platform::application_file_path());
    let pid = std::process::id();
    let script_path =
        platform::file_path(&platform::temp_location(), "casparcg-client-restart.cmd");

    let text = scripts::restart_script(&exe, pid);
    if std::fs::write(&script_path, platform::to_local_8bit(&text)).is_err() {
        return false;
    }

    platform::start_detached(
        "cmd.exe",
        &[
            "/c".to_string(),
            platform::to_native_separators(&script_path),
        ],
        None,
    )
}
