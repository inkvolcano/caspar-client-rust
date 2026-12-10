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
//! trigger) are queued as [`OpsPlayout`]; `HostedPanels::ops_playout` takes
//! them with [`OpsHost::take_playout`] and plays them.

// Item 321: a new variant of an event or effect enum must be handled or
// named as ignored here, never fall into a `_` arm.
#![deny(clippy::wildcard_enum_match_arm)]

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
use caspar_ops::ui::dialogs::{
    FindReplaceClick, FindReplaceWindow, ReadinessWindow, RundownVersionsWindow,
};
use caspar_ops::ui::shotbox::{ShotboxContext, ShotboxPanel};
use caspar_ops::ui::simple_mode::{SimpleModeContext, SimpleModePanel};
use caspar_ops::ui::trigger_banks::TriggerBanksPanel;
use caspar_ops::{as_run_writer::AsRunThread, keep_awake, safe_start};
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
use crate::tab_item::TabItem;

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
        /// The row, in the tab it was fired from (the tab in front then):
        /// a tab switch before it plays changes nothing.
        at: TabItem,
        /// What to do.
        kind: PlayoutType,
        /// Whether a Preview may go to the preview channel instead.
        allow_preview_redirect: bool,
    },
    /// An invoke button: `setPendingInvokeOverride(function)`, then Invoke.
    Invoke {
        /// The item, in the tab it was fired from.
        at: TabItem,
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
/// data, custom commands, watch settings or Simple Mode properties), by
/// tab and then by row. Row ids are counted per rundown, so two tabs can
/// both have a row 1: the tab keeps their fields apart.
pub type Extras = HashMap<TabId, TabExtras>;

/// One tab's ops-only item fields, by row id.
pub type TabExtras = HashMap<u64, ItemData>;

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

/// A row as caspar-ops sees it: the row and its command, plus the extras
/// of the tab it is in.
pub fn item_data(rundown: &Rundown<RowCommand>, extras: &TabExtras, id: ItemId) -> ItemData {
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

/// Row number to row, hashed as the number itself: the numbers are already
/// spread, and SipHash over 20,000 rows on every Find was most of loading.
type RowMap = HashMap<
    u64,
    (ItemId, std::cell::OnceCell<ItemData>),
    std::hash::BuildHasherDefault<RowNumberHasher>,
>;

/// Hashes a row number as itself, mixed once.
#[derive(Default)]
struct RowNumberHasher(u64);

impl std::hash::Hasher for RowNumberHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 << 8 | u64::from(b)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        }
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = n.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

/// The shell's rundown as caspar-ops walks and changes it. Changes to a row
/// go back to the rundown when an undo step opens or closes, the selection
/// moves, or the view is dropped.
pub struct ShellRundown<'a> {
    target: Target<'a>,
    extras: &'a mut TabExtras,
    playout: &'a mut Vec<OpsPlayout>,
    /// Each row's id and its fields, read the first time something asks:
    /// Find and Replace over ten 2,000-row tabs read every row's command up
    /// front and spent half its time there (item 289).
    rows: RowMap,
    dirty: BTreeSet<u64>,
}

/// Which rundown a [`ShellRundown`] is: one tab's, through the view model,
/// or one tab's rundown handed out by [`CoreRundownVm::with_tabs`] (Find
/// and Replace over all open rundowns), which says in `touched` whether it
/// changed it.
enum Target<'a> {
    Vm {
        vm: &'a mut CoreRundownVm,
        tab: TabId,
    },
    Tab {
        tab: TabId,
        path: String,
        rundown: &'a mut caspar_rundown::Rundown<RowCommand>,
        touched: &'a std::cell::Cell<bool>,
    },
}

impl Target<'_> {
    fn tab(&self) -> Option<TabId> {
        match self {
            Target::Vm { tab, .. } | Target::Tab { tab, .. } => Some(*tab),
        }
    }

    fn rundown(&self) -> &caspar_rundown::Rundown<RowCommand> {
        match self {
            Target::Vm { vm, tab } => vm.rundown_of(*tab).unwrap_or_else(|| vm.rundown()),
            Target::Tab { rundown, .. } => rundown,
        }
    }

    fn edit<R>(&mut self, f: impl FnOnce(&mut caspar_rundown::Rundown<RowCommand>) -> R) -> R {
        match self {
            Target::Vm { vm, tab } => match vm.rundown_of_mut(*tab) {
                Some(rundown) => {
                    let r = f(rundown);
                    vm.settle();
                    r
                }
                None => vm.edit(f),
            },
            Target::Tab {
                rundown, touched, ..
            } => {
                touched.set(true);
                f(rundown)
            }
        }
    }
}

impl<'a> ShellRundown<'a> {
    /// The active rundown over the view model, with its tab's extras.
    pub fn new(
        vm: &'a mut CoreRundownVm,
        extras: &'a mut Extras,
        playout: &'a mut Vec<OpsPlayout>,
    ) -> Self {
        let tab = shown_tab(vm);
        Self::for_tab(vm, tab, extras, playout)
    }

    /// The same over one tab's rundown, with that tab's extras; the active
    /// tab when `tab` is not open.
    pub fn for_tab(
        vm: &'a mut CoreRundownVm,
        tab: TabId,
        extras: &'a mut Extras,
        playout: &'a mut Vec<OpsPlayout>,
    ) -> Self {
        let tab = if vm.rundown_of(tab).is_some() {
            tab
        } else {
            shown_tab(vm)
        };
        let extras = extras.entry(tab).or_default();
        Self::over(Target::Vm { vm, tab }, extras, playout)
    }

