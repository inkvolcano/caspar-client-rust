//! What the dialogs need from the rest of the client, as traits the host
//! implements (`caspar-ui`'s `settings_host`). They are kept small on
//! purpose: only what the dialogs call.
//!
//! - [`SettingsBackend`]: `caspar-db` (`DatabaseManager`); the models are
//!   `caspar-db`'s own.
//! - [`LayoutRules`], [`PanelCatalog`]: `caspar-common`'s `LayoutPreset.h`,
//!   `PanelRegistry.h` and `PanelPlacement.h`, implemented in [`crate::rules`].
//! - [`SettingsServices`]: `caspar-core` and friends (EventManager, RelayClient,
//!   RepoPublisher, SheetCacheServer, SheetsProjectRegistry, TemplateInstaller,
//!   KeepAwake, LiveRunSheet, ReferenceCapture, ServerReleaseWatcher,
//!   GpiManager, UpdateDialog, ClientRelease).
//! - The server config trait, [`crate::server_config::ServerConfigApi`], is
//!   `caspar-common`'s `ServerConfigSchema.h` and `ServerConfigXml.h`,
//!   implemented in [`crate::rules::CommonServerConfig`].

use std::collections::BTreeMap;

pub use caspar_common::playout::PlayoutType;
/// The models the dialogs read and write are `caspar-db`'s (`Core/Models`),
/// and the GPI actions `caspar-common`'s `Playout::PlayoutType`.
pub use caspar_db::{DeviceModel, GpiPortModel, GpoPortModel, LayoutPresetModel, OscOutputModel};

/// The database, as far as the settings dialogs use it (`DatabaseManager`).
pub trait SettingsBackend {
    /// `getConfigurationByName(key).getValue()`: empty when unset.
    fn config(&self, key: &str) -> String;
    /// `updateConfiguration(ConfigurationModel(0, key, value))`.
    fn set_config(&mut self, key: &str, value: &str);
    /// `getAllConfigurations()`.
    fn all_config(&self) -> BTreeMap<String, String>;
    /// `:/Scripts/Sql/Schema.sql`, the text a new database is made from. Its
    /// Configuration inserts are the defaults Reset Section puts back.
    fn schema_sql(&self) -> String;

    fn devices(&self) -> Vec<DeviceModel>;
    fn device_by_id(&self, id: i32) -> Option<DeviceModel>;
    fn device_by_name(&self, name: &str) -> Option<DeviceModel>;
    fn device_by_address(&self, address: &str) -> Option<DeviceModel>;
    /// An error text, empty when it worked.
    fn insert_device(&mut self, device: &DeviceModel) -> String;
    fn update_device(&mut self, device: &DeviceModel);
    fn delete_device(&mut self, id: i32);
    fn delete_thumbnails(&mut self);

    fn osc_outputs(&self) -> Vec<OscOutputModel>;
    fn osc_output_by_name(&self, name: &str) -> Option<OscOutputModel>;
    fn osc_output_by_address(&self, address: &str) -> Option<OscOutputModel>;
    fn insert_osc_output(&mut self, output: &OscOutputModel);
    fn update_osc_output(&mut self, output: &OscOutputModel);
    fn delete_osc_output(&mut self, id: i32);

    /// Always eight of each.
    fn gpi_ports(&self) -> Vec<GpiPortModel>;
    fn gpo_ports(&self) -> Vec<GpoPortModel>;
    fn update_gpi_port(&mut self, port: GpiPortModel);
    fn update_gpo_port(&mut self, port: GpoPortModel);

    fn layout_presets(&self, scope: &str) -> Vec<LayoutPresetModel>;
    fn save_layout_preset(&mut self, name: &str, scope: &str, data: &str);
    fn rename_layout_preset(&mut self, id: i32, name: &str);
    fn delete_layout_preset(&mut self, id: i32);
}

/// `PanelRegistry::Entry`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelEntry {
    pub id: String,
    pub display_name: String,
    pub default_size_mode: String,
    pub legacy: bool,
}

