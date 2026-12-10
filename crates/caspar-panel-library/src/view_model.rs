//! The types the Library shares with the rest of the client, and the one
//! trait it reads them through.
//!
//! The models are caspar-db's and the OGraf manifest is caspar-common's.
//! [`LibraryViewModel`] gathers the singletons the original calls into one
//! object; [`crate::DbViewModel`] implements it over the real database.

use std::path::Path;

use crate::events::LibraryEvent;

/// `LibraryModel`, `PresetModel` and `DeviceModel` (`src/Core/Models`).
pub use caspar_db::{DeviceModel, LibraryModel, PresetModel};

/// `Ograf::Manifest` (`src/Common/OgrafManifest.h`). The Library reads only
/// `valid`, `name` and `description`.
pub use caspar_common::ograf_manifest::Manifest as OgrafManifest;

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
    /// `getLibraryTemplate()`: TEMPLATE rows.
    fn library_template(&self) -> Vec<LibraryModel>;
    /// `getLibraryTemplateByFilter(filter, deviceAddresses)`.
    fn library_template_by_filter(&self, filter: &str, devices: &[String]) -> Vec<LibraryModel>;
    /// `getLibraryData()`: stored DATA rows.
    fn library_data(&self) -> Vec<LibraryModel>;
    /// `getLibraryDataByFilter(filter, deviceAddresses)`.
    fn library_data_by_filter(&self, filter: &str, devices: &[String]) -> Vec<LibraryModel>;
    /// `getPreset()`: every preset.
    fn presets(&self) -> Vec<PresetModel>;
    /// `getPresetByFilter(filter)`: presets whose name contains `filter`.
    fn presets_by_filter(&self, filter: &str) -> Vec<PresetModel>;
    /// `insertPreset`.
    fn insert_preset(&mut self, preset: PresetModel);
    /// `deletePreset(id)`.
    fn delete_preset(&mut self, id: i32);
    /// `getConfigurationByName(name).getValue()`; empty when unset.
    fn configuration(&self, name: &str) -> String;
    /// `updateConfiguration`: sets row `name` to `value`.
    fn update_configuration(&mut self, name: &str, value: &str);

    // DeviceManager -----------------------------------------------------------

    /// `getDeviceModels()`, in the manager's order.
    fn device_models(&self) -> Vec<DeviceModel>;

    /// The device called `name`, if any.
    fn device_by_name(&self, name: &str) -> Option<DeviceModel> {
        self.device_models().into_iter().find(|d| d.name == name)
    }

    /// The device at `address`, if any.
    fn device_by_address(&self, address: &str) -> Option<DeviceModel> {
        self.device_models()
            .into_iter()
            .find(|d| d.address == address)
    }

    // Ograf -------------------------------------------------------------------

    /// `Ograf::load(manifestPath)`.
    fn load_ograf_manifest(&self, path: &Path) -> OgrafManifest;

    // PanelHelper -------------------------------------------------------------

    /// `PanelHelper::isPanelCollapsed(panel)`.
    fn is_panel_collapsed(&self, panel: &str) -> bool;
    /// `PanelHelper::setPanelCollapsed(panel, collapsed)`.
    fn set_panel_collapsed(&mut self, panel: &str, collapsed: bool);

    // Resources ---------------------------------------------------------------

    /// The image for a Qt resource path such as `:/Graphics/Images/AudioSmall.png`.
    /// The original's images are embedded ([`crate::icons`]); a view model
    /// may return others, or `None` to draw the row without an icon.
    fn icon(&self, resource: &str) -> Option<egui::ImageSource<'static>> {
        crate::icons::source(resource)
    }

    // EventManager ------------------------------------------------------------

    /// Puts an event on the bus. The four `*Changed` events come back to the
    /// panel through [`crate::LibraryPanel::handle`], as they did through
    /// `EventManager` in the original.
    fn fire(&mut self, event: LibraryEvent);

    /// Where the media lists (Audio, Images, Videos) can be read on another
    /// thread, when the library is big enough for a read to cost the window
    /// frames. `None` (the default) reads them in [`crate::LibraryPanel`]
    /// as the original did.
    fn media_reader(&self) -> Option<std::sync::Arc<dyn MediaReader>> {
        None
    }

    /// How many media rows (Audio, Images, Videos) the library holds, on
    /// the view model's own connection; `None` (the default) when it cannot
    /// tell. Used to keep [`MediaReader::size`] up to date after a filtered
    /// read on the window's thread.
    fn media_count(&self) -> Option<usize> {
        None
    }
}

/// Reads the media lists away from the window's thread (work item 287:
/// 50,000 clips took 100 ms of the first frame, and every Enter in the
/// filter box took as long).
pub trait MediaReader: Send + Sync {
    /// Roughly how many rows the library holds: reads below
    /// [`MediaReader::BACKGROUND_FROM`] stay on the window's thread, so a
    /// small library fills in the same frame, as before.
    fn size(&self) -> usize;
    /// `getLibraryMedia()`, or `getLibraryMediaByFilter(filter, devices)`
    /// when either is set: what [`LibraryViewModel::library_media`] and
    /// [`LibraryViewModel::library_media_by_filter`] answer.
    fn media(&self, filter: &str, devices: &[String]) -> Vec<LibraryModel>;
    /// The window's thread read the whole media list (no filter, no server
    /// picked) and found `rows`: what [`MediaReader::size`] answers next.
    fn note_size(&self, _rows: usize) {}
    /// Wakes the window when a read is done.
    fn wake(&self);
}

impl dyn MediaReader {
    /// The library size from which media reads leave the window's thread.
    pub const BACKGROUND_FROM: usize = 5_000;
}