    /// One tab's rundown, as [`CoreRundownVm::with_tabs`] hands it out,
    /// with that tab's extras; `touched` is set when anything in it is
    /// changed, for [`CoreRundownVm::tabs_changed`].
    pub fn handed_out(
        tab: TabId,
        path: String,
        rundown: &'a mut caspar_rundown::Rundown<RowCommand>,
        touched: &'a std::cell::Cell<bool>,
        extras: &'a mut TabExtras,
        playout: &'a mut Vec<OpsPlayout>,
    ) -> Self {
        Self::over(
            Target::Tab {
                tab,
                path,
                rundown,
                touched,
            },
            extras,
            playout,
        )
    }

    fn over(
        target: Target<'a>,
        extras: &'a mut TabExtras,
        playout: &'a mut Vec<OpsPlayout>,
    ) -> Self {
        let mut view = ShellRundown {
            target,
            extras,
            playout,
            rows: RowMap::default(),
            dirty: BTreeSet::new(),
        };
        view.load();
        view
    }

    fn load(&mut self) {
        let all = self.target.rundown().tree().all();
        self.rows.clear();
        self.rows.reserve(all.len());
        for id in all {
            self.rows.insert(id.raw(), (id, std::cell::OnceCell::new()));
        }
        // Rows that are gone take their extras with them.
        let rows = &self.rows;
        self.extras.retain(|raw, _| rows.contains_key(raw));
    }

    fn id(&self, item: OpsId) -> Option<ItemId> {
        self.rows.get(&item).map(|(id, _)| *id)
    }

