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

/// Set by tests (the smoke and window tests): the folder [`home_path`] gives.
pub const TEST_HOME_VAR: &str = "CASPAR_TEST_HOME";

/// `QDir::homePath()`, with `/` separators as Qt gives it.
///
/// Unix: `$HOME` cleaned (`QDir::cleanPath`: no `//`, `.` or `..`, no
/// trailing `/`), or `/` when it is empty or unset. Windows: see
/// [`windows_home`].
pub fn home_path() -> String {
    // The packaged-build smoke tests (tests/smoke) give the client a folder
    // of its own. On Windows the profile folder comes from the system, not
    // from `%USERPROFILE%`, so they cannot move it through the environment
    // as they do on Unix. Not a C++ setting: the C++ client has no such hook.
    if let Some(home) = std::env::var_os(TEST_HOME_VAR).filter(|h| !h.is_empty()) {
        return qtcompat::file_info::clean_path(&home.to_string_lossy().replace('\\', "/"));
    }
    #[cfg(windows)]
    {
        let var = |name: &str| std::env::var(name).ok();
        let profile = dirs::home_dir().map(|p| p.to_string_lossy().into_owned());
        windows_home(profile, var, |p| std::path::Path::new(p).exists())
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

/// `QFileSystemEngine::homePath()` on Windows (`qfilesystemengine_win.cpp`),
/// given what the system says: `profile` is the user's profile folder
/// (`GetUserProfileDirectory`; here `SHGetKnownFolderPath(FOLDERID_Profile)`,
/// the same folder), `var` reads an environment variable and `exists` is
/// `QFile::exists`.
///
/// Each candidate is taken only when it is set and the folder exists, in
/// Qt's order: the profile folder, `%USERPROFILE%`, `%HOMEDRIVE%%HOMEPATH%`,
/// `%HOME%`, and last `QDir::rootPath()` (`%SystemDrive%/`, or `c:/`).
/// So a `%USERPROFILE%` changed to a folder that does not exist does not
/// move the client's data, as in the C++ client.
pub fn windows_home(
    profile: Option<String>,
    var: impl Fn(&str) -> Option<String>,
    exists: impl Fn(&str) -> bool,
) -> String {
    let usable = |p: &Option<String>| p.as_deref().is_some_and(|p| !p.is_empty() && exists(p));
    let mut home = profile;
    if !usable(&home) {
        home = var("USERPROFILE");
    }
    if !usable(&home) {
        let drive = var("HOMEDRIVE").unwrap_or_default();
        let path = var("HOMEPATH").unwrap_or_default();
        home = Some(format!("{drive}{path}"));
    }
    if !usable(&home) {
        home = var("HOME");
    }
    let home = if usable(&home) {
        home.unwrap_or_default()
    } else {
        let drive = var("SystemDrive").filter(|d| !d.is_empty());
        format!("{}/", drive.unwrap_or_else(|| "c:".to_string()))
    };
    let home = home.replace('\\', "/");
    // QDir::cleanPath drops a trailing separator except at a drive root.
    if home.len() > 3 && home.ends_with('/') {
        home.trim_end_matches('/').to_string()
    } else {
        home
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

/// Every file `QSettings(organization, application)` reads on Linux, in the
/// order it looks a key up (Qt 6.4 on an XDG platform): the user's
/// application file, the user's organisation file, then the application file
/// in each `$XDG_CONFIG_DIRS` folder (`/etc/xdg` when unset), then the
/// organisation file in each. The first is the one written. Files that do not
/// exist are listed too, as Qt lists them.
pub fn ini_settings_search_path(organization: &str, application: &str) -> Option<Vec<PathBuf>> {
    let base = user_config_dir()?;
    let org = if organization.is_empty() {
        "Unknown Organization"
    } else {
        organization
    };
    let app_file = format!("{org}/{application}.conf");
    let org_file = format!("{org}.conf");
    let mut out = Vec::new();
    if !application.is_empty() {
        out.push(PathBuf::from(format!("{base}{app_file}")));
    }
    out.push(PathBuf::from(format!("{base}{org_file}")));
    let dirs: Vec<String> = match std::env::var("XDG_CONFIG_DIRS") {
        Ok(v) if !v.is_empty() => v
            .split(':')
            .filter(|d| !d.is_empty())
            .map(str::to_string)
            .collect(),
        _ => vec!["/etc/xdg".to_string()],
    };
    if !application.is_empty() {
        out.extend(
            dirs.iter()
                .map(|d| PathBuf::from(format!("{d}/{app_file}"))),
        );
    }
    out.extend(
        dirs.iter()
            .map(|d| PathBuf::from(format!("{d}/{org_file}"))),
    );
    Some(out)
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
