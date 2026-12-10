//! Settings in the shell: `caspar-panel-settings`' dialog on the real
//! database and the running core.
//!
//! [`DbBackend`] is the dialog's `SettingsBackend` over `caspar_db::Database`
//! (the original's `DatabaseManager`). [`CoreServices`] is its
//! `SettingsServices`: what reaches the event bus and the servers is real
//! (status bar messages, library refreshes, OSC output and layout events,
//! Test Connection on a live `AmcpDevice`); the services whose crates have
//! not merged yet are answered by the settings crate's recording stand-in
//! until they land. Template push and repository publishing go to
//! [`crate::settings_services::templates`], the update rows to
//! [`crate::settings_services::updates`], the relay calls to
//! [`crate::settings_services::relay`] (the client's running relay client),
//! and the sheet cache, sheet projects, live run sheet and web server to
//! [`crate::settings_services::sheets`] when the client runs one.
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

use crate::settings_services::appearance::AppearanceService;
use crate::settings_services::relay::RelayService;
use crate::settings_services::sheets::SheetsServices;
use crate::settings_services::templates::TemplateServices;
use crate::settings_services::updates::UpdateServices;

/// The original's lookups return an empty model when nothing matches.
fn found<T>(model: T, name: &str) -> Option<T> {
    (!name.is_empty()).then_some(model)
}

// ── The database ─────────────────────────────────────────────

/// `DatabaseManager` for the settings dialogs.
pub struct DbBackend {
    /// The database.
    pub database: Arc<caspar_db::Database>,
}

impl DbBackend {
    /// A backend over `database`, with layout preset writes refused.
    pub fn new(database: Arc<caspar_db::Database>) -> Self {
        Self { database }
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
        self.database.get_devices().into_iter().collect()
    }

    fn device_by_id(&self, id: i32) -> Option<DeviceModel> {
        let model = self.database.get_device_by_id(id);
        let name = model.name.clone();
        found(model, &name)
    }

    fn device_by_name(&self, name: &str) -> Option<DeviceModel> {
        let model = self.database.get_device_by_name(name);
        let name = model.name.clone();
        found(model, &name)
    }

    fn device_by_address(&self, address: &str) -> Option<DeviceModel> {
        let model = self.database.get_device_by_address(address);
        let name = model.name.clone();
        found(model, &name)
    }

    fn insert_device(&mut self, device: &DeviceModel) -> String {
        self.database
            .insert_device(device)
            .err()
            .unwrap_or_default()
    }

    fn update_device(&mut self, device: &DeviceModel) {
        self.database.update_device(device);
    }

    fn delete_device(&mut self, id: i32) {
        self.database.delete_device(id);
    }

    fn delete_thumbnails(&mut self) {
        self.database.delete_thumbnails();
    }

    fn osc_outputs(&self) -> Vec<OscOutputModel> {
        self.database.get_osc_outputs().into_iter().collect()
    }

    fn osc_output_by_name(&self, name: &str) -> Option<OscOutputModel> {
        let model = self.database.get_osc_output_by_name(name);
        let name = model.name.clone();
        found(model, &name)
    }

    fn osc_output_by_address(&self, address: &str) -> Option<OscOutputModel> {
        let model = self.database.get_osc_output_by_address(address);
        let name = model.name.clone();
        found(model, &name)
    }

    fn insert_osc_output(&mut self, output: &OscOutputModel) {
        self.database.insert_osc_output(output);
    }

    fn update_osc_output(&mut self, output: &OscOutputModel) {
        self.database.update_osc_output(output);
    }

    fn delete_osc_output(&mut self, id: i32) {
        self.database.delete_osc_output(id);
    }

    fn gpi_ports(&self) -> Vec<GpiPortModel> {
        self.database.get_gpi_ports()
    }

    fn gpo_ports(&self) -> Vec<GpoPortModel> {
        self.database.get_gpo_ports()
    }

    fn update_gpi_port(&mut self, port: GpiPortModel) {
        self.database.update_gpi_port(&port);
    }

    fn update_gpo_port(&mut self, port: GpoPortModel) {
        self.database.update_gpo_port(&port);
    }

    fn layout_presets(&self, scope: &str) -> Vec<LayoutPresetModel> {
        self.database.get_layout_presets(scope)
    }

    fn save_layout_preset(&mut self, name: &str, scope: &str, data: &str) {
        self.database.save_layout_preset(name, scope, data);
    }

    fn rename_layout_preset(&mut self, id: i32, name: &str) {
        self.database.rename_layout_preset(id, name);
    }

