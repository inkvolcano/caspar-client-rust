//! What the show operations read and change in the rest of the client.
//!
//! Where a merged crate has the same type it is used here directly:
//! servers are `caspar_db::DeviceModel`, template fields
//! `caspar_db::KeyValueModel`, actions `caspar_common::playout::PlayoutType`,
//! and [`ConfigStore`] is implemented for `caspar_db::Database`. The traits
//! that remain ([`Rundown`], [`Devices`], [`TriggerBankSource`],
//! [`MissingMedia`], [`Sheets`]) are the narrow views these features need of
//! the open rundowns and the running client; caspar-ui implements them over
//! the shell's rundown, `caspar_core::DeviceManager` and the database
//! (`caspar_ui::host::ops`).

use std::collections::HashMap;

/// The Configuration table:
/// `DatabaseManager::getConfigurationByName(name).getValue()` and
/// `updateConfiguration(ConfigurationModel(0, name, value))`. A missing name
/// reads as the empty string, as the original's does.
pub trait ConfigStore {
    /// The value of `name`; empty when unset.
    fn get(&self, name: &str) -> String;
    /// Sets `name` to `value`.
    fn set(&mut self, name: &str, value: &str);
}

/// A configuration held in memory, for tests, examples and a first start.
#[derive(Debug, Clone, Default)]
pub struct MemoryConfig(pub HashMap<String, String>);

impl ConfigStore for MemoryConfig {
    fn get(&self, name: &str) -> String {
        self.0.get(name).cloned().unwrap_or_default()
    }
    fn set(&mut self, name: &str, value: &str) {
        self.0.insert(name.to_string(), value.to_string());
    }
}

/// The client's own settings: `getConfigurationByName` / `updateConfiguration`.
impl ConfigStore for caspar_db::Database {
    fn get(&self, name: &str) -> String {
        self.get_configuration_by_name(name).value
    }
    fn set(&mut self, name: &str, value: &str) {
        self.update_configuration(&caspar_db::ConfigurationModel::new(0, name, value));
    }
}

impl ConfigStore for std::sync::Arc<caspar_db::Database> {
    fn get(&self, name: &str) -> String {
        self.get_configuration_by_name(name).value
    }
    fn set(&mut self, name: &str, value: &str) {
        self.update_configuration(&caspar_db::ConfigurationModel::new(0, name, value));
    }
}

impl<T: ConfigStore + ?Sized> ConfigStore for &mut T {
    fn get(&self, name: &str) -> String {
        (**self).get(name)
    }
    fn set(&mut self, name: &str, value: &str) {
        (**self).set(name, value)
    }
}

/// One server: the database's `DeviceModel`.
pub use caspar_db::DeviceModel as DeviceInfo;

/// `DeviceManager` and the Library tables, as these features read them
/// (caspar-ui implements it over `caspar_core::DeviceManager` and
/// `caspar_db::Database`).
pub trait Devices {
    /// Every server set up, in the database's order.
    fn models(&self) -> Vec<DeviceInfo>;
    /// The server called `name`.
    fn model(&self, name: &str) -> Option<DeviceInfo> {
        self.models().into_iter().find(|d| d.name == name)
    }
    /// Whether server `name` is connected.
    fn is_connected(&self, name: &str) -> bool;
    /// Whether `channel` on server `name` is locked.
    fn is_channel_locked(&self, name: &str, channel: i32) -> bool;
    /// `getLibraryMediaByDeviceAddress(address)`: the media names the Library
    /// holds for that server.
    fn library_names(&self, address: &str) -> Vec<String>;
    /// `!getLibraryByNameAndDeviceId(name, id).isEmpty()`.
    fn library_has(&self, name: &str, device_id: i32) -> bool {
        let Some(device) = self.models().into_iter().find(|d| d.id == device_id) else {
            return false;
        };
        self.library_names(&device.address)
            .iter()
            .any(|n| n == name)
    }
}

/// `Playout::PlayoutType`: the actions these features ask an item to perform.
pub use caspar_common::playout::PlayoutType;