    /// Writes the changed rows back to the rundown.
    pub fn commit(&mut self) {
        if self.dirty.is_empty() {
            return;
        }
        let dirty = std::mem::take(&mut self.dirty);
        let changes: Vec<(ItemId, ItemData)> = dirty
            .into_iter()
            .filter_map(|raw| Some((self.id(raw)?, self.rows.get(&raw)?.1.get()?.clone())))
            .collect();
        self.target.edit(|r| {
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
        match &self.target {
            Target::Vm { vm, tab } => vm
                .workspace()
                .tab(*tab)
                .map_or_else(|| vm.path(), |t| t.active_rundown().to_string()),
            Target::Tab { path, .. } => path.clone(),
        }
    }
    /// `reloadRundown()` (Rundown Versions' Put Back): Rundown > Reload
    /// Rundown, run by the shell.
    fn reload(&mut self) {
        if let Target::Vm { vm, .. } = &mut self.target {
            vm.push_shell_command(crate::menu::Command::ReloadRundown);
        }
    }
    /// `rundown->checkMissingMedia()` (a watch folder's missing files
    /// changed): scanned on the next frame ([`crate::host::missing_media`]).
    fn check_missing_media(&mut self) {
        if let Target::Vm { vm, .. } = &mut self.target {
            if let Some(tab) = vm.active_tab() {
                vm.check_missing_media_later(tab);
            }
        }
    }
    fn is_locked(&self) -> bool {
        self.target.rundown().is_locked()
    }
    fn children(&self, parent: Option<OpsId>) -> Vec<OpsId> {
        let parent = match parent {
            None => None,
            Some(raw) => match self.id(raw) {
                Some(id) => Some(id),
                None => return Vec::new(),
            },
        };
        self.target
            .rundown()
            .tree()
            .children(parent)
            .iter()
            .map(|id| id.raw())
            .collect()
    }
    fn parent(&self, item: OpsId) -> Option<OpsId> {
        let id = self.id(item)?;
        self.target.rundown().tree().parent(id).map(ItemId::raw)
    }
    fn item(&self, item: OpsId) -> Option<&ItemData> {
        let (id, cell) = self.rows.get(&item)?;
        Some(cell.get_or_init(|| item_data(self.target.rundown(), self.extras, *id)))
    }
    fn item_mut(&mut self, item: OpsId) -> Option<&mut ItemData> {
        self.item(item)?;
        let data = self.rows.get_mut(&item)?.1.get_mut()?;
        self.dirty.insert(item);
        Some(data)
    }
    fn current(&self) -> Option<OpsId> {
        self.target.rundown().current().map(ItemId::raw)
    }
    fn set_current(&mut self, item: Option<OpsId>) {
        self.commit();
        let id = item.and_then(|raw| self.id(raw));
        self.target.edit(|r| r.set_current(id));
    }
    fn begin_undo(&mut self, text: &str) {
        self.commit();
        self.target.edit(|r| r.begin_undo(text));
    }
    fn end_undo(&mut self) {
        self.commit();
        self.target.edit(|r| r.end_undo());
    }
    fn execute(&mut self, item: OpsId, kind: PlayoutType, allow_preview_redirect: bool) {
        if let (Some(tab), Some(item)) = (self.target.tab(), self.id(item)) {
            self.playout.push(OpsPlayout::Item {
                at: TabItem::new(tab, item),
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
        let Some(id) = self.target.edit(|r| r.append_to_group(group, item)) else {
            return false;
        };
        self.rows.insert(id.raw(), (id, std::cell::OnceCell::new()));
        true
    }
    fn move_current_into(&mut self, group: OpsId) -> bool {
        let Some(group) = self.id(group) else {
            return false;
        };
        self.commit();
        let moved = self.target.edit(|r| r.move_current_item_into(group));
        self.reshaped();
        moved
    }
    fn move_current_out_of_group(&mut self) {
        self.commit();
        self.target.edit(|r| r.move_item_out_of_group());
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
        let none = TabExtras::new();
        let extras = self.extras.get(&shown_tab(self.vm)).unwrap_or(&none);
        (owner == rundown.id() && rundown.tree().contains(id))
            .then(|| item_data(rundown, extras, id))
    }
}

/// The tab [`CoreRundownVm::rundown`] shows: the active one, or the first
/// while no pane has a tab in front.
fn shown_tab(vm: &CoreRundownVm) -> TabId {
    vm.active_tab()
        .or_else(|| vm.tab_ids().first().copied())
        .expect("a rundown tab")
}

/// One tab's rundown as the time triggers read it: every open tab is looked
/// at each second, not only the one in front (`TimeTriggers::tick` walks
/// all of `MainWindow`'s rundowns). Only reads the rows; a row that fires
/// is queued for its own tab.
pub struct TabTriggers<'a> {
    rundown: &'a Rundown<RowCommand>,
    tab: TabId,
    path: String,
    cache: HashMap<u64, ItemData>,
    ids: HashMap<u64, ItemId>,
    fired: Vec<OpsPlayout>,
}

impl<'a> TabTriggers<'a> {
    /// The tab's rows, as much of each as the time triggers read (its
    /// time, whether it is disabled, its label and name): this runs over
    /// every open tab each second, so no full copy of the rows.
    pub fn new(vm: &'a CoreRundownVm, tab: TabId) -> Option<Self> {
        let rundown = vm.rundown_of(tab)?;
        let mut cache = HashMap::new();
        let mut ids = HashMap::new();
        for id in rundown.tree().all() {
            ids.insert(id.raw(), id);
            let item = &rundown.tree().node(id).item;
            let base = item.command.base();
            cache.insert(
                id.raw(),
                ItemData {
                    label: item.label.clone(),
                    name: item.name.clone(),
                    fire_at: base.fire_at().to_string(),
                    disabled: base.disabled(),
                    ..ItemData::default()
                },
            );
        }
        let path = vm
            .workspace()
            .tab(tab)
            .map(|t| t.active_rundown().to_string())
            .unwrap_or_default();
        Some(TabTriggers {
            rundown,
            tab,
            path,
            cache,
            ids,
            fired: Vec::new(),
        })
    }

    /// Every open tab, in tab order (the order `TimeTriggers` numbers them).
    pub fn all(vm: &'a CoreRundownVm) -> Vec<Self> {
        vm.tab_ids()
            .into_iter()
            .filter_map(|tab| TabTriggers::new(vm, tab))
            .collect()
    }

    /// What fired in this tab.
    pub fn take_fired(&mut self) -> Vec<OpsPlayout> {
        std::mem::take(&mut self.fired)
    }
}

impl OpsRundown for TabTriggers<'_> {
    fn path(&self) -> String {
        self.path.clone()
    }
    fn is_locked(&self) -> bool {
        self.rundown.is_locked()
    }
    fn children(&self, parent: Option<OpsId>) -> Vec<OpsId> {
        let parent = match parent {
            None => None,
            Some(raw) => match self.ids.get(&raw) {
                Some(&id) => Some(id),
                None => return Vec::new(),
            },
        };
        self.rundown
            .tree()
            .children(parent)
            .iter()
            .map(|id| id.raw())
            .collect()
    }
    fn parent(&self, item: OpsId) -> Option<OpsId> {
        let id = *self.ids.get(&item)?;
        self.rundown.tree().parent(id).map(ItemId::raw)
    }
    fn item(&self, item: OpsId) -> Option<&ItemData> {
        self.cache.get(&item)
    }
    /// Read only: the time triggers change no row.
    fn item_mut(&mut self, _item: OpsId) -> Option<&mut ItemData> {
        None
    }
    fn current(&self) -> Option<OpsId> {
        self.rundown.current().map(ItemId::raw)
    }
    fn set_current(&mut self, _item: Option<OpsId>) {}
    fn begin_undo(&mut self, _text: &str) {}
    fn end_undo(&mut self) {}
    fn execute(&mut self, item: OpsId, kind: PlayoutType, allow_preview_redirect: bool) {
        if let Some(&item) = self.ids.get(&item) {
            self.fired.push(OpsPlayout::Item {
                at: TabItem::new(self.tab, item),
                kind,
                allow_preview_redirect,
            });
        }
    }
    fn append_to_group(
        &mut self,
        _group: OpsId,
        _entry: &LibraryEntry,
        _channel: i32,
        _layer: i32,
    ) -> bool {
        false
    }
}

/// Looks at the clock (or arms or disarms) over every open tab, and queues
/// what fired for the tab it is in.
fn time_triggers_over_all_tabs(
    ops: &mut OpsHost,
    vm: &CoreRundownVm,
    f: impl FnOnce(&mut TimeTriggers, &mut [&mut dyn OpsRundown], &mut Vec<OpsEvent>),
) {
    let mut tabs = TabTriggers::all(vm);
    let mut views: Vec<&mut dyn OpsRundown> =
        tabs.iter_mut().map(|t| t as &mut dyn OpsRundown).collect();
    f(&mut ops.time_triggers, &mut views, &mut ops.events);
    for tab in &mut tabs {
        ops.playout.extend(tab.take_fired());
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
    /// The tabs the last Find All looked in, in its order: what Show's
    /// rundown index means.
    find_tabs: Vec<caspar_rundown_tabs::TabId>,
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
    /// As-run log writer, writing on a thread of its own (the folder may be
    /// on a NAS).
    pub as_run: AsRunThread,
    /// Every server's written commands: (address, port, subscription).
    written: Vec<(String, i32, Subscription<String>)>,
    /// `MediaInfoClient::getInstance()`: the Inspector asks it, a Library
    /// refresh empties it.
    pub media_info: Arc<Mutex<MediaInfoClient>>,
    refreshes: Option<Subscription<Event>>,
    devices: Option<Subscription<DeviceManagerEvent>>,
    /// Ops-only item fields, by row.
    pub extras: Extras,
    pub(crate) playout: Vec<OpsPlayout>,
    events: Vec<OpsEvent>,
    /// What the active rundown fired and stopped since the last pump, for
    /// the Simple Mode keys' tally.
    tallies: Vec<Tally>,
}

/// `RundownItemFiredEvent` / `RundownItemStoppedEvent` as the Simple Mode
/// grid hears them. The grid shows the active rundown: a row of another
/// tab (whose id may equal one of the active tab's) changes no key.
#[derive(Clone, Debug, PartialEq)]
pub enum Tally {
    /// The row went to air on a channel.
    Fired {
        /// The row.
        at: TabItem,
        /// Its channel.
        channel: i32,
    },
    /// The row stopped, or its channel (or layer) was cleared.
    Stopped {
        /// The row.
        at: TabItem,
        /// Its channel.
        channel: i32,
        /// Whether the whole channel was cleared.
        whole_channel: bool,
    },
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
    /// A rundown fired or stopped a row: the Simple Mode keys' tally
    /// follows on the next pump, if the row's tab is the one in front.
    pub fn tally(&mut self, tally: Tally) {
        self.tallies.push(tally);
    }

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
            find_tabs: Vec::new(),
            readiness: None,
            versions: None,
            time_triggers: TimeTriggers::new(),
            watch: WatchFolderPoller::new(),
            last_second: None,
            as_run: AsRunThread::new(),
            written: Vec::new(),
            media_info: Arc::new(Mutex::new(MediaInfoClient::new())),
            refreshes: None,
            devices: None,
            extras: Extras::new(),
            playout: Vec::new(),
            events: Vec::new(),
            tallies: Vec::new(),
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
            // Kept for the pump.
            OpsEvent::Status { .. }
            | OpsEvent::ExecuteItem { .. }
            | OpsEvent::PlayoutAction { .. }
            | OpsEvent::ChannelActivity { .. }
            | OpsEvent::InvokeItem { .. }
            | OpsEvent::ItemReselected { .. } => true,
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
        let tab = shown_tab(vm);
        let before = self.events.len();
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
        drop(rundown);
        self.resolve_row_events(vm, tab, before);
    }

    /// The events from `from` on that name a row by its id were posted over
    /// `tab`: they are carried out on that tab now, while the id still
    /// means that row. By the pump, another tab may be in front, whose row
    /// with the same number (ids count from 1 in every rundown) is another
    /// row altogether.
    fn resolve_row_events(&mut self, vm: &mut CoreRundownVm, tab: TabId, from: usize) {
        if from >= self.events.len() {
            return;
        }
        let posted = self.events.split_off(from);
        for event in posted {
            match event {
                OpsEvent::ExecuteItem { kind, item } => {
                    if let Some(id) = find_id_in(vm, tab, item) {
                        self.playout.push(OpsPlayout::Item {
                            at: TabItem::new(tab, id),
                            kind,
                            allow_preview_redirect: true,
                        });
                    }
                }
                OpsEvent::InvokeItem { item, function } => {
                    if let Some(id) = find_id_in(vm, tab, item) {
                        self.playout.push(OpsPlayout::Invoke {
                            at: TabItem::new(tab, id),
                            function,
                        });
                    }
                }
                OpsEvent::ItemReselected { item } => {
                    if let Some(id) = find_id_in(vm, tab, item) {
                        vm.edit_tab(tab, |r| r.set_current(Some(id)));
                    }
                }
                other @ (OpsEvent::Status { .. }
                | OpsEvent::OpenRundown { .. }
                | OpsEvent::PlayoutAction { .. }
                | OpsEvent::ChannelActivity { .. }) => self.events.push(other),
            }
        }
    }

    /// The menu commands of [`COMMANDS`], after [`Shell::run`] flipped their
    /// check marks. Returns whether it ran.
    #[allow(
        clippy::wildcard_enum_match_arm,
        reason = "menu commands: each part of the window handles its own; the menu sweep test (menu_hotkey_sweep) checks every command has a handler"
    )]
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
                time_triggers_over_all_tabs(ops, vm, |triggers, rundowns, events| {
                    triggers.set_armed(on, now, rundowns, events)
                });
            }
            // The layout rebuild is the shell's; the grid is laid out again.
            Command::SimpleMode => ops.simple.dirty = true,
            // Drawn by `panels::rundown`, which hands it to the rundown.
            Command::CompactView => {}
            _ => unreachable!("COMMANDS lists every command handled above"),
        }
        true
    }

    /// The rundowns Find and Replace looks in, as the original's
    /// `FindReplaceDialog::rundowns()` lists them: the one on screen alone
    /// ("This rundown"), or every open tab in the order the tabs were made
    /// with the one on screen first ("All open rundowns"). Runs `f` over
    /// them with where the one on screen stands, and has the tabs it changed
    /// built again. Returns the tabs, in the order `f` saw them.
    fn with_find_rundowns(
        &mut self,
        vm: &mut CoreRundownVm,
        f: impl FnOnce(
            &mut FindReplaceWindow,
            &mut [&mut dyn OpsRundown],
            Option<usize>,
            &mut Vec<OpsEvent>,
        ),
    ) -> Vec<caspar_rundown_tabs::TabId> {
        let Some(window) = self.find.as_mut() else {
            return Vec::new();
        };
        let active = vm.active_tab();
        let all = window.model.all_rundowns;
        let extras = &mut self.extras;
        let playout = &mut self.playout;
        let events = &mut self.events;
        let (order, touched) = vm.with_tabs(|tabs| {
            // The one on screen first, then the rest in the order made.
            let mut chosen: Vec<_> = tabs
                .iter_mut()
                .filter(|(id, _, _)| all || Some(*id) == active)
                .collect();
            if let Some(at) = chosen.iter().position(|(id, _, _)| Some(*id) == active) {
                let first = chosen.remove(at);
                chosen.insert(0, first);
            }
            let order: Vec<caspar_rundown_tabs::TabId> =
                chosen.iter().map(|(id, _, _)| *id).collect();
            let on_screen = (order.first().copied() == active && active.is_some()).then_some(0);
            let touched: Vec<std::cell::Cell<bool>> =
                order.iter().map(|_| std::cell::Cell::new(false)).collect();
            // Each tab brings its own ops-only fields. Find and Replace plays
            // nothing, so the tabs not on screen get queues of their own that
            // are thrown away.
            for tab in &order {
                extras.entry(*tab).or_default();
            }
            let mut own: HashMap<caspar_rundown_tabs::TabId, &mut TabExtras> = extras
                .iter_mut()
                .filter(|(tab, _)| order.contains(tab))
                .map(|(tab, e)| (*tab, e))
                .collect();
            let mut scratch: Vec<Vec<OpsPlayout>> = order.iter().map(|_| Vec::new()).collect();
            {
                let mut shared = Some(playout);
                let mut views: Vec<ShellRundown<'_>> = chosen
                    .iter_mut()
                    .zip(scratch.iter_mut())
                    .zip(touched.iter())
                    .filter_map(|((entry, own_queue), touched)| {
                        let (id, path, rundown) = &mut **entry;
                        let queue = match shared.take_if(|_| Some(*id) == active) {
                            Some(q) => q,
                            None => own_queue,
                        };
                        let extras = own.remove(id)?;
                        Some(ShellRundown::handed_out(
                            *id,
                            path.clone(),
                            rundown,
                            touched,
                            extras,
                            queue,
                        ))
                    })
                    .collect();
                let mut refs: Vec<&mut dyn OpsRundown> =
                    views.iter_mut().map(|v| v as &mut dyn OpsRundown).collect();
                f(window, &mut refs, on_screen, events);
            }
            let touched: Vec<caspar_rundown_tabs::TabId> = order
                .iter()
                .zip(&touched)
                .filter_map(|(&tab, changed)| changed.get().then_some(tab))
                .collect();
            (order, touched)
        });
        vm.tabs_changed(&touched);
        self.simple.dirty |= !touched.is_empty();
        order
    }

    /// Find and Replace's Find All, over the rundowns its options name.
    pub fn find_all(&mut self, vm: &mut CoreRundownVm) {
        let order = self.with_find_rundowns(vm, |window, rundowns, on_screen, _| {
            window.model.find_all(rundowns, on_screen);
        });
        self.find_tabs = order;
    }

    /// Find and Replace's Replace All, over the rundowns its options name.
    pub fn replace_all(&mut self, vm: &mut CoreRundownVm) {
        let order = self.with_find_rundowns(vm, |window, rundowns, on_screen, events| {
            window.model.replace_all(rundowns, on_screen, events);
        });
        self.find_tabs = order;
    }

    /// Show on a row Find All listed: its tab comes forward and the row
    /// becomes current (`FindReplaceDialog::showSelected`).
    fn show_found(&mut self, vm: &mut CoreRundownVm, index: usize, item: OpsId) {
        let Some(&tab) = self.find_tabs.get(index) else {
            return;
        };
        let Some(id) = vm
            .rundown_of(tab)
            .and_then(|r| r.tree().all().into_iter().find(|id| id.raw() == item))
        else {
            return;
        };
        vm.reveal(tab, id);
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
        // Find and Replace reads the rundowns only when a button asks: with
        // ten 2,000-item tabs open, copying them every frame would cost more
        // than a frame (item 289).
        let tab = shown_tab(vm);
        let before = self.events.len();
        if let Some(window) = self.find.as_mut() {
            let click = window.ui(ctx);
            let open = window.open;
            match click {
                FindReplaceClick::None => {}
                FindReplaceClick::FindAll => self.find_all(vm),
                FindReplaceClick::ReplaceAll => self.replace_all(vm),
                FindReplaceClick::Show((index, item)) => self.show_found(vm, index, item),
            }
            if !open {
                self.find = None;
                self.simple.dirty = true;
            }
        }
        if self.readiness.is_none() && self.versions.is_none() {
            self.resolve_row_events(vm, tab, before);
            return;
        }
        let mut rundown = ShellRundown::new(vm, &mut self.extras, &mut self.playout);
        if let Some(window) = self.readiness.as_mut() {
            let mut again = false;
            if let Some(item) = window.show(ctx, Some(&rundown), &mut again) {
                rundown.set_current(Some(item));
                self.simple.grid.item_selected(Some(item));
            }
            if again {
                rundown.commit();
                let missing = match &mut rundown.target {
                    Target::Vm { vm, .. } => ReadinessScan::of(vm, services),
                    Target::Tab { .. } => {
                        unreachable!("the readiness window is over the active tab")
                    }
                };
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
        drop(rundown);
        self.resolve_row_events(vm, tab, before);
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
                    // Ignored: a removed server's subscription ends with it; locks are
                    // not the as-run log's.
                    DeviceManagerEvent::DeviceRemoved
                    | DeviceManagerEvent::ChannelLockChanged { .. }
                    | DeviceManagerEvent::TimedLockTick { .. } => None,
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
            // A closed tab's extras go with it.
            let vm = &hosted.rundown.model;
            ops.extras.retain(|tab, _| vm.rundown_of(*tab).is_some());
            time_triggers_over_all_tabs(ops, vm, |triggers, rundowns, events| {
                if first {
                    triggers.start(now, rundowns, events);
                } else {
                    triggers.tick(now, rundowns, events);
                }
            });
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
            &mut ops.extras,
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
        // SimpleModeWidget's rundownItemFired / rundownItemStopped slots.
        let active = hosted.rundown.model.active_tab();
        for tally in std::mem::take(&mut hosted.ops.tallies) {
            let grid = &mut hosted.ops.simple.grid;
            match tally {
                Tally::Fired { at, channel } => {
                    if let Some(item) = active.and_then(|tab| at.in_tab(tab)) {
                        grid.item_fired(item.raw(), channel, &shell.config);
                    }
                }
                Tally::Stopped {
                    at,
                    channel,
                    whole_channel,
                } => {
                    if let Some(item) = active.and_then(|tab| at.in_tab(tab)) {
                        grid.item_stopped(item.raw(), channel, whole_channel);
                    }
                }
            }
        }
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
                    let tab = hosted.rundown.model.active_tab();
                    if let (Some(tab), Some(id)) = (tab, find_id(&hosted.rundown.model, item)) {
                        hosted.ops.playout.push(OpsPlayout::Item {
                            at: TabItem::new(tab, id),
                            kind,
                            allow_preview_redirect: true,
                        });
                    }
                }
                OpsEvent::InvokeItem { item, function } => {
                    let tab = hosted.rundown.model.active_tab();
                    if let (Some(tab), Some(id)) = (tab, find_id(&hosted.rundown.model, item)) {
                        hosted.ops.playout.push(OpsPlayout::Invoke {
                            at: TabItem::new(tab, id),
                            function,
                        });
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

/// Row `raw` of one tab's rundown.
fn find_id_in(vm: &CoreRundownVm, tab: TabId, raw: OpsId) -> Option<ItemId> {
    vm.rundown_of(tab)?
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

    /// Item 321: `SimpleModeWidget` hears `rundownItemFired` and
    /// `rundownItemStopped`, so a key lights while its row is on air and goes
    /// dark when it stops. The window dropped both effects, so no key ever
    /// lit. Rows of another tab (whose ids can equal the active tab's) light
    /// nothing.
    #[test]
    fn simple_mode_keys_light_while_their_row_is_on_air() {
        let (mut shell, mut hosted) = setup();
        let first = hosted.rundown.model.rundown().tree().top_level()[0];
        let channel = {
            use caspar_rundown::RundownCommand;
            hosted
                .rundown
                .model
                .rundown()
                .tree()
                .item(first)
                .command
                .channel()
        };
        let run = |hosted: &mut HostedPanels, shell: &mut Shell, kind: PlayoutType| {
            hosted.execute_playout(
                None,
                kind,
                caspar_rundown::ActionSource::KeyPress,
                Some(first),
                false,
            );
            hosted.play(None);
            let _ = hosted.pump(now(), None);
            OpsHost::pump(hosted, shell, None, now());
        };
        run(&mut hosted, &mut shell, PlayoutType::Play);
        assert!(hosted.ops.simple.grid.is_lit(first.raw(), channel));
        run(&mut hosted, &mut shell, PlayoutType::Stop);
        assert!(!hosted.ops.simple.grid.is_lit(first.raw(), channel));

        // A second tab, not the active one, plays a row with the same id.
        let active = hosted.rundown.model.active_tab();
        hosted
            .rundown
            .model
            .handle_event(&caspar_core::events::Event::from(
                caspar_core::events::NewRundownEvent,
            ));
        let other_tab = hosted.rundown.model.active_tab();
        let other = hosted.rundown.model.edit(|r| {
            let item = crate::rundown_vm::new_item("STILL", "Other", "x", "").unwrap();
            r.insert_item(item, caspar_rundown::Place::AfterCurrent)
        });
        hosted.rundown.model.cycle_tab(false);
        assert_eq!(hosted.rundown.model.active_tab(), active);
        hosted.execute_playout_in(
            None,
            other_tab,
            PlayoutType::Play,
            caspar_rundown::ActionSource::KeyPress,
            Some(other),
            false,
        );
        hosted.play(None);
        let _ = hosted.pump(now(), None);
        OpsHost::pump(&mut hosted, &mut shell, None, now());
        assert!(!hosted.ops.simple.grid.is_lit(other.raw(), channel));
        assert!(!hosted.ops.simple.grid.is_lit(first.raw(), channel));

        // Item 322: fired in the first tab, but the second is in front by
        // the time the tally reaches the grid: no key of it lights.
        hosted.execute_playout(
            None,
            PlayoutType::Play,
            caspar_rundown::ActionSource::KeyPress,
            Some(first),
            false,
        );
        hosted.play(None);
        let _ = hosted.pump(now(), None);
        hosted.rundown.model.cycle_tab(true);
        assert_eq!(hosted.rundown.model.active_tab(), other_tab);
        OpsHost::pump(&mut hosted, &mut shell, None, now());
        assert!(!hosted.ops.simple.grid.is_lit(first.raw(), channel));
    }

    /// Item 322: a row queued to play from one tab (Simple Mode, a time
    /// trigger) plays in that tab, even when another tab, whose rows have
    /// the same ids, is in front by then.
    #[test]
    fn a_queued_ops_playout_plays_in_its_own_tab_after_a_tab_switch() {
        let (_, mut hosted) = setup();
        let first_tab = hosted.rundown.model.active_tab().unwrap();
        let row = hosted.rundown.model.rundown().tree().top_level()[0];
        hosted.ops.playout.push(OpsPlayout::Item {
            at: TabItem::new(first_tab, row),
            kind: PlayoutType::Play,
            allow_preview_redirect: false,
        });
        hosted
            .rundown
            .model
            .handle_event(&caspar_core::events::Event::from(
                caspar_core::events::NewRundownEvent,
            ));
        let second_tab = hosted.rundown.model.active_tab().unwrap();
        let same = hosted.rundown.model.edit(|r| {
            let item = crate::rundown_vm::new_item("STILL", "Other", "x", "").unwrap();
            r.insert_item(item, caspar_rundown::Place::AfterCurrent)
        });
        assert_ne!(first_tab, second_tab);
        assert_eq!(same.raw(), row.raw(), "both tabs count their rows from 1");
        hosted.ops_playout(None);
        let active = |tab| {
            hosted
                .rundown
                .model
                .rundown_of(tab)
                .and_then(|r| r.tree().get(row))
                .is_some_and(|n| n.active)
        };
        assert!(active(first_tab));
        assert!(!active(second_tab));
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

    /// A frame: the clock-driven part (`App::logic`), then the window's.
    fn tick(hosted: &mut HostedPanels, shell: &mut Shell, now: DateTime<Local>) {
        OpsHost::background(hosted, &shell.config, None, now);
        OpsHost::pump(hosted, shell, None, now);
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
        let tab = vm.active_tab().unwrap();
        assert!(extras[&tab].get(&first.raw()).unwrap().simple.show);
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
        let data = item_data(vm.rundown(), &TabExtras::new(), template);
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

    /// Item 233: Check Before Going Live runs the real missing-media scan
    /// over the running client's database, as the C++ `MissingMediaScanner`
    /// does, and says media was not checked only when the warning is off.
    #[test]
    fn readiness_checks_media_through_the_running_client() {
        use caspar_db::models::{ConfigurationModel, DeviceModel};
        let services =
            Services::start(&caspar_core::client::DatabaseSource::Memory).expect("database");
        // The server's media folder is on this machine and the clip is not in it.
        let media = tempfile::tempdir().unwrap();
        services
            .core
            .database
            .insert_device(&DeviceModel {
                name: "server".into(),
                address: "127.0.0.1".into(),
                media_path: media.path().to_string_lossy().into_owned(),
                ..Default::default()
            })
            .unwrap();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut hosted = HostedPanels::new(&shell.config, Some(&services), false);
        let mut vm = CoreRundownVm::in_memory();
        vm.edit(|r| {
            r.tree_mut().insert(
                None,
                0,
                crate::rundown_vm::new_item("MOVIE", "Clip", "NOT_THERE", "server").unwrap(),
            );
        });
        hosted.rundown.model = vm;
        let check = |shell: &mut Shell, hosted: &mut HostedPanels| {
            shell.run(Command::CheckBeforeGoingLive);
            assert!(OpsHost::run(
                Command::CheckBeforeGoingLive,
                shell,
                hosted,
                Some(&services),
                now()
            ));
            let model = &hosted.ops.readiness.as_ref().expect("window").model;
            let media: Vec<_> = model
                .rows()
                .into_iter()
                .filter(|r| r.what == "Media")
                .map(|r| r.item)
                .collect();
            (media, model.summary())
        };

        let (media, summary) = check(&mut shell, &mut hosted);
        assert_eq!(media, ["Clip"], "{summary}");
        assert!(!summary.contains("were not checked"), "{summary}");

        services
            .core
            .database
            .update_configuration(&ConfigurationModel::new(0, "WarnMissingMedia", "false"));
        let (media, summary) = check(&mut shell, &mut hosted);
        assert!(media.is_empty(), "{media:?}");
        assert!(
            summary.ends_with(
                "Media and templates were not checked: the missing-media check is off in Settings."
            ),
            "{summary}"
        );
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
    // difference: ops/items-fired-simple-mode-shotbox-time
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
        tick(&mut hosted, &mut shell, now());
        assert!(shell.status.iter().any(|m| m.text.contains("ARMED")));
        let later = now() + chrono::Duration::seconds(2);
        tick(&mut hosted, &mut shell, later);
        assert_eq!(
            hosted.ops.take_playout(),
            [OpsPlayout::Item {
                at: TabItem::new(hosted.rundown.model.active_tab().unwrap(), first),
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
            at: TabItem::new(hosted.rundown.model.active_tab().unwrap(), template),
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

    // difference: ops/mediainfoclient-forget-runs-every-refreshlibraryevent-bus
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

    /// Opens another tab (File > New Rundown) with movie rows, which comes
    /// to the front. Its row ids count from 1 like every rundown's.
    fn second_tab(hosted: &mut HostedPanels, labels: &[&str]) -> caspar_rundown_tabs::TabId {
        let vm = &mut hosted.rundown.model;
        vm.handle_event(&Event::from(caspar_core::events::NewRundownEvent));
        vm.edit(|r| {
            for label in labels {
                let item = crate::rundown_vm::new_item("MOVIE", label, label, "Studio").unwrap();
                r.insert_item(item, caspar_rundown::Place::AfterCurrent);
            }
        });
        vm.active_tab().unwrap()
    }

    /// Deep review of #148, finding 1: an armed row in a tab that is not in
    /// front fires at its time, on its own tab (`TimeTriggers::tick` walks
    /// every rundown of the window).
    #[test]
    fn time_triggers_fire_in_a_tab_that_is_not_in_front() {
        let (mut shell, mut hosted) = setup();
        let first_tab = hosted.rundown.model.active_tab().unwrap();
        let armed = hosted.rundown.model.rundown().tree().top_level()[0];
        hosted.rundown.model.edit(|r| {
            let node = r.tree_mut().get_mut(armed).unwrap();
            node.item.command.base_mut().set_fire_at("12:00:01");
        });
        let front = second_tab(&mut hosted, &["Weather", "Sports"]);
        assert_ne!(front, first_tab);
        assert!(menu(&mut shell, &mut hosted, Command::ArmTimeTriggers));
        tick(&mut hosted, &mut shell, now());
        assert!(hosted.ops.take_playout().is_empty(), "not yet");
        tick(
            &mut hosted,
            &mut shell,
            now() + chrono::Duration::seconds(2),
        );
        assert_eq!(
            hosted.ops.take_playout(),
            [OpsPlayout::Item {
                at: TabItem::new(first_tab, armed),
                kind: PlayoutType::Play,
                allow_preview_redirect: false
            }]
        );
        assert_eq!(
            hosted.rundown.model.active_tab(),
            Some(front),
            "no tab switch"
        );
    }

    /// A time trigger's row plays on its own tab's player, not on the
    /// rundown in front.
    #[test]
    fn a_time_trigger_in_a_background_tab_plays_there() {
        let (_, mut hosted) = setup();
        let first_tab = hosted.rundown.model.active_tab().unwrap();
        let row = hosted.rundown.model.rundown().tree().top_level()[0];
        second_tab(&mut hosted, &["Weather"]);
        hosted.ops.playout.push(OpsPlayout::Item {
            at: TabItem::new(first_tab, row),
            kind: PlayoutType::Play,
            allow_preview_redirect: false,
        });
        hosted.ops_playout(None);
        let tabs = hosted.onair_event_tabs();
        assert!(!tabs.is_empty(), "the row played");
        assert!(
            tabs.iter().all(|&tab| tab == Some(first_tab)),
            "on the row's own tab, not the one in front: {tabs:?}"
        );
    }

    /// Deep review of #148, finding 2: ops-only fields stay with their tab.
    /// Row ids count from 1 in every rundown, so tab B's row 1 must not see
    /// tab A's row 1 fields, and looking at B must not wipe A's.
    #[test]
    fn extras_stay_with_their_tab() {
        let (_, mut hosted) = setup();
        let mut playout = Vec::new();
        let first_tab = hosted.rundown.model.active_tab().unwrap();
        let a_row = hosted.rundown.model.rundown().tree().all()[0];
        {
            let vm = &mut hosted.rundown.model;
            let mut rundown = ShellRundown::new(vm, &mut hosted.ops.extras, &mut playout);
            rundown.item_mut(a_row.raw()).unwrap().html_url = Some("http://a/".into());
        }
        let second = second_tab(&mut hosted, &["Weather", "Sports", "News", "Close"]);
        let b_ids: Vec<u64> = hosted
            .rundown
            .model
            .rundown()
            .tree()
            .all()
            .iter()
            .map(|id| id.raw())
            .collect();
        assert!(b_ids.contains(&a_row.raw()), "both tabs have this row id");
        {
            let vm = &mut hosted.rundown.model;
            let rundown = ShellRundown::new(vm, &mut hosted.ops.extras, &mut playout);
            assert_eq!(rundown.item(a_row.raw()).unwrap().html_url, None);
        }
        assert_eq!(
            hosted.ops.extras[&first_tab][&a_row.raw()]
                .html_url
                .as_deref(),
            Some("http://a/"),
            "the other tab's fields are kept"
        );
        // Back on the first tab, the row has its field again.
        caspar_panel_rundown::RundownViewModel::apply(
            &mut hosted.rundown.model,
            caspar_panel_rundown::model::RundownAction::SelectTab { pane: 0, index: 0 },
        );
        assert_eq!(hosted.rundown.model.active_tab(), Some(first_tab));
        {
            let vm = &mut hosted.rundown.model;
            let rundown = ShellRundown::new(vm, &mut hosted.ops.extras, &mut playout);
            assert_eq!(
                rundown.item(a_row.raw()).unwrap().html_url.as_deref(),
                Some("http://a/")
            );
        }
        // A closed tab's fields go with it at the next look at the clock.
        hosted.rundown.model.finish_close(second);
        hosted.ops.extras.entry(second).or_default();
        let (mut shell, _) = setup();
        tick(&mut hosted, &mut shell, now());
        assert!(!hosted.ops.extras.contains_key(&second));
    }
    // difference: ops/run-writer-hears-every-command-through
    #[test]
    fn the_as_run_log_hears_every_written_command() {
        let (mut shell, mut hosted) = setup();
        let dir = tempfile::tempdir().unwrap();
        shell
            .config
            .set("AsRunFolder", dir.path().to_str().unwrap());
        let written = caspar_core::Bus::<String>::new();
        hosted
            .ops
            .written
            .push(("10.0.0.9".into(), 5250, written.subscribe()));
        written.publish("PLAY 1-10 \"AMB\" LOOP ".into());
        written.publish("INFO 1".into());
        tick(&mut hosted, &mut shell, now());
        // Written on the as-run thread (item 268): wait for it.
        hosted.ops.as_run.flush();
        let text = std::fs::read_to_string(dir.path().join("AsRun_2026-12-10.csv")).unwrap();
        // One line, for the playout command only, by address:port (no
        // server of that name).
        let lines: Vec<_> = text.lines().skip(1).collect();
        assert_eq!(lines.len(), 1, "{text}");
        assert!(
            lines[0].ends_with(",10.0.0.9:5250,1,10,Play,AMB,\"PLAY 1-10 \"\"AMB\"\" LOOP\""),
            "{text}"
        );
    }

    /// Deep review of #251: a Simple Mode key plays the row of the tab the
    /// grid was drawn over, even when another tab (with a row of the same
    /// number) comes to the front before the pump.
    #[test]
    fn a_simple_mode_key_plays_its_own_tabs_row_after_a_tab_switch() {
        let (mut shell, mut hosted) = setup();
        let first_tab = hosted.rundown.model.active_tab().unwrap();
        let row = hosted.rundown.model.rundown().tree().top_level()[0];
        // The grid's key for the row, pressed over the first tab.
        let before = hosted.ops.events.len();
        hosted.ops.events.push(OpsEvent::ExecuteItem {
            kind: PlayoutType::Play,
            item: row.raw(),
        });
        hosted
            .ops
            .resolve_row_events(&mut hosted.rundown.model, first_tab, before);
        // Then, in the same frame, another rundown with the same row ids
        // opens in front.
        let front = second_tab(&mut hosted, &["Weather", "Sports", "News", "Close"]);
        assert!(hosted
            .rundown
            .model
            .rundown()
            .tree()
            .all()
            .iter()
            .any(|id| id.raw() == row.raw()));
        OpsHost::pump(&mut hosted, &mut shell, None, now());
        assert_eq!(
            hosted.ops.take_playout(),
            [OpsPlayout::Item {
                at: TabItem::new(first_tab, row),
                kind: PlayoutType::Play,
                allow_preview_redirect: true
            }]
        );
        assert_ne!(front, first_tab);
    }
}
