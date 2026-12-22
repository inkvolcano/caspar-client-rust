//! `QSettings("CasparCG", "TemplatePush")`: the tool's saved folder and clients.
//!
//! Two keys, `source` (a string) and `targets` (a `QByteArray` holding a compact
//! JSON array). They are kept where Qt keeps them, through `caspar_settings`,
//! so a machine moving between the C++ tool and this one keeps its list of
//! clients:
//!
//! * Linux and other Unix: Qt's INI format at
//!   `$XDG_CONFIG_HOME/CasparCG/TemplatePush.conf` (default `~/.config`).
//! * Windows: the registry, `HKEY_CURRENT_USER\Software\CasparCG\TemplatePush`.
//! * macOS: the preferences plist, `~/Library/Preferences/com.casparcg.TemplatePush.plist`.
//!
//! Earlier builds of this tool kept an INI file on macOS instead, at
//! `~/Library/Preferences/CasparCG/TemplatePush.conf`. The first start on a Mac
//! moves what that file holds into the plist ([`import_legacy_ini`]).

use crate::target::PushTarget;
use caspar_settings::push::{PushSettings, StoredTarget};
use caspar_settings::Settings;
use std::io;
use std::path::{Path, PathBuf};

/// One row of the clients table, as the operator typed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetRow {
    /// Whether the target is ticked to receive.
    pub send: bool,
    /// The name shown in the log.
    pub name: String,
    /// What the operator typed: `host[:port]`, a relay URL or a GitHub address.
    pub address: String,
    /// The client's push token, or the relay's or GitHub's access token.
    pub token: String,
}

impl TargetRow {
    /// The row `Add` puts in.
    pub fn fresh() -> Self {
        Self {
            send: true,
            name: "Gallery".to_string(),
            address: "127.0.0.1:3000".to_string(),
            token: String::new(),
        }
    }

    /// What `saveSettings` stores for the row. The address is taken apart the
    /// way the tool reads it, so there is one reading of an address, not two:
    /// a client is a host and a port, a relay or a repository the whole address.
    pub fn stored(&self) -> StoredTarget {
        let address = self.address.trim();
        let parsed = PushTarget::from_address(address);
        StoredTarget {
            send: self.send,
            name: self.name.clone(),
            host: if parsed.relay || parsed.github {
                address.to_string()
            } else {
                parsed.host.clone()
            },
            port: parsed.port,
            token: self.token.clone(),
        }
    }

