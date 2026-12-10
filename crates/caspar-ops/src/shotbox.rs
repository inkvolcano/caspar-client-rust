//! `src/Widgets/ShotboxPanelWidget`: a short list of items with their own
//! Play, Stop and Next - the stings, bumpers and one-off graphics an operator
//! wants to hand without hunting for them in the rundown.
//!
//! What it holds are copies. An item dragged in from a rundown or the Library
//! is built again here with its settings at the moment it was dropped, and
//! from then on it is the Shotbox's own. There is one Shotbox for the whole
//! client, kept in the database (Configuration `ShotboxItems`, the same
//! `<items>` XML a rundown file uses).
//!
//! The original keeps the copies as hidden rundown item widgets so Play, Stop
//! and Next do exactly what they do in a rundown. Here each copy keeps the
//! row a rundown would hold (`caspar_commands::rundown_xml::ItemData`, the
//! command with every setting), built by [`CommandFactory`] - the client's
//! `RundownItemFactory` and `readProperties`, not a second implementation -
//! and [`ShotPlayout`] hands it to the on-air engine, which plays every item
//! type as its rundown widget does. Rules: `caspar_common::shotbox_rules`.

use caspar_commands::item_factory::{self, FactorySettings, LibraryItem};
use caspar_commands::ptree::{self, Ptree};
use caspar_commands::rundown_xml::ItemData as Row;
use caspar_commands::xml_writer::XmlWriter;
use caspar_commands::Command;
use caspar_common::shotbox_rules as rules;

use crate::host::{status, ConfigStore, Devices, ItemData, LibraryEntry, OpsEvent, PlayoutType};

/// The setting the Shotbox's items are saved in.
pub const SETTING: &str = "ShotboxItems";
/// Drag of a row inside the panel.
pub const ROW_MIME: &str = "application/shotbox-row";

/// An item's XML as a list of its child elements, in order. The first four
/// are `type`, `devicename`, `label`, `name`; the rest are what the command and
/// its widget write (`writeProperties`).
pub type ItemXml = Vec<(String, String)>;

/// One copy in the Shotbox.
#[derive(Debug, Clone, PartialEq)]
pub struct ShotItem {
    /// The item, as the panel and its checks read it. With a
    /// [`row`](Self::row) it follows the row.
    pub data: ItemData,
    /// The command's own properties, written back as they were read (only
    /// for a factory that keeps no [`row`](Self::row)).
    pub properties: ItemXml,
    /// The row the hidden widget of the original holds: type, names, the
    /// command with all its settings, colour and timecode. What plays and
    /// what is saved. `None` from a factory that keeps only the fields.
    pub row: Option<Box<Row>>,
    /// Whether it is playing.
    pub playing: bool,
}

/// How the panel makes, reads and writes its copies: `RundownItemFactory`
/// with `readProperties` / `writeProperties`. The window and the real
/// client use [`CommandFactory`] (caspar-commands' item factory); the
/// fields-only [`PlainFactory`] is for this crate's tests and example.
pub trait ItemFactory {
    /// Builds an item from a Library entry, as a drop into a rundown would.
    fn create(&self, entry: &LibraryEntry) -> Option<ShotItem>;
    /// Reads the command's properties onto it; `Err` is a damaged value, and
    /// the item is dropped rather than the client.
    fn read_properties(&self, item: &mut ShotItem, xml: &ItemXml) -> Result<(), String>;
    /// `getCommand()->readProperties(pt); readProperties(pt)` with the
    /// stored `<item>` as boost reads it. By default
    /// [`read_properties`](Self::read_properties) on its child elements.
    fn read_item(&self, item: &mut ShotItem, xml: &ItemXml, _pt: &Ptree) -> Result<(), String> {
        self.read_properties(item, xml)
    }
    /// `setChannel(dropChannel()); setVideolayer(dropVideolayer())` on a
    /// copy made from a Library drag.
    fn place(&self, item: &mut ShotItem, channel: i32, videolayer: i32) {
        item.data.channel = channel;
        item.data.base_channel = channel;
        item.data.videolayer = videolayer;
    }
    /// The command's and widget's properties, as `writeProperties` writes them.
    fn write_properties(&self, item: &ShotItem) -> ItemXml {
        item.properties.clone()
    }
    /// The whole `<item>` element as the panel's `save` writes it, when the
    /// factory writes it itself (nested elements such as a template's data
    /// included). `None` writes the four fields and
    /// [`write_properties`](Self::write_properties).
    fn write_item(&self, _item: &ShotItem) -> Option<String> {
        None
    }
}

