//! Settings in the shell: `caspar-panel-settings`' dialog on the real
//! database and the running core.
//!
//! [`DbBackend`] is the dialog's `SettingsBackend` over `caspar_db::Database`
//! (the original's `DatabaseManager`). [`CoreServices`] is its
//! `SettingsServices`: what reaches the event bus and the servers is real
//! (status bar messages, library refreshes, OSC output and layout events,
//! Test Connection on a live `AmcpDevice`); the services whose crates have
//! not merged yet (relay, sheets, template push, updater, web server)
//! are answered by the settings crate's recording stand-in until they land.
//!
//! With this the Servers section does what the original's does end to end:
//! add, edit, remove and import write the `Device` table, then a
//! `RefreshLibraryEvent` makes the library manager refresh the device
//! manager, which connects new servers and drops removed ones.
//!
//! The GPI tab reaches the box through [`CoreServices::gpi`] (a
//! [`caspar_core::GpiHandle`]) when the client runs one.

use std::collections::BTreeMap;
use std::sync::Arc;

use caspar_core::events::{
    AutoRefreshLibraryEvent, Event, OscOutputChangedEvent, RefreshLibraryEvent, StatusbarEvent,
};
use caspar_core::{ConnectionTest, EventManager, GpiHandle, TestOutcome};
use caspar_panel_settings::deps::{
    DeviceModel, GpiPortModel, GpoPortModel, LayoutPresetModel, OscOutputModel, PlayoutType,
    ServiceEvent, SettingsBackend, SettingsServices, SheetsProject,
};
use caspar_panel_settings::mock::RecordingServices;

// ── Models across the two crates ─────────────────────────────

fn device_from_db(m: caspar_db::DeviceModel) -> DeviceModel {
    DeviceModel {
        id: m.id,
        name: m.name,
        address: m.address,
        port: m.port,
        username: m.username,
        password: m.password,
        description: m.description,
        version: m.version,
        shadow: m.shadow,
        channels: m.channels,
        channel_formats: m.channel_formats,
        preview_channel: m.preview_channel,
        locked_channel: m.locked_channel,
        template_path: m.template_path,
        media_path: m.media_path,
        server_path: m.server_path,
    }
}

fn device_to_db(m: &DeviceModel) -> caspar_db::DeviceModel {
    caspar_db::DeviceModel {
        id: m.id,
        name: m.name.clone(),
        address: m.address.clone(),
        port: m.port,
        username: m.username.clone(),
        password: m.password.clone(),
        description: m.description.clone(),
        version: m.version.clone(),
        shadow: m.shadow.clone(),
        channels: m.channels,
        channel_formats: m.channel_formats.clone(),
        preview_channel: m.preview_channel,
        locked_channel: m.locked_channel,
        template_path: m.template_path.clone(),
        media_path: m.media_path.clone(),
        server_path: m.server_path.clone(),
    }
}

fn osc_from_db(m: caspar_db::OscOutputModel) -> OscOutputModel {
    OscOutputModel {
        id: m.id,
        name: m.name,
        address: m.address,
        port: m.port,
        description: m.description,
    }
}

fn osc_to_db(m: &OscOutputModel) -> caspar_db::OscOutputModel {
    caspar_db::OscOutputModel {
        id: m.id,
        name: m.name.clone(),
        address: m.address.clone(),
        port: m.port,
        description: m.description.clone(),
    }
}

fn playout_from_db(p: caspar_db::PlayoutType) -> PlayoutType {
    use caspar_db::PlayoutType as D;
    match p {
        D::Stop => PlayoutType::Stop,
        D::Play => PlayoutType::Play,
        D::PlayNow => PlayoutType::PlayNow,
        D::PauseResume => PlayoutType::PauseResume,
        D::Load => PlayoutType::Load,
        D::Next => PlayoutType::Next,
        D::Update => PlayoutType::Update,
        D::Invoke => PlayoutType::Invoke,
        D::Preview => PlayoutType::Preview,
        D::Clear => PlayoutType::Clear,
        D::ClearVideoLayer => PlayoutType::ClearVideoLayer,
        D::ClearChannel => PlayoutType::ClearChannel,
    }
}