    /// What `loadSettings` puts in the table for a stored target.
    pub fn from_stored(stored: &StoredTarget) -> Self {
        Self {
            send: stored.send,
            name: stored.name.clone(),
            address: stored.address(),
            token: stored.token.clone(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
/// Everything the tool keeps between runs.
pub struct Saved {
    /// The templates folder.
    pub source: String,
    /// The clients table.
    pub targets: Vec<TargetRow>,
}

impl Saved {
    fn to_push_settings(&self) -> PushSettings {
        PushSettings {
            source: self.source.clone(),
            targets: self.targets.iter().map(TargetRow::stored).collect(),
        }
    }

    fn from_push_settings(settings: &PushSettings) -> Self {
        Self {
            source: settings.source.clone(),
            targets: settings
                .targets
                .iter()
                .map(TargetRow::from_stored)
                .collect(),
        }
    }
}

/// The `targets` value: what `saveSettings` writes.
pub fn targets_json(rows: &[TargetRow]) -> Vec<u8> {
    Saved {
        source: String::new(),
        targets: rows.to_vec(),
    }
    .to_push_settings()
    .targets_json()
}

// ---- where it lives ----

/// Where [`Saved`] lives: `QSettings` in the tool, memory in tests.
pub trait Store: Send {
    /// Reads the saved state.
    fn load(&self) -> Saved;
    /// Writes the state.
    fn save(&self, saved: &Saved);
}

type Opener = Box<dyn Fn() -> io::Result<Settings> + Send>;

/// A `QSettings` object, opened afresh for each load and save as
/// `loadSettings` and `saveSettings` do, so a change the other tool made in
/// between is picked up rather than overwritten with a stale copy.
pub struct QtSettings {
    open: Opener,
}

impl QtSettings {
    /// `QSettings("CasparCG", "TemplatePush")`: wherever Qt keeps it here.
    pub fn native() -> Self {
        Self {
            open: Box::new(|| {
                Settings::native(
                    caspar_settings::push::ORGANIZATION,
                    caspar_settings::push::APPLICATION,
                )
            }),
        }
    }

    /// `QSettings(path, QSettings::IniFormat)`, as `tools/test-push.cpp`
    /// redirects the tool.
    pub fn ini(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        Self {
            open: Box::new(move || Settings::ini(path.clone())),
        }
    }

    /// Any other way of opening the settings.
    pub fn with_opener(open: impl Fn() -> io::Result<Settings> + Send + 'static) -> Self {
        Self {
            open: Box::new(open),
        }
    }
}

impl Store for QtSettings {
    fn load(&self) -> Saved {
        match (self.open)() {
            Ok(settings) => Saved::from_push_settings(&PushSettings::load(&settings)),
            Err(_) => Saved::default(),
        }
    }

    fn save(&self, saved: &Saved) {
        if let Ok(mut settings) = (self.open)() {
            saved.to_push_settings().save(&mut settings);
            let _ = settings.sync();
        }
    }
}

/// The store the original uses on this platform. On macOS, the INI file an
/// earlier build of this tool wrote is moved into the plist first.
pub fn native() -> Box<dyn Store> {
    if cfg!(target_os = "macos") {
        let legacy = legacy_ini_path();
        let settings = Settings::native(
            caspar_settings::push::ORGANIZATION,
            caspar_settings::push::APPLICATION,
        );
        if let (Some(legacy), Ok(mut settings)) = (legacy, settings) {
            let _ = import_legacy_ini(&legacy, &mut settings);
        }
    }
    Box::new(QtSettings::native())
}

/// Where earlier builds of this tool kept their settings on macOS:
/// `~/Library/Preferences/CasparCG/TemplatePush.conf`.
pub fn legacy_ini_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty())?;
    Some(legacy_ini_path_under(Path::new(&home)))
}

/// [`legacy_ini_path`] under a given home folder.
pub fn legacy_ini_path_under(home: &Path) -> PathBuf {
    home.join("Library/Preferences/CasparCG/TemplatePush.conf")
}

/// What [`import_legacy_ini`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Import {
    /// There was no legacy file.
    NothingToImport,
    /// The legacy values were copied into the settings.
    Imported,
    /// The settings already held values (saved by the C++ tool, or by this one
    /// since), so they were kept and the legacy file was only set aside.
    AlreadySet,
}

/// Moves `source` and `targets` from the INI file earlier builds of this tool
/// wrote on macOS into `settings`, once.
///
/// The values are copied as stored, so nothing is re-read or re-written on the
/// way. Values already in `settings` win: they are what the C++ tool sees. In
/// both cases the legacy file is renamed to `TemplatePush.conf.imported`
/// (kept, not deleted) so the import never runs again.
pub fn import_legacy_ini(legacy: &Path, settings: &mut Settings) -> io::Result<Import> {
    if !legacy.is_file() {
        return Ok(Import::NothingToImport);
    }

    const KEYS: [&str; 2] = ["source", "targets"];
    let outcome = if KEYS.iter().any(|key| settings.contains(key)) {
        Import::AlreadySet
    } else {
        let old = Settings::ini(legacy)?;
        for key in KEYS {
            if let Some(value) = old.value(key) {
                settings.set_value(key, value);
            }
        }
        settings.sync()?;
        Import::Imported
    };

    let mut aside = legacy.as_os_str().to_owned();
    aside.push(".imported");
    std::fs::rename(legacy, PathBuf::from(aside))?;
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<TargetRow> {
        vec![
            TargetRow {
                send: true,
                name: "Gallery".into(),
                address: "10.0.0.5:3000".into(),
                token: "t".into(),
            },
            TargetRow {
                send: false,
                name: "".into(),
                address: "https://example.com/relay.php".into(),
                token: "".into(),
            },
            TargetRow {
                send: true,
                name: "Hub".into(),
                address: "github:acme/templates@dev".into(),
                token: "".into(),
            },
        ]
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "caspar-push-settings-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn relays_and_repositories_store_their_whole_address() {
        let rows = rows();
        assert_eq!(rows[0].stored().host, "10.0.0.5");
        assert_eq!(rows[0].stored().port, 3000);
        assert_eq!(rows[1].stored().host, "https://example.com/relay.php");
        assert_eq!(rows[2].stored().host, "github:acme/templates@dev");
    }

    #[test]
    fn legacy_ini_lives_under_home() {
        match std::env::var_os("HOME").filter(|h| !h.is_empty()) {
            Some(home) => assert_eq!(
                legacy_ini_path(),
                Some(PathBuf::from(home).join("Library/Preferences/CasparCG/TemplatePush.conf"))
            ),
            None => assert_eq!(legacy_ini_path(), None),
        }
    }

    #[test]
    fn targets_round_trip() {
        let json = targets_json(&rows());
        assert!(String::from_utf8_lossy(&json).starts_with(
            r#"[{"host":"10.0.0.5","name":"Gallery","port":3000,"send":true,"token":"t"}"#
        ));
        let dir = temp_dir("roundtrip");
        let store = QtSettings::ini(dir.join("TemplatePush.conf"));
        let saved = Saved {
            source: "/srv/templates".into(),
            targets: rows(),
        };
        store.save(&saved);
        assert_eq!(store.load(), saved);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_keeps_what_it_does_not_own() {
        let dir = temp_dir("keeps");
        let path = dir.join("TemplatePush.conf");
        std::fs::write(&path, "[General]\nother=1\n\n[Window]\ngeometry=abc\n").unwrap();

        let store = QtSettings::ini(&path);
        let saved = Saved {
            source: "/srv/templates".into(),
            targets: vec![TargetRow::fresh()],
        };
        store.save(&saved);
        assert_eq!(store.load(), saved);

        // Qt ends an INI file's lines with \r\n on Windows.
        let text = std::fs::read_to_string(&path)
            .unwrap()
            .replace("\r\n", "\n");
        assert!(text.contains("other=1"));
        assert!(text.contains("[Window]\ngeometry=abc"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The file this tool's own INI writer produced before it used
    /// caspar-settings, for one client and a relay.
    const LEGACY: &str = "[General]\nsource=/Users/op/templates\ntargets=\"@ByteArray([{\\\"host\\\":\\\"10.0.0.5\\\",\\\"name\\\":\\\"Gallery\\\",\\\"port\\\":3000,\\\"send\\\":true,\\\"token\\\":\\\"t\\\"},{\\\"host\\\":\\\"https://example.com/relay.php\\\",\\\"name\\\":\\\"\\\",\\\"port\\\":3000,\\\"send\\\":false,\\\"token\\\":\\\"\\\"}])\"\n";

    // difference: push/settings-left-earlier-builds-port-macos
    #[test]
    fn the_old_mac_file_moves_into_the_native_settings_once() {
        let dir = temp_dir("import");
        let home = dir.join("home");
        let legacy = legacy_ini_path_under(&home);
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, LEGACY).unwrap();

        // Stands in for the plist: an empty settings store.
        let native = dir.join("native.conf");
        let mut settings = Settings::ini(&native).unwrap();
        assert_eq!(
            import_legacy_ini(&legacy, &mut settings).unwrap(),
            Import::Imported
        );
        drop(settings);

        let loaded = QtSettings::ini(&native).load();
        assert_eq!(loaded.source, "/Users/op/templates");
        assert_eq!(loaded.targets, rows()[..2].to_vec());

        assert!(!legacy.exists(), "the old file is set aside");
        assert!(
            legacy.with_extension("conf.imported").exists(),
            "not deleted"
        );

        // A second start finds nothing to import.
        let mut settings = Settings::ini(&native).unwrap();
        assert_eq!(
            import_legacy_ini(&legacy, &mut settings).unwrap(),
            Import::NothingToImport
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // difference: push/settings-left-earlier-builds-port-macos
    #[test]
    fn what_the_cpp_tool_saved_wins_over_the_old_file() {
        let dir = temp_dir("kept");
        let legacy = dir.join("TemplatePush.conf");
        std::fs::write(&legacy, LEGACY).unwrap();

        let native = dir.join("native.conf");
        let store = QtSettings::ini(&native);
        let cpp = Saved {
            source: "/Volumes/gfx".into(),
            targets: vec![TargetRow::fresh()],
        };
        store.save(&cpp);

        let mut settings = Settings::ini(&native).unwrap();
        assert_eq!(
            import_legacy_ini(&legacy, &mut settings).unwrap(),
            Import::AlreadySet
        );
        drop(settings);
        assert_eq!(store.load(), cpp);
        assert!(!legacy.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
