//! Presets on the rundown's side: Save as Preset, and a preset added to the
//! rundown from the Library (its context menu, a double-click, a drop).
//!
//! The Library's side (listing, importing, exporting and deleting presets,
//! and the name dialog) is `caspar-panel-library`.

use std::sync::Arc;

use caspar_core::events::PresetChangedEvent;
use caspar_db::{Database, PresetModel};
use caspar_rundown::RundownCommand;

use crate::tab::TabId;
use crate::workspace::{Out, Workspace};

/// Where presets are kept: `DatabaseManager::insertPreset`.
pub trait PresetStore {
    /// Keeps the rundown text `value` as the preset `name`.
    fn insert_preset(&mut self, name: &str, value: &str);
}

impl PresetStore for Database {
    fn insert_preset(&mut self, name: &str, value: &str) {
        Database::insert_preset(self, &PresetModel::new(0, name, value));
    }
}

impl PresetStore for Arc<Database> {
    fn insert_preset(&mut self, name: &str, value: &str) {
        Database::insert_preset(self, &PresetModel::new(0, name, value));
    }
}

impl<C: RundownCommand> Workspace<C> {
    /// `RundownTreeWidget::saveAsPreset`: the selected rows are copied to
    /// the clipboard, and the name dialog is asked for
    /// ([`Out::ShowPresetDialog`]). The operator's clipboard is replaced, as
    /// in the original.
    pub fn save_as_preset(&mut self, tab: TabId) {
        if !self.copy_selected_items(tab) {
            return;
        }
        self.out.push(Out::ShowPresetDialog { tab });
    }

    /// The preset dialog was accepted with a name: the preset is whatever
    /// the clipboard holds now, and the Library is told to list it.
    pub fn finish_save_as_preset(&mut self, name: &str, store: &mut dyn PresetStore) {
        store.insert_preset(name, &self.clipboard.text());
        self.fire(PresetChangedEvent::default());
    }

    /// `insertPresetItem`: a preset's rows after the current row, pasted
    /// directly so the clipboard keeps what the operator had on it, then
    /// the selection moves one row down.
    pub fn insert_preset_item(&mut self, tab: TabId, preset: &str) {
        let Some(repository) = self.tabs.get(&tab).map(|tab| tab.repository_rundown) else {
            return;
        };
        let _ = self.paste_xml(tab, preset, repository, false);
        if let Some(entry) = self.tabs.get_mut(&tab) {
            entry.rundown.select_item_below();
        }
        self.drain_effects(tab);
    }
}
