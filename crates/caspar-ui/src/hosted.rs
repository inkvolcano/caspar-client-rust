//! The real panels the shell hosts, and what they ask of the shell.
//!
//! [`HostedPanels`] owns one instance of each ported panel (the
//! `caspar-panel-*` crates). [`ShellHost`] is the shell's side of the panels'
//! host traits: settings go to the configuration, preview and autostep mode
//! and the channel locks are the shell's own (and the device manager's, with a
//! database), and the server list comes from the running client's servers,
//! or none without a database.
//!
//! Panel crates that land later add a field here and an arm in
//! `panels::draw`; nothing else in the window needs to change.

// Item 321: a new variant of an event or effect enum must be handled or
// named as ignored here, never fall into a `_` arm.
#![deny(clippy::wildcard_enum_match_arm)]

use crate::color::ToColor32;
use std::collections::BTreeMap;

use caspar_core::events::{
    ChannelActivityEvent as ChannelActivity, DurationChangedEvent as DurationChanged,
    StatusbarEvent as Statusbar,
};
use caspar_core::{DeviceManagerEvent, Event, Subscription};

use crate::tab_item::TabItem;
use caspar_panel_library::mock::MockViewModel;
use caspar_panel_library::{DbViewModel, LibraryPanel};
use caspar_panel_rundown::RundownPanel;
use caspar_panel_status::activity::{ActivityHost, ActivityPanel, ActivitySettings};
use caspar_panel_status::clock::{ClockHost, ClockPanel, ClockSettings};
use caspar_panel_status::duration::Duration;
use caspar_panel_status::http_log::{HttpLog, HttpLogHost, HttpLogPanel};
use caspar_panel_status::performance::{PerformanceHost, PerformancePanel, SheetsKeyUsage};
use caspar_panel_status::server_status::ProcessControl;
use caspar_panel_status::server_status::{
    CacheStatus, RelayStatus, ServerInfo, ServerStatusHost, ServerStatusPanel, ServerStatusSettings,
};
use caspar_panel_status::status_bar::StatusBar;
use caspar_updater::process_control::Running;
use eframe::egui::Color32;

use crate::config::Config;
use crate::rundown_vm::CoreRundownVm;
use crate::services::Services;
use crate::shell::{Shell, StatusMessage};
use caspar_rundown_tabs::TabId;

/// The Library panel: on the database and the core's bus when the client
/// runs with a database, on in-memory data otherwise.
pub enum Library {
    /// On in-memory data.
    Mock(LibraryPanel<MockViewModel>),
    /// On the database and the core's bus.
    Db {
        /// The panel.
        panel: LibraryPanel<DbViewModel>,
        /// The core's events.
        bus: Subscription<Event>,
        /// The device manager's events.
        devices: Subscription<DeviceManagerEvent>,
        /// What the Library asks of the Inspector, from the bus. Rows and
        /// presets reach the rundown tabs through the window's own bus
        /// subscription (`CoreRundownVm::handle_event`).
        requests: Subscription<Event>,
    },
}

/// What a Library gesture asks of another panel: the events the original's
/// `LibraryWidget` fires and the rundown (`RundownTreeWidget::addRudnownItem`,
/// `addPresetItem`) or the Inspector (`addTemplateData`,
/// `libraryFilterChanged`) answers.
#[derive(Debug, Clone, PartialEq)]
pub enum LibraryRequest {
    /// `AddRudnownItemEvent`: a new row for this Library item.
    Item(caspar_panel_library::LibraryModel),
    /// `AddPresetItemEvent`: the preset's rows.
    Preset(String),
    /// `AddTemplateDataEvent`: a row of template data.
    TemplateData {
        /// The value (the stored data's name).
        value: String,
        /// Whether it is stored data.
        stored_data: bool,
    },
    /// `LibraryFilterChangedEvent`.
    FilterChanged(String),
    /// `LibraryItemSelectedEvent`, from the mock Library only: with a
    /// running client the Inspector hears it on the bus.
    Selected(caspar_db::LibraryModel),
}

impl LibraryRequest {
    /// The request a bus event is, if it is one.
    pub fn from_event(event: &Event) -> Option<Self> {
        Some(match event {
            Event::AddRundownItem(e) => LibraryRequest::Item(e.model.clone()),
            Event::AddPresetItem(e) => LibraryRequest::Preset(e.preset.clone()),
            Event::AddTemplateData(e) => LibraryRequest::TemplateData {
                value: e.value.clone(),
                stored_data: e.stored_data,
            },
            Event::LibraryFilterChanged(e) => LibraryRequest::FilterChanged(e.filter.clone()),
            // Ignored: not a request to the Library.
            Event::CurrentItemChanged(_)
            | Event::DurationChanged(_)
            | Event::RemoveItemFromAutoPlayQueue(_)
            | Event::ClearCurrentPlayingItem(_)
            | Event::ExecutePlayoutCommand(_)
            | Event::DeleteRundown(_)
            | Event::ReloadRundown(_)
            | Event::OpenRundown(_)
            | Event::OpenRundownMenu(_)
            | Event::OpenRundownFromUrl(_)
            | Event::SaveRundown(_)
            | Event::OscOutputChanged(_)
            | Event::CloseRundown(_)
            | Event::ActiveRundownChanged(_)
            | Event::RundownItemSelected(_)
            | Event::LibraryItemSelected(_)
            | Event::Statusbar(_)
            | Event::NewRundown(_)
            | Event::NewRundownMenu(_)
            | Event::OpenRundownFromUrlMenu(_)
            | Event::DataChanged(_)
            | Event::MediaChanged(_)
            | Event::TemplateChanged(_)
            | Event::AllowRemoteTriggeringMenu(_)
            | Event::ImportPreset(_)
            | Event::ExportPreset(_)
            | Event::EmptyRundown(_)
            | Event::PresetChanged(_)
            | Event::RefreshLibrary(_)
            | Event::AutoRefreshLibrary(_)
            | Event::Preview(_)
            | Event::ChannelChanged(_)
            | Event::VideolayerChanged(_)
            | Event::LabelChanged(_)
            | Event::TargetChanged(_)
            | Event::DeviceChanged(_)
            | Event::SaveAsPreset(_)
            | Event::CompactView(_)
            | Event::ExecuteRundownItem(_)
            | Event::AllowRemoteTriggering(_)
            | Event::LockRundown(_)
            | Event::AutoPlayRundownItem(_)
            | Event::AutoPlayChanged(_)
            | Event::AutoPlayNextRundownItem(_)
            | Event::ShowAddTemplateDataDialog(_)
            | Event::MarkItemAsUsed(_)
            | Event::MarkItemAsUnused(_)
            | Event::MarkAllItemsAsUsed(_)
            | Event::MarkAllItemsAsUnused(_)
            | Event::CloseApplication(_)
            | Event::CopyItemProperties(_)
            | Event::PasteItemProperties(_)
            | Event::ExportPresetMenu(_)
            | Event::SaveAsPresetMenu(_)
            | Event::ToggleFullscreen(_)
            | Event::SaveMenu(_)
            | Event::SaveAsMenu(_)
            | Event::RepositoryRundown(_)
            | Event::InsertRepositoryChanges(_)
            | Event::ReloadRundownMenu(_)
            | Event::ShowAddHttpGetDataDialog(_)
            | Event::ShowAddHttpPostDataDialog(_)
            | Event::BankAssignmentChanged(_)
            | Event::AssignBank(_)
            | Event::PlaybackProgress(_)
            | Event::ChannelActivity(_)
            | Event::AutoLoopCountdown(_)
            | Event::ClearDelayedCommands
            | Event::RundownGoTo { .. }
            | Event::MuteAudio { .. }
            | Event::DisconnectStream
            | Event::PlayoutAction { .. }
            | Event::ChannelCleared { .. }
            | Event::StopAllAutoLoops
            | Event::RundownStructureChanged
            | Event::RundownItemFired { .. }
            | Event::RundownItemStopped { .. }
            | Event::PreviewModeChanged { .. }
            | Event::PreviewModifierHeld { .. }
            | Event::AutostepModeChanged { .. }
            | Event::BigBoldModeChanged { .. }
            | Event::GatewayExitsChanged { .. }
            | Event::UndoLimitChanged { .. }
            | Event::UnitSettingsChanged
            | Event::RebuildLayout => return None,
        })
    }

    fn from_panel(event: &caspar_panel_library::LibraryEvent) -> Option<Self> {
        if let caspar_panel_library::LibraryEvent::LibraryItemSelected(model) = event {
            return Some(LibraryRequest::Selected(model.clone()));
        }
        Self::from_event(&caspar_panel_library::bridge::to_core(event.clone()))
    }
}

impl Library {
    /// The Library over the running client: its database, its servers for
    /// the device filter, and subscriptions to the bus taken now.
    pub fn over(services: &Services) -> Self {
        let core = &services.core;
        let devices = core.devices.clone();
        let mut panel = LibraryPanel::new(
            DbViewModel::new(core.database.clone())
                .with_devices(move || devices.device_models())
                .with_background_reads(caspar_core::wake::wake),
        );
        // The Device table as DeviceManager::initialize read it, so the
        // server filter lists what the original's deviceAdded calls did.
        panel.on_devices_at_start(&core.database.get_devices());
        panel.load_library();
        Library::Db {
            panel,
            bus: core.events.subscribe(),
            devices: core.devices.subscribe(),
            requests: core.events.subscribe_where(|e| {
                matches!(
                    e,
                    Event::AddTemplateData(_) | Event::LibraryFilterChanged(_)
                )
            }),
        }
    }

    /// `LibraryWidget::dropChannel()` and `dropVideolayer()`.
    pub fn drop_target(&self) -> (i32, i32) {
        match self {
            Library::Mock(panel) => (panel.drop_channel(), panel.drop_videolayer()),
            Library::Db { panel, .. } => (panel.drop_channel(), panel.drop_videolayer()),
        }
    }

    /// `LibraryWidget::importPreset` once the dialog has a path: the file
    /// becomes a preset named after it.
    pub fn import_preset(&mut self, path: &std::path::Path) -> std::io::Result<()> {
        match self {
            Library::Mock(panel) => panel.import_preset(path),
            Library::Db { panel, .. } => panel.import_preset(path),
        }
    }

    /// The current row of the page on show (`currentItem`).
    pub fn current_row(&self) -> Option<usize> {
        match self {
            Library::Mock(panel) => panel.tree(panel.page()).current(),
            Library::Db { panel, .. } => panel.tree(panel.page()).current(),
        }
    }

    /// The name the Export Preset dialog suggests, or `None` when no preset
    /// How many clips the media pages list (audio, stills, movies).
    pub fn listed_clips(&self) -> usize {
        use caspar_panel_library::Page;
        let count = |tree: &dyn Fn(Page) -> usize| {
            [Page::Audio, Page::Still, Page::Movie]
                .into_iter()
                .map(tree)
                .sum()
        };
        match self {
            Library::Mock(panel) => count(&|p| panel.tree(p).rows.len()),
            Library::Db { panel, .. } => count(&|p| panel.tree(p).rows.len()),
        }
    }

    /// is selected (`exportPreset` returns).
    pub fn export_preset_name(&self) -> Option<String> {
        match self {
            Library::Mock(panel) => panel.export_preset_name(),
            Library::Db { panel, .. } => panel.export_preset_name(),
        }
    }

    /// `exportPreset` once the dialog has a path.
    pub fn export_preset(&mut self, path: &std::path::Path) -> std::io::Result<()> {
        match self {
            Library::Mock(panel) => panel.export_preset(path),
            Library::Db { panel, .. } => panel.export_preset(path),
        }
    }

    /// `saveAsPreset` once the dialog is accepted: `insertPreset` and
    /// `PresetChangedEvent`.
    pub fn save_preset(&mut self, name: &str, xml: &str) {
        use caspar_panel_library::{LibraryEvent, LibraryViewModel, PresetModel};
        let preset = PresetModel {
            id: 0,
            name: name.to_string(),
            value: xml.to_string(),
        };
        match self {
            Library::Mock(panel) => {
                panel.view_model_mut().insert_preset(preset);
                panel.view_model_mut().fire(LibraryEvent::PresetChanged);
            }
            Library::Db { panel, .. } => {
                panel.view_model_mut().insert_preset(preset);
                panel.view_model_mut().fire(LibraryEvent::PresetChanged);
            }
        }
    }

    /// Draws the panel for one frame. It is its own `QTabWidget`
    /// (`tabWidgetLibrary`, with the ≡ in its corner), so the dock gives it
    /// a bare box ([`crate::dock::OWN_TAB_WIDGET`]).
    pub fn ui(&mut self, ui: &mut eframe::egui::Ui) {
        match self {
            Library::Mock(panel) => panel.ui(ui),
            Library::Db { panel, .. } => panel.ui(ui),
        }
    }

    /// Paints the panel in `theme`, with the `LibrarySectionLineColor`
    /// setting (empty when unset).
    pub fn set_theme(&mut self, theme: crate::theme::Theme, section_line: &str) {
        let style = crate::host::library_style::library_style(theme, section_line);
        match self {
            Library::Mock(panel) => panel.set_style(style),
            Library::Db { panel, .. } => panel.set_style(style),
        }
    }

    /// One frame's events: the bus with a database, the mock's queue
    /// without. Returns what the Library asked of the other panels, oldest
    /// first, and whether the panel changed what it shows (a list rebuilt
    /// after a refresh, the server filter, the lock), so the window draws it
    /// at once (item 427).
    pub fn pump(&mut self, services: Option<&Services>) -> (Vec<LibraryRequest>, bool) {
        match (self, services) {
            (
                Library::Db {
                    panel,
                    bus,
                    devices,
                    requests,
                },
                Some(services),
            ) => {
                let changed =
                    caspar_panel_library::bridge::pump(panel, &services.core.events, bus, devices);
                let requests = requests
                    .drain()
                    .iter()
                    .filter_map(LibraryRequest::from_event)
                    .collect();
                (requests, changed)
            }
            (Library::Mock(panel), _) => {
                let fired = MockViewModel::deliver(panel);
                let changed = !fired.is_empty();
                let requests = fired
                    .iter()
                    .filter_map(LibraryRequest::from_panel)
                    .collect();
                (requests, changed)
            }
            (Library::Db { .. }, None) => (Vec::new(), false),
        }
    }
}

/// Timed channel locks: (server, channel) -> until, in ms since the epoch.
pub type TimedLocks = BTreeMap<(String, i32), i64>;

