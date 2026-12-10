//! The Inspector in the shell: `MainWindow`'s inspector wiring and
//! `InspectorUndo`'s place in it.
//!
//! [`InspectorHosting`] owns the Inspector and Simple Mode inspector panels
//! (caspar-panel-inspector) and their undo watcher. Each frame it hands them
//! the hosted rundown's selection (a click on the current row sends it again
//! unless it was sent less than 500 ms ago, as `sendItemSelected` does) and
//! the Library's (`LibraryItemSelectedEvent` from the bus), and lets them
//! read and write the selected rows through [`Bridge`], the shell's
//! [`InspectorHost`]:
//!
//! - **Items.** Property reads and writes go to the row's command in the
//!   hosted rundown (`caspar-rundown`), by the Inspector's property names
//!   ([`Inspected`]). The rundown view is rebuilt after each write.
//! - **Undo.** Work on a field is one undo step on the rundown's own undo
//!   stack: the rundown's edit capture (`begin_edit_capture`) is opened before
//!   the field's first change and recorded as `"Edit <item>"` when work moves
//!   to another field, the selection changes, a rundown operation starts, or
//!   Ctrl+Z / Ctrl+Y is pressed, as `InspectorUndo` does.
//! - **Events.** What the Inspector fires reaches the rows the way the
//!   original's `EventManager` events reach the selected row widgets: a new
//!   label, device or target is written to every selected row; Preview makes
//!   the selected mixer rows play (`Rundown::preview_event`, PR #82); a status
//!   text goes to the status bar. Invoke and Update are queued for the play
//!   wiring in [`InspectorHosting::take_playout_requests`].
//! - **Data.** Lists, settings, servers, formats and the library come from the
//!   running client's database and device manager when the window has one,
//!   and from the shell's mock data otherwise. Template function scans, the
//!   template text and OGraf manifests are read from disk with caspar-common's
//!   rules.

use std::collections::HashMap;
use std::path::Path;

use caspar_commands::Command;
use caspar_common::{ograf_manifest, template_scan, time_trigger_rules};
use caspar_core::{Event, Subscription};
use caspar_panel_inspector::command_props;
use caspar_panel_inspector::deps::{
    DeviceInfo, FormatInfo, InspectorEvent, InspectorHost, ItemId as PanelId, ItemKind,
    LibraryItem, ListKind, OgrafField, OgrafManifest, PlayoutType, TemplateScanRead, Value,
};
use caspar_panel_inspector::panel::InspectorPanel;
use caspar_panel_inspector::section::{Ctx, Section, Selection};
use caspar_panel_inspector::simple_inspector::SimpleInspector;
use caspar_panel_inspector::undo::{
    is_undo_or_redo, step_description, take_probed, InspectorUndo, TreeId, UndoTarget,
};
use caspar_rundown::{BasicCommand, ItemId, RundownCommand};
use chrono::Timelike;
use eframe::egui;

use crate::hosted::ShellHost;
use crate::rundown_vm::CoreRundownVm;
use crate::shell::StatusMessage;

/// The one rundown the shell has open, as the undo watcher names it.
const TREE: TreeId = 1;

/// A rundown row's command, read and written by the Inspector's property
/// names (`"transitionDuration"`, `"loop"`, ...).
pub trait Inspected {
    /// The property, or [`Value::None`] when the command has no such property.
    fn get(&self, property: &str, now: chrono::NaiveTime) -> Value;
    /// Writes the property; false when the command has no such property.
    fn set(&mut self, property: &str, value: &Value) -> bool;
}

/// The real commands: every property of every type, through caspar-commands.
impl Inspected for Command {
    fn get(&self, property: &str, now: chrono::NaiveTime) -> Value {
        match (self, property) {
            (Command::Gateway(gateway), "effectiveExitLabel") => Value::Text(
                gateway
                    .effective_exit_label(
                        now.num_seconds_from_midnight() * 1000 + now.nanosecond() / 1_000_000,
                    )
                    .to_string(),
            ),
            _ => command_props::get(self, property),
        }
    }

    fn set(&mut self, property: &str, value: &Value) -> bool {
        command_props::set(self, property, value)
    }
}

/// The stand-in command the hosted rundown runs on until the real commands
/// are joined on (see DIFFERENCES.md): the properties it carries. The rest
/// read as nothing and are not kept.
impl Inspected for BasicCommand {
    fn get(&self, property: &str, now: chrono::NaiveTime) -> Value {
        if let Some(g) = &self.gateway {
            let value = match property {
                "gatewayId" => Some(Value::Text(g.gateway_id.clone())),
                "isExit" => Some(Value::Bool(g.is_exit)),
                "exitLabel" => Some(Value::Text(g.exit_label.clone())),
                "selectedExitLabel" => Some(Value::Text(g.selected_exit_label.clone())),
                "conditionEnabled" => Some(Value::Bool(g.condition_enabled)),
                "conditionOperator" => Some(Value::Int(g.condition_operator)),
                "conditionHour" => Some(Value::Int(g.condition_hour)),
                "conditionMinute" => Some(Value::Int(g.condition_minute)),
                "conditionSecond" => Some(Value::Int(g.condition_second)),
                "conditionExitLabel" => Some(Value::Text(g.condition_exit_label.clone())),
                "effectiveExitLabel" => {
                    let ms = now.num_seconds_from_midnight() * 1000 + now.nanosecond() / 1_000_000;
                    Some(Value::Text(g.effective_exit_label(ms).to_string()))
                }
                _ => None,
            };
            if let Some(value) = value {
                return value;
            }
        }
        match property {
            "channel" => Value::Int(RundownCommand::channel(self)),
            "baseChannel" => Value::Int(self.channel),
            "videolayer" => Value::Int(self.videolayer),
            "duration" => Value::Int(self.duration),
            "allowGpi" => Value::Bool(self.allow_gpi),
            "disabled" => Value::Bool(self.disabled),
            "cloneGroupId" => Value::Text(self.clone_group_id.clone()),
            "triggerBank" => Value::Int(self.trigger_bank),
            "storyId" => Value::Text(self.story_id.clone()),
            "autoPlay" => Value::Bool(self.auto_play),
            "loop" => Value::Bool(self.group_loop),
            "treatAsDropdown" => Value::Bool(self.treat_as_dropdown),
            "dropdownIndex" => Value::Int(self.dropdown_index),
            "note" => Value::Text(self.note.clone()),
            _ => Value::None,
        }
    }