/// `AbstractPlayoutCommand::executeCommand` on a copy. The window's
/// implementation hands the copy's row to the on-air engine
/// (`caspar_onair::OnAirHost::execute_shot`).
pub trait ShotPlayout {
    /// Plays, stops or otherwise runs the copy.
    fn execute(&mut self, item: &mut ShotItem, kind: PlayoutType);
    /// Drops the copy's delayed commands.
    fn clear_delayed_commands(&mut self, _item: &mut ShotItem) {}
}

/// `QXmlStreamWriter` text escaping, as Qt 6.4 writes element text. A
/// character XML 1.0 cannot hold (a control other than tab, line feed and
/// carriage return, or U+FFFE/U+FFFF) is left out, as Qt leaves it out (it
/// also flags an error, which the panel never reads).
fn escape_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

/// The stored document, byte for byte as `QXmlStreamWriter` writes it to a
/// `QString` (checked against Qt 6.4 in `oracle/ops`).
/// An element with nothing in it is closed in its start tag (`<item/>`), as
/// `QXmlStreamWriter` closes one; a text element is never empty that way.
pub fn write_items_envelope(items: &[ItemXml]) -> String {
    let items: Vec<StoredItem> = items.iter().cloned().map(StoredItem::Fields).collect();
    write_stored_items(&items)
}

/// One `<item>` of the stored document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredItem {
    /// Written from its child elements' names and texts.
    Fields(ItemXml),
    /// Already written: a whole `<item>` element, as the same
    /// `QXmlStreamWriter` would have written it at that place.
    Element(String),
}

/// [`write_items_envelope`] for items some of which come written.
pub fn write_stored_items(items: &[StoredItem]) -> String {
    if items.is_empty() {
        return String::from("<?xml version=\"1.0\"?><items/>\n");
    }
    let mut xml = String::from("<?xml version=\"1.0\"?><items>");
    for item in items {
        let item = match item {
            StoredItem::Element(element) => {
                xml.push_str(element);
                continue;
            }
            StoredItem::Fields(item) => item,
        };
        if item.is_empty() {
            xml.push_str("<item/>");
            continue;
        }
        xml.push_str("<item>");
        for (name, value) in item {
            xml.push_str(&format!("<{name}>{}</{name}>", escape_text(value)));
        }
        xml.push_str("</item>");
    }
    xml.push_str("</items>\n");
    xml
}

/// The `<item>` children of an `<items>` document, or `None` when it does
/// not read. A nested element is kept as its text.
pub fn read_items_envelope(xml: &str) -> Option<Vec<ItemXml>> {
    let doc = roxmltree::Document::parse(xml).ok()?;
    let root = doc.root_element();
    if root.tag_name().name() != "items" {
        return Some(Vec::new());
    }
    Some(
        root.children()
            .filter(|n| n.is_element() && n.tag_name().name() == "item")
            .map(|item| {
                item.children()
                    .filter(|n| n.is_element())
                    .map(|n| {
                        (
                            n.tag_name().name().to_string(),
                            n.text().unwrap_or("").to_string(),
                        )
                    })
                    .collect()
            })
            .collect(),
    )
}

fn field<'a>(xml: &'a ItemXml, name: &str) -> &'a str {
    xml.iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
        .unwrap_or("")
}

/// What a drop offered, what went in, and how many were refused by type.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DropCounts {
    /// Items offered.
    pub offered: i32,
    /// Items added.
    pub added: i32,
    /// Items refused for their type.
    pub refused: i32,
}

