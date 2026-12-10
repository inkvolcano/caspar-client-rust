//! Interfaces this crate needs from crates that are not merged yet.
//!
//! Each item names the crate it stands in for. They are kept small on purpose:
//! only what the dialogs call. Reconciled with the real crates at merge.
//!
//! - [`SettingsBackend`]: `caspar-db` (`DatabaseManager`, `Core/Models`).
//! - [`LayoutRules`], [`PanelCatalog`]: `caspar-common` batch C
//!   (`LayoutPreset.h`, `PanelRegistry.h`, `PanelPlacement.h`).
//! - [`SettingsServices`]: `caspar-core` and friends (EventManager, RelayClient,
//!   RepoPublisher, SheetCacheServer, SheetsProjectRegistry, TemplateInstaller,
//!   KeepAwake, LiveRunSheet, ReferenceCapture, ServerReleaseWatcher,
//!   GpiManager, UpdateDialog, ClientRelease).
//! - The server config trait, [`crate::server_config::ServerConfigApi`], stands in for `caspar-common`
//!   (`ServerConfigSchema.h`, `ServerConfigXml.h`) and `ServerProcessControl`.

use std::collections::BTreeMap;

/// `Models/DeviceModel`: one CasparCG server.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceModel {
    /// Database row id.
    pub id: i32,
    /// Display name.
    pub name: String,
    /// Host name or IP address.
    pub address: String,
    /// AMCP port.
    pub port: i32,
    /// User name.
    pub username: String,
    /// Password.
    pub password: String,
    /// Free text description.
    pub description: String,
    /// Server version as last reported.
    pub version: String,
    /// "Yes" or "No", as stored.
    pub shadow: String,
    /// Number of channels.
    pub channels: i32,
    /// Channel video formats, comma separated.
    pub channel_formats: String,
    /// Preview channel (0 for none).
    pub preview_channel: i32,
    /// Locked channel (0 for none).
    pub locked_channel: i32,
    /// Template folder override.
    pub template_path: String,
    /// Media folder override.
    pub media_path: String,
    /// Local server folder.
    pub server_path: String,
}

/// `Models/OscOutputModel`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OscOutputModel {
    /// Database row id.
    pub id: i32,
    /// Display name.
    pub name: String,
    /// Host name or IP address.
    pub address: String,
    /// UDP port.
    pub port: i32,
    /// Free text description.
    pub description: String,
}

/// `Playout::PlayoutType`, in `Playout::enumConstants()` order, which is the
/// order of the GPI action combo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlayoutType {
    /// Stop.
    Stop,
    /// Play.
    Play,
    /// Play now.
    PlayNow,
    /// Pause or resume.
    PauseResume,
    /// Load.
    Load,
    /// Next.
    Next,
    /// Update.
    Update,
    /// Invoke.
    Invoke,
    /// Preview.
    Preview,
    /// Clear.
    Clear,
    /// Clear video layer.
    ClearVideoLayer,
    /// Clear channel.
    ClearChannel,
}

impl PlayoutType {
    /// Every playout type, in combo order.
    pub const ALL: [PlayoutType; 12] = [
        PlayoutType::Stop,
        PlayoutType::Play,
        PlayoutType::PlayNow,
        PlayoutType::PauseResume,
        PlayoutType::Load,
        PlayoutType::Next,
        PlayoutType::Update,
        PlayoutType::Invoke,
        PlayoutType::Preview,
        PlayoutType::Clear,
        PlayoutType::ClearVideoLayer,
        PlayoutType::ClearChannel,
    ];

    /// `Playout::toString`.
    pub fn text(self) -> &'static str {
        match self {
            PlayoutType::Stop => "Stop",
            PlayoutType::Play => "Play",
            PlayoutType::PlayNow => "Play Now",
            PlayoutType::PauseResume => "Pause / Resume",
            PlayoutType::Load => "Load",
            PlayoutType::Next => "Next",
            PlayoutType::Update => "Update",
            PlayoutType::Invoke => "Invoke",
            PlayoutType::Preview => "Preview",
            PlayoutType::Clear => "Clear",
            PlayoutType::ClearVideoLayer => "Clear Video Layer",
            PlayoutType::ClearChannel => "Clear Channel",
        }
    }

    /// Position in [`PlayoutType::ALL`].
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }
}

/// `Models/GpiPortModel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GpiPortModel {
    /// GPI port number.
    pub port: i32,
    /// Whether the port triggers on a rising edge.
    pub rising_edge: bool,
    /// What a trigger does.
    pub action: PlayoutType,
}