/// `PanelRegistry` and `PanelPlacement`.
pub trait PanelCatalog {
    fn all(&self) -> Vec<PanelEntry>;
    fn offered_ids(&self, include_legacy: bool) -> Vec<String>;
    fn display_name(&self, id: &str) -> String;
    fn default_size_mode(&self, id: &str) -> String;
    /// `PanelPlacement::columnKeys`.
    fn column_keys(&self, simple_mode: bool) -> Vec<String>;
    /// `PanelPlacement::isPlaced`.
    fn is_placed(&self, panel_id: &str, column_contents: &[String]) -> bool;
}

/// `LayoutPreset.h`.
pub trait LayoutRules {
    fn keys_for(&self, scope: &str) -> Vec<String>;
    fn serialise(&self, values: &BTreeMap<String, String>) -> String;
    fn deserialise(&self, json: &str, scope: &str) -> BTreeMap<String, String>;
    fn sanitise_name(&self, name: &str) -> String;
    fn same_name(&self, left: &str, right: &str) -> bool;
}

pub const SCOPE_PANEL: &str = "panel";
pub const SCOPE_SIMPLE: &str = "simple";

/// `RelayClient::PackListing`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackListing {
    pub name: String,
    pub version: String,
    pub files: i32,
}

/// `SheetsProject`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SheetsProject {
    pub name: String,
    pub folder: String,
}

/// What a service reports back later. The original delivers these as Qt
/// signals; here the dialog drains them each frame.
#[derive(Clone, Debug, PartialEq)]
pub enum ServiceEvent {
    /// `RelayClient::progress`.
    RelayProgress(String),
    /// `RelayClient::packsListed`.
    PacksListed {
        packs: Vec<PackListing>,
        assigned_here: Vec<String>,
        source_assigns: bool,
        error: String,
    },
    /// `RelayClient::checkInTested`.
    CheckInTested { line: String, ok: bool },
    /// `RepoPublisher::progress`.
    PublishProgress(String),
    /// `RepoPublisher::planned`.
    PublishPlanned { files: Vec<String>, problem: String },
    /// `RepoPublisher::pushed`.
    Pushed { ok: bool, summary: String },
    /// `CasparDevice::connectionStateChanged` for a Test Connection.
    ConnectionTested {
        address: String,
        port: i32,
        connected: bool,
    },
}

/// Everything outside the database that the dialogs reach. Calls that start
/// work return at once; results come back through [`SettingsServices::poll`].
pub trait SettingsServices {
    fn poll(&mut self) -> Vec<ServiceEvent>;

    // EventManager
    fn status(&mut self, text: &str, timeout_ms: i32, error: bool);
    fn fire_rebuild_layout(&mut self);
    fn fire_refresh_library(&mut self);
    fn fire_auto_refresh_library(&mut self, on: bool, interval_ms: i32);
    fn fire_osc_output_changed(&mut self);
    fn fire_unit_settings_changed(&mut self);
    fn fire_undo_limit_changed(&mut self, limit: i32);
    /// `SettingsDialog::hotkeyChanged`.
    fn hotkeys_changed(&mut self);
    /// A captured key press as `QKeySequence::toString()` (portable) text, the
    /// form hotkeys are stored in: `caspar_ui`'s `shortcuts`, so what is stored
    /// is what the hotkey matcher reads back. Empty for a key Qt has no code
    /// for.
    fn key_sequence_text(&self, modifiers: egui::Modifiers, key: egui::Key) -> String;
    /// `SettingsDialog::gpiBindingChanged`, after the GPI device was told.
    fn gpi_binding_changed(&mut self, gpi: i32, action: PlayoutType);
    /// The appearance settings changed: reload them (`AppearanceSettings::load`,
    /// `ColorCache`, `ChannelColor`, the style sheet, `MeterBallistics::setClipDb`,
    /// `KeepAwake::apply`, `RundownWidgetHelper::invalidateConfigCache`).
    fn appearance_changed(&mut self);
    /// `RundownWidgetHelper::invalidateConfigCache`.
    fn invalidate_rundown_config(&mut self);
    /// The font size to use now (the debounced style sheet write).
    fn apply_font_size(&mut self, pixels: i32);
    /// `MeterBallistics::setClipDb`.
    fn set_meter_clip_db(&mut self, db: f64);

    // GpiManager
    fn setup_gpi_port(&mut self, gpi: i32, rising_edge: bool);
    fn setup_gpo_port(&mut self, gpo: i32, pulse_length_millis: i32, rising_edge: bool);
    fn reinitialize_gpi(&mut self);