fn playout_to_db(p: PlayoutType) -> caspar_db::PlayoutType {
    use caspar_db::PlayoutType as D;
    match p {
        PlayoutType::Stop => D::Stop,
        PlayoutType::Play => D::Play,
        PlayoutType::PlayNow => D::PlayNow,
        PlayoutType::PauseResume => D::PauseResume,
        PlayoutType::Load => D::Load,
        PlayoutType::Next => D::Next,
        PlayoutType::Update => D::Update,
        PlayoutType::Invoke => D::Invoke,
        PlayoutType::Preview => D::Preview,
        PlayoutType::Clear => D::Clear,
        PlayoutType::ClearVideoLayer => D::ClearVideoLayer,
        PlayoutType::ClearChannel => D::ClearChannel,
    }
}

/// The original's lookups return an empty model when nothing matches.
fn found<T>(model: T, name: &str) -> Option<T> {
    (!name.is_empty()).then_some(model)
}

// ── The database ─────────────────────────────────────────────

/// `DatabaseManager` for the settings dialogs.
pub struct DbBackend {
    /// The database.
    pub database: Arc<caspar_db::Database>,
    /// Layout presets are written in `LayoutPreset.h`'s JSON, which comes
    /// with caspar-common batch C. Until then the dialog's layout rules are a
    /// stand-in, and what it would write is not the original's format, so
    /// preset writes are refused here rather than put in a real database.
    pub layout_preset_writes: bool,
}

impl DbBackend {
    /// A backend over `database`, with layout preset writes refused.
    pub fn new(database: Arc<caspar_db::Database>) -> Self {
        Self {
            database,
            layout_preset_writes: false,
        }
    }
}

impl SettingsBackend for DbBackend {
    fn config(&self, key: &str) -> String {
        self.database.get_configuration_by_name(key).value
    }

    fn set_config(&mut self, key: &str, value: &str) {
        self.database
            .update_configuration(&caspar_db::ConfigurationModel::new(0, key, value));
    }

    fn all_config(&self) -> BTreeMap<String, String> {
        self.database.get_all_configurations().into_iter().collect()
    }

    fn schema_sql(&self) -> String {
        caspar_db::scripts::SCHEMA.to_string()
    }

    fn devices(&self) -> Vec<DeviceModel> {
        self.database
            .get_devices()
            .into_iter()
            .map(device_from_db)
            .collect()
    }

    fn device_by_id(&self, id: i32) -> Option<DeviceModel> {
        let model = self.database.get_device_by_id(id);
        let name = model.name.clone();
        found(device_from_db(model), &name)
    }

    fn device_by_name(&self, name: &str) -> Option<DeviceModel> {
        let model = self.database.get_device_by_name(name);
        let name = model.name.clone();
        found(device_from_db(model), &name)
    }

    fn device_by_address(&self, address: &str) -> Option<DeviceModel> {
        let model = self.database.get_device_by_address(address);
        let name = model.name.clone();
        found(device_from_db(model), &name)
    }

    fn insert_device(&mut self, device: &DeviceModel) -> String {
        self.database
            .insert_device(&device_to_db(device))
            .err()
            .unwrap_or_default()
    }

    fn update_device(&mut self, device: &DeviceModel) {
        self.database.update_device(&device_to_db(device));
    }

    fn delete_device(&mut self, id: i32) {
        self.database.delete_device(id);
    }

    fn delete_thumbnails(&mut self) {
        self.database.delete_thumbnails();
    }

    fn osc_outputs(&self) -> Vec<OscOutputModel> {
        self.database
            .get_osc_outputs()
            .into_iter()
            .map(osc_from_db)
            .collect()
    }