/// The panels that are ported, as the window holds them.
pub struct HostedPanels {
    /// Library.
    pub library: Library,
    /// Rundown.
    pub rundown: RundownPanel<CoreRundownVm>,
    /// Status bar.
    pub status_bar: StatusBar,
    /// Activity.
    pub activity: ActivityPanel,
    /// Clock.
    pub clock: ClockPanel,
    /// Duration.
    pub duration: Duration,
    /// HTTP log.
    pub http_log: HttpLogPanel,
    /// Performance.
    pub performance: PerformancePanel,
    /// Server Status.
    pub server_status: ServerStatusPanel,
    /// The NDI panel (`caspar-panel-ndi`); NDI starts the first time it is
    /// drawn.
    pub ndi: caspar_panel_ndi::NdiPanelView,
    /// Preview, Live and Audio Levels (`caspar-preview`).
    pub media: crate::host::preview::MediaPanels,
    /// View > Compact View as last handed to the rundown.
    pub shell_compact: bool,
    /// Each rundown's items on air: timers, servers, GPO, movie OSC. One
    /// player per tab, as each `RundownTreeWidget` runs its own items; a
    /// closed tab's player goes with it.
    pub(crate) onair: BTreeMap<TabId, crate::onair_host::OnAirHost>,
    /// The Shotbox's items, which are no rundown's rows.
    shots: crate::onair_host::OnAirHost,
    /// The rundown the Shotbox's player is given: always empty.
    no_rundown: caspar_rundown::Rundown<caspar_commands::Command>,
    /// `shouldPreviewRedirect()` as the window last saw it (PVW toggle or
    /// the preview modifier held), for what items execute on their own.
    pub preview_redirect: bool,
    /// The STEP mode the rundowns and the core's `EventManager` were last
    /// told of ([`autostep_mode`](Self::autostep_mode)).
    autostep: bool,
    /// `channelCleared` events fired and not yet passed to the other tabs
    /// and the Shotbox ([`Self::clear_if_asked`]).
    pending_clears: Vec<(Option<TabId>, String, i32, i32)>,
    /// `HttpResponseLog::responseReceived`: the replies of HTTP items and
    /// the ends of Shell Command programs, for the HTTP log panel.
    http_responses: std::sync::mpsc::Receiver<caspar_web::HttpResponse>,
    /// The clock of the panels the original ran on `QTimer` and
    /// `QElapsedTimer` (status bar message timeouts, the Duration
    /// countdown): monotonic, so a wall clock jump (NTP, someone setting the
    /// time) does not stretch or cut them. See `docs/clocks.md`.
    pub mono: Monotonic,
    /// Replies heard, with the time they were heard (HttpResponsePanelWidget
    /// stamps them on receipt), for the HTTP log at the next frame.
    http_received: Vec<(String, caspar_web::HttpResponse)>,
    /// What playout reported and the panels have not taken yet.
    onair_events: Vec<(Option<TabId>, caspar_onair::Event)>,
    /// Shotbox, Trigger Banks, Simple Mode and the show-operation dialogs
    /// (`caspar-ops`).
    pub ops: crate::host::ops::OpsHost,
    /// The Sheets panel, the data resolver and the sheet cache
    /// (`caspar-sheets`).
    pub sheets: crate::host::sheets::HostedSheets,
    /// The Action panel under the rundown, hidden as in the original.
    pub action: crate::host::action::HostedAction,
    /// The Inspector and Simple Mode inspector, on the hosted rundown.
    pub inspector: crate::host::inspector::InspectorHosting,
    /// The Live Run Sheet's view of the open rundowns.
    pub live_run_sheet: crate::host::live_run_sheet::LiveRunSheetHost,
    /// Rescans after a Library refresh, when `RescanAfterLibraryRefresh` is
    /// on (off by default, as the C++ has none).
    pub rescan: crate::host::rescan::RescanAfterRefresh,
    /// The last [`pump`](Self::pump) changed what the Library shows: the
    /// window asks for a frame at once (the pump runs after the dock is
    /// drawn).
    pub library_changed: bool,
    /// Where items play instead of the window's servers: tests point this at
    /// a recorder to see the AMCP the window writes. `None` in the client.
    pub(crate) outside_override: Option<OutsideFactory>,
    /// Missing-media scans looking at the media folders off the window's
    /// thread.
    pub missing_media: crate::host::missing_media::MissingMediaScans,
}

/// Makes the [`crate::onair_host::Outside`] items play on.
pub(crate) type OutsideFactory =
    std::sync::Arc<dyn Fn() -> crate::onair_host::Outside + Send + Sync>;

/// The servers, client and GPI box items play on: the core's, or the
/// override's when one is set; with the window's preview redirect.
fn outside_for(
    hook: &Option<OutsideFactory>,
    services: Option<&Services>,
    preview_redirect: bool,
) -> crate::onair_host::Outside {
    let mut outside = match hook {
        Some(make) => make(),
        None => crate::onair_host::Outside::of(services),
    };
    outside.preview_redirect = preview_redirect;
    outside
}

fn collapsed(config: &Config, id: &str) -> bool {
    config.get(&format!("PanelCollapsed_{id}")) == "true"
}

/// The Clock's settings from the configuration.
pub fn clock_settings(config: &Config) -> ClockSettings {
    ClockSettings::from_config(
        config.get("ClockTimezone1"),
        config.get("ClockTimezone2"),
        config.get("ClockDualMode"),
        config.get("ClockShowLabels"),
        config.get("ClockStacked"),
        [
            colour(config, "ClockColor1"),
            colour(config, "ClockColor2"),
            colour(config, "ClockShadowColor"),
        ],
    )
}

fn colour(config: &Config, name: &str) -> Option<Color32> {
    qtcompat::color::from_style_sheet(config.get(name)).map(|c| c.to_color32())
}

/// "HH:mm:ss", the time the status bar and the logs put before a line.
pub fn clock_text(now: chrono::DateTime<chrono::Local>) -> String {
    now.format("%H:%M:%S").to_string()
}

impl HostedPanels {
    /// Each collapsible panel's own collapsed state, as it shows it now
    /// (`PanelHelper::isPanelCollapsed` once its menu has been used). The
    /// window rebuilds the dock when this changes, so a panel collapses to
    /// its compact height at once, as the C++ panel's `setFixedHeight` does,
    /// and not only at the next start.
    pub fn collapsed_panels(&self) -> Vec<(&'static str, bool)> {
        use crate::panels::PanelKind;
        let library = match &self.library {
            Library::Mock(panel) => panel.is_collapsed(),
            Library::Db { panel, .. } => panel.is_collapsed(),
        };
        let mut out = vec![
            ("Library", library),
            ("Clock", self.clock.collapsed),
            ("HttpLog", self.http_log.collapsed),
            ("Performance", self.performance.collapsed),
            ("NDI", self.ndi.panel().is_collapsed()),
            ("Shotbox", self.ops.shotbox.collapsed),
            ("Sheets", self.sheets.panel.model.collapsed),
            ("SimpleInspector", self.inspector.simple.is_collapsed()),
        ];
        for kind in [PanelKind::AudioLevels, PanelKind::Preview, PanelKind::Live] {
            out.push((kind.id(), self.media.is_collapsed(kind)));
        }
        out
    }

    /// Every panel, with its settings read from the configuration once, as
    /// the original widgets read them in their constructors.
    pub fn new(config: &Config, services: Option<&Services>, safe_start: bool) -> Self {
        let library = match services {
            Some(services) => Library::over(services),
            None => Library::Mock(LibraryPanel::new(MockViewModel::new())),
        };
        let mut rundown = RundownPanel::new(CoreRundownVm::default());
        // `RundownTreeBaseWidget`: the stack's limit is `UndoHistoryLimit`.
        let limit = crate::host::undo::limit_from_config(config);
        rundown.model.set_undo_limit(limit);
        // `UseFreezeOnLoad` for rows made from the Library, read at start as
        // the widget constructors read it (Settings refreshes it later).
        rundown.model.set_factory_settings(
            caspar_commands::item_factory::FactorySettings::from_config(|key| {
                config.get(key).to_string()
            }),
        );
        let activity = ActivityPanel::new(ActivitySettings::from_config(
            config.get("ShowChannelHeaders"),
            config.get("ShowNoActivity"),
            config.get("BigBoldMode"),
            config.get("MinHeight_Activity"),
        ));
        let clock = ClockPanel::new(clock_settings(config), collapsed(config, "Clock"));
        let drop_frame = config.get("UseDropFrameNotation") == "true";
        let http_log = HttpLogPanel::new(
            HttpLog::from_config(
                config.get("HttpLogLastOnly"),
                config.get("LogPlayoutActions"),
            ),
            collapsed(config, "HttpLog"),
        );
        let server_status = ServerStatusPanel::new(ServerStatusSettings::from_config(
            config.get("ShowPVWButton"),
            config.get("ShowServers"),
            config.get("ShowChannelLocks"),
            config.get("ShowSTEPButton"),
            config.get("DisconnectMode"),
        ));
        let media = crate::host::preview::MediaPanels::new(config, services, safe_start);
        let sheets = crate::host::sheets::HostedSheets::new(services, safe_start);
        let live_run_sheet =
            crate::host::live_run_sheet::LiveRunSheetHost::new(sheets.services.clone());
        live_run_sheet.live.set_monitors(media.monitors.clone());
        let mut hosted = HostedPanels {
            mono: Monotonic::default(),
            library,
            rundown,
            status_bar: StatusBar::default(),
            activity,
            clock,
            duration: Duration::new(drop_frame),
            http_log,
            performance: PerformancePanel::new(collapsed(config, "Performance")),
            server_status,
            ndi: crate::ndi::panel(config, safe_start),
            media,
            shell_compact: false,
            onair: BTreeMap::new(),
            shots: crate::onair_host::OnAirHost::new(),
            no_rundown: Default::default(),
            onair_events: Vec::new(),
            http_responses: caspar_web::HttpResponseLog::instance().subscribe(),
            http_received: Vec::new(),
            preview_redirect: false,
            autostep: false,
            pending_clears: Vec::new(),
            ops: crate::host::ops::OpsHost::new(config, services, safe_start),
            sheets,
            action: crate::host::action::HostedAction::new(crate::theme::Theme::from_config(
                config.get("Theme"),
            )),
            inspector: crate::host::inspector::InspectorHosting::new(),
            live_run_sheet,
            rescan: crate::host::rescan::RescanAfterRefresh::new(),
            library_changed: false,
            outside_override: None,
            missing_media: Default::default(),
        };
        let links = crate::host::inspector::InspectorLinks {
            media_info: Some(hosted.ops.media_info.clone()),
            runtime: services.and_then(|s| s.core.handle()),
            preview: Some(hosted.media.services.clone()),
            sheets: Some(hosted.sheets.inspector_link()),
        };
        hosted.inspector.link(links);
        hosted.ops.sheets_link = Some(hosted.sheets.ops_link());
        // Presenter View's Serve starts the Sheets cache server, which
        // serves the live run sheet.
        if let Some(run_sheet) = &hosted.media.run_sheet {
            run_sheet.attach(hosted.sheets.run_sheet_link());
        }
        crate::settings_services::appearance::startup(config, &mut hosted);
        hosted
    }

    /// The shell's status messages go to the status bar, oldest first.
    pub fn post_status(
        &mut self,
        messages: Vec<StatusMessage>,
        now: chrono::DateTime<chrono::Local>,
    ) {
        let mono = self.mono.now_ms();
        let time = clock_text(now);
        for m in messages {
            let event = Statusbar {
                message: m.text,
                timeout: m
                    .timeout
                    .map_or(0, |t| t.as_millis().min(i32::MAX as u128) as i32),
                is_error: m.important,
            };
            self.status_bar.model.message(&event, &time, mono);
        }
    }

    /// Puts what playout reported in the queue the panels read at the next
    /// frame. The players also run while the window is minimized (`play`
    /// from `App::logic`), when nothing reads the queue, so a report that
    /// only says where something is now (a movie's, audio row's or File
    /// Recorder's progress, an Auto-Loop countdown) takes the place of the
    /// waiting one for the same row (a countdown: the same channel and
    /// layer, as the Activity panel keys it) instead of queueing behind it.
    /// It goes to the end, so it still comes after whatever was queued in
    /// between. A long minimized show then keeps one per row, not one per
    /// OSC frame. (The C++ widgets fire straight into the panels; nothing
    /// waits.) The Shotbox's reports are bounded the same way
    /// (`OnAirHost::push_shot_report`).
    fn queue_onair_events(
        &mut self,
        tab: Option<TabId>,
        events: impl IntoIterator<Item = caspar_onair::Event>,
    ) {
        for event in events {
            if let Some(key) = latest_only(&event) {
                if let Some(waiting) = self
                    .onair_events
                    .iter()
                    .rposition(|(t, e)| *t == tab && latest_only(e).as_ref() == Some(&key))
                {
                    self.onair_events.remove(waiting);
                }
            }
            self.onair_events.push((tab, event));
        }
    }

    /// Whether [`play`](Self::play) left on-air events the panels have not
    /// seen yet.
    pub fn has_onair_events(&self) -> bool {
        !self.onair_events.is_empty()
    }

    /// Plays what the rundown decided since the last call (its
    /// `Effect::Execute`s and the rest), and the items' timers and movie OSC
    /// that are due. Cheap when there is nothing to do. Called before each
    /// frame and while the window is hidden (`App::logic`), from
    /// [`pump`](Self::pump), and after the frame for what its keys and menus
    /// played; what comes out waits for the panels there.
    pub fn play(&mut self, services: Option<&Services>) {
        self.hear_http_responses();
        let mut effects: BTreeMap<TabId, Vec<caspar_rundown::Effect>> = BTreeMap::new();
        for (tab, effect) in self.rundown.model.take_effects() {
            effects.entry(tab).or_default().push(effect);
        }
        let tabs = self.rundown.model.tab_ids();
        self.onair.retain(|tab, _| tabs.contains(tab));
        let hook = self.outside_override.clone();
        let redirect = self.preview_redirect;
        let mut outside = None;
        for tab in tabs {
            let tab_effects = effects.remove(&tab).unwrap_or_default();
            let onair = self.onair.entry(tab).or_default();
            onair.poll_programs();
            if tab_effects.is_empty() && !onair.due() {
                continue;
            }
            let outside = outside.get_or_insert_with(|| outside_for(&hook, services, redirect));
            if let Some(gateway) = self.play_tab(tab, tab_effects, outside) {
                self.follow_gateways(outside, &mut effects, gateway);
            }
        }
        // A gateway a rundown reached outside its player (a GPI pulse goes
        // to the rundowns themselves) waits in the workspace: it is followed
        // here too, so it crosses tabs while the window is hidden.
        let pending = self.rundown.model.workspace().pending_gateway();
        if let Some(gateway) = pending.map(str::to_owned) {
            let outside = outside.get_or_insert_with(|| outside_for(&hook, services, redirect));
            self.follow_gateways(outside, &mut effects, gateway);
        }
        // A clear reaches every other tab and the Shotbox.
        self.clear_if_asked(services);
        // A rundown's Stop Auto-Loops reaches every tab and the Shotbox.
        self.stop_all_if_asked(services);
        // The Shotbox's timers and its movies' OSC.
        self.shots.poll_programs();
        if self.shots.due() {
            let rows = self.ops.shotbox.shotbox.rows.iter();
            self.shots
                .sync_shots(rows.filter_map(|row| row.row.as_deref()));
            let outside = outside.get_or_insert_with(|| outside_for(&hook, services, redirect));
            let events = self.shots.frame(&mut self.no_rundown, outside, Vec::new());
            self.note_clears(None, &events);
            self.queue_onair_events(None, events);
            self.clear_if_asked(services);
            self.shot_requests(services);
        }
    }

    /// Takes in the HTTP and Shell Command replies that arrived, stamped
    /// now, also while the window is hidden.
    fn hear_http_responses(&mut self) {
        let mut time = None;
        while let Ok(response) = self.http_responses.try_recv() {
            let time = time.get_or_insert_with(|| clock_text(chrono::Local::now()));
            self.http_received.push((time.clone(), response));
        }
    }

    /// How long until the next timer of any tab's items or of the Shotbox's,
    /// to ask for a repaint then.
    pub fn next_due(&self) -> Option<std::time::Duration> {
        self.onair
            .values()
            .chain([&self.shots])
            .filter_map(|onair| onair.next_due())
            .min()
    }

    /// The player of a tab's rundown, if the tab is open and has played
    /// or been framed.
    pub fn onair_of(&self, tab: TabId) -> Option<&crate::onair_host::OnAirHost> {
        self.onair.get(&tab)
    }

    /// `RundownTreeWidget::executeCommand(playout, source, item, ...)` on the
    /// shell's rundown: the Playout menu, its hotkeys, GPI pulses, Simple
    /// Mode. `preview_active` is `allowPreview && shouldPreviewRedirect()`.
    pub fn execute_playout(
        &mut self,
        services: Option<&Services>,
        playout: caspar_rundown::PlayoutType,
        source: caspar_rundown::ActionSource,
        item: Option<caspar_rundown::ItemId>,
        preview_active: bool,
    ) {
        // The rundown in front (`RundownWidget` hands the event to its
        // current tab).
        let tab = self.rundown.model.active_tab();
        self.execute_playout_in(services, tab, playout, source, item, preview_active);
    }