/// What the original posted through EventManager. The event bus (item 12)
/// delivers them; here they are collected and handed back to the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpsEvent {
    /// `fireStatusbarEvent(StatusbarEvent(text, timeout, highlight))`.
    Status {
        /// The message.
        text: String,
        /// How long it shows, in milliseconds; 0 keeps it.
        timeout_ms: u32,
        /// Whether it is highlighted.
        highlight: bool,
    },
    /// `fireOpenRundownEvent(OpenRundownEvent(path))`.
    OpenRundown {
        /// The rundown file.
        path: String,
    },
    /// `fireExecuteRundownItemEvent(ExecuteRundownItemEvent(type, item))`.
    ExecuteItem {
        /// What to do.
        kind: PlayoutType,
        /// The item.
        item: ItemId,
    },
    /// `emit playoutAction(action, label, device, channel, layer)`.
    PlayoutAction {
        /// What was done.
        action: String,
        /// The item's label.
        label: String,
        /// The server's name.
        device: String,
        /// The channel.
        channel: i32,
        /// The video layer.
        layer: i32,
    },
    /// `fireChannelActivityEvent(ChannelActivityEvent(channel, layer, label, type, active))`.
    ChannelActivity {
        /// The channel.
        channel: i32,
        /// The video layer.
        layer: i32,
        /// The item's label.
        label: String,
        /// The item type.
        item_type: String,
        /// Played (true) or taken off.
        active: bool,
    },
    /// An invoke button: `setPendingInvokeOverride(function)` then execute
    /// Invoke on the item that owns it.
    InvokeItem {
        /// The item.
        item: ItemId,
        /// The function to invoke.
        function: String,
    },
    /// `fireRundownItemSelectedEvent`, after a replace changed the item on show.
    ItemReselected {
        /// The item.
        item: ItemId,
    },
}

/// A status bar message, not highlighted.
pub fn status(text: impl Into<String>, timeout_ms: u32) -> OpsEvent {
    OpsEvent::Status {
        text: text.into(),
        timeout_ms,
        highlight: false,
    }
}

/// A row of a rundown. Stable for as long as the row exists
/// (the original's `QTreeWidgetItem*`).
pub type ItemId = u64;

/// `Rundown::DEFAULT_NAME`: what an unsaved rundown is called.
pub const DEFAULT_RUNDOWN_NAME: &str = "New Rundown";

/// A template field: the database's `KeyValueModel`.
pub use caspar_db::KeyValueModel as KeyValue;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
/// A template item's data.
pub struct TemplateData {
    /// The template.
    pub template_name: String,
    /// Its fields.
    pub fields: Vec<KeyValue>,
    /// Its invoke function names.
    pub invokes: Vec<String>,
    /// Their button labels.
    pub invoke_labels: Vec<String>,
}

/// A custom command item's eleven AMCP lines, in the Inspector's order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustomCommands {
    /// Stop.
    pub stop: String,
    /// Play.
    pub play: String,
    /// Load.
    pub load: String,
    /// Pause.
    pub pause: String,
    /// Next.
    pub next: String,
    /// Update.
    pub update: String,
    /// Invoke.
    pub invoke: String,
    /// Preview.
    pub preview: String,
    /// Clear.
    pub clear: String,
    /// Clear Videolayer.
    pub clear_videolayer: String,
    /// Clear Channel.
    pub clear_channel: String,
}

impl CustomCommands {
    /// The lines by the name the Inspector gives them, for find and replace.
    pub fn lines_mut(&mut self) -> [(&'static str, &mut String); 11] {
        [
            ("Stop", &mut self.stop),
            ("Play", &mut self.play),
            ("Load", &mut self.load),
            ("Pause", &mut self.pause),
            ("Next", &mut self.next),
            ("Update", &mut self.update),
            ("Invoke", &mut self.invoke),
            ("Preview", &mut self.preview),
            ("Clear", &mut self.clear),
            ("Clear Videolayer", &mut self.clear_videolayer),
            ("Clear Channel", &mut self.clear_channel),
        ]
    }
    /// The lines by the name the Inspector gives them.
    pub fn lines(&self) -> [(&'static str, &String); 11] {
        [
            ("Stop", &self.stop),
            ("Play", &self.play),
            ("Load", &self.load),
            ("Pause", &self.pause),
            ("Next", &self.next),
            ("Update", &self.update),
            ("Invoke", &self.invoke),
            ("Preview", &self.preview),
            ("Clear", &self.clear),
            ("Clear Videolayer", &self.clear_videolayer),
            ("Clear Channel", &self.clear_channel),
        ]
    }
}

/// A group's watch-folder settings (GroupCommand, build 317).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WatchSettings {
    /// Whether the watch is on.
    pub enabled: bool,
    /// The server whose media folder is watched.
    pub server: String,
    /// The folder, inside the media folder.
    pub folder: String,
    /// The channel new items play on.
    pub channel: i32,
    /// The layer new items play on.
    pub layer: i32,
    /// What the group has had, in capitals.
    pub seen: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
/// A group item's own settings.
pub struct GroupData {
    /// Treat as Shotbox.
    pub treat_as_shotbox: bool,
    /// Treat as Dropdown.
    pub treat_as_dropdown: bool,
    /// The dropdown's chosen entry.
    pub dropdown_index: i32,
    /// The watch folder.
    pub watch: WatchSettings,
}

/// The Simple Mode properties every command carries, persisted with the item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimpleModeProps {
    /// Shown as a button.
    pub show: bool,
    /// -1: never placed.
    pub slot: i32,
    /// Width in grid columns.
    pub width: i32,
    /// 0: auto.
    pub height: i32,
    /// 0: the default size.
    pub label_size: i32,
    /// An icon glyph shown above the label.
    pub icon: String,
    /// A Next button is shown on the key.
    pub next_button: bool,
    /// "Show invokes on group button".
    pub group_invokes: bool,
}

impl Default for SimpleModeProps {
    fn default() -> Self {
        Self {
            show: false,
            slot: -1,
            width: 1,
            height: 0,
            label_size: 0,
            icon: String::new(),
            next_button: false,
            group_invokes: false,
        }
    }
}

/// What kind of command an item holds, where it changes what these features do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CommandKind {
    #[default]
    /// Anything else.
    Other,
    /// A movie.
    Movie,
    /// A template.
    Template,
    /// An HTML page.
    Html,
    /// Custom AMCP commands.
    Custom,
    /// A shell command.
    Shell,
    /// A group.
    Group,
    /// A separator.
    Separator,
}

