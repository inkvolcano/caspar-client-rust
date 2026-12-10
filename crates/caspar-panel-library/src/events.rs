//! What the Library puts on the event bus (`EventManager::fire*` in the original).

use crate::view_model::LibraryModel;

#[derive(Debug, Clone, PartialEq)]
/// An event the Library fires.
pub enum LibraryEvent {
    /// `fireAddRudnownItemEvent(LibraryModel)` (sic): add this item to the rundown.
    AddRundownItem(LibraryModel),
    /// `fireAddTemplateDataEvent(AddTemplateDataEvent(value, storedData))`.
    AddTemplateData {
        /// The data's name or value.
        value: String,
        /// Whether `value` names stored data.
        stored_data: bool,
    },
    /// `fireAddPresetItemEvent(AddPresetItemEvent(presetXml))`.
    AddPresetItem(String),
    /// `fireLibraryItemSelectedEvent(LibraryItemSelectedEvent(NULL, model))`.
    LibraryItemSelected(LibraryModel),
    /// `fireExportPresetMenuEvent(ExportPresetMenuEvent(enabled))`.
    ExportPresetMenu(bool),
    /// `fireLibraryFilterChangedEvent(LibraryFilterChangedEvent(filter))`.
    LibraryFilterChanged(String),
    /// `fireMediaChangedEvent(MediaChangedEvent())`.
    MediaChanged,
    /// `fireTemplateChangedEvent(TemplateChangedEvent())`.
    TemplateChanged,
    /// `fireDataChangedEvent(DataChangedEvent())`.
    DataChanged,
    /// `firePresetChangedEvent(PresetChangedEvent())`.
    PresetChanged,
}