    /// The tabs of the on-air events waiting for the panels, for tests.
    #[cfg(test)]
    pub(crate) fn onair_event_tabs(&self) -> Vec<Option<TabId>> {
        self.onair_events.iter().map(|(tab, _)| *tab).collect()
    }

    /// `executeCommand` on one row of one tab, whichever tab is in front.
    pub fn execute_playout_at(
        &mut self,
        services: Option<&Services>,
        at: TabItem,
        playout: caspar_rundown::PlayoutType,
        source: caspar_rundown::ActionSource,
        preview_active: bool,
    ) {
        self.execute_playout_in(
            services,
            Some(at.tab),
            playout,
            source,
            Some(at.item),
            preview_active,
        );
    }

    /// [`HostedPanels::execute_playout`] on one tab's rundown (a time
    /// trigger fires in whichever tab holds its row); `None` is the tab in
    /// front.
    pub fn execute_playout_in(
        &mut self,
        services: Option<&Services>,
        tab: Option<TabId>,
        playout: caspar_rundown::PlayoutType,
        source: caspar_rundown::ActionSource,
        item: Option<caspar_rundown::ItemId>,
        preview_active: bool,
    ) {
        // What the rundown reported before this goes first.
        self.play(services);
        let outside = outside_for(&self.outside_override, services, self.preview_redirect);
        let Some(tab) = tab.or_else(|| self.rundown.model.active_tab()) else {
            return;
        };
        if self.rundown.model.rundown_of(tab).is_none() {
            return;
        }
        if let Some(item) = item {
            self.rundown.model.clear_stopped(tab, item);
        }
        let onair = self.onair.entry(tab).or_default();
        let events = self.rundown.model.edit_tab(tab, |rundown| {
            onair.execute(rundown, &outside, playout, source, item, preview_active)
        });
        if let Some(gateway) = self.played(tab, events) {
            self.follow_gateways(&outside, &mut BTreeMap::new(), gateway);
        }
        self.clear_if_asked(services);
        self.stop_all_if_asked(services);
    }

    /// One tab's player over `effects` (the rundown's, as the model took
    /// them), its due timers and its movies' OSC. Returns the id of the last
    /// gateway into another tab it reached ([`played`](Self::played)).
    fn play_tab(
        &mut self,
        tab: TabId,
        effects: Vec<caspar_rundown::Effect>,
        outside: &crate::onair_host::Outside,
    ) -> Option<String> {
        // A row played again loses its STOPPED badge.
        for effect in &effects {
            if let caspar_rundown::Effect::Execute { item, .. } = effect {
                self.rundown.model.clear_stopped(tab, *item);
            }
        }
        let played = !effects.is_empty();
        let onair = self.onair.entry(tab).or_default();
        // The movie rows' generation, while the tab's rows were built from
        // every edit (`None` otherwise: the resync walks the rows).
        let model = &self.rundown.model;
        onair.set_rows_generation(
            model
                .tab_rows_settled(tab)
                .then(|| model.tab_rows_generation(tab)),
        );
        // Not `rundown_of_mut`: a pass that only heard movie OSC changes no
        // row, and must not have the tab's rows built again.
        let events = self.rundown.model.play_on(
            tab,
            |rundown| onair.frame(rundown, outside, effects),
            // A row changes only with something to show for it.
            |events| played || !events.is_empty(),
        )?;
        self.played(tab, events)
    }

    /// `RundownWidget`'s `handleCrossTabGateway`, `handleCrossTabGatewayRelay`
    /// and `handleCrossTabFocusGateway`, in the call that reached the
    /// gateway: the workspace finds the other tab and executes there, and
    /// that tab's own player plays what came of it at once, round after
    /// round, as [`caspar_onair::TabsPlayout`] does. In the original the
    /// signals are direct connections, so the other tab plays before
    /// anything else happens; following them only at the window's next pass
    /// would let other timers go first, and stop a chain while the window is
    /// hidden (only [`play`](Self::play) runs then).
    ///
    /// `waiting` holds effects taken off the rundowns earlier and not played
    /// yet: a tab played here takes its own first, as they were made first.
    fn follow_gateways(
        &mut self,
        outside: &crate::onair_host::Outside,
        waiting: &mut BTreeMap<TabId, Vec<caspar_rundown::Effect>>,
        mut gateway: String,
    ) {
        for round in 0.. {
            let vm = &mut self.rundown.model;
            vm.workspace_mut().pump(outside.host.as_ref());
            vm.settle();
            let mut by_tab: Vec<(TabId, Vec<caspar_rundown::Effect>)> = Vec::new();
            for (tab, effect) in vm.take_effects() {
                match by_tab.iter_mut().find(|(t, _)| *t == tab) {
                    Some((_, effects)) => effects.push(effect),
                    None => by_tab.push((tab, vec![effect])),
                }
            }
            if by_tab.is_empty() {
                return;
            }
            if round == caspar_onair::gateway::MAX_ROUNDS {
                // The original recursed until it crashed; say which gateway,
                // so whoever built the loop can find it.
                log::warn!(
                    "Gateways keep leading from tab to tab; chain cut at gateway \"{gateway}\""
                );
                return;
            }
            let mut again = false;
            for (tab, effects) in by_tab {
                let mut all = waiting.remove(&tab).unwrap_or_default();
                all.extend(effects);
                if let Some(next) = self.play_tab(tab, all, outside) {
                    gateway = next;
                    again = true;
                }
            }
            if !again {
                return;
            }
        }
    }

    /// The GPI box's pulses (`RundownWidget::gpiPortTriggered`): every tab's
    /// rundown hears them, as every `RundownTreeWidget` connects to
    /// `gpiTriggered`, and runs `executeCommand(binding, GpiPulse, nullptr)`
    /// on its current row. Each pulse reaches the tabs one by one, in tab
    /// order (the order the trees connected to the box), and what a tab
    /// plays is played before the next tab hears the pulse
    /// ([`play`](Self::play)): a Command Gateway's relay into another tab is
    /// a direct connection in the original, so it has moved that tab's
    /// current row by the time that tab's own slot runs.
    pub fn gpi_pulses(
        &mut self,
        services: Option<&Services>,
        updates: &[caspar_core::GpiUpdate],
        host: &dyn caspar_rundown::Host,
        preview_redirect: bool,
    ) {
        let pulses = updates
            .iter()
            .filter(|update| matches!(update, caspar_core::GpiUpdate::Pulse { .. }));
        for pulse in pulses {
            for tab in self.rundown.model.tab_ids() {
                let vm = &mut self.rundown.model;
                let Some(rundown) = vm.rundown_of_mut(tab) else {
                    continue;
                };
                crate::gpi::ShellGpi::deliver(
                    std::slice::from_ref(pulse),
                    [rundown],
                    host,
                    preview_redirect,
                );
                vm.settle();
                self.play(services);
            }
        }
    }

    /// What a tab's player reported: a gateway that leads into another tab
    /// (and the rundown's other words for the tabs) goes to the workspace.
    /// Returns the id of the last gateway that did; the caller then follows it with
    /// [`follow_gateways`](Self::follow_gateways). The rest waits for the
    /// panels.
    fn played(&mut self, tab: TabId, events: Vec<caspar_onair::Event>) -> Option<String> {
        use caspar_rundown::Effect as E;
        let mut for_tabs = Vec::new();
        let mut kept = Vec::new();
        self.note_clears(Some(tab), &events);
        for event in events {
            match event {
                caspar_onair::Event::Rundown(
                    effect @ (E::CrossTabGateway { .. }
                    | E::CrossTabGatewayRelay { .. }
                    | E::CrossTabFocusGateway { .. }
                    | E::AllowRemoteTriggering { .. }
                    | E::RepositoryRundown { .. }),
                ) => for_tabs.push(effect),
                event @ caspar_onair::Event::Send { .. }
                | event @ caspar_onair::Event::Rundown(_)
                | event @ caspar_onair::Event::Item(_)
                | event @ caspar_onair::Event::Fault { .. } => kept.push(event),
            }
        }
        // A pass with nothing to report (the movie subscriptions being
        // checked) changed nothing: the view stays as it is. Nor does one
        // that only moved playing clips' time displays: those go into the
        // view row by row (`CoreRundownVm::movie_progress`), and building
        // the whole view for them, at OSC's rate, was most of what a frame
        // allocated.
        let quiet = for_tabs.is_empty()
            && kept.iter().all(|event| {
                matches!(
                    event,
                    caspar_onair::Event::Item(caspar_onair::Output::MovieProgress { .. })
                )
            });
        self.queue_onair_events(Some(tab), kept);
        let crossing = for_tabs.iter().rev().find_map(|effect| match effect {
            E::CrossTabGateway { gateway_id, .. }
            | E::CrossTabGatewayRelay { gateway_id, .. }
            | E::CrossTabFocusGateway { gateway_id, .. } => Some(gateway_id.clone()),
            // Ignored: only a gateway crossing moves the focus to a tab.
            E::Execute { .. }
            | E::ExecutePlay { .. }
            | E::RequestEndOfClip { .. }
            | E::ClearVideolayer { .. }
            | E::Statusbar { .. }
            | E::ChannelActivity { .. }
            | E::PlayoutAction { .. }
            | E::ChannelCleared { .. }
            | E::TemplatePlayed { .. }
            | E::ItemFired { .. }
            | E::ItemStopped { .. }
            | E::Executed { .. }
            | E::CurrentItemChanged { .. }
            | E::ScrollTo { .. }
            | E::GatewayExitsChanged { .. }
            | E::AllowRemoteTriggering { .. }
            | E::RepositoryRundown { .. }
            | E::StructureChanged
            | E::Rebuilt { .. }
            | E::ItemsChanged
            | E::BankAssignmentChanged { .. }
            | E::AutoLoopChanged { .. }
            | E::AutoLoopDelayChanged { .. }
            | E::DisabledChanged { .. }
            | E::DurationChanged { .. } => None,
        });
        let vm = &mut self.rundown.model;
        if !for_tabs.is_empty() {
            vm.workspace_mut().rundown_effects(tab, for_tabs);
        }
        // Only the tabs a played row changed are built again
        // (`CoreRundownVm::play_on`, `workspace_mut` for the cross-tab ones).
        if !quiet {
            vm.refresh();
        }
        crossing
    }

    /// Carries out what the Library asked: rows and presets into the
    /// rundown, template data and the filter to the Inspector. Stored data
    /// dropped on a template row in the rundown goes to the Inspector too.
    pub fn library_requests(&mut self, requests: Vec<LibraryRequest>) {
        for request in requests {
            match request {
                LibraryRequest::Item(model) => self.rundown.model.add_library_item(&model),
                LibraryRequest::Preset(xml) => self
                    .rundown
                    .model
                    .handle_event(&caspar_core::events::AddPresetItemEvent::new(xml).into()),
                LibraryRequest::TemplateData { value, stored_data } => {
                    self.inspector.add_template_data(value, stored_data)
                }
                LibraryRequest::FilterChanged(filter) => {
                    self.inspector.library_filter_changed(filter)
                }
                LibraryRequest::Selected(model) => self.inspector.library_selected(model),
            }
        }
        for value in self.rundown.model.take_template_data() {
            self.inspector.add_template_data(value, true);
        }
    }

    /// What the Inspector, Simple Mode, time triggers and the Shotbox fired
    /// since the last call ([`crate::host::ops::OpsHost::take_playout`],
    /// [`crate::host::inspector::InspectorHosting::take_playout_requests`]),
    /// executed.
    pub fn ops_playout(&mut self, services: Option<&Services>) {
        use crate::host::ops::OpsPlayout;
        use caspar_rundown::ActionSource;
        // The Inspector's Invoke and Update: ExecutePlayoutCommandEvent(type),
        // which the active tab runs as executeCommand(type, KeyPress,
        // nullptr, true) on its current row.
        for playout in self.inspector.take_playout_requests() {
            let preview = self.preview_redirect;
            self.execute_playout(services, playout, ActionSource::KeyPress, None, preview);
        }
        for request in self.ops.take_playout() {
            match request {
                OpsPlayout::Item {
                    at,
                    kind,
                    allow_preview_redirect,
                } => {
                    let preview = allow_preview_redirect && self.preview_redirect;
                    self.execute_playout_at(services, at, kind, ActionSource::KeyPress, preview);
                }
                OpsPlayout::Invoke { at, function } => {
                    // `setPendingInvokeOverride(function)` on the template
                    // row, then Invoke; playing it takes the override.
                    let TabItem { tab, item } = at;
                    self.rundown.model.edit_tab(tab, |r| {
                        if r.tree().contains(item) {
                            if let caspar_commands::Command::Template(t) =
                                r.tree_mut().command_mut(item)
                            {
                                t.set_pending_invoke_override(&function);
                            }
                        }
                    });
                    self.execute_playout_in(
                        services,
                        Some(tab),
                        caspar_rundown::PlayoutType::Invoke,
                        ActionSource::KeyPress,
                        Some(item),
                        false,
                    );
                }
                OpsPlayout::Shot { data, row, kind } => {
                    let Some(row) = row else {
                        // Only a copy built without the client's factory
                        // has no row; the window always builds one.
                        log::debug!("Shotbox {}: the copy has no command", data.item_type);
                        continue;
                    };
                    let outside =
                        outside_for(&self.outside_override, services, self.preview_redirect);
                    let events = self.shots.execute_shot(&row, kind, &outside);
                    self.note_clears(None, &events);
                    self.queue_onair_events(None, events);
                    self.clear_if_asked(services);
                    self.shot_requests(services);
                }
            }
        }
    }

    /// What the Shotbox's items asked of the rundowns, as the
    /// `EventManager` signals reach them in the original: a Playout
    /// Command's key and Go to top/bottom go to the rundown in front
    /// (`RundownTreeWidget` acts only while `active`), Stop all auto-loops
    /// to every rundown and to the Shotbox's own items.
    fn shot_requests(&mut self, services: Option<&Services>) {
        use caspar_playout::control::ControlEffect;
        use caspar_rundown::PlayoutTypeExt;
        for request in self.shots.take_shot_requests() {
            match request {
                ControlEffect::ExecutePlayoutCommand(key) => {
                    // No Duration reset: DurationWidget's executePlayoutCommand
                    // slot is never connected in the C++.
                    if let Some(playout) =
                        caspar_rundown::PlayoutType::from_function_key(key.key.0, key.shift)
                    {
                        let preview = self.preview_redirect;
                        self.execute_playout(
                            services,
                            playout,
                            caspar_rundown::ActionSource::KeyPress,
                            None,
                            preview,
                        );
                    }
                }
                ControlEffect::RundownGoTo { bottom } => {
                    if self.rundown.model.active_tab().is_some() {
                        self.rundown.model.edit(|r| r.select_edge_item(bottom));
                    }
                }
                ControlEffect::StopAllAutoLoops => self.stop_all_auto_loops(services),
                // Ignored: the on-air host did these for the shot already
                // (`local_control`); only the rundown-wide ones come here.
                ControlEffect::GpoTrigger { .. }
                | ControlEffect::Osc(_)
                | ControlEffect::HttpGet { .. }
                | ControlEffect::HttpPost { .. }
                | ControlEffect::ShellRun(_)
                | ControlEffect::ShellKill
                | ControlEffect::Statusbar(_)
                | ControlEffect::LogResponse { .. } => {}
                // Ignored: the shots engine turns it into
                // `Output::ChannelCleared`, heard as a rundown effect.
                ControlEffect::ChannelCleared { .. } => {}
            }
        }
    }

    /// `EventManager::stopAllAutoLoops`: every movie, still, template and
    /// group widget hears it, in every rundown tab and in the Shotbox.
    fn stop_all_auto_loops(&mut self, services: Option<&Services>) {
        let outside = outside_for(&self.outside_override, services, self.preview_redirect);
        for tab in self.rundown.model.tab_ids() {
            let onair = self.onair.entry(tab).or_default();
            onair.take_stop_all();
            let Some(rundown) = self.rundown.model.rundown_of_mut(tab) else {
                continue;
            };
            let events = onair.stop_all_auto_loops(rundown, &outside);
            self.queue_onair_events(Some(tab), events);
        }
        let events = self.shots.stop_shot_auto_loops(&outside);
        self.queue_onair_events(None, events);
    }

