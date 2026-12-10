//! In-memory stand-ins for the database, the services, the layout rules and the
//! panel registry: for the tests and the example window. Not used by the
//! client itself.

use std::collections::BTreeMap;

use crate::deps::*;

/// A database in memory. `calls` records what was written, in order.
#[derive(Clone, Debug, Default)]
pub struct MemoryBackend {
    /// Configuration rows.
    pub config: BTreeMap<String, String>,
    /// The schema text.
    pub schema: String,
    /// Devices.
    pub devices: Vec<DeviceModel>,
    /// OSC outputs.
    pub osc_outputs: Vec<OscOutputModel>,
    /// GPI ports.
    pub gpi: Vec<GpiPortModel>,
    /// GPO ports.
    pub gpo: Vec<GpoPortModel>,
    /// Layout presets.
    pub presets: Vec<LayoutPresetModel>,
    /// Every configuration write, in order.
    pub writes: Vec<(String, String)>,
    /// Whether thumbnails were deleted.
    pub thumbnails_deleted: bool,
    next_id: i32,
}

impl MemoryBackend {
    /// An empty backend with the schema defaults.
    pub fn new() -> Self {
        let gpi = (0..8)
            .map(|port| GpiPortModel {
                port,
                rising_edge: true,
                action: PlayoutType::Play,
            })
            .collect();
        let gpo = (0..8)
            .map(|port| GpoPortModel {
                port,
                rising_edge: true,
                pulse_length_millis: 50,
            })
            .collect();
        MemoryBackend {
            gpi,
            gpo,
            next_id: 1,
            ..Default::default()
        }
    }

    /// Sets a configuration row.
    pub fn with(mut self, key: &str, value: &str) -> Self {
        self.config.insert(key.to_string(), value.to_string());
        self
    }

    fn id(&mut self) -> i32 {
        self.next_id += 1;
        self.next_id
    }
}

impl SettingsBackend for MemoryBackend {
    fn config(&self, key: &str) -> String {
        self.config.get(key).cloned().unwrap_or_default()
    }
    fn set_config(&mut self, key: &str, value: &str) {
        self.writes.push((key.to_string(), value.to_string()));
        self.config.insert(key.to_string(), value.to_string());
    }
    fn all_config(&self) -> BTreeMap<String, String> {
        self.config.clone()
    }
    fn schema_sql(&self) -> String {
        self.schema.clone()
    }
    fn devices(&self) -> Vec<DeviceModel> {
        self.devices.clone()
    }
    fn device_by_id(&self, id: i32) -> Option<DeviceModel> {
        self.devices.iter().find(|d| d.id == id).cloned()
    }
    fn device_by_name(&self, name: &str) -> Option<DeviceModel> {
        self.devices.iter().find(|d| d.name == name).cloned()
    }
    fn device_by_address(&self, address: &str) -> Option<DeviceModel> {
        self.devices.iter().find(|d| d.address == address).cloned()
    }
    fn insert_device(&mut self, device: &DeviceModel) -> String {
        let mut device = device.clone();
        device.id = self.id();
        self.devices.push(device);
        String::new()
    }
    fn update_device(&mut self, device: &DeviceModel) {
        if let Some(d) = self.devices.iter_mut().find(|d| d.id == device.id) {
            *d = device.clone();
        }
    }
    fn delete_device(&mut self, id: i32) {
        self.devices.retain(|d| d.id != id);
    }
    fn delete_thumbnails(&mut self) {
        self.thumbnails_deleted = true;
    }
    fn osc_outputs(&self) -> Vec<OscOutputModel> {
        self.osc_outputs.clone()
    }
    fn osc_output_by_name(&self, name: &str) -> Option<OscOutputModel> {
        self.osc_outputs.iter().find(|d| d.name == name).cloned()
    }
    fn osc_output_by_address(&self, address: &str) -> Option<OscOutputModel> {
        self.osc_outputs
            .iter()
            .find(|d| d.address == address)
            .cloned()
    }
    fn insert_osc_output(&mut self, output: &OscOutputModel) {
        let mut output = output.clone();
        output.id = self.id();
        self.osc_outputs.push(output);
    }
    fn update_osc_output(&mut self, output: &OscOutputModel) {
        if let Some(d) = self.osc_outputs.iter_mut().find(|d| d.id == output.id) {
            *d = output.clone();
        }
    }
    fn delete_osc_output(&mut self, id: i32) {
        self.osc_outputs.retain(|d| d.id != id);
    }
    fn gpi_ports(&self) -> Vec<GpiPortModel> {
        self.gpi.clone()
    }
    fn gpo_ports(&self) -> Vec<GpoPortModel> {
        self.gpo.clone()
    }
    fn update_gpi_port(&mut self, port: GpiPortModel) {
        self.gpi[port.port as usize] = port;
    }
    fn update_gpo_port(&mut self, port: GpoPortModel) {
        self.gpo[port.port as usize] = port;
    }
    fn layout_presets(&self, scope: &str) -> Vec<LayoutPresetModel> {
        let mut presets: Vec<_> = self
            .presets
            .iter()
            .filter(|p| p.scope == scope)
            .cloned()
            .collect();
        presets.sort_by_key(|p| p.name.to_lowercase());
        presets
    }
    fn save_layout_preset(&mut self, name: &str, scope: &str, data: &str) {
        if let Some(p) = self
            .presets
            .iter_mut()
            .find(|p| p.scope == scope && p.name.eq_ignore_ascii_case(name))
        {
            p.name = name.to_string();
            p.data = data.to_string();
            return;
        }
        let id = self.id();
        self.presets.push(LayoutPresetModel {
            id,
            name: name.into(),
            scope: scope.into(),
            data: data.into(),
        });
    }
    fn rename_layout_preset(&mut self, id: i32, name: &str) {
        if let Some(p) = self.presets.iter_mut().find(|p| p.id == id) {
            p.name = name.to_string();
        }
    }
    fn delete_layout_preset(&mut self, id: i32) {
        self.presets.retain(|p| p.id != id);
    }
}

