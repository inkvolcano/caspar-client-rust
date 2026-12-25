//! The rundown panel's model over the real rundown logic: every open
//! rundown, in tabs and split panes (`caspar-rundown-tabs`).
//!
//! [`CoreRundownVm`] keeps a [`Workspace`] of rundowns whose rows hold the
//! real command types, turns it into the [`RundownView`] the panel draws,
//! and the panel's [`RundownAction`]s into calls on the workspace. What the
//! workspace asks of the window comes out in queues the shell empties once a
//! frame: events for the bus, file and URL requests, the preset dialog, the
//! rundowns' effects.
//!
//! "The rundown" below (`rundown()`, `edit()`, `path()`) is the active
//! one: the current tab of the focused pane.

// Item 321: a new variant of an event or effect enum must be handled or
// named as ignored here, never fall into a `_` arm.
#![deny(clippy::wildcard_enum_match_arm)]

use std::collections::HashMap;

use caspar_commands::item_factory::{FactorySettings, LibraryItem};
use caspar_commands::Command as Cmd;
use caspar_common::drop_rules::Place as DropPlace;
use caspar_core::events::Event;
use caspar_panel_rundown::keys::KeyCommand;
use caspar_panel_rundown::menus::{AutoLoop, ContextCommand, RundownCommand as MenuCommand};
use caspar_panel_rundown::model::{
    AudioTime, DisplaySettings, DragPayload, DropdownEnabled, Gateway, Group, ItemId as ViewId,
    Pane, RevealSelect, RundownAction, RundownItem, RundownTab, RundownView, SplitOrientation,
    TabId as ViewTab,
};
use caspar_panel_rundown::RundownViewModel;
use caspar_panel_status::osc_time::OscTime;

use crate::tab_item::TabItem;
use caspar_rundown::{
    ActionSource, Effect, Host, Item, ItemId, PasteOptions, Place, PlayoutType, Rundown,
    RundownCommand, TriggerBanks,
};
use caspar_rundown_tabs::clipboard::MemoryClipboard;
use caspar_rundown_tabs::{
    CommandCodec, Orientation, Out, PaneId, SelectionCommand, SystemClipboard, TabId, Workspace,
};

/// The path a never saved rundown shows (`Rundown::DEFAULT_NAME`).
pub const NEW_RUNDOWN: &str = "New Rundown";

/// What a tab asks of the file layer (`caspar-rundown-io` in the shell).
#[derive(Clone, Debug, PartialEq)]
pub enum FileRequest {
    /// File > Open Rundown...: ask for a file, then call
    /// [`CoreRundownVm::open_rundown`] with it.
    Choose,
    /// Read `path` into the tab (it is new and empty, or was emptied for a
    /// reload).
    Open {
        /// The tab to read into.
        tab: TabId,
        /// The file.
        path: String,
        /// Whether this is Reload Rundown.
        reload: bool,
    },
    /// Save the tab.
    Save {
        /// The tab to save.
        tab: TabId,
        /// Whether to ask for a new name.
        save_as: bool,
    },
    /// The tab is about to close: ask about unsaved changes, then call
    /// [`CoreRundownVm::finish_close`], or do nothing on Cancel.
    Close {
        /// The tab that wants to close.
        tab: TabId,
    },
}

/// A tab's rundown as [`CoreRundownVm::pump`] compares it from frame to
/// frame: its tab, row count, current row, selection size and undo history.
type Fingerprint = (TabId, usize, Option<ItemId>, usize, usize, usize);

/// A playout action waiting for the on-air host: the tab, the row (`None`
/// is the tab's current row), what to do and where it came from.
pub type PlayoutRequest = (TabId, Option<ItemId>, PlayoutType, ActionSource);

/// A new row of a type, with its command's defaults.
pub fn new_item(type_name: &str, label: &str, name: &str, device: &str) -> Option<Item<Cmd>> {
    let mut item = caspar_rundown::file::new_item(type_name)?;
    item.label = label.to_string();
    item.name = name.to_string();
    item.device_name = device.to_string();
    Some(item)
}

/// A new row for a Library item (`RundownItemFactory::createWidget`, then
/// `insertRundownItem`'s drop channel and layer): see
/// [`caspar_rundown::file::library_item`]. The five widgets that take the
/// Library item's name into their command (audio, image scroller, movie,
/// still, template) do so, a movie keeps its timecode and freezes on load
/// when the settings say so, and a gateway keeps its default channel and
/// layer, as in the original.
pub fn library_row(
    model: &caspar_panel_library::LibraryModel,
    factory: FactorySettings,
    channel: i32,
    videolayer: i32,
) -> Option<Item<Cmd>> {
    let item = LibraryItem {
        item_type: model.r#type.clone(),
        device_name: model.device_name.clone(),
        label: model.label.clone(),
        name: model.name.clone(),
        timecode: model.timecode.clone(),
    };
    let mut row = caspar_rundown::file::library_item(&item, factory, channel, videolayer)?;
    // The audio widget keeps the Library model's length too
    // (`RundownItemFactory`), though only a movie's is saved.
    if model.r#type == "AUDIO" && row.timecode.is_empty() {
        row.timecode = model.timecode.clone();
    }
    Some(row)
}

fn group_command() -> Cmd {
    Cmd::for_item_type("GROUP").expect("the group command type")
}

/// The system clipboard when there is one, memory otherwise (no window
/// system: tests, a headless run).
///
/// The handle is kept for as long as the window's rundowns are. On X11 the
/// copied text is served by the program that copied it, and arboard stops
/// serving it when its last handle is dropped: a handle made for one copy
/// and dropped straight after left the text only with a clipboard manager,
/// and on a machine without one (a bare playout box) the next paste, in
/// this client or the C++ one, found nothing. Qt's clipboard lives as long
/// as the application, which is what this does.
#[derive(Default)]
pub(crate) struct ShellClipboard {
    memory: MemoryClipboard,
    system: std::sync::Mutex<Option<arboard::Clipboard>>,
    /// What the window and the rundowns hand each other (item 281).
    bridge: std::sync::Arc<crate::os_clipboard::ClipboardBridge>,
}

impl ShellClipboard {
    /// Runs `f` on the system clipboard, opening it the first time. None
    /// when there is no window system.
    fn with_system<T>(
        &self,
        f: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>,
    ) -> Option<Result<T, arboard::Error>> {
        let mut held = self.system.lock().ok()?;
        if held.is_none() {
            *held = arboard::Clipboard::new().ok();
        }
        held.as_mut().map(f)
    }
}

impl SystemClipboard for ShellClipboard {
    fn text(&self) -> String {
        // A paste key brings the text the window read for it: on Wayland the
        // window's own seat, which every compositor serves.
        if let Some(text) = self.bridge.paste() {
            return text;
        }
        match self.with_system(|c| c.get_text()) {
            Some(Ok(text)) => crate::os_clipboard::from_os(&text),
            Some(Err(arboard::Error::ContentNotAvailable)) => String::new(),
            _ => self.memory.text(),
        }
    }

    fn set_text(&mut self, text: &str) {
        self.memory.set_text(text);
        self.bridge.copied(text);
        let os = crate::os_clipboard::to_os(text);
        let _ = self.with_system(|c| c.set_text(os));
    }
}

/// Gives every text field the system clipboard, as Qt's fields use
/// `QGuiApplication::clipboard()`: Copy and Cut write it, and the context
/// menu's Paste is enabled while it holds text and pastes from it. One
/// handle for the life of the window (see `ShellClipboard`).
pub fn install_text_field_clipboard(ctx: &eframe::egui::Context) {
    static CLIPBOARD: std::sync::OnceLock<std::sync::Mutex<ShellClipboard>> =
        std::sync::OnceLock::new();
    let clipboard = || CLIPBOARD.get_or_init(Default::default);
    caspar_common::text_field::set_clipboard_reader(
        ctx,
        std::sync::Arc::new(move || clipboard().lock().ok().map(|c| c.text())),
    );
    caspar_common::text_field::set_clipboard_writer(
        ctx,
        std::sync::Arc::new(move |text: &str| {
            if let Ok(mut c) = clipboard().lock() {
                c.set_text(text);
            }
        }),
    );
}

/// What of a rundown's rows the on-air engine can change, hashed
/// ([`CoreRundownVm::play_on`]).
fn row_flags(rundown: &Rundown<Cmd>) -> u64 {
    // Runs for every tab each frame a movie row hears OSC: a plain fold,
    // not SipHash.
    let tree = rundown.tree();
    let mut hash: u64 = tree.len() as u64;
    let mut stack: Vec<ItemId> = tree.top_level().to_vec();
    while let Some(id) = stack.pop() {
        let node = tree.node(id);
        let flags = u64::from(node.active)
            | u64::from(node.used) << 1
            | u64::from(node.expanded) << 2
            // The autoplay / autostep tint moves with the engine too.
            | u64::from(rundown.auto_play_highlight() == Some(id)) << 3
            | u64::from(rundown.autostep_highlight() == Some(id)) << 4;
        hash = (hash.rotate_left(7) ^ (id.raw() << 5 | flags)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        stack.extend_from_slice(node.children());
    }
    hash
}

/// The built row `id`, in a group or not.
fn built_row(
    rows: &mut [RundownItem],
    id: caspar_panel_rundown::model::ItemId,
) -> Option<&mut RundownItem> {
    for row in rows {
        if row.id == id {
            return Some(row);
        }
        if let Some(group) = row.group.as_mut() {
            if let Some(found) = built_row(&mut group.children, id) {
                return Some(found);
            }
        }
    }
    None
}

/// The rundown panel's view model over the window's rundown tabs.
pub struct CoreRundownVm {
    workspace: Workspace<Cmd>,
    /// The keyboard modifiers held this frame, which every rundown's
    /// selection reads as Qt's reads `keyboardModifiers()`
    /// ([`caspar_rundown::selection`]).
    held: caspar_rundown::Held,
    /// The window's clone groups (`CloneGroupRegistry`): linked clones
    /// follow their source, also from one tab to another.
    clones: caspar_rundown::CloneSync,
    /// Whether anything was settled since the clone groups were last
    /// synced: a frame in which nothing happened does not look at them.
    clones_due: bool,
    /// What the view was last built from, to catch a rundown changed
    /// without a [`CoreRundownVm::settle`], and when it was built.
    built_from: Vec<Fingerprint>,
    built_at: Option<std::time::Instant>,
    /// Counts the times the view was built.
    revision: u64,
    /// The last `scrollToItem` each tab's rundown asked for
    /// (`Effect::ScrollTo`), handed to its tree with the view.
    scroll_requests: HashMap<TabId, caspar_panel_rundown::model::ScrollRequest>,
    /// Numbers the scroll requests.
    scroll_serial: u64,
    /// Whether the view shows a gateway entrance, whose exit can change
    /// with the time of day alone.
    timed_rows: bool,
    /// Rows the on-air engine dropped after an error, by tab, with the
    /// badge's hover text, until they are played again.
    stopped: HashMap<TabId, HashMap<ItemId, String>>,
    settings: DisplaySettings,
    view: RundownView,
    /// Status bar messages for the shell to show, oldest first.
    messages: Vec<crate::shell::StatusMessage>,
    /// Movie rows whose clip is frozen on air, by tab
    /// (`RundownMovieWidget::frozen`).
    frozen: HashMap<TabId, std::collections::HashSet<ItemId>>,
    /// Playing clips' time displays (`RundownMovieWidget::widgetOscTime`),
    /// by tab and row, fed from the on-air engine's movie progress.
    osc_times: HashMap<TabId, HashMap<ItemId, OscTime>>,
    /// The in and out texts a movie row's display held when it went back to
    /// its start time: `reset` leaves those labels alone.
    last_in_out: HashMap<TabId, HashMap<ItemId, (String, String)>>,
    /// Playing audio rows' clip times (`RundownAudioWidget::clipTime`) and
    /// when each was last heard, by tab and row.
    audio_times: HashMap<TabId, HashMap<ItemId, (AudioTime, i64)>>,
    /// The exit each gateway entrance highlights and when that was worked
    /// out: a time condition is checked again only every
    /// `GatewayRecheckSeconds` (`conditionTimer`).
    gateway_shown: std::cell::RefCell<HashMap<TabItem, GatewayShown>>,
    /// The missing-media scan's warning per row (`MissingMediaScanner::mark`),
    /// by tab and row id, until the next scan of that tab.
    missing: HashMap<TabId, HashMap<u64, String>>,
    /// Tabs whose missing-media scan waits for the next frame
    /// (`checkMissingMedia`'s `QTimer::singleShot(0)`).
    missing_checks: Vec<TabId>,
    /// Each tab's selection anchor (`currentSelectionStartIndex`): where a
    /// Shift selection runs from, while the current row moves with the
    /// keys or the clicks.
    anchors: HashMap<TabId, ItemId>,
    /// Commands the rundown hands to the shell, oldest first.
    shell_commands: Vec<crate::menu::Command>,
    /// Open Recent entries of the rundown's own menu, by path, for the
    /// window's file host to open.
    recent_opens: Vec<String>,
    /// Tabs to read from their files again (Rundown Versions' Put Back for
    /// a tab not in front), oldest first.
    tab_reloads: Vec<TabId>,
    /// The rundown's Open Recent submenu opened: the window reads the list
    /// from the database again.
    recent_shown: bool,
    fired: Vec<Event>,
    effects: Vec<(TabId, Effect)>,
    files: Vec<FileRequest>,
    urls: Vec<(TabId, String)>,
    opened_from_url: Vec<(TabId, String)>,
    url_dialog: bool,
    preset_dialog: Option<TabId>,
    closed: Vec<TabId>,
    focus: Option<TabId>,
    playout: Vec<PlayoutRequest>,
    /// The Library's channel and layer for dropped rows
    /// (`LibraryWidget::dropChannel`, `dropVideolayer`).
    library_drop: (i32, i32),
    /// What new rows read from the settings (`UseFreezeOnLoad`).
    factory: FactorySettings,
    /// `UndoHistoryLimit` for rundowns made from now on, and the tabs
    /// that have been given a limit.
    undo_limit: Option<usize>,
    undo_limited: std::collections::BTreeSet<TabId>,
    /// Shared with the system clipboard ([`ShellClipboard`]), when there is one.
    clipboard_bridge: Option<std::sync::Arc<crate::os_clipboard::ClipboardBridge>>,
    /// Rows clicked or selected from the panel, counted: a click on the row
    /// that is already current still counts (`itemClicked`).
    selects: u64,
    /// Each tab's `QItemSelectionModel` and press state for the mouse.
    mouse: HashMap<TabId, caspar_rundown::mouse::MouseSelection>,
    /// Frames per second of each server's channels, by server name, channel
    /// 1 first (`RundownWidgetHelper::getChannelFps`).
    channel_fps: HashMap<String, Vec<f64>>,
    /// Each server's preview channel (`DeviceModel::getPreviewChannel`), 0
    /// for none, for the channel badge while the preview redirect is on.
    preview_channels: HashMap<String, i32>,
    /// The servers the rows name that are connected now, and whether the
    /// GPI box is (`labelDisconnected`, `labelGpiConnected`).
    connections: Connections,
    /// Stored data dropped on a selected template row
    /// (`RundownTemplateWidget::dropEvent`), for the Inspector.
    template_data: Vec<String>,
    /// The time triggers' badges (`TimeTriggers::tick`), by tab and row.
    fire_at: HashMap<TabId, HashMap<ItemId, caspar_panel_rundown::model::FireAt>>,
    /// Tabs whose rows changed since the view was built. Only these are
    /// built again: a large show's other tabs keep their rows, so a frame
    /// does not rebuild 20,000 rows (docs/performance-stress.md).
    stale: std::collections::HashSet<TabId>,
    /// Every tab's rows changed (or may have).
    stale_all: bool,
    /// Tabs with gateway rows, whose exit buttons follow the clock, and
    /// when their rows were last built for that.
    gateway_tabs: std::collections::HashSet<TabId>,
    gateways_built: Option<std::time::Instant>,
    /// Counts the times any tab's rows were built again or a tab closed.
    rows_generation: u64,
    /// The same, per tab.
    tab_generations: HashMap<TabId, u64>,
    /// [`row_flags`] of each tab's rundown when its rows were built.
    flags: HashMap<TabId, u64>,
}

/// What the rows' connection icons show.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Connections {
    /// Connected servers, by name.
    pub servers: std::collections::BTreeSet<String>,
    /// The GPI box is connected.
    pub gpi: bool,
}

/// What a row reads besides its rundown.
struct RowEnv<'a> {
    stopped: Option<&'a HashMap<ItemId, String>>,
    frozen: Option<&'a std::collections::HashSet<ItemId>>,
    missing: Option<&'a HashMap<u64, String>>,
    channel_fps: &'a HashMap<String, Vec<f64>>,
    preview_channels: &'a HashMap<String, i32>,
    connections: &'a Connections,
    tab: TabId,
    osc: Option<&'a HashMap<ItemId, OscTime>>,
    last_in_out: Option<&'a HashMap<ItemId, (String, String)>>,
    audio: Option<&'a HashMap<ItemId, (AudioTime, i64)>>,
    gateways: &'a std::cell::RefCell<HashMap<TabItem, GatewayShown>>,
    fire_at: Option<&'a HashMap<ItemId, caspar_panel_rundown::model::FireAt>>,
    now: std::time::Instant,
    recheck: std::time::Duration,
}

impl RowEnv<'_> {
    /// `getChannelFps(deviceName, channel)`: 0 where it is not known.
    fn fps(&self, device: &str, channel: i32) -> f64 {
        if device.is_empty() || channel <= 0 {
            return 0.0;
        }
        self.channel_fps
            .get(device)
            .and_then(|rates| rates.get(channel as usize - 1))
            .copied()
            .unwrap_or(0.0)
    }
}

impl Default for CoreRundownVm {
    fn default() -> Self {
        let clipboard = ShellClipboard::default();
        let bridge = clipboard.bridge.clone();
        let mut vm = Self::with_clipboard(Box::new(clipboard));
        vm.clipboard_bridge = Some(bridge);
        vm
    }
}

impl CoreRundownVm {
    /// A window's rundowns over a clipboard of the caller's (tests use a
    /// [`MemoryClipboard`] so they leave the machine's alone).
    pub fn with_clipboard(clipboard: Box<dyn SystemClipboard>) -> Self {
        let workspace = Workspace::new(Box::new(CommandCodec), clipboard, TriggerBanks::default());
        let mut vm = CoreRundownVm {
            workspace,
            held: caspar_rundown::Held::NONE,
            clones: Default::default(),
            clones_due: true,
            built_from: Vec::new(),
            built_at: None,
            scroll_requests: HashMap::new(),
            scroll_serial: 0,
            revision: 0,
            timed_rows: false,
            stopped: HashMap::new(),
            settings: DisplaySettings::default(),
            view: RundownView {
                panes: Vec::new(),
                split: None,
                focused_pane: 0,
                settings: DisplaySettings::default(),
                recent: Vec::new(),
                menu: DropdownEnabled::default(),
            },
            messages: Vec::new(),
            frozen: HashMap::new(),
            osc_times: HashMap::new(),
            last_in_out: HashMap::new(),
            audio_times: HashMap::new(),
            gateway_shown: Default::default(),
            missing: HashMap::new(),
            missing_checks: Vec::new(),
            anchors: HashMap::new(),
            shell_commands: Vec::new(),
            recent_opens: Vec::new(),
            tab_reloads: Vec::new(),
            recent_shown: false,
            fired: Vec::new(),
            effects: Vec::new(),
            files: Vec::new(),
            urls: Vec::new(),
            opened_from_url: Vec::new(),
            url_dialog: false,
            preset_dialog: None,
            closed: Vec::new(),
            focus: None,
            playout: Vec::new(),
            selects: 0,
            mouse: HashMap::new(),
            channel_fps: HashMap::new(),
            preview_channels: HashMap::new(),
            connections: Connections::default(),
            library_drop: (1, 10),
            factory: FactorySettings::default(),
            template_data: Vec::new(),
            undo_limit: None,
            undo_limited: Default::default(),
            clipboard_bridge: None,
            fire_at: HashMap::new(),
            stale: Default::default(),
            stale_all: true,
            gateway_tabs: Default::default(),
            gateways_built: None,
            rows_generation: 0,
            tab_generations: HashMap::new(),
            flags: HashMap::new(),
        };
        vm.settle();
        vm
    }

    /// What the window and the system clipboard pass each other; None for
    /// rundowns on a memory clipboard.
    pub fn clipboard_bridge(&self) -> Option<&crate::os_clipboard::ClipboardBridge> {
        self.clipboard_bridge.as_deref()
    }

    /// The keyboard modifiers held now (`QGuiApplication::keyboardModifiers()`):
    /// the window sets them from the keyboard before it handles the frame's
    /// keys and clicks. A row an operation makes current is selected as Qt
    /// selects it with those keys held: alone with nothing held, toggled in
    /// with Ctrl (every rundown shortcut is a Ctrl key), and so on.
    pub fn set_held(&mut self, held: caspar_rundown::Held) {
        self.held = held;
        for tab in self.workspace.tabs_mut() {
            tab.rundown.set_held(held);
        }
    }

    /// What [`Self::set_held`] last set.
    pub fn held(&self) -> caspar_rundown::Held {
        self.held
    }

    /// Rundowns that never touch the machine's clipboard.
    pub fn in_memory() -> Self {
        Self::with_clipboard(Box::new(MemoryClipboard::new()))
    }

    /// A rundown with a few rows of each kind, for the example and screenshots.
    pub fn demo() -> Self {
        let mut vm = CoreRundownVm::default();
        vm.fill_demo();
        vm
    }

    /// [`CoreRundownVm::demo`] without the machine's clipboard.
    pub fn demo_in_memory() -> Self {
        let mut vm = CoreRundownVm::in_memory();
        vm.fill_demo();
        vm
    }

    fn fill_demo(&mut self) {
        let rows: [(&str, &str, i32, i32); 5] = [
            ("MOVIE", "Opening titles", 1, 10),
            ("TEMPLATE", "Lower third", 1, 20),
            ("STILL", "Logo", 1, 30),
            ("SEPARATOR", "— Break —", 1, 10),
            ("AUDIO", "Jingle", 2, 10),
        ];
        self.edit(|r| {
            for (kind, label, channel, videolayer) in rows {
                let mut item = new_item(kind, label, label, "Studio A").expect("a known type");
                item.command.base_mut().set_channel(channel);
                item.command.base_mut().set_videolayer(videolayer);
                if label == "Opening titles" {
                    item.color = "rgba(70, 150, 210, 112)".to_string();
                }
                r.insert_item(item, Place::AfterCurrent);
            }
            // The template and the still as a group.
            let all = r.tree().top_level().to_vec();
            r.select(Some(all[1]), &all[1..3]);
            r.group_items(group_command());
            r.select(Some(all[0]), &all[..1]);
        });
    }

    // ----- the workspace -----

    /// The tabs, panes and clipboard.
    pub fn workspace(&self) -> &Workspace<Cmd> {
        &self.workspace
    }

    /// The workspace itself. Call [`CoreRundownVm::settle`] afterwards so
    /// the view and the queues follow.
    pub fn workspace_mut(&mut self) -> &mut Workspace<Cmd> {
        self.stale_all = true;
        &mut self.workspace
    }

