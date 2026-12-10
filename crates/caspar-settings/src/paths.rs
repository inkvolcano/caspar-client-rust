//! Where the C++ client keeps its files.
//!
//! Every setting the client itself has (servers, hotkeys, the panel layout and
//! its named presets, appearance, everything the Settings dialog shows) is a
//! row in the SQLite database `~/.CasparCG/Client/Database.s3db`, on every
//! platform. Nothing of the client's is in the registry or in a plist, so a
//! venue keeps its whole setup by keeping that folder; `caspar-db` reads it.
//!
//! The Push tool is the exception: it keeps its source folder and target list
//! in `QSettings("CasparCG", "TemplatePush")` ([`crate::push`]).

use std::path::PathBuf;

/// `QDir::homePath()`, with `/` separators as Qt gives it.
///
/// Unix: `$HOME` cleaned (`QDir::cleanPath`: no `//`, `.` or `..`, no
/// trailing `/`), or `/` when it is empty or unset. Windows: Qt asks for the
/// user profile directory, which is what `%USERPROFILE%` holds; failing that
/// `%HOMEDRIVE%%HOMEPATH%`, then `%HOME%`, then the root of the system drive.
pub fn home_path() -> String {
    #[cfg(windows)]
    {
        let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        let home = var("USERPROFILE")
            .or_else(|| match (var("HOMEDRIVE"), var("HOMEPATH")) {
                (Some(d), Some(p)) => Some(format!("{d}{p}")),
                _ => None,
            })
            .or_else(|| var("HOME"))
            .unwrap_or_else(|| {
                format!(
                    "{}/",
                    var("SystemDrive").unwrap_or_else(|| "C:".to_string())
                )
            });
        let home = home.replace('\\', "/");
        // QDir::cleanPath drops a trailing separator except at a drive root.
        if home.len() > 3 && home.ends_with('/') {
            home.trim_end_matches('/').to_string()
        } else {
            home
        }
    }
    #[cfg(not(windows))]
    {
        // qfilesystemengine_unix.cpp: `QDir::cleanPath($HOME)`, or the root
        // when it is empty or unset. Checked against Qt by
        // caspar-rundown-io/tests/names.rs (`home` cases).
        match std::env::var_os("HOME") {
            Some(h) if !h.is_empty() => qtcompat::file_info::clean_path(&h.to_string_lossy()),
            _ => "/".to_string(),
        }
    }
}

/// The client's data folder, `<home>/.CasparCG/Client`, as `Main.cpp`,
/// `BugReport.cpp` and `UpdateDialog.cpp` build it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataFolder {
    root: PathBuf,
}

impl DataFolder {
    /// The folder under the current user's home.
    pub fn for_current_user() -> DataFolder {
        DataFolder::under_home(&home_path())
    }

    /// The folder under a given home (for tests, or another user's profile).
    pub fn under_home(home: &str) -> DataFolder {
        DataFolder {
            root: PathBuf::from(format!("{home}/.CasparCG/Client")),
        }
    }

    /// The root.
    pub fn root(&self) -> &PathBuf {
        &self.root
    }

    /// `Database.s3db`: every client setting, the layout and its presets.
    /// `--sqlitepath` on the command line overrides it.
    pub fn database(&self) -> PathBuf {
        self.root.join("Database.s3db")
    }

    /// `Logs/`, the client's log files.
    pub fn logs(&self) -> PathBuf {
        self.root.join("Logs")
    }

    /// `AutoSave/`, rundown auto-saves.
    pub fn auto_save(&self) -> PathBuf {
        self.root.join("AutoSave")
    }

    /// `AsRun/`, as-run logs.
    pub fn as_run(&self) -> PathBuf {
        self.root.join("AsRun")
    }
}

/// The file `QSettings(organization, application)` uses when it is an INI
/// file: the native format on Linux and other XDG systems (`.conf`), or
/// `QSettings::IniFormat` anywhere (`.ini`), user scope.
///
/// Linux: `$XDG_CONFIG_HOME` when absolute, else `~/.config`. macOS (INI
/// format only): `~/.config` likewise, as Qt does. Windows (INI format only):
/// the roaming AppData folder.
pub fn ini_settings_path(organization: &str, application: &str) -> Option<PathBuf> {
    let native = !cfg!(any(windows, target_os = "macos"));
    ini_settings_path_with(organization, application, native)
}

/// [`ini_settings_path`], choosing the extension: `native` is `.conf` (the
/// native format on Linux), otherwise `.ini`.
pub fn ini_settings_path_with(
    organization: &str,
    application: &str,
    native: bool,
) -> Option<PathBuf> {
    let base = user_config_dir()?;
    let org = if organization.is_empty() {
        "Unknown Organization"
    } else {
        organization
    };
    let ext = if native { ".conf" } else { ".ini" };
    let sep = if cfg!(windows) { "\\" } else { "/" };
    Some(PathBuf::from(if application.is_empty() {
        format!("{base}{org}{ext}")
    } else {
        format!("{base}{org}{sep}{application}{ext}")
    }))
}

/// The user-scope folder for QSettings INI files, with a trailing separator.
fn user_config_dir() -> Option<String> {
    #[cfg(windows)]
    {
        let appdata = std::env::var("APPDATA").ok().filter(|v| !v.is_empty());
        Some(format!(
            "{}\\",
            appdata.unwrap_or_else(|| "C:\\temp\\qt-user".to_string())
        ))
    }
    #[cfg(not(windows))]
    {
        match std::env::var("XDG_CONFIG_HOME") {
            Ok(x) if x.starts_with('/') => Some(format!("{x}/")),
            Ok(x) if !x.is_empty() && cfg!(target_os = "macos") => {
                Some(format!("{}/{x}/", home_path()))
            }
            _ => Some(format!("{}/.config/", home_path())),
        }
    }
}