/// `Models/GpoPortModel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GpoPortModel {
    /// GPO port number.
    pub port: i32,
    /// Whether the output pulses on a rising edge.
    pub rising_edge: bool,
    /// Pulse length in milliseconds.
    pub pulse_length_millis: i32,
}

/// `Models/LayoutPresetModel`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayoutPresetModel {
    /// Database row id.
    pub id: i32,
    /// Preset name.
    pub name: String,
    /// Scope ([`SCOPE_PANEL`] or [`SCOPE_SIMPLE`]).
    pub scope: String,
    /// Serialised layout values.
    pub data: String,
}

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

    /// All devices.
    fn devices(&self) -> Vec<DeviceModel>;
    /// The device with this id.
    fn device_by_id(&self, id: i32) -> Option<DeviceModel>;
    /// The device with this name.
    fn device_by_name(&self, name: &str) -> Option<DeviceModel>;
    /// The device with this address.
    fn device_by_address(&self, address: &str) -> Option<DeviceModel>;
    /// An error text, empty when it worked.
    fn insert_device(&mut self, device: &DeviceModel) -> String;
    /// Writes a changed device.
    fn update_device(&mut self, device: &DeviceModel);
    /// Deletes a device.
    fn delete_device(&mut self, id: i32);
    /// Deletes all cached thumbnails.
    fn delete_thumbnails(&mut self);

    /// All OSC outputs.
    fn osc_outputs(&self) -> Vec<OscOutputModel>;
    /// The OSC output with this name.
    fn osc_output_by_name(&self, name: &str) -> Option<OscOutputModel>;
    /// The OSC output with this address.
    fn osc_output_by_address(&self, address: &str) -> Option<OscOutputModel>;
    /// Adds an OSC output.
    fn insert_osc_output(&mut self, output: &OscOutputModel);
    /// Writes a changed OSC output.
    fn update_osc_output(&mut self, output: &OscOutputModel);
    /// Deletes an OSC output.
    fn delete_osc_output(&mut self, id: i32);

    /// Always eight of each.
    fn gpi_ports(&self) -> Vec<GpiPortModel>;
    /// All GPO ports.
    fn gpo_ports(&self) -> Vec<GpoPortModel>;
    /// Writes a GPI port.
    fn update_gpi_port(&mut self, port: GpiPortModel);
    /// Writes a GPO port.
    fn update_gpo_port(&mut self, port: GpoPortModel);

    /// Layout presets in a scope.
    fn layout_presets(&self, scope: &str) -> Vec<LayoutPresetModel>;
    /// Saves a layout preset.
    fn save_layout_preset(&mut self, name: &str, scope: &str, data: &str);
    /// Renames a layout preset.
    fn rename_layout_preset(&mut self, id: i32, name: &str);
    /// Deletes a layout preset.
    fn delete_layout_preset(&mut self, id: i32);
}

/// `PanelRegistry::Entry`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelEntry {
    /// Panel id.
    pub id: String,
    /// Name shown to the user.
    pub display_name: String,
    /// Default size mode.
    pub default_size_mode: String,
    /// Whether the panel is legacy (hidden unless asked for).
    pub legacy: bool,
}

/// `PanelRegistry` and `PanelPlacement`.
pub trait PanelCatalog {
    /// Every panel.
    fn all(&self) -> Vec<PanelEntry>;
    /// Ids offered in layout editors.
    fn offered_ids(&self, include_legacy: bool) -> Vec<String>;
    /// The display name for an id.
    fn display_name(&self, id: &str) -> String;
    /// The default size mode for an id.
    fn default_size_mode(&self, id: &str) -> String;
    /// `PanelPlacement::columnKeys`.
    fn column_keys(&self, simple_mode: bool) -> Vec<String>;
    /// `PanelPlacement::isPlaced`.
    fn is_placed(&self, panel_id: &str, column_contents: &[String]) -> bool;
}

/// `LayoutPreset.h`.
pub trait LayoutRules {
    /// The configuration keys a scope owns.
    fn keys_for(&self, scope: &str) -> Vec<String>;
    /// Serialises layout values to JSON.
    fn serialise(&self, values: &BTreeMap<String, String>) -> String;
    /// Reads layout values for a scope from JSON.
    fn deserialise(&self, json: &str, scope: &str) -> BTreeMap<String, String>;
    /// Cleans up a preset name.
    fn sanitise_name(&self, name: &str) -> String;
    /// Whether two preset names count as the same.
    fn same_name(&self, left: &str, right: &str) -> bool;
}