/// The label a row shows: label, else name, else type.
pub fn label_of(data: &ItemData) -> String {
    if !data.label.is_empty() {
        data.label.clone()
    } else if !data.name.is_empty() {
        data.name.clone()
    } else {
        data.item_type.clone()
    }
}

fn is_media_type(t: &str) -> bool {
    matches!(
        t,
        "MOVIE" | "STILL" | "AUDIO" | "IMAGESCROLLER" | "TEMPLATE"
    )
}

fn action_name(kind: PlayoutType) -> &'static str {
    match kind {
        PlayoutType::Play => "Play",
        PlayoutType::Stop => "Stop",
        PlayoutType::Next => "Next",
        _ => "Exec",
    }
}

#[derive(Debug, Clone, Default)]
/// The Shotbox: copies of rundown items to fire on their own.
pub struct Shotbox {
    /// The copies, in order.
    pub rows: Vec<ShotItem>,
}

impl Shotbox {
    /// An empty Shotbox.
    pub fn new() -> Self {
        Self::default()
    }

    /// The Shotbox saved in `config`.
    pub fn load(config: &dyn ConfigStore, factory: &dyn ItemFactory) -> Self {
        let mut shotbox = Self::new();
        let xml = config.get(SETTING);
        if xml.trim().is_empty() {
            return shotbox;
        }
        let counts = shotbox.add_from_rundown_xml(&xml, factory);
        if counts.added != counts.offered {
            log::warn!(
                "Shotbox: {} of {} stored items could not be rebuilt",
                counts.offered - counts.added,
                counts.offered
            );
        }
        shotbox
    }

    /// Saves the Shotbox to `config`.
    pub fn save(&self, config: &mut dyn ConfigStore, factory: &dyn ItemFactory) {
        let items: Vec<StoredItem> = self
            .rows
            .iter()
            .map(|row| {
                if let Some(element) = factory.write_item(row) {
                    return StoredItem::Element(element);
                }
                let d = &row.data;
                let mut xml = vec![
                    ("type".to_string(), d.item_type.clone()),
                    ("devicename".to_string(), d.device_name.clone()),
                    ("label".to_string(), d.label.clone()),
                    ("name".to_string(), d.name.clone()),
                ];
                xml.extend(factory.write_properties(row));
                StoredItem::Fields(xml)
            })
            .collect();
        config.set(SETTING, &write_stored_items(&items));
    }

    fn append(&mut self, item: ShotItem) -> bool {
        if rules::room(self.rows.len() as i32) == 0 {
            return false;
        }
        self.rows.push(item);
        true
    }

    /// Copies from rundown XML (`<items><item>...</item></items>`), as many as fit.
    pub fn add_from_rundown_xml(&mut self, xml: &str, factory: &dyn ItemFactory) -> DropCounts {
        let mut c = DropCounts::default();
        // boost::property_tree::read_xml, as the panel reads it.
        let pt = match ptree::read_xml(xml) {
            Ok(pt) => pt,
            Err(e) => {
                log::warn!("Shotbox: could not read items: {e}");
                return c;
            }
        };
        let Some(items) = pt.child("items") else {
            return c;
        };
        for (key, value) in &items.children {
            if key != "item" {
                continue;
            }
            let item: ItemXml = value
                .children
                .iter()
                .map(|(name, child)| (name.clone(), child.data.clone()))
                .collect();
            c.offered += 1;
            let kind = field(&item, "type").to_string();
            if !rules::accepts(&kind) {
                c.refused += 1;
                continue;
            }
            if rules::room(self.rows.len() as i32) == 0 {
                continue;
            }
            let entry = LibraryEntry {
                label: field(&item, "label").into(),
                name: field(&item, "name").into(),
                device_name: field(&item, "devicename").into(),
                item_type: kind,
                ..Default::default()
            };
            let Some(mut copy) = factory.create(&entry) else {
                continue;
            };
            if let Err(e) = factory.read_item(&mut copy, &item, value) {
                log::warn!("Shotbox: skipped an item that could not be read: {e}");
                continue;
            }
            if self.append(copy) {
                c.added += 1;
            }
        }
        c
    }

