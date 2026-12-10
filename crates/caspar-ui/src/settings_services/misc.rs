//! Settings services that are neither a manager nor a server: Keep Awake,
//! the reference picture source, the stream presets, this machine's
//! addresses, whether templates can render, a Sheets project's `local` flag,
//! and the application folder.
//!
//! | Settings call | The original | Here |
//! |---|---|---|
//! | `keep_awake_enabled` / `set_keep_awake` | `KeepAwake::isEnabled` / `setEnabled` | `caspar_ops::keep_awake` |
//! | `reference_source` / `set_reference_source` | `ReferenceCaptureRules::settingText(ReferenceCapture::setting())` / `setSetting(settingFrom(..))` | `caspar_common::reference_capture_rules` on `ReferencePictureSource`, the key `caspar_preview::reference_capture` reads |
//! | `stream_presets` | `StreamCommand::presets()` | `caspar_common::stream_command::presets` |
//! | `local_ipv4_addresses` | `QNetworkInterface::allAddresses()`, IPv4 and not loopback | `if_addrs` |
//! | `template_rendering_available` | `PreviewWidget::templateRenderingAvailable()` | the shell's Preview panel has a web view |
//! | `read_local_flag` / `write_local_flag` | `SheetsProjectRegistry::readLocalFlag` / `getInstance().writeLocalFlag` | `caspar_sheets::project`, on the registry the Sheets panel resolves with |
//! | `application_dir` | `QCoreApplication::applicationDirPath()` | the executable's folder |

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};

use caspar_common::reference_capture_rules as reference;
use caspar_ops::deps::ConfigStore;
use caspar_preview::services::Settings;
use caspar_sheets::project::SheetsProjectRegistry;

/// The setting `ReferenceCapture::setting()` reads.
pub const REFERENCE_SETTING: &str = "ReferencePictureSource";

/// What these calls read and write.
pub struct MiscServices {
    /// The Configuration table (in memory without a database).
    pub settings: Arc<dyn Settings>,
    /// `SheetsProjectRegistry::getInstance()`: shared with the Sheets panel
    /// ([`crate::host::sheets::HostedSheets::projects`]) so a changed `local`
    /// flag reaches the resolver as the original's singleton does.
    pub projects: Arc<RwLock<SheetsProjectRegistry>>,
    /// Whether the Preview panel got its web view. Until the window has tried,
    /// whether this build has one.
    pub template_rendering: bool,
}

impl Default for MiscServices {
    fn default() -> Self {
        Self::new(Arc::new(MemorySettings::default()))
    }
}

impl MiscServices {
    /// Over `settings`, with a registry of its own.
    pub fn new(settings: Arc<dyn Settings>) -> Self {
        Self {
            settings,
            projects: Arc::new(RwLock::new(SheetsProjectRegistry::new())),
            template_rendering: cfg!(feature = "webview"),
        }
    }

    /// Over the client's database.
    pub fn for_database(database: Arc<caspar_db::Database>) -> Self {
        Self::new(Arc::new(crate::host::preview::DbSettings(database)))
    }

    /// `KeepAwake::isEnabled`: on unless switched off.
    pub fn keep_awake_enabled(&self) -> bool {
        caspar_ops::keep_awake::is_enabled(&Config(&*self.settings))
    }

    /// Stores the setting and asks the OS (Windows) for it, or stops asking.
    pub fn set_keep_awake(&mut self, on: bool) {
        caspar_ops::keep_awake::set_enabled(&mut Config(&*self.settings), on);
    }

    /// The stored source as `settingText` writes it: auto, ndi or server.
    pub fn reference_source(&self) -> String {
        let setting = reference::setting_from(&self.settings.get(REFERENCE_SETTING));
        reference::setting_text(setting).to_string()
    }

    /// Unknown text is Automatic, as `settingFrom` reads it.
    pub fn set_reference_source(&mut self, text: &str) {
        let setting = reference::setting_from(text);
        self.settings
            .set(REFERENCE_SETTING, reference::setting_text(setting));
    }

    /// `PreviewWidget::templateRenderingAvailable`.
    pub fn template_rendering_available(&self) -> bool {
        self.template_rendering
    }

    /// `StreamCommand::presets()` as (name, parameters, note).
    pub fn stream_presets(&self) -> Vec<(String, String, String)> {
        caspar_common::stream_command::presets()
            .into_iter()
            .map(|p| {
                (
                    p.name.to_string(),
                    p.parameters.to_string(),
                    p.note.to_string(),
                )
            })
            .collect()
    }

    /// See [`local_ipv4_addresses`].
    pub fn local_ipv4_addresses(&self) -> Vec<String> {
        local_ipv4_addresses()
    }

    /// `SheetsProjectRegistry::readLocalFlag`: (local, found).
    pub fn read_local_flag(&self, folder: &str) -> (bool, bool) {
        caspar_sheets::project::read_local_flag(folder)
    }

    /// `writeLocalFlag`: rewrites the value in project.js, and the registry's copy.
    pub fn write_local_flag(&mut self, folder: &str, local: bool) -> Result<(), String> {
        self.projects
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .write_local_flag(folder, local)
    }

    /// See [`application_dir`].
    pub fn application_dir(&self) -> String {
        application_dir()
    }
}

/// Non-loopback IPv4 addresses of this machine, in interface order.
pub fn local_ipv4_addresses() -> Vec<String> {
    let mut addresses: Vec<String> = Vec::new();
    for interface in if_addrs::get_if_addrs().unwrap_or_default() {
        let ip = interface.ip();
        if ip.is_ipv4() && !ip.is_loopback() {
            addresses.push(ip.to_string());
        }
    }
    addresses
}

/// The folder the executable is in, without a trailing separator; empty
/// when the OS will not say.
pub fn application_dir() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.display().to_string()))
        .unwrap_or_default()
}

/// `caspar_ops`' view of the same settings.
struct Config<'a>(&'a dyn Settings);

impl ConfigStore for Config<'_> {
    fn get(&self, name: &str) -> String {
        self.0.get(name)
    }
    fn set(&mut self, name: &str, value: &str) {
        self.0.set(name, value);
    }
}

/// Settings without a database.
#[derive(Default)]
pub struct MemorySettings(Mutex<HashMap<String, String>>);

impl Settings for MemorySettings {
    fn get(&self, name: &str) -> String {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(name)
            .cloned()
            .unwrap_or_default()
    }
    fn set(&self, name: &str, value: &str) {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(name.to_string(), value.to_string());
    }
}
