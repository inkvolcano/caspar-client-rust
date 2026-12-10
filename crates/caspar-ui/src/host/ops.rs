//! The show operations in the window (`caspar-ops`): the Shotbox, Trigger
//! Banks and Simple Mode panels, Find and Replace, Check Before Going Live,
//! Rundown Versions, the time triggers, the as-run log writer, the media
//! info cache, Safe Start and Keep Awake.
//!
//! [`OpsHost`] owns their state, as `MainWindow` and the singletons did in
//! the original. Each frame the window draws the panels (`panels::draw`),
//! the dialogs ([`OpsHost::windows`]) and then calls [`OpsHost::pump`].
//!
//! caspar-ops sees the rest of the client through small traits. They are
//! implemented here:
//!
//! | caspar-ops | Here |
//! |---|---|
//! | `Rundown` | [`ShellRundown`], over the shell's [`CoreRundownVm`] |
//! | `ConfigStore` | [`OpsConfig`] (the shell's settings, written to the database) |
//! | `Devices` | [`ShellDevices`], over `caspar_core::DeviceManager` and the Library tables |
//! | `TriggerBankSource` | [`ShellBanks`], over `caspar_rundown::TriggerBanks` |
//! | `MissingMedia` | [`ReadinessScan`]: the rundown's own scan of the active tab |
//! | `Sheets` | off until Sheets is hosted |
//!
//! Menu commands: Edit > Find and Replace, File > Rundown Versions, Rundown >
//! Arm Time Triggers and Check Before Going Live, View > Simple Mode and
//! Compact View.
//!
//! Items the operations fire (a Simple Mode key, a Shotbox row, a time
//! trigger) are queued as [`OpsPlayout`] for the playout wiring to take with
//! [`OpsHost::take_playout`]; the rundown's own playout engine does not run
//! in the shell yet.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use caspar_commands::Command as RowCommand;
use caspar_core::events::ChannelActivityEvent as ChannelActivity;
use caspar_core::events::Event;
use caspar_core::{DeviceManagerEvent, Subscription};
use caspar_ops::host::{
    CommandKind, ConfigStore, DeviceInfo, Devices, GroupData, ItemData, ItemId as OpsId,
    LibraryEntry, OpsEvent, PlayoutType, Rundown as OpsRundown, SheetConnection, Sheets,
    SheetsProject, SimpleModeProps, TemplateData, TriggerBankSource, WatchSettings,
};
use caspar_ops::media_info_client::MediaInfoClient;
use caspar_ops::rundown_versions::{RundownVersions, NOT_SAVED};
use caspar_ops::shotbox::{CommandFactory, ShotItem, ShotPlayout, Shotbox};
use caspar_ops::time_triggers::TimeTriggers;
use caspar_ops::trigger_banks::TriggerBanks;
use caspar_ops::ui::dialogs::{FindReplaceWindow, ReadinessWindow, RundownVersionsWindow};
use caspar_ops::ui::shotbox::{ShotboxContext, ShotboxPanel};
use caspar_ops::ui::simple_mode::{SimpleModeContext, SimpleModePanel};
use caspar_ops::ui::trigger_banks::TriggerBanksPanel;
use caspar_ops::{as_run_writer::AsRunWriter, keep_awake, safe_start};
use caspar_rundown::{ItemId, Rundown, RundownCommand};
use caspar_rundown_tabs::TabId;
use chrono::{DateTime, Local};
use eframe::egui;

use super::triggers::WatchFolderPoller;
use crate::config::Config;
use crate::host::missing_media::ReadinessScan;
use crate::hosted::HostedPanels;
use crate::menu::Command;
use crate::rundown_vm::CoreRundownVm;
use crate::services::Services;
use crate::shell::{Shell, StatusMessage};

/// The commands this module runs.
pub const COMMANDS: [Command; 6] = [
    Command::FindAndReplace,
    Command::RundownVersions,
    Command::ArmTimeTriggers,
    Command::CheckBeforeGoingLive,
    Command::SimpleMode,
    Command::CompactView,
];

/// Something an operation fired, for the playout wiring to execute.
#[derive(Debug, Clone, PartialEq)]
pub enum OpsPlayout {
    /// `executeCommand(kind, KeyPress, item, allowPreviewRedirect)` on a
    /// rundown row (Simple Mode, time triggers).
    Item {
        /// The row.
        item: ItemId,
        /// What to do.
        kind: PlayoutType,
        /// Whether a Preview may go to the preview channel instead.
        allow_preview_redirect: bool,
    },
    /// An invoke button: `setPendingInvokeOverride(function)`, then Invoke.
    Invoke {
        /// The item.
        item: ItemId,
        /// The function to invoke.
        function: String,
    },
    /// A Shotbox row's copy of an item.
    Shot {
        /// The item.
        data: Box<ItemData>,
        /// The copy's row, its channel override set: what plays.
        row: Option<Box<caspar_commands::rundown_xml::ItemData>>,
        /// What to do.
        kind: PlayoutType,
    },
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

/// The shell's settings as caspar-ops reads and writes them. Writes go to
/// the shell's config now and into `writes` for the window to put in the
/// database, as the panels' own settings do.
pub struct OpsConfig<'a> {
    /// The configuration rows.
    pub config: &'a mut Config,
    /// Writes made, as (key, value).
    pub writes: &'a mut Vec<(String, String)>,
}

impl ConfigStore for OpsConfig<'_> {
    fn get(&self, name: &str) -> String {
        self.config.get(name).to_string()
    }
    fn set(&mut self, name: &str, value: &str) {
        self.config.set(name, value);
        self.writes.push((name.to_string(), value.to_string()));
    }
}

/// Read-only use (start-up); a `set` changes only the shell's copy.
impl ConfigStore for Config {
    fn get(&self, name: &str) -> String {
        Config::get(self, name).to_string()
    }
    fn set(&mut self, name: &str, value: &str) {
        Config::set(self, name, value);
    }
}

// ---------------------------------------------------------------------------
// Servers
// ---------------------------------------------------------------------------

/// The servers and the Library as caspar-ops reads them: the running
/// client's, or none without a database.
#[derive(Clone, Copy)]
pub struct ShellDevices<'a>(pub Option<&'a Services>);

impl Devices for ShellDevices<'_> {
    fn models(&self) -> Vec<DeviceInfo> {
        self.0
            .map(|s| CoreDevices(&s.core).models())
            .unwrap_or_default()
    }
    fn model(&self, name: &str) -> Option<DeviceInfo> {
        CoreDevices(&self.0?.core).model(name)
    }
    fn is_connected(&self, name: &str) -> bool {
        self.0
            .is_some_and(|s| CoreDevices(&s.core).is_connected(name))
    }
    fn is_channel_locked(&self, name: &str, channel: i32) -> bool {
        self.0
            .is_some_and(|s| CoreDevices(&s.core).is_channel_locked(name, channel))
    }
    fn library_names(&self, address: &str) -> Vec<String> {
        self.0
            .map(|s| CoreDevices(&s.core).library_names(address))
            .unwrap_or_default()
    }
}

