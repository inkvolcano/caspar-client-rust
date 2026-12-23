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
//!   text goes to the status bar. Invoke and Update are queued in
//!   [`InspectorHosting::take_playout_requests`], which the window drains
//!   after the panels are drawn (`HostedPanels::ops_playout`) and plays on
//!   the rundown's current row as `ExecutePlayoutCommandEvent` does.
//! - **Data.** Lists, settings, servers, formats and the library come from the
//!   running client's database and device manager when the window has one,
//!   and from the shell's mock data otherwise. Template function scans, the
//!   template text and OGraf manifests are read from disk with caspar-common's
//!   rules.
//! - **Network.** The Media line asks the server's media scanner through the
//!   Ops host's `MediaInfoClient` (port per `ServerConfigFile::scannerPort`),
//!   "From Preview" runs caspar-preview's `ReferenceCapture` on the Preview
//!   panels' services, NDI sources come from `NDI LIST` ([`ndi_list`]), and
//!   the expected-row box reads through the Sheets panel's resolver; all are
//!   linked once by `HostedPanels::new` ([`InspectorLinks`]).

// Item 321: a new variant of an event or effect enum must be handled or
// named as ignored here, never fall into a `_` arm.
#![deny(clippy::wildcard_enum_match_arm)]

use std::collections::HashMap;
use std::path::Path;
use std::sync::{mpsc, Arc, Mutex};

use caspar_commands::Command;
use caspar_common::{
    ndi_input_rules, ograf_manifest, reference_image, template_scan, time_trigger_rules,
    watch_folder_rules,
};
use caspar_core::{Event, Subscription};
use caspar_ops::media_info_client::{self, FetchRequest, Lookup, MediaInfoClient};
use caspar_panel_inspector::command_props;
use caspar_panel_inspector::host::{
    DeviceInfo, FormatInfo, InspectorEvent, InspectorHost, ItemId as PanelId, ItemKind,
    LibraryItem, ListKind, MediaInfo, OgrafManifest, Pending, PlayoutType, SheetConnection,
    SheetRowsOrigin as PanelSheetRowsOrigin, TemplateScanRead, Value,
};
use caspar_panel_inspector::panel::InspectorPanel;
use caspar_panel_inspector::section::{Ctx, Section, Selection};
use caspar_panel_inspector::simple_inspector::SimpleInspector;
use caspar_panel_inspector::undo::{
    is_undo_or_redo, step_description, take_probed, InspectorUndo, TreeId, UndoTarget,
};
use caspar_preview::reference_capture::ReferenceCapture;
use caspar_preview::services::Services as PreviewServices;
use caspar_rundown::ItemId;
use caspar_rundown_tabs::TabId;
use caspar_sheets::resolver::SheetDataResolver;
use caspar_sheets::rows::{SheetRow, SheetRowsOrigin};
use chrono::Timelike;
use eframe::egui;

use crate::host::ops::ShellDevices;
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

/// The theme's colours for the Inspector's sections (`#treeWidgetInspector`
/// in the theme's stylesheet).
pub fn inspector_colors(
    theme: crate::theme::Theme,
) -> caspar_panel_inspector::panel::InspectorColors {
    let sheet = theme.stylesheet();
    let fallback = caspar_panel_inspector::panel::InspectorColors::default();
    let color = |selector: &str, property: &str, fallback: egui::Color32| {
        sheet
            .color(selector, property)
            .map(crate::theme::color)
            .unwrap_or(fallback)
    };
    let header_fill = color(
        "QTreeView::item:has-children",
        "background-color",
        fallback.header_fill,
    );
    let header_text = color("#treeWidgetInspector", "color", fallback.header_text);
    caspar_panel_inspector::panel::InspectorColors {
        background: color(
            "#treeWidgetInspector",
            "background-color",
            fallback.background,
        ),
        label: color("#treeWidgetInspector QLabel", "color", fallback.label),
        widget: color("QWidget", "background-color", fallback.widget),
        header_fill,
        header_text,
        lifted_header_text: caspar_panel_inspector::panel::InspectorColors::lifted_header_text(
            header_fill,
            header_text,
        ),
        high_contrast: crate::theme::high_contrast::palette().is_some(),
    }
}

/// The Inspector panels the shell hosts, and what they keep between frames.
#[derive(Default)]
pub struct InspectorHosting {
    /// The Inspector panel.
    pub panel: InspectorPanel,
    /// The Simple Mode inspector.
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
    /// The Library's selections handed over directly, without a running
    /// client (examples, a safe start without servers), where there is no
    /// bus to hear them on.
    library_direct: Vec<LibraryItem>,
    /// Template data and filter changes from the Library and the rundown,
    /// for the next frame the Inspector is drawn.
    from_library: Vec<FromLibrary>,
    /// What the [`Bridge`] works with between frames.
    kept: Kept,
}

impl InspectorHosting {
    /// The rundown row (its raw id) the Inspector was last sent, and how
    /// many commands came with it: what the original's
    /// `RundownItemSelectedEvent` carried. `None` before any.
    pub fn last_rundown_selection(&self) -> Option<(u64, usize)> {
        self.sent.shown
    }

    /// Forgets what the rundown last sent the Inspector, as a new rundown
    /// tab starts with its own `lastSelection` (tests that reuse a window).
    pub fn forget_rundown_selection(&mut self) {
        self.sent = Sent::default();
    }

    /// Hosting with nothing selected yet.
    pub fn new() -> Self {
        InspectorHosting {
            simple: SimpleInspector::new(),
            ..Self::default()
        }
    }

    /// `AddTemplateDataEvent`: stored data double clicked in the Library, or
    /// dropped on the selected template row. The template data table takes
    /// it the next time the Inspector is drawn.
    pub fn add_template_data(&mut self, value: String, stored_data: bool) {
        self.from_library
            .push(FromLibrary::TemplateData(value, stored_data));
    }

    /// `LibraryItemSelectedEvent` without a running client: the C++
    /// `EventManager` always exists, so a Library click reaches the
    /// Inspector whether or not servers are set up. With a running client
    /// the selection comes from the bus instead.
    pub fn library_selected(&mut self, model: LibraryItem) {
        self.library_direct.push(model);
    }

    /// Library selections handed over without a bus, not yet drawn.
    #[cfg(test)]
    pub(crate) fn library_selections_waiting(&self) -> usize {
        self.library_direct.len()
    }

    /// `LibraryFilterChangedEvent`: Enter in the Library's filter box.
    pub fn library_filter_changed(&mut self, filter: String) {
        self.from_library.push(FromLibrary::Filter(filter));
    }

    /// Points the Inspector at the media scanner client, the Preview's
    /// services and the Sheets resolver the shell runs.
    pub fn link(&mut self, links: InspectorLinks) {
        self.kept.links = links;
    }

    /// The Library's drop channel and layer, which a group's watch starts
    /// from; call each frame before drawing.
    pub fn set_drop_target(&mut self, channel: i32, videolayer: i32) {
        self.kept.drop_target = Some((channel, videolayer));
    }

    /// `WatchFolders::getInstance().poll()` asked for by the Inspector (a
    /// group's watch was switched on), once; for the watch-folder poller.
    pub fn take_watch_poll_request(&mut self) -> bool {
        std::mem::take(&mut self.kept.watch_poll)
    }

    /// `ExecutePlayoutEvent`s the Inspector fired (Invoke from the invoke
    /// list, Update from the template data), oldest first. Each is for the
    /// rundown's current row.
    pub fn take_playout_requests(&mut self) -> Vec<PlayoutType> {
        std::mem::take(&mut self.kept.playout)
    }

    /// The Inspector panel, for one frame.
    pub fn ui(&mut self, ui: &mut egui::Ui, vm: &mut CoreRundownVm, shell: &mut ShellHost<'_>) {
        self.panel.set_colors(inspector_colors(shell.shell.theme));
        let ctx = ui.ctx().clone();
        let mut undo = std::mem::take(&mut self.undo);
        let mut kept = std::mem::take(&mut self.kept);
        let mut bridge = Bridge::new(vm, shell, &mut kept, Some(ctx));
        self.sync(&mut undo, &mut bridge);
        bridge.undo = Some(undo);
        self.panel.ui(ui, &mut bridge);
        let mut undo = bridge.undo.take().unwrap_or_default();
        for event in self.panel.take_field_events() {
            undo.field_event(event, &mut bridge);
        }
        // `TemplateDataTreeBaseWidget::dropMimeData`:
        // `AddTemplateDataEvent(name, true)` for stored data dropped on the
        // template data table.
        for name in self.panel.take_template_data_drops() {
            self.template_data_step(&mut undo, &mut bridge, &name, true);
        }
        self.undo = undo;
        self.kept = kept;
    }

    /// The selection sync of [`InspectorHosting::ui`] without drawing. The
    /// window calls it once at start, right after opening the command line's
    /// rundown: the original's Inspector hears that open's
    /// `rundownItemSelected` at once, before `Main.cpp` initialises the
    /// servers, so its lookups of the row's server find none and say so in
    /// the log (`No DeviceModel found for name: ...`), as here.
    pub fn follow_selection(&mut self, vm: &mut CoreRundownVm, shell: &mut ShellHost<'_>) {
        let mut undo = std::mem::take(&mut self.undo);
        let mut kept = std::mem::take(&mut self.kept);
        let mut bridge = Bridge::new(vm, shell, &mut kept, None);
        self.sync(&mut undo, &mut bridge);
        self.undo = undo;
        self.kept = kept;
    }

    /// The Simple Mode inspector, for one frame.
    pub fn simple_ui(
        &mut self,
        ui: &mut egui::Ui,
        vm: &mut CoreRundownVm,
        shell: &mut ShellHost<'_>,
    ) {
        let ctx = ui.ctx().clone();
        let mut undo = std::mem::take(&mut self.undo);
        let mut kept = std::mem::take(&mut self.kept);
        let mut bridge = Bridge::new(vm, shell, &mut kept, Some(ctx));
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
        self.kept = kept;
    }