    /// Ctrl+] (`forward`) and Ctrl+[: the next or previous tab of the
    /// focused pane, wrapping (`RundownWidget`'s tab cycling actions).
    pub fn cycle_tab(&mut self, forward: bool) {
        if forward {
            self.workspace.next_tab();
        } else {
            self.workspace.previous_tab();
        }
        // Qt hides the old page's tree, and the focus goes to the new
        // page's (item 387: the C++ client's rundown keeps the keys).
        self.focus_active_tree();
        self.settle();
    }

    /// The first check of `RundownWidget::closeRundown`: with more than one
    /// tab open, in split view, closing the focused pane's only tab closes
    /// the split instead (the tab goes back to the primary pane). Returns
    /// true when it did; otherwise the file host closes the tab.
    pub fn close_split_instead(&mut self) -> bool {
        let w = &self.workspace;
        let pane_count = w.pane_tabs(w.focused_pane()).len();
        if w.total_tab_count() > 1 && w.is_split() && pane_count <= 1 {
            self.workspace.close_split_view();
            self.settle();
            return true;
        }
        false
    }

    /// The current tab of the focused pane.
    pub fn active_tab(&self) -> Option<TabId> {
        self.workspace.active_tab()
    }

    /// Changes whenever any tab's rows may have changed (or a tab opened or
    /// closed); the same number means every rundown is as it was. For work
    /// that walks every row, such as the remote-trigger subscriptions.
    pub fn rows_generation(&self) -> u64 {
        self.rows_generation
    }

    /// [`CoreRundownVm::rows_generation`] for one tab: changes whenever that
    /// tab's rows may have changed. Opening or closing a group changes none.
    pub fn tab_rows_generation(&self, tab: TabId) -> u64 {
        self.tab_generations.get(&tab).copied().unwrap_or(0)
    }

    /// Whether the rows of `tab` were built after its last edit: until they
    /// are, [`CoreRundownVm::tab_rows_generation`] does not say yet that
    /// the tab changed.
    pub fn tab_rows_settled(&self, tab: TabId) -> bool {
        !self.stale_all && !self.stale.contains(&tab)
    }

    /// The tab Edit > Undo and Redo act on: the undo group's active stack
    /// (`QUndoGroup::activeStack`). Usually the focused pane's current tab,
    /// but the original moves it only where `RundownWidget` calls
    /// `setActiveStack`: a new rundown takes it even in the other pane, and a
    /// closed tab leaves none until another tab becomes current.
    pub fn undo_tab(&self) -> Option<TabId> {
        self.workspace
            .undo_tab()
            .filter(|&tab| self.workspace.tab(tab).is_some())
    }

    /// Every open tab, the primary pane's first.
    pub fn tab_ids(&self) -> Vec<TabId> {
        self.workspace.tab_order()
    }

    /// One tab's rundown.
    pub fn rundown_of(&self, tab: TabId) -> Option<&Rundown<Cmd>> {
        self.workspace.tab(tab).map(|t| &t.rundown)
    }

    /// One tab's rundown. Call [`CoreRundownVm::settle`] (or the cheaper
    /// [`CoreRundownVm::refresh`]) after changing it.
    pub fn rundown_of_mut(&mut self, tab: TabId) -> Option<&mut Rundown<Cmd>> {
        self.stale.insert(tab);
        self.workspace.tab_mut(tab).map(|t| &mut t.rundown)
    }

    /// One tab's rundown for the on-air engine, which runs every frame
    /// while a movie row hears OSC and mostly changes nothing the rows show.
    /// When `maybe_changed` says the run did something (it played, marked a
    /// row used, ...), the tab's rows are built again if a row's active,
    /// used or expanded flag (or the row count) is not as it was when they
    /// were built. Effects it leaves on the rundown are seen by
    /// [`CoreRundownVm::pump`].
    pub fn play_on<R>(
        &mut self,
        tab: TabId,
        f: impl FnOnce(&mut Rundown<Cmd>) -> R,
        maybe_changed: impl FnOnce(&R) -> bool,
    ) -> Option<R> {
        let entry = self.workspace.tab_mut(tab)?;
        let result = f(&mut entry.rundown);
        let known = self.stale_all || self.stale.contains(&tab);
        if !known
            && maybe_changed(&result)
            && self.flags.get(&tab) != Some(&row_flags(&entry.rundown))
        {
            self.stale.insert(tab);
        }
        Some(result)
    }

    /// Every open rundown at once, in tab order (remote triggers, clone
    /// groups). Call [`CoreRundownVm::settle`] after changing them.
    pub fn with_rundowns<R>(&mut self, f: impl FnOnce(&mut [&mut Rundown<Cmd>]) -> R) -> R {
        self.stale_all = true;
        self.each_rundown(f)
    }

    /// [`CoreRundownVm::with_rundowns`] without marking every tab's rows
    /// changed: for a caller that tells what it changed itself.
    fn each_rundown<R>(&mut self, f: impl FnOnce(&mut [&mut Rundown<Cmd>]) -> R) -> R {
        let order = self.workspace.tab_order();
        let mut tabs: Vec<(usize, &mut Rundown<Cmd>)> = self
            .workspace
            .tabs_mut()
            .filter_map(|t| {
                let at = order.iter().position(|&id| id == t.id())?;
                Some((at, &mut t.rundown))
            })
            .collect();
        tabs.sort_by_key(|(at, _)| *at);
        let mut rundowns: Vec<&mut Rundown<Cmd>> = tabs.into_iter().map(|(_, r)| r).collect();
        f(&mut rundowns)
    }

    /// Every open tab with its file and rundown, in the order the tabs were
    /// made (`findChildren<RundownTreeWidget*>()`, which Find and Replace's
    /// "All open rundowns" walks), without marking any tab's rows changed:
    /// a caller that changes a rundown says so with
    /// [`CoreRundownVm::tabs_changed`].
    pub fn with_tabs<R>(
        &mut self,
        f: impl FnOnce(&mut [(TabId, String, &mut Rundown<Cmd>)]) -> R,
    ) -> R {
        let mut tabs: Vec<(TabId, String, &mut Rundown<Cmd>)> = self
            .workspace
            .tabs_mut()
            .map(|t| (t.id(), t.active_rundown().to_string(), &mut t.rundown))
            .collect();
        tabs.sort_by_key(|(id, _, _)| id.0);
        f(&mut tabs)
    }

    /// Tabs whose rundowns were changed through
    /// [`CoreRundownVm::with_tabs`]: their rows are built again, as after
    /// [`CoreRundownVm::edit`].
    pub fn tabs_changed(&mut self, tabs: &[TabId]) {
        if tabs.is_empty() {
            return;
        }
        self.stale.extend(tabs.iter().copied());
        self.clones_due = true;
        self.refresh();
    }

    /// Brings `tab` to the front of its pane and makes `item` its current
    /// row, scrolled to (Find and Replace's Show on a row of another tab).
    pub fn reveal(&mut self, tab: TabId, item: ItemId) {
        use caspar_rundown_tabs::PaneId;
        let pane = [PaneId::Primary, PaneId::Secondary]
            .into_iter()
            .find(|&p| self.workspace.pane_tabs(p).contains(&tab));
        if let Some(pane) = pane {
            self.workspace.reveal(pane, tab, item);
            self.stale.insert(tab);
            self.refresh();
        }
    }

    /// Where the active rundown stands in [`CoreRundownVm::with_rundowns`].
    pub fn active_index(&self) -> Option<usize> {
        let active = self.active_tab()?;
        self.workspace.tab_order().iter().position(|&t| t == active)
    }

    /// The active rundown. The workspace always has a tab.
    pub fn rundown(&self) -> &Rundown<Cmd> {
        let tab = self
            .active_tab()
            .or_else(|| self.workspace.tab_order().first().copied())
            .expect("a rundown tab");
        &self.workspace.tab(tab).expect("the tab").rundown
    }

    /// Changes the active rundown directly; the view follows.
    pub fn edit<R>(&mut self, f: impl FnOnce(&mut Rundown<Cmd>) -> R) -> R {
        let tab = self
            .active_tab()
            .or_else(|| self.workspace.tab_order().first().copied())
            .expect("a rundown tab");
        let r = f(&mut self.workspace.tab_mut(tab).expect("the tab").rundown);
        self.stale.insert(tab);
        self.clones_due = true;
        self.refresh();
        r
    }

    /// Changes one tab's rundown, in front or not; the view follows.
    /// Panics if the tab is not open.
    pub fn edit_tab<R>(&mut self, tab: TabId, f: impl FnOnce(&mut Rundown<Cmd>) -> R) -> R {
        let r = f(&mut self.workspace.tab_mut(tab).expect("an open tab").rundown);
        // Only this tab's rows: an F2 must not build every tab again.
        self.stale.insert(tab);
        self.clones_due = true;
        self.refresh();
        r
    }

    /// [`CoreRundownVm::edit_tab`] for every open tab, building the view
    /// once.
    pub fn edit_each_tab(&mut self, mut f: impl FnMut(&mut Rundown<Cmd>)) {
        for tab in self.workspace.tab_order() {
            if let Some(entry) = self.workspace.tab_mut(tab) {
                f(&mut entry.rundown);
            }
        }
        self.stale_all = true;
        self.clones_due = true;
        self.refresh();
    }

