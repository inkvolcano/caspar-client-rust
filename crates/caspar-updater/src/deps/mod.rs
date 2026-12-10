//! What this crate needs from crates that are being ported in parallel.
//!
//! Per the wave-2 plan, each is the *interface* only: a module that ports just
//! the rules used here (marked with the crate it stands in for), or a trait the
//! application implements. They are reconciled with the real crates at merge.
//!
//! The pure rules this crate once carried copies of now come from
//! `caspar_common` (client_release, server_releases, bug_report_rules) and
//! `caspar_ops::template_installer`.
//!
//! | Here | Stands in for |
//! |---|---|
//! | [`Settings`] | `caspar-db` configuration table (item 7) |
//! | [`Devices`] | `caspar-db` device table + `caspar-core` DeviceManager (items 7, 12) |
//! | [`TemplateSource`] | RelayClient (wave-2 item 21, caspar-sheets) |
//! | [`ClientFacts`] | PreviewWidget settings, RelayClient status (items 20, 21) |

/// The Configuration table: `DatabaseManager::getConfigurationByName(name).getValue()`.
/// A missing row reads as an empty string, as it does in the original.
pub trait Settings: Send + Sync {
    fn get(&self, name: &str) -> String;
    fn set(&self, name: &str, value: &str);
}

/// One row of the Device table, as far as this crate reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    pub address: String,
    pub port: i32,
    pub version: String,
    pub template_path: String,
    pub media_path: String,
    pub server_path: String,
}

/// The servers configured in Settings.
pub trait Devices: Send + Sync {
    fn all(&self) -> Vec<Device>;

    /// `getDeviceByName`: None where the original returns an empty model.
    fn by_name(&self, name: &str) -> Option<Device> {
        self.all().into_iter().find(|d| d.name == name)
    }

    /// `updateDevice` with only the server path changed, then
    /// `DeviceManager::refresh()`.
    fn set_server_path(&self, name: &str, path: &str);

    /// After a server switch: connect the device now if it is not connected,
    /// rather than wait for the next retry.
    fn connect_if_disconnected(&self, name: &str);
}

/// The template source as RelayClient describes it.
pub trait TemplateSource: Send + Sync {
    fn is_github(&self) -> bool;
    /// The branch named in the source address, or empty for the default one.
    fn github_branch(&self) -> String;
    /// `https://api.github.com` unless a GitHub Enterprise Server is set.
    fn github_api(&self) -> String;
    fn github_owner_repo(&self) -> String;
    /// The packs this client follows; empty means all of them.
    fn pack_filter(&self) -> Vec<String>;
    /// `TemplateInstaller::templatesRoot()`: empty when none is configured.
    fn templates_root(&self) -> String;

    /// `RelayClient::packOfTreePath`: the first folder of a tree path, or
    /// empty for a root file and for a folder the repository keeps for itself
    /// (`.github` and the like).
    fn pack_of_tree_path(&self, path: &str) -> String {
        match path.find('/') {
            Some(slash) if slash > 0 => {
                let pack = &path[..slash];
                if pack.starts_with('.') || !caspar_ops::template_installer::is_safe_segment(pack) {
                    String::new()
                } else {
                    pack.to_string()
                }
            }
            _ => String::new(),
        }
    }
}

/// What about.txt says about the client beyond the database: things other
/// parts of the client own.
pub trait ClientFacts: Send + Sync {
    fn preview_legacy(&self) -> bool;
    fn preview_stills_from_file(&self) -> bool;
    fn preview_movies(&self) -> bool;
    fn preview_templates(&self) -> bool;
    fn preview_audio_meters(&self) -> bool;
    fn preview_autoplay(&self) -> bool;
    fn ograf_enabled(&self) -> bool;
    fn relay_enabled(&self) -> bool;
    fn relay_url(&self) -> String;
    fn relay_source_label(&self) -> String;
    fn relay_pack_filter(&self) -> Vec<String>;
    fn relay_last_summary(&self) -> String;
    fn template_push_enabled(&self) -> bool;
    /// `RepoPublisher::isMaster()`; defaults to the setting it reads.
    fn is_master(&self) -> bool;
    /// `qVersion()` in the original; the toolkit and its version here.
    fn toolkit_version(&self) -> String;
}