    /// One gesture on an Inspector field without drawing the panel, for
    /// tests: the frame's selection sync, a press on `field`, then `write`
    /// through the shell's [`InspectorHost`].
    #[cfg(test)]
    pub(crate) fn field_gesture(
        &mut self,
        vm: &mut CoreRundownVm,
        shell: &mut ShellHost<'_>,
        field: egui::Id,
        write: impl FnOnce(&mut dyn InspectorHost),
    ) {
        let mut undo = std::mem::take(&mut self.undo);
        let mut kept = std::mem::take(&mut self.kept);
        let mut bridge = Bridge::new(vm, shell, &mut kept, None);
        self.sync(&mut undo, &mut bridge);
        undo.field_event(
            caspar_panel_inspector::undo::FieldEvent::Press {
                field,
                popup_open: false,
            },
            &mut bridge,
        );
        write(&mut bridge);
        self.undo = undo;
        self.kept = kept;
    }

    /// Hands the Library's and the rundown's selections to both panels, and
    /// keeps the undo watcher in step with the rundown: with no capture left
    /// (a rundown operation or an undo took it), the gesture in progress is
    /// over.
    fn sync(&mut self, undo: &mut InspectorUndo, bridge: &mut Bridge<'_, '_>) {
        bridge.kept.library_names.get_mut().settle();
        crate::host::undo::commit_inspector_edits_behind(bridge.vm);
        if undo.is_pending() && !bridge.vm.rundown().has_edit_capture() {
            undo.commit(bridge);
        }
        if bridge.ctx.as_ref().is_some_and(is_undo_or_redo) {
            undo.undo_or_redo_shortcut(bridge);
            bridge.commit_open_capture();
        }
        self.library_selections(undo, bridge);
        self.rundown_selection(undo, bridge);
        for request in std::mem::take(&mut self.from_library) {
            match request {
                FromLibrary::TemplateData(value, stored_data) => {
                    self.template_data_step(undo, bridge, &value, stored_data)
                }
                FromLibrary::Filter(filter) => self.panel.library_filter_changed(bridge, &filter),
            }
        }
    }

    /// `addTemplateData` as one undo step of its own ("Edit <item>"): the
    /// gesture in progress is recorded first, then the rundown is captured
    /// around the change. The C++ watches only presses and keys inside the
    /// Inspector, so stored data added from the Library (a double click, a
    /// drop on the template row or on this table) fell into the field step
    /// in progress, or into none (caspar-ui DIFFERENCES.md).
    fn template_data_step(
        &mut self,
        undo: &mut InspectorUndo,
        bridge: &mut Bridge<'_, '_>,
        value: &str,
        stored_data: bool,
    ) {
        undo.commit(bridge);
        bridge.commit_open_capture();
        bridge.begin_capture(TREE);
        self.panel.add_template_data(bridge, value, stored_data);
        let description = step_description(bridge.current_item_label(TREE));
        bridge.commit_capture(TREE, &description);
    }

    /// `libraryItemSelected`: the Inspector shows the Library row, and
    /// `InspectorUndo` records the gesture in progress first.
    fn library_selections(&mut self, undo: &mut InspectorUndo, bridge: &mut Bridge<'_, '_>) {
        for library in std::mem::take(&mut self.library_direct) {
            self.library_item_selected(undo, bridge, &library);
        }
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
        // The tab too: row ids count from 1 in every rundown, so another
        // tab's current row can have the same id (`currentChanged` on the
        // tab widget sends the new tab's selection in the original).
        let now = (
            bridge.vm.active_tab(),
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
        // The window opens on an empty "New Rundown" with nothing selected.
        // The original sends nothing then (no `currentItemChanged`), so its
        // Inspector shows the form as built (Video layer 0), not the
        // `emptyRundown` defaults (Video layer 10).
        if self.sent.selection.is_none() && bridge.vm.rundown().tree().is_empty() {
            self.sent.selection = Some(now);
            return;
        }
        // `itemSelectionChanged` sends only a selection with rows in it, and
        // `currentItemChanged` only a new current row: a selection emptied
        // under the same current row (a click under the rows, Ctrl+click on
        // the last selected row before its release) leaves the Inspector as
        // it was.
        let moved = self
            .sent
            .selection
            .as_ref()
            .map(|(tab, current, _)| (*tab, *current))
            != Some((now.0, now.1));
        if changed && !moved && !clicked && now.2.is_empty() {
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
        // `EventManager::fireRundownItemSelectedEvent` times its listeners.
        // The window has no such send: each panel reads the selection in its
        // own host. The Inspector and Simple Mode are timed here, the
        // listeners that do the most with a selection.
        let clock = std::time::Instant::now();
        if bridge.vm.rundown().tree().is_empty() {
            self.panel.empty_rundown(bridge);
        } else {
            let selection = bridge.selection();
            self.sent.shown = selection.as_ref().map(|s| (s.item, s.all.len()));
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
        let took = clock.elapsed().as_millis();
        if took >= 40 {
            log::debug!("Selecting a rundown item took {took} ms in its listeners");
        }
    }
}

/// `RundownTreeWidget::lastSelection`.
#[derive(Default)]
struct Sent {
    /// Tab in front, current row, selected rows; `None` before the first
    /// send.
    selection: Option<(Option<TabId>, Option<ItemId>, Vec<ItemId>)>,
    /// [`CoreRundownVm::select_count`] when last looked at.
    selects: u64,
    /// The row the Inspector was last sent and how many commands came with
    /// it (`RundownItemSelectedEvent::getCommand`, `getAllCommands`).
    shown: Option<(u64, usize)>,
    at_ms: i64,
    generation: u64,
}

/// `sendItemSelected` drops a selection sent again within this long, unless
/// the Inspector was pointed elsewhere in between.
const RESEND_MS: i64 = 500;

/// What the [`Bridge`] works with between frames, taken out of
/// [`InspectorHosting`] for each frame so the panels can be borrowed beside it.
#[derive(Default)]
pub struct Kept {
    /// Invoke and Update asked for by the Inspector, for the play wiring.
    playout: Vec<PlayoutType>,
    scans: template_scan::Cache,
    links: InspectorLinks,
    waits: Waits,
    /// `LibraryWidget::dropChannel()` / `dropVideolayer()`, from the Library
    /// panel each frame.
    drop_target: Option<(i32, i32)>,
    /// A group's watch was switched on: poll the watch folders now.
    watch_poll: bool,
    /// The media names of each server, for the group's watch folders.
    library_names: std::cell::RefCell<LibraryNames>,
}

/// `WatchFolders::libraryNames`, kept: the C++ reads every media row of the
/// server from the database each time a group is selected, which with tens
/// of thousands of clips is most of the time a selection takes. The names
/// are kept per server address until the Library changes
/// (`MediaChangedEvent`, which `LibraryManager` fires whenever it writes the
/// media rows), so the list is what the database holds, as in the original.
#[derive(Default)]
pub(crate) struct LibraryNames {
    bus: Option<Subscription<Event>>,
    /// Address -> (names, the folders made of them once asked for).
    by_address: HashMap<String, (Vec<String>, Option<Vec<String>>)>,
    /// How many times the database was read, for tests.
    reads: usize,
}

impl LibraryNames {
    fn entry(
        &mut self,
        core: &caspar_core::client::ClientCore,
        address: &str,
    ) -> &mut (Vec<String>, Option<Vec<String>>) {
        if self.bus.is_none() {
            self.bus = Some(
                core.events
                    .subscribe_where(|e| matches!(e, Event::MediaChanged(_))),
            );
        }
        self.settle();
        if !self.by_address.contains_key(address) {
            self.reads += 1;
            let names: Vec<String> = core
                .database
                .get_library_media_by_device_address(address)
                .into_iter()
                .map(|m| m.name)
                .collect();
            self.by_address.insert(address.to_string(), (names, None));
        }
        self.by_address.get_mut(address).expect("just inserted")
    }

    /// Forgets the names once the Library changed. Called every frame, so
    /// the bus never holds more than a frame's `MediaChanged` events.
    pub(crate) fn settle(&mut self) {
        let changed = self.bus.as_mut().is_some_and(|bus| !bus.drain().is_empty());
        if changed {
            self.by_address.clear();
        }
    }

    /// The media names of the server at `address`, oldest row first.
    pub(crate) fn names(
        &mut self,
        core: &caspar_core::client::ClientCore,
        address: &str,
    ) -> Vec<String> {
        self.entry(core, address).0.clone()
    }

    /// `WatchFolderRules::foldersOf` the names, worked out once per read.
    pub(crate) fn folders(
        &mut self,
        core: &caspar_core::client::ClientCore,
        address: &str,
    ) -> Vec<String> {
        let (names, folders) = self.entry(core, address);
        folders
            .get_or_insert_with(|| watch_folder_rules::folders_of(names))
            .clone()
    }
}

/// A Library event the Inspector answers.
#[derive(Debug, Clone, PartialEq)]
enum FromLibrary {
    /// `addTemplateData(value, storedData)`.
    TemplateData(String, bool),
    /// `libraryFilterChanged(filter)`.
    Filter(String),
}

/// The parts of the shell the Inspector asks besides the rundown and the
/// database: set once by `HostedPanels::new` ([`InspectorHosting::link`]).
#[derive(Clone, Default)]
pub struct InspectorLinks {
    /// `MediaInfoClient::getInstance()`: the one the Ops host forgets on a
    /// Library refresh.
    pub media_info: Option<Arc<Mutex<MediaInfoClient>>>,
    /// The window's Tokio runtime (the core's), which scanner fetches run
    /// on. Without one (examples, tests) a fetch gets a small runtime on a
    /// thread of its own.
    pub runtime: Option<tokio::runtime::Handle>,
    /// What the Preview panels run on: servers' `casparcg.config`, NDI and
    /// the settings a reference capture reads.
    pub preview: Option<PreviewServices>,
    /// `SheetDataResolver` and `SheetsProjectRegistry`, with the runtime the
    /// row fetches run on.
    pub sheets: Option<SheetsLink>,
}

/// The Sheets panel's resolver, as the Inspector's expected-row box uses it.
#[derive(Clone)]
pub struct SheetsLink {
    /// The Sheets data resolver.
    pub resolver: SheetDataResolver,
    /// The Tokio runtime the resolver runs on, if any.
    pub runtime: Option<tokio::runtime::Handle>,
}

type SheetAnswer = Result<(Vec<SheetRow>, SheetRowsOrigin), String>;
/// A scanner reply: status and body, or `Err` when nothing answered.
type ScannerReply = Result<(u16, Vec<u8>), ()>;
/// Sources, problem.
type NdiAnswer = (Vec<String>, String);

/// Runs a scanner fetch off the frame: on the window's runtime, or on a
/// thread with a runtime of its own when the window has none.
#[allow(
    clippy::disallowed_methods,
    reason = "block_on runs on the fetch's own thread, never the window's"
)]
fn spawn_fetch(
    runtime: Option<&tokio::runtime::Handle>,
    task: impl std::future::Future<Output = ()> + Send + 'static,
) {
    if let Some(runtime) = runtime {
        runtime.spawn(task);
        return;
    }
    std::thread::spawn(move || {
        if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            runtime.block_on(task);
        }
    });
}