/// The servers and the Library of a running client core: its device
/// manager (servers, connections, channel locks) and its database.
#[derive(Clone, Copy)]
pub struct CoreDevices<'a>(pub &'a caspar_core::ClientCore);

impl Devices for CoreDevices<'_> {
    fn models(&self) -> Vec<DeviceInfo> {
        self.0.devices.device_models()
    }
    fn model(&self, name: &str) -> Option<DeviceInfo> {
        self.0.devices.device_model_by_name(name)
    }
    fn is_connected(&self, name: &str) -> bool {
        self.0
            .devices
            .device_by_name(name)
            .is_some_and(|d| d.is_connected())
    }
    fn is_channel_locked(&self, name: &str, channel: i32) -> bool {
        self.0.devices.is_channel_locked(name, channel)
    }
    fn library_names(&self, address: &str) -> Vec<String> {
        self.0
            .database
            .get_library_media_by_device_address(address)
            .into_iter()
            .map(|m| m.name)
            .collect()
    }
}

/// Sheets is not hosted in the shell yet: no template declares a sheet.
pub struct NoSheets;

impl Sheets for NoSheets {
    fn connection_for(&self, _: &str, _: &str) -> SheetConnection {
        SheetConnection::default()
    }
    fn project_for_template(&mut self, _: &str) -> Option<SheetsProject> {
        None
    }
    fn discover(&mut self) {}
    fn fetch_rows(&mut self, _: &SheetsProject, _: &str, _: &str) {}
}

// ---------------------------------------------------------------------------
// The rundown
// ---------------------------------------------------------------------------

/// What the rundown row does not hold yet (`BasicCommand` has no template
/// data, custom commands, watch settings or Simple Mode properties): kept
/// beside the row by its id until the commands port is joined on.
pub type Extras = HashMap<u64, ItemData>;

fn kind_of(type_name: &str) -> CommandKind {
    match type_name {
        "MOVIE" => CommandKind::Movie,
        "TEMPLATE" => CommandKind::Template,
        "HTML" => CommandKind::Html,
        "CUSTOMCOMMAND" => CommandKind::Custom,
        "SHELLCOMMAND" => CommandKind::Shell,
        "GROUP" => CommandKind::Group,
        "SEPARATOR" => CommandKind::Separator,
        _ => CommandKind::Other,
    }
}

/// A row of the active tab as caspar-ops sees it: the row and its command,
/// plus the extras.
pub fn item_data(vm: &CoreRundownVm, extras: &Extras, id: ItemId) -> ItemData {
    item_data_in(vm.rundown(), extras, id)
}

/// A row of `rundown` as caspar-ops sees it.
pub fn item_data_in(rundown: &Rundown<RowCommand>, extras: &Extras, id: ItemId) -> ItemData {
    let item = &rundown.tree().node(id).item;
    let command = &item.command;
    let mut data = extras.get(&id.raw()).cloned().unwrap_or_default();
    data.kind = kind_of(&item.type_name);
    data.item_type = item.type_name.clone();
    data.label = item.label.clone();
    data.name = item.name.clone();
    data.device_name = item.device_name.clone();
    data.channel = RundownCommand::channel(command);
    data.base_channel = command.base().base_channel();
    data.videolayer = command.base().videolayer();
    data.disabled = command.base().disabled();
    data.note = command.base().note().to_string();
    data.fire_at = command.base().fire_at().to_string();
    data.auto_play = RundownCommand::auto_play(command);
    data.color = item.color.clone();
    // What the rundown file says about the row's Simple Mode key, its time
    // trigger and its template, so a rundown opened from disk shows its keys
    // and Find and Replace reaches its field values (item 187).
    let base = command.base();
    data.fire_at = base.fire_at().to_string();
    data.simple = SimpleModeProps {
        show: base.show_in_simple_mode(),
        slot: base.simple_mode_slot(),
        width: base.simple_mode_width(),
        height: base.simple_mode_height(),
        label_size: base.simple_mode_label_size(),
        icon: base.simple_mode_icon().to_string(),
        next_button: base.simple_mode_next_button(),
        group_invokes: base.simple_mode_group_invokes(),
    };
    if let RowCommand::Template(t) = command {
        data.template = Some(TemplateData {
            template_name: t.template_name().to_string(),
            fields: t.template_data_models().iter().map(ops_field).collect(),
            invokes: t.invokes().to_vec(),
            invoke_labels: t.invoke_labels().to_vec(),
        });
    }
    if item.is_group() {
        let group = data.group.get_or_insert_with(GroupData::default);
        group.treat_as_dropdown = RundownCommand::treat_as_dropdown(command);
        group.dropdown_index = RundownCommand::dropdown_index(command);
        if let RowCommand::Group(g) = command {
            group.watch = WatchSettings {
                enabled: g.watch_enabled(),
                server: g.watch_server().to_string(),
                folder: g.watch_folder().to_string(),
                channel: g.watch_channel(),
                layer: g.watch_layer(),
                seen: g.watch_seen().to_vec(),
            };
        }
    } else {
        data.group = None;
    }
    data
}

/// A template field as caspar-ops holds it.
fn ops_field(field: &caspar_commands::KeyValueModel) -> caspar_ops::host::KeyValue {
    caspar_ops::host::KeyValue {
        key: field.key().to_string(),
        value: field.value().to_string(),
        mode: field.mode(),
        cycle_values: field.cycle_values().to_string(),
    }
}

/// A template field as the command holds it.
fn command_field(field: &caspar_ops::host::KeyValue) -> caspar_commands::KeyValueModel {
    caspar_commands::KeyValueModel::with_mode(
        &field.key,
        &field.value,
        field.mode,
        &field.cycle_values,
    )
}

/// Writes back what caspar-ops changes beyond the row's basics: the Simple
/// Mode key (moved or removed in the grid), the time trigger, and template
/// field values (Replace All). Only what differs is set, so an unchanged row
/// stays unmodified.
fn write_ops_fields(command: &mut RowCommand, data: &ItemData) {
    let base = command.base_mut();
    let simple = &data.simple;
    if base.show_in_simple_mode() != simple.show {
        base.set_show_in_simple_mode(simple.show);
    }
    if base.simple_mode_slot() != simple.slot {
        base.set_simple_mode_slot(simple.slot);
    }
    if base.simple_mode_width() != simple.width {
        base.set_simple_mode_width(simple.width);
    }
    if base.simple_mode_height() != simple.height {
        base.set_simple_mode_height(simple.height);
    }
    if base.simple_mode_label_size() != simple.label_size {
        base.set_simple_mode_label_size(simple.label_size);
    }
    if base.simple_mode_icon() != simple.icon {
        base.set_simple_mode_icon(&simple.icon);
    }
    if base.simple_mode_next_button() != simple.next_button {
        base.set_simple_mode_next_button(simple.next_button);
    }
    if base.simple_mode_group_invokes() != simple.group_invokes {
        base.set_simple_mode_group_invokes(simple.group_invokes);
    }
    if base.fire_at() != data.fire_at {
        base.set_fire_at(&data.fire_at);
    }
    if let (Some(template), RowCommand::Template(t)) = (&data.template, command) {
        let now: Vec<_> = t.template_data_models().iter().map(ops_field).collect();
        if now != template.fields {
            t.set_template_data_models(template.fields.iter().map(command_field).collect());
        }
    }
}

