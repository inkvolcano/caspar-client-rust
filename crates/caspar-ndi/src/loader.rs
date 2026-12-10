//! Finding and loading the NDI Runtime (`NdiManager::loadLibrary`).
//!
//! The C++ client follows the SDK's dynamic-loading pattern: it loads the
//! runtime library, resolves the single entry point `NDIlib_v5_load` and calls
//! it to get the whole function table. It looks for the library next to the
//! executable first (a bundled copy), then in the folder the NDI Runtime
//! installer names in `NDI_RUNTIME_DIR_V6`.
//!
//! The original does this on Windows only and reports "Only supported on
//! Windows" elsewhere. The port loads it on macOS and Linux too (see PORTING.md,
//! *Deliberate differences*): the same two places, then, as the SDK's own
//! examples do there, the bare library name for the system loader to find.

use std::ffi::{c_char, CStr, OsStr};
use std::fmt;
use std::path::{Path, PathBuf};

use crate::sdk::{self, NdiLibV5};

/// Why the NDI Runtime could not be loaded. The messages are the C++ client's
/// warnings without their `NDI: ` prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    /// No bundled library and `NDI_RUNTIME_DIR_V6` is not set (Windows).
    RuntimeNotInstalled,
    /// The library was found but would not load.
    Load {
        /// The library that was tried.
        path: PathBuf,
        /// The system loader's message.
        message: String,
    },
    /// The library has no `NDIlib_v5_load`.
    MissingEntryPoint,
    /// `NDIlib_v5_load()` returned NULL.
    NullTable,
    /// The table lacks a function the client calls unconditionally. The C++
    /// client would call the null pointer; the port refuses the runtime.
    MissingFunction(&'static str),
    /// `NDIlib_initialize()` returned false.
    InitializeFailed,
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::RuntimeNotInstalled => write!(
                f,
                "{} environment variable not set. Is the NDI Runtime installed?",
                sdk::REDIST_FOLDER
            ),
            LoadError::Load { path, message } => {
                write!(f, "Failed to load {} ({})", path.display(), message)
            }
            LoadError::MissingEntryPoint => write!(f, "Failed to resolve NDIlib_v5_load"),
            LoadError::NullTable => write!(f, "NDIlib_v5_load() returned NULL"),
            LoadError::MissingFunction(name) => {
                write!(f, "The NDI runtime has no {name}")
            }
            LoadError::InitializeFailed => write!(f, "NDIlib_initialize() failed"),
        }
    }
}

impl std::error::Error for LoadError {}

/// Where to load the runtime from, given the executable's folder, the value of
/// `NDI_RUNTIME_DIR_V6` and a way to ask whether a file exists.
///
/// On Windows this is exactly the C++ client's order: `<app dir>/<library>` if
/// it exists, otherwise `<NDI_RUNTIME_DIR_V6>\<library>`, otherwise an error. On
/// other platforms an unset variable falls back to the bare library name.
pub fn library_path(
    app_dir: Option<&Path>,
    redist_folder: Option<&OsStr>,
    exists: impl Fn(&Path) -> bool,
) -> Result<PathBuf, LoadError> {
    library_path_for(cfg!(windows), app_dir, redist_folder, exists)
}

/// [`library_path`] with the platform as a parameter, so both are tested
/// everywhere.
pub fn library_path_for(
    windows: bool,
    app_dir: Option<&Path>,
    redist_folder: Option<&OsStr>,
    exists: impl Fn(&Path) -> bool,
) -> Result<PathBuf, LoadError> {
    // `QCoreApplication::applicationDirPath() + "/" + NDILIB_LIBRARY_NAME`
    if let Some(dir) = app_dir {
        let bundled = PathBuf::from(format!("{}/{}", dir.to_string_lossy(), sdk::LIBRARY_NAME));
        if exists(&bundled) {
            return Ok(bundled);
        }
    }

    // `qEnvironmentVariable(NDILIB_REDIST_FOLDER)`, empty counting as unset.
    match redist_folder.filter(|v| !v.is_empty()) {
        Some(folder) => {
            let separator = if windows { "\\" } else { "/" };
            Ok(PathBuf::from(format!(
                "{}{}{}",
                folder.to_string_lossy(),
                separator,
                sdk::LIBRARY_NAME
            )))
        }
        None if windows => Err(LoadError::RuntimeNotInstalled),
        None => Ok(PathBuf::from(sdk::LIBRARY_NAME)),
    }
}