/// Services that do nothing but say what they were asked.
#[derive(Clone, Debug, Default)]
pub struct RecordingServices {
    /// What the file and folder pickers answer.
    pub chosen_path: Option<String>,
    /// Calls made, by name.
    pub calls: Vec<String>,
    /// Events the next poll returns.
    pub events: Vec<ServiceEvent>,
    /// Keep awake state.
    pub keep_awake: bool,
    /// Live run sheet state.
    pub live_run_sheet: bool,
    /// Release notice state.
    pub release_notice: bool,
    /// Reference image source.
    pub reference: String,
    /// Sheet cache file count and bytes.
    pub sheet_files: (i32, i64),
    /// Sheets projects found.
    pub projects: Vec<SheetsProject>,
    /// Local flags written, by folder.
    pub local_flags: BTreeMap<String, bool>,
    /// API keys, by folder.
    pub api_keys: BTreeMap<String, String>,
    /// Relay pack filter.
    pub pack_filter: Vec<String>,
}

impl RecordingServices {
    fn note(&mut self, call: impl Into<String>) {
        self.calls.push(call.into());
    }
}

impl SettingsServices for RecordingServices {
    fn poll(&mut self) -> Vec<ServiceEvent> {
        std::mem::take(&mut self.events)
    }
    fn status(&mut self, text: &str, _timeout_ms: i32, error: bool) {
        self.note(format!(
            "status {}{text}",
            if error { "error " } else { "" }
        ));
    }
    fn fire_rebuild_layout(&mut self) {
        self.note("rebuild layout");
    }
    fn fire_refresh_library(&mut self) {
        self.note("refresh library");
    }
    fn fire_auto_refresh_library(&mut self, on: bool, interval_ms: i32) {
        self.note(format!("auto refresh library {on} {interval_ms}"));
    }
    fn fire_osc_output_changed(&mut self) {
        self.note("osc output changed");
    }
    fn fire_unit_settings_changed(&mut self) {
        self.note("unit settings changed");
    }
    fn fire_undo_limit_changed(&mut self, limit: i32) {
        self.note(format!("undo limit {limit}"));
    }
    fn hotkeys_changed(&mut self) {
        self.note("hotkeys changed");
    }
    fn gpi_binding_changed(&mut self, gpi: i32, action: PlayoutType) {
        self.note(format!("gpi binding {gpi} {}", action.text()));
    }
    fn appearance_changed(&mut self) {
        self.note("appearance changed");
    }
    fn invalidate_rundown_config(&mut self) {
        self.note("invalidate rundown config");
    }
    fn apply_font_size(&mut self, pixels: i32) {
        self.note(format!("font size {pixels}"));
    }
    fn set_meter_clip_db(&mut self, db: f64) {
        self.note(format!("clip {db}"));
    }
    fn setup_gpi_port(&mut self, gpi: i32, rising_edge: bool) {
        self.note(format!("setup gpi {gpi} {rising_edge}"));
    }
    fn setup_gpo_port(&mut self, gpo: i32, pulse_length_millis: i32, rising_edge: bool) {
        self.note(format!(
            "setup gpo {gpo} {pulse_length_millis} {rising_edge}"
        ));
    }
    fn reinitialize_gpi(&mut self) {
        self.note("reinitialize gpi");
    }
    fn keep_awake_enabled(&self) -> bool {
        self.keep_awake
    }
    fn set_keep_awake(&mut self, on: bool) {
        self.keep_awake = on;
        self.note(format!("keep awake {on}"));
    }
    fn live_run_sheet_enabled(&self) -> bool {
        self.live_run_sheet
    }
    fn set_live_run_sheet(&mut self, on: bool) {
        self.live_run_sheet = on;
        self.note(format!("live run sheet {on}"));
    }
    fn server_release_notice_enabled(&self) -> bool {
        self.release_notice
    }
    fn set_server_release_notice(&mut self, on: bool) {
        self.release_notice = on;
    }
    fn reference_source(&self) -> String {
        if self.reference.is_empty() {
            "auto".into()
        } else {
            self.reference.clone()
        }
    }
    fn set_reference_source(&mut self, text: &str) {
        self.reference = text.to_string();
    }
    fn template_rendering_available(&self) -> bool {
        true
    }
    fn local_ipv4_addresses(&self) -> Vec<String> {
        vec!["192.168.1.20".into()]
    }
    fn stream_presets(&self) -> Vec<(String, String, String)> {
        vec![(
            "Built in".into(),
            String::new(),
            "What this client has always sent.".into(),
        )]
    }
    fn sheet_cache_port(&self) -> i32 {
        3000
    }
    fn sheet_cache_directory(&self) -> String {
        "/tmp/sheets_data".into()
    }
    fn cached_sheet_count(&self) -> (i32, i64) {
        self.sheet_files
    }
    fn clear_sheet_cache(&mut self) -> Result<i32, String> {
        let (count, _) = self.sheet_files;
        self.sheet_files = (0, 0);
        Ok(count)
    }
    fn restart_web_server(&mut self) {
        self.note("restart web server");
    }
    fn start_web_server(&mut self) {
        self.note("start web server");
    }
    fn application_dir(&self) -> String {
        "/opt/casparcg-client".into()
    }
    fn discover_sheet_projects(&mut self) -> Vec<SheetsProject> {
        self.projects.clone()
    }
    fn read_local_flag(&self, folder: &str) -> (bool, bool) {
        match self.local_flags.get(folder) {
            Some(v) => (*v, true),
            None => (false, false),
        }
    }
    fn write_local_flag(&mut self, folder: &str, local: bool) -> Result<(), String> {
        self.local_flags.insert(folder.to_string(), local);
        Ok(())
    }
    fn read_api_key(&self, folder: &str) -> String {
        self.api_keys.get(folder).cloned().unwrap_or_default()
    }
    fn write_api_key(&mut self, folder: &str, key: &str) -> Result<(), String> {
        self.api_keys.insert(folder.to_string(), key.to_string());
        Ok(())
    }
    fn template_push_enabled(&self) -> bool {
        false
    }
    fn template_push_token(&self) -> String {
        String::new()
    }
    fn templates_root(&self) -> String {
        "/srv/casparcg/template".into()
    }
    fn new_token(&mut self) -> String {
        "1b4e28ba-2fa1-11d2-883f-0016d3cca427".into()
    }
    fn relay_enabled(&self) -> bool {
        false
    }
    fn relay_url(&self) -> String {
        String::new()
    }
    fn relay_token(&self) -> String {
        String::new()
    }
    fn relay_poll_minutes(&self) -> i32 {
        15
    }
    fn relay_files_per_poll(&self) -> i32 {
        200
    }
    fn relay_pack_filter(&self) -> Vec<String> {
        self.pack_filter.clone()
    }
    fn relay_packs_decided_locally(&self) -> bool {
        false
    }
    fn relay_check_in_url(&self) -> String {
        String::new()
    }
    fn relay_check_in_token(&self) -> String {
        String::new()
    }
    fn relay_heartbeat_minutes(&self) -> i32 {
        60
    }
    fn relay_last_summary(&self) -> String {
        "Not checked yet.".into()
    }
    fn relay_source_label(&self) -> String {
        "github:owner/templates".into()
    }
    fn relay_start(&mut self) {
        self.note("relay start");
    }
    fn relay_ping(&mut self) {
        self.note("relay ping");
    }
    fn relay_check_now(&mut self) -> bool {
        self.note("relay check now");
        false
    }
    fn relay_list_packs(&mut self) {
        self.note("relay list packs");
    }
    fn relay_ping_check_in(&mut self) {
        self.note("relay ping check-in");
    }
    fn repo_is_master(&self) -> bool {
        false
    }
    fn repo_push_token(&self) -> String {
        String::new()
    }
    fn repo_prepare(&mut self) {
        self.note("repo prepare");
    }
    fn repo_push(&mut self, message: &str) {
        self.note(format!("repo push {message}"));
    }
    fn update_sources(&self) -> Vec<String> {
        vec!["inkvolcano/casparcg-builds".into()]
    }
    fn update_source(&self) -> String {
        "inkvolcano/casparcg-builds".into()
    }
    fn update_token(&self) -> String {
        String::new()
    }
    fn open_update_dialog(&mut self) {
        self.note("update dialog");
    }
    fn choose_directory(&mut self, title: &str, start: &str) -> Option<String> {
        self.note(format!("choose directory {title} {start}"));
        self.chosen_path.clone()
    }
    fn choose_file(&mut self, title: &str, start: &str, filter: &str) -> Option<String> {
        self.note(format!("choose file {title} {start} {filter}"));
        self.chosen_path.clone()
    }
    fn cancel_test(&mut self) {
        self.note("cancel test");
    }
    fn test_connection(&mut self, address: &str, port: Option<i32>) {
        self.note(format!("test connection {address} {port:?}"));
    }
    fn server_releases_api(&self) -> String {
        "https://api.github.com/repos/CasparCG/server/releases".into()
    }
    fn server_nightlies_root(&self) -> String {
        "https://builds.casparcg.com/".into()
    }
}

