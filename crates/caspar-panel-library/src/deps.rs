//! Stand-ins for crates this panel needs that are not merged yet.
//!
//! Each item names the crate and the C++ type it stands in for. They are kept
//! to the fields and calls the Library actually uses, and are reconciled with
//! the real crates at merge.

use std::path::Path;

use crate::events::LibraryEvent;

/// Stands in for `caspar-db`'s `LibraryModel` (`src/Core/Models/LibraryModel.h`).
///
/// Note the original constructor's argument order is `(id, label, name, ...)`
/// while the tree columns are `name, id, label, ...`; [`LibraryModel::new`]
/// keeps the constructor's order so call sites can be compared line by line.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryModel {
    pub id: i32,
    pub label: String,
    pub name: String,
    pub device_name: String,
    /// `getType()`: AUDIO, STILL, MOVIE, TEMPLATE, DATA or a tool type.
    pub kind: String,
    pub thumbnail_id: i32,
    pub timecode: String,
    /// `-1` when the server reported none.
    pub size: i64,
    pub timestamp: String,
}

impl LibraryModel {
    /// `LibraryModel(id, label, name, deviceName, type, thumbnailId, timecode)`,
    /// with the constructor's defaults for size (`-1`) and timestamp (empty).
    pub fn new(
        id: i32,
        label: &str,
        name: &str,
        device_name: &str,
        kind: &str,
        thumbnail_id: i32,
        timecode: &str,
    ) -> Self {
        LibraryModel {
            id,
            label: label.to_string(),
            name: name.to_string(),
            device_name: device_name.to_string(),
            kind: kind.to_string(),
            thumbnail_id,
            timecode: timecode.to_string(),
            size: -1,
            timestamp: String::new(),
        }
    }
}

/// Stands in for `caspar-db`'s `PresetModel` (`src/Core/Models/PresetModel.h`).
#[derive(Debug, Clone, PartialEq)]
pub struct PresetModel {
    pub id: i32,
    pub name: String,
    /// The rundown XML the preset holds.
    pub value: String,
}

/// Stands in for `caspar-db`'s `DeviceModel`, the three fields the Library reads.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceModel {
    pub name: String,
    pub address: String,
    /// The server's template folder as configured on the client, for OGraf.
    pub template_path: String,
    /// `getShadow() == "Yes"`.
    pub shadow: bool,
}

/// Stands in for `caspar-common::ograf_manifest::Manifest` (`src/Common/OgrafManifest.h`,
/// wave-1 item 2): only what the Library shows.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OgrafManifest {
    pub valid: bool,
    pub name: String,
    pub description: String,
}

/// Everything the Library panel reads from and tells the rest of the client.
///
/// One trait so a shell (or a test) implements a single object. Each group of
/// methods stands in for one C++ singleton:
///
/// * `DatabaseManager` (caspar-db, item 7): the library, preset and
///   configuration queries.
/// * `DeviceManager` (caspar-core, item 12): the device list.
/// * `Ograf::load` (caspar-common, item 2): reading a manifest.
/// * `PanelHelper` (caspar-ui, item 11): the collapsed state.
/// * `EventManager` (caspar-core, item 12): [`LibraryViewModel::fire`].
pub trait LibraryViewModel {
    // DatabaseManager ---------------------------------------------------------

    /// `getLibraryMedia()`: AUDIO, STILL and MOVIE rows ordered by name, then device.
    fn library_media(&self) -> Vec<LibraryModel>;
    /// `getLibraryMediaByFilter(filter, deviceAddresses)`.
    fn library_media_by_filter(&self, filter: &str, devices: &[String]) -> Vec<LibraryModel>;
    fn library_template(&self) -> Vec<LibraryModel>;
    fn library_template_by_filter(&self, filter: &str, devices: &[String]) -> Vec<LibraryModel>;
    fn library_data(&self) -> Vec<LibraryModel>;
    fn library_data_by_filter(&self, filter: &str, devices: &[String]) -> Vec<LibraryModel>;
    fn presets(&self) -> Vec<PresetModel>;
    fn presets_by_filter(&self, filter: &str) -> Vec<PresetModel>;
    fn insert_preset(&mut self, preset: PresetModel);
    fn delete_preset(&mut self, id: i32);
    /// `getConfigurationByName(name).getValue()`; empty when unset.
    fn configuration(&self, name: &str) -> String;
    fn update_configuration(&mut self, name: &str, value: &str);

    // DeviceManager -----------------------------------------------------------

    /// `getDeviceModels()`, in the manager's order.
    fn device_models(&self) -> Vec<DeviceModel>;

    fn device_by_name(&self, name: &str) -> Option<DeviceModel> {
        self.device_models().into_iter().find(|d| d.name == name)
    }

    fn device_by_address(&self, address: &str) -> Option<DeviceModel> {
        self.device_models()
            .into_iter()
            .find(|d| d.address == address)
    }

    // Ograf -------------------------------------------------------------------

    /// `Ograf::load(manifestPath)`.
    fn load_ograf_manifest(&self, path: &Path) -> OgrafManifest;

    // PanelHelper -------------------------------------------------------------

    fn is_panel_collapsed(&self, panel: &str) -> bool;
    fn set_panel_collapsed(&mut self, panel: &str, collapsed: bool);

    // Resources ---------------------------------------------------------------

    /// The image for a Qt resource path such as `:/Graphics/Images/AudioSmall.png`.
    /// The shell owns the images; without one the row is drawn without an icon.
    fn icon(&self, _resource: &str) -> Option<egui::ImageSource<'static>> {
        None
    }

    // EventManager ------------------------------------------------------------

    /// Puts an event on the bus. The four `*Changed` events come back to the
    /// panel through [`crate::LibraryPanel::handle`], as they did through
    /// `EventManager` in the original.
    fn fire(&mut self, event: LibraryEvent);
}