    /// `EventManager::setAutostepMode(on)`, from the STEP button, its menu
    /// entry or hotkey: when the mode changes, the core's `EventManager`
    /// takes it (which the rundowns' playout reads through
    /// `getAutostepMode`) and every tab hears `autostepModeChanged`
    /// (turning it off drops the autostep tint).
    pub fn autostep_mode(&mut self, on: bool, services: Option<&Services>) {
        if on == self.autostep {
            return;
        }
        self.autostep = on;
        if let Some(services) = services {
            services.core.events.set_autostep_mode(on);
        }
        self.rundown
            .model
            .edit_each_tab(|r| r.autostep_mode_changed(on));
    }

    /// Keeps the `channelCleared` events among `events` (fired in the tab
    /// `origin`, `None` for the Shotbox) for [`Self::clear_if_asked`].
    fn note_clears(&mut self, origin: Option<TabId>, events: &[caspar_onair::Event]) {
        for event in events {
            if let caspar_onair::Event::Rundown(caspar_rundown::Effect::ChannelCleared {
                device,
                channel,
                videolayer,
            }) = event
            {
                self.pending_clears
                    .push((origin, device.clone(), *channel, *videolayer));
            }
        }
    }

    /// `fireChannelClearedEvent` is synchronous in the original: every
    /// widget's loop on the channel stops at the clear. So a clear goes to
    /// the other tabs and the Shotbox as soon as it fires, from the key,
    /// the timer or the Shotbox, also while the window is hidden (as
    /// [`Self::stop_all_if_asked`] does for Stop All Auto-Loops). The
    /// Activity panel sweeps in its turn in [`Self::pump`].
    fn clear_if_asked(&mut self, services: Option<&Services>) {
        for (origin, device, channel, videolayer) in std::mem::take(&mut self.pending_clears) {
            self.channel_cleared(services, origin, &device, channel, videolayer);
        }
    }

    /// `EventManager::channelCleared` fired in the tab `origin` (`None`:
    /// the Shotbox): the Auto-Loops on that channel (or layer) stop in
    /// every other tab and in the Shotbox. What they report (the stopped
    /// countdowns) is shown with the next [`pump`](Self::pump).
    fn channel_cleared(
        &mut self,
        services: Option<&Services>,
        origin: Option<TabId>,
        device: &str,
        channel: i32,
        videolayer: i32,
    ) {
        let outside = outside_for(&self.outside_override, services, self.preview_redirect);
        for tab in self.rundown.model.tab_ids() {
            if Some(tab) == origin {
                continue;
            }
            let onair = self.onair.entry(tab).or_default();
            let Some(rundown) = self.rundown.model.rundown_of_mut(tab) else {
                continue;
            };
            let events = onair.channel_cleared(rundown, &outside, device, channel, videolayer);
            self.queue_onair_events(Some(tab), events);
        }
        if origin.is_some() {
            let events = self
                .shots
                .shot_channel_cleared(&outside, device, channel, videolayer);
            self.queue_onair_events(None, events);
        }
    }

    /// A rundown's Stop Auto-Loops row fired: stops them everywhere.
    fn stop_all_if_asked(&mut self, services: Option<&Services>) {
        let mut asked = false;
        for onair in self.onair.values_mut() {
            asked |= onair.take_stop_all();
        }
        if asked {
            self.stop_all_auto_loops(services);
        }
    }

    /// What the Shotbox's movies reported: progress for the Activity panel
    /// and a freeze, as the hidden widget's `setFrozen` reports it (no
    /// badge: the Shotbox row has none).
    fn shot_reports(&mut self, time: &str, now_ms: i64) {
        use crate::onair_host::ShotReport;
        for key in self.shots.take_gone_shots() {
            if let Ok(mut outputs) =
                caspar_preview::frozen_outputs::FrozenOutputs::instance().lock()
            {
                outputs.forget(shot_frozen_source(key));
            }
        }
        for report in self.shots.take_shot_reports() {
            match report {
                ShotReport::Progress {
                    channel,
                    videolayer,
                    shown,
                    update,
                } => self.activity.model.playback_progress(
                    &caspar_core::events::PlaybackProgressEvent {
                        channel,
                        videolayer,
                        label: shown,
                        item_type: "MOVIE".into(),
                        time: update.progress_time(),
                        total_time: update.total_time,
                        clip: update.clip,
                        total_clip: update.total_clip,
                        fps: update.frames_per_second,
                        paused: false,
                        looping: update.looping,
                    },
                    now_ms,
                ),
                ShotReport::AudioProgress {
                    channel,
                    videolayer,
                    shown,
                    update,
                } => self.activity.model.playback_progress(
                    &audio_progress_event(channel, videolayer, shown, &update),
                    now_ms,
                ),
                ShotReport::RecorderProgress {
                    channel,
                    shown,
                    update,
                } => self
                    .activity
                    .model
                    .playback_progress(&recorder_progress_event(channel, shown, &update), now_ms),
                ShotReport::AutoLoopCountdown(countdown) => self
                    .activity
                    .model
                    .auto_loop_countdown(&auto_loop_countdown_event(countdown), now_ms),
                ShotReport::Frozen {
                    key,
                    shown,
                    device,
                    channel,
                    on,
                } => {
                    if let Ok(mut outputs) =
                        caspar_preview::frozen_outputs::FrozenOutputs::instance().lock()
                    {
                        outputs.report(shot_frozen_source(key), &device, channel, on);
                    }
                    if on {
                        let event = Statusbar {
                            message: format!(
                                "FROZEN: {shown} on {device} channel {channel} has not moved for three seconds"
                            ),
                            timeout: 8000,
                            is_error: true,
                        };
                        self.status_bar
                            .model
                            .message(&event, time, self.mono.now_ms());
                    }
                }
            }
        }
    }

    /// A row's channel, layer and what the Activity panel calls it: its
    /// label, or when it has none its file (`model.getName()`; a File
    /// Recorder's `command.getOutput()`).
    fn shown_row(
        &self,
        tab: caspar_rundown_tabs::TabId,
        item: caspar_rundown::ItemId,
    ) -> Option<(i32, i32, String)> {
        use caspar_rundown::RundownCommand;
        let node = self.rundown.model.rundown_of(tab)?.tree().get(item)?;
        let item = &node.item;
        let shown = if !item.label.is_empty() {
            item.label.clone()
        } else {
            match caspar_onair::PlayoutSource::play_item(item) {
                Some(caspar_onair::PlayItem::FileRecorder(recorder)) => recorder.command.output,
                _ => item.name.clone(),
            }
        };
        Some((item.command.channel(), item.command.videolayer(), shown))
    }

    /// `RundownMovieWidget::setFrozen`: the row's badge, the channel in
    /// `FrozenOutputs` (the Server Status flash), and when it froze the
    /// status line to show (8 s, error).
    pub fn frozen(
        &mut self,
        at: TabItem,
        device: &str,
        channel: i32,
        on: bool,
    ) -> Option<Statusbar> {
        self.rundown.model.set_frozen(at, on);
        if let Ok(mut outputs) = caspar_preview::frozen_outputs::FrozenOutputs::instance().lock() {
            outputs.report(frozen_source(at), device, channel, on);
        }
        if !on {
            return None;
        }
        let shown = self.rundown.model.item(at).map(|item| {
            if item.label.is_empty() {
                item.name.clone()
            } else {
                item.label.clone()
            }
        })?;
        Some(Statusbar {
            message: format!(
                "FROZEN: {shown} on {device} channel {channel} has not moved for three seconds"
            ),
            timeout: 8000,
            is_error: true,
        })
    }

    /// Runs the rescans due after a Library refresh
    /// ([`crate::host::rescan`]).
    pub fn rescan(&mut self, due: crate::host::rescan::Rescan) {
        if due.sheets_projects {
            self.sheets.panel.model.discover_projects();
        }
        if due.missing_media {
            self.rundown.model.check_missing_media_everywhere();
        }
    }

    /// Moves what the panels produced since the last frame to where it goes:
    /// the rundown's effects to the activity, log and status panels, and the
    /// Library's events back to the Library.
    pub fn pump(
        &mut self,
        now: chrono::DateTime<chrono::Local>,
        services: Option<&Services>,
    ) -> Vec<StatusMessage> {
        let now_ms = now.timestamp_millis();
        let time = clock_text(now);
        let mut status = Vec::new();
        let (requests, library_changed) = self.library.pump(services);
        self.library_changed = library_changed;
        crate::frame_stats::mark("library-pump");
        let (channel, videolayer) = self.library.drop_target();
        self.rundown.model.set_library_drop(channel, videolayer);
        self.library_requests(requests);
        if let Some(services) = services {
            let due = self.rescan.pump(services, now_ms);
            self.rescan(due);
        }
        self.media.pump(&self.rundown.model);
        let messages = self.rundown.model.take_messages();
        let missing = self.missing_media.pump(&mut self.rundown.model, services);
        crate::frame_stats::mark("rundown-pump");
        self.play(services);
        crate::frame_stats::mark("play");
        for gone in self.rundown.model.take_gone_frozen() {
            if let Ok(mut outputs) =
                caspar_preview::frozen_outputs::FrozenOutputs::instance().lock()
            {
                outputs.forget(frozen_source(gone));
            }
        }
        self.rundown.model.tick_osc_times(now_ms);
        self.shot_reports(&time, now_ms);
        let events = std::mem::take(&mut self.onair_events);
        self.hear_http_responses();
        for (time, response) in std::mem::take(&mut self.http_received) {
            self.http_log.log.response(
                &time,
                &response.method,
                &response.url,
                response.status_code,
                &response.body,
            );
        }
        status.extend(messages);
        status.extend(missing);
        for (tab, event) in events {
            use caspar_onair::{Event, Output};
            match event {
                // The tab's player took all of its rundown's effects; the
                // switches the workspace answers go back to it, as the
                // original's tree raised them to the widget: a rundown opened
                // with remote triggering on ticks Rundown > Allow Remote
                // Triggering, a repository rundown locks itself.
                Event::Rundown(
                    effect @ (caspar_rundown::Effect::AllowRemoteTriggering { .. }
                    | caspar_rundown::Effect::RepositoryRundown { .. }),
                ) if tab.is_some() => {
                    if let Some(tab) = tab {
                        self.rundown
                            .model
                            .workspace_mut()
                            .rundown_effects(tab, vec![effect]);
                    }
                }
                // `ActivityPanelWidget::channelCleared` among the rest; the
                // other tabs and the Shotbox heard it when it fired
                // ([`Self::clear_if_asked`]).
                Event::Rundown(effect) => self.panel_effect(tab, effect, &time, now_ms),
                // Written already.
                Event::Send { .. } => {}
                Event::Item(Output::AutoLoopCountdown(countdown)) => self
                    .activity
                    .model
                    .auto_loop_countdown(&auto_loop_countdown_event(countdown), now_ms),
                Event::Item(Output::Frozen {
                    item,
                    device,
                    channel,
                    on,
                }) => {
                    let shown = tab
                        .and_then(|tab| self.frozen(TabItem::new(tab, item), &device, channel, on));
                    if let Some(event) = shown {
                        self.status_bar
                            .model
                            .message(&event, &time, self.mono.now_ms());
                    }
                }
                Event::Item(Output::MovieProgress { item, update }) => {
                    // The row's own time display (`updateOscWidget`).
                    if let Some(tab) = tab {
                        self.rundown
                            .model
                            .movie_progress(TabItem::new(tab, item), &update, now_ms);
                    }
                    let rundown = tab.and_then(|tab| self.rundown.model.rundown_of(tab));
                    let row = rundown.and_then(|r| r.tree().get(item)).map(|node| {
                        use caspar_rundown::RundownCommand;
                        let item = &node.item;
                        (
                            item.command.channel(),
                            item.command.videolayer(),
                            item.label.clone(),
                            item.type_name.clone(),
                        )
                    });
                    if let Some((channel, videolayer, label, item_type)) = row {
                        self.activity.model.playback_progress(
                            &caspar_core::events::PlaybackProgressEvent {
                                channel,
                                videolayer,
                                label,
                                item_type,
                                time: update.progress_time(),
                                total_time: update.total_time,
                                clip: update.clip,
                                total_clip: update.total_clip,
                                fps: update.frames_per_second,
                                paused: false,
                                looping: update.looping,
                            },
                            now_ms,
                        );
                    }
                }
                Event::Item(Output::AudioProgress {
                    item,
                    update,
                    playing,
                    paused,
                }) => {
                    // The live run sheet's clip time (`clipTime`).
                    if let Some(tab) = tab {
                        self.rundown
                            .model
                            .audio_progress(tab, item, &update, playing, paused, now_ms);
                    }
                    if let Some((channel, videolayer, shown)) =
                        tab.and_then(|tab| self.shown_row(tab, item))
                    {
                        self.activity.model.playback_progress(
                            &audio_progress_event(channel, videolayer, shown, &update),
                            now_ms,
                        );
                    }
                }
                Event::Item(Output::RecorderProgress { item, update }) => {
                    if let Some(tab) = tab {
                        self.rundown
                            .model
                            .recorder_progress(tab, item, &update, now_ms);
                    }
                    if let Some((channel, _, shown)) = tab.and_then(|tab| self.shown_row(tab, item))
                    {
                        self.activity.model.playback_progress(
                            &recorder_progress_event(channel, shown, &update),
                            now_ms,
                        );
                    }
                }
                Event::Item(Output::Recording { item, on }) => {
                    if let Some(tab) = tab {
                        self.rundown.model.set_recording(tab, item, on);
                    }
                }
                // A Playout Command item's keys do not reset the Duration
                // panel: DurationWidget's executePlayoutCommand slot is never
                // connected in the C++ (its connect is commented out); only
                // a group's DurationChangedEvent drives it. The control
                // effect itself is done by the on-air host.
                Event::Item(Output::Control {
                    effect: caspar_playout::control::ControlEffect::ExecutePlayoutCommand(_),
                    ..
                }) => {}
                // Ignored: the row's progress bar and used mark are the
                // rundown panel's (the used mark is already on the row),
                // the other control effects were done by the on-air host,
                // and the player itself acted on the rest.
                Event::Item(
                    Output::Send { .. }
                    | Output::AutoPlay { .. }
                    | Output::GroupPlay { .. }
                    | Output::MarkUsed { .. }
                    | Output::Progress { .. }
                    | Output::TimerFailed { .. },
                ) => {}
                // Ignored: the player passes a Clear Output's clear on as
                // `Effect::ChannelCleared` (above), and a group's duration
                // as `Effect::DurationChanged`.
                Event::Item(Output::ChannelCleared { .. })
                | Event::Item(Output::DurationChanged { .. })
                | Event::Item(Output::Control {
                    effect: caspar_playout::control::ControlEffect::ChannelCleared { .. },
                    ..
                }) => {}
                Event::Item(Output::Control {
                    effect:
                        caspar_playout::control::ControlEffect::GpoTrigger { .. }
                        | caspar_playout::control::ControlEffect::Osc(_)
                        | caspar_playout::control::ControlEffect::HttpGet { .. }
                        | caspar_playout::control::ControlEffect::HttpPost { .. }
                        | caspar_playout::control::ControlEffect::ShellRun(_)
                        | caspar_playout::control::ControlEffect::ShellKill
                        | caspar_playout::control::ControlEffect::Statusbar(_)
                        | caspar_playout::control::ControlEffect::LogResponse { .. }
                        | caspar_playout::control::ControlEffect::RundownGoTo { .. }
                        | caspar_playout::control::ControlEffect::StopAllAutoLoops,
                    ..
                }) => {}
                // A panic in the on-air engine, caught; the rest of the
                // rundown plays on. The report is in the client log.
                Event::Fault { item, message } => {
                    let rundown = tab.and_then(|tab| self.rundown.model.rundown_of(tab));
                    let label = item
                        .and_then(|id| rundown.and_then(|r| r.tree().get(id)))
                        .map(|node| node.item.label.clone());
                    status.push(StatusMessage::timed(fault_text(label.as_deref()), 10000));
                    if let (Some(tab), Some(id)) = (tab, item) {
                        self.rundown
                            .model
                            .mark_stopped(TabItem::new(tab, id), stopped_text(now, &message));
                    }
                }
            }
        }
        // What went on and off air, for the live run sheet.
        for (&tab, onair) in self.onair.iter_mut() {
            let executed = onair.take_executed();
            if executed.is_empty() {
                continue;
            }
            use caspar_panel_rundown::RundownViewModel;
            let view = self.rundown.model.view();
            let tab = caspar_panel_rundown::model::TabId(tab.0);
            for (item, action) in executed {
                self.live_run_sheet
                    .note_executed(view, tab, item.raw(), action, now_ms);
            }
        }
        self.live_run_sheet.sync(&self.rundown.model, now_ms);
        self.sheets
            .pump(&mut self.activity, &mut self.http_log, &time, now_ms);
        status
    }