/// `LayoutPreset.h` reduced to what the tests need: the two scopes own their
/// column order, their four panels and (panel scope) the sizing keys.
#[derive(Clone, Debug, Default)]
pub struct SimpleLayoutRules;

impl LayoutRules for SimpleLayoutRules {
    fn keys_for(&self, scope: &str) -> Vec<String> {
        let prefix = if scope == SCOPE_SIMPLE { "Simple" } else { "" };
        let mut keys = vec![format!("{prefix}LayoutColumnOrder")];
        for n in 1..=4 {
            keys.push(format!("{prefix}LayoutPanel{n}"));
        }
        if scope == SCOPE_PANEL {
            keys.push("ShowEmptyPanels".into());
            for panel in ["Library", "Inspector", "Preview"] {
                keys.push(format!("PanelSizeMode_{panel}"));
            }
        }
        keys
    }
    fn serialise(&self, values: &BTreeMap<String, String>) -> String {
        values
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("\n")
    }
    fn deserialise(&self, json: &str, scope: &str) -> BTreeMap<String, String> {
        let keys = self.keys_for(scope);
        json.lines()
            .filter_map(|line| line.split_once('='))
            .filter(|(k, _)| keys.iter().any(|key| key == k))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }
    fn sanitise_name(&self, name: &str) -> String {
        crate::qt::simplified(name).chars().take(60).collect()
    }
    fn same_name(&self, left: &str, right: &str) -> bool {
        left.trim().eq_ignore_ascii_case(right.trim())
    }
}