/// Layout preset scope for the panel layout.
pub const SCOPE_PANEL: &str = "panel";
/// Layout preset scope for Simple Mode.
pub const SCOPE_SIMPLE: &str = "simple";

/// `RelayClient::PackListing`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackListing {
    /// Pack name.
    pub name: String,
    /// Pack version.
    pub version: String,
    /// Number of files.
    pub files: i32,
}

/// `SheetsProject`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SheetsProject {
    /// Project name.
    pub name: String,
    /// Project folder.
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
        /// The packs on the relay.
        packs: Vec<PackListing>,
        /// Packs assigned to this client.
        assigned_here: Vec<String>,
        /// Whether the source decides the assignment.
        source_assigns: bool,
        /// Error text ("" when fine).
        error: String,
    },
    /// `RelayClient::checkInTested`.
    CheckInTested {
        /// Result line.
        line: String,
        /// Whether it worked.
        ok: bool,
    },
    /// `RepoPublisher::progress`.
    PublishProgress(String),
    /// `RepoPublisher::planned`.
    PublishPlanned {
        /// Files to publish.
        files: Vec<String>,
        /// Problem text ("" when fine).
        problem: String,
    },
    /// `RepoPublisher::pushed`.
    Pushed {
        /// Whether the push worked.
        ok: bool,
        /// Summary text.
        summary: String,
    },
    /// `CasparDevice::connectionStateChanged` for a Test Connection.
    ConnectionTested {
        /// Address tested.
        address: String,
        /// Port tested.
        port: i32,
        /// Whether the connection came up.
        connected: bool,
    },
}

/// Everything outside the database that the dialogs reach. Calls that start
/// work return at once; results come back through [`SettingsServices::poll`].
pub trait SettingsServices {
    /// Events since the last poll.
    fn poll(&mut self) -> Vec<ServiceEvent>;

    // EventManager
    /// Shows a status bar message.
    fn status(&mut self, text: &str, timeout_ms: i32, error: bool);
    /// Asks the main window to rebuild its layout.
    fn fire_rebuild_layout(&mut self);
    /// Asks the library to refresh.
    fn fire_refresh_library(&mut self);
    /// Turns automatic library refresh on or off.
    fn fire_auto_refresh_library(&mut self, on: bool, interval_ms: i32);
    /// Says the OSC outputs changed.
    fn fire_osc_output_changed(&mut self);
    /// Says the unit settings changed.
    fn fire_unit_settings_changed(&mut self);
    /// Says the undo limit changed.
    fn fire_undo_limit_changed(&mut self, limit: i32);
    /// `SettingsDialog::hotkeyChanged`.
    fn hotkeys_changed(&mut self);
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
    /// Sets up a GPI port.
    fn setup_gpi_port(&mut self, gpi: i32, rising_edge: bool);
    /// Sets up a GPO port.
    fn setup_gpo_port(&mut self, gpo: i32, pulse_length_millis: i32, rising_edge: bool);
    /// Reopens the GPI box.
    fn reinitialize_gpi(&mut self);

    // Things with their own setting stores or side effects.
    /// Whether keep awake is on.
    fn keep_awake_enabled(&self) -> bool;
    /// Turns keep awake on or off.
    fn set_keep_awake(&mut self, on: bool);
    /// Whether the live run sheet is on.
    fn live_run_sheet_enabled(&self) -> bool;
    /// Turns the live run sheet on or off.
    fn set_live_run_sheet(&mut self, on: bool);
    /// Whether the server release notice is on.
    fn server_release_notice_enabled(&self) -> bool;
    /// Turns the server release notice on or off.
    fn set_server_release_notice(&mut self, on: bool);
    /// `ReferenceCaptureRules::settingText(ReferenceCapture::setting())`.
    fn reference_source(&self) -> String;
    /// Sets the reference image source.
    fn set_reference_source(&mut self, text: &str);
    /// `PreviewWidget::templateRenderingAvailable`.
    fn template_rendering_available(&self) -> bool;
    /// Non-loopback IPv4 addresses of this machine.
    fn local_ipv4_addresses(&self) -> Vec<String>;
    /// `StreamCommand::presets()`: (name, parameters, note).
    fn stream_presets(&self) -> Vec<(String, String, String)>;