/// [`library_path`] for this process: the running executable's folder and the
/// real environment.
pub fn default_library_path() -> Result<PathBuf, LoadError> {
    let exe = std::env::current_exe().ok();
    let app_dir = exe.as_deref().and_then(Path::parent);
    let redist = std::env::var_os(sdk::REDIST_FOLDER);
    library_path(app_dir, redist.as_deref(), |p| p.is_file())
}

/// A loaded NDI runtime: its function table and, when it came from a library,
/// the library, kept loaded for as long as anything holds the table.
///
/// The C++ client keeps a raw `const NDIlib_v5*` and frees the DLL in
/// `uninitialize()`; here receivers hold an `Arc<NdiApi>`, so the library
/// cannot be unloaded under a receiver that is still running.
pub struct NdiApi {
    table: *const NdiLibV5,
    _library: Option<libloading::Library>,
}

// SAFETY: `table` is only ever read, through `table()`, and the struct it
// points to is never written after `NDIlib_v5_load` returns it. The SDK
// documents its global functions as thread-safe; per-instance handles (finder,
// receiver) never leave the thread that made them in this crate. The library
// is kept loaded for as long as any `NdiApi` lives (`_library`), so the
// pointer stays valid on whichever thread drops the last one.
unsafe impl Send for NdiApi {}
// SAFETY: as for `Send`: shared access is read-only.
unsafe impl Sync for NdiApi {}

impl fmt::Debug for NdiApi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NdiApi")
            .field("table", &self.table)
            .field("from_library", &self._library.is_some())
            .finish()
    }
}

type LoadFn = unsafe extern "C" fn() -> *const NdiLibV5;