    /// `RundownTreeWidget::assignBank` (Settings > Hotkeys "Trigger Bank
    /// n", `fireAssignBankEvent`): only the active tab answers. Its current
    /// row takes bank `bank`, or gives it up when it holds it already; a row
    /// in another tab that held the bank loses its bank number. No undo
    /// step, as in the original.
    pub fn assign_bank(&mut self, bank: i32) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        let elsewhere = self.rundown_of_mut(tab).and_then(|r| r.assign_bank(bank));
        if let Some((owner, item)) = elsewhere {
            for entry in self.workspace.tabs_mut() {
                if entry.rundown.id() == owner {
                    entry.rundown.clear_bank_number(item);
                }
            }
        }
        self.settle();
    }

    // ----- what the shell reads -----

    /// What a held release hotkey would fire, for its banner
    /// (`updateReleaseHint`): every selected row, each by its label, or by its
    /// name when the label is empty.
    pub fn release_items(&self) -> Vec<String> {
        let rundown = self.rundown();
        let tree = rundown.tree();
        // `selectedItems()` in pick order: updateReleaseHint names the first
        // row picked.
        rundown
            .selected_in_pick_order()
            .iter()
            .map(|&id| {
                let item = tree.item(id);
                if item.label.is_empty() {
                    item.name.clone()
                } else {
                    item.label.clone()
                }
            })
            .collect()
    }

    /// The current row's command, for panels that read more than the row.
    pub fn current_command(&self) -> Option<&Cmd> {
        let rundown = self.rundown();
        let id = rundown.current()?;
        Some(&rundown.tree().item(id).command)
    }

    /// The current item of the active rundown (the one the Preview and
    /// Inspector follow): its id, its type, name and server
    /// (`LibraryModel`), and its command's channel.
    pub fn current_item(&self) -> Option<(u64, (String, String, String), i32)> {
        let rundown = self.rundown();
        let id = rundown.current()?;
        let item = rundown.tree().item(id);
        Some((
            id.raw(),
            (
                item.type_name.clone(),
                item.name.clone(),
                item.device_name.clone(),
            ),
            RundownCommand::channel(&item.command),
        ))
    }

    /// The active rundown's file or URL (`activeRundown`).
    pub fn path(&self) -> String {
        match self.active_tab() {
            Some(tab) => self.path_of(tab),
            None => NEW_RUNDOWN.to_string(),
        }
    }

    /// One tab's file, or the new-rundown name when it has none.
    pub fn path_of(&self, tab: TabId) -> String {
        self.workspace.tab(tab).map_or_else(
            || NEW_RUNDOWN.to_string(),
            |t| t.active_rundown().to_string(),
        )
    }

    /// The active tab's title (file name, lock and remote marks included).
    pub fn title(&self) -> String {
        self.active_tab()
            .and_then(|t| self.workspace.tab(t))
            .map_or_else(|| NEW_RUNDOWN.to_string(), |t| t.text().to_string())
    }

    /// The row `at` names, while its tab is open and the row is in it.
    pub fn item(&self, at: TabItem) -> Option<&caspar_rundown::Item<Cmd>> {
        Some(&self.rundown_of(at.tab)?.tree().get(at.item)?.item)
    }

    /// Whether `at` names a row of an open tab.
    pub fn contains(&self, at: TabItem) -> bool {
        self.rundown_of(at.tab)
            .is_some_and(|r| r.tree().contains(at.item))
    }

    /// Marks a row the on-air engine dropped after an error (STOPPED badge).
    pub fn mark_stopped(&mut self, at: TabItem, text: String) {
        let TabItem { tab, item: id } = at;
        if self.contains(at) {
            self.stopped.entry(tab).or_default().insert(id, text);
            self.stale.insert(tab);
            self.rebuild();
        }
    }

    /// The time triggers' badges as `TimeTriggers::tick` left them, every
    /// tab's: a row with a "Fire at" time shows its time and countdown, a
    /// row whose time was taken away puts its badge away.
    pub fn set_fire_at_badges(
        &mut self,
        badges: HashMap<TabId, HashMap<ItemId, caspar_panel_rundown::model::FireAt>>,
    ) {
        if badges != self.fire_at {
            // Only the tabs whose badges changed are built again.
            let changed: Vec<TabId> = badges
                .keys()
                .chain(self.fire_at.keys())
                .filter(|tab| badges.get(tab) != self.fire_at.get(tab))
                .copied()
                .collect();
            self.stale.extend(changed);
            self.fire_at = badges;
            self.rebuild();
        }
    }

    /// `setFrozen(on)`: the row's FROZEN badge.
    pub fn set_frozen(&mut self, at: TabItem, on: bool) {
        let TabItem { tab, item: id } = at;
        let changed = if on {
            self.contains(at) && self.frozen.entry(tab).or_default().insert(id)
        } else {
            self.frozen.get_mut(&tab).is_some_and(|f| f.remove(&id))
        };
        if changed {
            self.stale.insert(tab);
            self.rebuild();
        }
    }

    /// A playing movie row's OSC set (`RundownMovieWidget::updateOscWidget`):
    /// the time, in and out points and progress the row shows. Settings >
    /// Count video progress down picks the time left over the time played;
    /// Settings > Disable in and out points hides the two points.
    pub fn movie_progress(
        &mut self,
        at: TabItem,
        update: &caspar_onair::MovieOscUpdate,
        now_ms: i64,
    ) {
        if !self.contains(at) {
            return;
        }
        let TabItem { tab, item: id } = at;
        let settings = &self.settings;
        let osc = self
            .osc_times
            .entry(tab)
            .or_default()
            .entry(id)
            .or_insert_with(|| {
                OscTime::new(
                    settings.use_drop_frame_notation,
                    settings.disable_in_and_out_points,
                )
            });
        let window = caspar_common::clip_window::from(
            update.time,
            update.total_time,
            update.clip,
            update.total_clip,
        );
        osc.set_frames_per_second(update.frames_per_second);
        osc.set_in_out_time(window.r#in, window.out);
        osc.set_progress(update.time);
        let shown = if settings.reverse_osc_time {
            window.remaining
        } else {
            window.elapsed
        };
        osc.set_time(shown, now_ms);
        self.show_playback(tab, id);
    }

    /// An audio row's set of OSC values (`RundownAudioWidget::fireProgressEvent`).
    /// The row shows no time; while it plays, the live run sheet counts its
    /// clip down from `file/time` and the file's length (`clipTime`).
    pub fn audio_progress(
        &mut self,
        tab: TabId,
        id: ItemId,
        update: &caspar_onair::MovieOscUpdate,
        playing: bool,
        paused: bool,
        now_ms: i64,
    ) {
        if !self.rundown_of(tab).is_some_and(|r| r.tree().contains(id)) {
            return;
        }
        let times = self.audio_times.entry(tab).or_default();
        // `clipTime`: false unless the row plays and the length is known.
        let time = (playing && update.total_time > 0.0).then_some(AudioTime {
            elapsed: update.time,
            total: update.total_time,
            paused,
        });
        let before = times.get(&id).map(|(time, _)| *time);
        match time {
            Some(time) => {
                times.insert(id, (time, now_ms));
            }
            None => {
                times.remove(&id);
            }
        }
        if before != time {
            self.show_playback(tab, id);
        }
    }

    /// A File Recorder row's set of OSC values
    /// (`RundownFileRecorderWidget::updateOscWidget`): its time display,
    /// the time alone (`setRecordOnly(true)`). The time is frames / fps (the
    /// original handed the frame count to `setTime` as seconds; decided fix).
    pub fn recorder_progress(
        &mut self,
        tab: TabId,
        id: ItemId,
        update: &caspar_onair::RecorderOscUpdate,
        now_ms: i64,
    ) {
        let Some(osc) = self.recorder_time(tab, id) else {
            return;
        };
        osc.set_frames_per_second(update.frames_per_second);
        osc.set_time(update.seconds(), now_ms);
        self.show_playback(tab, id);
    }

    /// A File Recorder row started or stopped recording: its time turns
    /// red, or back (`widgetOscTime->setRecording`). A display not shown
    /// yet keeps the colour for when it is.
    pub fn set_recording(&mut self, tab: TabId, id: ItemId, on: bool) {
        let Some(osc) = self.recorder_time(tab, id) else {
            return;
        };
        if osc.recording != on {
            osc.set_recording(on);
            self.show_playback(tab, id);
        }
    }

    /// A recorder row's display, made record-only on first use.
    fn recorder_time(&mut self, tab: TabId, id: ItemId) -> Option<&mut OscTime> {
        if !self.rundown_of(tab).is_some_and(|r| r.tree().contains(id)) {
            return None;
        }
        let settings = &self.settings;
        Some(
            self.osc_times
                .entry(tab)
                .or_default()
                .entry(id)
                .or_insert_with(|| {
                    let mut osc = OscTime::new(
                        settings.use_drop_frame_notation,
                        settings.disable_in_and_out_points,
                    );
                    osc.set_record_only(true);
                    osc
                }),
        )
    }

    /// `OscTimeWidget::checkState`: a display whose updates stopped half a
    /// second ago goes away. Once a frame. A recorder's display has no
    /// such check: once shown it stays, as the original's does. An audio
    /// row's clip time goes the same half second after its last update.
    pub fn tick_osc_times(&mut self, now_ms: i64) {
        self.tick_audio_times(now_ms);
        if self.osc_times.is_empty() {
            return;
        }
        let rows = self.workspace.tab_order();
        let mut gone: Vec<(TabId, ItemId)> = Vec::new();
        let last_in_out = &mut self.last_in_out;
        for (tab, times) in self.osc_times.iter_mut() {
            let rundown = rows
                .contains(tab)
                .then(|| self.workspace.tab(*tab).map(|t| &t.rundown))
                .flatten();
            times.retain(|id, osc| {
                osc.tick(now_ms);
                let shown = osc.record_only || (osc.visible && osc.progress_visible);
                let keep = shown && rundown.is_some_and(|r| r.tree().contains(*id));
                if !keep {
                    gone.push((*tab, *id));
                    if !osc.record_only && osc.in_out_visible {
                        last_in_out
                            .entry(*tab)
                            .or_default()
                            .insert(*id, (osc.in_text.clone(), osc.out_text.clone()));
                    }
                }
                keep
            });
        }
        self.osc_times.retain(|_, times| !times.is_empty());
        // Only the time displays changed: the rows whose display went away
        // are put right in place, as for a new time.
        for (tab, id) in gone {
            if self.rundown_of(tab).is_some_and(|r| r.tree().contains(id)) {
                self.show_playback(tab, id);
            }
        }
    }

    /// Puts a row's time display as [`Self::osc_times`] has it (and an audio
    /// row's clip time, [`Self::audio_times`]) into the built rows, without building the tab's rows again: a clip's time
    /// moves 50 times a second, and building a 2,000-row tab costs ~12 ms.
    /// A row not built yet has its tab built.
    fn show_playback(&mut self, tab: TabId, id: ItemId) {
        let playback = self
            .osc_times
            .get(&tab)
            .and_then(|o| o.get(&id))
            .and_then(playback_of);
        let stopped_in_out = self.last_in_out.get(&tab).and_then(|l| l.get(&id)).cloned();
        let audio_time = self
            .audio_times
            .get(&tab)
            .and_then(|a| a.get(&id))
            .map(|(time, _)| *time);
        let target = caspar_panel_rundown::model::ItemId(id.raw());
        let mut found = false;
        if !self.stale_all && !self.stale.contains(&tab) {
            for view_tab in self.view.panes.iter_mut().flat_map(|p| p.tabs.iter_mut()) {
                if view_tab.id.0 != tab.0 {
                    continue;
                }
                if let Some(row) = built_row(&mut view_tab.items, target) {
                    if row.playback != playback {
                        row.playback = playback.clone();
                    }
                    row.audio_time = audio_time;
                    row.stopped_in_out = stopped_in_out.clone();
                    found = true;
                }
            }
        }
        if !found {
            self.stale.insert(tab);
            self.rebuild();
        }
    }

    /// Opens or closes a group and says so on its built row, without
    /// building the tab's rows again (~12 ms at 2,000 rows): folding changes
    /// nothing else a row shows, and nothing that hears of changed rows
    /// ([`CoreRundownVm::tab_rows_generation`]) looks at it. A tab whose
    /// rows are due to be built anyway has them built.
    fn fold(&mut self, tab: TabId, id: ItemId, expanded: bool) {
        let Some(entry) = self.workspace.tab_mut(tab) else {
            return;
        };
        if !entry.rundown.tree().is_group(id) {
            return;
        }
        entry.rundown.set_expanded(id, expanded);
        self.show_folded(tab, id);
    }

    /// The built row's half of [`CoreRundownVm::fold`], from the tree.
    fn show_folded(&mut self, tab: TabId, id: ItemId) {
        if self.stale_all || self.stale.contains(&tab) {
            return;
        }
        let Some(entry) = self.workspace.tab(tab) else {
            return;
        };
        let expanded = entry.rundown.tree().node(id).expanded;
        let target = caspar_panel_rundown::model::ItemId(id.raw());
        let group = self
            .view
            .panes
            .iter_mut()
            .flat_map(|pane| pane.tabs.iter_mut())
            .filter(|view_tab| view_tab.id.0 == tab.0)
            .find_map(|view_tab| built_row(&mut view_tab.items, target))
            .and_then(|row| row.group.as_mut());
        match group {
            Some(group) => {
                group.expanded = expanded;
                self.flags.insert(tab, row_flags(&entry.rundown));
            }
            None => {
                self.stale.insert(tab);
            }
        }
    }

    fn tick_audio_times(&mut self, now_ms: i64) {
        if self.audio_times.is_empty() {
            return;
        }
        let rows = self.workspace.tab_order();
        let mut gone: Vec<(TabId, ItemId)> = Vec::new();
        for (tab, times) in self.audio_times.iter_mut() {
            let rundown = rows
                .contains(tab)
                .then(|| self.workspace.tab(*tab).map(|t| &t.rundown))
                .flatten();
            times.retain(|id, (_, heard)| {
                let keep = now_ms - *heard < caspar_panel_status::osc_time::CHECK_MS
                    && rundown.is_some_and(|r| r.tree().contains(*id));
                if !keep {
                    gone.push((*tab, *id));
                }
                keep
            });
        }
        self.audio_times.retain(|_, times| !times.is_empty());
        for (tab, id) in gone {
            if self.rundown_of(tab).is_some_and(|r| r.tree().contains(id)) {
                self.show_playback(tab, id);
            }
        }
    }

    /// Whether a playing clip's time display is up (so the window keeps
    /// ticking it). A recorder's display, which never times out, does not
    /// count.
    pub fn has_osc_times(&self) -> bool {
        !self.audio_times.is_empty()
            || self
                .osc_times
                .values()
                .any(|times| times.values().any(|osc| !osc.record_only))
    }

    /// `checkMissingMedia()`: scan `tab` on the next frame. A tab already
    /// waiting is not queued twice.
    pub fn check_missing_media_later(&mut self, tab: TabId) {
        if !self.missing_checks.contains(&tab) {
            self.missing_checks.push(tab);
        }
    }

    /// The tabs waiting for a missing-media scan, oldest first.
    pub fn take_missing_media_checks(&mut self) -> Vec<TabId> {
        std::mem::take(&mut self.missing_checks)
    }

    /// The tab's rows as the panel sees them, groups holding their children:
    /// what the missing-media scan walks.
    pub fn tab_rows(&self, tab: TabId) -> Vec<RundownItem> {
        self.view_tab(tab, &mut HashMap::new())
            .map(|t| t.items)
            .unwrap_or_default()
    }

    /// The missing-media marks of `tab` after a scan, keyed by row id
    /// ([`RundownItem::id`]); rows not listed carry none.
    pub fn set_missing_media(&mut self, tab: TabId, marks: HashMap<u64, String>) {
        if self.workspace.tab(tab).is_none() {
            return;
        }
        let before = self.missing.get(&tab);
        if before.map_or(marks.is_empty(), |b| *b == marks) {
            return;
        }
        if marks.is_empty() {
            self.missing.remove(&tab);
        } else {
            self.missing.insert(tab, marks);
        }
        self.stale.insert(tab);
        self.rebuild();
    }

    /// Frozen rows whose row or tab is gone, dropped from the set: a row
    /// deleted while frozen must not stay frozen (`FrozenOutputs` forgets a
    /// destroyed widget).
    pub fn take_gone_frozen(&mut self) -> Vec<TabItem> {
        if self.frozen.values().all(|f| f.is_empty()) {
            return Vec::new();
        }
        let mut gone = Vec::new();
        for (tab, rows) in &self.frozen {
            let rundown = self.workspace.tab(*tab).map(|t| &t.rundown);
            for id in rows {
                if !rundown.is_some_and(|r| r.tree().contains(*id)) {
                    gone.push(TabItem::new(*tab, *id));
                }
            }
        }
        for at in &gone {
            if let Some(rows) = self.frozen.get_mut(&at.tab) {
                rows.remove(&at.item);
            }
        }
        self.frozen.retain(|_, rows| !rows.is_empty());
        gone
    }

    /// Clears the STOPPED badge of `id` and the rows under it: they are
    /// being played again.
    pub fn clear_stopped(&mut self, tab: TabId, id: ItemId) {
        let Some(stopped) = self.stopped.get_mut(&tab) else {
            return;
        };
        let Some(rundown) = self.workspace.tab(tab).map(|t| &t.rundown) else {
            return;
        };
        if stopped.is_empty() || !rundown.tree().contains(id) {
            return;
        }
        let before = stopped.len();
        for row in rundown.tree().subtree(id) {
            stopped.remove(&row);
        }
        if stopped.len() != before {
            self.stale.insert(tab);
            self.rebuild();
        }
    }

    /// A tab's hard-out time; empty when not set.
    pub fn hard_out_of(&self, tab: TabId) -> &str {
        self.workspace.tab(tab).map_or("", |t| t.hard_out.as_str())
    }

    /// Sets a tab's hard-out time.
    pub fn set_hard_out_of(&mut self, tab: TabId, hard_out: &str) {
        if let Some(entry) = self.workspace.tab_mut(tab) {
            entry.hard_out = hard_out.to_string();
        }
        self.rebuild();
    }

    /// Sets a row's colour.
    pub fn set_color(&mut self, tab: TabId, id: ItemId, color: &str) {
        if let Some(rundown) = self.rundown_of_mut(tab) {
            if let Some(node) = rundown.tree_mut().get_mut(id) {
                node.item.color = color.to_string();
            }
        }
        self.stale.insert(tab);
        self.rebuild();
    }

    /// Turns compact view on or off for the rundown in front.
    pub fn set_compact_view(&mut self, on: bool) {
        self.workspace.toggle_compact_view(on);
        self.settle();
    }

    /// The servers' channel rates: each server's `ChannelFormats` looked up
    /// in the Format table. Rows on a channel with no known rate count their
    /// frames at 0 fps, as the original's do.
    pub fn set_channel_fps(&mut self, table: HashMap<String, Vec<f64>>) {
        if table != self.channel_fps {
            self.channel_fps = table;
            self.stale_all = true;
            self.rebuild();
        }
    }

    /// Each server's preview channel by name, read with the frame rates.
    pub fn set_preview_channels(&mut self, table: HashMap<String, i32>) {
        if table != self.preview_channels {
            self.preview_channels = table;
            self.stale_all = true;
            self.rebuild();
        }
    }

    /// The server names the rows of every tab use, for
    /// [`CoreRundownVm::set_connections`].
    pub fn device_names(&self) -> std::collections::BTreeSet<String> {
        let mut names = std::collections::BTreeSet::new();
        for entry in self.workspace.tabs() {
            let tree = entry.rundown.tree();
            for row in tree.all() {
                let name = &tree.node(row).item.device_name;
                if !name.is_empty() {
                    names.insert(name.clone());
                }
            }
        }
        names
    }

    /// Which servers are connected and whether the GPI box is; the rows are
    /// drawn again when it changes.
    pub fn set_connections(&mut self, connections: Connections) {
        if connections != self.connections {
            self.connections = connections;
            self.stale_all = true;
            self.rebuild();
        }
    }

    /// Sets the display settings.
    pub fn set_settings(&mut self, settings: DisplaySettings) {
        self.settings = settings;
        self.rebuild();
    }

    /// `UndoHistoryLimit` (`undoLimitChanged`): every open rundown is
    /// offered the limit, and rundowns opened later start with it. As in
    /// Qt, a history that holds steps keeps the limit it has.
    pub fn set_undo_limit(&mut self, limit: usize) {
        self.undo_limit = Some(limit);
        for tab in self.workspace.tab_order() {
            if let Some(entry) = self.workspace.tab_mut(tab) {
                entry.rundown.set_undo_limit(limit);
            }
            self.undo_limited.insert(tab);
        }
    }

    /// A number that changes whenever the rundowns may have: the count of
    /// times the view was built. What follows the rows (remote trigger
    /// subscriptions) need look at them again only when it moved.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// What new rows read from the settings (`RundownWidgetHelper`'s config
    /// cache, read again when Settings change).
    pub fn set_factory_settings(&mut self, factory: FactorySettings) {
        self.factory = factory;
    }

    /// What new rows are built with (`RundownItemFactory`'s settings).
    pub fn factory_settings(&self) -> FactorySettings {
        self.factory
    }

    /// The Library panel's channel and layer selectors, which a dropped
    /// Library row takes.
    pub fn set_library_drop(&mut self, channel: i32, videolayer: i32) {
        self.library_drop = (channel, videolayer);
    }

    /// Sets the Open Recent list.
    pub fn set_recent(&mut self, recent: Vec<String>) {
        self.view.recent = recent;
    }

    /// The Open Recent list the rundown's own menu shows.
    pub fn recent(&self) -> &[String] {
        &self.view.recent
    }

    // ----- what the shell does for the workspace -----

    /// An event somebody else fired on the bus. `AddRudnownItemEvent` (a
    /// double click or "Add item" in the Library) is answered here, the rest
    /// by the workspace.
    pub fn handle_event(&mut self, event: &Event) {
        if let Event::AddRundownItem(e) = event {
            self.add_library_item(&e.model);
            return;
        }
        // The bus carries much the rundowns do not hear (the Library's
        // filter fires six events a keypress): building every row of every
        // tab again for those made a large show stall on each.
        if !Workspace::<Cmd>::handles(event) {
            return;
        }
        self.workspace.handle_event(event);
        self.settle();
    }

    /// `RundownTreeWidget::insertRundownItem` on each active tab: a new row
    /// for the Library item below the current row, on the Library's channel
    /// and layer, as one "Add Item" undo step. A gateway type adds its
    /// entrance and first exit. A type the factory does not know adds
    /// nothing.
    pub fn add_library_item(&mut self, model: &caspar_panel_library::LibraryModel) {
        for tab in self.workspace.active_tabs() {
            if !self.insert_library_row(tab, model) {
                return;
            }
        }
        // `if (this->active) treeWidgetRundown->setFocus()`: the tree has
        // the keyboard after an add, so F2 plays the new row (found by the
        // keyboard-only show, work item 358: the focus stayed in the
        // Library).
        self.focus_active_tree();
        self.settle();
    }

    /// One `insertRundownItem` on `tab`: the row below the current one on
    /// the Library's CH/L (a gateway type: its entrance and first exit).
    /// False when the factory does not know the type.
    fn insert_library_row(
        &mut self,
        tab: TabId,
        model: &caspar_panel_library::LibraryModel,
    ) -> bool {
        let (channel, videolayer) = self.library_drop;
        let Some(item) = library_row(model, self.factory, channel, videolayer) else {
            return false;
        };
        if let Some(r) = self.rundown_of_mut(tab) {
            if item.kind().is_gateway() {
                r.insert_gateway_pair(item, Place::AfterCurrent);
            } else {
                r.insert_item(item, Place::AfterCurrent);
            }
        }
        true
    }

    /// `checkMissingMedia` on every open rundown: asked for after a Library
    /// refresh when `RescanAfterLibraryRefresh` is on
    /// ([`crate::host::rescan`]). The missing-media host sweeps them on the
    /// next frame, as when a rundown opens.
    pub fn check_missing_media_everywhere(&mut self) {
        for tab in self.workspace.tab_order() {
            self.check_missing_media_later(tab);
        }
    }

    /// `AddTemplateDataEvent`s from stored data dropped on a template row,
    /// oldest first. The Inspector takes them.
    pub fn take_template_data(&mut self) -> Vec<String> {
        std::mem::take(&mut self.template_data)
    }

    /// `openRundown(path)`: a new tab the file is read into
    /// ([`FileRequest::Open`]).
    pub fn open_rundown(&mut self, path: &str) {
        self.workspace.open_rundown(path);
        self.settle();
    }

    /// Rundown XML into a tab, as File > Open reads it
    /// (`pasteXml(data, false, true)`), the first row made current.
    pub fn load_xml(&mut self, tab: TabId, xml: &str) -> Result<(), String> {
        let result = self.workspace.paste_xml(tab, xml, false, true);
        if let Some(entry) = self.workspace.tab_mut(tab) {
            entry.select_first();
        }
        // openRundown: timingBar->setHardOut(RundownTiming::hardOutIn(data)).
        if let Some(entry) = self.workspace.tab_mut(tab) {
            entry.hard_out = caspar_common::rundown_timing::hard_out_in(xml);
        }
        self.settle();
        result
    }

    /// The Open Rundown from repository dialog was accepted with this path.
    pub fn open_from_url_accepted(&mut self, path: &str) {
        self.workspace.open_from_url_accepted(path);
        self.settle();
    }

    /// The download for a repository tab arrived.
    pub fn finish_open_from_url(&mut self, tab: TabId, data: &str) {
        self.workspace.finish_open_from_url(tab, data);
        self.settle();
    }

    /// A tab may close now ([`FileRequest::Close`] was answered).
    pub fn finish_close(&mut self, tab: TabId) {
        self.workspace.finish_close(tab);
        self.settle();
    }

    /// The preset dialog was accepted with a name.
    pub fn finish_save_as_preset(
        &mut self,
        name: &str,
        store: &mut dyn caspar_rundown_tabs::PresetStore,
    ) {
        self.workspace.finish_save_as_preset(name, store);
        self.settle();
    }

    /// Once a frame, and after anything that executed rows: gateways that
    /// lead to another tab are followed, linked clones take what their
    /// source was given, and what the workspace asks of the window is sorted
    /// into the queues.
    ///
    /// A frame in which nothing happened costs next to nothing: the clone
    /// groups are looked at only after something was settled, and the view
    /// is built again only when something came out, a rundown differs from
    /// what the view was built from, or a gateway's time condition may have
    /// come up (once a second).
    pub fn pump(&mut self, host: &dyn Host) {
        // A tab with effects waiting may change as they are answered; a
        // gateway to another tab may change that tab too.
        for tab in self.workspace.tabs() {
            let effects = tab.rundown.pending_effects();
            if effects.is_empty() {
                continue;
            }
            self.stale.insert(tab.id());
            if effects.iter().any(|e| {
                matches!(
                    e,
                    Effect::CrossTabGateway { .. }
                        | Effect::CrossTabGatewayRelay { .. }
                        | Effect::CrossTabFocusGateway { .. }
                )
            }) {
                self.stale_all = true;
            }
        }
        self.workspace.pump(host);
        // A rundown changed without a settle (its fingerprint moved): the
        // tabs whose rows may have changed are built again; a new current
        // row or selection only changes what the view says around them.
        let fingerprint = self.fingerprint();
        let changed = fingerprint != self.built_from;
        if changed {
            for print in &fingerprint {
                let (tab, len, _, _, count, index) = *print;
                let same = self
                    .built_from
                    .iter()
                    .any(|&(t, l, _, _, c, i)| t == tab && l == len && c == count && i == index);
                if !same {
                    self.stale.insert(tab);
                }
            }
        }
        if self.clones_due || changed {
            self.sync_clones();
            self.refresh();
            return;
        }
        let timed = self.timed_rows
            && self
                .built_at
                .is_none_or(|at| at.elapsed() >= std::time::Duration::from_secs(1));
        if timed || self.workspace.has_out() || self.stale_all || !self.stale.is_empty() {
            self.refresh();
        }
    }

    /// One pass of the event loop for the linked clones of every open
    /// rundown (`CloneGroupRegistry::syncFromSource`, queued by a changed
    /// command): the siblings of a row that changed take its properties,
    /// whichever tab they are in. [`CoreRundownVm::pump`] does this in the
    /// frame after anything was settled.
    pub fn sync_clones(&mut self) {
        self.clones_due = false;
        let mut clones = std::mem::take(&mut self.clones);
        // Not `with_rundowns`: a pass that found no changed row changed
        // nothing, and must not have every row of every tab built again.
        let signals = self.each_rundown(|rundowns| clones.pump(rundowns));
        // A sync of rows read from XML (undo, paste, open) rewrites the
        // siblings with their signals blocked: no signal tells of it.
        if !signals.is_empty() || clones.synced() {
            self.stale_all = true;
        }
        for warning in clones.take_warnings() {
            log::warn!("{warning}");
        }
        self.clones = clones;
    }

    /// What tells a rundown changed without looking at its rows.
    fn fingerprint(&self) -> Vec<Fingerprint> {
        self.workspace
            .tab_order()
            .into_iter()
            .filter_map(|id| {
                let rundown = &self.workspace.tab(id)?.rundown;
                let undo = rundown.undo_stack();
                Some((
                    id,
                    rundown.tree().len(),
                    rundown.current(),
                    rundown.selected().len(),
                    undo.count(),
                    undo.index(),
                ))
            })
            .collect()
    }

    /// Takes what the rundowns and the workspace produced into the queues
    /// and rebuilds the view. Does not follow cross-tab gateways
    /// ([`CoreRundownVm::pump`]). Call it after changing a rundown; the
    /// next pump then also brings the linked clones up to date.
    pub fn settle(&mut self) {
        self.clones_due = true;
        self.stale_all = true;
        self.refresh();
    }

    /// [`CoreRundownVm::settle`] after changes made only through
    /// [`CoreRundownVm::rundown_of_mut`] (or the panel's actions): builds
    /// the rows of just the tabs that were touched.
    pub fn refresh(&mut self) {
        // A tab opened since holds the same keys as the rest.
        let held = self.held;
        let shown: Vec<TabId> = [
            caspar_rundown_tabs::PaneId::Primary,
            caspar_rundown_tabs::PaneId::Secondary,
        ]
        .into_iter()
        .filter_map(|pane| self.workspace.current_tab(pane))
        .collect();
        for tab in self.workspace.tabs_mut() {
            if tab.rundown.held() != held {
                tab.rundown.set_held(held);
            }
            let on_screen = shown.contains(&tab.id());
            if tab.rundown.shown() != on_screen {
                tab.rundown.set_shown(on_screen);
            }
        }
        // A new tab's history takes the limit as its `RundownTreeBaseWidget`
        // constructor reads it.
        if let Some(limit) = self.undo_limit {
            let fresh: Vec<TabId> = self
                .workspace
                .tab_order()
                .into_iter()
                .filter(|tab| !self.undo_limited.contains(tab))
                .collect();
            for tab in fresh {
                if let Some(entry) = self.workspace.tab_mut(tab) {
                    entry.rundown.set_undo_limit(limit);
                }
                self.undo_limited.insert(tab);
            }
        }
        if !self.mouse.is_empty() {
            // A closed tab's mouse state goes with it.
            let open = self.workspace.tab_order();
            self.mouse.retain(|tab, _| open.contains(tab));
        }
        self.workspace.collect_effects();
        for out in self.workspace.take_out() {
            match out {
                Out::Fire(event) => self.fired.push(event),
                Out::ItemSelected { .. } => {}
                Out::ChooseRundownFile => self.files.push(FileRequest::Choose),
                Out::OpenFile { tab, path, reload } => {
                    self.files.push(FileRequest::Open { tab, path, reload })
                }
                Out::ShowOpenFromUrlDialog => self.url_dialog = true,
                Out::OpenUrl { tab, url } => self.urls.push((tab, url)),
                Out::OpenedFromUrl { tab, data } => {
                    if let Some(entry) = self.workspace.tab_mut(tab) {
                        entry.hard_out = caspar_common::rundown_timing::hard_out_in(&data);
                    }
                    self.opened_from_url.push((tab, data));
                }
                Out::Save { tab, save_as } => self.files.push(FileRequest::Save { tab, save_as }),
                Out::CloseRequested { tab } => self.files.push(FileRequest::Close { tab }),
                Out::Closed { tab } => {
                    self.scroll_requests.remove(&tab);
                    self.closed.push(tab)
                }
                Out::ShowPresetDialog { tab } => self.preset_dialog = Some(tab),
                Out::FocusTree { tab } => self.focus = Some(tab),
                Out::Rundown { tab, effect } => {
                    // Scrolling to a row changes none: the panel follows
                    // the current row by itself.
                    if !matches!(effect, Effect::ScrollTo { .. }) {
                        self.stale.insert(tab);
                    }
                    self.effects.push((tab, effect))
                }
            }
        }
        self.rebuild();
    }

    /// Events the workspace fired, for the bus. It has acted on them
    /// already: do not hand them back.
    pub fn take_fired(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.fired)
    }

    /// What the tabs asked of the file layer since the last call.
    pub fn take_file_requests(&mut self) -> Vec<FileRequest> {
        std::mem::take(&mut self.files)
    }

    /// Repository rundowns to connect and download, by tab.
    pub fn take_url_requests(&mut self) -> Vec<(TabId, String)> {
        std::mem::take(&mut self.urls)
    }

    /// Repository rundowns that finished loading, with the text downloaded.
    pub fn take_opened_from_url(&mut self) -> Vec<(TabId, String)> {
        std::mem::take(&mut self.opened_from_url)
    }

    /// Whether the Open Rundown from repository dialog was asked for.
    pub fn take_url_dialog(&mut self) -> bool {
        std::mem::take(&mut self.url_dialog)
    }

    /// The tab Save as Preset... was asked on; the rows are on the clipboard.
    pub fn take_preset_dialog(&mut self) -> Option<TabId> {
        self.preset_dialog.take()
    }

    /// Tabs that closed: forget what was kept for them.
    pub fn take_closed(&mut self) -> Vec<TabId> {
        std::mem::take(&mut self.closed)
    }

    /// Gives the active tab's tree the keyboard focus, as `openRundown`
    /// does after reading a file (`treeWidgetRundown->setFocus()`).
    pub fn focus_active_tree(&mut self) {
        if let Some(tab) = self.active_tab() {
            self.focus = Some(tab);
        }
    }

    /// The tab whose rows should take the keyboard focus.
    pub fn take_focus(&mut self) -> Option<TabId> {
        self.focus.take()
    }

    /// Commands the rundown's own menus and keys gave to the shell since the
    /// last call.
    pub fn take_shell_commands(&mut self) -> Vec<crate::menu::Command> {
        std::mem::take(&mut self.shell_commands)
    }

    /// Hands a command to the shell, as the rundown's own menus do.
    pub fn push_shell_command(&mut self, command: crate::menu::Command) {
        self.shell_commands.push(command);
    }

    /// Asks the shell to read `tab` from its file again, whichever tab is in
    /// front (`RundownTreeWidget::reloadRundown` on that tab).
    pub fn push_tab_reload(&mut self, tab: TabId) {
        self.tab_reloads.push(tab);
    }

    /// The tabs [`push_tab_reload`](Self::push_tab_reload) asked for.
    pub fn take_tab_reloads(&mut self) -> Vec<TabId> {
        std::mem::take(&mut self.tab_reloads)
    }

    /// The paths chosen under Open Recent in the rundown's own menu, oldest
    /// first, for the file host to open as File > Open Recent does.
    pub fn take_recent_opens(&mut self) -> Vec<String> {
        std::mem::take(&mut self.recent_opens)
    }

    /// The rundown's Open Recent submenu opened since the last call
    /// (`refreshOpenRecent`): the window reads the list again.
    pub fn take_recent_shown(&mut self) -> bool {
        std::mem::take(&mut self.recent_shown)
    }

    /// How many times a row was selected from the panel, a click on the
    /// current row included: the Inspector sends the selection again on one
    /// (`RundownTreeWidget::itemClicked`).
    pub fn select_count(&self) -> u64 {
        self.selects
    }

    /// Forgets what the mouse left on every tab (the Shift anchor, the
    /// selection being built), as rows made anew have none.
    pub fn forget_mouse(&mut self) {
        self.mouse.clear();
    }

    /// The status bar messages since the last call.
    pub fn take_messages(&mut self) -> Vec<crate::shell::StatusMessage> {
        std::mem::take(&mut self.messages)
    }

    /// The rundowns' effects since the last call, each with its tab, in the
    /// order they happened.
    pub fn take_effects(&mut self) -> Vec<(TabId, Effect)> {
        std::mem::take(&mut self.effects)
    }

    /// `QTreeWidget::scrollToItem(item, hint)` on a tab's tree, as the
    /// rundown asked (`Effect::ScrollTo`); the tree acts on it once, at its
    /// next frame. Takes effect at the next settle.
    pub fn request_scroll(&mut self, tab: TabId, item: ItemId, hint: caspar_rundown::ScrollHint) {
        self.scroll_serial += 1;
        let current = self
            .rundown_of(tab)
            .and_then(|r| r.current())
            .map(|c| ViewId(c.raw()));
        self.scroll_requests.insert(
            tab,
            caspar_panel_rundown::model::ScrollRequest {
                serial: self.scroll_serial,
                item: ViewId(item.raw()),
                hint,
                current,
            },
        );
    }

    /// Effects for the panels that somebody else produced for a tab (the
    /// on-air host, after it took the playout ones).
    pub fn push_effects(&mut self, tab: TabId, effects: Vec<Effect>) {
        self.effects.extend(effects.into_iter().map(|e| (tab, e)));
    }

    /// A playout action for the on-air host.
    pub fn request_playout(&mut self, request: PlayoutRequest) {
        self.playout.push(request);
    }

    /// The playout actions asked for since the last call.
    pub fn take_playout(&mut self) -> Vec<PlayoutRequest> {
        std::mem::take(&mut self.playout)
    }

    // ----- the view -----

    fn tab_of(&self, tab: ViewTab) -> TabId {
        TabId(tab.0)
    }

    /// A press or release from the panel, with the row as the rundown has
    /// it (a row gone since is no row).
    fn click(
        &self,
        tab: TabId,
        item: Option<ViewId>,
        button: caspar_panel_rundown::model::MouseButton,
        ctrl: bool,
        shift: bool,
    ) -> caspar_rundown::mouse::Click {
        use caspar_panel_rundown::model::MouseButton as B;
        use caspar_rundown::mouse::Button;
        caspar_rundown::mouse::Click {
            item: item.and_then(|item| self.id_of(tab, item)),
            button: match button {
                B::Left => Button::Left,
                B::Right => Button::Right,
                B::Middle => Button::Middle,
            },
            ctrl,
            shift,
        }
    }

    fn id_of(&self, tab: TabId, view: ViewId) -> Option<ItemId> {
        self.rundown_of(tab)?
            .tree()
            .all()
            .into_iter()
            .find(|id| id.raw() == view.0)
    }

    #[allow(
        clippy::wildcard_enum_match_arm,
        reason = "command types, not events: only some types have this field"
    )]
    fn row(rundown: &Rundown<Cmd>, id: ItemId, env: &RowEnv<'_>) -> RundownItem {
        let tree = rundown.tree();
        let node = tree.node(id);
        let item = &node.item;
        let c = &item.command;
        let mut row = RundownItem::new(id.raw(), &item.type_name, &item.label);
        // Into the text already there: this runs for every row of a tab.
        item.name.clone_into(&mut row.name);
        row.device = item.device_name.clone();
        row.channel = RundownCommand::channel(c);
        row.videolayer = RundownCommand::videolayer(c);
        row.duration = RundownCommand::duration(c);
        // The second line's Delay and remote trigger id, and the Simple
        // Mode mark (`labelSimpleModeKey`), from the command as the widget
        // reads them.
        let base = c.base();
        row.delay = base.delay();
        row.allow_remote_triggering = base.allow_remote_triggering();
        row.remote_trigger_id = base.remote_trigger_id().to_string();
        row.show_in_simple_mode = base.show_in_simple_mode();
        match c {
            // `RundownGpiOutputWidget`'s port label.
            Cmd::GpiOutput(gpo) => row.gpi_output_port = Some(gpo.gpo_port()),
            // `RundownShellCommandWidget` shows the command line.
            Cmd::Shell(shell) => row.command_line = shell.command_line().to_string(),
            _ => {}
        }
        row.preview_channel = env
            .preview_channels
            .get(&item.device_name)
            .copied()
            .unwrap_or(0);
        row.fps = env.fps(&item.device_name, row.channel);
        // A movie's length (`model.getTimecode()`, from the Library when the
        // row was made or its target changed, or from the file) with its
        // Seek and Length, for the duration column and the timing bar. An
        // audio row's counts in the timing bar only.
        match c {
            Cmd::Movie(movie) => {
                row.clip = Some(caspar_panel_rundown::model::ClipTiming {
                    timecode: item.timecode.clone(),
                    seek_frames: movie.seek(),
                    length_frames: movie.length(),
                });
            }
            Cmd::Audio(_) => {
                row.clip = Some(caspar_panel_rundown::model::ClipTiming {
                    timecode: item.timecode.clone(),
                    ..Default::default()
                });
            }
            _ => {}
        }
        // A GPI Output row's "disconnected" icon is the GPI box's
        // (`RundownGpiOutputWidget`: `GpiManager`'s device).
        row.device_connected = if item.type_name == "GPIOUTPUT" {
            env.connections.gpi
        } else {
            env.connections.servers.contains(&item.device_name)
        };
        row.gpi_connected = env.connections.gpi;
        row.disabled = rundown.effective_disabled(id);
        row.used = node.used;
        row.stopped_after_error = env.stopped.and_then(|s| s.get(&id)).cloned();
        row.active = node.active;
        row.auto_play = RundownCommand::auto_play(c);
        // The blue autoplay tint and the purple autostep tint
        // (`setAutoPlayHighlight`, `setAutostepHighlight`).
        row.highlight = if rundown.auto_play_highlight() == Some(id) {
            caspar_panel_rundown::model::Highlight::AutoPlay
        } else if rundown.autostep_highlight() == Some(id) {
            caspar_panel_rundown::model::Highlight::Autostep
        } else {
            caspar_panel_rundown::model::Highlight::None
        };
        // `labelLoopOverlay` on movie and audio rows, the loop icon on
        // groups: each widget shows its own command's Loop.
        row.looping = match c {
            Cmd::Movie(m) => m.looping(),
            Cmd::Audio(a) => a.looping(),
            _ => RundownCommand::group_loop(c),
        };
        row.allow_gpi = RundownCommand::allow_gpi(c);
        row.trigger_bank = RundownCommand::trigger_bank(c);
        row.clone_group_id = RundownCommand::clone_group_id(c).to_string();
        row.note = c.base().note().to_string();
        row.reference_image = c.base().reference_image().to_string();
        row.frozen = env.frozen.is_some_and(|f| f.contains(&id));
        row.missing_media = env.missing.and_then(|m| m.get(&id.raw())).cloned();
        row.playback = env.osc.and_then(|o| o.get(&id)).and_then(playback_of);
        row.audio_time = env.audio.and_then(|a| a.get(&id)).map(|(time, _)| *time);
        row.stopped_in_out = env.last_in_out.and_then(|l| l.get(&id)).cloned();
        row.fire_at = env.fire_at.and_then(|f| f.get(&id)).cloned();
        if !item.color.is_empty() {
            item.color.clone_into(&mut row.color);
        }
        if let Some(g) = RundownCommand::gateway(c) {
            use chrono::Timelike;
            let now = chrono::Local::now().time();
            let now_ms = now.num_seconds_from_midnight() * 1000 + now.nanosecond() / 1_000_000;
            let (exits, selected_exit) =
                rundown.gateway_exit_buttons(id, now_ms).unwrap_or_default();
            // `rebuildExitButtons` runs again when the exits, the chosen
            // exit or the condition switch change; a time condition alone
            // is looked at again only when the re-check timer fires.
            let selected_exit = if g.is_exit {
                selected_exit
            } else {
                let signature = format!(
                    "{}\u{1e}{}\u{1e}{}",
                    exits.join("\u{1f}"),
                    g.selected_exit_label,
                    g.condition_enabled
                );
                shown_exit(
                    &mut env.gateways.borrow_mut(),
                    TabItem::new(env.tab, id),
                    signature,
                    selected_exit,
                    env.now,
                    env.recheck,
                )
            };
            // `setupGatewayBadge`'s colour per gateway type.
            let badge_color = match item.type_name.as_str() {
                "AUTOPLAYGATEWAY" => "rgba(0, 150, 136, 220)",
                "COMMANDGATEWAY" => "rgba(180, 100, 40, 220)",
                _ => "rgba(100, 80, 180, 220)",
            };
            row.gateway = Some(Gateway {
                is_exit: g.is_exit,
                badge_color: badge_color.to_string(),
                exit_label: g.exit_label.clone(),
                gateway_id: g.gateway_id.clone(),
                exits,
                selected_exit,
            });
        }
        if item.is_group() {
            // `labelNoteField`: the group's notes, as typed.
            let notes = match &item.command {
                Cmd::Group(g) => g.notes().to_string(),
                _ => String::new(),
            };
            row.group = Some(Group {
                expanded: node.expanded,
                notes,
                children: tree
                    .children(Some(id))
                    .iter()
                    .map(|&c| Self::row(rundown, c, env))
                    .collect(),
            });
        }
        row
    }

    fn view_tab(
        &self,
        id: TabId,
        built: &mut HashMap<u64, Vec<RundownItem>>,
    ) -> Option<RundownTab> {
        let entry = self.workspace.tab(id)?;
        let rundown = &entry.rundown;
        let mut tab = RundownTab::new(id.0, entry.active_rundown());
        tab.locked = rundown.is_locked();
        tab.repository = entry.is_repository_rundown();
        tab.repository_changes_pending = rundown.has_repository_changes();
        tab.compact_view = entry.compact_view();
        tab.allow_remote_triggering = rundown.allow_remote_triggering();
        tab.hard_out = self.hard_out_of(id).to_string();
        let now = std::time::Instant::now();
        let recheck =
            std::time::Duration::from_secs(u64::from(self.settings.gateway_recheck_seconds));
        tab.items = match built.remove(&id.0) {
            Some(items) => items,
            None => rundown
                .tree()
                .top_level()
                .iter()
                .map(|&row| {
                    let env = RowEnv {
                        stopped: self.stopped.get(&id),
                        frozen: self.frozen.get(&id),
                        missing: self.missing.get(&id),
                        channel_fps: &self.channel_fps,
                        preview_channels: &self.preview_channels,
                        connections: &self.connections,
                        tab: id,
                        osc: self.osc_times.get(&id),
                        last_in_out: self.last_in_out.get(&id),
                        audio: self.audio_times.get(&id),
                        gateways: &self.gateway_shown,
                        fire_at: self.fire_at.get(&id),
                        now,
                        recheck,
                    };
                    Self::row(rundown, row, &env)
                })
                .collect(),
        };
        tab.current = rundown.current().map(|row| ViewId(row.raw()));
        tab.scroll_request = self.scroll_requests.get(&id).copied();
        // In pick order (`selectedItems()`): a row drag copies the rows in
        // this order, and the context menu takes its first Auto-Loop row
        // from it, as the original does.
        tab.selected = rundown
            .selected_in_pick_order()
            .iter()
            .map(|row| ViewId(row.raw()))
            .collect();
        // The context menu's Auto-Loop submenu reads the selected rows'.
        tab.auto_loops = rundown
            .auto_loop_targets()
            .into_iter()
            .filter_map(|row| {
                let (enabled, delay) = rundown.tree().command(row).auto_loop()?;
                Some((ViewId(row.raw()), AutoLoop { enabled, delay }))
            })
            .collect();
        Some(tab)
    }

    fn view_pane(&self, pane: PaneId, built: &mut HashMap<u64, Vec<RundownItem>>) -> Pane {
        Pane {
            tabs: self
                .workspace
                .pane_tabs(pane)
                .iter()
                .filter_map(|&id| self.view_tab(id, built))
                .collect(),
            current: self.workspace.current_index(pane).unwrap_or(0),
        }
    }

    fn rebuild(&mut self) {
        // The rows of the tabs nothing touched are kept: building every
        // row of every tab each frame cost a 10-tab show 250 ms a frame.
        let mut built: HashMap<u64, Vec<RundownItem>> = HashMap::new();
        let gateways_due = self
            .gateways_built
            .is_none_or(|at| at.elapsed() >= std::time::Duration::from_secs(1));
        if !self.stale_all {
            for pane in &mut self.view.panes {
                for tab in &mut pane.tabs {
                    let id = TabId(tab.id.0);
                    let stale = self.stale.contains(&id)
                        || (gateways_due && self.gateway_tabs.contains(&id));
                    if !stale {
                        built.insert(tab.id.0, std::mem::take(&mut tab.items));
                    }
                }
            }
        }
        self.stale.clear();
        self.stale_all = false;
        if gateways_due {
            self.gateways_built = Some(std::time::Instant::now());
        }
        let kept: std::collections::HashSet<u64> = built.keys().copied().collect();
        let mut panes = vec![self.view_pane(PaneId::Primary, &mut built)];
        let split = self.workspace.split().map(|o| match o {
            Orientation::Horizontal => SplitOrientation::Horizontal,
            Orientation::Vertical => SplitOrientation::Vertical,
        });
        if split.is_some() {
            panes.push(self.view_pane(PaneId::Secondary, &mut built));
        }
        // Gateway exit buttons follow the clock: those tabs are built again
        // once a second.
        fn has_gateway(items: &[RundownItem]) -> bool {
            items.iter().any(|row| {
                row.gateway.is_some()
                    || row.group.as_ref().is_some_and(|g| has_gateway(&g.children))
            })
        }
        let mut changed = !built.is_empty(); // rows of closed tabs left over
        let mut gateway_tabs = std::collections::HashSet::new();
        for tab in panes.iter().flat_map(|p| p.tabs.iter()) {
            let id = TabId(tab.id.0);
            let fresh = !kept.contains(&tab.id.0);
            changed |= fresh;
            if fresh {
                *self.tab_generations.entry(id).or_default() += 1;
                if let Some(entry) = self.workspace.tab(id) {
                    self.flags.insert(id, row_flags(&entry.rundown));
                }
            }
            if (fresh && has_gateway(&tab.items)) || (!fresh && self.gateway_tabs.contains(&id)) {
                gateway_tabs.insert(id);
            }
        }
        self.gateway_tabs = gateway_tabs;
        if !built.is_empty() {
            let open = self.workspace.tab_order();
            self.tab_generations.retain(|tab, _| open.contains(tab));
            self.flags.retain(|tab, _| open.contains(tab));
        }
        if changed {
            self.rows_generation += 1;
        }
        let recent = std::mem::take(&mut self.view.recent);
        let menu = self.workspace.menu();
        self.view = RundownView {
            panes,
            split,
            focused_pane: pane_index(self.workspace.focused_pane()),
            settings: self.settings.clone(),
            recent,
            menu: DropdownEnabled {
                new_rundown: menu.new_rundown_enabled,
                open_rundown: menu.open_rundown_enabled,
                open_from_repository: menu.open_rundown_from_url_enabled,
                save: menu.save_enabled,
                save_as: menu.save_as_enabled,
                allow_remote_triggering: menu.allow_remote_triggering_enabled,
                insert_repository_changes: menu.insert_repository_changes_enabled,
                reload: menu.reload_rundown_enabled,
            },
        };
        // Found while building (a walk of every row on every rebuild cost
        // a large show a millisecond a keypress).
        self.timed_rows = !self.gateway_tabs.is_empty();
        self.built_from = self.fingerprint();
        self.built_at = Some(std::time::Instant::now());
        self.revision += 1;
    }

    // ----- the panel's actions -----

    fn select(&mut self, tab: TabId, item: ItemId, toggle: bool, extend: bool) {
        let mut anchors = std::mem::take(&mut self.anchors);
        self.select_with(&mut anchors, tab, item, toggle, extend);
        self.anchors = anchors;
    }

    fn select_with(
        &mut self,
        anchors: &mut HashMap<TabId, ItemId>,
        tab: TabId,
        item: ItemId,
        toggle: bool,
        extend: bool,
    ) {
        // Not `rundown_of_mut`: the selection is not in the rows.
        let Some(rundown) = self.workspace.tab_mut(tab).map(|t| &mut t.rundown) else {
            return;
        };
        // In the order the rows were picked: Copy writes them in that order,
        // as QTreeWidget::selectedItems() lists them.
        let mut selected = rundown.selected_in_pick_order();
        if toggle {
            if let Some(at) = selected.iter().position(|&s| s == item) {
                selected.remove(at);
            } else {
                selected.push(item);
            }
        } else if extend {
            let order = rundown.tree().visible();
            // From the anchor (the row the selection started on), not from
            // the current row, which moves along: Shift+Down twice selects
            // three rows, as `QAbstractItemView` does.
            let from = anchors
                .get(&tab)
                .copied()
                .filter(|a| order.contains(a))
                .or(rundown.current())
                .unwrap_or(item);
            anchors.insert(tab, from);
            let a = order.iter().position(|&i| i == from);
            let b = order.iter().position(|&i| i == item);
            if let (Some(a), Some(b)) = (a, b) {
                let (lo, hi) = (a.min(b), a.max(b));
                selected = order[lo..=hi].to_vec();
            } else {
                selected = vec![item];
            }
        } else {
            selected = vec![item];
        }
        // The current row is the one the keys or the click went to; the
        // anchor stays where the selection started (`SelectCurrent`).
        if !extend {
            anchors.insert(tab, item);
        }
        let current = Some(item);
        rundown.select(current, &selected);
    }

    fn key(&mut self, tab: TabId, command: KeyCommand) {
        // The clipboard is the workspace's: it reaches every tab and the
        // system.
        match command {
            KeyCommand::Copy => {
                self.workspace.copy_selected_items(tab);
                return;
            }
            KeyCommand::Cut => {
                self.workspace.cut_selected_items(tab);
                return;
            }
            KeyCommand::Paste => {
                self.workspace.paste_selected_items(tab);
                return;
            }
            KeyCommand::PasteAsLinkedClones => {
                self.workspace.paste_as_linked_clones(tab);
                return;
            }
            KeyCommand::Duplicate => {
                self.workspace.duplicate_selected_items(tab);
                return;
            }
            KeyCommand::ApplyRepositoryChanges => {
                self.shell_commands
                    .push(crate::menu::Command::InsertRepositoryChanges);
                return;
            }
            // Done on the rundown below.
            KeyCommand::Remove
            | KeyCommand::ToggleDisable
            | KeyCommand::Group
            | KeyCommand::Ungroup
            | KeyCommand::MoveUp
            | KeyCommand::MoveDown
            | KeyCommand::MoveOutOfGroup
            | KeyCommand::MoveIntoGroup
            | KeyCommand::Collapse
            | KeyCommand::Expand
            | KeyCommand::GoToTop
            | KeyCommand::GoToBottom => {}
        }
        let Some(r) = self.rundown_of_mut(tab) else {
            return;
        };
        match command {
            KeyCommand::Remove => r.remove_selected_items(),
            KeyCommand::ToggleDisable => r.toggle_disable_selected_items(),
            KeyCommand::Group => {
                if r.can_group_items() {
                    r.group_items(group_command());
                }
            }
            KeyCommand::Ungroup => r.ungroup_items(),
            KeyCommand::MoveUp => r.move_item_up(),
            KeyCommand::MoveDown => r.move_item_down(),
            KeyCommand::MoveOutOfGroup => r.move_item_out_of_group(),
            KeyCommand::MoveIntoGroup => r.move_item_into_group(),
            KeyCommand::Collapse | KeyCommand::Expand => {
                if let Some(current) = r.current() {
                    if r.tree().is_group(current) {
                        r.set_expanded(current, command == KeyCommand::Expand);
                    }
                }
            }
            KeyCommand::GoToTop => r.select_edge_item(false),
            KeyCommand::GoToBottom => r.select_edge_item(true),
            // Done above, before the rundown was borrowed.
            KeyCommand::ApplyRepositoryChanges
            | KeyCommand::Duplicate
            | KeyCommand::Copy
            | KeyCommand::PasteAsLinkedClones
            | KeyCommand::Paste
            | KeyCommand::Cut => {}
        }
    }

    fn context(&mut self, tab: TabId, command: ContextCommand) {
        match command {
            ContextCommand::Group => return self.key(tab, KeyCommand::Group),
            ContextCommand::CopyProperties => return self.workspace.copy_item_properties(tab),
            ContextCommand::PasteProperties | ContextCommand::PastePropertiesNoData => {
                let no_data = command == ContextCommand::PastePropertiesNoData;
                self.workspace.paste_item_properties(tab, no_data);
                return;
            }
            ContextCommand::SaveAsPreset => return self.workspace.save_as_preset(tab),
            ContextCommand::AddItem(type_name) => {
                // `EventManager::fireAddRudnownItemEvent`: a type it does not
                // list adds nothing; the row gets that label and no name.
                // Then `insertRundownItem`, as for a Library double click:
                // the row takes the Library panel's CH/L.
                let label = caspar_core::event_manager::NEW_ITEM_LABELS
                    .iter()
                    .find(|(known, _)| *known == type_name)
                    .map(|(_, label)| *label);
                if let Some(label) = label {
                    let model =
                        caspar_panel_library::LibraryModel::new(0, label, "", "", type_name, 0, "");
                    self.insert_library_row(tab, &model);
                }
                return;
            }
            // Done on the rundown below.
            ContextCommand::Ungroup
            | ContextCommand::MarkAsUsed
            | ContextCommand::MarkAsUnused
            | ContextCommand::MarkAllAsUsed
            | ContextCommand::MarkAllAsUnused
            | ContextCommand::CreateLinkedClone
            | ContextCommand::UnlinkClone
            | ContextCommand::AbsorbTransforms
            | ContextCommand::ExtractTransforms
            | ContextCommand::AddGatewayExit
            | ContextCommand::Colorize(_)
            | ContextCommand::SetAutoLoop(_)
            | ContextCommand::SetAutoLoopDelay(_)
            | ContextCommand::Remove => {}
        }
        let Some(r) = self.rundown_of_mut(tab) else {
            return;
        };
        match command {
            ContextCommand::Ungroup => r.ungroup_items(),
            ContextCommand::MarkAsUsed => r.set_used(true),
            ContextCommand::MarkAsUnused => r.set_used(false),
            ContextCommand::MarkAllAsUsed => r.set_all_used(true),
            ContextCommand::MarkAllAsUnused => r.set_all_used(false),
            ContextCommand::CreateLinkedClone => {
                r.create_linked_clone();
            }
            ContextCommand::UnlinkClone => {
                r.unlink_clone();
            }
            ContextCommand::Colorize(color) => {
                let color = if color.is_empty() {
                    caspar_panel_rundown::palette::DEFAULT_TRANSPARENT_COLOR
                } else {
                    color
                };
                for id in r.selected().to_vec() {
                    if let Some(node) = r.tree_mut().get_mut(id) {
                        node.item.color = color.to_string();
                    }
                }
            }
            ContextCommand::Remove => r.remove_selected_items(),
            ContextCommand::AbsorbTransforms => {
                r.absorb_transforms();
            }
            ContextCommand::ExtractTransforms => {
                r.extract_transforms();
            }
            // `addGatewayExit`: a new command of the gateway's type, as
            // `RundownItemFactory::createWidget` makes it; the rundown fills
            // in the gateway id and the next exit label.
            ContextCommand::AddGatewayExit => {
                let type_name = r.current().map(|id| r.tree().item(id).type_name.clone());
                if let Some(exit) = type_name.and_then(|t| new_item(&t, &t, "", "")) {
                    r.add_gateway_exit(exit.command);
                }
            }
            // The Auto-Loop submenu: the on-air layer hears the change
            // through the rundown's effects and starts or stops the loops.
            ContextCommand::SetAutoLoop(on) => {
                r.set_selected_auto_loop(on);
            }
            ContextCommand::SetAutoLoopDelay(seconds) => {
                r.set_selected_auto_loop_delay(seconds);
            }
            // Done above, before the rundown was borrowed.
            ContextCommand::AddItem(_)
            | ContextCommand::Group
            | ContextCommand::CopyProperties
            | ContextCommand::PasteProperties
            | ContextCommand::PastePropertiesNoData
            | ContextCommand::SaveAsPreset => {}
        }
    }

    fn menu(&mut self, command: MenuCommand) {
        use crate::menu::Command as Shell;
        let w = &mut self.workspace;
        match command {
            // The entries about the rundown's file are the window's: the
            // file host runs them, with its prompts and dialogs.
            MenuCommand::New => self.shell_commands.push(Shell::NewRundown),
            MenuCommand::Open => self.shell_commands.push(Shell::OpenRundown),
            // By path: the File menu's list (which `Shell::OpenRecent`
            // counts in) is read again only when that submenu opens, so an
            // index into the list shown here could name another file.
            MenuCommand::OpenRecent(path) => self.recent_opens.push(path),
            MenuCommand::ClearRecent => self.shell_commands.push(Shell::ClearOpenRecent),
            MenuCommand::RecentShown => self.recent_shown = true,
            MenuCommand::Save => self.shell_commands.push(Shell::Save),
            MenuCommand::SaveAs => self.shell_commands.push(Shell::SaveAs),
            MenuCommand::Reload => self.shell_commands.push(Shell::ReloadRundown),
            MenuCommand::Close => self.shell_commands.push(Shell::CloseRundown),
            MenuCommand::OpenFromRepository => w.open_rundown_from_repo(),
            MenuCommand::MarkAsUsed => w.mark_item_as_used(true),
            MenuCommand::MarkAsUnused => w.mark_item_as_used(false),
            MenuCommand::MarkAllAsUsed => w.mark_all_items_as_used(true),
            MenuCommand::MarkAllAsUnused => w.mark_all_items_as_used(false),
            MenuCommand::CopyItemProperties => w.copy_item_properties_menu(),
            MenuCommand::PasteItemProperties => w.paste_item_properties_menu(false),
            MenuCommand::PasteItemPropertiesNoData => w.paste_item_properties_menu(true),
            MenuCommand::CompactView(on) => w.toggle_compact_view(on),
            MenuCommand::AllowRemoteTriggering(on) => w.toggle_allow_remote_triggering(on),
            MenuCommand::Lock(on) => w.toggle_lock_rundown(on),
            MenuCommand::InsertRepositoryChanges => w.insert_repository_changes(),
            MenuCommand::SplitHorizontal => w.split_horizontal(),
            MenuCommand::SplitVertical => w.split_vertical(),
            MenuCommand::CloseSplit => w.close_split_view(),
        }
    }

    /// `RundownTreeBaseWidget::dropEvent` with a picture file over a row: the
    /// row's reference image, as one `"Set Reference Image"` undo step. A
    /// locked rundown ignores the drop.
    fn set_reference_image(&mut self, tab: TabId, item: ViewId, path: &str) {
        let Some(id) = self.id_of(tab, item) else {
            return;
        };
        if self.rundown_of(tab).is_none_or(|r| r.is_locked()) {
            return;
        }
        let file = qtcompat::file_info::file_name(path).to_string();
        let picture = caspar_common::reference_image::from_file(path);
        if picture.is_empty() {
            self.messages.push(
                crate::shell::StatusMessage::timed(
                    format!("Could not read {file} as a picture"),
                    4000,
                )
                .important(),
            );
            return;
        }
        if let Some(rundown) = self.rundown_of_mut(tab) {
            rundown.begin_undo("Set Reference Image");
            rundown
                .tree_mut()
                .command_mut(id)
                .base_mut()
                .set_reference_image(&picture);
            rundown.end_undo();
        }
        self.settle();
        self.messages.push(crate::shell::StatusMessage::timed(
            format!("Reference image set from {file}"),
            3000,
        ));
    }

    /// `dropMimeData` on a tab's rundown: rows dragged inside it, from
    /// another tab or pane, or from the Library.
    fn drop_payload(
        &mut self,
        target: TabId,
        payload: DragPayload,
        anchor: Option<ItemId>,
        place: DropPlace,
    ) {
        use crate::host::drag_drop::{self, LibraryDropped};
        match payload {
            DragPayload::RundownItems {
                source,
                items,
                linked_clone,
            } => {
                let source = self.tab_of(source);
                let rows: Vec<ItemId> = items
                    .iter()
                    .filter_map(|&i| self.id_of(source, i))
                    .collect();
                if rows.is_empty() {
                    return;
                }
                let outcome = if source == target {
                    let Some(r) = self.rundown_of_mut(target) else {
                        return;
                    };
                    drag_drop::drop_within(r, &rows, anchor, place, linked_clone)
                } else {
                    // The other split pane or another tab: one undo step in
                    // each of the two rundowns.
                    let (mut from, mut to) = (None, None);
                    for tab in self.workspace.tabs_mut() {
                        if tab.id() == source {
                            from = Some(&mut tab.rundown);
                        } else if tab.id() == target {
                            to = Some(&mut tab.rundown);
                        }
                    }
                    let (Some(from), Some(to)) = (from, to) else {
                        return;
                    };
                    drag_drop::drop_between(from, to, &rows, anchor, place, linked_clone)
                };
                if !outcome.notice.is_empty() {
                    self.messages
                        .push(crate::shell::StatusMessage::new(outcome.notice));
                }
            }
            DragPayload::LibraryItem(data) => match drag_drop::read_library_item(&data) {
                Some(LibraryDropped::Items(models)) => {
                    let (channel, videolayer) = self.library_drop;
                    let factory = self.factory;
                    if let Some(r) = self.rundown_of_mut(target) {
                        drag_drop::drop_library_items(r, &models, anchor, place, |model| {
                            library_row(model, factory, channel, videolayer)
                        });
                    }
                }
                // `insertPresetItem` at the drop.
                Some(LibraryDropped::Preset(xml)) => {
                    use caspar_rundown_tabs::XmlCodec;
                    let Ok(document) = CommandCodec.read(&xml) else {
                        return;
                    };
                    let Some(tab) = self.workspace.tab_mut(target) else {
                        return;
                    };
                    let options = PasteOptions {
                        repository_rundown: tab.is_repository_rundown(),
                        preserve_clone_links: false,
                        allow_remote_triggering: document.allow_remote_triggering,
                    };
                    drag_drop::drop_preset(
                        &mut tab.rundown,
                        &document.items,
                        anchor,
                        place,
                        options,
                    );
                }
                None => {}
            },
            DragPayload::OtherClientRows { xml, .. } => {
                use caspar_rundown_tabs::XmlCodec;
                // `dndData.contains("<items>")`: anything else is not rows.
                if !xml.contains("<items>") {
                    return;
                }
                let Ok(document) = CommandCodec.read(&xml) else {
                    return;
                };
                let Some(r) = self.rundown_of_mut(target) else {
                    return;
                };
                let outcome = drag_drop::drop_from_other_program(
                    r,
                    &document.items,
                    document.allow_remote_triggering,
                    anchor,
                    place,
                );
                if !outcome.notice.is_empty() {
                    self.messages
                        .push(crate::shell::StatusMessage::new(outcome.notice));
                }
            }
            DragPayload::ImageFile(_) | DragPayload::LibraryData(_) => {}
        }
    }

    /// A drag of rows is going out to other programs. The dragged rows are
    /// selected and copied (`copySelectedItems`, which the original does
    /// at every drag start), and the copied rundown XML is returned: it is
    /// what the drag carries (`application/rundown-item`). A C++ rundown
    /// that takes the drop reads the clipboard, not the drag, so the copy
    /// is needed; a drag that stays in this window never calls this
    /// (`ui/drag-leaves-clipboard-alone`).
    pub fn drag_started(&mut self, tab: ViewTab, items: &[ViewId]) -> Option<String> {
        let tab = self.tab_of(tab);
        let rows: Vec<ItemId> = items.iter().filter_map(|&i| self.id_of(tab, i)).collect();
        if rows.is_empty() {
            return None;
        }
        let r = self.rundown_of_mut(tab)?;
        if r.selected() != rows.as_slice() {
            r.select(rows.first().copied(), &rows);
        }
        if !self.workspace.copy_selected_items(tab) {
            return None;
        }
        self.settle();
        Some(self.workspace.clipboard_text())
    }
}