/// The shell's rundown as caspar-ops walks and changes it. Changes to a row
/// go back to the rundown when an undo step opens or closes, the selection
/// moves, or the view is dropped.
pub struct ShellRundown<'a> {
    vm: &'a mut CoreRundownVm,
    /// The tab; `None` follows the active one.
    tab: Option<TabId>,
    extras: &'a mut Extras,
    playout: &'a mut Vec<OpsPlayout>,
    ids: HashMap<u64, ItemId>,
    cache: HashMap<u64, ItemData>,
    dirty: BTreeSet<u64>,
}

impl<'a> ShellRundown<'a> {
    /// A rundown over the view model and its extras.
    pub fn new(
        vm: &'a mut CoreRundownVm,
        extras: &'a mut Extras,
        playout: &'a mut Vec<OpsPlayout>,
    ) -> Self {
        Self::for_tab(vm, None, extras, playout)
    }

    /// The same over one tab's rundown (`None`: the active tab).
    pub fn for_tab(
        vm: &'a mut CoreRundownVm,
        tab: Option<TabId>,
        extras: &'a mut Extras,
        playout: &'a mut Vec<OpsPlayout>,
    ) -> Self {
        let tab = tab.filter(|t| vm.rundown_of(*t).is_some());
        let mut view = ShellRundown {
            vm,
            tab,
            extras,
            playout,
            ids: HashMap::new(),
            cache: HashMap::new(),
            dirty: BTreeSet::new(),
        };
        view.load();
        view
    }

    fn rd(&self) -> &Rundown<RowCommand> {
        match self.tab {
            Some(tab) => self.vm.rundown_of(tab).unwrap_or_else(|| self.vm.rundown()),
            None => self.vm.rundown(),
        }
    }

    fn ed<R>(&mut self, f: impl FnOnce(&mut Rundown<RowCommand>) -> R) -> R {
        match self.tab {
            Some(tab) => match self.vm.rundown_of_mut(tab) {
                Some(rundown) => {
                    let r = f(rundown);
                    self.vm.settle();
                    r
                }
                None => self.vm.edit(f),
            },
            None => self.vm.edit(f),
        }
    }

    fn load(&mut self) {
        self.ids.clear();
        self.cache.clear();
        for id in self.rd().tree().all() {
            self.ids.insert(id.raw(), id);
            self.cache
                .insert(id.raw(), item_data_in(self.rd(), self.extras, id));
        }
        // Rows that are gone take their extras with them.
        let ids = &self.ids;
        self.extras.retain(|raw, _| ids.contains_key(raw));
    }

    fn id(&self, item: OpsId) -> Option<ItemId> {
        self.ids.get(&item).copied()
    }

    /// Writes the changed rows back to the rundown.
    pub fn commit(&mut self) {
        if self.dirty.is_empty() {
            return;
        }
        let dirty = std::mem::take(&mut self.dirty);
        let changes: Vec<(ItemId, ItemData)> = dirty
            .into_iter()
            .filter_map(|raw| Some((self.id(raw)?, self.cache.get(&raw)?.clone())))
            .collect();
        self.ed(|r| {
            let tree = r.tree_mut();
            for (id, data) in &changes {
                let Some(node) = tree.get_mut(*id) else {
                    continue;
                };
                let item = &mut node.item;
                item.label = data.label.clone();
                item.name = data.name.clone();
                item.device_name = data.device_name.clone();
                item.color = data.color.clone();
                let command = &mut item.command;
                let base = command.base_mut();
                if base.base_channel() != data.base_channel {
                    base.set_channel(data.base_channel);
                }
                if data.channel != data.base_channel {
                    base.set_channel_override(data.channel);
                } else {
                    base.clear_channel_override();
                }
                if base.videolayer() != data.videolayer {
                    base.set_videolayer(data.videolayer);
                }
                if base.disabled() != data.disabled {
                    base.set_disabled(data.disabled);
                }
                if base.note() != data.note {
                    base.set_note(&data.note);
                }
                if base.fire_at() != data.fire_at {
                    base.set_fire_at(&data.fire_at);
                }
                if RundownCommand::auto_play(command) != data.auto_play {
                    command.set_auto_play(data.auto_play);
                }
                write_ops_fields(command, data);
                if let (Some(group), RowCommand::Group(g)) = (&data.group, &mut *command) {
                    if g.treat_as_dropdown() != group.treat_as_dropdown {
                        g.set_treat_as_dropdown(group.treat_as_dropdown);
                    }
                    if g.dropdown_index() != group.dropdown_index {
                        g.set_dropdown_index(group.dropdown_index);
                    }
                    let w = &group.watch;
                    if g.watch_enabled() != w.enabled {
                        g.set_watch_enabled(w.enabled);
                    }
                    if g.watch_server() != w.server {
                        g.set_watch_server(&w.server);
                    }
                    if g.watch_folder() != w.folder {
                        g.set_watch_folder(&w.folder);
                    }
                    if g.watch_channel() != w.channel {
                        g.set_watch_channel(w.channel);
                    }
                    if g.watch_layer() != w.layer {
                        g.set_watch_layer(w.layer);
                    }
                    if g.watch_seen() != w.seen.as_slice() {
                        g.set_watch_seen(w.seen.clone());
                    }
                }
            }
        });
        for (id, data) in changes {
            self.extras.insert(id.raw(), data);
        }
    }

    /// After a change to the tree's shape: write back, then read again.
    fn reshaped(&mut self) {
        self.commit();
        self.load();
    }
}

impl Drop for ShellRundown<'_> {
    fn drop(&mut self) {
        self.commit();
    }
}