    fn set(&mut self, property: &str, value: &Value) -> bool {
        if let Some(g) = &mut self.gateway {
            match property {
                "gatewayId" => g.gateway_id = value.as_text(),
                "isExit" => g.is_exit = value.as_bool(),
                "exitLabel" => g.exit_label = value.as_text(),
                "selectedExitLabel" => g.selected_exit_label = value.as_text(),
                "conditionEnabled" => g.condition_enabled = value.as_bool(),
                "conditionOperator" => g.condition_operator = value.as_int(),
                "conditionHour" => g.condition_hour = value.as_int(),
                "conditionMinute" => g.condition_minute = value.as_int(),
                "conditionSecond" => g.condition_second = value.as_int(),
                "conditionExitLabel" => g.condition_exit_label = value.as_text(),
                _ => return self.set_own(property, value),
            }
            return true;
        }
        self.set_own(property, value)
    }
}

trait SetOwn {
    fn set_own(&mut self, property: &str, value: &Value) -> bool;
}

impl SetOwn for BasicCommand {
    fn set_own(&mut self, property: &str, value: &Value) -> bool {
        match property {
            // Setting the channel clears a preview override, as setChannel does.
            "channel" => {
                self.channel = value.as_int();
                self.channel_override = 0;
            }
            "videolayer" => self.videolayer = value.as_int(),
            "duration" => self.duration = value.as_int(),
            "allowGpi" => self.allow_gpi = value.as_bool(),
            "disabled" => self.disabled = value.as_bool(),
            "triggerBank" => self.trigger_bank = value.as_int(),
            "storyId" => self.story_id = value.as_text(),
            "autoPlay" => self.auto_play = value.as_bool(),
            "loop" => self.group_loop = value.as_bool(),
            "treatAsDropdown" => self.treat_as_dropdown = value.as_bool(),
            "dropdownIndex" => self.dropdown_index = value.as_int(),
            "note" => self.note = value.as_text(),
            _ => return false,
        }
        true
    }
}

/// The property a new target is written to, per row type
/// (`targetChanged` of the row widgets that have one).
fn target_property(type_name: &str) -> Option<&'static str> {
    Some(match type_name {
        "MOVIE" => "videoName",
        "STILL" => "imageName",
        "AUDIO" => "audioName",
        "TEMPLATE" => "templateName",
        "IMAGESCROLLER" => "imageScrollerName",
        // File Recorder rows take the name only.
        "FILERECORDER" => return None,
        _ => return None,
    })
}

/// Whether a row widget of this type answers `targetChanged` at all.
fn takes_target(type_name: &str) -> bool {
    matches!(
        type_name,
        "MOVIE" | "STILL" | "AUDIO" | "TEMPLATE" | "IMAGESCROLLER" | "FILERECORDER"
    )
}

/// The Inspector panels the shell hosts, and what they keep between frames.
#[derive(Default)]
pub struct InspectorHosting {
    pub panel: InspectorPanel,
    pub simple: SimpleInspector,
    undo: InspectorUndo,
    /// The rundown selection last handed to the panels.
    sent: Sent,
    /// `EventManager::inspectorTargetGeneration`: moves on when the Inspector
    /// is pointed at something else (a Library row), so the rundown row it
    /// showed before is sent again however soon it is clicked.
    generation: u64,
    /// The Library's selections, from the bus (with a running client).
    library: Option<Subscription<Event>>,
    /// Invoke and Update asked for by the Inspector, for the play wiring.
    playout: Vec<PlayoutType>,
    scans: template_scan::Cache,
    /// The media line's scanner lookups.
    pub media: crate::host::media_info::MediaLookups,
}

impl InspectorHosting {
    pub fn new() -> Self {
        InspectorHosting {
            simple: SimpleInspector::new(),
            ..Self::default()
        }
    }

    /// `ExecutePlayoutEvent`s the Inspector fired (Invoke from the invoke
    /// list, Update from the template data), oldest first. Each is for the
    /// rundown's current row.
    pub fn take_playout_requests(&mut self) -> Vec<PlayoutType> {
        std::mem::take(&mut self.playout)
    }

    /// Requests nothing took since the last frame are reported, not kept:
    /// until the play wiring takes them, Invoke and Update only say so.
    fn report_unclaimed(&mut self, shell: &mut ShellHost<'_>) {
        for playout in self.playout.drain(..) {
            let what = match playout {
                PlayoutType::Invoke => "Invoke",
                _ => "Update",
            };
            shell.shell.status.push(StatusMessage::timed(
                format!("{what}: waits for the part of the client that does it"),
                3000,
            ));
        }
    }

    /// The Inspector panel, for one frame.
    pub fn ui(&mut self, ui: &mut egui::Ui, vm: &mut CoreRundownVm, shell: &mut ShellHost<'_>) {
        self.report_unclaimed(shell);
        let ctx = ui.ctx().clone();
        let mut undo = std::mem::take(&mut self.undo);
        let (mut playout, mut scans) = self.take_bridge_state();
        let mut media = std::mem::take(&mut self.media);
        let mut bridge = Bridge::new(vm, shell, &mut playout, &mut scans, Some(ctx));
        bridge.media = Some(&mut media);
        self.sync(&mut undo, &mut bridge);
        bridge.undo = Some(undo);
        self.panel.ui(ui, &mut bridge);
        let mut undo = bridge.undo.take().unwrap_or_default();
        for event in self.panel.take_field_events() {
            undo.field_event(event, &mut bridge);
        }
        self.undo = undo;
        self.playout = playout;
        self.scans = scans;
        self.media = media;
    }