    /// Copies from the Library's own drag format: entries separated by ";",
    /// fields by ",,". They get the channel and layer a drop into a rundown
    /// would.
    pub fn add_from_library_drag(
        &mut self,
        data: &str,
        factory: &dyn ItemFactory,
        drop_channel: i32,
        drop_layer: i32,
    ) -> DropCounts {
        let mut c = DropCounts::default();
        const TREES: [&str; 5] = [
            "<treeWidgetVideo>",
            "<treeWidgetTool>",
            "<treeWidgetTemplate>",
            "<treeWidgetImage>",
            "<treeWidgetAudio>",
        ];
        if !TREES.iter().any(|t| data.starts_with(t)) {
            return c;
        }
        for entry in data.split(';') {
            let f: Vec<&str> = entry.split(",,").collect();
            if f.len() < 8 {
                continue;
            }
            c.offered += 1;
            let library = LibraryEntry {
                id: crate::rules::qt::to_int(f[2]),
                label: f[3].into(),
                name: f[1].into(),
                device_name: f[4].into(),
                item_type: f[5].into(),
                thumbnail_id: crate::rules::qt::to_int(f[6]),
                timecode: f[7].into(),
            };
            if !rules::accepts(&library.item_type) {
                c.refused += 1;
                continue;
            }
            if rules::room(self.rows.len() as i32) == 0 {
                continue;
            }
            let Some(mut copy) = factory.create(&library) else {
                continue;
            };
            factory.place(&mut copy, drop_channel, drop_layer);
            if self.append(copy) {
                c.added += 1;
            }
        }
        c
    }

    /// A drop of rundown items or Library entries onto the panel. Saves when
    /// anything went in and says what did not.
    #[allow(clippy::too_many_arguments)]
    pub fn drop_items(
        &mut self,
        rundown_xml: Option<&str>,
        library_drag: Option<&str>,
        factory: &dyn ItemFactory,
        drop_channel: i32,
        drop_layer: i32,
        config: &mut dyn ConfigStore,
        events: &mut Vec<OpsEvent>,
    ) {
        let c = if let Some(xml) = rundown_xml {
            if xml.contains("<items>") {
                self.add_from_rundown_xml(xml, factory)
            } else {
                DropCounts::default()
            }
        } else if let Some(data) = library_drag {
            self.add_from_library_drag(data, factory, drop_channel, drop_layer)
        } else {
            DropCounts::default()
        };
        if c.added > 0 {
            self.save(config, factory);
        }
        let notice = rules::drop_notice(c.offered, c.added, c.refused);
        if !notice.is_empty() {
            events.push(status(notice, 4000));
        }
    }

    /// Removes row `index`, stopping its delayed commands, and saves.
    pub fn remove_row(
        &mut self,
        index: usize,
        playout: &mut dyn ShotPlayout,
        config: &mut dyn ConfigStore,
        factory: &dyn ItemFactory,
    ) {
        if index >= self.rows.len() {
            return;
        }
        let mut row = self.rows.remove(index);
        playout.clear_delayed_commands(&mut row);
        self.save(config, factory);
    }

    /// Moves a row and saves.
    pub fn move_row(
        &mut self,
        from: usize,
        to: usize,
        config: &mut dyn ConfigStore,
        factory: &dyn ItemFactory,
    ) {
        let target = rules::move_target(from as i32, to as i32, self.rows.len() as i32);
        if target < 0 {
            return;
        }
        let row = self.rows.remove(from);
        self.rows.insert(target as usize, row);
        self.save(config, factory);
    }