impl OpsRundown for ShellRundown<'_> {
    fn path(&self) -> String {
        match self.tab {
            Some(tab) => self
                .vm
                .workspace()
                .tab(tab)
                .map_or_else(|| self.vm.path(), |t| t.active_rundown().to_string()),
            None => self.vm.path().to_string(),
        }
    }
    /// `reloadRundown()` (Rundown Versions' Put Back): Rundown > Reload
    /// Rundown, run by the shell.
    fn reload(&mut self) {
        self.vm
            .push_shell_command(crate::menu::Command::ReloadRundown);
    }
    /// `rundown->checkMissingMedia()` (a watch folder's missing files
    /// changed): scanned on the next frame ([`crate::host::missing_media`]).
    fn check_missing_media(&mut self) {
        if let Some(tab) = self.vm.active_tab() {
            self.vm.check_missing_media_later(tab);
        }
    }
    fn is_locked(&self) -> bool {
        self.rd().is_locked()
    }
    fn children(&self, parent: Option<OpsId>) -> Vec<OpsId> {
        let parent = match parent {
            None => None,
            Some(raw) => match self.id(raw) {
                Some(id) => Some(id),
                None => return Vec::new(),
            },
        };
        self.rd()
            .tree()
            .children(parent)
            .iter()
            .map(|id| id.raw())
            .collect()
    }
    fn parent(&self, item: OpsId) -> Option<OpsId> {
        let id = self.id(item)?;
        self.rd().tree().parent(id).map(ItemId::raw)
    }
    fn item(&self, item: OpsId) -> Option<&ItemData> {
        self.cache.get(&item)
    }
    fn item_mut(&mut self, item: OpsId) -> Option<&mut ItemData> {
        let data = self.cache.get_mut(&item)?;
        self.dirty.insert(item);
        Some(data)
    }
    fn current(&self) -> Option<OpsId> {
        self.rd().current().map(ItemId::raw)
    }
    fn set_current(&mut self, item: Option<OpsId>) {
        self.commit();
        let id = item.and_then(|raw| self.id(raw));
        self.ed(|r| r.set_current(id));
    }
    fn begin_undo(&mut self, text: &str) {
        self.commit();
        self.ed(|r| r.begin_undo(text));
    }
    fn end_undo(&mut self) {
        self.commit();
        self.ed(|r| r.end_undo());
    }
    fn execute(&mut self, item: OpsId, kind: PlayoutType, allow_preview_redirect: bool) {
        if let Some(item) = self.id(item) {
            self.playout.push(OpsPlayout::Item {
                item,
                kind,
                allow_preview_redirect,
            });
        }
    }
    fn append_to_group(
        &mut self,
        group: OpsId,
        entry: &LibraryEntry,
        channel: i32,
        layer: i32,
    ) -> bool {
        let Some(group) = self.id(group) else {
            return false;
        };
        let Some(mut item) = crate::rundown_vm::new_item(
            &entry.item_type,
            &entry.label,
            &entry.name,
            &entry.device_name,
        ) else {
            return false;
        };
        item.command.base_mut().set_channel(channel);
        item.command.base_mut().set_videolayer(layer);
        self.commit();
        let Some(id) = self.ed(|r| r.append_to_group(group, item)) else {
            return false;
        };
        self.ids.insert(id.raw(), id);
        self.cache
            .insert(id.raw(), item_data_in(self.rd(), self.extras, id));
        true
    }
    fn move_current_into(&mut self, group: OpsId) -> bool {
        let Some(group) = self.id(group) else {
            return false;
        };
        self.commit();
        let moved = self.ed(|r| r.move_current_item_into(group));
        self.reshaped();
        moved
    }
    fn move_current_out_of_group(&mut self) {
        self.commit();
        self.ed(|r| r.move_item_out_of_group());
        self.reshaped();
    }
}

/// The trigger banks of the shell's rundown.
pub struct ShellBanks<'a> {
    /// The rundown view model.
    pub vm: &'a CoreRundownVm,
    /// Ops-only item fields.
    pub extras: &'a Extras,
}

impl TriggerBankSource for ShellBanks<'_> {
    fn item_for_bank(&self, bank: i32) -> Option<ItemData> {
        let rundown = self.vm.rundown();
        let (owner, id) = rundown.banks().holder(bank)?;
        (owner == rundown.id() && rundown.tree().contains(id))
            .then(|| item_data(self.vm, self.extras, id))
    }
}

/// Shotbox rows go to the playout queue.
struct ShotQueue<'a>(&'a mut Vec<OpsPlayout>);

impl ShotPlayout for ShotQueue<'_> {
    fn execute(&mut self, item: &mut ShotItem, kind: PlayoutType) {
        self.0.push(OpsPlayout::Shot {
            data: Box::new(item.data.clone()),
            row: item.row.clone(),
            kind,
        });
    }
}

// ---------------------------------------------------------------------------
// The host
// ---------------------------------------------------------------------------

/// The operations panels and windows of the shell.
pub struct OpsHost {
    /// Shotbox panel.
    pub shotbox: ShotboxPanel,
    /// Trigger banks panel.
    pub banks: TriggerBanksPanel,
    /// Simple Mode panel.
    pub simple: SimpleModePanel,
    /// Find and Replace, while open.
    pub find: Option<FindReplaceWindow>,
    /// Readiness check, while open.
    pub readiness: Option<ReadinessWindow>,
    /// Rundown versions, while open.
    pub versions: Option<RundownVersionsWindow>,
    /// Time triggers.
    pub time_triggers: TimeTriggers,
    /// Watch folders: `CLS` on the interval, new files into their groups.
    pub watch: WatchFolderPoller,
    /// The second the time triggers last looked at the clock.
    last_second: Option<i64>,
    /// As-run log writer.
    pub as_run: AsRunWriter,
    /// Every server's written commands: (address, port, subscription).
    written: Vec<(String, i32, Subscription<String>)>,
    /// `MediaInfoClient::getInstance()`: the Inspector asks it, a Library
    /// refresh empties it.
    pub media_info: Arc<Mutex<MediaInfoClient>>,
    refreshes: Option<Subscription<Event>>,
    devices: Option<Subscription<DeviceManagerEvent>>,
    /// Ops-only item fields, by row.
    pub extras: Extras,
    playout: Vec<OpsPlayout>,
    events: Vec<OpsEvent>,
}

/// The Shotbox panel, its Play / Stop / Next sized as the theme's
/// `QPushButton` rule makes them (`caspar_ops::ui::shotbox::button_size`).
fn shotbox_panel(config: &Config, shotbox: Shotbox, collapsed: bool) -> ShotboxPanel {
    let sheet = crate::theme::Theme::from_config(config.get("Theme")).stylesheet();
    let mut panel = ShotboxPanel::new(shotbox, collapsed);
    panel.button_size = caspar_ops::ui::shotbox::button_size(
        sheet.px("QPushButton", "min-width"),
        sheet.px("QPushButton", "max-height"),
    );
    panel
}

/// The Simple Mode panel, its key buttons as high as the theme's
/// `QPushButton` rule lets them be.
fn simple_mode_panel(config: &Config) -> SimpleModePanel {
    let sheet = crate::theme::Theme::from_config(config.get("Theme")).stylesheet();
    let mut panel = SimpleModePanel::new();
    panel.button_height = match (
        sheet.px("QPushButton", "min-height"),
        sheet.px("QPushButton", "max-height"),
    ) {
        // A 1 px border round the content box.
        (Some(min), Some(max)) if min == max => Some(max + 2.0),
        _ => None,
    };
    panel
}