    /// What a [`Bridge`] borrows, taken out for the frame so the panels can
    /// be borrowed beside it.
    fn take_bridge_state(&mut self) -> (Vec<PlayoutType>, template_scan::Cache) {
        (
            std::mem::take(&mut self.playout),
            std::mem::take(&mut self.scans),
        )
    }

    /// The Simple Mode inspector, for one frame.
    pub fn simple_ui(
        &mut self,
        ui: &mut egui::Ui,
        vm: &mut CoreRundownVm,
        shell: &mut ShellHost<'_>,
    ) {
        self.report_unclaimed(shell);
        let ctx = ui.ctx().clone();
        let mut undo = std::mem::take(&mut self.undo);
        let (mut playout, mut scans) = self.take_bridge_state();
        let mut bridge = Bridge::new(vm, shell, &mut playout, &mut scans, Some(ctx));
        self.sync(&mut undo, &mut bridge);
        self.undo = undo;
        let selection = bridge.selection();
        let mut out = Vec::new();
        let mut cx = Ctx {
            host: &mut bridge,
            selection: selection.as_ref(),
            out: &mut out,
        };
        self.simple.ui(ui, &mut cx);
        for event in out {
            bridge.emit(event);
        }
        self.playout = playout;
        self.scans = scans;
    }

    /// Hands the Library's and the rundown's selections to both panels, and
    /// keeps the undo watcher in step with the rundown: with no capture left
    /// (a rundown operation or an undo took it), the gesture in progress is
    /// over.
    fn sync(&mut self, undo: &mut InspectorUndo, bridge: &mut Bridge<'_, '_>) {
        if undo.is_pending() && !bridge.vm.rundown().has_edit_capture() {
            undo.commit(bridge);
        }
        if bridge.ctx.as_ref().is_some_and(is_undo_or_redo) {
            undo.undo_or_redo_shortcut(bridge);
            bridge.commit_open_capture();
        }
        self.library_selections(undo, bridge);
        self.rundown_selection(undo, bridge);
    }

    /// `libraryItemSelected`: the Inspector shows the Library row, and
    /// `InspectorUndo` records the gesture in progress first.
    fn library_selections(&mut self, undo: &mut InspectorUndo, bridge: &mut Bridge<'_, '_>) {
        if self.library.is_none() {
            self.library = bridge.services().map(|services| {
                services
                    .core
                    .events
                    .subscribe_where(|e| matches!(e, Event::LibraryItemSelected(_)))
            });
        }
        let Some(bus) = self.library.as_mut() else {
            return;
        };
        for event in bus.drain() {
            let Event::LibraryItemSelected(event) = event else {
                continue;
            };
            let Some(model) = event.model else {
                continue;
            };
            let library = model.0.lock().unwrap_or_else(|p| p.into_inner()).clone();
            self.library_item_selected(undo, bridge, &library);
        }
    }

    /// One Library selection, as both panels and the undo watcher take it.
    fn library_item_selected(
        &mut self,
        undo: &mut InspectorUndo,
        bridge: &mut Bridge<'_, '_>,
        library: &LibraryItem,
    ) {
        undo.commit(bridge);
        bridge.commit_open_capture();
        self.generation += 1;
        self.panel.library_item_selected(bridge, library);
        let mut out = Vec::new();
        let mut cx = Ctx {
            host: bridge,
            selection: None,
            out: &mut out,
        };
        self.simple.library_item_selected(&mut cx, library);
        for event in out {
            bridge.emit(event);
        }
    }

    /// `sendItemSelected` and the `rundownItemSelected` / `emptyRundown`
    /// slots: a new selection, or a click on the current row, reaches both
    /// panels, except the same selection again within [`RESEND_MS`].
    fn rundown_selection(&mut self, undo: &mut InspectorUndo, bridge: &mut Bridge<'_, '_>) {
        let now = (
            bridge.vm.rundown().current(),
            bridge.vm.rundown().selected().to_vec(),
        );
        let selects = bridge.vm.select_count();
        let changed = self.sent.selection.as_ref() != Some(&now);
        let clicked = self.sent.selects != selects;
        self.sent.selects = selects;
        if !changed && !clicked {
            return;
        }
        let now_ms = bridge.now_millis();
        if !changed
            && now_ms - self.sent.at_ms < RESEND_MS
            && self.generation == self.sent.generation
        {
            return;
        }
        // The gesture in progress is recorded first. The selection has
        // already moved, so the step is named after the newly selected row,
        // as the original's is: its `rundownItemSelected` comes from
        // `currentItemChanged`, when the tree's current item is the new row.
        undo.commit(bridge);
        bridge.commit_open_capture();
        self.sent.selection = Some(now);
        self.sent.at_ms = now_ms;
        self.sent.generation = self.generation;
        bridge.ids = bridge
            .vm
            .rundown()
            .tree()
            .all()
            .into_iter()
            .map(|id| (id.raw(), id))
            .collect();
        if bridge.vm.rundown().tree().is_empty() {
            self.panel.empty_rundown(bridge);
        } else {
            let selection = bridge.selection();
            self.panel.rundown_item_selected(bridge, selection);
        }
        let selection = bridge.selection();
        let mut out = Vec::new();
        let mut cx = Ctx {
            host: bridge,
            selection: selection.as_ref(),
            out: &mut out,
        };
        self.simple.rundown_item_selected(&mut cx);
        for event in out {
            bridge.emit(event);
        }
    }
}

