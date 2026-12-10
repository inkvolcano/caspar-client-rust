//! An in-memory [`LibraryViewModel`] for the example, the tests and a shell
//! that runs before `caspar-db` is wired in.
//!
//! Queries follow the original's SQL closely enough to drive the panel: name
//! order then device, `LIKE '%filter%'` as an ASCII case-insensitive contains,
//! and the device filter as a list of addresses. Fired events are queued in
//! [`MockViewModel::fired`]; [`MockViewModel::deliver`] plays the bus and
//! hands the `*Changed` ones back to the panel.

use std::collections::{HashMap, VecDeque};
use std::path::Path;

use crate::deps::{DeviceModel, LibraryModel, LibraryViewModel, OgrafManifest, PresetModel};
use crate::events::LibraryEvent;
use crate::panel::LibraryPanel;

#[derive(Debug, Default, Clone)]
/// A [`LibraryViewModel`](crate::deps::LibraryViewModel) over plain data, for tests and the example.
pub struct MockViewModel {
    /// Every library row, of any type, with `device_name` naming a device.
    pub library: Vec<LibraryModel>,
    /// The presets, in insertion order.
    pub presets: Vec<PresetModel>,
    /// The servers.
    pub devices: Vec<DeviceModel>,
    /// The configuration rows.
    pub configuration: HashMap<String, String>,
    /// Whether the panel is collapsed.
    pub collapsed: bool,
    /// Events fired, oldest first.
    pub fired: VecDeque<LibraryEvent>,
    next_preset_id: i32,
}

impl MockViewModel {
    /// An empty view model.
    pub fn new() -> Self {
        MockViewModel {
            next_preset_id: 1,
            ..Default::default()
        }
    }

    /// Plays the bus: every queued event is taken off, and the ones the
    /// Library listens to are handed back to it. Returns everything that was
    /// fired, in order.
    pub fn deliver(panel: &mut LibraryPanel<MockViewModel>) -> Vec<LibraryEvent> {
        let mut seen = Vec::new();
        while let Some(event) = panel.view_model_mut().fired.pop_front() {
            panel.handle(&event);
            seen.push(event);
        }
        seen
    }

    fn query(&self, kinds: &[&str], filter: &str, devices: &[String]) -> Vec<LibraryModel> {
        let needle = filter.to_ascii_lowercase();
        let mut rows: Vec<(usize, LibraryModel)> = self
            .library
            .iter()
            .filter(|m| kinds.contains(&m.r#type.as_str()))
            .filter(|m| filter.is_empty() || m.name.to_ascii_lowercase().contains(&needle))
            .filter_map(|m| {
                let device = self.devices.iter().position(|d| d.name == m.device_name)?;
                if !devices.is_empty() && !devices.contains(&self.devices[device].address) {
                    return None;
                }
                Some((device, m.clone()))
            })
            .collect();
        rows.sort_by(|a, b| a.1.name.cmp(&b.1.name).then(a.0.cmp(&b.0)));
        rows.into_iter().map(|(_, m)| m).collect()
    }
}

impl LibraryViewModel for MockViewModel {
    fn library_media(&self) -> Vec<LibraryModel> {
        self.query(&["AUDIO", "STILL", "MOVIE"], "", &[])
    }
    fn library_media_by_filter(&self, filter: &str, devices: &[String]) -> Vec<LibraryModel> {
        self.query(&["AUDIO", "STILL", "MOVIE"], filter, devices)
    }
    fn library_template(&self) -> Vec<LibraryModel> {
        self.query(&["TEMPLATE"], "", &[])
    }
    fn library_template_by_filter(&self, filter: &str, devices: &[String]) -> Vec<LibraryModel> {
        self.query(&["TEMPLATE"], filter, devices)
    }
    fn library_data(&self) -> Vec<LibraryModel> {
        self.query(&["DATA"], "", &[])
    }
    fn library_data_by_filter(&self, filter: &str, devices: &[String]) -> Vec<LibraryModel> {
        self.query(&["DATA"], filter, devices)
    }
    fn presets(&self) -> Vec<PresetModel> {
        let mut presets = self.presets.clone();
        presets.sort_by(|a, b| a.name.cmp(&b.name));
        presets
    }
    fn presets_by_filter(&self, filter: &str) -> Vec<PresetModel> {
        let needle = filter.to_ascii_lowercase();
        self.presets()
            .into_iter()
            .filter(|p| p.name.to_ascii_lowercase().contains(&needle))
            .collect()
    }
    fn insert_preset(&mut self, mut preset: PresetModel) {
        preset.id = self.next_preset_id.max(1);
        self.next_preset_id = preset.id + 1;
        self.presets.push(preset);
    }
    fn delete_preset(&mut self, id: i32) {
        self.presets.retain(|p| p.id != id);
    }
    fn configuration(&self, name: &str) -> String {
        self.configuration.get(name).cloned().unwrap_or_default()
    }
    fn update_configuration(&mut self, name: &str, value: &str) {
        self.configuration
            .insert(name.to_string(), value.to_string());
    }
    fn device_models(&self) -> Vec<DeviceModel> {
        self.devices.clone()
    }
    fn load_ograf_manifest(&self, path: &Path) -> OgrafManifest {
        // No JSON parsing here: every manifest is valid and nameless, so the
        // Library falls back to the file name.
        OgrafManifest {
            valid: path.is_file(),
            ..OgrafManifest::default()
        }
    }
    fn is_panel_collapsed(&self, _panel: &str) -> bool {
        self.collapsed
    }
    fn set_panel_collapsed(&mut self, _panel: &str, collapsed: bool) {
        self.collapsed = collapsed;
    }
    fn fire(&mut self, event: LibraryEvent) {
        self.fired.push_back(event);
    }
}