/// One rundown item as these features see it: the `LibraryModel` and the
/// parts of its `AbstractCommand` they read or write. The shell builds it
/// from the rundown row and its command (`caspar_ui::host::ops::ShellRundown`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemData {
    /// The command kind.
    pub kind: CommandKind,
    /// LibraryModel type: MOVIE, STILL, TEMPLATE, GROUP, SEPARATOR, ...
    pub item_type: String,
    /// The label.
    pub label: String,
    /// The media or template name.
    pub name: String,
    /// The server's name.
    pub device_name: String,
    /// `getChannel()`: the base channel, or the preview override while set.
    pub channel: i32,
    /// The channel as saved.
    pub base_channel: i32,
    /// The video layer.
    pub videolayer: i32,
    /// Disabled: skipped by playout.
    pub disabled: bool,
    /// The operator's note.
    pub note: String,
    /// The "Fire at" time, empty for none.
    pub fire_at: String,
    /// The row colour.
    pub color: String,
    /// MovieCommand::getAutoPlay.
    pub auto_play: bool,
    /// For a template item.
    pub template: Option<TemplateData>,
    /// For an HTML item, its URL.
    pub html_url: Option<String>,
    /// For a custom command item.
    pub custom: Option<CustomCommands>,
    /// For a shell command item.
    pub shell_command: Option<String>,
    /// For a group.
    pub group: Option<GroupData>,
    /// Simple Mode properties.
    pub simple: SimpleModeProps,
}

impl Default for ItemData {
    fn default() -> Self {
        Self {
            kind: CommandKind::Other,
            item_type: String::new(),
            label: String::new(),
            name: String::new(),
            device_name: String::new(),
            channel: 1,
            base_channel: 1,
            videolayer: 10,
            disabled: false,
            note: String::new(),
            fire_at: String::new(),
            color: String::new(),
            auto_play: false,
            template: None,
            html_url: None,
            custom: None,
            shell_command: None,
            group: None,
            simple: SimpleModeProps::default(),
        }
    }
}

impl ItemData {
    /// The label, else the name: what most messages call an item.
    pub fn label_or_name(&self) -> &str {
        if self.label.is_empty() {
            &self.name
        } else {
            &self.label
        }
    }
    /// Whether it is a group.
    pub fn is_group(&self) -> bool {
        self.kind == CommandKind::Group
    }
}

/// A new item for a group, built from a Library entry (`LibraryModel`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LibraryEntry {
    /// The Library id.
    pub id: i32,
    /// The label.
    pub label: String,
    /// The name.
    pub name: String,
    /// The server's name.
    pub device_name: String,
    /// The media type.
    pub item_type: String,
    /// The thumbnail id.
    pub thumbnail_id: i32,
    /// The length as timecode.
    pub timecode: String,
}