/// `RundownTreeWidget::lastSelection`.
#[derive(Default)]
struct Sent {
    /// Current row, selected rows; `None` before the first send.
    selection: Option<(Option<ItemId>, Vec<ItemId>)>,
    /// [`CoreRundownVm::select_count`] when last looked at.
    selects: u64,
    at_ms: i64,
    generation: u64,
}

/// `sendItemSelected` drops a selection sent again within this long, unless
/// the Inspector was pointed elsewhere in between.
const RESEND_MS: i64 = 500;

/// The shell as the Inspector's host, for one frame.
pub struct Bridge<'a, 'b> {
    vm: &'a mut CoreRundownVm,
    shell: &'a mut ShellHost<'b>,
    playout: &'a mut Vec<PlayoutType>,
    scans: &'a mut template_scan::Cache,
    ctx: Option<egui::Context>,
    /// Panel ids to rundown ids. Rows are numbered for the rundown's life,
    /// so the map is rebuilt only when the rows may have changed.
    ids: HashMap<u64, ItemId>,
    /// The undo watcher while the panel draws, so a write can first hand
    /// it the field events reported before it ([`Bridge::set`]).
    undo: Option<InspectorUndo>,
    /// The scanner lookups while the Inspector panel draws.
    media: Option<&'a mut crate::host::media_info::MediaLookups>,
}

impl<'a, 'b> Bridge<'a, 'b> {
    pub fn new(
        vm: &'a mut CoreRundownVm,
        shell: &'a mut ShellHost<'b>,
        playout: &'a mut Vec<PlayoutType>,
        scans: &'a mut template_scan::Cache,
        ctx: Option<egui::Context>,
    ) -> Self {
        let ids = vm
            .rundown()
            .tree()
            .all()
            .into_iter()
            .map(|id| (id.raw(), id))
            .collect();
        Bridge {
            vm,
            shell,
            playout,
            scans,
            ctx,
            ids,
            undo: None,
            media: None,
        }
    }

    fn id(&self, item: PanelId) -> Option<ItemId> {
        self.ids
            .get(&item)
            .copied()
            .filter(|&id| self.vm.rundown().tree().contains(id))
    }

    fn now(&self) -> chrono::NaiveTime {
        self.shell.now.with_timezone(&chrono::Local).time()
    }

    /// What the Inspector shows: the rundown's current row, with every
    /// selected row for a multiple selection (`getAllCommands`).
    pub fn selection(&self) -> Option<Selection> {
        let r = self.vm.rundown();
        let current = r.current().filter(|&id| r.tree().contains(id))?;
        let item = r.tree().item(current);
        let kind = ItemKind::from_type(&item.type_name)?;
        let mut all: Vec<PanelId> = r
            .selected()
            .iter()
            .filter(|&&id| r.tree().contains(id))
            .map(|id| id.raw())
            .collect();
        if !all.contains(&current.raw()) {
            all.insert(0, current.raw());
        }
        Some(Selection {
            item: current.raw(),
            kind,
            library: LibraryItem {
                label: item.label.clone(),
                name: item.name.clone(),
                device_name: item.device_name.clone(),
                r#type: item.type_name.clone(),
                ..LibraryItem::default()
            },
            all,
        })
    }

    /// Records an Inspector edit that is still open on the rundown, under
    /// the current row's name.
    fn commit_open_capture(&mut self) {
        if self.vm.rundown().has_edit_capture() {
            let description = step_description(self.current_item_label(TREE));
            self.vm.edit(|r| r.commit_edit_capture_as(&description));
        }
    }

    /// Opens the rundown's edit capture, named after the current row in case
    /// a rundown operation records it before the Inspector does.
    fn open_capture(&mut self) {
        let description = step_description(self.current_item_label(TREE));
        self.vm.edit(|r| r.begin_edit_capture(&description));
    }

    /// The rows a row-widget event is for: the selected rows of the rundown
    /// (`if (!this->selected) return;`).
    fn selected_rows(&self) -> Vec<ItemId> {
        let r = self.vm.rundown();
        let mut rows: Vec<ItemId> = r.selected().to_vec();
        if rows.is_empty() {
            rows.extend(r.current());
        }
        rows.retain(|&id| r.tree().contains(id));
        rows
    }

    fn edit_selected(&mut self, f: impl Fn(&mut caspar_rundown::Item<BasicCommand>)) {
        let rows = self.selected_rows();
        if rows.is_empty() {
            return;
        }
        self.begin_change();
        self.vm.edit(|r| {
            for id in rows {
                f(&mut r.tree_mut().node_mut(id).item);
            }
        });
    }

    /// Before a write: the field events reported so far go to the undo
    /// watcher, so the capture a new field starts is taken before the field
    /// changes anything; and a write no field reported (a dialog, a drop)
    /// still opens one.
    fn begin_change(&mut self) {
        if let (Some(mut undo), Some(ctx)) = (self.undo.take(), self.ctx.clone()) {
            for event in take_probed(&ctx) {
                undo.field_event(event, self);
            }
            self.undo = Some(undo);
        }
        if !self.vm.rundown().has_edit_capture() {
            self.open_capture();
        }
    }

    fn services(&self) -> Option<&crate::services::Services> {
        self.shell.services
    }

    fn db(&self) -> Option<&caspar_db::Database> {
        self.services().map(|s| s.core.database.as_ref())
    }

    fn status(&mut self, text: String, timeout_ms: i32) {
        let message = if timeout_ms > 0 {
            StatusMessage::timed(text, timeout_ms as u64)
        } else {
            StatusMessage::new(text)
        };
        self.shell.shell.status.push(message);
    }
}