    /// The question Clear asks first, or `None` when there is nothing to clear.
    pub fn clear_question(&self) -> Option<&'static str> {
        (!self.rows.is_empty()).then_some(
            "Remove every item from the Shotbox?\n\nThe items in your rundowns are not affected.",
        )
    }

    /// Removes every row and saves.
    pub fn clear(
        &mut self,
        playout: &mut dyn ShotPlayout,
        config: &mut dyn ConfigStore,
        factory: &dyn ItemFactory,
    ) {
        if self.rows.is_empty() {
            return;
        }
        while let Some(mut row) = self.rows.pop() {
            playout.clear_delayed_commands(&mut row);
        }
        self.save(config, factory);
    }

    /// Whether the press asks for preview: preview mode, or the configured
    /// modifier held (`PreviewModifier`: Shift, Ctrl or Alt).
    pub fn preview_requested(
        preview_mode: bool,
        config: &dyn ConfigStore,
        shift: bool,
        ctrl: bool,
        alt: bool,
    ) -> bool {
        if preview_mode {
            return true;
        }
        match config.get("PreviewModifier").as_str() {
            "Shift" => shift,
            "Ctrl" => ctrl,
            "Alt" => alt,
            _ => false,
        }
    }

    /// Play, Stop or Next on a row - with the checks the rundown makes before
    /// it fires an item.
    pub fn fire(
        &mut self,
        index: usize,
        kind: PlayoutType,
        preview: bool,
        devices: &dyn Devices,
        playout: &mut dyn ShotPlayout,
        events: &mut Vec<OpsEvent>,
    ) {
        let Some(row) = self.rows.get_mut(index) else {
            return;
        };
        let label = label_of(&row.data);
        let device_name = row.data.device_name.clone();
        if row.data.disabled {
            events.push(status(format!("{label} is disabled"), 3000));
            return;
        }
        // Preview sends it to the server's preview channel; otherwise any
        // override left from an earlier preview goes.
        let model = devices.model(&device_name);
        let preview_channel = match &model {
            Some(m) if preview && m.preview_channel > 0 => Some(m.preview_channel),
            _ => None,
        };
        row.data.channel = preview_channel.unwrap_or(row.data.base_channel);
        if let Some(shot) = row.row.as_deref_mut() {
            let base = shot.command.base_mut();
            match preview_channel {
                Some(channel) => base.set_channel_override(channel),
                None => base.clear_channel_override(),
            }
        }
        let channel = row.data.channel;
        let layer = row.data.videolayer;
        if devices.is_channel_locked(&device_name, channel) {
            events.push(OpsEvent::Status {
                text: format!("Channel {channel} is locked on {device_name}"),
                timeout_ms: 3000,
                highlight: true,
            });
            return;
        }
        // A movie set to autoplay is started with PLAY rather than LOADBG AUTO,
        // which does not start on an empty layer.
        let execute = if kind == PlayoutType::Play
            && row.data.kind == crate::host::CommandKind::Movie
            && row.data.auto_play
        {
            PlayoutType::Next
        } else {
            kind
        };
        playout.execute(row, execute);
        events.push(OpsEvent::PlayoutAction {
            action: format!("{} (Shotbox)", action_name(kind)),
            label: label.clone(),
            device: device_name.clone(),
            channel,
            layer,
        });
        // The Activity panel - but not for media the server does not have,
        // which would leave a row there that nothing clears.
        let item_type = row.data.item_type.clone();
        let active = kind == PlayoutType::Play;
        let known = !(active && is_media_type(&item_type))
            || model
                .as_ref()
                .is_some_and(|m| devices.library_has(&row.data.name, m.id));
        if kind != PlayoutType::Next && known {
            events.push(OpsEvent::ChannelActivity {
                channel,
                layer,
                label,
                item_type,
                active,
            });
        }
        if kind == PlayoutType::Play {
            row.playing = true;
        } else if kind == PlayoutType::Stop {
            row.playing = false;
        }
    }
}

/// A factory that copies what it is given, for tests and the example.
#[derive(Debug, Default)]
pub struct PlainFactory;