/// One open rundown: `RundownTreeWidget` and its tree, as these features walk
/// and change it. caspar-ui implements it over `caspar_rundown::Rundown`.
pub trait Rundown {
    /// `getActiveRundown()`: the file path, or [`DEFAULT_RUNDOWN_NAME`].
    fn path(&self) -> String;
    /// Whether the rundown is locked.
    fn is_locked(&self) -> bool;
    /// The children of `parent`, or the top-level rows for `None`, in order.
    fn children(&self, parent: Option<ItemId>) -> Vec<ItemId>;
    /// The group `item` is in.
    fn parent(&self, item: ItemId) -> Option<ItemId>;
    /// The item's data.
    fn item(&self, item: ItemId) -> Option<&ItemData>;
    /// Whether any row may have a "Fire at" time: `false` spares the walk
    /// over all of them each second.
    fn may_fire_at_a_time(&self) -> bool {
        true
    }
    /// The item's data, to change.
    fn item_mut(&mut self, item: ItemId) -> Option<&mut ItemData>;
    /// The selected row.
    fn current(&self) -> Option<ItemId>;
    /// Selects `item`.
    fn set_current(&mut self, item: Option<ItemId>);
    /// A label change made through the item's own handler, so every item type
    /// redraws it as it does from the Inspector.
    fn set_label(&mut self, item: ItemId, label: &str) {
        if let Some(data) = self.item_mut(item) {
            data.label = label.to_string();
        }
    }
    /// `UndoScope`: everything between begin and end is one undo step.
    fn begin_undo(&mut self, text: &str);
    /// Closes the undo step.
    fn end_undo(&mut self);
    /// `executeCommand(type, KeyPress, item, allowPreviewRedirect)`.
    fn execute(&mut self, item: ItemId, kind: PlayoutType, allow_preview_redirect: bool);
    /// `appendToGroup`: a new item at the end of a group, quietly (no undo
    /// step, no selection change).
    fn append_to_group(
        &mut self,
        group: ItemId,
        entry: &LibraryEntry,
        channel: i32,
        layer: i32,
    ) -> bool;
    /// After a batch of appends: tidy up once.
    fn finish_appending(&mut self) {}
    /// Runs the missing-media scan again.
    fn check_missing_media(&mut self) {}
    /// `reloadRundown()`: read the file again.
    fn reload(&mut self) {}
    /// `moveCurrentItemInto(group)`: the selected item into a group.
    fn move_current_into(&mut self, _group: ItemId) -> bool {
        false
    }
    /// `moveItemOutOfGroup()`: the selected item out of its group.
    fn move_current_out_of_group(&mut self) {}

    /// Every row, depth first, parents before children (the order of the
    /// original's recursive walks).
    fn depth_first(&self) -> Vec<ItemId> {
        fn walk<R: Rundown + ?Sized>(r: &R, parent: Option<ItemId>, out: &mut Vec<ItemId>) {
            for child in r.children(parent) {
                out.push(child);
                walk(r, Some(child), out);
            }
        }
        let mut out = Vec::new();
        walk(self, None, &mut out);
        out
    }

    /// Every row, level by level (the order of the original's `pending` queue
    /// walks: TimeTriggers, ReadinessDialog).
    fn breadth_first(&self) -> Vec<ItemId> {
        let mut out = Vec::new();
        let mut pending: std::collections::VecDeque<ItemId> = self.children(None).into();
        while let Some(item) = pending.pop_front() {
            pending.extend(self.children(Some(item)));
            out.push(item);
        }
        out
    }
}

/// UndoScope's RAII as a helper: runs `f` inside one undo step.
pub fn with_undo<R: Rundown + ?Sized, T>(
    rundown: &mut R,
    text: &str,
    f: impl FnOnce(&mut R) -> T,
) -> T {
    rundown.begin_undo(text);
    let result = f(rundown);
    rundown.end_undo();
    result
}

/// `TriggerBankRegistry` as the Trigger Banks panel reads it: which item each
/// of the nine banks fires (caspar-ui reads `caspar_rundown::TriggerBanks`).
pub trait TriggerBankSource {
    /// The item and the rundown it is in, for banks 1..=9.
    fn item_for_bank(&self, bank: i32) -> Option<ItemData>;
}

/// `MissingMediaScanner`, as the readiness check asks it.
pub trait MissingMedia {
    /// Whether the scan is on.
    fn is_enabled(&self) -> bool;
    /// The rows with missing media or templates, and why.
    fn scan(&self, rundown: &dyn Rundown) -> Vec<(ItemId, String)>;
}

/// A template's sheet connection (`SheetDataResolver::connectionFor`,
/// caspar-sheets, item 21).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SheetConnection {
    /// The template declares a connection.
    pub declared: bool,
    /// The tab it reads.
    pub tab: String,
}

/// A sheet project (`SheetsProjectRegistry::projectForTemplate`, item 21).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SheetsProject {
    /// The project's name.
    pub name: String,
    /// Its spreadsheet.
    pub spreadsheet_id: String,
}

/// The Sheets subsystem as the readiness check asks it (caspar-sheets; the
/// shell implements it when Sheets is hosted).
pub trait Sheets {
    /// The template's sheet connection.
    fn connection_for(&self, device: &str, template: &str) -> SheetConnection;
    /// The project a template belongs to.
    fn project_for_template(&mut self, template: &str) -> Option<SheetsProject>;
    /// Looks for projects again.
    fn discover(&mut self);
    /// Starts a read; its answer comes back through
    /// `Readiness::sheet_answered(request_id, failure)`.
    fn fetch_rows(&mut self, project: &SheetsProject, tab: &str, request_id: &str);
}