    fn osc_output_by_name(&self, name: &str) -> Option<OscOutputModel> {
        let model = self.database.get_osc_output_by_name(name);
        let name = model.name.clone();
        found(osc_from_db(model), &name)
    }

    fn osc_output_by_address(&self, address: &str) -> Option<OscOutputModel> {
        let model = self.database.get_osc_output_by_address(address);
        let name = model.name.clone();
        found(osc_from_db(model), &name)
    }

    fn insert_osc_output(&mut self, output: &OscOutputModel) {
        self.database.insert_osc_output(&osc_to_db(output));
    }

    fn update_osc_output(&mut self, output: &OscOutputModel) {
        self.database.update_osc_output(&osc_to_db(output));
    }

    fn delete_osc_output(&mut self, id: i32) {
        self.database.delete_osc_output(id);
    }

    fn gpi_ports(&self) -> Vec<GpiPortModel> {
        self.database
            .get_gpi_ports()
            .into_iter()
            .map(|p| GpiPortModel {
                port: p.port,
                rising_edge: p.rising_edge,
                action: playout_from_db(p.action),
            })
            .collect()
    }

    fn gpo_ports(&self) -> Vec<GpoPortModel> {
        self.database
            .get_gpo_ports()
            .into_iter()
            .map(|p| GpoPortModel {
                port: p.port,
                rising_edge: p.rising_edge,
                pulse_length_millis: p.pulse_length_millis,
            })
            .collect()
    }

    fn update_gpi_port(&mut self, port: GpiPortModel) {
        self.database.update_gpi_port(&caspar_db::GpiPortModel::new(
            port.port,
            port.rising_edge,
            playout_to_db(port.action),
        ));
    }

    fn update_gpo_port(&mut self, port: GpoPortModel) {
        self.database.update_gpo_port(&caspar_db::GpoPortModel::new(
            port.port,
            port.rising_edge,
            port.pulse_length_millis,
        ));
    }

    fn layout_presets(&self, scope: &str) -> Vec<LayoutPresetModel> {
        self.database
            .get_layout_presets(scope)
            .into_iter()
            .map(|p| LayoutPresetModel {
                id: p.id,
                name: p.name,
                scope: p.scope,
                data: p.data,
            })
            .collect()
    }

    fn save_layout_preset(&mut self, name: &str, scope: &str, data: &str) {
        if self.layout_preset_writes {
            self.database.save_layout_preset(name, scope, data);
        }
    }

    fn rename_layout_preset(&mut self, id: i32, name: &str) {
        if self.layout_preset_writes {
            self.database.rename_layout_preset(id, name);
        }
    }

    fn delete_layout_preset(&mut self, id: i32) {
        if self.layout_preset_writes {
            self.database.delete_layout_preset(id);
        }
    }
}

// ── The services ─────────────────────────────────────────────

/// What the dialogs reach outside the database.
pub struct CoreServices {
    events: Arc<EventManager>,
    runtime: Option<tokio::runtime::Handle>,
    test: Option<(String, i32, ConnectionTest)>,
    /// The GPI box. `None` without a runtime: the calls go to `pending`.
    pub gpi: Option<GpiHandle>,
    /// `gpiBindingChanged` not yet passed to the rundowns' bindings;
    /// [`crate::services::Services::pump`] drains it into the GPI runtime.
    pub gpi_bindings: Vec<(i32, caspar_db::PlayoutType)>,
    /// `hotkeyChanged()` was emitted and the window has not reloaded yet.
    hotkeys_changed: bool,
    /// Check for Updates... was pressed and the window has not opened the
    /// update dialog yet.
    update_requested: bool,
    /// The services not ported yet.
    pub pending: RecordingServices,
}

impl CoreServices {
    /// Services firing on `events`, running work on `runtime`.
    pub fn new(events: Arc<EventManager>, runtime: Option<tokio::runtime::Handle>) -> Self {
        Self {
            events,
            runtime,
            test: None,
            gpi: None,
            gpi_bindings: Vec::new(),
            hotkeys_changed: false,
            update_requested: false,
            pending: RecordingServices::default(),
        }
    }