/// Answers being worked on: each is polled by the panel until it is ready.
#[derive(Default)]
struct Waits {
    /// Scanner fetches by `MediaInfoClient` key.
    media: HashMap<String, (FetchRequest, mpsc::Receiver<ScannerReply>)>,
    /// `MediaInfoClient::forgotten` when `media` was last checked.
    media_forgotten: u64,
    /// `ServerConfigFile::scannerPort`'s memory: device -> (when, port).
    scanner_ports: HashMap<String, (i64, u16)>,
    /// The reference capture running, for (server, item channel).
    capture: Option<((String, i32), ReferenceCapture)>,
    /// The `NDI LIST` query running, for (address, port).
    ndi: Option<((String, i32), mpsc::Receiver<NdiAnswer>)>,
    /// Row fetches by request id.
    sheet_rows: HashMap<String, mpsc::Receiver<SheetAnswer>>,
}

/// `NdiSourceQuery`'s time limit.
const NDI_QUERY_MS: u64 = 5000;
/// How long `scannerPort` trusts what it read.
const SCANNER_PORT_KEEP_MS: i64 = 60_000;

/// `NdiSourceQuery::ask`: `NDI LIST` on the server's AMCP port, answered with
/// the sources or why there are none.
#[allow(
    clippy::disallowed_methods,
    reason = "runs on the NDI query's own thread (see choose_ndi_source), never on the frame"
)]
pub fn ndi_list(address: &str, port: i32) -> (Vec<String>, String) {
    use std::io::{Read, Write};
    use std::net::{TcpStream, ToSocketAddrs};
    use std::time::{Duration, Instant};

    let deadline = Instant::now() + Duration::from_millis(NDI_QUERY_MS);
    let late = || {
        (
            Vec::new(),
            "The server did not answer within 5 seconds.".to_string(),
        )
    };
    let unreachable = |why: String| (Vec::new(), format!("Could not reach the server: {why}"));
    let Ok(port) = u16::try_from(port) else {
        return unreachable("Invalid port".into());
    };
    let addresses = match (address, port).to_socket_addrs() {
        Ok(found) => found.collect::<Vec<_>>(),
        Err(_) => return unreachable("Host not found".into()),
    };
    if addresses.is_empty() {
        return unreachable("Host not found".into());
    }
    let left = || deadline.saturating_duration_since(Instant::now());
    // Every address, then the whole list again, as QTcpSocket::connectToHost
    // tries them; an error only once all have failed.
    let mut connected = None;
    let mut failure = None;
    for target in qtcompat::socket::connect_order(&addresses) {
        if left().is_zero() {
            return late();
        }
        match TcpStream::connect_timeout(&target, left()) {
            Ok(stream) => {
                connected = Some(stream);
                break;
            }
            Err(e) => failure = Some(e),
        }
    }
    let mut stream = match (connected, failure) {
        (Some(stream), _) => stream,
        (None, Some(e)) if e.kind() == std::io::ErrorKind::TimedOut => return late(),
        (None, Some(e)) => return unreachable(socket_error(&e)),
        (None, None) => return late(),
    };
    if let Err(e) = stream.write_all(b"NDI LIST\r\n") {
        return unreachable(socket_error(&e));
    }
    let mut reply = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        let wait = left();
        if wait.is_zero() {
            return late();
        }
        let _ = stream.set_read_timeout(Some(wait));
        match stream.read(&mut buffer) {
            Ok(0) => {
                return unreachable("The remote host closed the connection".into());
            }
            Ok(n) => {
                reply.extend_from_slice(&buffer[..n]);
                let text = qtcompat::utf8::from_utf8(&reply);
                if !ndi_input_rules::reply_complete(&text) {
                    continue;
                }
                return if text.starts_with("200") {
                    (ndi_input_rules::parse_list(&text), String::new())
                } else {
                    (
                        Vec::new(),
                        "The server could not list NDI sources. Its NDI runtime may be missing, or the server is older than 2.4.".to_string(),
                    )
                };
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return late()
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return unreachable(socket_error(&e)),
        }
    }
}

/// `QAbstractSocket::errorString()` for the errors a query meets.
#[allow(
    clippy::wildcard_enum_match_arm,
    reason = "io::ErrorKind is non_exhaustive"
)]
fn socket_error(e: &std::io::Error) -> String {
    use std::io::ErrorKind;
    match e.kind() {
        ErrorKind::ConnectionRefused => "Connection refused".into(),
        ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted => {
            "The remote host closed the connection".into()
        }
        ErrorKind::HostUnreachable | ErrorKind::NetworkUnreachable => "Network unreachable".into(),
        _ => "Unknown error".into(),
    }
}

/// What the panel's freshness line reads from where the rows came from.
fn panel_origin(origin: SheetRowsOrigin, now_ms: i64) -> PanelSheetRowsOrigin {
    let cached_at = origin
        .cached_at_ms
        .and_then(chrono::DateTime::from_timestamp_millis)
        .map(|at| at.with_timezone(&chrono::Local));
    PanelSheetRowsOrigin {
        source: origin.source,
        // `cachedAt.secsTo(now)`: whole seconds, rounded towards zero.
        age_seconds: origin.cached_at_ms.map(|at| (now_ms - at) / 1000),
        cached_at_text: cached_at
            .map(|at| at.format("%Y-%m-%d %H:%M:%S").to_string())
            .unwrap_or_default(),
        columns: origin.columns,
    }
}

/// The shell as the Inspector's host, for one frame.
pub struct Bridge<'a, 'b> {
    vm: &'a mut CoreRundownVm,
    shell: &'a mut ShellHost<'b>,
    kept: &'a mut Kept,
    ctx: Option<egui::Context>,
    /// The undo watcher while the panel draws, so a write can first hand
    /// it the field events reported before it ([`Bridge::set`]).
    undo: Option<InspectorUndo>,
}

impl<'a, 'b> Bridge<'a, 'b> {
    /// A bridge over the rundown view model for one frame.
    pub fn new(
        vm: &'a mut CoreRundownVm,
        shell: &'a mut ShellHost<'b>,
        kept: &'a mut Kept,
        ctx: Option<egui::Context>,
    ) -> Self {
        Bridge {
            vm,
            shell,
            kept,
            ctx,
            undo: None,
        }
    }

    fn id(&self, item: PanelId) -> Option<ItemId> {
        // No table of every row's number: built each frame, it was 2,000
        // entries for one lookup.
        self.vm.rundown().tree().id_from_raw(item)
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
        // `getAllCommands()`: the selected rows as `selectedItems()` lists
        // them, which need not hold the current row (Ctrl+click took it
        // out, or a right-click with Ctrl or Shift moved only the current
        // row).
        let all: Vec<PanelId> = r
            .selected_in_pick_order()
            .iter()
            .filter(|&&id| r.tree().contains(id))
            .map(|id| id.raw())
            .collect();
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
        crate::host::undo::commit_inspector_edit(self.vm);
    }