impl InspectorHost for Bridge<'_, '_> {
    fn media_info(
        &mut self,
        device: &str,
        name: &str,
        still: bool,
    ) -> caspar_panel_inspector::deps::Pending<Option<caspar_panel_inspector::deps::MediaInfo>>
    {
        let now_ms = self.shell.now.timestamp_millis();
        let help = self.shell.help;
        let setting = self.shell.shell.config.get("ScannerPort").to_string();
        let devices = crate::host::ops::ShellDevices(self.shell.services);
        match self.media.as_deref_mut() {
            Some(media) => media.lookup(
                &devices,
                |server| help.and_then(|h| h.server_executable(server)),
                &setting,
                device,
                name,
                still,
                now_ms,
            ),
            None => caspar_panel_inspector::deps::Pending::Ready(None),
        }
    }

    fn kind(&self, item: PanelId) -> Option<ItemKind> {
        let id = self.id(item)?;
        ItemKind::from_type(&self.vm.rundown().tree().item(id).type_name)
    }

    fn get(&self, item: PanelId, property: &str) -> Value {
        let Some(id) = self.id(item) else {
            return Value::None;
        };
        self.vm
            .rundown()
            .tree()
            .command(id)
            .get(property, self.now())
    }

    fn set(&mut self, item: PanelId, property: &str, value: Value) {
        let Some(id) = self.id(item) else {
            return;
        };
        self.begin_change();
        self.vm.edit(|r| {
            r.tree_mut().command_mut(id).set(property, &value);
        });
    }

    fn list(&self, list: ListKind) -> Vec<String> {
        let services = self.services();
        let Some(db) = self.db().or_else(|| fresh_database()) else {
            return Vec::new();
        };
        match list {
            ListKind::Tween => db.get_tweens().into_iter().map(|m| m.value).collect(),
            ListKind::Transition => db.get_transitions().into_iter().map(|m| m.value).collect(),
            ListKind::Direction => db.get_directions().into_iter().map(|m| m.value).collect(),
            ListKind::BlendMode => db.get_blend_modes().into_iter().map(|m| m.value).collect(),
            ListKind::Chroma => db.get_chromas().into_iter().map(|m| m.value).collect(),
            ListKind::Format => db.get_formats().into_iter().map(|m| m.name).collect(),
            ListKind::OscOutput => db.get_osc_outputs().into_iter().map(|m| m.name).collect(),
            // Shadow systems are not offered (`deviceAdded`).
            ListKind::Device => match services {
                Some(services) => services
                    .core
                    .devices
                    .device_models()
                    .into_iter()
                    .filter(|d| d.shadow != "Yes")
                    .map(|d| d.name)
                    .collect(),
                None => self.shell.servers.iter().map(|s| s.name.clone()).collect(),
            },
        }
    }

    fn config(&self, name: &str) -> String {
        self.shell.shell.config.get(name).to_string()
    }

    fn set_config(&mut self, name: &str, value: &str) {
        self.shell.shell.config.set(name, value);
        self.shell
            .writes
            .push((name.to_string(), value.to_string()));
    }

    fn device(&self, name: &str) -> Option<DeviceInfo> {
        match self.services() {
            Some(services) => services.core.devices.device_model_by_name(name),
            None => self
                .shell
                .servers
                .iter()
                .find(|s| s.name == name)
                .map(|s| DeviceInfo {
                    name: s.name.clone(),
                    channels: s.channels,
                    channel_formats: vec!["1080i5000"; s.channels.max(1) as usize].join(","),
                    ..DeviceInfo::default()
                }),
        }
    }

    fn format(&self, name: &str) -> FormatInfo {
        match self.db().or_else(|| fresh_database()) {
            Some(db) => db.get_format(name),
            None => FormatInfo::default(),
        }
    }