    /// What a rundown's effect shows in the panels (status bar, Activity,
    /// playout log, Duration), in its turn among the frame's reports.
    fn panel_effect(
        &mut self,
        tab: Option<TabId>,
        effect: caspar_rundown::Effect,
        time: &str,
        now_ms: i64,
    ) {
        use caspar_rundown::Effect as E;
        match effect {
            E::Statusbar {
                message,
                timeout_ms,
                error,
            } => {
                let event = Statusbar {
                    message,
                    timeout: timeout_ms,
                    is_error: error,
                };
                self.status_bar
                    .model
                    .message(&event, time, self.mono.now_ms());
            }
            E::ChannelActivity {
                channel,
                videolayer,
                label,
                item_type,
                active,
            } => self.activity.model.channel_activity(
                &ChannelActivity {
                    channel,
                    videolayer,
                    label,
                    item_type,
                    active,
                },
                now_ms,
            ),
            E::PlayoutAction {
                action,
                label,
                device,
                channel,
                videolayer,
            } => self
                .http_log
                .log
                .playout_action(time, &action, &label, &device, channel, videolayer),
            E::DurationChanged { duration } => self
                .duration
                .duration_changed(DurationChanged { duration }, self.mono.now_ms()),
            // ActivityPanelWidget::channelCleared, in its turn among the
            // rows played.
            E::ChannelCleared {
                channel,
                videolayer,
                ..
            } => self.activity.model.channel_cleared(channel, videolayer),
            // SimpleModeWidget's rundownItemFired / rundownItemStopped:
            // the grid shows the active rundown, so only its rows light.
            E::ItemFired { item, channel } => {
                if let Some(tab) = tab {
                    self.ops.tally(crate::host::ops::Tally::Fired {
                        at: TabItem::new(tab, item),
                        channel,
                    });
                }
            }
            E::ItemStopped {
                item,
                channel,
                whole_channel,
            } => {
                if let Some(tab) = tab {
                    self.ops.tally(crate::host::ops::Tally::Stopped {
                        at: TabItem::new(tab, item),
                        channel,
                        whole_channel,
                    });
                }
            }
            // RundownTemplateWidget::executePlay:
            // `SheetDataResolver::noteTemplatePlayed`, so the template's
            // sheet is read ahead for its next play.
            E::TemplatePlayed { item } => {
                let rundown = tab.and_then(|tab| self.rundown.model.rundown_of(tab));
                let played = rundown.and_then(|r| played_template(r, item));
                if let Some((device, template)) = played {
                    self.sheets.note_template_played(&device, &template);
                }
            }
            // Ignored: playout over a device was the tab's player's, and
            // the other tabs heard a clear when it fired
            // ([`Self::clear_if_asked`]).
            E::Execute { .. }
            | E::ExecutePlay { .. }
            | E::RequestEndOfClip { .. }
            | E::ClearVideolayer { .. }
            | E::AutoLoopChanged { .. }
            | E::AutoLoopDelayChanged { .. }
            | E::DisabledChanged { .. } => {}
            // Ignored: the live run sheet takes what ran from the player
            // (`take_executed`).
            E::Executed { .. } => {}
            // Ignored: the rundown panel scrolls to the current row and the
            // Inspector follows it whenever it changes, read from the view
            // each frame; the gateway badges recompute when their exits
            // change; the Trigger Banks are rebuilt from the rows each
            // frame; the tab's unsaved mark and the Simple Mode grid follow
            // the tree's changes themselves.
            E::CurrentItemChanged { .. }
            | E::ScrollTo { .. }
            | E::GatewayExitsChanged { .. }
            | E::BankAssignmentChanged { .. }
            | E::StructureChanged
            | E::Rebuilt { .. }
            | E::ItemsChanged => {}
            // Ignored: the workspace answered these before the pump
            // (cross-tab gateways, the Rundown menu's switches).
            E::CrossTabGateway { .. }
            | E::CrossTabGatewayRelay { .. }
            | E::CrossTabFocusGateway { .. }
            | E::AllowRemoteTriggering { .. }
            | E::RepositoryRundown { .. } => {}
        }
    }

    /// The rundown's view model.
    pub fn rundown_vm_mut(&mut self) -> &mut CoreRundownVm {
        &mut self.rundown.model
    }
}

/// The server and template a played template row names, for
/// `SheetDataResolver::noteTemplatePlayed`; `None` for a row that is gone or
/// not a template.
fn played_template(
    rundown: &caspar_rundown::Rundown<caspar_commands::Command>,
    item: caspar_rundown::ItemId,
) -> Option<(String, String)> {
    let node = rundown.tree().get(item)?;
    if let caspar_commands::Command::Template(t) = &node.item.command {
        Some((node.item.device_name.clone(), t.template_name().to_string()))
    } else {
        None
    }
}

/// No server processes: the examples' servers are not on this machine.
pub struct NoProcesses;

impl ProcessControl for NoProcesses {
    fn supported(&self) -> bool {
        false
    }
    fn scanner_path_for(&self, server: &str) -> String {
        server.to_string()
    }
    fn running_named(&self, _: &str) -> Vec<Running> {
        Vec::new()
    }
    fn running_from(&self, _: &str) -> Vec<u32> {
        Vec::new()
    }
    fn same_path(&self, l: &str, r: &str) -> bool {
        l == r
    }
    fn is_file(&self, _: &str) -> bool {
        false
    }
    fn is_running(&self, _: u32) -> bool {
        false
    }
    fn terminate(&self, _: u32) -> bool {
        false
    }
    fn start_detached(&self, _: &str) -> bool {
        false
    }
}

/// The shell's side of every panel host trait, for one frame.
pub struct ShellHost<'a> {
    /// The shell.
    pub shell: &'a mut Shell,
    /// The running client, when the window has a database.
    pub services: Option<&'a Services>,
    /// The settings the panels changed this frame, in order, for the window
    /// to write to the database (they are in the shell's config already).
    pub writes: Vec<(String, String)>,
    /// The servers, for the Server Status panel.
    pub servers: Vec<ServerInfo>,
    /// Timed channel locks.
    pub timed_locks: &'a mut TimedLocks,
    /// The time this frame.
    pub now: chrono::DateTime<chrono::Utc>,
    /// The Help menu's server tools: the release watcher and the servers'
    /// executables. `None` in tests.
    pub help: Option<&'a crate::host::help::Help>,
    /// Servers whose Download Server Build... was pressed this frame, for
    /// the window to open (`Help::open_server_download`).
    pub server_downloads: Vec<String>,
    /// Servers whose Server Config... was pressed this frame
    /// (`Help::open_server_config`).
    pub server_configs: Vec<String>,
    /// The sheet cache and the relay, for the Server Status panel's rows.
    /// `None` in tests.
    pub sheets: Option<crate::host::sheets::SheetStatus>,
}

/// Milliseconds on a monotonic clock (`QElapsedTimer`, what `QTimer` runs
/// on), from when the window was made. Tests move it on with
/// [`Monotonic::advance`].
#[derive(Debug, Clone)]
pub struct Monotonic {
    started: std::time::Instant,
    offset_ms: i64,
}

impl Default for Monotonic {
    fn default() -> Self {
        Monotonic {
            started: std::time::Instant::now(),
            // Never 0: the panels take 0 as "not started".
            offset_ms: 1,
        }
    }
}

impl Monotonic {
    /// Now.
    pub fn now_ms(&self) -> i64 {
        self.started.elapsed().as_millis() as i64 + self.offset_ms
    }

    /// Moves the clock on by `ms`, as if that much time had passed.
    pub fn advance(&mut self, ms: i64) {
        self.offset_ms += ms;
    }
}

/// The server a lock on every server is kept under in `Shell::locked`.
const ALL: &str = "All";

impl ShellHost<'_> {
    fn now_ms(&self) -> i64 {
        self.now.timestamp_millis()
    }

    fn set_lock(&mut self, server: &str, channel: i32, on: bool) {
        let servers = self.shell.locked.entry(channel).or_default();
        servers.retain(|s| s != server);
        if on {
            servers.push(server.to_string());
        }
        if servers.is_empty() {
            self.shell.locked.remove(&channel);
        }
    }

    fn has_lock(&self, server: &str, channel: i32) -> bool {
        self.shell
            .locked
            .get(&channel)
            .is_some_and(|s| s.iter().any(|n| n == server))
    }

    /// With a database, redraws the shell's lock list (the lock border)
    /// from the device manager, which owns the locks and ends timed ones.
    pub fn sync_locks(&mut self) {
        let Some(services) = self.services else {
            return;
        };
        let devices = &services.core.devices;
        let mut locked: BTreeMap<i32, Vec<String>> = BTreeMap::new();
        for channel in devices.global_locked_channels() {
            locked.entry(channel).or_default().push(ALL.to_string());
        }
        for server in &self.servers {
            for channel in devices.locked_channels(&server.name) {
                locked.entry(channel).or_default().push(server.name.clone());
            }
        }
        self.shell.locked = locked;
    }

    /// Drops timed locks that ran out, and their entry in the lock list
    /// (without a database; with one the device manager ends them).
    pub fn expire_timed_locks(&mut self) {
        if self.services.is_some() {
            self.sync_locks();
            return;
        }
        let now = self.now_ms();
        let gone: Vec<(String, i32)> = self
            .timed_locks
            .iter()
            .filter(|(_, &until)| until <= now)
            .map(|(k, _)| k.clone())
            .collect();
        for (server, channel) in gone {
            self.timed_locks.remove(&(server.clone(), channel));
            self.set_lock(&server, channel, false);
        }
    }

    fn save(&mut self, name: &str, value: &str) {
        self.shell.config.set(name, value);
        self.writes.push((name.to_string(), value.to_string()));
    }

    fn save_panel_collapsed(&mut self, id: &str, collapsed: bool) {
        self.save(
            &format!("PanelCollapsed_{id}"),
            // PanelHelper::setPanelCollapsed writes "" for expanded.
            if collapsed { "true" } else { "" },
        );
    }

    fn queue_status(&mut self, text: String) {
        self.shell.status.push(StatusMessage::timed(text, 3000));
    }
}

/// Panels that read and write settings by name (NDI) do it through the shell.
impl caspar_panel_ndi::ConfigStore for ShellHost<'_> {
    fn get(&self, name: &str) -> String {
        self.shell.config.get(name).to_string()
    }

    fn set(&mut self, name: &str, value: &str) {
        self.save(name, value);
    }
}

impl ServerStatusHost for ShellHost<'_> {
    fn now_ms(&self) -> i64 {
        ShellHost::now_ms(self)
    }
    fn servers(&self) -> Vec<ServerInfo> {
        self.servers.clone()
    }
    // With a database the device manager owns the locks (the ones playout
    // obeys); the shell's lock list is only redrawn from it each frame
    // (`sync_locks`). Without one, the shell keeps them itself.
    fn is_channel_locked(&self, server: &str, channel: i32) -> bool {
        match self.services {
            Some(services) => services.core.devices.is_channel_locked(server, channel),
            None => self.has_lock(server, channel) || self.has_lock(ALL, channel),
        }
    }
    fn is_timed_lock(&self, server: &str, channel: i32) -> bool {
        match self.services {
            Some(services) => services.core.devices.is_timed_lock(server, channel),
            None => self
                .timed_locks
                .get(&(server.to_string(), channel))
                .is_some_and(|&until| until > ShellHost::now_ms(self)),
        }
    }
    fn remaining_lock_seconds(&self, server: &str, channel: i32) -> i32 {
        match self.services {
            Some(services) => services
                .core
                .devices
                .remaining_lock_seconds(server, channel),
            None => self
                .timed_locks
                .get(&(server.to_string(), channel))
                .map_or(0, |&until| {
                    ((until - ShellHost::now_ms(self)) / 1000).max(0) as i32
                }),
        }
    }
    fn is_global_locked(&self, channel: i32) -> bool {
        match self.services {
            Some(services) => services
                .core
                .devices
                .global_locked_channels()
                .contains(&channel),
            None => self.has_lock(ALL, channel),
        }
    }
    fn toggle_channel_lock(&mut self, server: &str, channel: i32) {
        if let Some(services) = self.services {
            services.core.devices.toggle_channel_lock(server, channel);
            self.sync_locks();
            return;
        }
        let on = !self.has_lock(server, channel);
        self.timed_locks.remove(&(server.to_string(), channel));
        self.set_lock(server, channel, on);
    }
    fn set_timed_channel_lock(&mut self, server: &str, channel: i32, seconds: i32) {
        if let Some(services) = self.services {
            services
                .core
                .devices
                .set_timed_channel_lock(server, channel, seconds);
            self.sync_locks();
            return;
        }
        let until = ShellHost::now_ms(self) + i64::from(seconds) * 1000;
        self.timed_locks
            .insert((server.to_string(), channel), until);
        self.set_lock(server, channel, true);
    }
    fn toggle_global_channel_lock(&mut self, channel: i32) {
        if let Some(services) = self.services {
            services.core.devices.toggle_global_channel_lock(channel);
            self.sync_locks();
            return;
        }
        let on = !self.has_lock(ALL, channel);
        self.set_lock(ALL, channel, on);
    }
    fn connect(&mut self, server: &str) {
        match self.services {
            Some(services) => services.connect(server),
            None => self.queue_status(format!("Connect {server}: no database is open")),
        }
    }
    fn disconnect(&mut self, server: &str) {
        match self.services {
            Some(services) => services.disconnect(server),
            None => self.queue_status(format!("Disconnect {server}: no database is open")),
        }
    }
    fn refresh_listing(&mut self, server: &str, command: &str) {
        if let Some(services) = self.services {
            crate::server_status_feed::refresh_listing(&services.core.devices, server, command);
        }
    }
    fn preview_mode(&self) -> bool {
        self.shell.preview_mode
    }
    fn set_preview_mode(&mut self, on: bool) {
        self.shell.preview_mode = on;
    }
    fn preview_modifier_held(&self) -> bool {
        self.shell.preview_modifier_held
    }
    fn autostep_mode(&self) -> bool {
        self.shell.autostep
    }
    fn set_autostep_mode(&mut self, on: bool) {
        self.shell.autostep = on;
    }
    fn pvw_colour(&self) -> Option<Color32> {
        qtcompat::color::from_string(&self.shell.appearance.pvw_button).map(|c| c.to_color32())
    }
    fn step_colour(&self) -> Option<Color32> {
        qtcompat::color::from_string(&self.shell.appearance.step_button).map(|c| c.to_color32())
    }
    fn cache_status(&self) -> CacheStatus {
        self.sheets.as_ref().map(|s| s.cache()).unwrap_or_default()
    }
    fn set_cache_bypassing(&mut self, bypassing: bool) {
        if let Some(sheets) = &self.sheets {
            sheets.set_bypassing(bypassing);
        }
    }
    fn relay_status(&self) -> RelayStatus {
        self.sheets
            .as_ref()
            .map(|s| s.relay(self.now.with_timezone(&chrono::Local)))
            .unwrap_or_default()
    }
    fn relay_check_now(&mut self) {
        if let Some(sheets) = &self.sheets {
            sheets.relay_check_now();
        }
    }
    fn frozen_channels(&self) -> Vec<(String, i32)> {
        caspar_preview::frozen_outputs::FrozenOutputs::instance()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .frozen_channels()
    }
    fn latest_stable_release(&self) -> Option<String> {
        self.help?.latest_stable_release()
    }
    fn is_newer_version(&self, candidate: &str, running: &str) -> bool {
        caspar_common::server_releases::is_newer_version(candidate, running)
    }
    fn server_executable(&self, server: &str) -> Option<String> {
        self.help?.server_executable(server)
    }
    fn process_control(&self) -> &dyn ProcessControl {
        // Only the real client's servers are started and stopped; the mock
        // servers of the examples are not on this machine.
        if self.services.is_some() {
            &crate::host::help::SystemProcesses
        } else {
            &NoProcesses
        }
    }
    fn open_server_config(&mut self, server: &str) {
        self.server_configs.push(server.to_string());
    }
    fn open_server_download(&mut self, server: &str) {
        self.server_downloads.push(server.to_string());
    }
}