    /// Whether a Test Connection is waiting for the server.
    pub fn testing(&self) -> bool {
        self.test.is_some()
    }

    /// Whether a hotkey setting changed since the last call: the window
    /// reloads its hotkeys then, as `MainWindow::hotkeyChanged` does.
    pub fn take_hotkeys_changed(&mut self) -> bool {
        std::mem::take(&mut self.hotkeys_changed)
    }

    /// Whether Check for Updates... was pressed since the last call.
    pub fn take_update_requested(&mut self) -> bool {
        std::mem::take(&mut self.update_requested)
    }
}

impl SettingsServices for CoreServices {
    fn poll(&mut self) -> Vec<ServiceEvent> {
        let mut events = self.pending.poll();
        if let Some((address, port, test)) = self.test.as_mut() {
            if let Some(outcome) = test.poll() {
                events.push(ServiceEvent::ConnectionTested {
                    address: address.clone(),
                    port: *port,
                    connected: matches!(outcome, TestOutcome::Connected(_)),
                });
                self.test = None;
            }
        }
        events
    }

    fn status(&mut self, text: &str, timeout_ms: i32, error: bool) {
        self.events.fire(
            StatusbarEvent::new(text)
                .with_timeout(timeout_ms)
                .error(error),
        );
    }

    fn fire_rebuild_layout(&mut self) {
        self.events.fire(Event::RebuildLayout);
    }

    fn fire_refresh_library(&mut self) {
        self.events.fire(RefreshLibraryEvent::new(0));
    }

    fn fire_auto_refresh_library(&mut self, on: bool, interval_ms: i32) {
        self.events
            .fire(AutoRefreshLibraryEvent::new(on, interval_ms));
    }

    fn fire_osc_output_changed(&mut self) {
        self.events.fire(OscOutputChangedEvent::new());
    }

    fn fire_unit_settings_changed(&mut self) {
        self.events.fire(Event::UnitSettingsChanged);
    }

    fn fire_undo_limit_changed(&mut self, limit: i32) {
        self.events.fire(Event::UndoLimitChanged { limit });
    }

    fn hotkeys_changed(&mut self) {
        self.hotkeys_changed = true;
    }

    fn gpi_binding_changed(&mut self, gpi: i32, action: PlayoutType) {
        if self.gpi.is_some() {
            self.gpi_bindings.push((gpi, playout_to_db(action)));
        } else {
            self.pending.gpi_binding_changed(gpi, action);
        }
    }

    fn appearance_changed(&mut self) {
        self.pending.appearance_changed();
    }

    fn invalidate_rundown_config(&mut self) {
        self.pending.invalidate_rundown_config();
    }

    fn apply_font_size(&mut self, pixels: i32) {
        self.pending.apply_font_size(pixels);
    }

    fn set_meter_clip_db(&mut self, db: f64) {
        self.pending.set_meter_clip_db(db);
    }

    fn setup_gpi_port(&mut self, gpi: i32, rising_edge: bool) {
        match &self.gpi {
            Some(box_) => box_.setup_gpi_port(gpi, rising_edge),
            None => self.pending.setup_gpi_port(gpi, rising_edge),
        }
    }

    fn setup_gpo_port(&mut self, gpo: i32, pulse_length_millis: i32, rising_edge: bool) {
        match &self.gpi {
            Some(box_) => box_.setup_gpo_port(gpo, pulse_length_millis, rising_edge),
            None => self
                .pending
                .setup_gpo_port(gpo, pulse_length_millis, rising_edge),
        }
    }

    fn reinitialize_gpi(&mut self) {
        match &self.gpi {
            Some(box_) => box_.reinitialize(),
            None => self.pending.reinitialize_gpi(),
        }
    }

    fn keep_awake_enabled(&self) -> bool {
        self.pending.keep_awake_enabled()
    }