    fn library_names(&self, device_id: i32, kind: &str) -> Vec<String> {
        let Some(db) = self.db() else {
            return Vec::new();
        };
        db.get_library_by_device_id(device_id)
            .into_iter()
            .filter(|m| m.r#type == kind)
            .map(|m| m.name)
            .collect()
    }

    fn emit(&mut self, event: InspectorEvent) {
        match event {
            InspectorEvent::LabelChanged(label) => {
                self.edit_selected(|item| item.label = label.clone());
            }
            InspectorEvent::DeviceChanged(device) => {
                if !device.is_empty() {
                    self.edit_selected(|item| item.device_name = device.clone());
                }
            }
            InspectorEvent::TargetChanged(target) => {
                let rows = self.selected_rows();
                self.begin_change();
                self.vm.edit(|r| {
                    for id in rows {
                        let item = &mut r.tree_mut().node_mut(id).item;
                        if !takes_target(&item.type_name) {
                            continue;
                        }
                        item.name = target.clone();
                        if let Some(property) = target_property(&item.type_name) {
                            item.command.set(property, &Value::Text(target.clone()));
                        }
                    }
                });
            }
            InspectorEvent::Preview => self.vm.edit(|r| r.preview_event()),
            InspectorEvent::Statusbar(text, timeout) => self.status(text, timeout),
            InspectorEvent::ExecutePlayout(playout) => self.playout.push(playout),
            // The rows draw their channel, layer and auto play from the
            // command, which the write already changed.
            InspectorEvent::ChannelChanged(_)
            | InspectorEvent::VideolayerChanged(_)
            | InspectorEvent::AutoPlayChanged(_)
            | InspectorEvent::UnitSettingsChanged => {}
        }
    }

    fn gateway_entrances(&self, item_type: &str) -> Vec<(String, String)> {
        self.vm.rundown().gateway_entrances(item_type)
    }

    fn gateway_exit_labels(&self, gateway_id: &str) -> Vec<String> {
        self.vm.rundown().gateway_exit_labels(gateway_id)
    }

    fn normalise_time(&self, text: &str) -> String {
        time_trigger_rules::normalised(text)
    }

    fn watch_library_names(&self, server: &str) -> Vec<String> {
        let Some(services) = self.services() else {
            return Vec::new();
        };
        let Some(device) = services.core.devices.device_model_by_name(server) else {
            return Vec::new();
        };
        services
            .core
            .database
            .get_library_by_device_id(device.id)
            .into_iter()
            .map(|m| m.name)
            .collect()
    }

    fn read_template_scannable(&mut self, path: &str, force: bool) -> TemplateScanRead {
        let file = Path::new(path);
        if !file.exists() {
            return TemplateScanRead::Missing;
        }
        let stamp = template_scan::FileStamp::of(file);
        if let Some(functions) = self.scans.lookup(path, &stamp) {
            return TemplateScanRead::Cached(functions.to_vec());
        }
        if !force && !template_scan::scan_on_selection(stamp.size) {
            return TemplateScanRead::Skipped(stamp.size);
        }
        match template_scan::read_scannable(file) {
            Some(text) => TemplateScanRead::Text(text),
            None => TemplateScanRead::Missing,
        }
    }

    fn remember_template_functions(&mut self, path: &str, functions: &[String]) {
        let stamp = template_scan::FileStamp::of(Path::new(path));
        self.scans.remember(path, &stamp, functions.to_vec());
    }

    fn template_skipped_notice(&self, bytes: i64) -> String {
        template_scan::skipped_notice(bytes)
    }

    fn read_template_text(&mut self, path: &str) -> Option<String> {
        template_scan::read_text(Path::new(path))
    }

    fn ograf_manifest(&mut self, template_path: &str, template: &str) -> Option<OgrafManifest> {
        if !ograf_manifest::is_enabled_in(&self.config("OgrafEnabled")) {
            return None;
        }
        let path = ograf_manifest::find_manifest(template_path, template)?;
        let manifest = ograf_manifest::load(&path);
        let fields = if manifest.valid {
            ograf_manifest::fields_for(&manifest.schema, "")
                .into_iter()
                .map(|f| OgrafField {
                    key: f.key,
                    value: f.value,
                    label: f.label,
                    mode: f.mode,
                    cycle_values: f.cycle_values,
                })
                .collect()
        } else {
            Vec::new()
        };
        Some(OgrafManifest {
            valid: manifest.valid,
            error: manifest.error,
            name: manifest.name,
            fields,
        })
    }

    fn now_millis(&self) -> i64 {
        self.shell.now.timestamp_millis()
    }

    fn set_clipboard_text(&mut self, text: &str) {
        if let Some(ctx) = &self.ctx {
            ctx.copy_text(text.to_string());
        }
    }
}

impl UndoTarget for Bridge<'_, '_> {
    fn active_tree(&self) -> Option<TreeId> {
        Some(TREE)
    }

    fn is_undo_restoring(&self, _tree: TreeId) -> bool {
        self.vm.rundown().is_undo_restoring()
    }

    fn begin_capture(&mut self, _tree: TreeId) {
        self.open_capture();
    }

    fn current_item_label(&self, _tree: TreeId) -> Option<(String, String)> {
        let r = self.vm.rundown();
        let current = r.current().filter(|&id| r.tree().contains(id))?;
        let item = r.tree().item(current);
        Some((item.label.clone(), item.name.clone()))
    }

    fn commit_capture(&mut self, _tree: TreeId, description: &str) {
        self.vm.edit(|r| r.commit_edit_capture_as(description));
    }
}

/// Without a running client: a new, empty database in memory, so the lists
/// hold what a new installation's database holds.
fn fresh_database() -> Option<&'static caspar_db::Database> {
    static FRESH: std::sync::OnceLock<Option<caspar_db::Database>> = std::sync::OnceLock::new();
    FRESH
        .get_or_init(|| {
            let db = caspar_db::Database::open(":memory:").ok()?;
            db.initialize().ok()?;
            Some(db)
        })
        .as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::hosted::TimedLocks;
    use crate::shell::Shell;
    use caspar_panel_status::server_status::ServerInfo;
    use caspar_rundown::{Effect, Item, Place};
    use chrono::TimeZone;

    fn host<'a>(shell: &'a mut Shell, timed: &'a mut TimedLocks) -> ShellHost<'a> {
        host_at(shell, timed, 1_000)
    }

    fn host_at<'a>(shell: &'a mut Shell, timed: &'a mut TimedLocks, ms: i64) -> ShellHost<'a> {
        ShellHost {
            shell,
            services: None,
            writes: Vec::new(),
            servers: vec![ServerInfo {
                name: "Studio A".into(),
                channels: 2,
                connected: true,
                version: "2.4.0".into(),
            }],
            timed_locks: timed,
            now: chrono::Utc.timestamp_millis_opt(ms).unwrap(),
            help: None,
            server_downloads: Vec::new(),
            server_configs: Vec::new(),
            sheets: None,
        }
    }

    /// A rundown of a movie, a brightness row and a still, the movie current.
    fn rundown() -> (CoreRundownVm, Vec<ItemId>) {
        let mut vm = CoreRundownVm::default();
        let ids = vm.edit(|r| {
            let rows = [
                ("MOVIE", "Opening titles"),
                ("BRIGHTNESS", "Brighter"),
                ("STILL", "Logo"),
            ];
            let ids: Vec<ItemId> = rows
                .iter()
                .map(|(kind, label)| {
                    r.insert_item(
                        Item::new(kind, label, label, "Studio A", BasicCommand::default()),
                        Place::AfterCurrent,
                    )
                })
                .collect();
            r.select(Some(ids[0]), &ids[..1]);
            ids
        });
        (vm, ids)
    }