impl ActivityHost for ShellHost<'_> {
    fn now_ms(&self) -> i64 {
        ShellHost::now_ms(self)
    }
    fn save_setting(&mut self, name: &str, value: &str) {
        self.save(name, value);
    }
    fn set_big_bold_mode(&mut self, _active: bool) {}
}

impl ClockHost for ShellHost<'_> {
    fn now_utc(&self) -> chrono::DateTime<chrono::Utc> {
        self.now
    }
    fn save_setting(&mut self, name: &str, value: &str) {
        self.save(name, value);
    }
    fn save_collapsed(&mut self, collapsed: bool) {
        self.save_panel_collapsed("Clock", collapsed);
    }
}

/// The HTTP log stores its collapsed state under its own id.
pub struct HttpLogHostOf<'a, 'b>(pub &'a mut ShellHost<'b>);

impl HttpLogHost for HttpLogHostOf<'_, '_> {
    fn save_setting(&mut self, name: &str, value: &str) {
        self.0.save(name, value);
    }
    fn save_collapsed(&mut self, collapsed: bool) {
        self.0.save_panel_collapsed("HttpLog", collapsed);
    }
}

/// The performance panel stores its collapsed state under its own id, and
/// shows the Sheets reads by key with their per-minute limit.
pub struct PerformanceHostOf<'a, 'b>(pub &'a mut ShellHost<'b>, pub (Vec<SheetsKeyUsage>, i32));

impl PerformanceHost for PerformanceHostOf<'_, '_> {
    fn now_ms(&self) -> i64 {
        self.0.now_ms()
    }
    fn sheets_usage(&self) -> Vec<SheetsKeyUsage> {
        self.1 .0.clone()
    }
    fn sheets_quota_limit(&self) -> i32 {
        self.1 .1
    }
    fn save_collapsed(&mut self, collapsed: bool) {
        self.0.save_panel_collapsed("Performance", collapsed);
    }
}

/// `RundownAudioWidget::fireProgressEvent`'s `PlaybackProgressEvent`:
/// the time from the in point (`oscTime - oscClip`), and the server's
/// paused and loop flags.
fn audio_progress_event(
    channel: i32,
    videolayer: i32,
    shown: String,
    update: &caspar_onair::MovieOscUpdate,
) -> caspar_core::events::PlaybackProgressEvent {
    caspar_core::events::PlaybackProgressEvent {
        channel,
        videolayer,
        label: shown,
        item_type: "AUDIO".into(),
        time: update.progress_time(),
        total_time: update.total_time,
        clip: update.clip,
        total_clip: update.total_clip,
        fps: update.frames_per_second,
        paused: update.paused,
        looping: update.looping,
    }
}

/// `RundownFileRecorderWidget::updateOscWidget`'s `PlaybackProgressEvent`:
/// layer 0, the frame count as the time, no length or clip.
fn recorder_progress_event(
    channel: i32,
    shown: String,
    update: &caspar_onair::RecorderOscUpdate,
) -> caspar_core::events::PlaybackProgressEvent {
    caspar_core::events::PlaybackProgressEvent {
        channel,
        videolayer: 0,
        label: shown,
        item_type: "RECORDER".into(),
        time: f64::from(update.frames),
        total_time: 0.0,
        clip: 0.0,
        total_clip: 0.0,
        fps: update.frames_per_second,
        paused: false,
        looping: false,
    }
}

/// What an on-air report that only says where something is now is about:
/// a newer one of the same key replaces it in the queue
/// ([`HostedPanels::queue_onair_events`]). `None` for every other event,
/// which all wait in order.
#[derive(Debug, PartialEq)]
enum Latest {
    Movie(caspar_rundown::ItemId),
    Audio(caspar_rundown::ItemId),
    Recorder(caspar_rundown::ItemId),
    Countdown { channel: i32, videolayer: i32 },
}

fn latest_only(event: &caspar_onair::Event) -> Option<Latest> {
    use caspar_onair::{Event, Output};
    match event {
        Event::Item(Output::MovieProgress { item, .. }) => Some(Latest::Movie(*item)),
        Event::Item(Output::AudioProgress { item, .. }) => Some(Latest::Audio(*item)),
        Event::Item(Output::RecorderProgress { item, .. }) => Some(Latest::Recorder(*item)),
        Event::Item(Output::AutoLoopCountdown(c)) => Some(Latest::Countdown {
            channel: c.channel,
            videolayer: c.videolayer,
        }),
        Event::Send { .. } | Event::Rundown(_) | Event::Item(_) | Event::Fault { .. } => None,
    }
}

/// `AutoLoopController`'s `AutoLoopCountdownEvent`, from a rundown row or
/// a Shotbox copy alike.
fn auto_loop_countdown_event(
    countdown: caspar_rundown::autoloop::AutoLoopCountdown,
) -> caspar_core::events::AutoLoopCountdownEvent {
    caspar_core::events::AutoLoopCountdownEvent {
        channel: countdown.channel,
        videolayer: countdown.videolayer,
        label: countdown.label,
        item_type: countdown.item_type,
        remaining_seconds: countdown.remaining,
        total_seconds: countdown.delay_seconds,
        active: countdown.active,
    }
}

/// A Shotbox copy's key in `FrozenOutputs`: the top bit set, so it never
/// meets a rundown row's.
fn shot_frozen_source(key: u64) -> u64 {
    (1 << 63) | key
}

/// The row's key in `FrozenOutputs` (the original's widget pointer): its tab
/// and its id together, as ids are only unique within a tab.
fn frozen_source(at: TabItem) -> u64 {
    (at.tab.0 << 40) ^ at.item.raw()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn shell() -> Shell {
        Shell::new(Config::schema_defaults(), false)
    }

    #[test]
    fn an_opened_rundown_with_remote_triggering_on_ticks_the_menu() {
        use caspar_panel_rundown::RundownViewModel;
        use caspar_rundown_io::Tab as FileTab;
        let shell = shell();
        let mut hosted = HostedPanels::new(&shell.config, None, false);
        hosted.rundown.model = crate::rundown_vm::CoreRundownVm::in_memory();
        let tab = hosted.rundown.model.active_tab().unwrap();
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<items>
    <allowremotetriggering>true</allowremotetriggering>
    <item>
        <type>STILL</type>
        <devicename>Server</devicename>
        <label>Card</label>
        <name>CARD</name>
    </item>
</items>
"#;
        let entry = hosted.rundown.model.workspace_mut().tab_mut(tab).unwrap();
        FileTab::paste(entry, xml).unwrap();
        // The tab's player drains the rundown's effects before the
        // workspace looks at them, as the window's frame does.
        hosted.play(None);
        let now = chrono::Local
            .with_ymd_and_hms(2026, 12, 10, 9, 0, 0)
            .unwrap();
        hosted.pump(now, None);
        hosted.rundown.model.settle();
        let view = hosted.rundown.model.view();
        let shown = &view.panes[0].tabs[0];
        assert!(shown.allow_remote_triggering);
        assert!(hosted.rundown.model.rundown().allow_remote_triggering());
    }

    #[test]
    fn a_frozen_clip_shows_its_badge_flashes_its_channel_and_says_so() {
        use caspar_panel_rundown::RundownViewModel;
        use caspar_preview::frozen_outputs::FrozenOutputs;
        let shell = shell();
        let mut hosted = HostedPanels::new(&shell.config, None, false);
        hosted.rundown.model = crate::rundown_vm::CoreRundownVm::demo();
        let tab = hosted.rundown.model.active_tab().unwrap();
        let first = hosted.rundown.model.rundown().tree().top_level()[0];
        let label = hosted
            .rundown
            .model
            .rundown()
            .tree()
            .item(first)
            .label
            .clone();
        // A server name no other test uses: the table is the process's.
        let event = hosted
            .frozen(TabItem::new(tab, first), "Frozen Test", 3, true)
            .unwrap();
        assert_eq!(
            event.message,
            format!("FROZEN: {label} on Frozen Test channel 3 has not moved for three seconds")
        );
        assert_eq!((event.timeout, event.is_error), (8000, true));
        assert!(FrozenOutputs::instance()
            .lock()
            .unwrap()
            .is_frozen("Frozen Test", 3));
        let row = |hosted: &HostedPanels| {
            let view = hosted.rundown.model.view();
            view.panes[0].tabs[0]
                .items
                .iter()
                .find(|i| i.id.0 == first.raw())
                .map(|i| i.frozen)
        };
        assert_eq!(row(&hosted), Some(true));

        assert!(hosted
            .frozen(TabItem::new(tab, first), "Frozen Test", 3, false)
            .is_none());
        assert!(!FrozenOutputs::instance()
            .lock()
            .unwrap()
            .is_frozen("Frozen Test", 3));
        assert_eq!(row(&hosted), Some(false));
    }

    fn host<'a>(shell: &'a mut Shell, timed: &'a mut TimedLocks, ms: i64) -> ShellHost<'a> {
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

    // difference: ui/server-start-stop-offered-only-real
    #[test]
    fn without_a_database_no_server_is_started_or_stopped() {
        let mut s = shell();
        let mut timed = TimedLocks::new();
        let h = host(&mut s, &mut timed, 0);
        let control = ServerStatusHost::process_control(&h);
        assert!(!control.supported());
        assert!(control.running_named("casparcg").is_empty());
        assert!(!control.terminate(1));
    }

    // difference: ui/server-status-s-process-control-sheet
    #[test]
    fn channel_locks_are_the_shells_and_draw_its_border() {
        let mut s = shell();
        let mut timed = TimedLocks::new();
        let mut h = host(&mut s, &mut timed, 1_000);
        h.toggle_channel_lock("Studio A", 1);
        assert!(h.is_channel_locked("Studio A", 1));
        assert!(!h.is_channel_locked("Studio A", 2));
        h.toggle_global_channel_lock(2);
        assert!(h.is_channel_locked("Studio A", 2));
        assert!(h.is_global_locked(2));
        assert_eq!(
            s.lock_label().as_deref(),
            Some("\u{1f512} Locked: Ch1, Ch2")
        );
    }

    #[test]
    fn a_timed_lock_runs_out() {
        let mut s = shell();
        let mut timed = TimedLocks::new();
        {
            let mut h = host(&mut s, &mut timed, 1_000);
            h.set_timed_channel_lock("Studio A", 1, 30);
            assert!(h.is_timed_lock("Studio A", 1));
            assert_eq!(h.remaining_lock_seconds("Studio A", 1), 30);
        }
        {
            let mut h = host(&mut s, &mut timed, 31_000);
            h.expire_timed_locks();
            assert!(!h.is_channel_locked("Studio A", 1));
        }
        assert!(s.locked.is_empty());
        assert!(timed.is_empty());
    }

    #[test]
    fn preview_and_autostep_are_the_shells() {
        let mut s = shell();
        let mut timed = TimedLocks::new();
        let mut h = host(&mut s, &mut timed, 0);
        h.set_preview_mode(true);
        h.set_autostep_mode(true);
        assert!(s.preview_mode && s.autostep);
    }

    #[test]
    fn settings_and_collapsed_state_go_to_the_configuration() {
        let mut s = shell();
        let mut timed = TimedLocks::new();
        let mut h = host(&mut s, &mut timed, 0);
        ActivityHost::save_setting(&mut h, "BigBoldMode", "true");
        ClockHost::save_collapsed(&mut h, true);
        HttpLogHostOf(&mut h).save_collapsed(true);
        PerformanceHostOf(&mut h, (Vec::new(), 60)).save_collapsed(false);
        let h_writes = std::mem::take(&mut h.writes);
        assert_eq!(s.config.get("BigBoldMode"), "true");
        assert_eq!(s.config.get("PanelCollapsed_Clock"), "true");
        assert_eq!(s.config.get("PanelCollapsed_HttpLog"), "true");
        assert_eq!(s.config.get("PanelCollapsed_Performance"), "");
        // Each write is also kept for the window to put in the database.
        let names: Vec<&str> = h_writes.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            [
                "BigBoldMode",
                "PanelCollapsed_Clock",
                "PanelCollapsed_HttpLog",
                "PanelCollapsed_Performance"
            ]
        );
    }

    #[test]
    fn panels_read_their_settings_from_the_configuration() {
        let mut config = Config::schema_defaults();
        config.set("PanelCollapsed_Clock", "true");
        config.set("BigBoldMode", "true");
        let panels = HostedPanels::new(&config, None, false);
        assert!(panels.activity.model.settings.big_bold);
        let _ = panels;
    }

    /// A Library refresh (what LibraryManager fires once a server's list
    /// changed) is applied in the pump and flagged, so the window draws it at
    /// once instead of at its idle poll (item 427; what the panel keeps
    /// across it is caspar-panel-library's refresh oracle test). Other bus
    /// traffic does not ask for a frame.
    #[test]
    fn a_library_refresh_asks_for_a_frame_at_once() {
        use caspar_panel_library::Page;
        let services =
            Services::start(&caspar_core::client::DatabaseSource::Memory).expect("database");
        let db = services.core.database.clone();
        db.insert_device(&caspar_db::DeviceModel {
            name: "Studio".into(),
            address: "127.0.0.1".into(),
            port: 5250,
            shadow: "No".into(),
            ..Default::default()
        })
        .expect("device");
        let clip = |name: &str| caspar_db::LibraryModel {
            name: name.into(),
            label: name.into(),
            device_name: "Studio".into(),
            r#type: "MOVIE".into(),
            ..Default::default()
        };
        let clips: Vec<_> = (0..50).map(|i| clip(&format!("CLIP{i:02}"))).collect();
        db.update_library_media("127.0.0.1", &[], &clips);

        let mut panels = HostedPanels::new(&Config::schema_defaults(), Some(&services), false);
        panels.pump(chrono::Local::now(), Some(&services));
        let Library::Db { panel, .. } = &mut panels.library else {
            panic!("a database Library");
        };
        panel.set_page(Page::Movie);
        assert_eq!(panel.tree(Page::Movie).rows.len(), 50);

        // Nothing for the Library: no frame asked for.
        services
            .core
            .events
            .fire(caspar_core::events::StatusbarEvent::new("hello"));
        panels.pump(chrono::Local::now(), Some(&services));
        assert!(!panels.library_changed);

        // The server gained a clip.
        db.update_library_media("127.0.0.1", &[], &[clip("AAA")]);
        services
            .core
            .events
            .fire(caspar_core::events::MediaChangedEvent::default());
        panels.pump(chrono::Local::now(), Some(&services));
        assert!(panels.library_changed);
        let Library::Db { panel, .. } = &panels.library else {
            panic!("a database Library");
        };
        assert_eq!(panel.tree(Page::Movie).rows.len(), 51);
        assert_eq!(panel.page(), Page::Movie);

        panels.pump(chrono::Local::now(), Some(&services));
        assert!(!panels.library_changed);
    }

    /// With a database the Library reads it and the Server Status buttons
    /// reach the device manager.
    #[test]
    fn with_a_database_the_panels_run_on_the_client() {
        let services =
            Services::start(&caspar_core::client::DatabaseSource::Memory).expect("database");
        let mut panels = HostedPanels::new(&Config::schema_defaults(), Some(&services), false);
        assert!(matches!(panels.library, Library::Db { .. }));
        panels.pump(chrono::Local::now(), Some(&services));
        let mut s = shell();
        let mut timed = TimedLocks::new();
        let mut h = host(&mut s, &mut timed, 0);
        h.services = Some(&services);
        h.toggle_global_channel_lock(3);
        assert!(h.is_global_locked(3));
        assert!(services.core.devices.global_locked_channels().contains(&3));
        // The lock playout obeys is the device manager's; the border follows it.
        assert_eq!(h.shell.locked.get(&3), Some(&vec![ALL.to_string()]));
        services.core.devices.toggle_global_channel_lock(3);
        h.sync_locks();
        assert!(h.shell.locked.is_empty());
        // No servers in a new database: connecting one that does not exist
        // is a no-op, not a status-bar note.
        h.connect("Nowhere");
        assert!(s.status.is_empty(), "{:?}", s.status);
    }

    /// The STEP button, its menu entry and hotkey set the shell's flag;
    /// the window passes it to `EventManager::setAutostepMode`, which the
    /// rundowns' playout reads (`getAutostepMode`).
    #[test]
    fn step_reaches_the_event_manager() {
        let services =
            Services::start(&caspar_core::client::DatabaseSource::Memory).expect("database");
        let mut panels = HostedPanels::new(&Config::schema_defaults(), Some(&services), false);
        assert!(!services.core.events.autostep_mode());
        panels.autostep_mode(true, Some(&services));
        assert!(services.core.events.autostep_mode());
        panels.autostep_mode(false, Some(&services));
        assert!(!services.core.events.autostep_mode());
    }

    /// The Shotbox's `previewRequested()` is the PVW toggle or the preview
    /// modifier held, as the rundown's `shouldPreviewRedirect()` is.
    #[test]
    fn the_preview_modifier_asks_for_preview_like_the_toggle() {
        let mut s = shell();
        assert!(!s.preview_redirect());
        s.preview_modifier_held = true;
        assert!(s.preview_redirect());
        s.preview_modifier_held = false;
        s.preview_mode = true;
        assert!(s.preview_redirect());
    }

    fn labels(panels: &HostedPanels) -> Vec<String> {
        let r = panels.rundown.model.rundown();
        r.tree()
            .top_level()
            .iter()
            .map(|&id| r.tree().item(id).label.clone())
            .collect()
    }

    /// A double click in the Library adds a rundown row (`AddRudnownItemEvent`),
    /// on a preset pastes the preset (`AddPresetItemEvent`), without a database.
    #[test]
    fn library_double_clicks_reach_the_rundown() {
        use caspar_panel_library::{Page, PresetModel};
        let mut panels = HostedPanels::new(&Config::schema_defaults(), None, false);
        let Library::Mock(panel) = &mut panels.library else {
            panic!("no database: the mock Library")
        };
        panel.view_model_mut().presets.push(PresetModel {
            id: 1,
            name: "Opener".into(),
            value: "<items><item><type>STILL</type><label>logo</label></item></items>".into(),
        });
        panel.load_library();
        MockViewModel::deliver(panel);
        // Tools > Video, the first row under the first category.
        let video = (0..panel.tree(Page::Tools).rows.len())
            .find(|&r| panel.tree(Page::Tools).rows[r].text(0) == "Video")
            .expect("Video tool");
        panel.double_click(Page::Tools, video);
        panel.double_click(Page::Preset, 0);
        panels.pump(chrono::Local::now(), None);
        assert_eq!(labels(&panels), ["Video", "logo"]);
    }

    /// Without a database there is no bus: a Library click goes to the
    /// Inspector directly. With one, the Inspector hears it on the bus, so
    /// the Library's own requests never carry it.
    #[test]
    fn a_library_selection_reaches_the_inspector_without_a_database() {
        use caspar_panel_library::{LibraryEvent, LibraryModel};
        let model = LibraryModel {
            name: "AMB".into(),
            r#type: "MOVIE".into(),
            ..LibraryModel::default()
        };
        assert_eq!(
            LibraryRequest::from_panel(&LibraryEvent::LibraryItemSelected(model.clone())),
            Some(LibraryRequest::Selected(model.clone()))
        );
        assert_eq!(
            LibraryRequest::from_event(&caspar_panel_library::bridge::to_core(
                LibraryEvent::LibraryItemSelected(model)
            )),
            None
        );

        let mut panels = HostedPanels::new(&Config::schema_defaults(), None, false);
        let Library::Mock(panel) = &mut panels.library else {
            panic!("no database: the mock Library")
        };
        panel.load_library();
        MockViewModel::deliver(panel);
        // Tools > Video, a row that selects an item.
        let page = caspar_panel_library::Page::Tools;
        let video = (0..panel.tree(page).rows.len())
            .find(|&r| panel.tree(page).rows[r].text(0) == "Video")
            .expect("Video tool");
        panel.click(page, video, Default::default());
        panels.pump(chrono::Local::now(), None);
        assert_eq!(panels.inspector.library_selections_waiting(), 1);
    }

    /// With a database, rows and presets reach the tabs through the window's
    /// own bus subscription (`App::rundown_tabs` hands every event to
    /// `CoreRundownVm::handle_event`), not through the Library's: each lands
    /// once.
    #[test]
    fn library_requests_go_through_the_bus_with_a_database() {
        use caspar_core::events::{AddPresetItemEvent, AddRundownItemEvent, AddTemplateDataEvent};
        let services =
            Services::start(&caspar_core::client::DatabaseSource::Memory).expect("database");
        let mut panels = HostedPanels::new(&Config::schema_defaults(), Some(&services), false);
        panels.pump(chrono::Local::now(), Some(&services));
        let mut window_bus = services.core.events.subscribe();
        let events = &services.core.events;
        events.fire(AddRundownItemEvent::new(
            caspar_panel_library::LibraryModel::new(
                0,
                "AMB",
                "AMB",
                "Studio",
                "MOVIE",
                0,
                "00:00:10:00",
            ),
        ));
        events.fire(AddPresetItemEvent::new(
            "<items><item><type>STILL</type><label>logo</label></item></items>".to_string(),
        ));
        events.fire(AddTemplateDataEvent::new("weather", true));
        panels.pump(chrono::Local::now(), Some(&services));
        assert!(
            labels(&panels).is_empty(),
            "the Library's path adds no rows"
        );
        for event in window_bus.drain() {
            panels.rundown.model.handle_event(&event);
        }
        assert_eq!(labels(&panels), ["AMB", "logo"]);
        panels.pump(chrono::Local::now(), Some(&services));
        assert_eq!(labels(&panels).len(), 2);
    }

    #[test]
    fn status_messages_reach_the_status_bar() {
        let mut config = Config::schema_defaults();
        config.set("x", "y");
        let mut panels = HostedPanels::new(&config, None, false);
        let now = chrono::Local::now();
        panels.post_status(
            vec![
                StatusMessage::timed("first", 1000),
                StatusMessage::new("second").important(),
            ],
            now,
        );
        let current = panels
            .status_bar
            .model
            .current(panels.mono.now_ms())
            .cloned()
            .unwrap();
        assert_eq!(current.message, "second");
        assert!(current.is_error);
        assert_eq!(panels.status_bar.model.history().count(), 2);
    }

    /// Work item 296: the original cleared a status message with a QTimer
    /// and counted the Duration panel down with a QElapsedTimer, both
    /// monotonic. The wall clock jumping (NTP, an operator setting the time)
    /// neither keeps a message up nor ends a countdown early.
    #[test]
    fn status_timeouts_and_duration_ignore_wall_clock_jumps() {
        let config = Config::schema_defaults();
        let mut panels = HostedPanels::new(&config, None, false);
        let at = |h| {
            chrono::Local
                .with_ymd_and_hms(2026, 12, 10, h, 0, 0)
                .unwrap()
        };
        panels.post_status(vec![StatusMessage::timed("saved", 3000)], at(20));
        // The clock goes back an hour: the message still goes after 3 s.
        panels.pump(at(19), None);
        panels.mono.advance(2000);
        assert!(panels
            .status_bar
            .model
            .current(panels.mono.now_ms())
            .is_some());
        panels.mono.advance(1500);
        assert!(panels
            .status_bar
            .model
            .current(panels.mono.now_ms())
            .is_none());

        // A 10 s countdown, then the clock jumps forward a day: still 10 s.
        panels
            .duration
            .duration_changed(DurationChanged { duration: 10_000 }, panels.mono.now_ms());
        panels.pump(at(20) + chrono::Duration::days(1), None);
        panels.mono.advance(4000);
        let left = panels.duration.remaining(panels.mono.now_ms()).unwrap();
        assert!((5_900..=6_000).contains(&left), "{left} ms left");
    }
}