    fn set_keep_awake(&mut self, on: bool) {
        self.pending.set_keep_awake(on);
    }

    fn live_run_sheet_enabled(&self) -> bool {
        self.pending.live_run_sheet_enabled()
    }

    fn set_live_run_sheet(&mut self, on: bool) {
        self.pending.set_live_run_sheet(on);
    }

    fn server_release_notice_enabled(&self) -> bool {
        self.pending.server_release_notice_enabled()
    }

    fn set_server_release_notice(&mut self, on: bool) {
        self.pending.set_server_release_notice(on);
    }

    fn reference_source(&self) -> String {
        self.pending.reference_source()
    }

    fn set_reference_source(&mut self, text: &str) {
        self.pending.set_reference_source(text);
    }

    fn template_rendering_available(&self) -> bool {
        self.pending.template_rendering_available()
    }

    fn local_ipv4_addresses(&self) -> Vec<String> {
        self.pending.local_ipv4_addresses()
    }

    fn stream_presets(&self) -> Vec<(String, String, String)> {
        self.pending.stream_presets()
    }

    fn sheet_cache_port(&self) -> i32 {
        self.pending.sheet_cache_port()
    }

    fn sheet_cache_directory(&self) -> String {
        self.pending.sheet_cache_directory()
    }

    fn cached_sheet_count(&self) -> (i32, i64) {
        self.pending.cached_sheet_count()
    }

    fn clear_sheet_cache(&mut self) -> Result<i32, String> {
        self.pending.clear_sheet_cache()
    }

    fn restart_web_server(&mut self) {
        self.pending.restart_web_server();
    }

    fn start_web_server(&mut self) {
        self.pending.start_web_server();
    }