/// A panel registry with the panels the default layout uses, and iNews as the
/// one legacy panel.
#[derive(Clone, Debug, Default)]
pub struct FixedPanels;

const PANELS: &[(&str, &str, &str, bool)] = &[
    ("AudioLevels", "Audio Levels", "resizable", false),
    ("Preview", "Preview", "resizable", false),
    ("Library", "Library", "expanding", false),
    ("Duration", "iNews", "fixed", true),
    ("StatusBar", "Status Bar", "fixed", false),
    ("Clock", "Clock", "fixed", false),
    ("ServerStatus", "Server Status", "fixed", false),
    ("Activity", "Activity", "expanding", false),
    ("TriggerBanks", "Trigger Banks", "fixed", false),
    ("NDI", "NDI", "resizable", false),
    ("Performance", "Performance", "fixed", false),
    ("HttpLog", "Http Log", "resizable", false),
    ("Inspector", "Inspector", "expanding", false),
];

impl PanelCatalog for FixedPanels {
    fn all(&self) -> Vec<PanelEntry> {
        PANELS
            .iter()
            .map(|(id, name, mode, legacy)| PanelEntry {
                id: id.to_string(),
                display_name: name.to_string(),
                default_size_mode: mode.to_string(),
                legacy: *legacy,
            })
            .collect()
    }
    fn offered_ids(&self, include_legacy: bool) -> Vec<String> {
        PANELS
            .iter()
            .filter(|p| include_legacy || !p.3)
            .map(|p| p.0.to_string())
            .collect()
    }
    fn display_name(&self, id: &str) -> String {
        PANELS
            .iter()
            .find(|p| p.0 == id)
            .map(|p| p.1.to_string())
            .unwrap_or_else(|| id.to_string())
    }
    fn default_size_mode(&self, id: &str) -> String {
        PANELS
            .iter()
            .find(|p| p.0 == id)
            .map(|p| p.2.to_string())
            .unwrap_or_else(|| "fixed".into())
    }
    fn column_keys(&self, simple_mode: bool) -> Vec<String> {
        let prefix = if simple_mode { "Simple" } else { "" };
        (1..=4).map(|n| format!("{prefix}LayoutPanel{n}")).collect()
    }
    fn is_placed(&self, panel_id: &str, column_contents: &[String]) -> bool {
        column_contents
            .iter()
            .any(|c| c.split(',').any(|p| p.trim() == panel_id))
    }
}
