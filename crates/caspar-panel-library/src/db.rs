//! [`DbViewModel`]: the Library's [`LibraryViewModel`] over the client's real
//! database, in place of the [`crate::mock`] one.
//!
//! The library tables are filled by caspar-core's `LibraryManager` from each
//! server's CLS/TLS/DATA LIST replies, on connect and on its refresh timers;
//! it fires `MediaChanged`, `TemplateChanged` and `DataChanged` when they
//! change. The panel hears those through the bus (see [`crate::bridge`]) and
//! reads the tables again here, as `LibraryWidget` did through
//! `DatabaseManager`.

use std::path::Path;
use std::sync::Arc;

use caspar_db::{ConfigurationModel, Database};

use crate::events::LibraryEvent;
use crate::view_model::{DeviceModel, LibraryModel, LibraryViewModel, OgrafManifest, PresetModel};

/// Where the device list comes from: `DeviceManager::getDeviceModels()`.
type DeviceSource = Box<dyn Fn() -> Vec<DeviceModel> + Send>;

/// `PanelHelper`'s collapsed key for a panel.
fn collapsed_key(panel: &str) -> String {
    format!("PanelCollapsed_{panel}")
}

/// The Library's view of the client: queries go to the database, events are
/// queued for the shell to put on the bus.
pub struct DbViewModel {
    db: Arc<Database>,
    devices: DeviceSource,
    outbox: Vec<LibraryEvent>,
}

impl DbViewModel {
    /// Reads devices straight from the Device table, in name order. A shell
    /// with a running device manager should use [`DbViewModel::with_devices`]
    /// so the list is the manager's, as in the original.
    pub fn new(db: Arc<Database>) -> Self {
        let source = Arc::clone(&db);
        DbViewModel {
            db,
            devices: Box::new(move || source.get_devices()),
            outbox: Vec::new(),
        }
    }

    /// Takes the device list from somewhere else, such as caspar-core's
    /// `DeviceManager::device_models`.
    pub fn with_devices(mut self, devices: impl Fn() -> Vec<DeviceModel> + Send + 'static) -> Self {
        self.devices = Box::new(devices);
        self
    }

    /// The database the view model reads.
    pub fn database(&self) -> &Arc<Database> {
        &self.db
    }

    /// The events the panel fired since the last call, oldest first. The
    /// shell puts them on the bus once per frame; the four `*Changed` ones
    /// must come back to [`crate::LibraryPanel::handle`].
    pub fn take_events(&mut self) -> Vec<LibraryEvent> {
        std::mem::take(&mut self.outbox)
    }
}

impl LibraryViewModel for DbViewModel {
    fn library_media(&self) -> Vec<LibraryModel> {
        self.db.get_library_media()
    }

    fn library_media_by_filter(&self, filter: &str, devices: &[String]) -> Vec<LibraryModel> {
        self.db.get_library_media_by_filter(filter, devices)
    }

    fn library_template(&self) -> Vec<LibraryModel> {
        self.db.get_library_template()
    }

    fn library_template_by_filter(&self, filter: &str, devices: &[String]) -> Vec<LibraryModel> {
        self.db.get_library_template_by_filter(filter, devices)
    }

    fn library_data(&self) -> Vec<LibraryModel> {
        self.db.get_library_data()
    }

    fn library_data_by_filter(&self, filter: &str, devices: &[String]) -> Vec<LibraryModel> {
        self.db.get_library_data_by_filter(filter, devices)
    }

    fn presets(&self) -> Vec<PresetModel> {
        self.db.get_presets()
    }

    fn presets_by_filter(&self, filter: &str) -> Vec<PresetModel> {
        self.db.get_preset_by_filter(filter)
    }

    fn insert_preset(&mut self, preset: PresetModel) {
        self.db.insert_preset(&preset);
    }

    fn delete_preset(&mut self, id: i32) {
        self.db.delete_preset(id);
    }

    fn configuration(&self, name: &str) -> String {
        self.db.get_configuration_by_name(name).value
    }

    fn update_configuration(&mut self, name: &str, value: &str) {
        self.db
            .update_configuration(&ConfigurationModel::new(0, name, value));
    }

    fn device_models(&self) -> Vec<DeviceModel> {
        (self.devices)()
    }

    fn load_ograf_manifest(&self, path: &Path) -> OgrafManifest {
        caspar_common::ograf_manifest::load(path)
    }

    /// `PanelHelper::isCollapsed`: the `PanelCollapsed_<panel>` setting the
    /// shell's layout also reads.
    fn is_panel_collapsed(&self, panel: &str) -> bool {
        self.configuration(&collapsed_key(panel)) == "true"
    }

    fn set_panel_collapsed(&mut self, panel: &str, collapsed: bool) {
        // PanelHelper::setPanelCollapsed writes "" for expanded.
        let value = if collapsed { "true" } else { "" };
        self.update_configuration(&collapsed_key(panel), value);
    }

    fn fire(&mut self, event: LibraryEvent) {
        self.outbox.push(event);
    }
}