    // Things with their own setting stores or side effects.
    fn keep_awake_enabled(&self) -> bool;
    fn set_keep_awake(&mut self, on: bool);
    fn live_run_sheet_enabled(&self) -> bool;
    fn set_live_run_sheet(&mut self, on: bool);
    fn server_release_notice_enabled(&self) -> bool;
    fn set_server_release_notice(&mut self, on: bool);
    /// `ReferenceCaptureRules::settingText(ReferenceCapture::setting())`.
    fn reference_source(&self) -> String;
    fn set_reference_source(&mut self, text: &str);
    /// `PreviewWidget::templateRenderingAvailable`.
    fn template_rendering_available(&self) -> bool;
    /// Non-loopback IPv4 addresses of this machine.
    fn local_ipv4_addresses(&self) -> Vec<String>;
    /// `StreamCommand::presets()`: (name, parameters, note).
    fn stream_presets(&self) -> Vec<(String, String, String)>;

    // SheetCacheServer
    fn sheet_cache_port(&self) -> i32;
    fn sheet_cache_directory(&self) -> String;
    /// (count, bytes)
    fn cached_sheet_count(&self) -> (i32, i64);
    /// Files removed, or the error.
    fn clear_sheet_cache(&mut self) -> Result<i32, String>;
    fn restart_web_server(&mut self);
    fn start_web_server(&mut self);
    fn application_dir(&self) -> String;

    // SheetsProjectRegistry
    fn discover_sheet_projects(&mut self) -> Vec<SheetsProject>;
    /// (local, found)
    fn read_local_flag(&self, folder: &str) -> (bool, bool);
    fn write_local_flag(&mut self, folder: &str, local: bool) -> Result<(), String>;
    fn read_api_key(&self, folder: &str) -> String;
    fn write_api_key(&mut self, folder: &str, key: &str) -> Result<(), String>;

    // TemplateInstaller
    fn template_push_enabled(&self) -> bool;
    fn template_push_token(&self) -> String;
    fn templates_root(&self) -> String;
    fn new_token(&mut self) -> String;

    // RelayClient
    fn relay_enabled(&self) -> bool;
    fn relay_url(&self) -> String;
    fn relay_token(&self) -> String;
    fn relay_poll_minutes(&self) -> i32;
    fn relay_files_per_poll(&self) -> i32;
    fn relay_pack_filter(&self) -> Vec<String>;
    fn relay_packs_decided_locally(&self) -> bool;
    fn relay_check_in_url(&self) -> String;
    fn relay_check_in_token(&self) -> String;
    fn relay_heartbeat_minutes(&self) -> i32;
    fn relay_last_summary(&self) -> String;
    fn relay_source_label(&self) -> String;
    fn relay_start(&mut self);
    fn relay_ping(&mut self);
    /// False when already checking or nothing is configured.
    fn relay_check_now(&mut self) -> bool;
    fn relay_list_packs(&mut self);
    fn relay_ping_check_in(&mut self);

    // RepoPublisher
    fn repo_is_master(&self) -> bool;
    fn repo_push_token(&self) -> String;
    fn repo_prepare(&mut self);
    fn repo_push(&mut self, message: &str);

    // UpdateDialog / ClientRelease
    fn update_sources(&self) -> Vec<String>;
    fn update_source(&self) -> String;
    fn update_token(&self) -> String;
    fn open_update_dialog(&mut self);

    /// `QFileDialog::getExistingDirectory`: `None` when cancelled. Answered
    /// synchronously, as the Qt dialog is.
    fn choose_directory(&mut self, title: &str, start: &str) -> Option<String>;
    /// `QFileDialog::getOpenFileName`, with a Qt filter string
    /// (`"CasparCG (*.xml)"`): `None` when cancelled.
    fn choose_file(&mut self, title: &str, start: &str, filter: &str) -> Option<String>;

    // CasparDevice for the Device dialog's Test Connection.
    fn test_connection(&mut self, address: &str, port: Option<i32>);
    /// The Device dialog closed: drop its test device, as the original's
    /// dies with the dialog.
    /// Defaults to nothing, for hosts that keep no test device.
    fn cancel_test(&mut self) {}

    // ServerReleases defaults shown as placeholders.
    fn server_releases_api(&self) -> String;
    fn server_nightlies_root(&self) -> String;
}