fn pane_index(pane: PaneId) -> usize {
    match pane {
        PaneId::Primary => 0,
        PaneId::Secondary => 1,
    }
}

fn pane_of(index: usize) -> PaneId {
    if index == 0 {
        PaneId::Primary
    } else {
        PaneId::Secondary
    }
}

impl RundownViewModel for CoreRundownVm {
    fn view(&self) -> &RundownView {
        &self.view
    }

    fn now_seconds(&self) -> i32 {
        use chrono::Timelike;
        chrono::Local::now().time().num_seconds_from_midnight() as i32
    }

    fn apply(&mut self, action: RundownAction) {
        // What the panel shows is what its actions change; a selection
        // changes no row.
        let selection_only = matches!(
            action,
            RundownAction::Select { .. }
                | RundownAction::GoToEdge { .. }
                | RundownAction::SelectTab { .. }
                | RundownAction::FocusPane(_)
                | RundownAction::AddTemplateData { .. }
                | RundownAction::MoveTab { .. }
                | RundownAction::MoveTabToOtherPane { .. }
                // The search bar landing on a row: a tab switch and a
                // selection. Rebuilding the tab's rows for it made each
                // keystroke cost a frame at 2,000 rows (item 289).
                | RundownAction::Reveal { .. }
                // A click selects; only a double click may open or close a
                // group, and that press shows it on the row itself, as the
                // arrow does.
                | RundownAction::SetExpanded { .. }
                | RundownAction::MousePress { .. }
                | RundownAction::MouseRelease { .. }
        );
        // Rows dragged from another tab leave it.
        if let RundownAction::Drop {
            payload: DragPayload::RundownItems { source, .. },
            ..
        } = &action
        {
            self.stale.insert(TabId(source.0));
        }
        // The rundown menu reaches any tab.
        if matches!(action, RundownAction::Rundown(_)) {
            self.stale_all = true;
        }
        // A row's command may have changed: its linked clones follow at the
        // next pump. Folding a group changes no command.
        if !selection_only {
            self.clones_due = true;
            for pane in [PaneId::Primary, PaneId::Secondary] {
                if let Some(&tab) = self
                    .workspace
                    .current_index(pane)
                    .and_then(|i| self.workspace.pane_tabs(pane).get(i))
                {
                    self.stale.insert(tab);
                }
            }
        }
        match action {
            RundownAction::Select {
                tab,
                item,
                toggle,
                extend,
            } => {
                let tab = self.tab_of(tab);
                if let Some(id) = self.id_of(tab, item) {
                    self.select(tab, id, toggle, extend);
                    self.selects += 1;
                }
            }
            RundownAction::MousePress {
                tab,
                item,
                button,
                ctrl,
                shift,
                double,
            } => {
                let tab = self.tab_of(tab);
                let click = self.click(tab, item, button, ctrl, shift);
                let mut model = self.mouse.remove(&tab).unwrap_or_default();
                // Not `rundown_of_mut`: the selection is not in the rows.
                if let Some(t) = self.workspace.tab_mut(tab) {
                    let outcome = model.press(&mut t.rundown, click, double);
                    self.mouse.insert(tab, model);
                    if let Some((group, _)) = outcome.toggled {
                        self.show_folded(tab, group);
                    }
                }
            }
            RundownAction::MouseRelease {
                tab,
                item,
                button,
                ctrl,
                shift,
            } => {
                let tab = self.tab_of(tab);
                let click = self.click(tab, item, button, ctrl, shift);
                let mut model = self.mouse.remove(&tab).unwrap_or_default();
                if let Some(t) = self.workspace.tab_mut(tab) {
                    if model.release(&mut t.rundown, click).clicked {
                        self.selects += 1;
                    }
                    self.mouse.insert(tab, model);
                }
            }
            RundownAction::SetExpanded {
                tab,
                item,
                expanded,
            } => {
                let tab = self.tab_of(tab);
                if let Some(id) = self.id_of(tab, item) {
                    self.fold(tab, id, expanded);
                }
            }
            RundownAction::Key { tab, command, held } => {
                let tab = self.tab_of(tab);
                match held {
                    // The key event's own modifiers, for this command only:
                    // the frame's (`set_held` from the window) stay for the
                    // clicks and keys after it.
                    Some(m) => {
                        let frame = self.held;
                        self.set_held(caspar_rundown::Held {
                            ctrl: m.ctrl,
                            shift: m.shift,
                        });
                        self.key(tab, command);
                        self.set_held(frame);
                    }
                    None => self.key(tab, command),
                }
            }
            RundownAction::GoToEdge { tab, bottom } => {
                if let Some(r) = self.workspace.tab_mut(TabId(tab.0)).map(|t| &mut t.rundown) {
                    r.select_edge_item(bottom);
                }
            }
            RundownAction::Drop {
                tab,
                payload,
                anchor,
                place,
            } => {
                let tab = self.tab_of(tab);
                let anchor = anchor.and_then(|a| self.id_of(tab, a));
                self.drop_payload(tab, payload, anchor, place);
            }
            RundownAction::SetReferenceImage { tab, item, path } => {
                let tab = self.tab_of(tab);
                self.set_reference_image(tab, item, &path);
            }
            RundownAction::ContextMenu { tab, command } => self.context(self.tab_of(tab), command),
            RundownAction::Rundown(command) => self.menu(command),
            RundownAction::SetHardOut { tab, hard_out } => {
                if let Some(entry) = self.workspace.tab_mut(TabId(tab.0)) {
                    entry.hard_out = hard_out;
                }
            }
            RundownAction::Reveal {
                pane,
                tab,
                item,
                select,
            } => {
                // By id, and only while the tab is still in that pane: a
                // closed or moved tab is skipped, never another rundown.
                let pane = pane_of(pane);
                let tab = self.tab_of(tab);
                if self.workspace.pane_tabs(pane).contains(&tab) {
                    if let Some(id) = self.id_of(tab, item) {
                        let command = match select {
                            RevealSelect::Only => SelectionCommand::ClearAndSelect,
                            RevealSelect::Toggle => SelectionCommand::Toggle,
                            RevealSelect::Current => SelectionCommand::SelectCurrent,
                        };
                        // `scrollToItem` opens a collapsed group above the
                        // row: then the tab's rows are drawn again.
                        let opens = self.rundown_of(tab).is_some_and(|r| {
                            let tree = r.tree();
                            std::iter::successors(tree.parent(id), |&g| tree.parent(g))
                                .any(|g| !tree.node(g).expanded)
                        });
                        if self.workspace.reveal_with(pane, tab, id, command) && opens {
                            self.stale.insert(tab);
                        }
                    }
                }
            }
            RundownAction::SelectGatewayExit { tab, item, label } => {
                let tab = self.tab_of(tab);
                if let Some(id) = self.id_of(tab, item) {
                    if let Some(r) = self.rundown_of_mut(tab) {
                        r.select_gateway_exit(id, &label);
                    }
                }
            }
            RundownAction::ReturnToEntrance { tab, gateway_id } => {
                if let Some(r) = self.rundown_of_mut(TabId(tab.0)) {
                    r.focus_jump_to_entrance(&gateway_id);
                }
            }
            RundownAction::AddTemplateData { value, .. } => self.template_data.push(value),
            RundownAction::SelectTab { pane, index } => {
                self.workspace.set_focused_pane(pane_of(pane));
                self.workspace.select_tab_index(pane_of(pane), index);
            }
            RundownAction::FocusPane(pane) => self.workspace.set_focused_pane(pane_of(pane)),
            RundownAction::CloseTab { pane, index } => {
                self.workspace.tab_close_requested(pane_of(pane), index)
            }
            RundownAction::MoveTab { pane, from, to } => {
                self.workspace.move_tab(pane_of(pane), from, to)
            }
            RundownAction::MoveTabToOtherPane { pane, index } => {
                self.workspace.move_tab_to_other_pane(pane_of(pane), index)
            }
            RundownAction::DropTabOnOtherPane { pane, index } => {
                self.workspace.drop_tab_on_other_pane(pane_of(pane), index)
            }
        }
        self.refresh();
    }
}