impl OpsHost {
    /// At start-up: Safe Start and Keep Awake take effect, the Shotbox is read
    /// back from the settings, and with a database the host listens for
    /// Library refreshes and the commands written to each server.
    pub fn new(config: &Config, services: Option<&Services>, safe_start: bool) -> Self {
        safe_start::set_active(safe_start);
        keep_awake::apply(config);
        let shotbox = Shotbox::load(config, &CommandFactory::from_config(config));
        let collapsed = config.get("PanelCollapsed_Shotbox") == "true";
        let mut host = OpsHost {
            shotbox: shotbox_panel(config, shotbox, collapsed),
            banks: TriggerBanksPanel::new(TriggerBanks::new(config)),
            simple: simple_mode_panel(config),
            find: None,
            readiness: None,
            versions: None,
            time_triggers: TimeTriggers::new(),
            watch: WatchFolderPoller::new(),
            last_second: None,
            as_run: AsRunWriter::new(),
            written: Vec::new(),
            media_info: Arc::new(Mutex::new(MediaInfoClient::new())),
            refreshes: None,
            devices: None,
            extras: Extras::new(),
            playout: Vec::new(),
            events: Vec::new(),
        };
        if let Some(services) = services {
            let core = &services.core;
            // MediaInfoClient.cpp: connect(refreshLibrary, forget). Only the
            // operator's refresh, not autoRefreshLibrary.
            host.refreshes = Some(
                core.events
                    .subscribe_where(|e| matches!(e, Event::RefreshLibrary(_))),
            );
            host.devices = Some(core.devices.subscribe());
            for model in core.devices.device_models() {
                if let Some(device) = core.devices.device_by_name(&model.name) {
                    host.listen_written(&device);
                }
            }
        }
        host
    }

    fn listen_written(&mut self, device: &caspar_core::interfaces::SharedDevice) {
        if let Some(subscription) = device.subscribe_written() {
            self.written
                .push((device.address(), device.port(), subscription));
        }
    }

    /// `MediaInfoClient::forget`: a Library refresh drops what the scanner
    /// said, so a clip replaced under the same name is asked about again.
    pub fn forget_media_info(&self) {
        if let Ok(mut client) = self.media_info.lock() {
            client.forget();
        }
    }

    /// `fireOpenRundownEvent(path)` from the windows (Rundown Versions' Open
    /// in a New Tab), oldest first, for the shell to open as Open Recent
    /// does. The other events stay for [`OpsHost::pump`].
    pub fn take_open_requests(&mut self) -> Vec<String> {
        let mut paths = Vec::new();
        self.events.retain(|event| match event {
            OpsEvent::OpenRundown { path } => {
                paths.push(path.clone());
                false
            }
            _ => true,
        });
        paths
    }

    /// What the operations fired since the last call, for the playout wiring.
    pub fn take_playout(&mut self) -> Vec<OpsPlayout> {
        std::mem::take(&mut self.playout)
    }

    /// The Shotbox panel.
    pub fn shotbox_ui(
        &mut self,
        ui: &mut egui::Ui,
        config: OpsConfig<'_>,
        services: Option<&Services>,
        preview: bool,
    ) {
        let mut config = config;
        let factory = CommandFactory::from_config(&config);
        let mut queue = ShotQueue(&mut self.playout);
        let mut cx = ShotboxContext {
            config: &mut config,
            factory: &factory,
            playout: &mut queue,
            devices: &ShellDevices(services),
            preview,
            events: &mut self.events,
        };
        self.shotbox.ui(ui, &mut cx);
    }

    /// The Trigger Banks panel.
    pub fn banks_ui(&mut self, ui: &mut egui::Ui, vm: &CoreRundownVm, config: OpsConfig<'_>) {
        let mut config = config;
        self.banks.banks.set_placed(true);
        self.banks.banks.rebuild_all(&ShellBanks {
            vm,
            extras: &self.extras,
        });
        self.banks.ui(ui, &mut config);
    }

    /// Simple Mode's grid, over the shell's rundown.
    pub fn simple_mode_ui(
        &mut self,
        ui: &mut egui::Ui,
        vm: &mut CoreRundownVm,
        config: OpsConfig<'_>,
    ) {
        let mut config = config;
        let mut rundown = ShellRundown::new(vm, &mut self.extras, &mut self.playout);
        // `SimpleModeWidget::rundownItemSelected`: the grid follows the
        // rundown's current row however it changed (opening a rundown makes
        // the first row current). The rundown does not put
        // `RundownItemSelectedEvent` on the bus, so it is read each frame.
        let current = caspar_ops::host::Rundown::current(&rundown);
        if current != self.simple.grid.selected {
            self.simple.grid.item_selected(current);
        }
        let mut cx = SimpleModeContext {
            rundown: Some(&mut rundown),
            config: &mut config,
            events: &mut self.events,
        };
        self.simple.ui(ui, &mut cx);
    }

    /// The menu commands of [`COMMANDS`], after [`Shell::run`] flipped their
    /// check marks. Returns whether it ran.
    pub fn run(
        command: Command,
        shell: &mut Shell,
        hosted: &mut HostedPanels,
        services: Option<&Services>,
        now: DateTime<Local>,
    ) -> bool {
        if !COMMANDS.contains(&command) {
            return false;
        }
        if shell.queued.last() == Some(&command) {
            shell.queued.pop();
        }
        let ops = &mut hosted.ops;
        let vm = &mut hosted.rundown.model;
        match command {
            Command::FindAndReplace => {
                if ops.find.is_none() {
                    ops.find = Some(FindReplaceWindow::default());
                }
            }
            Command::RundownVersions => {
                let rundown = ShellRundown::new(vm, &mut ops.extras, &mut ops.playout);
                match RundownVersions::open_for(&rundown, &shell.config) {
                    Some(model) => ops.versions = Some(RundownVersionsWindow::new(model)),
                    // `QMessageBox::information(parent, "Rundown Versions", ...)`.
                    None => shell
                        .notices
                        .push(("Rundown Versions".to_string(), NOT_SAVED.to_string())),
                }
            }
            Command::CheckBeforeGoingLive => {
                let mut window = ReadinessWindow::default();
                let missing = ReadinessScan::of(vm, services);
                let rundown = ShellRundown::new(vm, &mut ops.extras, &mut ops.playout);
                window.run(
                    Some(&rundown),
                    &ShellDevices(services),
                    &missing,
                    &mut NoSheets,
                    now.timestamp_millis(),
                );
                drop(rundown);
                ops.readiness = Some(window);
            }
            Command::ArmTimeTriggers => {
                let on = shell.is_checked(Command::ArmTimeTriggers);
                let mut rundown = ShellRundown::new(vm, &mut ops.extras, &mut ops.playout);
                ops.time_triggers
                    .set_armed(on, now, &mut [&mut rundown], &mut ops.events);
            }
            // The layout rebuild is the shell's; the grid is laid out again.
            Command::SimpleMode => ops.simple.dirty = true,
            // Drawn by `panels::rundown`, which hands it to the rundown.
            Command::CompactView => {}
            _ => unreachable!("COMMANDS lists every command handled above"),
        }
        true
    }