    // SheetCacheServer
    /// Port of the sheet cache server.
    fn sheet_cache_port(&self) -> i32;
    /// Folder of the sheet cache.
    fn sheet_cache_directory(&self) -> String;
    /// (count, bytes)
    fn cached_sheet_count(&self) -> (i32, i64);
    /// Files removed, or the error.
    fn clear_sheet_cache(&mut self) -> Result<i32, String>;
    /// Restarts the web server.
    fn restart_web_server(&mut self);
    /// Starts the web server.
    fn start_web_server(&mut self);
    /// The application folder.
    fn application_dir(&self) -> String;

    // SheetsProjectRegistry
    /// Finds the Sheets projects.
    fn discover_sheet_projects(&mut self) -> Vec<SheetsProject>;
    /// (local, found)
    fn read_local_flag(&self, folder: &str) -> (bool, bool);
    /// Writes a project's local flag.
    fn write_local_flag(&mut self, folder: &str, local: bool) -> Result<(), String>;
    /// Reads a project's API key.
    fn read_api_key(&self, folder: &str) -> String;
    /// Writes a project's API key.
    fn write_api_key(&mut self, folder: &str, key: &str) -> Result<(), String>;

    // TemplateInstaller
    /// Whether template push is on.
    fn template_push_enabled(&self) -> bool;
    /// The template push token.
    fn template_push_token(&self) -> String;
    /// The templates root folder.
    fn templates_root(&self) -> String;
    /// Makes a new random token.
    fn new_token(&mut self) -> String;

    // RelayClient
    /// Whether the relay is on.
    fn relay_enabled(&self) -> bool;
    /// Relay URL.
    fn relay_url(&self) -> String;
    /// Relay token.
    fn relay_token(&self) -> String;
    /// Relay poll interval in minutes.
    fn relay_poll_minutes(&self) -> i32;
    /// Files fetched per poll.
    fn relay_files_per_poll(&self) -> i32;
    /// Packs this client takes.
    fn relay_pack_filter(&self) -> Vec<String>;
    /// Whether pack assignment is decided here.
    fn relay_packs_decided_locally(&self) -> bool;
    /// Check-in URL.
    fn relay_check_in_url(&self) -> String;
    /// Check-in token.
    fn relay_check_in_token(&self) -> String;
    /// Heartbeat interval in minutes.
    fn relay_heartbeat_minutes(&self) -> i32;
    /// Summary of the last relay run.
    fn relay_last_summary(&self) -> String;
    /// Label for the relay source.
    fn relay_source_label(&self) -> String;
    /// Starts the relay client.
    fn relay_start(&mut self);
    /// Pings the relay.
    fn relay_ping(&mut self);
    /// False when already checking or nothing is configured.
    fn relay_check_now(&mut self) -> bool;
    /// Lists the relay's packs.
    fn relay_list_packs(&mut self);
    /// Pings the check-in endpoint.
    fn relay_ping_check_in(&mut self);

    // RepoPublisher
    /// Whether this client is the repository master.
    fn repo_is_master(&self) -> bool;
    /// Repository push token.
    fn repo_push_token(&self) -> String;
    /// Plans a repository publish.
    fn repo_prepare(&mut self);
    /// Pushes the repository with a message.
    fn repo_push(&mut self, message: &str);

    // UpdateDialog / ClientRelease
    /// Update sources offered.
    fn update_sources(&self) -> Vec<String>;
    /// The update source in use.
    fn update_source(&self) -> String;
    /// The update token.
    fn update_token(&self) -> String;
    /// Opens the update dialog.
    fn open_update_dialog(&mut self);

    /// `QFileDialog::getExistingDirectory`: `None` when cancelled. Answered
    /// synchronously, as the Qt dialog is.
    fn choose_directory(&mut self, title: &str, start: &str) -> Option<String>;
    /// `QFileDialog::getOpenFileName`, with a Qt filter string
    /// (`"CasparCG (*.xml)"`): `None` when cancelled.
    fn choose_file(&mut self, title: &str, start: &str, filter: &str) -> Option<String>;

    // CasparDevice for the Device dialog's Test Connection.
    /// Tests a connection to a server (default port when `None`).
    fn test_connection(&mut self, address: &str, port: Option<i32>);
    /// The Device dialog closed: drop its test device, as the original's
    /// dies with the dialog.
    /// Defaults to nothing, for hosts that keep no test device.
    fn cancel_test(&mut self) {}

    // ServerReleases defaults shown as placeholders.
    /// The server releases API URL.
    fn server_releases_api(&self) -> String;
    /// The server nightlies root URL.
    fn server_nightlies_root(&self) -> String;
}