    fn delete_layout_preset(&mut self, id: i32) {
        self.database.delete_layout_preset(id);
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
    /// The relay client (`RelayClient::getInstance()`). Without a database
    /// it reads settings held in memory.
    pub relay: RelayService,
    /// The sheet cache, projects, live run sheet and web server
    /// (`caspar-sheets`), shared with the Sheets panel. `None` without a
    /// client (tests): those calls go to [`Self::pending`] then.
    pub sheets: Option<SheetsServices>,
    /// Appearance, font size, meter clip level and the rundown's cached
    /// settings ([`crate::settings_services::appearance`]).
    pub appearance: AppearanceService,
    /// Update source, token and the server release rows
    /// ([`crate::settings_services::updates`]).
    pub updates: UpdateServices,
    /// Settings > Templates (template push and repository publishing), on
    /// caspar-ops and caspar-updater. `None` without a database: the calls
    /// go to `pending`.
    pub templates: Option<TemplateServices>,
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
            relay: RelayService::detached(),
            sheets: None,
            appearance: AppearanceService::default(),
            updates: UpdateServices::default(),
            templates: None,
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
        events.extend(self.relay.poll());
        if let Some(templates) = &self.templates {
            events.extend(templates.poll());
        }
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

    fn key_sequence_text(
        &self,
        modifiers: eframe::egui::Modifiers,
        key: eframe::egui::Key,
    ) -> String {
        crate::shortcuts::egui_input::portable_text(key, modifiers)
    }

    fn gpi_binding_changed(&mut self, gpi: i32, action: PlayoutType) {
        if self.gpi.is_some() {
            self.gpi_bindings.push((gpi, (action)));
        } else {
            self.pending.gpi_binding_changed(gpi, action);
        }
    }

    fn appearance_changed(&mut self) {
        self.appearance.appearance_changed();
    }

    fn invalidate_rundown_config(&mut self) {
        self.appearance.invalidate_rundown_config();
    }

    fn apply_font_size(&mut self, pixels: i32) {
        self.appearance.apply_font_size(pixels);
    }

    fn set_meter_clip_db(&mut self, db: f64) {
        self.appearance.set_meter_clip_db(db);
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
        match &self.sheets {
            Some(sheets) => sheets.live_run_sheet_enabled(),
            None => self.pending.live_run_sheet_enabled(),
        }
    }

    fn set_live_run_sheet(&mut self, on: bool) {
        match &self.sheets {
            Some(sheets) => sheets.set_live_run_sheet(on),
            None => self.pending.set_live_run_sheet(on),
        }
    }

    fn server_release_notice_enabled(&self) -> bool {
        self.updates.server_release_notice_enabled()
    }

    fn set_server_release_notice(&mut self, on: bool) {
        self.updates.set_server_release_notice(on);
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
        match &self.sheets {
            Some(sheets) => sheets.sheet_cache_port(),
            None => self.pending.sheet_cache_port(),
        }
    }

    fn sheet_cache_directory(&self) -> String {
        match &self.sheets {
            Some(sheets) => sheets.sheet_cache_directory(),
            None => self.pending.sheet_cache_directory(),
        }
    }

    fn cached_sheet_count(&self) -> (i32, i64) {
        match &self.sheets {
            Some(sheets) => sheets.cached_sheet_count(),
            None => self.pending.cached_sheet_count(),
        }
    }

    fn clear_sheet_cache(&mut self) -> Result<i32, String> {
        match &self.sheets {
            Some(sheets) => sheets.clear_sheet_cache(),
            None => self.pending.clear_sheet_cache(),
        }
    }

    fn restart_web_server(&mut self) {
        match &self.sheets {
            Some(sheets) => sheets.restart_web_server(),
            None => self.pending.restart_web_server(),
        }
    }

    fn start_web_server(&mut self) {
        match &self.sheets {
            Some(sheets) => sheets.start_web_server(),
            None => self.pending.start_web_server(),
        }
    }

    fn application_dir(&self) -> String {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.display().to_string()))
            .unwrap_or_else(|| self.pending.application_dir())
    }

    fn discover_sheet_projects(&mut self) -> Vec<SheetsProject> {
        match &self.sheets {
            Some(sheets) => sheets.discover_projects(),
            None => self.pending.discover_sheet_projects(),
        }
    }

    fn read_local_flag(&self, folder: &str) -> (bool, bool) {
        self.pending.read_local_flag(folder)
    }

    fn write_local_flag(&mut self, folder: &str, local: bool) -> Result<(), String> {
        self.pending.write_local_flag(folder, local)
    }

    fn read_api_key(&self, folder: &str) -> String {
        match &self.sheets {
            Some(sheets) => sheets.read_api_key(folder),
            None => self.pending.read_api_key(folder),
        }
    }

    fn write_api_key(&mut self, folder: &str, key: &str) -> Result<(), String> {
        match &self.sheets {
            Some(sheets) => sheets.write_api_key(folder, key),
            None => self.pending.write_api_key(folder, key),
        }
    }

    fn template_push_enabled(&self) -> bool {
        match &self.templates {
            Some(templates) => templates.template_push_enabled(),
            None => self.pending.template_push_enabled(),
        }
    }

    fn template_push_token(&self) -> String {
        match &self.templates {
            Some(templates) => templates.template_push_token(),
            None => self.pending.template_push_token(),
        }
    }

    fn templates_root(&self) -> String {
        match &self.templates {
            Some(templates) => templates.templates_root(),
            None => self.pending.templates_root(),
        }
    }

    fn new_token(&mut self) -> String {
        // Never the recording stand-in's fixed token: whoever knows a token
        // can write into the template folder over the network.
        caspar_ops::template_installer::new_token()
    }

    fn relay_enabled(&self) -> bool {
        self.relay.enabled()
    }

    fn relay_url(&self) -> String {
        self.relay.url()
    }

    fn relay_token(&self) -> String {
        self.relay.token()
    }

    fn relay_poll_minutes(&self) -> i32 {
        self.relay.poll_minutes()
    }

    fn relay_files_per_poll(&self) -> i32 {
        self.relay.files_per_poll()
    }

    fn relay_pack_filter(&self) -> Vec<String> {
        self.relay.pack_filter()
    }

    fn relay_packs_decided_locally(&self) -> bool {
        self.relay.packs_decided_locally()
    }

    fn relay_check_in_url(&self) -> String {
        self.relay.check_in_url()
    }

    fn relay_check_in_token(&self) -> String {
        self.relay.check_in_token()
    }

    fn relay_heartbeat_minutes(&self) -> i32 {
        self.relay.heartbeat_minutes()
    }

    fn relay_last_summary(&self) -> String {
        self.relay.last_summary()
    }

    fn relay_source_label(&self) -> String {
        self.relay.source_label()
    }

    fn relay_start(&mut self) {
        self.relay.start();
    }

    fn relay_ping(&mut self) {
        self.relay.ping();
    }

    fn relay_check_now(&mut self) -> bool {
        self.relay.check_now()
    }

    fn relay_list_packs(&mut self) {
        self.relay.list_packs();
    }

    fn relay_ping_check_in(&mut self) {
        self.relay.ping_check_in();
    }

    fn repo_is_master(&self) -> bool {
        match &self.templates {
            Some(templates) => templates.repo_is_master(),
            None => self.pending.repo_is_master(),
        }
    }

    fn repo_push_token(&self) -> String {
        match &self.templates {
            Some(templates) => templates.repo_push_token(),
            None => self.pending.repo_push_token(),
        }
    }

    fn repo_prepare(&mut self) {
        match self.templates.as_mut() {
            Some(templates) => templates.repo_prepare(),
            None => self.pending.repo_prepare(),
        }
    }

    fn repo_push(&mut self, message: &str) {
        match self.templates.as_mut() {
            Some(templates) => templates.repo_push(message),
            None => self.pending.repo_push(message),
        }
    }

    fn update_sources(&self) -> Vec<String> {
        self.updates.update_sources()
    }

    fn update_source(&self) -> String {
        self.updates.update_source()
    }

    fn update_token(&self) -> String {
        self.updates.update_token()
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
        self.updates.server_releases_api()
    }

    fn server_nightlies_root(&self) -> String {
        self.updates.server_nightlies_root()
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
    fn layout_presets_are_saved_in_layout_presets_json() {
        use caspar_panel_settings::deps::LayoutRules;
        use caspar_panel_settings::rules::CommonLayoutRules;
        let mut values = BTreeMap::new();
        values.insert("LayoutPanel1".to_string(), "Library".to_string());
        let data = CommonLayoutRules.serialise(&values);
        assert_eq!(data, r#"{"LayoutPanel1":"Library"}"#);

        let mut b = backend();
        b.save_layout_preset("Mine", "panel", &data);
        let saved = b.layout_presets("panel");
        let mine = saved.iter().find(|p| p.name == "Mine").expect("saved");
        assert_eq!(mine.data, data);
        assert_eq!(CommonLayoutRules.deserialise(&mine.data, "panel"), values);

        b.rename_layout_preset(mine.id, "Show");
        let renamed = b.layout_presets("panel");
        assert!(renamed.iter().any(|p| p.name == "Show"));
        let id = renamed.iter().find(|p| p.name == "Show").unwrap().id;
        b.delete_layout_preset(id);
        assert!(b.layout_presets("panel").iter().all(|p| p.name != "Show"));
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
