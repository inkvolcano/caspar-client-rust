//! An in-memory [`InspectorHost`] for the example and the tests: items are
//! property maps, and every event the panel sends is logged.

use std::collections::{BTreeMap, HashMap};

use crate::host::{
    DeviceInfo, FormatInfo, InspectorEvent, InspectorHost, ItemId, ItemKind, KeyValue, LibraryItem,
    ListKind, TemplateScanRead, Value,
};
use crate::section::Selection;

#[derive(Default)]
/// An [`InspectorHost`] over plain data, for tests and the example.
pub struct MockHost {
    /// Items: kind and properties.
    pub items: HashMap<ItemId, (ItemKind, BTreeMap<String, Value>)>,
    /// Each item's Library entry.
    pub library: HashMap<ItemId, LibraryItem>,
    /// Database lists.
    pub lists: HashMap<ListKind, Vec<String>>,
    /// The servers.
    pub devices: Vec<DeviceInfo>,
    /// Configuration rows.
    pub config: HashMap<String, String>,
    /// Template files' text, by path.
    pub templates: HashMap<String, String>,
    /// Events emitted, in order.
    pub events: Vec<InspectorEvent>,
    /// The clipboard.
    pub clipboard: String,
    /// The id the next item gets.
    pub next_id: ItemId,
    /// Every property written, in order.
    pub writes: Vec<(ItemId, String, Value)>,
}

impl MockHost {
    /// A host with two servers and the usual lists.
    pub fn new() -> Self {
        let mut host = Self {
            next_id: 1,
            ..Self::default()
        };
        let list = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        host.lists.insert(
            ListKind::Tween,
            list(&["Linear", "EaseInSine", "EaseOutSine", "EaseInOutSine"]),
        );
        host.lists.insert(
            ListKind::Transition,
            list(&["CUT", "MIX", "PUSH", "SLIDE", "WIPE"]),
        );
        host.lists
            .insert(ListKind::Direction, list(&["RIGHT", "LEFT"]));
        host.lists.insert(
            ListKind::BlendMode,
            list(&["Normal", "Lighten", "Darken", "Multiply", "Screen"]),
        );
        host.lists
            .insert(ListKind::Chroma, list(&["None", "Green", "Blue"]));
        host.lists.insert(
            ListKind::Format,
            list(&["1080i5000", "720p5000", "1080p5000"]),
        );
        host.lists
            .insert(ListKind::Device, list(&["Studio", "Backup"]));
        for (id, name, address) in [(1, "Studio", "10.0.0.1"), (2, "Backup", "10.0.0.2")] {
            host.devices.push(DeviceInfo {
                id,
                name: name.into(),
                address: address.into(),
                port: 5250,
                channel_formats: "1080i5000,1080i5000".into(),
                template_path: "/templates".into(),
                ..DeviceInfo::default()
            });
        }
        host.templates.insert(
            "/templates/lower3rd.html".into(),
            "<script>window.debugData = { \"f0\": \"Jane Doe\", \"f1\": \"Reporter\" };\nfunction show() {}\nwindow.hide = function () {};</script>"
                .into(),
        );
        host
    }

    /// Adds an item of `kind` on the Studio server with `properties`.
    pub fn add(
        &mut self,
        kind: ItemKind,
        library_kind: &str,
        name: &str,
        properties: &[(&str, Value)],
    ) -> ItemId {
        let id = self.next_id;
        self.next_id += 1;
        let mut map: BTreeMap<String, Value> = BTreeMap::new();
        map.insert("channel".into(), Value::Int(1));
        map.insert("baseChannel".into(), Value::Int(1));
        map.insert("videolayer".into(), Value::Int(10));
        for (key, value) in properties {
            map.insert(key.to_string(), value.clone());
        }
        self.items.insert(id, (kind, map));
        self.library.insert(
            id,
            LibraryItem {
                device_name: "Studio".into(),
                name: name.into(),
                label: name.into(),
                r#type: library_kind.into(),
                ..LibraryItem::default()
            },
        );
        id
    }

    /// The selection of one item.
    pub fn select(&self, id: ItemId) -> Selection {
        Selection {
            item: id,
            kind: self.items[&id].0,
            library: self.library[&id].clone(),
            all: vec![id],
        }
    }

    /// A template item with two fields.
    pub fn add_template(&mut self) -> ItemId {
        self.add(
            ItemKind::Template,
            "TEMPLATE",
            "lower3rd",
            &[
                ("templateName", Value::Text("lower3rd".into())),
                (
                    "templateDataModels",
                    Value::KeyValues(vec![
                        KeyValue::new("f0", "Jane Doe"),
                        KeyValue::with_mode("f1", "3", 1, ""),
                    ]),
                ),
                ("invokes", Value::TextList(vec!["show".into()])),
                ("invokeLabels", Value::TextList(vec!["Show".into()])),
                ("autoLoopDelay", Value::Int(5)),
            ],
        )
    }
}

impl InspectorHost for MockHost {
    fn kind(&self, item: ItemId) -> Option<ItemKind> {
        self.items.get(&item).map(|(kind, _)| *kind)
    }

    fn get(&self, item: ItemId, property: &str) -> Value {
        self.items
            .get(&item)
            .and_then(|(_, map)| map.get(property).cloned())
            .unwrap_or(Value::None)
    }

    fn set(&mut self, item: ItemId, property: &str, value: Value) {
        self.writes
            .push((item, property.to_string(), value.clone()));
        if let Some((_, map)) = self.items.get_mut(&item) {
            map.insert(property.to_string(), value);
        }
    }

    fn list(&self, list: ListKind) -> Vec<String> {
        self.lists.get(&list).cloned().unwrap_or_default()
    }

    fn config(&self, name: &str) -> String {
        self.config.get(name).cloned().unwrap_or_default()
    }

    fn set_config(&mut self, name: &str, value: &str) {
        self.config.insert(name.into(), value.into());
    }

    fn device(&self, name: &str) -> Option<DeviceInfo> {
        self.devices.iter().find(|d| d.name == name).cloned()
    }

    fn format(&self, name: &str) -> FormatInfo {
        match name {
            "720p5000" => FormatInfo::new(0, name, 1280, 720, "50"),
            _ => FormatInfo::new(0, name, 1920, 1080, "25"),
        }
    }

    fn emit(&mut self, event: InspectorEvent) {
        self.events.push(event);
    }

    fn read_template_scannable(&mut self, path: &str, _force: bool) -> TemplateScanRead {
        match self.templates.get(path) {
            Some(text) => TemplateScanRead::Text(text.clone()),
            None => TemplateScanRead::Missing,
        }
    }

    fn read_template_text(&mut self, path: &str) -> Option<String> {
        self.templates.get(path).cloned()
    }

    fn clipboard_text(&self) -> String {
        self.clipboard.clone()
    }

    fn set_clipboard_text(&mut self, text: &str) {
        self.clipboard = text.into();
    }
}