impl ItemFactory for PlainFactory {
    fn create(&self, e: &LibraryEntry) -> Option<ShotItem> {
        let kind = if e.item_type == "MOVIE" {
            crate::host::CommandKind::Movie
        } else {
            crate::host::CommandKind::Other
        };
        Some(ShotItem {
            data: ItemData {
                kind,
                item_type: e.item_type.clone(),
                label: e.label.clone(),
                name: e.name.clone(),
                device_name: e.device_name.clone(),
                ..Default::default()
            },
            properties: Vec::new(),
            row: None,
            playing: false,
        })
    }
    fn read_properties(&self, item: &mut ShotItem, xml: &ItemXml) -> Result<(), String> {
        item.properties = xml.iter().skip(4).cloned().collect();
        for (k, v) in &item.properties {
            match k.as_str() {
                "channel" => {
                    item.data.channel = v.parse().map_err(|_| format!("bad channel {v}"))?;
                    item.data.base_channel = item.data.channel;
                }
                "videolayer" => {
                    item.data.videolayer = v.parse().map_err(|_| format!("bad layer {v}"))?
                }
                "autoplay" => item.data.auto_play = v == "true",
                "disabled" => item.data.disabled = v == "true",
                _ => {}
            }
        }
        Ok(())
    }
}

/// The client's own factory: `RundownItemFactory::createWidget` and the
/// row's `readProperties`/`writeProperties`, so each copy keeps the command
/// a rundown row of that type would have, with every setting.
#[derive(Debug, Default, Clone, Copy)]
pub struct CommandFactory {
    /// What the widget constructors read from the settings.
    pub settings: FactorySettings,
}

impl CommandFactory {
    /// With the settings read through `config`.
    pub fn from_config(config: &dyn ConfigStore) -> Self {
        CommandFactory {
            settings: FactorySettings::from_config(|name| config.get(name)),
        }
    }
}

/// What the panel and its checks read, taken from the row.
pub fn data_of(row: &Row) -> ItemData {
    use crate::host::CommandKind;
    let base = row.command.base();
    let kind = match &row.command {
        Command::Movie(_) => CommandKind::Movie,
        Command::Template(_) => CommandKind::Template,
        Command::Html(_) => CommandKind::Html,
        Command::Custom(_) => CommandKind::Custom,
        Command::Shell(_) => CommandKind::Shell,
        Command::Group(_) => CommandKind::Group,
        Command::Separator(_) => CommandKind::Separator,
        _ => CommandKind::Other,
    };
    ItemData {
        kind,
        item_type: row.item_type.clone(),
        label: row.label.clone(),
        name: row.name.clone(),
        device_name: row.device_name.clone(),
        channel: base.channel(),
        base_channel: base.base_channel(),
        videolayer: base.videolayer(),
        disabled: base.disabled(),
        color: row.color.clone(),
        auto_play: match &row.command {
            Command::Movie(movie) => movie.auto_play(),
            _ => false,
        },
        ..ItemData::default()
    }
}

fn shot_of(row: Row) -> ShotItem {
    ShotItem {
        data: data_of(&row),
        properties: Vec::new(),
        row: Some(Box::new(row)),
        playing: false,
    }
}

impl ItemFactory for CommandFactory {
    fn create(&self, entry: &LibraryEntry) -> Option<ShotItem> {
        let library = LibraryItem {
            item_type: entry.item_type.clone(),
            device_name: entry.device_name.clone(),
            label: entry.label.clone(),
            name: entry.name.clone(),
            timecode: entry.timecode.clone(),
        };
        item_factory::create(&library, self.settings).map(shot_of)
    }

    fn read_properties(&self, item: &mut ShotItem, xml: &ItemXml) -> Result<(), String> {
        let mut pt = Ptree::new();
        for (name, value) in xml {
            pt.children.push((
                name.clone(),
                Ptree {
                    data: value.clone(),
                    children: Vec::new(),
                },
            ));
        }
        self.read_item(item, xml, &pt)
    }