    fn application_dir(&self) -> String {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.display().to_string()))
            .unwrap_or_else(|| self.pending.application_dir())
    }

    fn discover_sheet_projects(&mut self) -> Vec<SheetsProject> {
        self.pending.discover_sheet_projects()
    }

    fn read_local_flag(&self, folder: &str) -> (bool, bool) {
        self.pending.read_local_flag(folder)
    }

    fn write_local_flag(&mut self, folder: &str, local: bool) -> Result<(), String> {
        self.pending.write_local_flag(folder, local)
    }

    fn read_api_key(&self, folder: &str) -> String {
        self.pending.read_api_key(folder)
    }

    fn write_api_key(&mut self, folder: &str, key: &str) -> Result<(), String> {
        self.pending.write_api_key(folder, key)
    }

    fn template_push_enabled(&self) -> bool {
        self.pending.template_push_enabled()
    }

    fn template_push_token(&self) -> String {
        self.pending.template_push_token()
    }

    fn templates_root(&self) -> String {
        self.pending.templates_root()
    }

    fn new_token(&mut self) -> String {
        self.pending.new_token()
    }

    fn relay_enabled(&self) -> bool {
        self.pending.relay_enabled()
    }

    fn relay_url(&self) -> String {
        self.pending.relay_url()
    }

    fn relay_token(&self) -> String {
        self.pending.relay_token()
    }

    fn relay_poll_minutes(&self) -> i32 {
        self.pending.relay_poll_minutes()
    }

    fn relay_files_per_poll(&self) -> i32 {
        self.pending.relay_files_per_poll()
    }

    fn relay_pack_filter(&self) -> Vec<String> {
        self.pending.relay_pack_filter()
    }

    fn relay_packs_decided_locally(&self) -> bool {
        self.pending.relay_packs_decided_locally()
    }

    fn relay_check_in_url(&self) -> String {
        self.pending.relay_check_in_url()
    }

    fn relay_check_in_token(&self) -> String {
        self.pending.relay_check_in_token()
    }

    fn relay_heartbeat_minutes(&self) -> i32 {
        self.pending.relay_heartbeat_minutes()
    }

    fn relay_last_summary(&self) -> String {
        self.pending.relay_last_summary()
    }

    fn relay_source_label(&self) -> String {
        self.pending.relay_source_label()
    }

    fn relay_start(&mut self) {
        self.pending.relay_start();
    }

    fn relay_ping(&mut self) {
        self.pending.relay_ping();
    }

    fn relay_check_now(&mut self) -> bool {
        self.pending.relay_check_now()
    }

    fn relay_list_packs(&mut self) {
        self.pending.relay_list_packs();
    }

    fn relay_ping_check_in(&mut self) {
        self.pending.relay_ping_check_in();
    }

    fn repo_is_master(&self) -> bool {
        self.pending.repo_is_master()
    }

    fn repo_push_token(&self) -> String {
        self.pending.repo_push_token()
    }

    fn repo_prepare(&mut self) {
        self.pending.repo_prepare();
    }

    fn repo_push(&mut self, message: &str) {
        self.pending.repo_push(message);
    }

    fn update_sources(&self) -> Vec<String> {
        self.pending.update_sources()
    }

    fn update_source(&self) -> String {
        self.pending.update_source()
    }

    fn update_token(&self) -> String {
        self.pending.update_token()
    }

    /// The window opens the Help menu's update dialog
    /// ([`crate::host::help::Help::open_update`]).
    fn open_update_dialog(&mut self) {
        self.update_requested = true;
    }

    /// `DeviceDialog::testConnection`: a new device each press, replacing
    /// (and so disconnecting) the one before, as the original's shared
    /// pointer does.
    fn test_connection(&mut self, address: &str, port: Option<i32>) {
        let port_text = port.map(|p| p.to_string()).unwrap_or_default();
        let _guard = self.runtime.as_ref().map(|r| r.enter());
        if tokio::runtime::Handle::try_current().is_err() {
            return;
        }
        let test = ConnectionTest::start(address, &port_text);
        let port = port.unwrap_or(caspar_core::connection_test::DEFAULT_PORT);
        self.test = Some((address.to_string(), port, test));
    }

    fn choose_directory(&mut self, title: &str, start: &str) -> Option<String> {
        let mut dialog = rfd::FileDialog::new().set_title(title);
        if !start.is_empty() {
            dialog = dialog.set_directory(start);
        }
        dialog.pick_folder().map(|p| p.display().to_string())
    }

    fn choose_file(&mut self, title: &str, start: &str, filter: &str) -> Option<String> {
        let mut dialog = rfd::FileDialog::new().set_title(title);
        if !start.is_empty() {
            dialog = dialog.set_directory(start);
        }
        for (name, extensions) in qt_filters(filter) {
            dialog = dialog.add_filter(name, &extensions);
        }
        dialog.pick_file().map(|p| p.display().to_string())
    }

    /// Drop a Test Connection still waiting, and its device's retries: the
    /// original's test device belongs to the Device dialog and dies with it.
    fn cancel_test(&mut self) {
        self.test = None;
    }

    fn server_releases_api(&self) -> String {
        self.pending.server_releases_api()
    }

    fn server_nightlies_root(&self) -> String {
        self.pending.server_nightlies_root()
    }
}