    /// Opens the rundown's edit capture, named after the current row in case
    /// a rundown operation records it before the Inspector does.
    fn open_capture(&mut self) {
        let clock = std::time::Instant::now();
        let description = step_description(self.current_item_label(TREE));
        self.vm.edit(|r| r.begin_edit_capture(&description));
        // `InspectorUndo::begin`: only a capture slow enough to be felt.
        let took = clock.elapsed().as_millis();
        if took >= 50 {
            log::debug!("Capturing the rundown for Inspector undo took {took} ms");
        }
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

    fn edit_selected(&mut self, f: impl Fn(&mut caspar_rundown::Item<Command>)) {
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

    /// `ServerConfigFile::scannerPort`: the server's own `casparcg.config`
    /// (amcp/media-server/port), else Settings' ScannerPort, else 8000; read
    /// again after a minute.
    fn scanner_port(&mut self, device: &str) -> u16 {
        let now = self.shell.now.timestamp_millis();
        if let Some(&(at, port)) = self.kept.waits.scanner_ports.get(device) {
            if now - at < SCANNER_PORT_KEEP_MS {
                return port;
            }
        }
        let valid = |port: i32| (1..=65535).contains(&port);
        let mut port = self
            .kept
            .links
            .preview
            .as_ref()
            .and_then(|p| p.server_config.load(device))
            .map(|root| qt_to_int(&root.value("amcp/media-server/port")))
            .unwrap_or(0);
        if !valid(port) {
            port = qt_to_int(&self.config("ScannerPort"));
        }
        let port = if valid(port) {
            port as u16
        } else {
            media_info_client::SCANNER_PORT
        };
        self.kept
            .waits
            .scanner_ports
            .insert(device.to_string(), (now, port));
        port
    }

    fn sheets(&self) -> Option<&SheetsLink> {
        self.kept.links.sheets.as_ref()
    }

    fn services(&self) -> Option<&crate::services::Services> {
        self.shell.services
    }

    fn db(&self) -> Option<&caspar_db::Database> {
        self.services().map(|s| s.core.database.as_ref())
    }

    /// The Library's timecode for `name` on the server called `device`
    /// (`getLibraryByNameAndDeviceId(name, getDeviceByName(device).getId())`,
    /// first match); empty when there is none or no database is open.
    fn library_timecode(&self, device: &str, name: &str) -> String {
        let Some(db) = self.db() else {
            return String::new();
        };
        let device = db.get_device_by_name(device);
        db.get_library_by_name_and_device_id(name, device.id)
            .into_iter()
            .next()
            .map(|m| m.timecode)
            .unwrap_or_default()
    }

    fn status(&mut self, text: String, timeout_ms: i32) {
        self.shell
            .shell
            .status
            .push(StatusMessage::with_timeout_ms(text, timeout_ms.into()));
    }
}

impl InspectorHost for Bridge<'_, '_> {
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
            // The Auto-Loop box and delay, and the Disabled box: the row's
            // widget hears `autoLoopChanged`/`autoLoopDelayChanged`/
            // `disabledChanged` and starts, stops or retimes its loop, so
            // the on-air layer is told through the rundown's effects.
            let told = match property {
                "autoLoop" => r.set_item_auto_loop(id, value.as_bool()),
                "autoLoopDelay" => r.set_item_auto_loop_delay(id, value.as_int()),
                // `disabledChanged`: a disabled row stops its loop.
                "disabled" => {
                    r.set_item_disabled(id, value.as_bool());
                    true
                }
                _ => false,
            };
            if !told {
                r.tree_mut().command_mut(id).set(property, &value);
            }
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
                // A movie row's length is the new clip's, from the Library
                // of its server (`RundownMovieWidget::targetChanged`, C++
                // build 321): empty when the server has no such clip.
                let timecodes: Vec<Option<String>> = rows
                    .iter()
                    .map(|&id| {
                        let item = self.vm.rundown().tree().item(id);
                        (item.type_name == "MOVIE")
                            .then(|| self.library_timecode(&item.device_name, &target))
                    })
                    .collect();
                self.begin_change();
                self.vm.edit(|r| {
                    for (id, timecode) in rows.into_iter().zip(timecodes) {
                        let item = &mut r.tree_mut().node_mut(id).item;
                        if !takes_target(&item.type_name) {
                            continue;
                        }
                        item.name = target.clone();
                        if let Some(property) = target_property(&item.type_name) {
                            item.command.set(property, &Value::Text(target.clone()));
                        }
                        if let Some(timecode) = timecode {
                            item.timecode = timecode;
                        }
                    }
                });
            }
            InspectorEvent::Preview => self.vm.edit(|r| r.preview_event()),
            InspectorEvent::Statusbar(text, timeout) => self.status(text, timeout),
            InspectorEvent::ExecutePlayout(playout) => self.kept.playout.push(playout),
            // The rows draw their channel, layer and auto play from the
            // command, which the write already changed.
            InspectorEvent::ChannelChanged(_)
            | InspectorEvent::VideolayerChanged(_)
            | InspectorEvent::AutoPlayChanged(_)
            | InspectorEvent::UnitSettingsChanged => {}
        }
    }

    // The providers `RundownWidget` registers scan every tab of both panes,
    // so a gateway can lead into another rundown.
    fn gateway_entrances(&self, item_type: &str) -> Vec<(String, String)> {
        self.vm.workspace().gateway_entrances(item_type)
    }

    fn gateway_exit_labels(&self, gateway_id: &str) -> Vec<String> {
        self.vm.workspace().gateway_exit_labels(gateway_id)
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
        // `getLibraryMediaByDeviceAddress`: clips, stills and audio only, in
        // the order they were added.
        self.kept
            .library_names
            .borrow_mut()
            .names(&services.core, &device.address)
    }

    fn watch_folders(&self, server: &str) -> Vec<String> {
        let Some(services) = self.services() else {
            return Vec::new();
        };
        let Some(device) = services.core.devices.device_model_by_name(server) else {
            return Vec::new();
        };
        self.kept
            .library_names
            .borrow_mut()
            .folders(&services.core, &device.address)
    }

    fn read_template_scannable(&mut self, path: &str, force: bool) -> TemplateScanRead {
        let file = Path::new(path);
        if !file.exists() {
            return TemplateScanRead::Missing;
        }
        let stamp = template_scan::FileStamp::of(file);
        if let Some(functions) = self.kept.scans.lookup(path, &stamp) {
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
        self.kept.scans.remember(path, &stamp, functions.to_vec());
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

    fn drop_channel(&self) -> i32 {
        self.kept.drop_target.map_or(1, |(channel, _)| channel)
    }

    fn drop_videolayer(&self) -> i32 {
        self.kept.drop_target.map_or(10, |(_, layer)| layer)
    }

    fn watch_poll(&mut self) {
        self.kept.watch_poll = true;
    }

    fn media_info(&mut self, device: &str, name: &str, still: bool) -> Pending<Option<MediaInfo>> {
        let Some(client) = self.kept.links.media_info.clone() else {
            return Pending::Ready(None);
        };
        let now = self.now_millis();
        let devices = ShellDevices(self.shell.services);
        // A Library refresh since the last look: an answer that had already
        // arrived would have been cached and cleared in the C++, so it is
        // dropped and asked again. Fetches still running are kept.
        let forgotten = lock(&client).forgotten();
        if forgotten != self.kept.waits.media_forgotten {
            self.kept.waits.media_forgotten = forgotten;
            self.kept.waits.media.retain(|_, (_, answer)| {
                matches!(answer.try_recv(), Err(mpsc::TryRecvError::Empty))
            });
        }
        let lookup = lock(&client).request_with(
            &devices,
            || self.scanner_port(device),
            device,
            name,
            still,
            now,
        );
        let request = match lookup {
            Lookup::Done { text, known } => return Pending::Ready(Some(MediaInfo { text, known })),
            Lookup::Fetch(request) => request,
        };
        let (_, answer) = self
            .kept
            .waits
            .media
            .entry(request.key.clone())
            .or_insert_with(|| {
                let (send, answer) = mpsc::channel();
                let fetch = request.clone();
                let network = lock(&client).network();
                let task = async move {
                    let _ = send.send(media_info_client::fetch(&network, &fetch).await);
                };
                spawn_fetch(self.kept.links.runtime.as_ref(), task);
                (request.clone(), answer)
            });
        let result = match answer.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return Pending::Waiting,
            Err(mpsc::TryRecvError::Disconnected) => Err(()),
        };
        self.kept.waits.media.remove(&request.key);
        let (text, known) = lock(&client).answered(&request, result, now);
        Pending::Ready(Some(MediaInfo { text, known }))
    }

    fn reference_preview(&mut self, picture: &str) -> Option<egui::ColorImage> {
        let image = reference_image::decode(picture)?.to_rgba8();
        let size = [image.width() as usize, image.height() as usize];
        Some(egui::ColorImage::from_rgba_unmultiplied(
            size,
            image.as_raw(),
        ))
    }

    fn choose_file(&mut self, title: &str, start: &str, filter: &str) -> Pending<Option<String>> {
        let request = crate::picker::Request::open_file(title)
            .directory(start)
            .qt_filter(filter);
        match crate::picker::ask(&request) {
            std::task::Poll::Ready(path) => Pending::Ready(path.map(|p| p.display().to_string())),
            std::task::Poll::Pending => Pending::Waiting,
        }
    }

    fn capture_reference(
        &mut self,
        device: &str,
        channel: i32,
    ) -> Pending<(String, String, String)> {
        let Some(services) = self.kept.links.preview.clone() else {
            return Pending::Ready((String::new(), "Not available".into(), String::new()));
        };
        let now = self.now_millis();
        let key = (device.to_string(), channel);
        let waits = &mut self.kept.waits;
        if waits.capture.as_ref().map(|(k, _)| k) != Some(&key) {
            let capture = ReferenceCapture::start(&services, device, channel, now);
            waits.capture = Some((key, capture));
        }
        let answer = waits.capture.as_mut().and_then(|(_, c)| c.poll(now));
        match answer {
            Some(captured) => {
                waits.capture = None;
                Pending::Ready((captured.picture, captured.problem, captured.how))
            }
            None => Pending::Waiting,
        }
    }

    fn ndi_sources(&mut self, address: &str, port: i32) -> Pending<(Vec<String>, String)> {
        let key = (address.to_string(), port);
        let waits = &mut self.kept.waits;
        if waits.ndi.as_ref().map(|(k, _)| k) != Some(&key) {
            let (send, answer) = mpsc::channel();
            let (address, port) = key.clone();
            std::thread::spawn(move || {
                let _ = send.send(ndi_list(&address, port));
            });
            waits.ndi = Some((key, answer));
        }
        let answer = match waits.ndi.as_ref().map(|(_, a)| a.try_recv()) {
            Some(Ok(answer)) => answer,
            Some(Err(mpsc::TryRecvError::Empty)) => return Pending::Waiting,
            _ => (
                Vec::new(),
                "Could not reach the server: Unknown error".to_string(),
            ),
        };
        waits.ndi = None;
        Pending::Ready(answer)
    }

    fn sheet_connection(&mut self, device: &str, template: &str) -> SheetConnection {
        let Some(sheets) = self.sheets() else {
            return SheetConnection::default();
        };
        sheets.resolver.connection_for(device, template)
    }

    fn forget_sheet_connection(&mut self, device: &str, template: &str) {
        if let Some(sheets) = self.sheets() {
            sheets.resolver.forget_connection(device, template);
        }
    }

    fn sheet_project_for(&mut self, template: &str, rediscover: bool) -> bool {
        let Some(sheets) = self.sheets() else {
            return false;
        };
        let registry = sheets.resolver.registry();
        if rediscover {
            let settings = sheets.resolver.settings();
            registry
                .write()
                .unwrap_or_else(|p| p.into_inner())
                .discover(&*settings);
        }
        let known = registry
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .project_for_template(template)
            .is_valid();
        known
    }

    fn fetch_sheet_rows(&mut self, template: &str, tab: &str, request: &str, force: bool) {
        let (send, answer) = mpsc::channel::<SheetAnswer>();
        match self.sheets() {
            Some(SheetsLink {
                resolver,
                runtime: Some(runtime),
            }) => {
                let project = resolver
                    .registry()
                    .read()
                    .unwrap_or_else(|p| p.into_inner())
                    .project_for_template(template);
                let resolver = resolver.clone();
                let tab = tab.to_string();
                runtime.spawn(async move {
                    let _ = send.send(resolver.fetch_rows(&project, &tab, force).await);
                });
            }
            _ => {
                let _ = send.send(Err("Sheets are not running in this window".into()));
            }
        }
        // `sheetRowsReady` answers only the request asked last.
        let waits = &mut self.kept.waits;
        waits.sheet_rows.clear();
        waits.sheet_rows.insert(request.to_string(), answer);
    }

    fn sheet_rows(
        &mut self,
        request: &str,
    ) -> Option<Result<(Vec<SheetRow>, PanelSheetRowsOrigin), String>> {
        let now = self.now_millis();
        let answer = match self.kept.waits.sheet_rows.get(request)?.try_recv() {
            Ok(answer) => answer,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Err("The sheet read was dropped".into()),
        };
        self.kept.waits.sheet_rows.remove(request);
        Some(answer.map(|(rows, origin)| (rows, panel_origin(origin, now))))
    }

    /// `QApplication::clipboard()`: the one the rundowns use, so the data
    /// table's Ctrl+V and Ctrl+D read back what was copied (the default read
    /// nothing, found by tests/keys.rs).
    fn clipboard_text(&self) -> String {
        self.vm.workspace().clipboard_text()
    }

    fn set_clipboard_text(&mut self, text: &str) {
        self.vm.workspace_mut().clipboard().set_text(text);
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
/// A lock whose holder panicked is still the cache it was.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|p| p.into_inner())
}

/// `QString::toInt()` on trimmed text: 0 when it is not a number.
fn qt_to_int(text: &str) -> i32 {
    text.trim().parse().unwrap_or(0)
}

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
#[allow(
    clippy::disallowed_methods,
    reason = "tests may wait for threads, servers and clocks"
)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::hosted::TimedLocks;
    use crate::shell::Shell;
    use caspar_panel_status::server_status::ServerInfo;
    use caspar_rundown::RundownCommand;
    use caspar_rundown::{Effect, Place};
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
                        crate::rundown_vm::new_item(kind, label, label, "Studio A").unwrap(),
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

    /// Every text one frame of the Inspector paints.
    fn painted_texts(ctx: &egui::Context, f: impl FnMut(&mut egui::Ui)) -> Vec<String> {
        fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
            if let egui::Shape::Text(text) = shape {
                out.push(text.galley.text().to_string());
            } else if let egui::Shape::Vec(shapes) = shape {
                shapes.iter().for_each(|s| texts(s, out));
            }
        }
        let mut f = f;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| f(ui));
        });
        output.textures_delta.clear();
        let mut out = Vec::new();
        for clipped in &output.shapes {
            texts(&clipped.shape, &mut out);
        }
        out
    }

    /// The window opens on an empty "New Rundown": the C++ client sends no
    /// `emptyRundown` then, so its Inspector shows the Output form as
    /// InspectorOutputWidget.ui builds it (Video layer 0), not the
    /// `emptyRundown` defaults (Video layer 10). Once a rundown is emptied
    /// the defaults come.
    #[test]
    fn the_inspector_of_a_fresh_window_shows_the_form_as_built() {
        let config = Config::schema_defaults();
        let mut hosted = crate::hosted::HostedPanels::new(&config, None, false);
        assert!(hosted.rundown.model.rundown().tree().is_empty());
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let ctx = egui::Context::default();
        let mut shown = Vec::new();
        for _ in 0..2 {
            shown = painted_texts(&ctx, |ui| {
                let mut h = host(&mut shell, &mut timed);
                hosted.inspector.ui(ui, &mut hosted.rundown.model, &mut h);
            });
        }
        assert!(shown.iter().any(|t| t == "Video layer"), "{shown:?}");
        assert!(!shown.iter().any(|t| t == "10"), "{shown:?}");

        // A row added and removed again: now `emptyRundown` is sent.
        hosted.rundown.model.edit(|r| {
            let item = crate::rundown_vm::new_item("MOVIE", "Clip", "AMB", "Studio A").unwrap();
            let id = r.insert_item(item, Place::AfterCurrent);
            r.select(Some(id), &[id]);
        });
        let mut frame = |hosted: &mut crate::hosted::HostedPanels| {
            painted_texts(&ctx, |ui| {
                let mut h = host(&mut shell, &mut timed);
                hosted.inspector.ui(ui, &mut hosted.rundown.model, &mut h);
            })
        };
        frame(&mut hosted);
        hosted.rundown.model.edit(|r| r.remove_all_items());
        frame(&mut hosted);
        let shown = frame(&mut hosted);
        assert!(shown.iter().any(|t| t == "10"), "{shown:?}");
    }

    /// One server, "Studio A", with a shadow "Backup"; what is written to
    /// each is kept as "<server>: <AMCP>".
    #[derive(Clone, Default)]
    struct Recorder {
        sent: Arc<Mutex<Vec<String>>>,
    }

    impl Recorder {
        fn factory(&self) -> crate::hosted::OutsideFactory {
            let recorder = self.clone();
            Arc::new(move || crate::onair_host::Outside {
                servers: Box::new(recorder.clone()),
                host: Box::new(crate::onair_host::Offline),
                gpo: None,
                preview_redirect: false,
                runtime: None,
            })
        }

        fn take(&self) -> Vec<String> {
            self.sent.lock().unwrap().drain(..).collect()
        }
    }

    impl caspar_onair::Env for Recorder {
        fn targets(&self, device: &str) -> caspar_playout::Targets {
            caspar_playout::Targets {
                primary: (device == "Studio A")
                    .then(|| caspar_playout::DeviceTarget::new("Studio A", true, 0)),
                shadows: vec![caspar_playout::DeviceTarget::new("Backup", true, 0)],
            }
        }

        fn channel_fps(&self, _device: &str) -> Option<Vec<f64>> {
            Some(vec![25.0, 25.0])
        }

        fn settings(&self) -> caspar_onair::Settings {
            caspar_onair::Settings::default()
        }
    }

    impl crate::onair_host::Servers for Recorder {
        fn send(&self, device: &str, command: &str) {
            self.sent
                .lock()
                .unwrap()
                .push(format!("{device}: {command}"));
        }

        fn address_of(&self, _name: &str) -> Option<String> {
            Some("127.0.0.1".into())
        }
    }

    /// The window with a template row current, playing on a [`Recorder`].
    fn window_with_template() -> (crate::hosted::HostedPanels, Recorder, ItemId) {
        let config = Config::schema_defaults();
        let mut hosted = crate::hosted::HostedPanels::new(&config, None, false);
        let mut vm = CoreRundownVm::default();
        let template = vm.edit(|r| {
            let mut item =
                crate::rundown_vm::new_item("TEMPLATE", "Lower third", "lower-third", "Studio A")
                    .unwrap();
            if let Command::Template(t) = &mut item.command {
                t.set_invoke("leave");
                t.set_template_data_models(vec![caspar_commands::KeyValueModel::new(
                    "f0",
                    "Jane \"JD\" Doe",
                )]);
            }
            let id = r.insert_item(item, Place::AfterCurrent);
            r.select(Some(id), &[id]);
            id
        });
        let _ = vm.take_effects();
        hosted.rundown.model = vm;
        let recorder = Recorder::default();
        hosted.outside_override = Some(recorder.factory());
        (hosted, recorder, template)
    }

    /// What the Inspector fires on the window's rundown, as a click does.
    fn fire(hosted: &mut crate::hosted::HostedPanels, f: impl FnOnce(&mut Bridge<'_, '_>)) {
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut h = host(&mut shell, &mut timed);
        let mut bridge = Bridge::new(
            &mut hosted.rundown.model,
            &mut h,
            &mut hosted.inspector.kept,
            None,
        );
        assert!(bridge.selection().is_some());
        f(&mut bridge);
    }

    /// `SimpleModeWidget`'s invoke buttons: `setPendingInvokeOverride`
    /// on the template, then Invoke, so the button's function is what the
    /// server gets, once.
    #[test]
    fn a_simple_mode_invoke_button_plays_its_own_function() {
        let (mut hosted, recorder, template) = window_with_template();
        hosted
            .ops
            .playout
            .push(crate::host::ops::OpsPlayout::Invoke {
                at: crate::tab_item::TabItem::new(
                    hosted.rundown.model.active_tab().unwrap(),
                    template,
                ),
                function: "next".into(),
            });
        hosted.ops_playout(None);
        assert_eq!(
            recorder.take(),
            [
                r#"Studio A: CG 1-20 INVOKE 1 "next""#,
                r#"Backup: CG 1-20 INVOKE 1 "next""#,
            ]
        );
        // Used once: Invoke from the menu plays the row's own function.
        hosted.execute_playout(
            None,
            caspar_rundown::PlayoutType::Invoke,
            caspar_rundown::ActionSource::KeyPress,
            None,
            false,
        );
        assert_eq!(
            recorder.take(),
            [
                r#"Studio A: CG 1-20 INVOKE 1 "leave""#,
                r#"Backup: CG 1-20 INVOKE 1 "leave""#,
            ]
        );
    }

    // difference: ui/stored-data-drop-template-row-one-undo
    #[test]
    fn an_invoke_button_plays_its_function_on_the_server_and_shadow() {
        let (mut hosted, recorder, template) = window_with_template();
        let steps = hosted.rundown.model.rundown().undo_stack().count();
        // InspectorInvokeWidget::invokePlayClicked.
        fire(&mut hosted, |bridge| {
            bridge.set(
                template.raw(),
                "pendingInvokeOverride",
                Value::Text("show\\\"all\"".into()),
            );
            bridge.emit(InspectorEvent::ExecutePlayout(PlayoutType::Invoke));
        });
        hosted.ops_playout(None);
        // CasparDevice::invokeTemplate escapes \ and " in the label.
        assert_eq!(
            recorder.take(),
            [
                r#"Studio A: CG 1-20 INVOKE 1 "show\\\"all\"""#,
                r#"Backup: CG 1-20 INVOKE 1 "show\\\"all\"""#,
            ]
        );
        // The override went with the play, and the menu's Invoke (F7) plays
        // the row's own function again.
        hosted.execute_playout(
            None,
            caspar_rundown::PlayoutType::Invoke,
            caspar_rundown::ActionSource::KeyPress,
            None,
            false,
        );
        assert_eq!(
            recorder.take(),
            [
                r#"Studio A: CG 1-20 INVOKE 1 "leave""#,
                r#"Backup: CG 1-20 INVOKE 1 "leave""#,
            ]
        );
        // Setting the override is no edit of the rundown: no undo step.
        hosted.rundown.model.edit(|r| r.commit_edit_capture());
        assert_eq!(hosted.rundown.model.rundown().undo_stack().count(), steps);
    }

    #[test]
    fn the_update_button_sends_the_template_data_to_the_on_air_template() {
        let (mut hosted, recorder, template) = window_with_template();
        // InspectorTemplateWidget's Update: the tree's rows go to the
        // command first (updateTemplateDataModels), then Update.
        fire(&mut hosted, |bridge| {
            bridge.set(
                template.raw(),
                "templateDataModels",
                Value::KeyValues(vec![caspar_db::models::KeyValueModel::new(
                    "f0",
                    "Joe <b>&</b>",
                )]),
            );
            bridge.emit(InspectorEvent::ExecutePlayout(PlayoutType::Update));
        });
        hosted.ops_playout(None);
        // ItemScheduler::scheduleUpdate: the row's delay (0) on a timer,
        // served by the window's next pass.
        assert!(recorder.take().is_empty());
        hosted.pump(chrono::Local::now(), None);
        let sent = recorder.take();
        let data = "<templateData><componentData id=\\\"f0\\\"><data id=\\\"text\\\" value=\\\"Joe &lt;b&gt;&amp;&lt;/b&gt;\\\"/></componentData></templateData>";
        assert_eq!(
            sent,
            [
                format!("Studio A: CG 1-20 UPDATE 1 \"{data}\""),
                format!("Backup: CG 1-20 UPDATE 1 \"{data}\""),
            ]
        );
    }

    #[test]
    fn a_simple_mode_update_is_not_lost_when_the_inspector_draws_after_it() {
        let (mut hosted, recorder, _) = window_with_template();
        fire(&mut hosted, |bridge| {
            bridge.emit(InspectorEvent::ExecutePlayout(PlayoutType::Update));
        });
        // The Inspector panel is drawn later in the same frame.
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let ctx = egui::Context::default();
        run(&ctx, |ui| {
            let mut h = host(&mut shell, &mut timed);
            hosted.inspector.ui(ui, &mut hosted.rundown.model, &mut h);
        });
        assert!(shell.status.iter().all(|m| !m.text.contains("waits for")));
        hosted.ops_playout(None);
        hosted.pump(chrono::Local::now(), None);
        assert_eq!(recorder.take().len(), 2, "Update reached the servers");
    }

    // difference: ui/stored-data-drop-template-row-one-undo
    // difference: ui/stored-data-from-library-one-undo-step
    #[test]
    fn stored_data_dropped_on_a_template_row_fills_the_table_with_one_undo_step() {
        let (mut hosted, _, template) = window_with_template();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let ctx = egui::Context::default();
        let mut frame = |hosted: &mut crate::hosted::HostedPanels| {
            run(&ctx, |ui| {
                let mut h = host(&mut shell, &mut timed);
                hosted.inspector.ui(ui, &mut hosted.rundown.model, &mut h);
            })
        };
        frame(&mut hosted);
        let steps = hosted.rundown.model.rundown().undo_stack().count();
        // RundownTemplateWidget::dropEvent on the selected row.
        let tab = hosted.rundown.model.active_tab().unwrap();
        caspar_panel_rundown::model::RundownViewModel::apply(
            &mut hosted.rundown.model,
            caspar_panel_rundown::model::RundownAction::AddTemplateData {
                tab: caspar_panel_rundown::model::TabId(tab.0),
                value: "stored/lower-third-1".into(),
            },
        );
        hosted.library_requests(Vec::new());
        frame(&mut hosted);
        let tree = hosted.rundown.model.rundown().tree();
        let Command::Template(t) = tree.command(template) else {
            panic!("not a template");
        };
        assert!(t.use_stored_data());
        let rows: Vec<(String, String)> = t
            .template_data_models()
            .iter()
            .map(|m| (m.key().to_string(), m.value().to_string()))
            .collect();
        assert_eq!(
            rows,
            [("f0".to_string(), "stored/lower-third-1".to_string())]
        );
        // Stored data is sent as is (getTemplateData).
        assert_eq!(t.template_data(), "stored/lower-third-1");
        // Saved as TemplateCommand::writeProperties writes it (the rundown
        // XML differential holds that writer to the C++ one).
        let xml = String::from_utf8(hosted.rundown.model.rundown().save_xml(false, "")).unwrap();
        let compact: String = xml.split_whitespace().collect();
        assert!(
            compact.contains("<usestoreddata>true</usestoreddata>"),
            "{xml}"
        );
        assert!(
            compact.contains("<templatedata><componentdata><id>f0</id><value>stored/lower-third-1</value></componentdata></templatedata>"),
            "{xml}"
        );
        hosted.rundown.model.edit(|r| r.commit_edit_capture());
        assert_eq!(
            hosted.rundown.model.rundown().undo_stack().count(),
            steps + 1
        );
        hosted.rundown.model.edit(|r| r.undo());
        // Undo restores a snapshot, under new ids.
        let tree = hosted.rundown.model.rundown().tree();
        let restored = tree
            .all()
            .into_iter()
            .find(|&id| tree.item(id).type_name == "TEMPLATE");
        let Command::Template(t) = tree.command(restored.unwrap()) else {
            panic!("not a template");
        };
        assert!(!t.use_stored_data());
        assert_eq!(t.template_data_models()[0].key(), "f0");
        assert_eq!(t.template_data_models()[0].value(), "Jane \"JD\" Doe");
    }

    /// `TemplateDataTreeBaseWidget::dropMimeData` (item 215): stored data
    /// dropped on the Inspector's template data table is
    /// `AddTemplateDataEvent(name, true)`: one `f0` row, stored data on,
    /// saved as the C++ writes it, and one undo step.
    // difference: ui/stored-data-from-library-one-undo-step
    #[test]
    fn stored_data_dropped_on_the_inspector_table_is_one_undo_step() {
        use caspar_panel_library::drag::{LibraryDrag, LIBRARY_DATA_ITEM_MIME};
        let (mut hosted, _, template) = window_with_template();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let ctx = egui::Context::default();
        let mut frame = |hosted: &mut crate::hosted::HostedPanels, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(420.0, 1600.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let mut h = host(&mut shell, &mut timed);
                    hosted.inspector.ui(ui, &mut hosted.rundown.model, &mut h);
                });
            });
            output.textures_delta.clear();
        };
        frame(&mut hosted, Vec::new());
        let steps = hosted.rundown.model.rundown().undo_stack().count();
        let stored = |hosted: &crate::hosted::HostedPanels| {
            let Command::Template(t) = hosted.rundown.model.rundown().tree().command(template)
            else {
                panic!("not a template");
            };
            t.use_stored_data()
        };
        // Where the table is depends on the sections above it: drag over
        // the panel from the top and let go at each step until the table
        // takes it.
        let mut y = 4.0;
        while !stored(&hosted) {
            assert!(y < 1600.0, "no part of the Inspector took the drop");
            let at = egui::pos2(200.0, y);
            egui::DragAndDrop::set_payload(
                &ctx,
                LibraryDrag {
                    mime: LIBRARY_DATA_ITEM_MIME,
                    data: "<treeWidgetData>,,stored/lower-third-1".into(),
                },
            );
            frame(&mut hosted, vec![egui::Event::PointerMoved(at)]);
            frame(
                &mut hosted,
                vec![egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                }],
            );
            egui::DragAndDrop::clear_payload(&ctx);
            y += 6.0;
        }
        let r = hosted.rundown.model.rundown();
        let Command::Template(t) = r.tree().command(template) else {
            panic!("not a template");
        };
        let rows: Vec<(String, String)> = t
            .template_data_models()
            .iter()
            .map(|m| (m.key().to_string(), m.value().to_string()))
            .collect();
        assert_eq!(
            rows,
            [("f0".to_string(), "stored/lower-third-1".to_string())]
        );
        let xml = String::from_utf8(r.save_xml(false, "")).unwrap();
        let compact: String = xml.split_whitespace().collect();
        assert!(
            compact.contains("<usestoreddata>true</usestoreddata>"),
            "{xml}"
        );
        assert!(
            compact.contains("<templatedata><componentdata><id>f0</id><value>stored/lower-third-1</value></componentdata></templatedata>"),
            "{xml}"
        );
        // The step is recorded at the drop, not left open for a later edit.
        assert!(!r.has_edit_capture());
        assert_eq!(r.undo_stack().count(), steps + 1);
        assert!(r
            .undo_stack()
            .undo_text()
            .is_some_and(|t| t.starts_with("Edit")));
        hosted.rundown.model.edit(|r| r.undo());
        let tree = hosted.rundown.model.rundown().tree();
        let restored = tree
            .all()
            .into_iter()
            .find(|&id| tree.item(id).type_name == "TEMPLATE");
        let Command::Template(t) = tree.command(restored.unwrap()) else {
            panic!("not a template");
        };
        assert!(!t.use_stored_data());
    }

    #[test]
    fn the_selection_is_the_current_row_and_every_selected_row() {
        let (mut vm, ids) = rundown();
        vm.edit(|r| r.select(Some(ids[1]), &ids[1..]));
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut h = host(&mut shell, &mut timed);
        let mut kept = Kept::default();
        let bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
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
        let mut kept = Kept::default();
        let steps = vm.rundown().undo_stack().count();
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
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
        assert_eq!(r.tree().command(ids[0]).base().videolayer(), 20);
        vm.edit(|r| r.undo());
        let r = vm.rundown();
        let movie = r.tree().top_level()[0];
        assert_eq!(r.tree().command(movie).base().channel(), 1);
        assert_eq!(r.tree().command(movie).base().videolayer(), 10);
    }

    /// The Disabled box reaches the row's widget as `disabledChanged`, so
    /// a disabled row's loop stops on air, as Ctrl+D's does.
    #[test]
    fn the_disabled_box_tells_the_on_air_layer() {
        let (mut vm, ids) = rundown();
        vm.take_effects();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut h = host(&mut shell, &mut timed);
        let mut kept = Kept::default();
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
        InspectorHost::set(&mut bridge, ids[2].raw(), "disabled", Value::Bool(true));
        assert_eq!(
            InspectorHost::get(&bridge, ids[2].raw(), "disabled"),
            Value::Bool(true)
        );
        let effects: Vec<Effect> = vm.take_effects().into_iter().map(|(_, e)| e).collect();
        assert!(effects.contains(&Effect::DisabledChanged {
            item: ids[2],
            disabled: true
        }));
    }

    /// The Auto-Loop box and delay reach the row's loop on air: they come
    /// out as the rundown's auto-loop effects, as the context menu's do.
    #[test]
    fn the_auto_loop_box_and_delay_tell_the_on_air_layer() {
        let (mut vm, ids) = rundown();
        vm.take_effects();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut h = host(&mut shell, &mut timed);
        let mut kept = Kept::default();
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
        InspectorHost::set(&mut bridge, ids[2].raw(), "autoLoopDelay", Value::Int(9));
        InspectorHost::set(&mut bridge, ids[2].raw(), "autoLoop", Value::Bool(true));
        assert_eq!(
            InspectorHost::get(&bridge, ids[2].raw(), "autoLoop"),
            Value::Bool(true)
        );
        let effects: Vec<Effect> = vm.take_effects().into_iter().map(|(_, e)| e).collect();
        assert!(effects.contains(&Effect::AutoLoopDelayChanged {
            item: ids[2],
            seconds: 9
        }));
        assert!(effects.contains(&Effect::AutoLoopChanged {
            item: ids[2],
            auto_loop: true
        }));
        assert_eq!(
            vm.rundown().tree().command(ids[2]).auto_loop(),
            Some((true, 9))
        );
    }

    #[test]
    fn a_write_no_field_reported_opens_a_capture_a_rundown_operation_records() {
        let (mut vm, ids) = rundown();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut h = host(&mut shell, &mut timed);
        let mut kept = Kept::default();
        let steps = vm.rundown().undo_stack().count();
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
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

    // difference: ui/stored-data-drop-template-row-one-undo
    #[test]
    fn label_device_and_target_go_to_the_selected_rows() {
        let (mut vm, ids) = rundown();
        vm.edit(|r| r.select(Some(ids[0]), &[ids[0], ids[2]]));
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut h = host(&mut shell, &mut timed);
        let mut kept = Kept::default();
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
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

    /// `RundownMovieWidget::targetChanged` (C++ build 321): the row's length
    /// is the new clip's from its server's Library, and empty when that
    /// server has no such clip. A still keeps its (empty) timecode; neither
    /// row draws a thumbnail (the C++ label is hidden and never shown).
    #[test]
    fn a_new_target_takes_the_clip_length_from_the_library() {
        let services =
            crate::services::Services::start(&caspar_core::client::DatabaseSource::Memory)
                .expect("database");
        let db = &services.core.database;
        // A new database on Windows starts with the server "Localhost".
        for seeded in db.get_devices() {
            db.delete_device(seeded.id);
        }
        for (name, address) in [("Studio A", "127.0.0.1"), ("Studio B", "127.0.0.2")] {
            db.insert_device(&caspar_db::DeviceModel {
                name: name.into(),
                address: address.into(),
                port: 5250,
                shadow: "No".into(),
                channels: 2,
                ..Default::default()
            })
            .expect("device");
        }
        let clip = |name: &str, kind: &str, timecode: &str| caspar_db::LibraryModel {
            name: name.into(),
            label: name.into(),
            r#type: kind.into(),
            timecode: timecode.into(),
            size: -1,
            ..Default::default()
        };
        db.update_library_media(
            "127.0.0.1",
            &[],
            &[
                clip("AMB", "MOVIE", "00:00:12:10"),
                clip("LOGO", "STILL", ""),
            ],
        );
        db.update_library_media("127.0.0.2", &[], &[clip("AMB", "MOVIE", "00:01:00:00")]);

        let (mut vm, ids) = rundown();
        vm.edit(|r| {
            r.tree_mut().node_mut(ids[0]).item.timecode = "00:00:05:00".into();
            r.select(Some(ids[0]), &[ids[0], ids[2]]);
        });
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut h = host(&mut shell, &mut timed);
        h.services = Some(&services);
        let mut kept = Kept::default();
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
        bridge.emit(InspectorEvent::TargetChanged("AMB".into()));
        assert_eq!(vm.rundown().tree().item(ids[0]).timecode, "00:00:12:10");
        assert_eq!(vm.rundown().tree().item(ids[2]).timecode, "");
        assert_eq!(vm.rundown().tree().item(ids[2]).name, "AMB");

        // The lookup is on the row's own server.
        vm.edit(|r| r.tree_mut().node_mut(ids[0]).item.device_name = "Studio B".into());
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
        bridge.emit(InspectorEvent::TargetChanged("AMB".into()));
        assert_eq!(vm.rundown().tree().item(ids[0]).timecode, "00:01:00:00");

        // A clip the server does not have: no length, not the old one.
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
        bridge.emit(InspectorEvent::TargetChanged("NOT-THERE".into()));
        assert_eq!(vm.rundown().tree().item(ids[0]).timecode, "");

        // The duration column reads it.
        vm.edit(|r| r.tree_mut().node_mut(ids[0]).item.device_name = "Studio A".into());
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
        bridge.emit(InspectorEvent::TargetChanged("AMB".into()));
        let tab = vm.active_tab().expect("a tab");
        let rows = vm.tab_rows(tab);
        let row = rows
            .iter()
            .find(|r| r.id == caspar_panel_rundown::model::ItemId(ids[0].raw()))
            .expect("row");
        assert_eq!(
            row.clip.as_ref().map(|c| c.timecode.as_str()),
            Some("00:00:12:10")
        );
    }

    /// Without a database (examples, a safe start) the Library has no
    /// clips, so a new target leaves a movie row without a length, as the
    /// C++ does with an empty Library.
    #[test]
    fn a_new_target_without_a_database_has_no_length() {
        let (mut vm, ids) = rundown();
        vm.edit(|r| r.tree_mut().node_mut(ids[0]).item.timecode = "00:00:05:00".into());
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut h = host(&mut shell, &mut timed);
        let mut kept = Kept::default();
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
        bridge.emit(InspectorEvent::TargetChanged("AMB".into()));
        assert_eq!(vm.rundown().tree().item(ids[0]).timecode, "");
    }

    #[test]
    fn preview_plays_the_selected_mixer_rows_and_playout_is_queued() {
        let (mut vm, ids) = rundown();
        vm.edit(|r| r.select(Some(ids[1]), &ids));
        vm.take_effects();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut h = host(&mut shell, &mut timed);
        let mut kept = Kept::default();
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
        bridge.emit(InspectorEvent::Preview);
        bridge.emit(InspectorEvent::ExecutePlayout(PlayoutType::Invoke));
        bridge.emit(InspectorEvent::Statusbar("Saved".into(), 0));
        let effects: Vec<Effect> = vm.take_effects().into_iter().map(|(_, e)| e).collect();
        assert_eq!(effects, vec![Effect::ExecutePlay { item: ids[1] }]);
        assert_eq!(kept.playout, vec![PlayoutType::Invoke]);
        assert_eq!(shell.status.last().map(|m| m.text.as_str()), Some("Saved"));
    }

    #[test]
    fn lists_without_a_database_are_a_new_databases() {
        let (mut vm, _) = rundown();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut h = host(&mut shell, &mut timed);
        let mut kept = Kept::default();
        let bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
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
            tab: caspar_panel_rundown::model::TabId(vm.active_tab().expect("a tab").0),
            item: ViewId(id.raw()),
            toggle: false,
            extend: false,
        });
    }

    /// Deep review of #148, finding 3: switching to a tab whose current row
    /// has the same id (ids count from 1 in every rundown) shows that tab's
    /// row, so an edit never lands on a row the operator cannot see.
    #[test]
    fn a_tab_switch_to_the_same_row_id_shows_the_new_tabs_row() {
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
        let kind = |h: &InspectorHosting| h.panel.selection().map(|s| s.kind);
        assert_eq!(kind(&hosting), Some(ItemKind::Movie));
        // An edit in progress on the movie when the tab changes.
        let first_tab = vm.active_tab().unwrap();
        let steps = vm.rundown().undo_stack().count();
        {
            let mut shell = Shell::new(Config::schema_defaults(), false);
            let mut timed = TimedLocks::new();
            let mut h = host_at(&mut shell, &mut timed, 10_050);
            let mut kept = std::mem::take(&mut hosting.kept);
            let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
            InspectorHost::set(&mut bridge, ids[0].raw(), "duration", Value::Int(250));
            hosting.kept = kept;
        }

        // A second tab of stills, its current row the movie's id.
        vm.handle_event(&Event::from(caspar_core::events::NewRundownEvent));
        vm.edit(|r| {
            let stills: Vec<ItemId> = ["One", "Two", "Three"]
                .iter()
                .map(|label| {
                    r.insert_item(
                        crate::rundown_vm::new_item("STILL", label, label, "Studio A").unwrap(),
                        Place::AfterCurrent,
                    )
                })
                .collect();
            let same = *stills.iter().find(|id| id.raw() == ids[0].raw()).unwrap();
            r.select(Some(same), &[same]);
        });
        assert_eq!(vm.rundown().current().map(ItemId::raw), Some(ids[0].raw()));
        frame(&mut vm, &mut hosting, 10_100);
        assert_eq!(kind(&hosting), Some(ItemKind::Still), "the new tab's row");
        // The movie's edit is one step in its own rundown.
        let first = vm.rundown_of(first_tab).unwrap();
        assert!(!first.has_edit_capture());
        assert_eq!(first.undo_stack().count(), steps + 1);
        assert_eq!(
            vm.rundown().undo_stack().count(),
            3,
            "the new tab's three inserts only"
        );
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

    /// Without a running client there is no bus, but a Library click still
    /// takes the Inspector, as the C++ `EventManager` always delivers it.
    #[test]
    fn a_library_row_takes_the_inspector_without_a_running_client() {
        let (mut vm, _ids) = rundown();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut hosting = InspectorHosting::new();
        let ctx = egui::Context::default();
        run(&ctx, |ui| {
            let mut h = host_at(&mut shell, &mut timed, 10_000);
            hosting.ui(ui, &mut vm, &mut h);
        });
        assert!(hosting.panel.selection().is_some(), "the rundown row");
        let generation = hosting.generation;
        hosting.library_selected(LibraryItem {
            name: "AMB".into(),
            r#type: "MOVIE".into(),
            device_name: "Studio A".into(),
            ..LibraryItem::default()
        });
        run(&ctx, |ui| {
            let mut h = host_at(&mut shell, &mut timed, 20_000);
            assert!(h.services.is_none());
            hosting.ui(ui, &mut vm, &mut h);
        });
        assert!(hosting.panel.selection().is_none(), "the library view");
        assert_eq!(hosting.generation, generation + 1);
        assert!(hosting.library_direct.is_empty());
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
        let mut kept = std::mem::take(&mut hosting.kept);
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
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

    // ---- the follow-ups: scanner, reference picture, NDI, sheets ----

    fn sheets_link(runtime: Option<tokio::runtime::Handle>) -> SheetsLink {
        let settings: Arc<dyn caspar_sheets::Settings> =
            Arc::new(caspar_sheets::MemorySettings::new());
        let registry = Arc::new(std::sync::RwLock::new(
            caspar_sheets::project::SheetsProjectRegistry::new(),
        ));
        SheetsLink {
            resolver: SheetDataResolver::new(settings, registry),
            runtime,
        }
    }

    #[test]
    fn the_scanner_port_comes_from_settings_then_8000_and_is_kept_a_minute() {
        let (mut vm, _) = rundown();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut kept = Kept::default();
        {
            let mut h = host_at(&mut shell, &mut timed, 0);
            let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
            bridge.set_config("ScannerPort", " 9250 ");
            assert_eq!(bridge.scanner_port("Studio A"), 9250);
            bridge.set_config("ScannerPort", "70000");
            assert_eq!(bridge.scanner_port("Studio A"), 9250, "kept");
            assert_eq!(bridge.scanner_port("Studio B"), 8000, "out of range");
        }
        let mut h = host_at(&mut shell, &mut timed, 61_000);
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
        assert_eq!(bridge.scanner_port("Studio A"), 8000, "read again");
    }

    #[test]
    fn media_info_for_an_unknown_server_is_nothing_to_show() {
        let (mut vm, _) = rundown();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut kept = Kept::default();
        kept.links.media_info = Some(Arc::new(Mutex::new(MediaInfoClient::new())));
        let mut h = host(&mut shell, &mut timed);
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
        assert_eq!(
            bridge.media_info("Nowhere", "AMB", false),
            Pending::Ready(Some(MediaInfo {
                text: String::new(),
                known: false
            }))
        );
        assert!(kept.waits.media.is_empty());
    }

    #[test]
    fn a_silent_scanner_never_holds_up_the_frame() {
        // Accepts and never answers: the fetch is handed off at once, on the
        // window's runtime or on a thread of its own, and ends in Qt's 3 s.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let held = std::thread::spawn(move || {
            let mut sockets = Vec::new();
            for _ in 0..2 {
                sockets.push(listener.accept().unwrap().0);
            }
            std::thread::sleep(std::time::Duration::from_secs(5));
        });
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let client = MediaInfoClient::new();
        let request = FetchRequest {
            key: "k".into(),
            host: "127.0.0.1".into(),
            port,
            path: "/media/info/AMB".into(),
            still: false,
        };
        let mut answers = Vec::new();
        for handle in [Some(runtime.handle()), None] {
            let (send, answer) = mpsc::channel();
            let network = client.network();
            let fetch = request.clone();
            let started = std::time::Instant::now();
            spawn_fetch(handle, async move {
                let _ = send.send(media_info_client::fetch(&network, &fetch).await);
            });
            assert!(started.elapsed() < std::time::Duration::from_millis(50));
            assert!(answer.try_recv().is_err(), "nothing yet");
            answers.push(answer);
        }
        for answer in answers {
            let result = answer.recv_timeout(std::time::Duration::from_secs(5));
            assert_eq!(result, Ok(Err(())), "gave up after the transfer timeout");
        }
        drop(held);
    }

    #[test]
    fn a_reference_picture_is_decoded_for_the_preview() {
        let (mut vm, _) = rundown();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut kept = Kept::default();
        let mut h = host(&mut shell, &mut timed);
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
        let picture = reference_image::encode(&image::DynamicImage::new_rgb8(64, 36));
        let preview = bridge.reference_preview(&picture).expect("decoded");
        assert_eq!(preview.resolution(), [64, 36]);
        assert!(bridge.reference_preview("not a picture").is_none());
    }

    #[test]
    fn without_the_preview_services_a_capture_says_so() {
        let (mut vm, _) = rundown();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut kept = Kept::default();
        let mut h = host(&mut shell, &mut timed);
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
        assert_eq!(
            bridge.capture_reference("Studio A", 1),
            Pending::Ready((String::new(), "Not available".into(), String::new()))
        );
    }

    /// A server that answers one `NDI LIST` with `reply`, in two pieces.
    fn ndi_server(reply: &'static str) -> u16 {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut asked = [0u8; 10];
            socket.read_exact(&mut asked).unwrap();
            assert_eq!(&asked, b"NDI LIST\r\n");
            let (first, rest) = reply.split_at(reply.len() / 2);
            socket.write_all(first.as_bytes()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
            socket.write_all(rest.as_bytes()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(200));
        });
        port
    }

    // difference: ui/inspector-network-answers
    #[test]
    fn ndi_sources_are_asked_of_the_server_and_polled_until_they_come() {
        let port = ndi_server(
            "200 NDI LIST OK\r\n1 \"HOST (Cam 1)\" 10.0.0.2:5961\r\n2 \"HOST (Cam 2)\" 10.0.0.2:5962\r\n\r\n",
        );
        let (mut vm, _) = rundown();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut kept = Kept::default();
        let mut h = host(&mut shell, &mut timed);
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let answer = loop {
            if let Pending::Ready(answer) = bridge.ndi_sources("127.0.0.1", port as i32) {
                break answer;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!(
            answer,
            (
                vec!["HOST (Cam 1)".to_string(), "HOST (Cam 2)".to_string()],
                String::new()
            )
        );
        assert!(kept.waits.ndi.is_none());
    }

    // difference: ui/inspector-network-answers
    #[test]
    fn an_ndi_list_the_server_refuses_or_cannot_take_says_why() {
        let port = ndi_server("501 NDI LIST FAILED\r\n");
        let (sources, problem) = ndi_list("127.0.0.1", port as i32);
        assert!(sources.is_empty());
        assert!(problem.starts_with("The server could not list NDI sources."));

        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = closed.local_addr().unwrap().port();
        drop(closed);
        assert_eq!(
            ndi_list("127.0.0.1", port as i32),
            (
                Vec::new(),
                "Could not reach the server: Connection refused".to_string()
            )
        );
    }

    #[test]
    fn sheet_rows_come_back_for_the_request_asked_last() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let (mut vm, _) = rundown();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut kept = Kept::default();
        kept.links.sheets = Some(sheets_link(Some(runtime.handle().clone())));
        let mut h = host(&mut shell, &mut timed);
        let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
        assert!(!bridge.sheet_project_for("SHOW/lower", true));
        assert!(!bridge.sheet_connection("Studio A", "SHOW/lower").is_valid());
        bridge.fetch_sheet_rows("SHOW/lower", "Names", "first", false);
        bridge.fetch_sheet_rows("SHOW/lower", "Names", "second", false);
        assert_eq!(
            bridge.sheet_rows("first"),
            None,
            "only the last is answered"
        );
        runtime.block_on(tokio::task::yield_now());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let answer = loop {
            if let Some(answer) = bridge.sheet_rows("second") {
                break answer;
            }
            assert!(std::time::Instant::now() < deadline);
            runtime.block_on(tokio::task::yield_now());
        };
        assert_eq!(answer, Err("No sheet project for this template".into()));
        assert_eq!(bridge.sheet_rows("second"), None, "answered once");
    }

    #[test]
    fn rows_say_how_old_they_are_and_where_they_came_from() {
        let origin = SheetRowsOrigin {
            source: caspar_sheets::rows::Source::Cache,
            cached_at_ms: Some(1_000),
            columns: vec!["Name".into()],
        };
        let shown = panel_origin(origin, 62_500);
        assert_eq!(shown.source, caspar_sheets::rows::Source::Cache);
        assert_eq!(shown.age_seconds, Some(61));
        assert_eq!(shown.cached_at_text.len(), "yyyy-MM-dd HH:mm:ss".len());
        assert_eq!(shown.columns, vec!["Name".to_string()]);
        let unknown = panel_origin(SheetRowsOrigin::default(), 0);
        assert_eq!(unknown.age_seconds, None);
        assert!(unknown.cached_at_text.is_empty());
    }

    #[test]
    fn the_library_drop_target_and_watch_poll_reach_the_shell() {
        let (mut vm, _) = rundown();
        let mut shell = Shell::new(Config::schema_defaults(), false);
        let mut timed = TimedLocks::new();
        let mut hosting = InspectorHosting::new();
        let mut kept = std::mem::take(&mut hosting.kept);
        {
            let mut h = host(&mut shell, &mut timed);
            let mut bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
            assert_eq!((bridge.drop_channel(), bridge.drop_videolayer()), (1, 10));
            bridge.watch_poll();
        }
        hosting.kept = kept;
        hosting.set_drop_target(3, 25);
        assert!(hosting.take_watch_poll_request());
        assert!(!hosting.take_watch_poll_request(), "once");
        let mut kept = std::mem::take(&mut hosting.kept);
        let mut h = host(&mut shell, &mut timed);
        let bridge = Bridge::new(&mut vm, &mut h, &mut kept, None);
        assert_eq!((bridge.drop_channel(), bridge.drop_videolayer()), (3, 25));
    }
}