impl NdiApi {
    /// Load the runtime at `path`, resolve `NDIlib_v5_load` and call it.
    pub fn load(path: &Path) -> Result<NdiApi, LoadError> {
        // SAFETY: loading a library runs its initialisers, which Rust cannot
        // check. `path` is the NDI runtime from the locations the C++ client
        // also loads it from (the user's install or the bundled copy), so its
        // initialisers are the ones NDI documents as safe to run.
        let library = unsafe { libloading::Library::new(path) }.map_err(|e| LoadError::Load {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;

        // SAFETY: `NDIlib_v5_load` is declared `const NDIlib_v5* (void)` in
        // Processing.NDI.DynamicLoad.h, which is `LoadFn`. The symbol is called
        // while `library` is loaded, and the table it returns lives in the
        // library, which `NdiApi` keeps loaded.
        let table = unsafe {
            let load: libloading::Symbol<LoadFn> = library
                .get(b"NDIlib_v5_load\0")
                .map_err(|_| LoadError::MissingEntryPoint)?;
            load()
        };
        if table.is_null() {
            return Err(LoadError::NullTable);
        }

        let api = NdiApi {
            table,
            _library: Some(library),
        };
        api.check_required()?;
        Ok(api)
    }

    /// Wrap a table that is not in a library (tests, or a runtime loaded some
    /// other way).
    ///
    /// # Safety
    ///
    /// Every non-null slot must be a function with the signature the SDK
    /// gives it, callable from any thread, and behaving as the SDK documents
    /// (strings and frames it returns valid until given back).
    pub unsafe fn from_static(table: &'static NdiLibV5) -> Result<NdiApi, LoadError> {
        let api = NdiApi {
            table,
            _library: None,
        };
        api.check_required()?;
        Ok(api)
    }

    /// The function table.
    pub fn table(&self) -> &NdiLibV5 {
        // SAFETY: `table` is non-null (checked in `load`; a reference in
        // `from_static`), points to a table that is never written, and lives
        // as long as the library `self` keeps loaded (or forever).
        unsafe { &*self.table }
    }

    /// `p_NDI->version()`, or "unknown" when the runtime has no version slot.
    pub fn version(&self) -> String {
        match self.table().version {
            Some(version) => {
                // SAFETY: `version` is `const char* (void)` in the table.
                let ptr: *const c_char = unsafe { version() };
                if ptr.is_null() {
                    String::new()
                } else {
                    // SAFETY: non-null, and the SDK returns a NUL-terminated
                    // string that lives as long as the library.
                    unsafe { CStr::from_ptr(ptr) }
                        .to_string_lossy()
                        .into_owned()
                }
            }
            None => "unknown".to_string(),
        }
    }

    fn check_required(&self) -> Result<(), LoadError> {
        let t = self.table();
        let required: [(&'static str, bool); 12] = [
            ("initialize", t.initialize.is_some()),
            ("destroy", t.destroy.is_some()),
            ("find_create_v2", t.find_create_v2.is_some()),
            ("find_destroy", t.find_destroy.is_some()),
            ("find_wait_for_sources", t.find_wait_for_sources.is_some()),
            (
                "find_get_current_sources",
                t.find_get_current_sources.is_some(),
            ),
            ("recv_create_v3", t.recv_create_v3.is_some()),
            ("recv_destroy", t.recv_destroy.is_some()),
            ("recv_capture_v3", t.recv_capture_v3.is_some()),
            ("recv_free_video_v2", t.recv_free_video_v2.is_some()),
            ("recv_free_audio_v3", t.recv_free_audio_v3.is_some()),
            ("recv_free_metadata", t.recv_free_metadata.is_some()),
        ];
        match required.iter().find(|(_, present)| !present) {
            Some((name, _)) => Err(LoadError::MissingFunction(name)),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    fn never(_: &Path) -> bool {
        false
    }

    #[test]
    fn a_bundled_library_next_to_the_executable_comes_first() {
        let app = Path::new("C:/Program Files/CasparCG Client");
        let redist = OsString::from("C:\\Program Files\\NDI\\NDI 6 Runtime\\v6");
        let path =
            library_path_for(true, Some(app), Some(&redist), |p| p.starts_with(app)).unwrap();
        assert_eq!(
            path,
            PathBuf::from(format!(
                "C:/Program Files/CasparCG Client/{}",
                sdk::LIBRARY_NAME
            ))
        );
    }

    #[test]
    fn otherwise_the_runtime_installers_folder() {
        let app = Path::new("C:/CasparCG");
        let redist = OsString::from("C:\\Program Files\\NDI\\NDI 6 Runtime\\v6");
        let path = library_path_for(true, Some(app), Some(&redist), never).unwrap();
        assert_eq!(
            path,
            PathBuf::from(format!(
                "C:\\Program Files\\NDI\\NDI 6 Runtime\\v6\\{}",
                sdk::LIBRARY_NAME
            ))
        );
        let path = library_path_for(false, None, Some(OsStr::new("/opt/ndi/lib")), never).unwrap();
        assert_eq!(
            path,
            PathBuf::from(format!("/opt/ndi/lib/{}", sdk::LIBRARY_NAME))
        );
    }

    #[test]
    fn on_windows_no_runtime_folder_means_no_ndi() {
        for redist in [None, Some(OsStr::new(""))] {
            assert_eq!(
                library_path_for(true, Some(Path::new("C:/x")), redist, never),
                Err(LoadError::RuntimeNotInstalled)
            );
        }
        assert_eq!(
            LoadError::RuntimeNotInstalled.to_string(),
            "NDI_RUNTIME_DIR_V6 environment variable not set. Is the NDI Runtime installed?"
        );
    }

    // difference: ndi/loads-on-every-platform
    #[test]
    fn elsewhere_the_system_loader_is_asked_for_the_library() {
        assert_eq!(
            library_path_for(false, Some(Path::new("/usr/bin")), None, never),
            Ok(PathBuf::from(sdk::LIBRARY_NAME))
        );
    }

    #[test]
    fn messages_are_the_c_plus_plus_warnings() {
        assert_eq!(
            LoadError::MissingEntryPoint.to_string(),
            "Failed to resolve NDIlib_v5_load"
        );
        assert_eq!(
            LoadError::NullTable.to_string(),
            "NDIlib_v5_load() returned NULL"
        );
        assert_eq!(
            LoadError::InitializeFailed.to_string(),
            "NDIlib_initialize() failed"
        );
    }
}