    /// The dialogs, drawn over the window.
    pub fn windows(
        &mut self,
        ctx: &egui::Context,
        vm: &mut CoreRundownVm,
        config: OpsConfig<'_>,
        services: Option<&Services>,
        now: DateTime<Local>,
    ) {
        // Seeing the rundown as caspar-ops does copies every row: only for a
        // window that is up (item 119; a 2,000-item rundown cost 3 ms a frame).
        if self.find.is_none() && self.readiness.is_none() && self.versions.is_none() {
            return;
        }
        let mut config = config;
        let mut rundown = ShellRundown::new(vm, &mut self.extras, &mut self.playout);
        if let Some(window) = self.find.as_mut() {
            if let Some((_, item)) =
                window.show(ctx, &mut [&mut rundown], Some(0), &mut self.events)
            {
                rundown.set_current(Some(item));
            }
            if !window.open {
                self.find = None;
                self.simple.dirty = true;
            }
        }
        if let Some(window) = self.readiness.as_mut() {
            let mut again = false;
            if let Some(item) = window.show(ctx, Some(&rundown), &mut again) {
                rundown.set_current(Some(item));
                self.simple.grid.item_selected(Some(item));
            }
            if again {
                rundown.commit();
                let missing = ReadinessScan::of(rundown.vm, services);
                window.run(
                    Some(&rundown),
                    &ShellDevices(services),
                    &missing,
                    &mut NoSheets,
                    now.timestamp_millis(),
                );
            }
            if !window.open {
                self.readiness = None;
            }
        }
        if let Some(window) = self.versions.as_mut() {
            if let Some(folder) = window.show(
                ctx,
                &mut rundown,
                &config,
                now.naive_local(),
                &mut self.events,
            ) {
                ctx.open_url(egui::OpenUrl::new_tab(format!(
                    "file://{}",
                    folder.display()
                )));
            }
            if !window.open {
                self.versions = None;
            }
        }
        let _ = &mut config;
    }

    /// What runs on the clock, also while the window is hidden
    /// (`App::logic`), as the original's `QTimer`s on the GUI thread keep
    /// firing when it is minimized: Library refreshes, the as-run log, the
    /// time triggers' clock and the watch folders. What they fire waits in
    /// the playout queue ([`OpsHost::take_playout`]); their status lines
    /// wait for [`OpsHost::pump`].
    pub fn background(
        hosted: &mut HostedPanels,
        config: &Config,
        services: Option<&Services>,
        now: DateTime<Local>,
    ) {
        let ops = &mut hosted.ops;
        if let Some(refreshes) = ops.refreshes.as_mut() {
            if !refreshes.drain().is_empty() {
                ops.forget_media_info();
            }
        }
        if let Some(devices) = ops.devices.as_mut() {
            let added: Vec<_> = devices
                .drain()
                .into_iter()
                .filter_map(|e| match e {
                    DeviceManagerEvent::DeviceAdded(device) => Some(device),
                    _ => None,
                })
                .collect();
            for device in added {
                ops.listen_written(&device);
            }
        }
        // AsRunLogWriter::messageWritten: the untrimmed line, by server name.
        let devices = ShellDevices(services);
        let mut lines = Vec::new();
        for (address, port, subscription) in &mut ops.written {
            for message in subscription.drain() {
                lines.push((address.clone(), *port, message));
            }
        }
        for (address, port, message) in lines {
            let server = caspar_ops::as_run_writer::server_name_of(
                &devices,
                &address,
                u16::try_from(port).unwrap_or(0),
            );
            ops.as_run
                .command_sent(config, &server, &message, now.naive_local());
        }
        // TimeTriggers: the clock is looked at once a second.
        let second = now.timestamp();
        if ops.last_second != Some(second) {
            let first = ops.last_second.is_none();
            ops.last_second = Some(second);
            let mut rundown =
                ShellRundown::new(&mut hosted.rundown.model, &mut ops.extras, &mut ops.playout);
            if first {
                ops.time_triggers
                    .start(now, &mut [&mut rundown], &mut ops.events);
            } else {
                ops.time_triggers
                    .tick(now, &mut [&mut rundown], &mut ops.events);
            }
        }
        // WatchFolders: the timer, the Inspector's "poll now", and listings
        // heard last frame.
        let poll_now = hosted.inspector.take_watch_poll_request();
        let watch_ms = ops.watch.now_ms();
        ops.watch.frame_tabs(
            watch_ms,
            config,
            poll_now,
            &mut hosted.rundown.model,
            &devices,
            &mut ops.events,
        );
    }

    /// Once a frame, after the panels: what the operations posted.
    pub fn pump(
        hosted: &mut HostedPanels,
        shell: &mut Shell,
        _services: Option<&Services>,
        now: DateTime<Local>,
    ) {
        let events = std::mem::take(&mut hosted.ops.events);
        let now_ms = now.timestamp_millis();
        let time = now.format("%H:%M:%S").to_string();
        for event in events {
            match event {
                OpsEvent::Status {
                    text,
                    timeout_ms,
                    highlight,
                } => {
                    let mut message = StatusMessage::timed(text, u64::from(timeout_ms));
                    if timeout_ms == 0 {
                        message.timeout = None;
                    }
                    if highlight {
                        message = message.important();
                    }
                    shell.status.push(message);
                }
                // Taken by `take_open_requests` before the pump; one that
                // is still here has nowhere to open.
                OpsEvent::OpenRundown { .. } => {}
                OpsEvent::ExecuteItem { kind, item } => {
                    if let Some(id) = find_id(&hosted.rundown.model, item) {
                        hosted.ops.playout.push(OpsPlayout::Item {
                            item: id,
                            kind,
                            allow_preview_redirect: true,
                        });
                    }
                }
                OpsEvent::InvokeItem { item, function } => {
                    if let Some(id) = find_id(&hosted.rundown.model, item) {
                        hosted
                            .ops
                            .playout
                            .push(OpsPlayout::Invoke { item: id, function });
                    }
                }
                OpsEvent::PlayoutAction {
                    action,
                    label,
                    device,
                    channel,
                    layer,
                } => hosted
                    .http_log
                    .log
                    .playout_action(&time, &action, &label, &device, channel, layer),
                OpsEvent::ChannelActivity {
                    channel,
                    layer,
                    label,
                    item_type,
                    active,
                } => hosted.activity.model.channel_activity(
                    &ChannelActivity {
                        channel,
                        videolayer: layer,
                        label,
                        item_type,
                        active,
                    },
                    now_ms,
                ),
                OpsEvent::ItemReselected { item } => {
                    if let Some(id) = find_id(&hosted.rundown.model, item) {
                        hosted.rundown.model.edit(|r| r.set_current(Some(id)));
                    }
                }
            }
        }
    }
}

