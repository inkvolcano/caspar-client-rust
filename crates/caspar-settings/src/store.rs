//! `QSettings`: one interface over the three places Qt keeps settings.
//!
//! | Platform | `QSettings("CasparCG", "TemplatePush")` lives in |
//! |---|---|
//! | Windows | `HKEY_CURRENT_USER\Software\CasparCG\TemplatePush` |
//! | macOS | `~/Library/Preferences/com.casparcg.TemplatePush.plist` |
//! | Linux and others | `~/.config/CasparCG/TemplatePush.conf` (INI), then Qt's fallbacks ([`FallbackSettings`]) |
//!
//! [`Settings::native`] opens the one the C++ build on this platform would
//! have used, so a setting the C++ tool saved is there when the Rust one
//! starts, and the other way round.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use crate::ini::{self, normalized_key, Key, SettingsMap};
use crate::value::Value;

/// `QSettings::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// `QSettings::NoError`.
    NoError,
    /// `QSettings::AccessError`.
    AccessError,
    /// `QSettings::FormatError`.
    FormatError,
}

/// Storage behind a [`Settings`]. Keys arrive normalised.
pub trait Backend {
    /// Every key, in the order `QSettings::allKeys()` gives them.
    fn all_keys(&self) -> Vec<String>;
    /// The entry for the key, if any.
    fn get(&self, key: &str) -> Option<Value>;
    /// Sets `key` to `value`.
    fn set(&mut self, key: &str, value: Value);
    /// Removes the key and every key below it.
    fn remove(&mut self, key: &str);
    /// The groups at the top level, sorted: `QSettings::childGroups()`.
    fn child_groups(&self) -> Vec<String> {
        let mut groups: Vec<String> = self
            .all_keys()
            .into_iter()
            .filter_map(|k| k.split_once('/').map(|(g, _)| g.to_string()))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        groups.sort_by(|a, b| qtcompat::compare_utf16(a, b));
        groups
    }
    /// Removes every key: `QSettings::clear()`.
    fn clear(&mut self) {
        for key in self.all_keys() {
            self.remove(&key);
        }
    }
    /// Writes pending changes and picks up changes made by others.
    fn sync(&mut self) -> io::Result<()>;
    /// The status.
    fn status(&self) -> Status;
    /// `QSettings::fileName()`: a path, or a registry path on Windows.
    fn location(&self) -> String;
}

/// A `QSettings` object.
pub struct Settings {
    backend: Box<dyn Backend>,
}

impl Settings {
    /// `QSettings(organization, application)` with the native format.
    pub fn native(organization: &str, application: &str) -> io::Result<Settings> {
        #[cfg(windows)]
        {
            let backend = crate::registry::RegistrySettings::open(organization, application)?;
            Ok(Settings::with_backend(Box::new(backend)))
        }
        #[cfg(target_os = "macos")]
        {
            let backend = crate::mac::PreferencesSettings::open(organization, application);
            Ok(Settings::with_backend(Box::new(backend)))
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let files = crate::paths::ini_settings_search_path(organization, application)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no home folder"))?;
            Ok(Settings::with_backend(Box::new(FallbackSettings::open(
                files,
            )?)))
        }
    }

    /// `QSettings(path, QSettings::IniFormat)`.
    pub fn ini(path: impl Into<PathBuf>) -> io::Result<Settings> {
        Ok(Settings::with_backend(Box::new(IniSettings::open(path)?)))
    }

    /// Returns it with the backend set.
    pub fn with_backend(backend: Box<dyn Backend>) -> Settings {
        Settings { backend }
    }

    /// `QSettings::value(key)`; `None` where Qt returns its default.
    ///
    /// As in Qt, only a key that is empty as given is refused: `"/"`
    /// normalises to `""` and finds an entry stored under an empty key (an
    /// INI line such as `=x` or `\=x`).
    pub fn value(&self, key: &str) -> Option<Value> {
        if key.is_empty() {
            // "QSettings::value: Empty key passed"
            return None;
        }
        self.backend.get(&normalized_key(key))
    }

    /// `QSettings::value(key).toString()`.
    pub fn string(&self, key: &str) -> String {
        self.value(key).map(|v| v.to_qstring()).unwrap_or_default()
    }

    /// Sets the value.
    ///
    /// As in Qt, only a key that is empty as given is refused; `"/"` sets the
    /// entry with the empty key.
    pub fn set_value(&mut self, key: &str, value: impl Into<Value>) {
        if key.is_empty() {
            // "QSettings::setValue: Empty key passed"
            return;
        }
        self.backend.set(&normalized_key(key), value.into());
    }