    fn run(ctx: &egui::Context, f: impl FnMut(&mut egui::Ui)) {
        let mut f = f;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| f(ui));
        });
        output.textures_delta.clear();
    }

    #[test]
    fn the_selection_is_the_current_row_and_every_selected_row() {
        let (mut vm, ids) = rundown();
        vm.edit(|r| r.select(Some(ids[1]), &ids[1..]));
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut h = host(&mut shell, &mut timed);
        let (mut playout, mut scans) = (Vec::new(), template_scan::Cache::new());
        let bridge = Bridge::new(&mut vm, &mut h, &mut playout, &mut scans, None);
        let selection = bridge.selection().expect("a row is current");
        assert_eq!(selection.item, ids[1].raw());
        assert_eq!(selection.kind, ItemKind::Brightness);
        assert_eq!(selection.library.label, "Brighter");
        assert_eq!(selection.library.r#type, "BRIGHTNESS");
        assert_eq!(selection.all, vec![ids[1].raw(), ids[2].raw()]);
    }

    #[test]
    fn an_edit_is_one_undo_step_named_after_the_row() {
        let (mut vm, ids) = rundown();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut h = host(&mut shell, &mut timed);
        let (mut playout, mut scans) = (Vec::new(), template_scan::Cache::new());
        let steps = vm.rundown().undo_stack().count();
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut playout, &mut scans, None);
        let movie = ids[0].raw();
        // Work on a field starts, then changes the row twice.
        bridge.begin_capture(TREE);
        InspectorHost::set(&mut bridge, movie, "channel", Value::Int(2));
        InspectorHost::set(&mut bridge, movie, "videolayer", Value::Int(20));
        assert_eq!(InspectorHost::get(&bridge, movie, "channel"), Value::Int(2));
        bridge.commit_capture(TREE, "Edit Opening titles");

        let r = vm.rundown();
        assert_eq!(r.undo_stack().count(), steps + 1);
        assert_eq!(r.undo_stack().undo_text(), Some("Edit Opening titles"));
        assert_eq!(r.tree().command(ids[0]).videolayer, 20);
        vm.edit(|r| r.undo());
        let r = vm.rundown();
        let movie = r.tree().top_level()[0];
        assert_eq!(r.tree().command(movie).channel, 1);
        assert_eq!(r.tree().command(movie).videolayer, 10);
    }

    #[test]
    fn a_write_no_field_reported_opens_a_capture_a_rundown_operation_records() {
        let (mut vm, ids) = rundown();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut h = host(&mut shell, &mut timed);
        let (mut playout, mut scans) = (Vec::new(), template_scan::Cache::new());
        let steps = vm.rundown().undo_stack().count();
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut playout, &mut scans, None);
        InspectorHost::set(&mut bridge, ids[0].raw(), "duration", Value::Int(500));
        assert!(vm.rundown().has_edit_capture());
        vm.edit(|r| r.toggle_disable_selected_items());
        assert_eq!(vm.rundown().undo_stack().count(), steps + 2);
        vm.edit(|r| r.undo());
        assert_eq!(
            vm.rundown().undo_stack().undo_text(),
            Some("Edit Opening titles"),
            "the edit was recorded first, under the row's label"
        );
    }

    #[test]
    fn label_device_and_target_go_to_the_selected_rows() {
        let (mut vm, ids) = rundown();
        vm.edit(|r| r.select(Some(ids[0]), &[ids[0], ids[2]]));
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut h = host(&mut shell, &mut timed);
        let (mut playout, mut scans) = (Vec::new(), template_scan::Cache::new());
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut playout, &mut scans, None);
        bridge.emit(InspectorEvent::LabelChanged("Renamed".into()));
        bridge.emit(InspectorEvent::DeviceChanged("Studio B".into()));
        bridge.emit(InspectorEvent::DeviceChanged(String::new()));
        bridge.emit(InspectorEvent::TargetChanged("AMB".into()));
        let tree = vm.rundown().tree();
        for &id in &[ids[0], ids[2]] {
            assert_eq!(tree.item(id).label, "Renamed");
            assert_eq!(tree.item(id).device_name, "Studio B");
            assert_eq!(tree.item(id).name, "AMB");
        }
        assert_eq!(tree.item(ids[1]).label, "Brighter", "not selected");
        assert_eq!(tree.item(ids[1]).name, "Brighter");
    }

    #[test]
    fn preview_plays_the_selected_mixer_rows_and_playout_is_queued() {
        let (mut vm, ids) = rundown();
        vm.edit(|r| r.select(Some(ids[1]), &ids));
        vm.take_effects();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut h = host(&mut shell, &mut timed);
        let (mut playout, mut scans) = (Vec::new(), template_scan::Cache::new());
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut playout, &mut scans, None);
        bridge.emit(InspectorEvent::Preview);
        bridge.emit(InspectorEvent::ExecutePlayout(PlayoutType::Invoke));
        bridge.emit(InspectorEvent::Statusbar("Saved".into(), 0));
        assert_eq!(
            vm.take_effects(),
            vec![Effect::ExecutePlay { item: ids[1] }]
        );
        assert_eq!(playout, vec![PlayoutType::Invoke]);
        assert_eq!(shell.status.last().map(|m| m.text.as_str()), Some("Saved"));
    }

    #[test]
    fn lists_without_a_database_are_a_new_databases() {
        let (mut vm, _) = rundown();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut h = host(&mut shell, &mut timed);
        let (mut playout, mut scans) = (Vec::new(), template_scan::Cache::new());
        let bridge = Bridge::new(&mut vm, &mut h, &mut playout, &mut scans, None);
        assert!(bridge.list(ListKind::Tween).iter().any(|t| t == "Linear"));
        assert!(bridge.list(ListKind::Transition).iter().any(|t| t == "MIX"));
        assert!(!bridge.list(ListKind::Format).is_empty());
        assert_eq!(bridge.list(ListKind::Device), ["Studio A"]);
        let format = bridge.format("1080i5000");
        assert_eq!((format.width, format.height), (1920, 1080));
        assert_eq!(bridge.device("Studio A").map(|d| d.channels), Some(2));
    }

    #[test]
    fn real_commands_answer_by_the_inspectors_names() {
        let noon = chrono::NaiveTime::from_hms_opt(12, 0, 1).unwrap();
        let mut gateway = Command::for_item_type("AUTOPLAYGATEWAY").unwrap();
        for (p, v) in [
            ("selectedExitLabel", Value::Text("Exit A".into())),
            ("conditionEnabled", Value::Bool(true)),
            ("conditionHour", Value::Int(12)),
            ("conditionExitLabel", Value::Text("Exit B".into())),
        ] {
            assert!(Inspected::set(&mut gateway, p, &v), "{p}");
        }
        assert_eq!(
            Inspected::get(&gateway, "effectiveExitLabel", noon),
            Value::Text("Exit B".into())
        );
        let mut basic = BasicCommand::default();
        assert!(Inspected::set(&mut basic, "loop", &Value::Bool(true)));
        assert!(basic.group_loop);
        assert!(!Inspected::set(
            &mut basic,
            "transition",
            &Value::Text("MIX".into())
        ));
        assert_eq!(Inspected::get(&basic, "transition", noon), Value::None);
    }

    #[test]
    fn a_frame_shows_the_current_row_and_follows_a_new_selection() {
        let (mut vm, ids) = rundown();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut hosting = InspectorHosting::new();
        let ctx = egui::Context::default();
        run(&ctx, |ui| {
            let mut h = host(&mut shell, &mut timed);
            hosting.ui(ui, &mut vm, &mut h);
            hosting.simple_ui(ui, &mut vm, &mut h);
        });
        assert_eq!(
            hosting.panel.selection().map(|s| s.item),
            Some(ids[0].raw())
        );
        vm.edit(|r| r.select(Some(ids[2]), &ids[2..]));
        run(&ctx, |ui| {
            let mut h = host(&mut shell, &mut timed);
            hosting.ui(ui, &mut vm, &mut h);
        });
        let selection = hosting.panel.selection().cloned();
        assert_eq!(selection.map(|s| s.kind), Some(ItemKind::Still));
        vm.edit(|r| r.remove_all_items());
        run(&ctx, |ui| {
            let mut h = host(&mut shell, &mut timed);
            hosting.ui(ui, &mut vm, &mut h);
        });
        assert!(hosting.panel.selection().is_none());
    }

    fn click(vm: &mut CoreRundownVm, id: ItemId) {
        use caspar_panel_rundown::model::{ItemId as ViewId, RundownAction};
        use caspar_panel_rundown::RundownViewModel;
        vm.apply(RundownAction::Select {
            tab: crate::rundown_vm::TAB,
            item: ViewId(id.raw()),
            toggle: false,
            extend: false,
        });
    }

    #[test]
    fn the_same_selection_again_within_500_ms_is_not_sent() {
        let (mut vm, ids) = rundown();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut hosting = InspectorHosting::new();
        let ctx = egui::Context::default();
        let mut frame = |vm: &mut CoreRundownVm, hosting: &mut InspectorHosting, ms: i64| {
            run(&ctx, |ui| {
                let mut h = host_at(&mut shell, &mut timed, ms);
                hosting.ui(ui, vm, &mut h);
            });
        };
        frame(&mut vm, &mut hosting, 10_000);
        assert_eq!(hosting.sent.at_ms, 10_000);
        // A click on the current row: dropped within 500 ms, sent after.
        click(&mut vm, ids[0]);
        frame(&mut vm, &mut hosting, 10_300);
        assert_eq!(hosting.sent.at_ms, 10_000);
        click(&mut vm, ids[0]);
        frame(&mut vm, &mut hosting, 10_600);
        assert_eq!(hosting.sent.at_ms, 10_600);
        // A different row is always sent.
        click(&mut vm, ids[1]);
        frame(&mut vm, &mut hosting, 10_700);
        assert_eq!(hosting.sent.at_ms, 10_700);
        // Nothing clicked, nothing sent.
        frame(&mut vm, &mut hosting, 20_000);
        assert_eq!(hosting.sent.at_ms, 10_700);
    }

    #[test]
    fn a_library_row_takes_the_inspector_and_the_rundown_row_comes_back_on_a_click() {
        let (mut vm, ids) = rundown();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut hosting = InspectorHosting::new();
        let ctx = egui::Context::default();
        run(&ctx, |ui| {
            let mut h = host_at(&mut shell, &mut timed, 10_000);
            hosting.ui(ui, &mut vm, &mut h);
        });
        assert!(hosting.panel.selection().is_some());

        // An edit in progress, then a Library row.
        let mut h = host_at(&mut shell, &mut timed, 10_100);
        let mut undo = std::mem::take(&mut hosting.undo);
        let (mut playout, mut scans) = hosting.take_bridge_state();
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut playout, &mut scans, None);
        let steps = bridge.vm.rundown().undo_stack().count();
        InspectorHost::set(&mut bridge, ids[0].raw(), "duration", Value::Int(250));
        let library = LibraryItem {
            name: "AMB".into(),
            r#type: "MOVIE".into(),
            device_name: "Studio A".into(),
            ..LibraryItem::default()
        };
        hosting.library_item_selected(&mut undo, &mut bridge, &library);
        hosting.undo = undo;
        assert!(hosting.panel.selection().is_none(), "the library view");
        assert_eq!(
            vm.rundown().undo_stack().count(),
            steps + 1,
            "the edit was recorded"
        );
        assert!(!vm.rundown().has_edit_capture());

        // The same rundown row, clicked at once: sent, the Inspector moved on.
        click(&mut vm, ids[0]);
        run(&ctx, |ui| {
            let mut h = host_at(&mut shell, &mut timed, 10_200);
            hosting.ui(ui, &mut vm, &mut h);
        });
        assert_eq!(
            hosting.panel.selection().map(|s| s.item),
            Some(ids[0].raw())
        );
    }
}