/// The exit a gateway entrance last highlighted.
#[derive(Debug, Clone)]
struct GatewayShown {
    signature: String,
    exit: String,
    at: std::time::Instant,
}

/// The exit an entrance highlights now: `fresh` (worked out with the time
/// of day) when what the buttons are built from changed or `recheck` has
/// passed since the last look, else the one shown before
/// (`RundownCommandGatewayWidget::rebuildExitButtons` and its
/// `conditionTimer`).
fn shown_exit(
    shown: &mut HashMap<TabItem, GatewayShown>,
    key: TabItem,
    signature: String,
    fresh: String,
    now: std::time::Instant,
    recheck: std::time::Duration,
) -> String {
    match shown.get_mut(&key) {
        Some(last) if last.signature == signature && now.duration_since(last.at) < recheck => {
            last.exit.clone()
        }
        _ => {
            shown.insert(
                key,
                GatewayShown {
                    signature,
                    exit: fresh.clone(),
                    at: now,
                },
            );
            fresh
        }
    }
}

/// The row's time display, while the clip plays.
fn playback_of(osc: &OscTime) -> Option<caspar_panel_rundown::model::Playback> {
    if osc.record_only {
        // A File Recorder: hidden until its first time, then the time
        // alone, red while it records.
        return osc.visible.then(|| caspar_panel_rundown::model::Playback {
            time_text: osc.time_text.clone(),
            record_only: true,
            recording: osc.recording,
            ..Default::default()
        });
    }
    // `reset` hides the whole widget (no start time is set here).
    if !osc.visible || !osc.progress_visible {
        return None;
    }
    let (in_text, out_text) = if osc.in_out_visible {
        (osc.in_text.clone(), osc.out_text.clone())
    } else {
        (String::new(), String::new())
    };
    let range = f64::from(osc.progress.maximum - osc.progress.minimum);
    Some(caspar_panel_rundown::model::Playback {
        time_text: osc.time_text.clone(),
        progress: osc.progress.fraction(),
        paused: false,
        looping: false,
        length_seconds: if osc.fps() > 0.0 {
            range / osc.fps()
        } else {
            0.0
        },
        in_text,
        out_text,
        record_only: false,
        recording: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rundown_host::IdleRundownHost;
    use caspar_rundown_tabs::PresetStore;

    /// `RundownItemFactory`: a movie or audio row keeps the Library's length
    /// and the panel row carries it, with a movie's Seek and Length.
    #[test]
    fn library_rows_keep_the_clip_length() {
        let model = |kind: &str| caspar_panel_library::LibraryModel {
            name: "AMB".into(),
            label: "AMB".into(),
            device_name: "Studio".into(),
            r#type: kind.into(),
            timecode: "00:00:12:10".into(),
            ..Default::default()
        };
        let movie = library_row(&model("MOVIE"), FactorySettings::default(), 1, 10).unwrap();
        assert_eq!(movie.timecode, "00:00:12:10");
        let audio = library_row(&model("AUDIO"), FactorySettings::default(), 1, 10).unwrap();
        assert_eq!(audio.timecode, "00:00:12:10");
        let still = library_row(&model("STILL"), FactorySettings::default(), 1, 10).unwrap();
        assert_eq!(still.timecode, "");

        let mut vm = CoreRundownVm::in_memory();
        vm.edit(|r| {
            let mut movie = movie.clone();
            if let Cmd::Movie(c) = &mut movie.command {
                c.set_seek(25);
                c.set_length(50);
            }
            r.insert_item(movie, Place::AfterCurrent);
            r.insert_item(audio.clone(), Place::AfterCurrent);
            r.insert_item(still.clone(), Place::AfterCurrent);
        });
        let rows = vm.tab_rows(vm.active_tab().unwrap());
        let clips: Vec<_> = rows.iter().map(|r| r.clip.clone()).collect();
        assert_eq!(
            clips,
            [
                Some(caspar_panel_rundown::model::ClipTiming {
                    timecode: "00:00:12:10".into(),
                    seek_frames: 25,
                    length_frames: 50,
                }),
                Some(caspar_panel_rundown::model::ClipTiming {
                    timecode: "00:00:12:10".into(),
                    ..Default::default()
                }),
                None,
            ]
        );
    }

    fn vm_with(labels: &[&str]) -> CoreRundownVm {
        let mut vm = CoreRundownVm::in_memory();
        add(&mut vm, labels);
        vm
    }

    fn add(vm: &mut CoreRundownVm, labels: &[&str]) {
        vm.edit(|r| {
            for label in labels {
                let item = new_item("MOVIE", label, label, "Studio").unwrap();
                r.insert_item(item, Place::AfterCurrent);
            }
        });
    }

    fn labels_of(vm: &CoreRundownVm, pane: usize, tab: usize) -> Vec<String> {
        vm.view().panes[pane].tabs[tab]
            .walk()
            .into_iter()
            .map(|(i, _)| i.label.clone())
            .collect()
    }

    fn view_tab(vm: &CoreRundownVm) -> ViewTab {
        ViewTab(vm.active_tab().unwrap().0)
    }

    fn view_id(vm: &CoreRundownVm, label: &str) -> ViewId {
        // In the tab in front.
        let active = view_tab(vm);
        let view = vm.view();
        view.panes
            .iter()
            .flat_map(|p| p.tabs.iter())
            .filter(|t| t.id == active)
            .flat_map(|t| t.walk())
            .find(|(i, _)| i.label == label)
            .map(|(i, _)| i.id)
            .unwrap_or_else(|| panic!("no row {label}"))
    }

    fn select(vm: &mut CoreRundownVm, label: &str) {
        let (tab, item) = (view_tab(vm), view_id(vm, label));
        vm.apply(RundownAction::Select {
            tab,
            item,
            toggle: false,
            extend: false,
        });
    }

    /// Ctrl+click keeps the order the rows were picked in, which is the
    /// order Copy writes them in (`QTreeWidget::selectedItems()`; checked
    /// against the original by caspar-rundown-tabs/tests/clipboard_oracle.rs).
    #[test]
    fn ctrl_clicks_keep_the_order_they_were_made_in() {
        let mut vm = vm_with(&["r0", "r1", "r2", "r3"]);
        select(&mut vm, "r3");
        for label in ["r0", "r2"] {
            let (tab, item) = (view_tab(&vm), view_id(&vm, label));
            vm.apply(RundownAction::Select {
                tab,
                item,
                toggle: true,
                extend: false,
            });
        }
        let r = vm.rundown();
        let picked: Vec<String> = r
            .selected_in_pick_order()
            .into_iter()
            .map(|id| r.tree().item(id).label.clone())
            .collect();
        assert_eq!(picked, ["r3", "r0", "r2"]);
    }

    fn labels(vm: &CoreRundownVm) -> (Option<String>, Vec<String>) {
        let r = vm.rundown();
        let label = |id| r.tree().item(id).label.clone();
        (
            r.current().map(label),
            r.selected().iter().map(|&id| label(id)).collect(),
        )
    }

    /// Shift+click selects from the anchor (the last plain click) to the
    /// row, and the clicked row becomes the current one, as Qt's
    /// ExtendedSelection does; a second Shift+click extends from the same
    /// anchor (found by the command matrix, item 387; an extra check on the
    /// selection model of `caspar_rundown::mouse`).
    #[test]
    fn shift_click_extends_from_the_anchor_and_moves_the_current_row() {
        let mut vm = vm_with(&["r0", "r1", "r2", "r3", "r4"]);
        select(&mut vm, "r1");
        let shift = |vm: &mut CoreRundownVm, label: &str| {
            let (tab, item) = (view_tab(vm), view_id(vm, label));
            vm.apply(RundownAction::Select {
                tab,
                item,
                toggle: false,
                extend: true,
            });
        };
        shift(&mut vm, "r3");
        assert_eq!(
            labels(&vm),
            (
                Some("r3".into()),
                vec!["r1".into(), "r2".into(), "r3".into()]
            )
        );
        shift(&mut vm, "r0");
        assert_eq!(
            labels(&vm),
            (Some("r0".into()), vec!["r0".into(), "r1".into()])
        );
    }

    /// The view lists the selection in pick order: the panel's row drag
    /// carries `tab.selected` and the context menu takes its first
    /// Auto-Loop row from it, both `selectedItems()` in the original.
    #[test]
    fn the_view_lists_the_selection_in_pick_order() {
        let mut vm = vm_with(&["r0", "r1", "r2"]);
        select(&mut vm, "r1");
        let (tab, item) = (view_tab(&vm), view_id(&vm, "r0"));
        vm.apply(RundownAction::Select {
            tab,
            item,
            toggle: true,
            extend: false,
        });
        vm.settle();
        let shown = &vm.view().panes[0].tabs[0];
        assert_eq!(shown.selected, [view_id(&vm, "r1"), view_id(&vm, "r0")]);
    }

    /// A rundown key selects with the modifiers its own event carried, as
    /// Qt reads `keyboardModifiers()` while handling it: Ctrl+Down with Ctrl
    /// already up at the end of the frame still toggles the moved row in.
    #[test]
    fn a_key_selects_with_its_own_modifiers() {
        use caspar_panel_rundown::keys::Modifiers;
        let mut vm = vm_with(&["r0", "r1", "r2"]);
        select(&mut vm, "r2");
        let (tab, item) = (view_tab(&vm), view_id(&vm, "r0"));
        vm.apply(RundownAction::Select {
            tab,
            item,
            toggle: true,
            extend: false,
        });
        vm.set_held(caspar_rundown::Held::NONE);
        vm.apply(RundownAction::Key {
            tab,
            command: KeyCommand::MoveDown,
            held: Some(Modifiers {
                ctrl: true,
                ..Modifiers::default()
            }),
        });
        let r = vm.rundown();
        let mut selected: Vec<String> = r
            .selected()
            .iter()
            .map(|&id| r.tree().item(id).label.clone())
            .collect();
        selected.sort();
        assert_eq!(selected, ["r0", "r2"]);
        assert_eq!(vm.held(), caspar_rundown::Held::NONE);
    }

    fn key(vm: &mut CoreRundownVm, command: KeyCommand) {
        let tab = view_tab(vm);
        vm.apply(RundownAction::Key {
            tab,
            command,
            held: None,
        });
    }

    fn menu(vm: &mut CoreRundownVm, command: MenuCommand) {
        vm.apply(RundownAction::Rundown(command));
    }

    fn release_banner(vm: &CoreRundownVm) -> String {
        crate::shortcuts::release_hint("Play", &vm.release_items(), false, "F2", "Shift")
    }

    #[test]
    fn shift_selection_runs_from_its_anchor_while_the_current_row_moves() {
        // `QAbstractItemView` with Shift+Down twice from a row: three rows
        // selected and the last one current (item 377: the port kept the
        // first row current, so the second Shift+Down selected nothing new).
        let mut vm = vm_with(&["A", "B", "C", "D"]);
        select(&mut vm, "A");
        let tab = view_tab(&vm);
        for label in ["B", "C"] {
            let item = view_id(&vm, label);
            vm.apply(RundownAction::Select {
                tab,
                item,
                toggle: false,
                extend: true,
            });
        }
        let all = vm.rundown().tree().all();
        assert_eq!(vm.rundown().selected(), &all[..3]);
        assert_eq!(vm.rundown().current(), Some(all[2]));
        // Back up with Shift+Up: the anchor stays on A.
        let item = view_id(&vm, "B");
        vm.apply(RundownAction::Select {
            tab,
            item,
            toggle: false,
            extend: true,
        });
        assert_eq!(vm.rundown().selected(), &all[..2]);
        // A plain move starts a new anchor.
        select(&mut vm, "D");
        let item = view_id(&vm, "C");
        vm.apply(RundownAction::Select {
            tab,
            item,
            toggle: false,
            extend: true,
        });
        assert_eq!(vm.rundown().selected(), &all[2..4]);
        assert_eq!(vm.rundown().current(), Some(all[2]));
    }

    #[test]
    fn the_release_banner_names_every_selected_row() {
        let mut vm = vm_with(&["Intro", "Lower third", "Logo", "Jingle"]);
        let all = vm.rundown().tree().all();
        vm.edit(|r| r.select(None, &[]));
        assert!(vm.release_items().is_empty());
        assert_eq!(
            release_banner(&vm),
            "Play to PROGRAM - let go of F2 to send, Esc cancels, hold Shift for preview"
        );
        vm.edit(|r| r.select(Some(all[0]), &all[..1]));
        assert_eq!(vm.release_items(), ["Intro"]);
        vm.edit(|r| r.select(Some(all[1]), &all[1..3]));
        assert_eq!(vm.release_items(), ["Lower third", "Logo"]);
        assert_eq!(
            release_banner(&vm),
            "Play 'Lower third' and 1 more to PROGRAM - let go of F2 to send, Esc cancels, hold Shift for preview"
        );
        // The first row picked, not the topmost (updateReleaseHint names
        // `selectedItems().first()`).
        vm.edit(|r| r.select(Some(all[1]), &[all[2], all[1]]));
        assert_eq!(vm.release_items(), ["Logo", "Lower third"]);
    }

    #[test]
    fn the_release_banner_falls_back_to_the_name() {
        let mut vm = CoreRundownVm::in_memory();
        vm.edit(|r| {
            for (label, name) in [("", "AMB"), ("Titles", "TITLES_FILE"), ("", "")] {
                let item = new_item("MOVIE", label, name, "Studio").unwrap();
                r.insert_item(item, Place::AfterCurrent);
            }
            let all = r.tree().all();
            r.select(Some(all[0]), &all);
        });
        let mut items = vm.release_items();
        items.sort();
        assert_eq!(items, ["", "AMB", "Titles"]);
    }

    #[test]
    fn the_search_bar_lands_on_a_row_in_another_tab_without_building_rows() {
        let mut vm = vm_with(&["Intro", "Logo"]);
        let first = vm.active_tab().unwrap();
        let logo = view_id(&vm, "Logo");
        vm.handle_event(&Event::from(caspar_core::events::NewRundownEvent));
        add(&mut vm, &["Jingle"]);
        let second = vm.active_tab().unwrap();
        let before = (
            vm.tab_rows_generation(first),
            vm.tab_rows_generation(second),
        );
        vm.apply(RundownAction::Reveal {
            pane: 0,
            tab: caspar_panel_rundown::model::TabId(first.0),
            item: logo,
            select: Default::default(),
        });
        assert_eq!(vm.active_tab(), Some(first));
        let pane = &vm.view().panes[0];
        assert_eq!(pane.current, 0);
        assert_eq!(pane.tabs[0].current, Some(logo));
        assert_eq!(pane.tabs[0].selected, [logo]);
        assert_eq!(
            (
                vm.tab_rows_generation(first),
                vm.tab_rows_generation(second)
            ),
            before
        );
    }

    /// Folding a group changes the built row alone, and leaves the view as
    /// building every row again would.
    #[test]
    fn folding_a_group_builds_no_rows_and_shows_what_a_build_would() {
        let mut vm = CoreRundownVm::in_memory();
        let tab = vm.active_tab().unwrap();
        vm.load_xml(
            tab,
            r#"<items><item><type>GROUP</type><label>Outer</label><expanded>true</expanded><items><item><type>GROUP</type><label>Inner</label><expanded>true</expanded><items><item><type>MOVIE</type><label>Intro</label><name>AMB</name></item></items></item></items></item></items>"#,
        )
        .unwrap();
        vm.settle();
        for (label, expanded) in [
            ("Inner", false),
            ("Outer", false),
            ("Outer", true),
            ("Inner", true),
        ] {
            let item = view_id_in(&vm, tab, label);
            let generation = vm.tab_rows_generation(tab);
            vm.apply(RundownAction::SetExpanded {
                tab: ViewTab(tab.0),
                item,
                expanded,
            });
            assert_eq!(vm.tab_rows_generation(tab), generation);
            let shown = vm.view().panes[0].tabs[0].clone();
            let row = shown.walk().into_iter().find(|(i, _)| i.id == item);
            assert_eq!(row.unwrap().0.is_expanded(), expanded, "{label}");
            // The on-air engine sees rows built as they are now.
            vm.play_on(tab, |_| (), |()| true);
            assert!(vm.tab_rows_settled(tab));
            vm.stale_all = true;
            vm.refresh();
            assert_eq!(vm.view().panes[0].tabs[0], shown, "{label}");
        }
        // A movie row has nothing to fold.
        let intro = view_id_in(&vm, tab, "Intro");
        let before = vm.view().panes[0].tabs[0].clone();
        vm.apply(RundownAction::SetExpanded {
            tab: ViewTab(tab.0),
            item: intro,
            expanded: true,
        });
        assert_eq!(vm.view().panes[0].tabs[0], before);
    }

    /// `scrollToItem` opens a collapsed group around the match, and the
    /// panel draws it open (not only the rundown behind it).
    #[test]
    fn a_search_landing_in_a_collapsed_group_opens_it_in_the_view() {
        let mut vm = CoreRundownVm::in_memory();
        let tab = vm.active_tab().unwrap();
        vm.load_xml(
            tab,
            r#"<items><item><type>GROUP</type><label>Opening</label><expanded>false</expanded><items><item><type>MOVIE</type><label>Intro</label><name>AMB</name></item></items></item></items>"#,
        )
        .unwrap();
        vm.settle();
        let intro = view_id_in(&vm, tab, "Intro");
        let group_open = |vm: &CoreRundownVm| {
            vm.view().panes[0].tabs[0].items[0]
                .group
                .as_ref()
                .unwrap()
                .expanded
        };
        assert!(!group_open(&vm));
        vm.apply(RundownAction::Reveal {
            pane: 0,
            tab: ViewTab(tab.0),
            item: intro,
            select: Default::default(),
        });
        vm.refresh();
        assert!(group_open(&vm), "the group opened in the view");
        assert_eq!(vm.view().panes[0].tabs[0].current, Some(intro));
    }

    /// `setFocusedPane` focuses the other pane's tree, but
    /// `navigateToSearchResult` gives the focus back to the search field:
    /// a landing in the other pane asks for no tree focus.
    #[test]
    fn a_search_landing_in_the_other_pane_leaves_the_focus_in_the_field() {
        let mut vm = vm_with(&["Intro"]);
        let first = vm.active_tab().unwrap();
        vm.apply(RundownAction::Rundown(MenuCommand::SplitHorizontal));
        vm.refresh();
        let second = vm
            .workspace()
            .current_tab(PaneId::Secondary)
            .expect("the split's tab");
        assert_ne!(first, second);
        vm.edit_tab(second, |r| {
            let item = new_item("MOVIE", "Logo", "LOGO", "Studio").unwrap();
            r.insert_item(item, Place::AfterCurrent);
        });
        vm.settle();
        vm.take_focus();
        let logo = view_id_in(&vm, second, "Logo");
        let pane = vm
            .view()
            .panes
            .iter()
            .position(|p| p.tabs.iter().any(|t| t.id.0 == second.0))
            .unwrap();
        vm.apply(RundownAction::Reveal {
            pane,
            tab: ViewTab(second.0),
            item: logo,
            select: Default::default(),
        });
        vm.refresh();
        assert_eq!(vm.workspace().focused_pane(), PaneId::Secondary);
        assert_eq!(vm.take_focus(), None, "no tree takes the focus");
    }

    #[test]
    fn a_new_window_has_one_empty_rundown_in_front() {
        let vm = CoreRundownVm::in_memory();
        let view = vm.view();
        assert_eq!(view.panes.len(), 1);
        assert_eq!(view.split, None);
        assert_eq!(view.panes[0].tabs.len(), 1);
        assert_eq!(view.panes[0].tabs[0].path, NEW_RUNDOWN);
        assert!(view.panes[0].tabs[0].items.is_empty());
        assert_eq!(vm.title(), NEW_RUNDOWN);
        assert_eq!(vm.path(), NEW_RUNDOWN);
    }

    #[test]
    fn rows_show_what_their_commands_hold() {
        let vm = CoreRundownVm::demo_in_memory();
        let tab = &vm.view().panes[0].tabs[0];
        let rows = tab.walk();
        let titles = rows
            .iter()
            .find(|(i, _)| i.label == "Opening titles")
            .unwrap()
            .0;
        assert_eq!((titles.channel, titles.videolayer), (1, 10));
        assert_eq!(titles.color, "rgba(70, 150, 210, 112)");
        assert_eq!(titles.device, "Studio A");
        let jingle = rows.iter().find(|(i, _)| i.label == "Jingle").unwrap().0;
        assert_eq!((jingle.channel, jingle.videolayer), (2, 10));
        // The separator starts with its type's colour.
        let rule = rows.iter().find(|(i, _)| i.label == "— Break —").unwrap().0;
        assert_eq!(rule.color, "rgba(150, 25, 25, 160)");
        // The template and the still are in a group.
        let group = tab.items.iter().find(|i| i.group.is_some()).unwrap();
        assert_eq!(group.group.as_ref().unwrap().children.len(), 2);
    }

    #[test]
    fn copy_in_one_tab_pastes_in_another_through_the_clipboard() {
        let mut vm = vm_with(&["Intro", "Logo"]);
        select(&mut vm, "Logo");
        key(&mut vm, KeyCommand::Copy);

        // A second rundown: File > New Rundown is the window's, which makes
        // the tab; here the event does.
        menu(&mut vm, MenuCommand::New);
        assert_eq!(vm.take_shell_commands(), [crate::menu::Command::NewRundown]);
        vm.handle_event(&Event::from(caspar_core::events::NewRundownEvent));
        assert_eq!(vm.view().panes[0].tabs.len(), 2);
        assert_eq!(vm.view().panes[0].current, 1);
        assert!(labels_of(&vm, 0, 1).is_empty());

        key(&mut vm, KeyCommand::Paste);
        assert_eq!(labels_of(&vm, 0, 1), ["Logo"]);
        assert_eq!(labels_of(&vm, 0, 0), ["Intro", "Logo"]);

        // Cut takes the row out of its own tab only.
        select(&mut vm, "Logo");
        key(&mut vm, KeyCommand::Cut);
        assert!(labels_of(&vm, 0, 1).is_empty());
        assert_eq!(labels_of(&vm, 0, 0), ["Intro", "Logo"]);
    }

    #[test]
    fn a_picture_dropped_on_a_row_becomes_its_reference_image() {
        let mut vm = vm_with(&["A", "B"]);
        let tab = vm.active_tab().unwrap();
        let first = vm.rundown().tree().all()[0];
        let drop = |vm: &mut CoreRundownVm, path: &std::path::Path| {
            vm.apply(RundownAction::SetReferenceImage {
                tab: ViewTab(tab.0),
                item: ViewId(first.raw()),
                path: path.to_string_lossy().into(),
            })
        };
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("ref.png");
        image::RgbImage::from_pixel(4, 3, image::Rgb([200, 10, 10]))
            .save(&png)
            .unwrap();
        vm.take_messages();
        drop(&mut vm, &png);
        let picture = vm
            .rundown()
            .tree()
            .item(first)
            .command
            .base()
            .reference_image()
            .to_string();
        assert!(picture.starts_with("data:image/"), "{picture}");
        assert_eq!(
            vm.rundown().undo_stack().undo_text(),
            Some("Set Reference Image")
        );
        assert_eq!(vm.view().panes[0].tabs[0].items[0].reference_image, picture);
        assert_eq!(
            vm.take_messages(),
            vec![crate::shell::StatusMessage::timed(
                "Reference image set from ref.png",
                3000
            )]
        );

        // Not a picture: an error line, nothing changed.
        let text = dir.path().join("notes.txt");
        std::fs::write(&text, "hello").unwrap();
        drop(&mut vm, &text);
        assert_eq!(
            vm.take_messages(),
            vec![
                crate::shell::StatusMessage::timed("Could not read notes.txt as a picture", 4000)
                    .important()
            ]
        );

        // A locked rundown ignores the drop.
        vm.rundown_of_mut(tab).unwrap().set_locked(true);
        drop(&mut vm, &text);
        assert!(vm.take_messages().is_empty());
    }

    #[test]
    fn a_frozen_row_shows_its_badge_until_it_moves_or_goes() {
        let mut vm = vm_with(&["A", "B"]);
        let tab = vm.active_tab().unwrap();
        let ids = vm.rundown().tree().all();
        let frozen = |vm: &CoreRundownVm| -> Vec<bool> {
            vm.view().panes[0].tabs[0]
                .items
                .iter()
                .map(|row| row.frozen)
                .collect()
        };
        vm.set_frozen(TabItem::new(tab, ids[1]), true);
        assert_eq!(frozen(&vm), [false, true]);
        vm.set_frozen(TabItem::new(tab, ids[1]), false);
        assert_eq!(frozen(&vm), [false, false]);
        assert!(vm.take_gone_frozen().is_empty());

        vm.set_frozen(TabItem::new(tab, ids[0]), true);
        vm.rundown_of_mut(tab).unwrap().tree_mut().remove(ids[0]);
        vm.settle();
        assert_eq!(vm.take_gone_frozen(), [TabItem::new(tab, ids[0])]);
        assert!(vm.take_gone_frozen().is_empty());
    }

    #[test]
    fn a_stopped_row_shows_until_it_is_played_again() {
        let mut vm = vm_with(&["A", "B"]);
        let tab = vm.active_tab().unwrap();
        let ids = vm.rundown().tree().all();
        let (a, b) = (ids[0], ids[1]);
        vm.mark_stopped(TabItem::new(tab, a), "Stopped after an error".into());
        let stopped = |vm: &CoreRundownVm| -> Vec<Option<String>> {
            vm.view().panes[0].tabs[0]
                .items
                .iter()
                .map(|row| row.stopped_after_error.clone())
                .collect()
        };
        assert_eq!(stopped(&vm), [Some("Stopped after an error".into()), None]);
        vm.clear_stopped(tab, b);
        assert_eq!(stopped(&vm)[0].as_deref(), Some("Stopped after an error"));
        vm.clear_stopped(tab, a);
        assert_eq!(stopped(&vm), [None, None]);
    }

    // difference: ui/linked-clones-synced-next-frame
    #[test]
    fn a_linked_clone_in_another_tab_follows_its_source() {
        let mut vm = vm_with(&["Intro", "Logo"]);
        let first = view_tab(&vm);
        let one = vm.active_tab().unwrap();
        let logo = view_id(&vm, "Logo");
        vm.handle_event(&Event::from(caspar_core::events::NewRundownEvent));
        let two = vm.active_tab().unwrap();
        // Ctrl+drag into the other tab leaves a linked clone there.
        vm.apply(RundownAction::Drop {
            tab: view_tab(&vm),
            payload: DragPayload::RundownItems {
                source: first,
                items: vec![logo],
                linked_clone: true,
            },
            anchor: None,
            place: caspar_common::drop_rules::Place::End,
        });
        let config = crate::config::Config::schema_defaults();
        let host = crate::rundown_host::IdleRundownHost { config: &config };
        vm.pump(&host);
        assert_eq!(labels_of(&vm, 0, 0), ["Intro", "Logo"]);
        let clone = vm.rundown_of(two).unwrap().tree().top_level()[0];
        let layer = |vm: &CoreRundownVm| {
            RundownCommand::videolayer(vm.rundown_of(two).unwrap().tree().command(clone))
        };
        let before = layer(&vm);

        // The source changes; the clone has it after the frame's pump.
        let source = vm.rundown_of(one).unwrap().tree().top_level()[1];
        vm.rundown_of_mut(one)
            .unwrap()
            .tree_mut()
            .command_mut(source)
            .base_mut()
            .set_videolayer(before + 7);
        vm.settle();
        vm.pump(&host);
        assert_eq!(layer(&vm), before + 7);
    }

    /// A click changes the selection and no row: the rows are not built
    /// again and no clone pass runs, as for a key selection (item 289).
    #[test]
    fn a_click_builds_no_rows() {
        use caspar_panel_rundown::model::MouseButton;
        let mut vm = vm_with(&["Intro", "Logo"]);
        let config = crate::config::Config::schema_defaults();
        let host = crate::rundown_host::IdleRundownHost { config: &config };
        vm.pump(&host);
        vm.pump(&host);
        let generation = vm.rows_generation();
        let (tab, item) = (view_tab(&vm), view_id(&vm, "Logo"));
        vm.apply(RundownAction::MousePress {
            tab,
            item: Some(item),
            button: MouseButton::Left,
            ctrl: false,
            shift: false,
            double: false,
        });
        vm.apply(RundownAction::MouseRelease {
            tab,
            item: Some(item),
            button: MouseButton::Left,
            ctrl: false,
            shift: false,
        });
        assert!(!vm.clones_due);
        vm.pump(&host);
        assert_eq!(
            vm.rows_generation(),
            generation,
            "a click built the rows again"
        );
        let shown = &vm.view().panes[0].tabs[0];
        assert_eq!(shown.selected, [item]);
        assert_eq!(shown.current, Some(item));
    }

    #[test]
    fn a_frame_in_which_nothing_happened_builds_nothing() {
        let mut vm = vm_with(&["Intro", "Logo"]);
        let config = crate::config::Config::schema_defaults();
        let host = crate::rundown_host::IdleRundownHost { config: &config };
        vm.pump(&host);
        let built = vm.built_at;
        assert!(!vm.clones_due);
        vm.pump(&host);
        vm.pump(&host);
        assert_eq!(vm.built_at, built, "the view was built again at rest");

        // An edit is seen in the same call, and the clones in the next pump.
        add(&mut vm, &["Jingle"]);
        assert_ne!(vm.built_at, built);
        assert!(vm.clones_due);
        assert_eq!(labels_of(&vm, 0, 0), ["Intro", "Logo", "Jingle"]);
        vm.pump(&host);
        assert!(!vm.clones_due);

        // A rundown changed behind the model's back is still noticed.
        let built = vm.built_at;
        let tab = vm.active_tab().unwrap();
        vm.rundown_of_mut(tab).unwrap().remove_all_items();
        vm.pump(&host);
        assert_ne!(vm.built_at, built);
        assert!(labels_of(&vm, 0, 0).is_empty());
    }

    #[test]
    fn split_view_shows_two_panes_and_the_focused_one_is_active() {
        let mut vm = vm_with(&["Intro"]);
        vm.handle_event(&Event::from(caspar_core::events::NewRundownEvent));
        add(&mut vm, &["Weather"]);
        menu(&mut vm, MenuCommand::SplitHorizontal);
        let view = vm.view();
        assert_eq!(view.split, Some(SplitOrientation::Horizontal));
        assert_eq!(view.panes.len(), 2);
        let all: usize = view.panes.iter().map(|p| p.tabs.len()).sum();
        assert_eq!(all, 2, "the split moves a tab, it does not add one");

        // Focus follows the pane the operator works in.
        vm.apply(RundownAction::FocusPane(1));
        assert_eq!(vm.view().focused_pane, 1);
        let active = vm.active_tab().unwrap();
        assert_eq!(
            vm.workspace().pane_tabs(PaneId::Secondary).first(),
            Some(&active)
        );
        vm.apply(RundownAction::FocusPane(0));
        assert_eq!(vm.view().focused_pane, 0);

        // Closing the split brings every tab back to one pane, one active.
        vm.apply(RundownAction::FocusPane(1));
        menu(&mut vm, MenuCommand::CloseSplit);
        let view = vm.view();
        assert_eq!(view.split, None);
        assert_eq!(view.panes.len(), 1);
        assert_eq!(view.panes[0].tabs.len(), 2);
        let active: Vec<_> = vm.workspace().tabs().filter(|t| t.is_active()).collect();
        assert_eq!(active.len(), 1);
    }

    // ----- item 174: tabs in the window against RundownWidget -----

    fn new_tab(vm: &mut CoreRundownVm) -> TabId {
        vm.handle_event(&Event::from(caspar_core::events::NewRundownEvent));
        vm.active_tab().unwrap()
    }

    #[test]
    fn a_search_hit_in_a_closed_tab_never_lands_in_another_rundown() {
        use caspar_panel_rundown::search::SearchState;
        let mut vm = vm_with(&["Intro"]);
        let second = new_tab(&mut vm);
        add(&mut vm, &["Weather"]);
        let third = new_tab(&mut vm);
        add(&mut vm, &["Weather close"]);

        let mut search = SearchState {
            text: "weather".into(),
            ..SearchState::default()
        };
        let hit = search.update(&vm.view().panes).unwrap();
        assert_eq!(hit.tab, ViewTab(second.0));

        // The tab with the first hit closes: the third slides into its
        // index. Enter on the stale hit must not select in the third.
        vm.apply(RundownAction::CloseTab { pane: 0, index: 1 });
        for request in vm.take_file_requests() {
            if let FileRequest::Close { tab } = request {
                vm.finish_close(tab);
            }
        }
        vm.settle();
        vm.apply(RundownAction::SelectTab { pane: 0, index: 0 });
        vm.rundown_of_mut(third).unwrap().set_current(None);
        let front = vm.active_tab();
        assert_ne!(front, Some(third));
        let before = vm.rundown_of(third).unwrap().current();
        search.next();
        let stale = search.next().unwrap();
        assert_eq!(stale.tab, ViewTab(second.0));
        vm.apply(RundownAction::Reveal {
            pane: stale.pane,
            tab: stale.tab,
            item: stale.item,
            select: Default::default(),
        });
        assert_eq!(vm.active_tab(), front, "the closed tab's hit is skipped");
        assert_eq!(vm.rundown_of(third).unwrap().current(), before);

        // The live hit still goes to its own tab.
        let live = search.next().unwrap();
        assert_eq!(live.tab, ViewTab(third.0));
        vm.apply(RundownAction::Reveal {
            pane: live.pane,
            tab: live.tab,
            item: live.item,
            select: Default::default(),
        });
        assert_eq!(vm.active_tab(), Some(third));
    }

    #[test]
    fn ctrl_brackets_cycle_the_focused_panes_tabs_and_wrap() {
        let mut vm = vm_with(&["Intro"]);
        let first = vm.active_tab().unwrap();
        let second = new_tab(&mut vm);
        let third = new_tab(&mut vm);
        assert_eq!(vm.active_tab(), Some(third));
        vm.cycle_tab(true);
        assert_eq!(vm.active_tab(), Some(first), "Ctrl+] wraps to the first");
        vm.cycle_tab(false);
        assert_eq!(vm.active_tab(), Some(third), "Ctrl+[ wraps to the last");
        vm.cycle_tab(false);
        assert_eq!(vm.active_tab(), Some(second));
        assert_eq!(vm.view().panes[0].current, 1);

        // Split: only the focused pane's tabs take part.
        menu(&mut vm, MenuCommand::SplitHorizontal);
        let secondary = vm.workspace().pane_tabs(PaneId::Secondary).to_vec();
        assert_eq!(secondary, [third], "the tab right of the current one");
        vm.apply(RundownAction::FocusPane(1));
        vm.cycle_tab(true);
        assert_eq!(vm.active_tab(), Some(third), "one tab: nothing to cycle");
    }

    #[test]
    fn close_rundown_on_a_panes_only_tab_closes_the_split() {
        let mut vm = vm_with(&["Intro"]);
        let second = new_tab(&mut vm);
        menu(&mut vm, MenuCommand::SplitVertical);
        vm.apply(RundownAction::FocusPane(1));
        assert_eq!(vm.active_tab(), Some(second));

        assert!(vm.close_split_instead());
        assert_eq!(vm.view().split, None);
        assert_eq!(vm.tab_ids().len(), 2, "the rundown stays open");
        assert!(vm.take_file_requests().is_empty());

        // Without a split it is the file host's close.
        assert!(!vm.close_split_instead());
        let mut one = vm_with(&["Intro"]);
        assert!(!one.close_split_instead(), "one tab in all");
    }

    /// On X11 the copied text must still be there for the next paste after
    /// the copy's own handle is gone. Runs only where there is a display
    /// (`xvfb-run cargo test -p caspar-ui shell_clipboard`).
    #[test]
    fn shell_clipboard_keeps_serving_what_it_copied() {
        let _one_at_a_time = SYSTEM_CLIPBOARD.lock();
        let no_display =
            std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none();
        if cfg!(target_os = "linux") && no_display {
            return;
        }
        let mut copier = ShellClipboard::default();
        copier.set_text("<items></items>");
        // Another handle, as a paste in another part of the client (or in
        // the C++ client) asks the system and not this one's memory.
        let reader = ShellClipboard::default();
        if reader.with_system(|_| Ok(())).is_none() {
            return; // No clipboard here at all.
        }
        assert_eq!(reader.text(), "<items></items>");
    }

    /// Tests that use the machine's clipboard take turns.
    static SYSTEM_CLIPBOARD: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// The Qt clipboard tool (`oracle/clipboard/build.sh`), when the test
    /// runs where it was built and there is a display.
    fn qt_clipboard() -> Option<std::path::PathBuf> {
        let tool = std::env::var_os("CASPAR_QT_CLIPBOARD")?;
        let display =
            std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some();
        display.then(|| tool.into())
    }

    /// Qt sets `text` and keeps serving it; returns the running tool.
    fn qt_sets(tool: &std::path::Path, text: &str) -> std::process::Child {
        use std::io::BufRead;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("copy.txt");
        std::fs::write(&file, text).unwrap();
        let mut child = std::process::Command::new(tool)
            .arg("set")
            .arg(&file)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        std::io::BufReader::new(child.stdout.as_mut().unwrap())
            .read_line(&mut line)
            .unwrap();
        assert_eq!(line, "ready\n");
        child
    }

    #[allow(
        clippy::disallowed_methods,
        reason = "test: the Qt clipboard tool exits at once"
    )]
    fn qt_gets(tool: &std::path::Path) -> String {
        let out = std::process::Command::new(tool)
            .arg("get")
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap()
    }

    /// Item 281: rundown rows copied in the C++ client (`QClipboard::setText`)
    /// paste in this one, and rows copied here paste there, through the real
    /// system clipboard. `xvfb-run` with `CASPAR_QT_CLIPBOARD` set to the
    /// tool from `oracle/clipboard/build.sh` (the `clipboard` CI job).
    #[allow(
        clippy::disallowed_methods,
        reason = "test: the Qt clipboard tool exits at once"
    )]
    #[test]
    fn rows_cross_the_system_clipboard_to_qt_and_back() {
        let _one_at_a_time = SYSTEM_CLIPBOARD.lock();
        let Some(tool) = qt_clipboard() else {
            return;
        };
        // Copied here: Qt reads exactly the rundown XML the copy made.
        let mut vm = CoreRundownVm::default();
        add(&mut vm, &["Café «Intro»", "Lower third"]);
        select(&mut vm, "Café «Intro»");
        key(&mut vm, KeyCommand::Copy);
        let copied = ShellClipboard::default().text();
        assert!(copied.contains("Café «Intro»"), "{copied}");
        assert_eq!(qt_gets(&tool), copied);

        // Copied in Qt: the paste here makes the rows.
        let mut qt = qt_sets(&tool, &copied.replace("Café «Intro»", "From Qt"));
        select(&mut vm, "Lower third");
        key(&mut vm, KeyCommand::Paste);
        let _ = qt.kill();
        let _ = qt.wait();
        let labels = labels_of(&vm, 0, 0);
        assert!(labels.contains(&"From Qt".to_string()), "{labels:?}");

        // Plain text with every kind of line end and a tab survives as Qt
        // gives it (`QClipboard::text()`).
        let text = "<items>\n\t<item>x</item>\r\n</items>\n";
        let mut qt = qt_sets(&tool, text);
        let reader = ShellClipboard::default();
        let read = reader.text();
        let _ = qt.kill();
        let _ = qt.wait();
        assert_eq!(read, text);
        let mut copier = ShellClipboard::default();
        copier.set_text(text);
        assert_eq!(qt_gets(&tool), text);
    }

    #[test]
    fn a_tab_dropped_on_the_other_pane_moves_and_takes_the_focus() {
        let mut vm = vm_with(&["Intro"]);
        let first = vm.active_tab().unwrap();
        new_tab(&mut vm);
        let third = new_tab(&mut vm);
        vm.apply(RundownAction::SelectTab { pane: 0, index: 0 });
        menu(&mut vm, MenuCommand::SplitHorizontal);
        // Primary: first, third; secondary: the second.
        assert_eq!(vm.workspace().pane_tabs(PaneId::Primary), [first, third]);

        vm.apply(RundownAction::DropTabOnOtherPane { pane: 0, index: 1 });
        assert_eq!(vm.workspace().pane_tabs(PaneId::Primary), [first]);
        assert_eq!(
            vm.workspace().pane_tabs(PaneId::Secondary).last(),
            Some(&third)
        );
        assert_eq!(vm.view().focused_pane, 1);
        assert_eq!(vm.active_tab(), Some(third));

        // The last tab of a pane dropped across: the split closes once the
        // drag is over, with every tab in one pane.
        vm.apply(RundownAction::DropTabOnOtherPane { pane: 0, index: 0 });
        assert_eq!(vm.view().split, None);
        assert_eq!(vm.view().panes[0].tabs.len(), 3);
    }

    #[test]
    fn the_dropdown_menu_follows_the_tab_limit_and_repository_rundowns() {
        use caspar_common::global::rundown::MAX_NUMBER_OF_RUNDONWS;
        let mut vm = vm_with(&["Intro"]);
        assert_eq!(vm.view().menu, DropdownEnabled::default());
        for _ in 1..MAX_NUMBER_OF_RUNDONWS {
            new_tab(&mut vm);
        }
        let menu = vm.view().menu;
        assert!(!menu.new_rundown && !menu.open_rundown && !menu.open_from_repository);
        vm.apply(RundownAction::CloseTab { pane: 0, index: 0 });
        for request in vm.take_file_requests() {
            if let FileRequest::Close { tab } = request {
                vm.finish_close(tab);
            }
        }
        vm.settle();
        assert!(vm.view().menu.new_rundown, "a tab fewer: New is back");

        vm.handle_event(&Event::from(
            caspar_core::events::RepositoryRundownEvent::new(true),
        ));
        let menu = vm.view().menu;
        assert!(!menu.save && !menu.save_as && !menu.allow_remote_triggering);
        assert!(menu.insert_repository_changes);
    }

    #[test]
    fn a_frame_builds_only_the_rows_of_tabs_that_changed() {
        let config = crate::config::Config::schema_defaults();
        let mut vm = vm_with(&["Intro", "Logo"]);
        let first = vm.active_tab().unwrap();
        vm.handle_event(&Event::from(caspar_core::events::NewRundownEvent));
        add(&mut vm, &["Weather"]);
        let rows_of = |vm: &CoreRundownVm, tab: usize| vm.view().panes[0].tabs[tab].items.as_ptr();
        let (hidden, shown) = (rows_of(&vm, 0), rows_of(&vm, 1));

        // Frames and selections leave every tab's rows as they were built.
        vm.pump(&IdleRundownHost { config: &config });
        let weather = view_id(&vm, "Weather");
        vm.apply(RundownAction::Select {
            tab: view_tab(&vm),
            item: weather,
            toggle: false,
            extend: false,
        });
        vm.pump(&IdleRundownHost { config: &config });
        assert_eq!(rows_of(&vm, 0), hidden);
        assert_eq!(rows_of(&vm, 1), shown);
        assert_eq!(vm.view().panes[0].tabs[1].current, Some(weather));

        // A tab changed from outside is built again, the other is not.
        let rundown = vm.rundown_of_mut(first).unwrap();
        let intro = rundown.tree().top_level()[0];
        rundown.tree_mut().node_mut(intro).item.label = "Opening".into();
        vm.refresh();
        assert_eq!(labels_of(&vm, 0, 0), ["Opening", "Logo"]);
        assert_eq!(rows_of(&vm, 1), shown);
    }

    #[test]
    fn rows_dragged_to_another_tab_move_there() {
        let mut vm = vm_with(&["Intro", "Logo", "Jingle"]);
        let first = view_tab(&vm);
        let logo = view_id(&vm, "Logo");
        vm.handle_event(&Event::from(caspar_core::events::NewRundownEvent));
        add(&mut vm, &["Weather"]);
        let second = view_tab(&vm);
        let weather = view_id(&vm, "Weather");

        vm.apply(RundownAction::Drop {
            tab: second,
            payload: DragPayload::RundownItems {
                source: first,
                items: vec![logo],
                linked_clone: false,
            },
            anchor: Some(weather),
            place: caspar_common::drop_rules::Place::After,
        });
        assert_eq!(labels_of(&vm, 0, 0), ["Intro", "Jingle"]);
        assert_eq!(labels_of(&vm, 0, 1), ["Weather", "Logo"]);
    }

    // ----- between rundowns (item 201) -----

    /// The labels of one tab's rundown, top level and group children in
    /// order.
    fn labels_in(vm: &CoreRundownVm, tab: TabId) -> Vec<String> {
        let r = vm.rundown_of(tab).unwrap();
        r.tree()
            .all()
            .into_iter()
            .map(|id| r.tree().item(id).label.clone())
            .collect()
    }

    fn view_id_in(vm: &CoreRundownVm, tab: TabId, label: &str) -> ViewId {
        let r = vm.rundown_of(tab).unwrap();
        let id = r
            .tree()
            .all()
            .into_iter()
            .find(|&id| r.tree().item(id).label == label)
            .unwrap_or_else(|| panic!("no row {label}"));
        ViewId(id.raw())
    }

    fn drag_rows(
        vm: &mut CoreRundownVm,
        from: TabId,
        rows: &[&str],
        to: TabId,
        anchor: Option<&str>,
        linked_clone: bool,
    ) {
        let items = rows.iter().map(|l| view_id_in(vm, from, l)).collect();
        let anchor = anchor.map(|l| view_id_in(vm, to, l));
        vm.apply(RundownAction::Drop {
            tab: ViewTab(to.0),
            payload: DragPayload::RundownItems {
                source: ViewTab(from.0),
                items,
                linked_clone,
            },
            anchor,
            place: DropPlace::After,
        });
    }

    fn undo_text(vm: &CoreRundownVm, tab: TabId) -> Option<String> {
        vm.rundown_of(tab)
            .unwrap()
            .undo_stack()
            .undo_text()
            .map(str::to_string)
    }

    /// Two rundowns side by side: "Intro, Logo, Jingle" in the primary
    /// pane and "Weather" in the secondary one, the primary focused.
    fn split_with_two() -> (CoreRundownVm, TabId, TabId) {
        let mut vm = vm_with(&["Intro", "Logo", "Jingle"]);
        let first = vm.active_tab().unwrap();
        let second = new_tab(&mut vm);
        add(&mut vm, &["Weather"]);
        vm.apply(RundownAction::SelectTab { pane: 0, index: 0 });
        menu(&mut vm, MenuCommand::SplitHorizontal);
        assert_eq!(vm.workspace().pane_tabs(PaneId::Secondary), [second]);
        vm.apply(RundownAction::FocusPane(0));
        (vm, first, second)
    }

    #[test]
    fn rows_dragged_to_the_other_pane_are_one_undo_step_in_each_rundown() {
        let (mut vm, first, second) = split_with_two();
        drag_rows(
            &mut vm,
            first,
            &["Logo", "Jingle"],
            second,
            Some("Weather"),
            false,
        );
        assert_eq!(labels_in(&vm, first), ["Intro"]);
        assert_eq!(labels_in(&vm, second), ["Weather", "Logo", "Jingle"]);
        assert_eq!(undo_text(&vm, first).as_deref(), Some("Drag & Drop"));
        assert_eq!(undo_text(&vm, second).as_deref(), Some("Drag & Drop"));

        // Each history takes back its own half.
        assert!(vm.rundown_of_mut(second).unwrap().undo());
        vm.settle();
        assert_eq!(labels_in(&vm, second), ["Weather"]);
        assert!(vm.rundown_of_mut(first).unwrap().undo());
        vm.settle();
        assert_eq!(labels_in(&vm, first), ["Intro", "Logo", "Jingle"]);
    }

    #[test]
    fn a_locked_rundown_gives_copies_and_refuses_drops() {
        let (mut vm, first, second) = split_with_two();
        vm.rundown_of_mut(first).unwrap().set_locked(true);
        vm.settle();
        let steps = vm.rundown_of(first).unwrap().undo_stack().count();
        drag_rows(&mut vm, first, &["Logo"], second, Some("Weather"), false);
        assert_eq!(labels_in(&vm, first), ["Intro", "Logo", "Jingle"]);
        assert_eq!(labels_in(&vm, second), ["Weather", "Logo"]);
        assert_eq!(
            vm.rundown_of(first).unwrap().undo_stack().count(),
            steps,
            "a locked source is not touched"
        );
        let notices: Vec<String> = vm.take_messages().into_iter().map(|m| m.text).collect();
        assert_eq!(notices, [caspar_common::drop_rules::copied_notice(true)]);

        // Dropped on the locked one: nothing lands, the operator is told why.
        drag_rows(&mut vm, second, &["Weather"], first, Some("Intro"), false);
        assert_eq!(labels_in(&vm, first), ["Intro", "Logo", "Jingle"]);
        assert_eq!(labels_in(&vm, second), ["Weather", "Logo"]);
        let notices: Vec<String> = vm.take_messages().into_iter().map(|m| m.text).collect();
        assert_eq!(
            notices,
            [caspar_common::drop_rules::refusal_reason(true, false, true)]
        );
    }

    #[test]
    fn ctrl_dragged_rows_land_in_the_other_rundown_as_linked_clones() {
        let (mut vm, first, second) = split_with_two();
        drag_rows(&mut vm, first, &["Logo"], second, Some("Weather"), true);
        assert_eq!(labels_in(&vm, first), ["Intro", "Logo", "Jingle"]);
        assert_eq!(labels_in(&vm, second), ["Weather", "Logo"]);
        let group_of = |vm: &CoreRundownVm, tab: TabId| {
            let r = vm.rundown_of(tab).unwrap();
            let id = r
                .tree()
                .all()
                .into_iter()
                .find(|&id| r.tree().item(id).label == "Logo")
                .unwrap();
            r.tree().item(id).command.clone_group_id().to_string()
        };
        let group = group_of(&vm, first);
        assert!(!group.is_empty());
        assert_eq!(group_of(&vm, second), group);
        // One step, in the rundown the clones landed in.
        assert_eq!(undo_text(&vm, second).as_deref(), Some("Drag & Drop"));
    }

    #[test]
    fn a_preset_dropped_from_the_library_is_one_undo_step_at_the_drop() {
        let mut vm = vm_with(&["Intro", "Outro"]);
        let tab = vm.active_tab().unwrap();
        // The preset: two rows copied from another rundown.
        let mut other = CoreRundownVm::in_memory();
        add(&mut other, &["Lower third", "Bug"]);
        let xml = other.edit(|r| {
            let all = r.tree().top_level().to_vec();
            r.select(Some(all[0]), &all);
            r.copy_xml()
        });
        let row = caspar_panel_library::rows::Row {
            cols: vec!["Show open".into(), "7".into(), xml],
            icon: "",
            tooltip: None,
        };
        let drag = caspar_panel_library::drag::preset_item(&row);
        let before = vm.rundown().undo_stack().count();
        vm.apply(RundownAction::Drop {
            tab: ViewTab(tab.0),
            payload: DragPayload::LibraryItem(drag.data),
            anchor: Some(view_id_in(&vm, tab, "Intro")),
            place: DropPlace::After,
        });
        assert_eq!(
            labels_in(&vm, tab),
            ["Intro", "Lower third", "Bug", "Outro"]
        );
        assert_eq!(vm.rundown().undo_stack().count(), before + 1);
        assert_eq!(undo_text(&vm, tab).as_deref(), Some("Drag & Drop"));
        assert!(crate::host::undo::undo(&mut vm));
        assert_eq!(labels_in(&vm, tab), ["Intro", "Outro"]);
    }

    #[test]
    fn library_rows_dropped_on_a_rundown_are_one_undo_step() {
        let mut vm = vm_with(&["Intro"]);
        let tab = vm.active_tab().unwrap();
        let rows: Vec<caspar_panel_library::rows::Row> = ["AMB", "CG1080i50"]
            .iter()
            .map(|name| caspar_panel_library::rows::Row {
                // Name, id, label, device, type, thumbnail, timecode.
                cols: vec![
                    name.to_string(),
                    "1".into(),
                    name.to_string(),
                    "Studio".into(),
                    "MOVIE".into(),
                    "0".into(),
                    String::new(),
                ],
                icon: "",
                tooltip: None,
            })
            .collect();
        let refs: Vec<&caspar_panel_library::rows::Row> = rows.iter().collect();
        let drag = caspar_panel_library::drag::library_items("treeWidgetVideo", &refs);
        vm.apply(RundownAction::Drop {
            tab: ViewTab(tab.0),
            payload: DragPayload::LibraryItem(drag.data),
            anchor: Some(view_id_in(&vm, tab, "Intro")),
            place: DropPlace::After,
        });
        assert_eq!(labels_in(&vm, tab), ["Intro", "AMB", "CG1080i50"]);
        assert_eq!(undo_text(&vm, tab).as_deref(), Some("Drag & Drop"));
        assert!(crate::host::undo::undo(&mut vm));
        assert_eq!(labels_in(&vm, tab), ["Intro"]);
    }

    #[test]
    fn moved_tabs_keep_their_rows_and_histories() {
        let mut vm = vm_with(&["Intro"]);
        let first = vm.active_tab().unwrap();
        let second = new_tab(&mut vm);
        add(&mut vm, &["Weather"]);
        let third = new_tab(&mut vm);
        add(&mut vm, &["Sport"]);
        vm.apply(RundownAction::MoveTab {
            pane: 0,
            from: 2,
            to: 0,
        });
        assert_eq!(
            vm.workspace().pane_tabs(PaneId::Primary),
            [third, first, second]
        );
        assert_eq!(labels_in(&vm, third), ["Sport"]);
        assert_eq!(labels_of(&vm, 0, 0), ["Sport"]);

        vm.apply(RundownAction::SelectTab { pane: 0, index: 1 });
        menu(&mut vm, MenuCommand::SplitHorizontal);
        vm.apply(RundownAction::FocusPane(0));
        vm.apply(RundownAction::MoveTabToOtherPane { pane: 0, index: 0 });
        assert!(vm.workspace().pane_tabs(PaneId::Secondary).contains(&third));
        assert_eq!(labels_in(&vm, third), ["Sport"]);
        // The rows it had before the move are still undoable after it.
        assert!(vm.rundown_of(third).unwrap().undo_stack().can_undo());
    }

    #[test]
    fn edit_undo_follows_the_undo_groups_active_stack() {
        let (mut vm, first, second) = split_with_two();
        drag_rows(&mut vm, first, &["Logo"], second, Some("Weather"), false);
        // The primary pane is focused: Edit > Undo is its history.
        assert_eq!(vm.undo_tab(), Some(first));
        let state = crate::host::undo::window_menu_state(&vm);
        assert_eq!(state[0].2, "Undo Drag & Drop");
        assert!(crate::host::undo::undo(&mut vm));
        assert_eq!(labels_in(&vm, first), ["Intro", "Logo", "Jingle"]);
        assert_eq!(labels_in(&vm, second), ["Weather", "Logo"]);

        // A click in the other pane hands it the undo actions.
        vm.apply(RundownAction::FocusPane(1));
        assert_eq!(vm.undo_tab(), Some(second));
        assert!(crate::host::undo::undo(&mut vm));
        assert_eq!(labels_in(&vm, second), ["Weather"]);

        // A rundown made for the other pane takes the undo group even though
        // the focus stays where it was (`connectRundownTreeSignals`).
        let mut vm = vm_with(&["Intro"]);
        let only = vm.active_tab().unwrap();
        menu(&mut vm, MenuCommand::SplitHorizontal);
        let made = vm.workspace().pane_tabs(PaneId::Secondary)[0];
        assert_ne!(made, only);
        assert_eq!(vm.undo_tab(), Some(made));
        assert!(!crate::host::undo::undo(&mut vm));
        assert_eq!(labels_in(&vm, only), ["Intro"]);
    }

    #[test]
    fn a_tabs_close_button_asks_the_file_host_first() {
        let mut vm = vm_with(&["Intro"]);
        vm.handle_event(&Event::from(caspar_core::events::NewRundownEvent));
        let second = vm.active_tab().unwrap();
        vm.take_file_requests();
        vm.apply(RundownAction::CloseTab { pane: 0, index: 1 });
        assert_eq!(
            vm.take_file_requests(),
            [FileRequest::Close { tab: second }]
        );
        assert_eq!(vm.tab_ids().len(), 2, "nothing closes before the answer");
        vm.finish_close(second);
        assert_eq!(vm.tab_ids().len(), 1);
        assert_eq!(vm.take_closed(), [second]);
        assert_eq!(labels_of(&vm, 0, 0), ["Intro"]);
    }

    #[derive(Default)]
    struct Presets(Vec<(String, String)>);

    impl PresetStore for Presets {
        fn insert_preset(&mut self, name: &str, value: &str) {
            self.0.push((name.to_string(), value.to_string()));
        }
    }

    #[test]
    fn tools_add_uses_the_original_labels_and_pairs_gateways() {
        let mut vm = vm_with(&[]);
        let tab = view_tab(&vm);
        for kind in ["SEPARATOR", "BLENDMODE", "NOSUCHTYPE"] {
            vm.apply(RundownAction::ContextMenu {
                tab,
                command: ContextCommand::AddItem(kind),
            });
        }
        // The original's separator has an empty label; an unknown type
        // adds nothing.
        assert_eq!(labels_of(&vm, 0, 0), ["", "Blend Mode"]);
        vm.apply(RundownAction::ContextMenu {
            tab,
            command: ContextCommand::AddItem("AUTOPLAYGATEWAY"),
        });
        assert_eq!(labels_of(&vm, 0, 0).len(), 4, "{:?}", labels_of(&vm, 0, 0));
    }

    /// `insertRundownItem` behind the Add menu sets the Library panel's
    /// channel/layer selectors on the new row (item 216), as a Library
    /// double click does; a gateway pair keeps its defaults.
    #[test]
    fn the_add_menu_uses_the_librarys_channel_and_layer() {
        let mut vm = vm_with(&["a"]);
        vm.set_library_drop(3, 40);
        select(&mut vm, "a");
        let tab = view_tab(&vm);
        vm.apply(RundownAction::ContextMenu {
            tab,
            command: ContextCommand::AddItem("BLENDMODE"),
        });
        assert_eq!(labels_of(&vm, 0, 0), ["a", "Blend Mode"]);
        let r = vm.rundown();
        let row = r.current().unwrap();
        let base = r.tree().item(row).command.base();
        assert_eq!((base.base_channel(), base.videolayer()), (3, 40));
        assert_eq!(r.undo_stack().undo_text(), Some("Add Item"));

        vm.apply(RundownAction::ContextMenu {
            tab,
            command: ContextCommand::AddItem("AUTOPLAYGATEWAY"),
        });
        let r = vm.rundown();
        let exit = r.current().unwrap();
        let base = r.tree().item(exit).command.base();
        assert_ne!((base.base_channel(), base.videolayer()), (3, 40));
    }

    #[test]
    fn save_as_preset_stores_the_selected_rows_and_a_preset_comes_back_as_rows() {
        let mut vm = vm_with(&["Intro", "Logo"]);
        select(&mut vm, "Logo");
        let tab = view_tab(&vm);
        vm.apply(RundownAction::ContextMenu {
            tab,
            command: ContextCommand::SaveAsPreset,
        });
        assert_eq!(vm.take_preset_dialog(), vm.active_tab());
        let mut presets = Presets::default();
        vm.take_fired();
        vm.finish_save_as_preset("Bug", &mut presets);
        assert_eq!(presets.0.len(), 1);
        assert_eq!(presets.0[0].0, "Bug");
        assert!(presets.0[0].1.contains("<label>Logo</label>"));
        assert!(vm
            .take_fired()
            .iter()
            .any(|e| matches!(e, Event::PresetChanged(_))));

        // The Library adds a preset to the rundown in front.
        select(&mut vm, "Intro");
        vm.handle_event(&Event::from(caspar_core::events::AddPresetItemEvent::new(
            &presets.0[0].1,
        )));
        assert_eq!(labels_of(&vm, 0, 0), ["Intro", "Logo", "Logo"]);
    }

    #[test]
    fn file_save_as_preset_asks_the_active_tab() {
        let mut vm = vm_with(&["Intro"]);
        select(&mut vm, "Intro");
        crate::host::presets::save_as_preset(&mut vm);
        assert_eq!(vm.take_preset_dialog(), vm.active_tab());
    }

    /// `AddRudnownItemEvent` from the Library: below the current row of the
    /// active tab, on the Library's CH/L, one "Add Item" step.
    #[test]
    fn a_library_double_click_adds_a_row_below_the_current_one() {
        let mut vm = vm_with(&["a", "b"]);
        vm.set_library_drop(3, 40);
        select(&mut vm, "a");
        let model = caspar_panel_library::LibraryModel::new(0, "clip", "clip", "", "MOVIE", 0, "");
        vm.handle_event(&caspar_core::events::AddRundownItemEvent::new(model).into());
        assert_eq!(labels_of(&vm, 0, 0), ["a", "clip", "b"]);
        let r = vm.rundown();
        let clip = r.current().unwrap();
        let base = r.tree().item(clip).command.base();
        assert_eq!((base.base_channel(), base.videolayer()), (3, 40));
        assert_eq!(r.undo_stack().undo_text(), Some("Add Item"));
        // `treeWidgetRundown->setFocus()`: F2 plays the new row next
        // (the keyboard-only show, work item 358).
        let active = vm.active_tab();
        assert!(active.is_some());
        assert_eq!(vm.take_focus(), active);
    }

    /// `RundownItemFactory`: the movie widget puts the Library item's name
    /// into its command, keeps its timecode and freezes on load when
    /// `UseFreezeOnLoad` says so (oracle/clone_factory found the window's
    /// rows without them).
    #[test]
    fn a_library_movie_takes_its_name_timecode_and_freeze_on_load() {
        let mut vm = vm_with(&["a"]);
        vm.set_factory_settings(FactorySettings {
            use_freeze_on_load: true,
        });
        select(&mut vm, "a");
        let model = caspar_panel_library::LibraryModel::new(
            0,
            "Clip",
            "CLIP/AMB",
            "Studio A",
            "MOVIE",
            0,
            "00:00:10:00",
        );
        vm.add_library_item(&model);
        let r = vm.rundown();
        let row = r.tree().item(r.current().unwrap());
        assert_eq!(row.timecode, "00:00:10:00");
        let Cmd::Movie(movie) = &row.command else {
            panic!("not a movie");
        };
        assert_eq!(movie.video_name(), "CLIP/AMB");
        assert!(movie.freeze_on_load());
    }

    #[test]
    fn a_library_gateway_adds_its_entrance_and_first_exit_and_unknown_types_nothing() {
        let mut vm = vm_with(&["a"]);
        for (label, kind) in [("Gateway", "FOCUSGATEWAY"), ("x", "NOSUCHTYPE")] {
            let model = caspar_panel_library::LibraryModel::new(0, label, label, "", kind, 0, "");
            vm.add_library_item(&model);
        }
        assert_eq!(labels_of(&vm, 0, 0).len(), 3);
    }

    #[test]
    fn stored_data_dropped_on_a_template_row_goes_to_the_inspector() {
        let mut vm = vm_with(&["a"]);
        let tab = view_tab(&vm);
        vm.apply(RundownAction::AddTemplateData {
            tab,
            value: "weather".into(),
        });
        assert_eq!(vm.take_template_data(), ["weather"]);
        assert!(vm.take_messages().is_empty(), "no longer a 'waits' message");
    }

    // difference: ui/settings-start-fullscreen
    #[test]
    fn the_rundown_menus_file_entries_are_the_windows() {
        let mut vm = vm_with(&["Intro"]);
        vm.set_recent(vec!["/shows/a.xml".into(), "/shows/b.xml".into()]);
        for (entry, command) in [
            (MenuCommand::Open, crate::menu::Command::OpenRundown),
            (MenuCommand::Save, crate::menu::Command::Save),
            (MenuCommand::SaveAs, crate::menu::Command::SaveAs),
            (MenuCommand::Reload, crate::menu::Command::ReloadRundown),
            (MenuCommand::Close, crate::menu::Command::CloseRundown),
            (
                MenuCommand::ClearRecent,
                crate::menu::Command::ClearOpenRecent,
            ),
        ] {
            menu(&mut vm, entry);
            assert_eq!(vm.take_shell_commands(), [command]);
        }
        assert!(vm.take_file_requests().is_empty());
        assert_eq!(vm.tab_ids().len(), 1);
    }

    /// Deep review of #148, finding 5: Open Recent in the rundown's own menu
    /// hands the window the path itself, never an index into the File
    /// menu's list (which may be an older or another list), whether or not
    /// the path is in the list this menu showed.
    #[test]
    fn open_recent_in_the_rundown_menu_hands_over_the_path() {
        let mut vm = CoreRundownVm::in_memory();
        vm.set_recent(vec!["/shows/a.xml".into(), "/shows/b.xml".into()]);
        menu(&mut vm, MenuCommand::OpenRecent("/shows/b.xml".into()));
        menu(&mut vm, MenuCommand::OpenRecent("/elsewhere/c.xml".into()));
        assert_eq!(vm.take_recent_opens(), ["/shows/b.xml", "/elsewhere/c.xml"]);
        assert!(vm.take_recent_opens().is_empty());
        assert!(vm.take_shell_commands().is_empty());
        assert_eq!(vm.tab_ids().len(), 1, "the file host opens it");
    }

    fn bank_of(vm: &CoreRundownVm, tab: usize, label: &str) -> i32 {
        vm.view().panes[0].tabs[tab]
            .walk()
            .into_iter()
            .find(|(i, _)| i.label == label)
            .map(|(i, _)| i.trigger_bank)
            .unwrap()
    }

    #[test]
    fn a_bank_hotkey_assigns_the_active_tabs_current_row_and_takes_it_from_another_tab() {
        let mut vm = vm_with(&["Intro"]);
        select(&mut vm, "Intro");
        vm.assign_bank(2);
        assert_eq!(bank_of(&vm, 0, "Intro"), 2);

        vm.handle_event(&Event::from(caspar_core::events::NewRundownEvent));
        add(&mut vm, &["Outro"]);
        select(&mut vm, "Outro");
        vm.assign_bank(2);
        assert_eq!(bank_of(&vm, 1, "Outro"), 2);
        assert_eq!(bank_of(&vm, 0, "Intro"), 0);

        // The same bank again gives it up.
        vm.assign_bank(2);
        assert_eq!(bank_of(&vm, 1, "Outro"), 0);
    }

    #[test]
    fn lock_and_compact_view_belong_to_the_tab() {
        let mut vm = vm_with(&["Intro"]);
        menu(&mut vm, MenuCommand::Lock(true));
        menu(&mut vm, MenuCommand::CompactView(true));
        vm.handle_event(&Event::from(caspar_core::events::NewRundownEvent));
        let tabs = &vm.view().panes[0].tabs;
        assert!(tabs[0].locked && tabs[0].compact_view);
        assert!(!tabs[1].locked);
        assert!(vm
            .workspace()
            .tab(vm.tab_ids()[0])
            .unwrap()
            .text()
            .starts_with('\u{1f512}'));
    }

    #[test]
    fn effects_come_out_with_their_tab_and_can_be_handed_back() {
        let mut vm = vm_with(&["Intro"]);
        let config = crate::config::Config::schema_defaults();
        vm.pump(&IdleRundownHost { config: &config });
        vm.take_effects();
        let tab = vm.active_tab().unwrap();
        let hello = Effect::Statusbar {
            message: "hello".to_string(),
            timeout_ms: 3000,
            error: false,
        };
        vm.push_effects(tab, vec![hello.clone()]);
        assert_eq!(vm.take_effects(), [(tab, hello)]);
        vm.request_playout((tab, None, PlayoutType::Play, ActionSource::KeyPress));
        assert_eq!(vm.take_playout().len(), 1);
        assert!(vm.take_playout().is_empty());
    }

    fn progress(time: f64) -> caspar_onair::MovieOscUpdate {
        // In point 2 s, 20 s play (out at 22 s), 25 fps.
        let window = caspar_common::clip_window::from(time, 60.0, 2.0, 20.0);
        caspar_onair::MovieOscUpdate {
            time,
            total_time: 60.0,
            clip: 2.0,
            total_clip: 20.0,
            frames_per_second: 25.0,
            elapsed: window.elapsed,
            remaining: window.remaining,
            length: window.length,
            looping: false,
            paused: false,
        }
    }

    fn playback(vm: &CoreRundownVm) -> Vec<Option<caspar_panel_rundown::model::Playback>> {
        vm.view().panes[0].tabs[0]
            .items
            .iter()
            .map(|row| row.playback.clone())
            .collect()
    }

    #[test]
    fn a_playing_clip_counts_down_unless_settings_say_up() {
        let mut vm = vm_with(&["A", "B"]);
        let tab = vm.active_tab().unwrap();
        let ids = vm.rundown().tree().all();
        // Settings > Count video progress down is on in a new database.
        vm.movie_progress(TabItem::new(tab, ids[1]), &progress(7.0), 1_000);
        let shown = playback(&vm);
        assert_eq!(shown[0], None);
        let b = shown[1].clone().expect("B plays");
        assert_eq!(b.time_text, "00:00:15:00", "time left");
        assert!((b.progress - 0.25).abs() < 0.01, "{}", b.progress);
        assert_eq!(b.length_seconds, 20.0);
        // ... and so is Disable in and out points.
        assert_eq!((b.in_text.as_str(), b.out_text.as_str()), ("", ""));

        let mut settings = vm.view().settings.clone();
        settings.reverse_osc_time = false;
        settings.disable_in_and_out_points = false;
        vm.set_settings(settings);
        // A display made before the change keeps its points setting, as
        // the original's row reads it once; a new one takes the new value.
        vm.movie_progress(TabItem::new(tab, ids[0]), &progress(7.0), 1_000);
        let a = playback(&vm)[0].clone().expect("A plays");
        assert_eq!(a.time_text, "00:00:05:00", "time played");
        assert_eq!(a.in_text, "00:00:02:00");
        assert_eq!(a.out_text, "00:00:22:00");
    }

    #[test]
    fn a_clip_whose_updates_stop_loses_its_time_display() {
        let mut vm = vm_with(&["A"]);
        let tab = vm.active_tab().unwrap();
        let id = vm.rundown().tree().all()[0];
        vm.movie_progress(TabItem::new(tab, id), &progress(3.0), 1_000);
        vm.tick_osc_times(1_400);
        assert!(playback(&vm)[0].is_some());
        assert!(vm.has_osc_times());
        // checkState, half a second after the first update, sees nothing new.
        vm.tick_osc_times(1_500);
        assert_eq!(playback(&vm)[0], None);
        assert!(!vm.has_osc_times());
    }

    // difference: panel-rundown/playing-clip-s-time-display
    #[test]
    fn a_stopped_clip_keeps_the_in_and_out_points_of_its_play() {
        let mut vm = vm_with(&["A"]);
        let tab = vm.active_tab().unwrap();
        let id = vm.rundown().tree().all()[0];
        let stopped =
            |vm: &CoreRundownVm| vm.view().panes[0].tabs[0].items[0].stopped_in_out.clone();
        assert_eq!(stopped(&vm), None, "never played");
        let mut settings = vm.view().settings.clone();
        settings.disable_in_and_out_points = false;
        vm.set_settings(settings);
        vm.movie_progress(TabItem::new(tab, id), &progress(7.0), 1_000);
        let played = playback(&vm)[0].clone().expect("A plays");
        // OscTimeWidget::reset puts the start time back and leaves the in
        // and out labels as setInOutTime wrote them.
        vm.tick_osc_times(1_500);
        assert_eq!(playback(&vm)[0], None);
        assert_eq!(stopped(&vm), Some((played.in_text, played.out_text)));
        // Rebuilt rows keep them too.
        vm.stale_all = true;
        vm.rebuild();
        assert!(stopped(&vm).is_some());
    }

    #[test]
    fn looping_movie_and_audio_rows_show_the_loop_overlay() {
        let mut vm = CoreRundownVm::in_memory();
        vm.edit(|r| {
            for (kind, looping) in [("MOVIE", true), ("AUDIO", true), ("MOVIE", false)] {
                let mut item = new_item(kind, kind, kind, "Studio").unwrap();
                if let Cmd::Movie(m) = &mut item.command {
                    m.set_loop(looping);
                } else if let Cmd::Audio(a) = &mut item.command {
                    a.set_loop(looping);
                }
                r.insert_item(item, Place::AfterCurrent);
            }
        });
        let looping: Vec<bool> = vm.view().panes[0].tabs[0]
            .items
            .iter()
            .map(|row| row.looping)
            .collect();
        assert_eq!(looping, [true, true, false]);
    }

    #[test]
    fn a_recorder_shows_its_time_alone_and_red_while_it_records() {
        let mut vm = vm_with(&["Rec"]);
        let tab = vm.active_tab().unwrap();
        let id = vm.rundown().tree().all()[0];
        // executePlay turns the display red before it shows anything.
        vm.set_recording(tab, id, true);
        assert_eq!(playback(&vm)[0], None, "hidden until the first time");
        assert!(!vm.has_osc_times(), "nothing to tick");
        let update = caspar_onair::RecorderOscUpdate {
            frames: 75,
            frames_per_second: 25.0,
        };
        vm.recorder_progress(tab, id, &update, 1_000);
        let shown = playback(&vm)[0].clone().expect("the recorder's time");
        assert!(shown.record_only && shown.recording);
        // 75 frames at 25 fps is three seconds (the original showed the
        // frame count as seconds, 00:01:15:00; decided fix in both clients).
        assert_eq!(shown.time_text, "00:00:03:00");
        assert_eq!((shown.in_text.as_str(), shown.progress), ("", 0.0));
        // No checkState: it stays long after the last update.
        vm.tick_osc_times(60_000);
        vm.set_recording(tab, id, false);
        let shown = playback(&vm)[0].clone().expect("still shown");
        assert!(!shown.recording);
        assert_eq!(shown.time_text, "00:00:03:00");
    }

    // difference: ui/audio-clip-time-lasts-between-sets
    #[test]
    fn an_audio_row_has_a_clip_time_only_while_it_plays_and_is_heard() {
        let mut vm = vm_with(&["Bed"]);
        let tab = vm.active_tab().unwrap();
        let id = vm.rundown().tree().all()[0];
        let audio = |vm: &CoreRundownVm| vm.view().panes[0].tabs[0].items[0].audio_time;
        vm.audio_progress(tab, id, &progress(7.0), false, false, 1_000);
        assert_eq!(audio(&vm), None, "clipTime: not playing");
        vm.audio_progress(tab, id, &progress(7.0), true, true, 1_000);
        assert_eq!(
            audio(&vm),
            Some(AudioTime {
                elapsed: 7.0,
                total: 60.0,
                paused: true
            })
        );
        assert_eq!(playback(&vm)[0], None, "an audio row shows no time");
        assert!(vm.has_osc_times());
        vm.tick_osc_times(1_400);
        assert!(audio(&vm).is_some());
        vm.tick_osc_times(1_500);
        assert_eq!(audio(&vm), None, "half a second without news");
        assert!(!vm.has_osc_times());
    }

    #[test]
    fn a_gateway_condition_is_looked_at_again_only_after_the_recheck() {
        use std::time::{Duration, Instant};
        let mut shown = HashMap::new();
        let vm = vm_with(&["Gateway"]);
        let key = TabItem::new(vm.active_tab().unwrap(), vm.rundown().tree().all()[0]);
        let t0 = Instant::now();
        let recheck = Duration::from_secs(30);
        let sig = || "Exit A\u{1f}Exit B\u{1e}Exit A\u{1e}true".to_string();
        assert_eq!(
            shown_exit(&mut shown, key, sig(), "Exit A".into(), t0, recheck),
            "Exit A"
        );
        // The time condition now picks B, but the timer has not fired.
        let later = t0 + Duration::from_secs(29);
        assert_eq!(
            shown_exit(&mut shown, key, sig(), "Exit B".into(), later, recheck),
            "Exit A"
        );
        let due = t0 + Duration::from_secs(30);
        assert_eq!(
            shown_exit(&mut shown, key, sig(), "Exit B".into(), due, recheck),
            "Exit B"
        );
        // A click on another exit rebuilds the buttons at once.
        let clicked = "Exit A\u{1f}Exit B\u{1e}Exit B\u{1e}true".to_string();
        let soon = due + Duration::from_secs(1);
        assert_eq!(
            shown_exit(&mut shown, key, clicked, "Exit A".into(), soon, recheck),
            "Exit A"
        );
    }
}