    /// Removes an entry.
    ///
    /// An empty key (after normalising) removes every entry, as
    /// `QSettings::remove("")` does at the top level.
    pub fn remove(&mut self, key: &str) {
        let key = normalized_key(key);
        if key.is_empty() {
            self.backend.clear();
            return;
        }
        self.backend.remove(&key);
    }

    /// Whether the key is present.
    pub fn contains(&self, key: &str) -> bool {
        self.value(key).is_some()
    }

    /// Every key, in the order `QSettings::allKeys()` gives them.
    pub fn all_keys(&self) -> Vec<String> {
        self.backend.all_keys()
    }

    /// `QSettings::childGroups()` at the top level, sorted.
    pub fn child_groups(&self) -> Vec<String> {
        self.backend.child_groups()
    }

    /// `QSettings::childKeys()` at the top level.
    pub fn child_keys(&self) -> Vec<String> {
        self.all_keys()
            .into_iter()
            .filter(|k| !k.contains('/'))
            .collect()
    }

    /// The sync.
    pub fn sync(&mut self) -> io::Result<()> {
        self.backend.sync()
    }

    /// The status.
    pub fn status(&self) -> Status {
        self.backend.status()
    }

    /// The location.
    pub fn location(&self) -> String {
        self.backend.location()
    }
}

impl Drop for Settings {
    /// QSettings writes its changes when it is destroyed.
    fn drop(&mut self) {
        let _ = self.backend.sync();
    }
}

/// An INI file as `QConfFileSettingsPrivate` keeps it: what was on disk, plus
/// the changes made since, merged into the file again at [`Backend::sync`].
pub struct IniSettings {
    path: PathBuf,
    original: SettingsMap,
    added: SettingsMap,
    removed: BTreeSet<Key>,
    /// Sections QSettings would not have parsed yet, and whether each parses
    /// cleanly: a format error inside one shows in the status only once a
    /// lookup makes Qt parse it.
    unparsed: RefCell<Vec<ini::Section>>,
    status: Cell<Status>,
    eol: &'static str,
}

impl IniSettings {
    /// Opens the INI file at `path`, reading it if it exists.
    pub fn open(path: impl Into<PathBuf>) -> io::Result<IniSettings> {
        let mut s = IniSettings {
            path: path.into(),
            original: SettingsMap::new(),
            added: SettingsMap::new(),
            removed: BTreeSet::new(),
            unparsed: RefCell::new(Vec::new()),
            status: Cell::new(Status::NoError),
            eol: if cfg!(windows) { "\r\n" } else { "\n" },
        };
        s.reread()?;
        Ok(s)
    }

    /// The line ending written: `"\n"`, or `"\r\n"` on Windows as Qt does.
    pub fn set_line_ending(&mut self, eol: &'static str) {
        self.eol = eol;
    }

    /// The path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// `QSettingsPrivate::setStatus`: the first error sticks.
    fn set_status(&self, status: Status) {
        if self.status.get() == Status::NoError {
            self.status.set(status);
        }
    }

    /// `ensureSectionParsed` for `key`.
    fn parse_section_for(&self, key: &str) {
        let mut unparsed = self.unparsed.borrow_mut();
        let Some(section) =
            ini::section_for_key(unparsed.iter().map(|s| s.name.as_str()), key).map(str::to_string)
        else {
            return;
        };
        if let Some(i) = unparsed.iter().position(|s| s.name == section) {
            if !unparsed.remove(i).ok {
                self.set_status(Status::FormatError);
            }
        }
    }

    /// `ensureAllSectionsParsed`.
    fn parse_all_sections(&self) {
        let failed = self.unparsed.borrow_mut().drain(..).any(|s| !s.ok);
        if failed {
            self.set_status(Status::FormatError);
        }
    }

    fn reread(&mut self) -> io::Result<()> {
        match std::fs::read(&self.path) {
            Ok(data) => {
                let parsed = ini::parse(&data);
                if parsed.file_format_error {
                    self.set_status(Status::FormatError);
                }
                self.original = parsed.map;
                *self.unparsed.borrow_mut() = parsed.sections;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                self.original.clear();
                self.unparsed.borrow_mut().clear();
            }
            Err(e) => {
                self.set_status(Status::AccessError);
                return Err(e);
            }
        }
        Ok(())
    }

    fn merged(&self) -> SettingsMap {
        let mut result = self.original.clone();
        for key in &self.removed {
            result.remove(key);
        }
        for (k, v) in &self.added {
            result.insert(k.clone(), v.clone());
        }
        result
    }
}

impl Backend for IniSettings {
    fn all_keys(&self) -> Vec<String> {
        self.parse_all_sections();
        self.merged().into_keys().map(|k| k.0).collect()
    }

