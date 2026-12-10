//! An in-memory rundown and server list implementing this crate's interfaces,
//! for the tests and the example window. Not used by the client itself.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::host::*;

#[derive(Debug, Default, Clone)]
/// A [`Rundown`] in memory, for tests.
pub struct MockRundown {
    /// The rundown's path.
    pub path: String,
    /// Whether it is locked.
    pub locked: bool,
    next_id: ItemId,
    /// The items, by id.
    pub items: BTreeMap<ItemId, ItemData>,
    /// Each parent's children, in order.
    pub kids: HashMap<Option<ItemId>, Vec<ItemId>>,
    /// Each item's parent.
    pub parents: HashMap<ItemId, ItemId>,
    /// The selected item.
    pub selected: Option<ItemId>,
    /// Every execute, in order: (item, action, preview redirect allowed).
    pub executed: Vec<(ItemId, PlayoutType, bool)>,
    /// Undo steps closed, by their text.
    pub undo_steps: Vec<String>,
    open_undo: Vec<String>,
    /// Items appended to groups.
    pub appended: usize,
    /// Calls to `finish_appending`.
    pub finished_appending: usize,
    /// Calls to `check_missing_media`.
    pub missing_checks: usize,
    /// Calls to `reload`.
    pub reloads: usize,
}

impl MockRundown {
    /// An empty rundown at `path`.
    pub fn new(path: &str) -> Self {
        Self {
            path: path.to_string(),
            next_id: 1,
            ..Default::default()
        }
    }

    /// Adds `data` at the end of `parent` and returns its id.
    pub fn add(&mut self, parent: Option<ItemId>, data: ItemData) -> ItemId {
        let id = self.next_id;
        self.next_id += 1;
        self.items.insert(id, data);
        self.kids.entry(parent).or_default().push(id);
        if let Some(p) = parent {
            self.parents.insert(id, p);
        }
        id
    }

    /// Removes `item` and everything under it.
    pub fn remove(&mut self, item: ItemId) {
        for child in self.children(Some(item)) {
            self.remove(child);
        }
        let parent = self.parents.remove(&item);
        if let Some(list) = self.kids.get_mut(&parent) {
            list.retain(|i| *i != item);
        }
        self.items.remove(&item);
    }
}

impl Rundown for MockRundown {
    fn path(&self) -> String {
        self.path.clone()
    }
    fn is_locked(&self) -> bool {
        self.locked
    }
    fn children(&self, parent: Option<ItemId>) -> Vec<ItemId> {
        self.kids.get(&parent).cloned().unwrap_or_default()
    }
    fn parent(&self, item: ItemId) -> Option<ItemId> {
        self.parents.get(&item).copied()
    }
    fn item(&self, item: ItemId) -> Option<&ItemData> {
        self.items.get(&item)
    }
    fn item_mut(&mut self, item: ItemId) -> Option<&mut ItemData> {
        self.items.get_mut(&item)
    }
    fn current(&self) -> Option<ItemId> {
        self.selected
    }
    fn set_current(&mut self, item: Option<ItemId>) {
        self.selected = item;
    }
    fn begin_undo(&mut self, text: &str) {
        self.open_undo.push(text.to_string());
    }
    fn end_undo(&mut self) {
        if let Some(text) = self.open_undo.pop() {
            self.undo_steps.push(text);
        }
    }
    fn execute(&mut self, item: ItemId, kind: PlayoutType, allow_preview_redirect: bool) {
        self.executed.push((item, kind, allow_preview_redirect));
    }
    fn append_to_group(
        &mut self,
        group: ItemId,
        entry: &LibraryEntry,
        channel: i32,
        layer: i32,
    ) -> bool {
        let kind = if entry.item_type == "MOVIE" {
            CommandKind::Movie
        } else {
            CommandKind::Other
        };
        self.add(
            Some(group),
            ItemData {
                kind,
                item_type: entry.item_type.clone(),
                label: entry.label.clone(),
                name: entry.name.clone(),
                device_name: entry.device_name.clone(),
                channel,
                base_channel: channel,
                videolayer: layer,
                ..Default::default()
            },
        );
        self.appended += 1;
        true
    }
    fn finish_appending(&mut self) {
        self.finished_appending += 1;
    }
    fn check_missing_media(&mut self) {
        self.missing_checks += 1;
    }
    fn reload(&mut self) {
        self.reloads += 1;
    }
    fn move_current_into(&mut self, group: ItemId) -> bool {
        let Some(item) = self.selected else {
            return false;
        };
        if item == group {
            return false;
        }
        let parent = self.parents.remove(&item);
        if let Some(list) = self.kids.get_mut(&parent) {
            list.retain(|i| *i != item);
        }
        self.kids.entry(Some(group)).or_default().push(item);
        self.parents.insert(item, group);
        true
    }
    fn move_current_out_of_group(&mut self) {
        let Some(item) = self.selected else { return };
        let Some(parent) = self.parents.remove(&item) else {
            return;
        };
        if let Some(list) = self.kids.get_mut(&Some(parent)) {
            list.retain(|i| *i != item);
        }
        let grand = self.parents.get(&parent).copied();
        let list = self.kids.entry(grand).or_default();
        let at = list
            .iter()
            .position(|i| *i == parent)
            .map(|p| p + 1)
            .unwrap_or(list.len());
        list.insert(at, item);
        if let Some(g) = grand {
            self.parents.insert(item, g);
        }
    }
}

/// Servers and their Library, in memory.
#[derive(Debug, Default, Clone)]
pub struct MockDevices {
    /// The servers.
    pub devices: Vec<DeviceInfo>,
    /// The connected servers.
    pub connected: HashSet<String>,
    /// Locked (server, channel) pairs.
    pub locked: HashSet<(String, i32)>,
    /// Media names per server address.
    pub library: HashMap<String, Vec<String>>,
}

impl Devices for MockDevices {
    fn models(&self) -> Vec<DeviceInfo> {
        self.devices.clone()
    }
    fn is_connected(&self, name: &str) -> bool {
        self.connected.contains(name)
    }
    fn is_channel_locked(&self, name: &str, channel: i32) -> bool {
        self.locked.contains(&(name.to_string(), channel))
    }
    fn library_names(&self, address: &str) -> Vec<String> {
        self.library.get(address).cloned().unwrap_or_default()
    }
}