/// The status bar line for a caught fault in the on-air engine.
fn fault_text(label: Option<&str>) -> String {
    match label {
        Some(label) => format!(
            "\"{label}\" stopped after an error; play it again to retry. The rest of the rundown carries on (see the client log)."
        ),
        None => "The on-air engine hit an error; playout carries on (see the client log).".to_string(),
    }
}

/// The STOPPED badge's hover text.
fn stopped_text(now: chrono::DateTime<chrono::Local>, message: &str) -> String {
    format!(
        "Stopped after an error at {}. Play it again to retry; the rest of the rundown carries on.\n{message}",
        now.format("%H:%M:%S")
    )
}

#[cfg(test)]
mod fault_tests {
    #[test]
    fn fault_text_names_the_row() {
        assert!(super::fault_text(Some("Intro")).starts_with("\"Intro\" stopped after an error"));
        assert!(super::fault_text(None).contains("playout carries on"));
    }
}

#[cfg(test)]
mod stop_all_tests {
    use std::sync::{Arc, Mutex};

    use caspar_commands::Command;
    use caspar_onair::{Event, Output};
    use caspar_rundown::{ActionSource, Place, PlayoutType};

    use crate::config::Config;
    use crate::rundown_vm::CoreRundownVm;

    #[derive(Clone, Default)]
    struct Recorder(Arc<Mutex<Vec<String>>>);

    impl caspar_onair::Env for Recorder {
        fn targets(&self, device: &str) -> caspar_playout::Targets {
            caspar_playout::Targets {
                primary: (device == "Studio A")
                    .then(|| caspar_playout::DeviceTarget::new("Studio A", true, 0)),
                shadows: Vec::new(),
            }
        }

        fn channel_fps(&self, _device: &str) -> Option<Vec<f64>> {
            Some(vec![25.0, 25.0])
        }

        fn settings(&self) -> caspar_onair::Settings {
            caspar_onair::Settings {
                delay_type: "Milliseconds".into(),
                duration_unit: "Milliseconds".into(),
                ..caspar_onair::Settings::default()
            }
        }
    }

    impl crate::onair_host::Servers for Recorder {
        fn send(&self, _device: &str, command: &str) {
            self.0.lock().unwrap().push(command.to_string());
        }

        // An address of its own: the OSC registry is the whole client's.
        fn address_of(&self, name: &str) -> Option<String> {
            (name == "Studio A").then(|| "127.0.0.77".to_string())
        }
    }

    fn looping_still(name: &str) -> caspar_rundown::Item<Command> {
        let mut item = crate::rundown_vm::new_item("STILL", name, name, "Studio A").unwrap();
        if let Command::Still(still) = &mut item.command {
            still.set_auto_loop(true);
        }
        item
    }

    /// The countdown rows the Activity panel was told to remove, by tab.
    fn removed(
        hosted: &mut crate::hosted::HostedPanels,
    ) -> Vec<(Option<caspar_rundown_tabs::TabId>, String)> {
        std::mem::take(&mut hosted.onair_events)
            .into_iter()
            .filter_map(|(tab, event)| match event {
                Event::Item(Output::AutoLoopCountdown(c)) if !c.active => Some((tab, c.label)),
                Event::Send { .. } | Event::Rundown(_) | Event::Item(_) | Event::Fault { .. } => {
                    None
                }
            })
            .collect()
    }

    fn play(hosted: &mut crate::hosted::HostedPanels, item: caspar_rundown::ItemId) {
        hosted.execute_playout(
            None,
            PlayoutType::Play,
            ActionSource::KeyPress,
            Some(item),
            false,
        );
        for _ in 0..3 {
            hosted.play(None);
        }
    }

    /// Item 321: a template row's play reaches the Sheets resolver
    /// (`noteTemplatePlayed`) with its server and template; the window used
    /// to drop the effect.
    #[test]
    fn a_played_template_row_names_its_server_and_template() {
        let mut vm = CoreRundownVm::default();
        let (template, still) = vm.edit(|r| {
            let mut item =
                crate::rundown_vm::new_item("TEMPLATE", "Lower third", "", "Studio A").unwrap();
            if let Command::Template(t) = &mut item.command {
                t.set_template_name("sheets/lower-third");
            }
            let template = r.insert_item(item, Place::AfterCurrent);
            let still = r.insert_item(looping_still("Still"), Place::AfterCurrent);
            (template, still)
        });
        let rundown = vm.rundown();
        assert_eq!(
            super::played_template(rundown, template),
            Some(("Studio A".to_string(), "sheets/lower-third".to_string()))
        );
        assert_eq!(super::played_template(rundown, still), None);
    }

    /// `RundownStopAutoLoopsWidget` fires `stopAllAutoLoops`, which every
    /// movie, still, template and group widget hears, whatever tab it is
    /// in: a Stop Auto-Loops row stops the loops of the other tabs too.
    #[test]
    fn a_stop_auto_loops_row_stops_the_loops_of_every_tab() {
        let config = Config::schema_defaults();
        let mut hosted = crate::hosted::HostedPanels::new(&config, None, false);
        let mut vm = CoreRundownVm::default();
        let (first, stop) = vm.edit(|r| {
            let first = r.insert_item(looping_still("First"), Place::AfterCurrent);
            let stop = r.insert_item(
                crate::rundown_vm::new_item("STOPAUTOLOOPS", "Stop", "", "Studio A").unwrap(),
                Place::AfterCurrent,
            );
            (first, stop)
        });
        let first_tab = vm.active_tab().unwrap();
        vm.handle_event(&caspar_core::events::Event::from(
            caspar_core::events::NewRundownEvent,
        ));
        let second_tab = vm.active_tab().unwrap();
        assert_ne!(first_tab, second_tab);
        let second = vm.edit(|r| r.insert_item(looping_still("Second"), Place::AfterCurrent));
        let _ = vm.take_effects();
        hosted.rundown.model = vm;
        let recorder = Recorder::default();
        let make = recorder.clone();
        hosted.outside_override = Some(Arc::new(move || crate::onair_host::Outside {
            servers: Box::new(make.clone()),
            host: Box::new(crate::onair_host::Offline),
            gpo: None,
            preview_redirect: false,
            runtime: None,
        }));

        // The second tab's still loops.
        play(&mut hosted, second);
        // The first tab's still loops, then its Stop Auto-Loops row plays.
        hosted.rundown.model.cycle_tab(false);
        assert_eq!(hosted.rundown.model.active_tab(), Some(first_tab));
        play(&mut hosted, first);
        assert!(removed(&mut hosted).is_empty());
        play(&mut hosted, stop);
        let mut gone = removed(&mut hosted);
        gone.sort();
        let mut want = vec![
            (Some(first_tab), "First".to_string()),
            (Some(second_tab), "Second".to_string()),
        ];
        want.sort();
        assert_eq!(gone, want);
        assert!(!recorder.0.lock().unwrap().is_empty());
    }

