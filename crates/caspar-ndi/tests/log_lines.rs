//! `NdiManager::loadLibrary`'s warnings (docs/log-messages.md).

use std::path::PathBuf;

use caspar_log::capture;
use caspar_ndi::manager::log_load_error;
use caspar_ndi::LoadError;

#[test]
fn load_failures_are_worded_as_the_original() {
    capture::start();
    log_load_error(&LoadError::Load {
        path: PathBuf::from("C:/NDI/Processing.NDI.Lib.x64.dll"),
        message: "LoadLibraryExW failed (os error 126)".into(),
    });
    log_load_error(&LoadError::MissingEntryPoint);
    log_load_error(&LoadError::NullTable);
    log_load_error(&LoadError::InitializeFailed);
    assert_eq!(
        capture::taken(),
        [
            "[W] NDI: Failed to load C:/NDI/Processing.NDI.Lib.x64.dll (error 126)",
            "[W] NDI: Failed to resolve NDIlib_v5_load",
            "[W] NDI: NDIlib_v5_load() returned NULL",
            "[W] NDI: NDIlib_initialize() failed",
        ]
    );
}