fn find_id(vm: &CoreRundownVm, raw: OpsId) -> Option<ItemId> {
    vm.rundown()
        .tree()
        .all()
        .into_iter()
        .find(|id| id.raw() == raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (Shell, HostedPanels) {
        let shell = Shell::new(Config::schema_defaults(), false);
        let mut hosted = HostedPanels::new(&shell.config, None, false);
        hosted.rundown.model = CoreRundownVm::demo();
        (shell, hosted)
    }

    /// `SimpleModeWidget::rundownItemSelected`: the grid's selection follows
    /// the rundown's current row however it changed, so the key of the row a
    /// freshly opened rundown makes current shows selected, as in the C++.
    #[test]
    fn the_simple_mode_grid_follows_the_rundown_current_row() {
        let (mut shell, mut hosted) = setup();
        let top = hosted.rundown.model.rundown().tree().top_level();
        let (first, second) = (top[0], top[1]);
        hosted.rundown.model.edit(|r| r.set_current(Some(first)));
        let ctx = egui::Context::default();
        let frame = |hosted: &mut HostedPanels, shell: &mut Shell| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let mut writes = Vec::new();
                let config = OpsConfig {
                    config: &mut shell.config,
                    writes: &mut writes,
                };
                hosted
                    .ops
                    .simple_mode_ui(ui, &mut hosted.rundown.model, config);
            });
            out.textures_delta.clear();
        };
        frame(&mut hosted, &mut shell);
        assert_eq!(hosted.ops.simple.grid.selected, Some(first.raw()));
        hosted.rundown.model.edit(|r| r.set_current(Some(second)));
        frame(&mut hosted, &mut shell);
        assert_eq!(hosted.ops.simple.grid.selected, Some(second.raw()));
    }

    /// Item 187: the Flat theme's `QPushButton { min-width: 55px;
    /// max-height: 14px }` makes the C++ Shotbox's buttons 57 x 16 (measured
    /// in docs/visual/shotbox); Curve sets neither and keeps 30 x 24.
    #[test]
    fn shotbox_buttons_take_the_theme_sizes() {
        let size = |theme: &str| {
            let mut config = Config::schema_defaults();
            config.set("Theme", theme);
            shotbox_panel(&config, Shotbox::default(), false).button_size
        };
        assert_eq!(size("Flat"), egui::vec2(57.0, 16.0));
        assert_eq!(size("Curve"), egui::vec2(30.0, 24.0));
        let keys = |theme: &str| {
            let mut config = Config::schema_defaults();
            config.set("Theme", theme);
            simple_mode_panel(&config).button_height
        };
        assert_eq!(keys("Flat"), Some(16.0));
        assert_eq!(keys("Curve"), None);
    }

    fn now() -> DateTime<Local> {
        use chrono::TimeZone;
        Local
            .from_local_datetime(
                &chrono::NaiveDate::from_ymd_opt(2026, 12, 10)
                    .unwrap()
                    .and_hms_opt(12, 0, 0)
                    .unwrap(),
            )
            .earliest()
            .unwrap()
    }

    fn menu(shell: &mut Shell, hosted: &mut HostedPanels, command: Command) -> bool {
        shell.run(command);
        OpsHost::run(command, shell, hosted, None, now())
    }

    #[test]
    fn put_back_reloads_and_open_in_a_new_tab_goes_to_the_shell() {
        let (_, mut hosted) = setup();
        let mut playout = Vec::new();
        let mut extras = Extras::new();
        let vm = &mut hosted.rundown.model;
        vm.take_shell_commands();
        {
            let mut rundown = ShellRundown::new(vm, &mut extras, &mut playout);
            OpsRundown::reload(&mut rundown);
        }
        assert_eq!(vm.take_shell_commands(), vec![Command::ReloadRundown]);

        hosted.ops.events.push(OpsEvent::OpenRundown {
            path: "/shows/Show 2026-11-16 143205.xml".into(),
        });
        hosted
            .ops
            .events
            .push(caspar_ops::host::status("Version put back", 4000));
        assert_eq!(
            hosted.ops.take_open_requests(),
            vec!["/shows/Show 2026-11-16 143205.xml".to_string()]
        );
        assert_eq!(
            hosted.ops.events,
            vec![caspar_ops::host::status("Version put back", 4000)]
        );
    }

    #[test]
    fn the_rundown_reads_through_to_caspar_ops() {
        let (_, mut hosted) = setup();
        let mut playout = Vec::new();
        let mut extras = Extras::new();
        let vm = &mut hosted.rundown.model;
        let top = vm.rundown().tree().top_level().to_vec();
        let rundown = ShellRundown::new(vm, &mut extras, &mut playout);
        let rows = rundown.depth_first();
        // Five rows, two of them in a group.
        assert_eq!(rows.len(), 6);
        let first = rundown.item(top[0].raw()).unwrap();
        assert_eq!(first.label, "Opening titles");
        assert_eq!(first.kind, CommandKind::Movie);
        assert_eq!(first.color, "rgba(70, 150, 210, 112)");
        let group = rundown.item(top[1].raw()).unwrap();
        assert!(group.is_group());
        assert_eq!(rundown.children(Some(top[1].raw())).len(), 2);
        assert_eq!(rundown.path(), crate::rundown_vm::NEW_RUNDOWN);
    }

    #[test]
    fn edits_go_back_to_the_rundown_as_one_undo_step() {
        let (_, mut hosted) = setup();
        let mut playout = Vec::new();
        let vm = &mut hosted.rundown.model;
        let first = vm.rundown().tree().top_level()[0];
        let steps = vm.rundown().undo_stack().count();
        let mut extras = Extras::new();
        {
            let mut rundown = ShellRundown::new(vm, &mut extras, &mut playout);
            caspar_ops::host::with_undo(&mut rundown, "Replace", |r| {
                let data = r.item_mut(first.raw()).unwrap();
                data.label = "Titles".into();
                data.note = "check".into();
                data.simple.show = true;
            });
        }
        assert!(extras.get(&first.raw()).unwrap().simple.show);
        let item = &vm.rundown().tree().node(first).item;
        assert_eq!(item.label, "Titles");
        assert_eq!(item.command.base().note(), "check");
        assert_eq!(vm.rundown().undo_stack().count(), steps + 1);
    }

    /// Item 187: a rundown read from a file carries its Simple Mode keys and
    /// template fields on the commands; caspar-ops sees them, and what it
    /// changes goes back onto the command for the next save.
    #[test]
    fn simple_mode_and_template_fields_come_from_the_command() {
        let (_, mut hosted) = setup();
        let vm = &mut hosted.rundown.model;
        let tree = vm.rundown().tree();
        let template = tree
            .all()
            .into_iter()
            .find(|&id| tree.item(id).type_name == "TEMPLATE")
            .unwrap();
        vm.edit(|r| {
            let command = &mut r.tree_mut().get_mut(template).unwrap().item.command;
            let base = command.base_mut();
            base.set_show_in_simple_mode(true);
            base.set_simple_mode_slot(3);
            base.set_simple_mode_width(2);
            base.set_simple_mode_icon("star");
            if let RowCommand::Template(t) = command {
                t.set_template_data_models(vec![caspar_commands::KeyValueModel::new(
                    "f0",
                    "Anna Smith",
                )]);
                t.set_invokes(vec!["out()".into()]);
            }
        });
        let data = item_data(vm, &Extras::new(), template);
        assert!(data.simple.show);
        assert_eq!((data.simple.slot, data.simple.width), (3, 2));
        assert_eq!(data.simple.icon, "star");
        let fields = &data.template.as_ref().unwrap().fields;
        assert_eq!(fields[0].value, "Anna Smith");
        assert_eq!(data.template.as_ref().unwrap().invokes, ["out()"]);

        let mut playout = Vec::new();
        let mut extras = Extras::new();
        {
            let mut rundown = ShellRundown::new(vm, &mut extras, &mut playout);
            caspar_ops::host::with_undo(&mut rundown, "Replace", |r| {
                let data = r.item_mut(template.raw()).unwrap();
                data.simple.slot = 5;
                data.template.as_mut().unwrap().fields[0].value = "Ben Jones".into();
            });
        }
        let command = &vm.rundown().tree().node(template).item.command;
        assert_eq!(command.base().simple_mode_slot(), 5);
        let RowCommand::Template(t) = command else {
            panic!("not a template");
        };
        assert_eq!(t.template_data_models()[0].value(), "Ben Jones");
    }

    #[test]
    fn find_and_replace_and_readiness_open_their_windows() {
        let (mut shell, mut hosted) = setup();
        assert!(menu(&mut shell, &mut hosted, Command::FindAndReplace));
        assert!(hosted.ops.find.is_some());
        assert!(menu(&mut shell, &mut hosted, Command::CheckBeforeGoingLive));
        assert!(hosted.ops.readiness.is_some());
        assert!(shell.queued.is_empty());
    }

    #[test]
    fn rundown_versions_of_an_unsaved_rundown_says_why_not() {
        let (mut shell, mut hosted) = setup();
        assert!(menu(&mut shell, &mut hosted, Command::RundownVersions));
        assert!(hosted.ops.versions.is_none());
        assert_eq!(
            shell.notices,
            vec![("Rundown Versions".to_string(), NOT_SAVED.to_string())]
        );
    }

    // difference: ui/time-triggers-watch-folders-run-log
    #[test]
    fn arming_time_triggers_says_so_and_fires_due_rows() {
        let (mut shell, mut hosted) = setup();
        let first = hosted.rundown.model.rundown().tree().top_level()[0];
        hosted.rundown.model.edit(|r| {
            let node = r.tree_mut().get_mut(first).unwrap();
            node.item.command.base_mut().set_fire_at("12:00:01");
        });
        assert!(menu(&mut shell, &mut hosted, Command::ArmTimeTriggers));
        assert!(hosted.ops.time_triggers.is_armed());
        OpsHost::background(&mut hosted, &shell.config, None, now());
        OpsHost::pump(&mut hosted, &mut shell, None, now());
        assert!(shell.status.iter().any(|m| m.text.contains("ARMED")));
        let later = now() + chrono::Duration::seconds(2);
        OpsHost::background(&mut hosted, &shell.config, None, later);
        OpsHost::pump(&mut hosted, &mut shell, None, later);
        assert_eq!(
            hosted.ops.take_playout(),
            [OpsPlayout::Item {
                item: first,
                kind: PlayoutType::Play,
                allow_preview_redirect: false
            }]
        );
    }

    #[test]
    fn a_simple_mode_invoke_button_leaves_no_override_behind() {
        let (_, mut hosted) = setup();
        let tree = hosted.rundown.model.rundown().tree();
        let template = tree
            .all()
            .into_iter()
            .find(|&id| tree.item(id).type_name == "TEMPLATE")
            .unwrap();
        hosted.ops.playout.push(OpsPlayout::Invoke {
            item: template,
            function: "next".into(),
        });
        hosted.ops_playout(None);
        // Playing the row takes the override off the command again
        // (`takePendingInvokeOverride`), so it does not stick to the row.
        let tree = hosted.rundown.model.rundown().tree();
        let caspar_commands::Command::Template(t) = tree.command(template) else {
            panic!("not a template");
        };
        assert_eq!(t.pending_invoke_override(), "");
    }

    #[test]
    fn compact_and_simple_mode_are_taken_off_the_queue() {
        let (mut shell, mut hosted) = setup();
        assert!(menu(&mut shell, &mut hosted, Command::CompactView));
        assert!(menu(&mut shell, &mut hosted, Command::SimpleMode));
        assert!(shell.queued.is_empty());
        assert!(hosted.ops.simple.dirty);
    }

    #[test]
    fn refresh_library_forgets_what_the_scanner_said() {
        use caspar_ops::media_info_client::Lookup;
        let (mut shell, mut hosted) = setup();
        struct One;
        impl Devices for One {
            fn models(&self) -> Vec<DeviceInfo> {
                vec![DeviceInfo {
                    name: "A".into(),
                    address: "10.0.0.1".into(),
                    ..DeviceInfo::default()
                }]
            }
            fn is_connected(&self, _: &str) -> bool {
                true
            }
            fn is_channel_locked(&self, _: &str, _: i32) -> bool {
                false
            }
            fn library_names(&self, _: &str) -> Vec<String> {
                Vec::new()
            }
        }
        let cached = |hosted: &HostedPanels| {
            let client = hosted.ops.media_info.lock().unwrap();
            matches!(
                client.request(&One, 8000, "A", "clip", false, 1),
                Lookup::Done { .. }
            )
        };
        {
            let mut client = hosted.ops.media_info.lock().unwrap();
            let Lookup::Fetch(request) = client.request(&One, 8000, "A", "clip", false, 0) else {
                panic!("nothing cached yet");
            };
            client.answered(&request, Err(()), 0);
        }
        assert!(cached(&hosted));
        shell.run(Command::RefreshLibrary);
        crate::host::commands::run(Command::RefreshLibrary, &mut shell, &mut hosted, None);
        assert!(!cached(&hosted));
    }
}