    /// `RundownAudioWidget::fireProgressEvent` and
    /// `RundownFileRecorderWidget::updateOscWidget` through the window: the
    /// Activity panel lists both, the audio row's clip goes to the live run
    /// sheet and the recorder row shows its time, red while it records.
    #[test]
    fn audio_and_recorder_rows_report_their_progress_in_the_window() {
        use caspar_osc::OscValue;
        let config = Config::schema_defaults();
        let mut hosted = crate::hosted::HostedPanels::new(&config, None, false);
        let mut vm = CoreRundownVm::default();
        let (bed, rec) = vm.edit(|r| {
            let mut bed = crate::rundown_vm::new_item("AUDIO", "", "BED", "Studio A").unwrap();
            bed.command.set_media_name("BED");
            let bed = r.insert_item(bed, Place::AfterCurrent);
            let rec = r.insert_item(
                crate::rundown_vm::new_item("FILERECORDER", "", "", "Studio A").unwrap(),
                Place::AfterCurrent,
            );
            (bed, rec)
        });
        let _ = vm.take_effects();
        let output = match caspar_onair::PlayoutSource::play_item(vm.rundown().tree().item(rec)) {
            Some(caspar_onair::PlayItem::FileRecorder(r)) => r.command.output,
            other => panic!("{other:?}"),
        };
        hosted.rundown.model = vm;
        let recorder = Recorder::default();
        let make = recorder.clone();
        hosted.outside_override = Some(Arc::new(move || crate::onair_host::Outside {
            servers: Box::new(make.clone()),
            host: Box::new(crate::onair_host::Offline),
            gpo: None,
            preview_redirect: false,
            runtime: None,
        }));
        let pump = |hosted: &mut crate::hosted::HostedPanels| {
            for _ in 0..3 {
                hosted.pump(chrono::Local::now(), None);
            }
        };
        let row = |hosted: &crate::hosted::HostedPanels, id: caspar_rundown::ItemId| {
            let view = caspar_panel_rundown::RundownViewModel::view(&hosted.rundown.model);
            let pane = &view.panes[view.focused_pane];
            pane.tabs[pane.current]
                .items
                .iter()
                .find(|item| item.id.0 == id.raw())
                .cloned()
                .expect("the row")
        };
        let (channel, layer) = {
            let bed = row(&hosted, bed);
            (bed.channel, bed.videolayer)
        };
        for (id, action) in [(bed, PlayoutType::Play), (rec, PlayoutType::PlayNow)] {
            hosted.execute_playout(None, action, ActionSource::KeyPress, Some(id), false);
            pump(&mut hosted);
        }
        let sent = recorder.0.lock().unwrap().clone();
        assert!(
            sent.iter()
                .any(|c| c.starts_with("PLAY ") && c.contains("\"BED\"")),
            "{sent:?}"
        );
        assert!(sent.iter().any(|c| c.starts_with("ADD ")), "{sent:?}");
        // Red before its first time, which hides it.
        assert_eq!(row(&hosted, rec).playback, None);

        let registry = caspar_core::ClientCore::osc_registry();
        let ip = "127.0.0.77";
        let layer_paths = caspar_onair::osc::filters(ip, channel, layer);
        registry.dispatch(&layer_paths[2], &[OscValue::Int(25), OscValue::Int(1)]);
        registry.dispatch(
            &layer_paths[1],
            &[OscValue::Double(0.0), OscValue::Double(30.0)],
        );
        registry.dispatch(
            &layer_paths[0],
            &[OscValue::Double(4.0), OscValue::Double(30.0)],
        );
        registry.dispatch(&layer_paths[3], &[OscValue::String("BED.WAV".into())]);
        let rec_paths = caspar_onair::osc::recorder_filters(ip, 1, &output);
        registry.dispatch(&rec_paths[1], &[OscValue::Double(25.0)]);
        registry.dispatch(&rec_paths[0], &[OscValue::Int(50)]);
        registry.dispatch(&rec_paths[2], &[OscValue::String(output.clone())]);
        pump(&mut hosted);

        let activity = &hosted.activity.model;
        let audio = activity
            .entry(&format!("{channel}:{layer}"))
            .expect("the audio row in the Activity panel");
        assert_eq!(
            (audio.item_type.as_str(), audio.label.as_str()),
            ("AUDIO", "BED")
        );
        let recording = activity
            .entry("1:0")
            .expect("the recorder in the Activity panel");
        assert_eq!(recording.item_type, "RECORDER");
        assert_eq!(recording.label, output, "no label: the file name");

        let bed_row = row(&hosted, bed);
        let clip = bed_row.audio_time.expect("the live run sheet's clip time");
        assert_eq!((clip.elapsed, clip.total), (4.0, 30.0));
        assert_eq!(bed_row.playback, None, "an audio row shows no time display");
        let rec_row = row(&hosted, rec).playback.expect("the recorder's time");
        assert!(rec_row.record_only && rec_row.recording);
        assert_eq!(rec_row.time_text, "00:00:50:00");

        hosted.execute_playout(
            None,
            PlayoutType::Stop,
            ActionSource::KeyPress,
            Some(rec),
            false,
        );
        pump(&mut hosted);
        let rec_row = row(&hosted, rec).playback.expect("still shown");
        assert!(!rec_row.recording, "white again once stopped");
    }

    /// The players run while the window is minimized and nothing reads
    /// what they report. A movie's, an audio row's and a File Recorder's
    /// progress, one per OSC set, used to queue without end until the
    /// window came back; now the newest of each row waits, and the panels
    /// get it once the window draws.
    #[test]
    fn progress_waiting_while_minimized_keeps_only_the_latest_per_row() {
        use caspar_osc::OscValue;
        let config = Config::schema_defaults();
        let mut hosted = crate::hosted::HostedPanels::new(&config, None, false);
        let mut vm = CoreRundownVm::default();
        // Channel 2, so no other test's OSC (the registry is the client's)
        // reaches these rows.
        let (clip, bed, rec) = vm.edit(|r| {
            let mut clip = crate::rundown_vm::new_item("MOVIE", "", "AMB", "Studio A").unwrap();
            clip.command.set_media_name("AMB");
            clip.command.base_mut().set_channel(2);
            clip.command.base_mut().set_videolayer(60);
            let clip = r.insert_item(clip, Place::AfterCurrent);
            let mut bed = crate::rundown_vm::new_item("AUDIO", "", "BED", "Studio A").unwrap();
            bed.command.set_media_name("BED");
            bed.command.base_mut().set_channel(2);
            bed.command.base_mut().set_videolayer(50);
            let bed = r.insert_item(bed, Place::AfterCurrent);
            let mut rec = crate::rundown_vm::new_item("FILERECORDER", "", "", "Studio A").unwrap();
            rec.command.base_mut().set_channel(2);
            let rec = r.insert_item(rec, Place::AfterCurrent);
            (clip, bed, rec)
        });
        let _ = vm.take_effects();
        let output = match caspar_onair::PlayoutSource::play_item(vm.rundown().tree().item(rec)) {
            Some(caspar_onair::PlayItem::FileRecorder(r)) => r.command.output,
            other => panic!("{other:?}"),
        };
        hosted.rundown.model = vm;
        let recorder = Recorder::default();
        let make = recorder.clone();
        hosted.outside_override = Some(Arc::new(move || crate::onair_host::Outside {
            servers: Box::new(make.clone()),
            host: Box::new(crate::onair_host::Offline),
            gpo: None,
            preview_redirect: false,
            runtime: None,
        }));
        for (id, action) in [
            (clip, PlayoutType::PlayNow),
            (bed, PlayoutType::Play),
            (rec, PlayoutType::PlayNow),
        ] {
            hosted.execute_playout(None, action, ActionSource::KeyPress, Some(id), false);
            hosted.pump(chrono::Local::now(), None);
        }

        // Minimized: only `play` runs, for 500 OSC frames.
        let registry = caspar_core::ClientCore::osc_registry();
        let ip = "127.0.0.77";
        let movie = caspar_onair::osc::filters(ip, 2, 60);
        let audio = caspar_onair::osc::filters(ip, 2, 50);
        let rec_paths = caspar_onair::osc::recorder_filters(ip, 2, &output);
        for frame in 1..=500 {
            let time = 0.02 * f64::from(frame);
            for (paths, name) in [(&movie, "AMB.mov"), (&audio, "BED.wav")] {
                registry.dispatch(&paths[2], &[OscValue::Int(25), OscValue::Int(1)]);
                registry.dispatch(&paths[0], &[OscValue::Double(time), OscValue::Double(30.0)]);
                registry.dispatch(&paths[3], &[OscValue::String(name.into())]);
            }
            registry.dispatch(&rec_paths[1], &[OscValue::Double(25.0)]);
            registry.dispatch(&rec_paths[0], &[OscValue::Int(frame)]);
            registry.dispatch(&rec_paths[2], &[OscValue::String(output.clone())]);
            hosted.play(None);
        }
        let mut movie_times = Vec::new();
        let mut audio_times = Vec::new();
        let mut recorder_frames = Vec::new();
        for (_, event) in &hosted.onair_events {
            match event {
                Event::Item(Output::MovieProgress { item, update }) if *item == clip => {
                    movie_times.push(update.time)
                }
                Event::Item(Output::AudioProgress { item, update, .. }) if *item == bed => {
                    audio_times.push(update.time)
                }
                Event::Item(Output::RecorderProgress { item, update }) if *item == rec => {
                    recorder_frames.push(update.frames)
                }
                Event::Send { .. } | Event::Rundown(_) | Event::Item(_) | Event::Fault { .. } => {}
            }
        }
        assert_eq!(movie_times, [10.0]);
        assert_eq!(audio_times, [10.0]);
        assert_eq!(recorder_frames, [500]);
        assert!(
            hosted.onair_events.len() < 50,
            "{} events waiting",
            hosted.onair_events.len()
        );

        // Back on screen: the panels take the latest.
        hosted.pump(chrono::Local::now(), None);
        assert!(hosted.onair_events.is_empty());
        let recording = hosted
            .activity
            .model
            .entry("2:0")
            .expect("the recorder in the Activity panel");
        assert_eq!(recording.item_type, "RECORDER");
        assert!(hosted.activity.model.entry("2:60").is_some());
        assert!(hosted.activity.model.entry("2:50").is_some());
    }

    /// Two tabs with a looping still on channel 1 each, and the recorder
    /// as the servers. Returns (hosted, first tab, second tab, first tab's
    /// still, second tab's still).
    fn two_looping_tabs() -> (
        crate::hosted::HostedPanels,
        caspar_rundown_tabs::TabId,
        caspar_rundown_tabs::TabId,
        caspar_rundown::ItemId,
        caspar_rundown::ItemId,
    ) {
        let config = Config::schema_defaults();
        let mut hosted = crate::hosted::HostedPanels::new(&config, None, false);
        let mut vm = CoreRundownVm::default();
        let first = vm.edit(|r| r.insert_item(looping_still("First"), Place::AfterCurrent));
        let first_tab = vm.active_tab().unwrap();
        vm.handle_event(&caspar_core::events::Event::from(
            caspar_core::events::NewRundownEvent,
        ));
        let second_tab = vm.active_tab().unwrap();
        let second = vm.edit(|r| r.insert_item(looping_still("Second"), Place::AfterCurrent));
        let _ = vm.take_effects();
        hosted.rundown.model = vm;
        let recorder = Recorder::default();
        hosted.outside_override = Some(Arc::new(move || crate::onair_host::Outside {
            servers: Box::new(recorder.clone()),
            host: Box::new(crate::onair_host::Offline),
            gpo: None,
            preview_redirect: false,
            runtime: None,
        }));
        play(&mut hosted, second);
        hosted.rundown.model.cycle_tab(false);
        assert_eq!(hosted.rundown.model.active_tab(), Some(first_tab));
        play(&mut hosted, first);
        assert!(removed(&mut hosted).is_empty());
        (hosted, first_tab, second_tab, first, second)
    }

    /// What the window does with the frame's reports: the Activity panel
    /// and the other tabs hear `channelCleared`.
    fn pump(hosted: &mut crate::hosted::HostedPanels) {
        hosted.pump(chrono::Local::now(), None);
    }

    /// `fireChannelClearedEvent` reaches every rundown widget, whatever its
    /// tab: a Clear Output row in one tab stops the Auto-Loops on its
    /// channel in the others, and the Activity panel drops the channel's
    /// rows.
    #[test]
    fn a_clear_output_row_stops_the_loops_on_its_channel_in_every_tab() {
        let (mut hosted, first_tab, second_tab, _, _) = two_looping_tabs();
        let clear = hosted.rundown.model.edit(|r| {
            let mut item =
                crate::rundown_vm::new_item("CLEAROUTPUT", "Clear", "", "Studio A").unwrap();
            if let Command::ClearOutput(c) = &mut item.command {
                c.set_clear_channel(true);
            }
            r.insert_item(item, Place::AfterCurrent)
        });
        hosted.activity.model.channel_activity(
            &caspar_core::events::ChannelActivityEvent {
                channel: 1,
                videolayer: 10,
                label: "Second".into(),
                item_type: "STILL".into(),
                active: true,
            },
            0,
        );
        let rows = hosted.activity.model.len();
        play(&mut hosted, clear);
        // The firing tab's own loop stops at once.
        assert_eq!(removed_after_pump(&mut hosted, first_tab, second_tab), 2);
        assert_eq!(rows, 1);
        assert!(hosted.activity.model.is_empty());
    }

    /// The countdowns stopped, in the firing tab and in the other tab, as
    /// soon as the clear fired: no frame drawn (the window may be
    /// minimized). The window's next pump then sweeps the Activity panel.
    fn removed_after_pump(
        hosted: &mut crate::hosted::HostedPanels,
        first_tab: caspar_rundown_tabs::TabId,
        second_tab: caspar_rundown_tabs::TabId,
    ) -> usize {
        let mut stopped = removed_peek(hosted);
        stopped.sort();
        let mut want = vec![
            (Some(first_tab), "First".to_string()),
            (Some(second_tab), "Second".to_string()),
        ];
        want.sort();
        assert_eq!(stopped, want);
        pump(hosted);
        stopped.len()
    }

    /// The stopped countdowns waiting for the next pump, left in place.
    fn removed_peek(
        hosted: &mut crate::hosted::HostedPanels,
    ) -> Vec<(Option<caspar_rundown_tabs::TabId>, String)> {
        hosted
            .onair_events
            .iter()
            .filter_map(|(tab, event)| match event {
                Event::Item(Output::AutoLoopCountdown(c)) if !c.active => {
                    Some((*tab, c.label.clone()))
                }
                Event::Send { .. } | Event::Rundown(_) | Event::Item(_) | Event::Fault { .. } => {
                    None
                }
            })
            .collect()
    }

    /// F10-F12 on any row fire the same event (`executeCommand`'s clear
    /// branch): the other tabs' loops on that channel stop too.
    #[test]
    fn a_clear_key_stops_the_loops_on_its_channel_in_every_tab() {
        let (mut hosted, first_tab, second_tab, first, _) = two_looping_tabs();
        hosted.execute_playout(
            None,
            PlayoutType::ClearChannel,
            ActionSource::KeyPress,
            Some(first),
            false,
        );
        assert_eq!(removed_after_pump(&mut hosted, first_tab, second_tab), 2);
    }

    /// Ctrl+D through the window's rundown: the disabled row's loop stops.
    #[test]
    fn ctrl_d_stops_a_looping_rows_loop_in_the_window() {
        let (mut hosted, first_tab, _, first, _) = two_looping_tabs();
        hosted.rundown.model.edit(|r| {
            r.select(Some(first), &[first]);
            r.toggle_disable_selected_items();
        });
        for _ in 0..3 {
            hosted.play(None);
        }
        assert_eq!(
            removed(&mut hosted),
            [(Some(first_tab), "First".to_string())]
        );
    }
}