    fn read_item(&self, item: &mut ShotItem, _xml: &ItemXml, pt: &Ptree) -> Result<(), String> {
        let Some(row) = item.row.as_deref_mut() else {
            return Err("the copy has no command".into());
        };
        // getCommand()->readProperties(pt), then the widget's: its colour
        // and, for a movie, its timecode.
        row.command.read_properties(pt).map_err(|e| e.to_string())?;
        row.command.take_signals();
        if row.item_type == caspar_common::global::rundown::MOVIE {
            row.color = pt.get_str(
                "color",
                caspar_common::global::color::DEFAULT_TRANSPARENT_COLOR,
            );
            row.timecode = pt.get_str("timecode", "");
        } else if pt.count("color") > 0 {
            row.color = pt.try_str("color").map_err(|e| e.to_string())?;
        }
        item.data = data_of(row);
        Ok(())
    }

    fn place(&self, item: &mut ShotItem, channel: i32, videolayer: i32) {
        let Some(row) = item.row.as_deref_mut() else {
            return;
        };
        let base = row.command.base_mut();
        base.set_channel(channel);
        base.set_videolayer(videolayer);
        row.command.take_signals();
        item.data = data_of(row);
    }

    fn write_item(&self, item: &ShotItem) -> Option<String> {
        let row = item.row.as_deref()?;
        let mut writer = XmlWriter::to_string_target();
        row.write(&mut writer);
        Some(writer.into_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::{DeviceInfo, MemoryConfig};
    use crate::mock::MockDevices;

    #[derive(Default)]
    struct Recorder(Vec<(String, PlayoutType, i32)>);
    impl ShotPlayout for Recorder {
        fn execute(&mut self, item: &mut ShotItem, kind: PlayoutType) {
            self.0
                .push((item.data.name.clone(), kind, item.data.channel));
        }
    }

    fn xml(items: &[(&str, &str)]) -> String {
        write_items_envelope(
            &items
                .iter()
                .map(|(t, n)| {
                    vec![
                        ("type".into(), t.to_string()),
                        ("devicename".into(), "Main".into()),
                        ("label".into(), String::new()),
                        ("name".into(), n.to_string()),
                        ("channel".into(), "1".into()),
                        ("videolayer".into(), "20".into()),
                    ]
                })
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn drops_fill_to_eight_refuse_groups_and_round_trip() {
        let mut s = Shotbox::new();
        let mut config = MemoryConfig::default();
        let mut ev = Vec::new();
        let doc = xml(&[("MOVIE", "A"), ("GROUP", "G"), ("STILL", "B")]);
        s.drop_items(Some(&doc), None, &PlainFactory, 1, 10, &mut config, &mut ev);
        assert_eq!(s.rows.len(), 2);
        assert_eq!(
            ev,
            vec![status("A group or gateway cannot go in the Shotbox", 4000)]
        );
        assert_eq!(config.get(SETTING), xml(&[("MOVIE", "A"), ("STILL", "B")]));

        let library = "<treeWidgetVideo>,,C,,7,,,,Main,,MOVIE,,0,,00:00:01:00;x,,D,,8,,lab,,Main,,MOVIE,,0,,t;\
             x,,E,,8,,,,Main,,MOVIE,,0,,t;x,,F,,8,,,,Main,,MOVIE,,0,,t;x,,G,,8,,,,Main,,MOVIE,,0,,t;\
             x,,H,,8,,,,Main,,MOVIE,,0,,t;x,,I,,8,,,,Main,,MOVIE,,0,,t;x,,J,,8,,,,Main,,MOVIE,,0,,t";
        ev.clear();
        s.drop_items(
            None,
            Some(library),
            &PlainFactory,
            3,
            30,
            &mut config,
            &mut ev,
        );
        assert_eq!(s.rows.len(), 8);
        assert_eq!(s.rows[2].data.channel, 3);
        assert_eq!(s.rows[3].data.label, "lab");
        assert_eq!(
            ev,
            vec![status(
                "The Shotbox holds 8 items, so 2 were not added",
                4000
            )]
        );

        let back = Shotbox::load(&config, &PlainFactory);
        assert_eq!(back.rows.len(), 8);
        assert_eq!(back.rows[0].data.videolayer, 20);
        assert_eq!(back.rows[0].data.name, "A");
    }

    #[test]
    fn moves_removes_and_clears() {
        let mut s = Shotbox::new();
        let mut config = MemoryConfig::default();
        s.add_from_rundown_xml(
            &xml(&[("MOVIE", "A"), ("MOVIE", "B"), ("MOVIE", "C")]),
            &PlainFactory,
        );
        s.move_row(0, 9, &mut config, &PlainFactory);
        let names = |s: &Shotbox| {
            s.rows
                .iter()
                .map(|r| r.data.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&s), ["B", "C", "A"]);
        s.move_row(1, 1, &mut config, &PlainFactory);
        assert_eq!(names(&s), ["B", "C", "A"]);
        let mut rec = Recorder::default();
        s.remove_row(0, &mut rec, &mut config, &PlainFactory);
        assert_eq!(names(&s), ["C", "A"]);
        assert!(s.clear_question().is_some());
        s.clear(&mut rec, &mut config, &PlainFactory);
        assert!(s.rows.is_empty() && s.clear_question().is_none());
        assert_eq!(config.get(SETTING), "<?xml version=\"1.0\"?><items/>\n");
    }

    #[test]
    fn fires_with_the_rundowns_checks() {
        let mut s = Shotbox::new();
        s.add_from_rundown_xml(&xml(&[("MOVIE", "A"), ("MOVIE", "B")]), &PlainFactory);
        s.rows[1].data.auto_play = true;
        let mut devices = MockDevices::default();
        devices.devices.push(DeviceInfo {
            id: 4,
            name: "Main".into(),
            address: "h".into(),
            preview_channel: 9,
            ..Default::default()
        });
        devices.library.insert("h".into(), vec!["A".into()]);
        let mut rec = Recorder::default();
        let mut ev = Vec::new();

        s.fire(0, PlayoutType::Play, false, &devices, &mut rec, &mut ev);
        assert_eq!(rec.0, [("A".to_string(), PlayoutType::Play, 1)]);
        assert!(s.rows[0].playing);
        assert_eq!(
            ev,
            vec![
                OpsEvent::PlayoutAction {
                    action: "Play (Shotbox)".into(),
                    label: "A".into(),
                    device: "Main".into(),
                    channel: 1,
                    layer: 20
                },
                OpsEvent::ChannelActivity {
                    channel: 1,
                    layer: 20,
                    label: "A".into(),
                    item_type: "MOVIE".into(),
                    active: true
                },
            ]
        );
        ev.clear();
        // An autoplay movie starts with Next; not in the Library, so no Activity row.
        s.fire(1, PlayoutType::Play, true, &devices, &mut rec, &mut ev);
        assert_eq!(rec.0[1], ("B".to_string(), PlayoutType::Next, 9));
        assert_eq!(ev.len(), 1);

        devices.locked.insert(("Main".into(), 1));
        ev.clear();
        s.fire(0, PlayoutType::Stop, false, &devices, &mut rec, &mut ev);
        assert_eq!(
            ev,
            vec![OpsEvent::Status {
                text: "Channel 1 is locked on Main".into(),
                timeout_ms: 3000,
                highlight: true
            }]
        );
        assert!(s.rows[0].playing);
        s.rows[0].data.disabled = true;
        ev.clear();
        s.fire(0, PlayoutType::Play, false, &devices, &mut rec, &mut ev);
        assert_eq!(ev, vec![status("A is disabled", 3000)]);

        let mut config = MemoryConfig::default();
        assert!(!Shotbox::preview_requested(
            false, &config, true, false, false
        ));
        config.set("PreviewModifier", "Shift");
        assert!(Shotbox::preview_requested(
            false, &config, true, false, false
        ));
        assert!(Shotbox::preview_requested(
            true, &config, false, false, false
        ));
    }
}
