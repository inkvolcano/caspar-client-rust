//! What this crate asks of the running client, as traits the application
//! implements (`caspar-ui`'s `host::help`). The data types are the real
//! crates' own (`caspar_db::DeviceModel`); the traits are the seam that keeps
//! this crate free of the database, the device manager and caspar-sheets
//! (which depends on this crate, so it cannot be used here directly).
//!
//! | Here | Implemented over |
//! |---|---|
//! | [`Settings`] | the `caspar-db` Configuration table |
//! | [`Devices`] | the `caspar-db` Device table + `caspar-core` DeviceManager |
//! | [`TemplateSource`] | caspar-sheets' RelayClient settings |
//! | [`ClientFacts`] | PreviewWidget settings, RelayClient status |

/// The Configuration table: `DatabaseManager::getConfigurationByName(name).getValue()`.
/// A missing row reads as an empty string, as it does in the original.
pub trait Settings: Send + Sync {
    /// The value of row `name`; empty when there is none.
    fn get(&self, name: &str) -> String;
    /// Sets row `name` to `value`.
    fn set(&self, name: &str, value: &str);
}

/// One row of the Device table: caspar-db's `DeviceModel`. This crate reads
/// the name, address, port, version, template, media and server paths.
pub use caspar_db::DeviceModel;

/// The servers configured in Settings.
pub trait Devices: Send + Sync {
    /// Every configured server.
    fn all(&self) -> Vec<DeviceModel>;

    /// `getDeviceByName`: None where the original returns an empty model.
    fn by_name(&self, name: &str) -> Option<DeviceModel> {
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
    /// Whether the source is a GitHub repository.
    fn is_github(&self) -> bool;
    /// The branch named in the source address, or empty for the default one.
    fn github_branch(&self) -> String;
    /// `https://api.github.com` unless a GitHub Enterprise Server is set.
    fn github_api(&self) -> String;
    /// The repository as `owner/repo`.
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
    /// Settings: legacy preview.
    fn preview_legacy(&self) -> bool;
    /// Settings: stills preview from file.
    fn preview_stills_from_file(&self) -> bool;
    /// Settings: movie preview.
    fn preview_movies(&self) -> bool;
    /// Settings: template preview.
    fn preview_templates(&self) -> bool;
    /// Settings: audio meters.
    fn preview_audio_meters(&self) -> bool;
    /// Settings: autoplay preview.
    fn preview_autoplay(&self) -> bool;
    /// Whether OGraf is on.
    fn ograf_enabled(&self) -> bool;
    /// Whether templates come from a relay.
    fn relay_enabled(&self) -> bool;
    /// The relay's address.
    fn relay_url(&self) -> String;
    /// How the template source is described.
    fn relay_source_label(&self) -> String;
    /// The packs followed; empty means all.
    fn relay_pack_filter(&self) -> Vec<String>;
    /// What the last relay sync did.
    fn relay_last_summary(&self) -> String;
    /// Whether the Template Push tool is on.
    fn template_push_enabled(&self) -> bool;
    /// `RepoPublisher::isMaster()`; defaults to the setting it reads.
    fn is_master(&self) -> bool;
    /// `qVersion()` in the original; the toolkit and its version here.
    fn toolkit_version(&self) -> String;
}