#[cfg(test)]
mod color_tests {
    use super::egui::Color32;
    use super::inspector_colors;
    use crate::theme::Theme;

    /// The header bars take `QTreeView::item:has-children` (the style
    /// sheet's brush wins over the items' rgb(45, 45, 45)); .ui headers take
    /// the tree's colour, the white-titled ones white unless the bar is light.
    #[test]
    fn headers_and_labels_follow_each_theme() {
        let flat = inspector_colors(Theme::Flat);
        assert_eq!(flat.header_fill, Color32::from_rgb(45, 45, 45));
        assert_eq!(flat.header_text, Color32::from_rgb(190, 190, 190));
        assert_eq!(flat.lifted_header_text, Color32::WHITE);
        assert_eq!(flat.label, Color32::from_rgb(190, 190, 190));

        let curve = inspector_colors(Theme::Curve);
        assert_eq!(curve.header_fill, Color32::from_rgb(55, 55, 55));
        assert_eq!(curve.lifted_header_text, Color32::WHITE);

        let light = inspector_colors(Theme::Light);
        assert_eq!(light.header_fill, Color32::from_rgb(255, 255, 255));
        assert_eq!(light.header_text, Color32::from_rgb(100, 100, 100));
        // difference: panel-inspector/light-white-header-titles-readable
        assert_eq!(light.lifted_header_text, light.header_text);
        assert_eq!(light.label, Color32::from_rgb(100, 100, 100));
        assert_eq!(light.background, Color32::from_rgb(248, 248, 248));
    }
}

#[cfg(test)]
#[path = "inspector_window_tests.rs"]
mod window_tests;