    fn get(&self, key: &str) -> Option<Value> {
        self.parse_section_for(key);
        let key = Key(key.to_string());
        if let Some(v) = self.added.get(&key) {
            return Some(v.clone());
        }
        if self.removed.contains(&key) {
            return None;
        }
        self.original.get(&key).cloned()
    }

    fn set(&mut self, key: &str, value: Value) {
        let key = Key(key.to_string());
        self.removed.remove(&key);
        self.added.insert(key, value);
    }

    fn remove(&mut self, key: &str) {
        let prefix = format!("{key}/");
        self.parse_section_for(key);
        self.parse_section_for(&prefix);
        // Qt removes only what it has parsed: keys of a section it has not
        // parsed yet (an `[a/b]` header when removing "a") stay.
        let unparsed: BTreeSet<Key> = self
            .unparsed
            .borrow()
            .iter()
            .flat_map(|s| s.keys.iter().cloned())
            .collect();
        self.added
            .retain(|k, _| k.0 != key && !k.0.starts_with(&prefix));
        for k in self.original.keys() {
            if (k.0 == key || k.0.starts_with(&prefix)) && !unparsed.contains(k) {
                self.removed.insert(k.clone());
            }
        }
    }

    fn sync(&mut self) -> io::Result<()> {
        if self.added.is_empty() && self.removed.is_empty() {
            return self.reread();
        }
        if let Some(dir) = self.path.parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir)?;
            }
        }
        // QSettings holds `<file>.lock` while it rereads and writes, so two
        // writers (the C++ and the Rust Push tool included) take turns.
        let mut lock_path = self.path.clone().into_os_string();
        lock_path.push(".lock");
        let mut lock = crate::lockfile::LockFile::new(lock_path);
        lock.lock()?;
        // Pick up what another writer saved since, as Qt does under its lock.
        self.reread()?;
        self.parse_all_sections();
        let merged = self.merged();
        let bytes = ini::write(&merged, self.eol);
        // QSaveFile: write beside, then rename over. The scratch name is this
        // process's own, so two clients (or two Template Push windows) saving
        // at once never write into one scratch file and rename half of each
        // other's over the settings (work item 292).
        let tmp = self
            .path
            .with_extension(format!("rstmp{}", std::process::id()));
        std::fs::write(&tmp, &bytes)?;
        std::fs::rename(&tmp, &self.path)?;
        self.original = merged;
        self.added.clear();
        self.removed.clear();
        Ok(())
    }

    fn status(&self) -> Status {
        self.status.get()
    }

    fn location(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }
}

/// `QSettings(organization, application)` over INI files, with Qt's
/// fallbacks: a key is looked up in each file in turn, writes and removals go
/// to the first file only (a key a later file holds is still there after
/// `remove`), and `allKeys` is every file's keys, sorted.
pub struct FallbackSettings {
    files: Vec<IniSettings>,
    status: Cell<Status>,
}

impl FallbackSettings {
    /// Opens `files[0]` for writing and the rest for reading. A later file
    /// that cannot be read counts as empty and sets `AccessError`.
    pub fn open(files: Vec<PathBuf>) -> io::Result<FallbackSettings> {
        let mut paths = files.into_iter();
        let first = paths
            .next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no settings file"))?;
        let mut opened = vec![IniSettings::open(first)?];
        let status = Cell::new(Status::NoError);
        for path in paths {
            match IniSettings::open(path) {
                Ok(file) => opened.push(file),
                Err(_) => {
                    if status.get() == Status::NoError {
                        status.set(Status::AccessError);
                    }
                }
            }
        }
        Ok(FallbackSettings {
            files: opened,
            status,
        })
    }
}

impl Backend for FallbackSettings {
    fn all_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.files.iter().flat_map(|f| f.all_keys()).collect();
        keys.sort_by(|a, b| qtcompat::compare_utf16(a, b));
        keys.dedup();
        keys
    }

    fn get(&self, key: &str) -> Option<Value> {
        self.files.iter().find_map(|f| f.get(key))
    }

    fn set(&mut self, key: &str, value: Value) {
        self.files[0].set(key, value);
    }

    fn remove(&mut self, key: &str) {
        self.files[0].remove(key);
    }

    fn sync(&mut self) -> io::Result<()> {
        let mut result = Ok(());
        for (i, file) in self.files.iter_mut().enumerate() {
            let synced = file.sync();
            if i == 0 {
                result = synced;
            }
        }
        result
    }

    fn status(&self) -> Status {
        // QSettingsPrivate::setStatus keeps the first error, from any file.
        std::iter::once(self.status.get())
            .chain(self.files.iter().map(|f| f.status()))
            .find(|s| *s != Status::NoError)
            .unwrap_or(Status::NoError)
    }

    fn location(&self) -> String {
        self.files[0].location()
    }
}