/// A Qt file dialog filter (`"Executables (*.exe);;All Files (*)"`) as
/// (name, extensions) pairs; `*` is every file.
pub fn qt_filters(filter: &str) -> Vec<(String, Vec<String>)> {
    filter
        .split(";;")
        .filter(|part| !part.trim().is_empty())
        .map(|part| {
            let part = part.trim();
            match (part.rfind('('), part.ends_with(')')) {
                (Some(open), true) => {
                    let name = part[..open].trim().to_string();
                    let extensions = part[open + 1..part.len() - 1]
                        .split_whitespace()
                        .map(|glob| glob.strip_prefix("*.").unwrap_or(glob).to_string())
                        .collect();
                    (name, extensions)
                }
                _ => (part.to_string(), vec!["*".to_string()]),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn backend() -> DbBackend {
        let db = caspar_core::client::open_database(&caspar_core::client::DatabaseSource::Memory)
            .unwrap();
        DbBackend::new(Arc::new(db))
    }

    fn server(name: &str, address: &str) -> DeviceModel {
        DeviceModel {
            name: name.into(),
            address: address.into(),
            port: 5250,
            shadow: "No".into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_hotkey_change_is_handed_to_the_window_once() {
        let mut services = CoreServices::new(Arc::new(EventManager::default()), None);
        assert!(!services.take_hotkeys_changed());
        services.hotkeys_changed();
        services.hotkeys_changed();
        assert!(services.take_hotkeys_changed());
        assert!(!services.take_hotkeys_changed());
    }

    #[test]
    fn devices_round_trip_through_the_real_database() {
        let mut b = backend();
        assert!(b.devices().is_empty());
        assert_eq!(b.insert_device(&server("A", "10.0.0.1")), "");
        let a = b.device_by_name("A").expect("inserted");
        assert_eq!(a.address, "10.0.0.1");
        assert_eq!(
            b.device_by_address("10.0.0.1").map(|d| d.name),
            Some("A".into())
        );
        assert_eq!(b.device_by_id(a.id).map(|d| d.name), Some("A".into()));
        assert!(b.device_by_name("nope").is_none());

        let mut edited = a.clone();
        edited.description = "Main".into();
        b.update_device(&edited);
        assert_eq!(b.device_by_name("A").unwrap().description, "Main");

        b.delete_device(a.id);
        assert!(b.devices().is_empty());
    }

    #[test]
    fn config_and_ports_reach_the_database() {
        let mut b = backend();
        b.set_config("RefreshLibraryInterval", "30");
        assert_eq!(b.config("RefreshLibraryInterval"), "30");
        assert_eq!(b.all_config()["RefreshLibraryInterval"], "30");
        // The dialog reads the first eight of each.
        assert!(b.gpi_ports().len() >= 8);
        assert!(b.gpo_ports().len() >= 8);
        let mut first = b.gpi_ports()[0];
        first.action = PlayoutType::ClearChannel;
        b.update_gpi_port(first);
        assert_eq!(b.gpi_ports()[0].action, PlayoutType::ClearChannel);
        assert!(b.schema_sql().contains("CREATE TABLE"));
    }

    #[test]
    fn qt_filters_become_name_and_extensions() {
        assert_eq!(
            qt_filters("Executables (*.exe);;All Files (*)"),
            vec![
                ("Executables".to_string(), vec!["exe".to_string()]),
                ("All Files".to_string(), vec!["*".to_string()]),
            ]
        );
        assert_eq!(
            qt_filters("CasparCG (*.xml)"),
            vec![("CasparCG".to_string(), vec!["xml".to_string()])]
        );
        assert!(qt_filters("").is_empty());
    }

    #[test]
    fn layout_presets_are_not_written_in_a_stand_in_format() {
        let mut b = backend();
        b.save_layout_preset("Mine", "panel", "LayoutPanel1=Library");
        assert!(b.layout_presets("panel").iter().all(|p| p.name != "Mine"));
    }

    #[test]
    fn services_fire_on_the_event_bus() {
        let events = Arc::new(EventManager::new());
        let mut seen = events.subscribe();
        let mut services = CoreServices::new(events.clone(), None);
        services.fire_refresh_library();
        services.status("Hello", 2000, true);
        services.fire_osc_output_changed();
        let got = seen.drain();
        assert!(matches!(&got[0], Event::RefreshLibrary(e) if e.delay == 0));
        assert!(
            matches!(&got[1], Event::Statusbar(s) if s.message == "Hello" && s.timeout == 2000 && s.is_error)
        );
        assert!(matches!(&got[2], Event::OscOutputChanged(_)));
        // Without a runtime, a test does nothing rather than panic.
        services.test_connection("127.0.0.1", None);
        assert!(!services.testing());
    }
}
