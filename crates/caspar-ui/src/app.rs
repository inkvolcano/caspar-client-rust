//! The window: menu bar, docked panels, overlays (`MainWindow`).

// Item 321: a new variant of an event or effect enum must be handled or
// named as ignored here, never fall into a `_` arm.
#![deny(clippy::wildcard_enum_match_arm)]

use crate::color::ToColor32;
use caspar_common::mnemonic;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, FontId, LayerId, Order, Stroke, StrokeKind, Ui};

use std::collections::BTreeMap;

use crate::appearance::HeaderOwner;
use crate::config::Config;
use crate::dock::{self, Tab};
use crate::host::repository::{Handled, RepositoryHost};
use crate::host::rundown_file::{FileDialogs, NativeDialogs, NoStore, RundownFiles};
use crate::host::workspace_files::{TabFiles, WorkspaceTabs};
use crate::hosted::{HostedPanels, ShellHost, TimedLocks};
use crate::layout;
use crate::menu::{self, Command, Entry, Menu};
use crate::panels::{self, PanelContext, PanelKind, Panels};
use crate::services::{Services, WindowEvent};
use crate::settings_services::appearance as appearance_service;
use crate::shell::{Effect, Shell, StatusMessage};
use crate::shortcuts::{self, Action, Keyboard, Situation};
use crate::theme;
use crate::theme::menu_chrome::MenuChrome;
use caspar_common::panel_registry;

/// How long after start What's New is offered (`MainWindow`'s 10 s timer).
pub const WHATS_NEW_AFTER: Duration = Duration::from_secs(10);

/// What the binary hands the window (`CommandLineArgs` and the safe start).
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Settings to use instead of the database's (`Key=Value` on the command line).
    pub config: Option<Config>,
    /// Start in safe start.
    pub safe_start: bool,
    /// Start full screen.
    pub fullscreen: bool,
    /// A rundown to open at start.
    pub rundown: Option<String>,
    /// Start with a few example rows in the rundown (the example binary).
    pub demo: bool,
    /// Where the database is. With one, the window runs the real client
    /// (servers, library, Settings on the database); without, an empty window
    /// (examples and tests): no servers, no recent rundowns.
    pub database: Option<caspar_core::client::DatabaseSource>,
    /// The startup markers `main` began: swapped for the running marker once
    /// the window has been on screen five seconds.
    pub startup: Option<crate::startup::StartupGuard>,
    /// The last session did not close normally (`StartupGuard::DidNotClose`):
    /// said on the status bar.
    pub did_not_close: bool,
    /// Menu commands to run once the window is up, as if picked from the
    /// menu: the example binary's `--run=Settings`, for screenshot sweeps
    /// (tools/a11y/sweep.sh).
    pub start_commands: Vec<Command>,
    /// When `main` began its clock (`startClock`, after the startup guard):
    /// the start time is logged once the window is built.
    pub started_at: Option<Instant>,
    /// Only the bundled fonts, never the system's colour emoji
    /// (`crate::emoji_font`): for tests whose pictures must not depend on
    /// the machine's fonts, or on when the font search ends.
    pub no_system_emoji: bool,
    /// Never ask the OS for its screens, as on Wayland, which does not say:
    /// the layout is fitted to the monitor size egui reports. For tests whose
    /// layout must not depend on the machine's own monitor.
    pub no_os_screens: bool,
    /// The last start never finished (`StartupGuard::Last::StartFailed`) and
    /// Shift was not held: the window opens as `main`'s "did not finish
    /// starting" question first, and `safe_start` is its answer.
    pub ask_safe_start: bool,
}

/// A window step waiting for its file dialog, run again each pass until the
/// dialog is answered ([`crate::picker`]).
#[derive(Debug)]
enum Picking {
    /// A menu command whose handler asks for a file (Import/Export Preset).
    Command(Command),
    /// Export Run Sheet: what it asked with and the rundown it read when
    /// the dialog opened.
    RunSheet(Box<crate::host::sheets::RunSheetExport>),
    /// Export As-Run Log: the day chosen, its file asked for.
    AsRun(String),
}

/// What the window last told the rundowns about its connections: the server
/// names the rows use (as of a rows generation), whether each was connected,
/// and the GPI box.
#[derive(Default)]
struct ConnectionsSeen {
    revision: Option<u64>,
    names: Vec<String>,
    flags: Vec<bool>,
    gpi: Option<bool>,
}

/// The client's window: the shell, its panels and the running client, as an eframe app.
pub struct CasparApp {
    /// Rows and Library entries dragged to and from other programs.
    os_drags: crate::os_dnd::OsDrags,
    shell: Shell,
    menus: Vec<Menu>,
    keyboard: Keyboard,
    /// The application shortcuts' keys, for the dialog windows.
    application_keys: shortcuts::ApplicationKeys,
    /// Keys after a row move wait a frame ([`crate::key_order`]).
    key_order: crate::key_order::KeyOrder,
    last_modifiers: egui::Modifiers,
    /// An input method's open pre-edit: its keys reach no shortcut.
    composition: shortcuts::egui_input::Composition,
    /// The modifiers last seen in the Live window's keys.
    live_modifiers: egui::Modifiers,
    /// The modifiers egui held at the end of the last frame.
    frame_modifiers: egui::Modifiers,
    had_focus: bool,
    /// The panels, laid out as `rebuildLayout` lays them out.
    dock: dock::PanelDock,
    /// The window's minimum size from the layout (`QMainWindow`'s
    /// `minimumSizeHint`), and the one the window was last given with the
    /// scale it was given at.
    min_size: egui::Vec2,
    sent_min_size: Option<(egui::Vec2, f32)>,
    /// A layout rebuild the bus asked for while the window was hidden
    /// (minimized): done in the next frame, which knows the window's height.
    rebuild_pending: bool,
    /// Qt's own cursor pictures and WM_CLASS on the native window.
    native_cursors: crate::native_cursor::NativeCursors,
    /// The layout rows the panels' Size Mode / Anchor / Move / Span entries read.
    layout_menu_rows: crate::panel_menu::LayoutMenuRows,
    /// Where every panel was last drawn.
    places: Vec<(Tab, egui::Rect)>,
    /// What a dock cell adds to a panel's height, as last drawn.
    chrome: crate::dock::Chrome,
    /// The panels' collapsed states the dock was last built with.
    dock_collapsed: Vec<(&'static str, bool)>,
    started: Instant,
    start_commands: Vec<Command>,
    hosted: HostedPanels,
    /// The File menu's Open Recent submenu was open last frame: it reads
    /// the list again only when it opens (`openRecentMenuHovered`).
    recent_menu_open: bool,
    recent_menu_seen: bool,
    /// `constrainToScreen` (#50).
    screen: crate::window::ScreenClamp,
    /// The screen height the dock's panel heights were fitted to.
    fitted_to: i32,
    timed_locks: TimedLocks,
    help: crate::host::help::Help,
    /// What's New has still to be offered, [`WHATS_NEW_AFTER`] after start.
    whats_new_pending: bool,
    show_settings: bool,
    /// The widget that had the keys when the last frame ended. egui drops
    /// the focus on Esc before the frame's keys are read; an Esc a shortcut
    /// takes gives it back ([`Self::handle_keys`]).
    last_focus: Option<egui::Id>,
    /// A modal dialog was up when the last frame's keys were read.
    was_modal: bool,
    /// The shortcut context the last frame's keys were read in.
    #[cfg(test)]
    last_context: Option<shortcuts::map::Context>,
    styled: Option<(theme::Theme, f32, Option<theme::Palette>)>,
    /// The theme and section line the Library was last painted for.
    library_styled: Option<(theme::Theme, String)>,
    fullscreen: bool,
    services: Option<Services>,
    /// The markers, until the start counts as finished.
    startup: Option<crate::startup::StartupGuard>,
    /// The same markers, removed when the client closes normally.
    markers: Option<crate::startup::StartupGuard>,
    /// [`crate::shutdown`] has run.
    shut_down: bool,
    /// Status bar lines due once the window has been up a while.
    notices: Vec<(Duration, StatusMessage)>,
    /// Rundowns opened from the repository ([`crate::host::repository`]).
    repository: RepositoryHost,
    /// Menu entries switched on or off since the menus were built
    /// (`QAction::setEnabled`).
    menu_enabled: BTreeMap<Command, bool>,
    /// The startup line and, when asked for, the per-frame record.
    frame_stats: crate::frame_stats::FrameStats,
    /// The performance gates' first-frame hook ([`crate::perf`]).
    first_frame: crate::perf::FirstFrame,
    /// The cold-start gate's servers-connected and Library-listed marks.
    milestones: crate::perf::Milestones,
    /// The title last given to the window.
    window_title: Option<String>,
    /// Qt's Wayland frame, drawn here where the compositor draws none.
    wayland_frame: caspar_common::wayland_frame::Frame,
    /// Asks for a frame when the core has something for the window.
    waker: crate::repaint::RepaintWaker,
    /// The packaged-build smoke test's quit hook, when its variable is set.
    smoke: Option<crate::smoke::Smoke>,
    /// The rows' server names and which were connected, last frame.
    connections_seen: ConnectionsSeen,
    /// [`caspar_db::Database::devices_revision`] when the rows' channel frame
    /// rates and preview channels were last read.
    fps_read_at: Option<u64>,
    /// The visual sweep harness's area hook, when its variable is set.
    visual_areas: Option<crate::visual_areas::VisualAreas>,
    /// Menu entries whose text changed since the menus were built
    /// (`QAction::setText`): Undo and Redo name their step.
    menu_labels: BTreeMap<Command, String>,
    /// The menu bar title that was open or hovered on the last frame.
    lit_title: Option<usize>,
    /// macOS: the global menu bar, as the Qt client has it (item 280). The
    /// in-window bar is drawn only when there is none.
    #[cfg(target_os = "macos")]
    native_menu: Option<crate::native_menu::mac::NativeMenu>,
    /// The main window's focus widget, given back after dialogs and menus
    /// (item 283).
    focus_return: crate::focus_return::FocusReturn,
    /// The OS's wheel, double-click and drag numbers, as Qt reads them (item 282).
    habits: crate::pointer::Habits,
    /// When the native bar last read the recent rundowns.
    #[cfg(target_os = "macos")]
    recent_read: Option<Instant>,
    /// The menu bar by keyboard: the Alt tap and the bar's keys.
    menu_keys: crate::menu_keys::MenuKeys,
    /// Open, save, auto-save, recovery and the unsaved-changes prompts.
    files: RundownFiles<caspar_rundown_tabs::TabId>,
    /// The file state of every rundown tab.
    tab_files: TabFiles,
    /// The bus as the rundown tabs hear it, with a database.
    rundown_bus: Option<caspar_core::Subscription<caspar_core::events::Event>>,
    /// Events the rundown tabs fired themselves and will hear back on the
    /// bus; they have acted on them already.
    rundown_echo: std::collections::VecDeque<caspar_core::events::Event>,
    /// The rundown rows the remote-trigger subscriptions were last made
    /// for ([`CoreRundownVm::rows_generation`](crate::rundown_vm::CoreRundownVm::rows_generation)):
    /// walking every row of every tab each frame cost a large show
    /// milliseconds a frame.
    remote_synced: Option<u64>,
    /// Save as Preset...: the name dialog.
    preset_dialog: caspar_panel_library::PresetDialog,
    dialogs: Box<dyn FileDialogs>,
    /// Panels that panicked, shown as errors while playout carries on
    /// ([`crate::panel_guard`]).
    guard: crate::panel_guard::PanelGuard,
    /// Save as Preset from the selection of the rundown in front
    /// ([`crate::host::main_menu::SelectionFollower`]).
    selection_menu: crate::host::main_menu::SelectionFollower,
    /// File > Export As-Run Log... while its boxes are up.
    as_run_export: crate::host::as_run_export::AsRunExport,
    /// A window step waiting for its file dialog ([`crate::picker`]).
    picking: Option<Picking>,
    /// `App::ui` ran since the last `App::logic`: false while the window is
    /// hidden (eframe then runs only `logic`).
    drawn_since_logic: bool,
    /// The message box the window has up (`QMessageBox` from `MainWindow`).
    window_prompt: Option<(caspar_panel_settings::modal::Prompt, WindowPrompt)>,
    /// `ClientRestart::restart` after Settings: the window is closing so the
    /// client can start again.
    restarting: bool,
    /// Ctrl+F6 between panels (item 120).
    panel_focus: crate::a11y::PanelFocus,
    /// What the keyboard ran, for tests that drive the window with keys
    /// ([`CasparApp::record_keys`]).
    key_record: KeyRecord,
}

/// Whether the window keeps what its keys ran ([`CasparApp::record_keys`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeyRecording {
    /// Keys run their actions and nothing is kept (always, outside tests).
    #[default]
    Off,
    /// Keys run their actions, and each action is kept.
    Record,
    /// Each action a key comes to is kept and not run, so a test can press
    /// every shortcut in turn without Settings opening or a file closing in
    /// between.
    RecordOnly,
}

#[derive(Debug, Default)]
struct KeyRecord {
    mode: KeyRecording,
    ran: Vec<(Action, shortcuts::keys::Mods)>,
}

/// What a window message box is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WindowPrompt {
    /// An information box from [`Shell::notices`].
    Notice,
    /// `Restart the Client?` after Settings.
    Restart,
}

/// `MainWindow::showSettingsDialog`: the status line when the client was not
/// restarted after all.
pub const NOT_RESTARTED: &str = "The client was not restarted.";

/// The screen height the layout fits panels to when the OS does not say
/// (Wayland before the first frame).
const ASSUMED_SCREEN_HEIGHT: i32 = 1080;

/// `availableScreenHeight` as an int, as `rebuildLayout` passes it on.
fn screen_height(screen: &mut crate::window::ScreenClamp) -> i32 {
    screen
        .available_height()
        .map_or(ASSUMED_SCREEN_HEIGHT, |h| h.round() as i32)
}

fn build_dock(config: &Config, available_height: i32) -> dock::PanelDock {
    dock::PanelDock::new(layout::build(
        config,
        &Panels::new(config),
        available_height,
    ))
}

/// The window's minimum size for the layout `dock` holds
/// ([`crate::window_chrome::min_window_size`]).
/// The minimum size to give the window now, if any: when it changed, or when
/// the scale changed since it was last given (winit keeps it in physical
/// pixels). Remembers what it returns in `sent`.
fn min_size_to_send(
    sent: &mut Option<(egui::Vec2, f32)>,
    min_size: egui::Vec2,
    pixels_per_point: f32,
) -> Option<egui::Vec2> {
    if *sent == Some((min_size, pixels_per_point)) {
        return None;
    }
    *sent = Some((min_size, pixels_per_point));
    Some(min_size)
}

fn min_size_for(config: &Config, dock: &dock::PanelDock) -> egui::Vec2 {
    // ClockSettings::from_config's reading of ClockDualMode/ClockStacked.
    let dual = config.get("ClockDualMode");
    let clock_side_by_side =
        (dual.is_empty() || dual == "true") && config.get("ClockStacked") != "true";
    crate::window_chrome::min_window_size(dock.layout(), clock_side_by_side)
}

/// The window's minimum, no larger than the room its inside has once the
/// title bar and borders are counted in the work area (`max`,
/// [`ScreenClamp::max_inner`](crate::window::ScreenClamp::max_inner)). The C++ minimum wins over its maximum, so
/// on a screen smaller than the layout's minimum the C++ window runs off the
/// screen; the Rust one stays inside it and its columns are squeezed (nick's
/// choice, item 409).
fn fitting_min_size(min: egui::Vec2, max: Option<egui::Vec2>) -> egui::Vec2 {
    match max {
        Some(max) => min.min(max),
        None => min,
    }
}

/// How long after start a different screen height still re-fits the layout
/// on its own; later, only a layout rebuild does, as in the original.
const STARTUP_REFIT: Duration = Duration::from_secs(2);

impl CasparApp {
    /// `rebuildLayout`: the dock from the configuration, fitted to the
    /// window's screen, then `constrainToScreen`.
    fn rebuild_dock(&mut self, height: f32) {
        self.fitted_to = screen_height(&mut self.screen);
        let _ = height;
        // What the panels reported about themselves stays: they report it
        // again only when it changes.
        let overrides = std::mem::take(&mut self.dock.overrides);
        self.dock = build_dock(&self.shell.config, self.fitted_to);
        self.dock.overrides.content = overrides.content;
        self.dock.overrides.fixed = overrides.fixed;
        self.min_size = min_size_for(&self.shell.config, &self.dock);
        self.screen.request();
    }

    /// What a dock cell adds to a panel's height over the C++ panel's
    /// ([`crate::dock::Chrome::over`]), as last drawn. For tests and tools
    /// that compare heights with the C++ client.
    pub fn dock_chrome(&self) -> crate::dock::Chrome {
        self.chrome
    }

    /// Where every panel is on screen, as last drawn: the dock's leaves.
    /// For tests that check the layout the window shows.
    pub fn panel_places(&self) -> Vec<(Tab, egui::Rect)> {
        self.places.clone()
    }

    /// Builds the window from `options`.
    pub fn new(cc: &eframe::CreationContext<'_>, options: Options) -> Self {
        Self::build(&cc.egui_ctx, cc.gl.as_deref(), cc, options)
    }

    /// [`Self::new`] from the window's context: [`run`] builds the window in
    /// its first pass, behind the splash screen.
    /// `window` is eframe's window (the creation context, or a frame).
    pub fn build(
        ctx: &egui::Context,
        gl: Option<&eframe::glow::Context>,
        window: &dyn raw_window_handle::HasWindowHandle,
        options: Options,
    ) -> Self {
        let building = Instant::now();
        let waker = crate::repaint::RepaintWaker::new(ctx.clone());
        waker.install();
        ctx.set_fonts(theme::fonts());
        // ClearType like Qt on Windows, where the OpenGL context can blend it.
        theme::cleartype::allow(gl);
        if !options.no_system_emoji {
            crate::emoji_font::install(ctx);
        }
        // The rundown's reference images are PNG, JPEG, BMP or GIF bytes.
        egui_extras::install_image_loaders(ctx);
        // Spin boxes show numbers as Qt's system locale does (item 277).
        caspar_widgets::set_number_locale(ctx, crate::number_locale::system());
        // Context menus from the keyboard (Shift+F10 on Windows) and the
        // text fields' standard menu (work item 423).
        ctx.add_plugin(caspar_common::context_key::ContextMenus::new({
            let clipboard = crate::rundown_vm::ShellClipboard::default();
            move || caspar_rundown_tabs::clipboard::SystemClipboard::text(&clipboard)
        }));
        // Links open in the browser like QDesktopServices::openUrl.
        ctx.add_plugin(crate::open_url::OpenUrls::system());
        crate::rundown_vm::install_text_field_clipboard(ctx);
        let mut opened = None;
        let mut database_error = None;
        if let Some(source) = &options.database {
            match Services::open(source) {
                Ok(services) => opened = Some(services),
                Err(error) => database_error = Some(error),
            }
        }
        // windowClock: the window's own construction, after the database.
        let window_clock = Instant::now();
        let config = options.config.unwrap_or_else(|| {
            opened
                .as_ref()
                .map(settings_from)
                .unwrap_or_else(Config::schema_defaults)
        });
        // Main.cpp loadConfiguration: `-f`, or Settings > Start in fullscreen.
        // The screen clamp makes the window fullscreen on its first frame,
        // after putting it where Qt creates the C++ window, so that it fills
        // that screen and comes back there (ScreenClamp::start_fullscreen).
        let fullscreen = options.fullscreen || config.get("StartFullscreen") == "true";
        let mut shell = Shell::new(config, options.safe_start);
        let menus = menu::menu_bar();
        let keyboard = Keyboard::new(&shell.config, &menus);
        let mut screen = if options.no_os_screens {
            crate::window::ScreenClamp::with_source(Box::new(|| None))
        } else {
            crate::window::ScreenClamp::default()
        };
        if fullscreen {
            screen.start_fullscreen();
        }
        // QT_SCALE_FACTOR (egui's zoom, set before the app is made) makes
        // the screens that much smaller in points.
        screen.set_zoom(ctx.zoom_factor());
        let fitted_to = screen_height(&mut screen);
        let dock = build_dock(&shell.config, fitted_to);
        let min_size = min_size_for(&shell.config, &dock);
        let mut hosted = HostedPanels::new(&shell.config, opened.as_ref(), options.safe_start);
        if let Some(services) = opened.as_mut() {
            // An OSC trigger takes the next frame now, not the next timed one.
            let ctx = ctx.clone();
            services
                .remote_triggers()
                .set_waker(move || ctx.request_repaint());
        }
        let help = crate::host::help::Help::new(opened.as_ref());
        if options.demo {
            hosted.rundown.model = crate::rundown_vm::CoreRundownVm::demo();
            hosted
                .rundown
                .model
                .set_settings(appearance_service::display_settings(&shell.config));
        }
        // Main.cpp, 1.5 s after the window is up.
        let mut notices = Vec::new();
        if options.safe_start {
            notices.push((
                crate::startup::NOTICE_AFTER,
                StatusMessage::timed(crate::startup::safe_start_notice(), 30000).important(),
            ));
        } else if options.did_not_close {
            notices.push((
                crate::startup::NOTICE_AFTER,
                StatusMessage::timed(crate::startup::DID_NOT_CLOSE_NOTICE, 20000).important(),
            ));
        }
        if let Some(error) = database_error {
            shell.status.push(
                StatusMessage::sticky(format!("Unable to open database: {error}")).important(),
            );
        }
        // loadConfiguration: the command line, then Settings > General >
        // Start in fullscreen.
        // (Made fullscreen by the screen clamp, above.)
        let fullscreen = options.fullscreen || shell.config.get("StartFullscreen") == "true";
        // windowBuilt: the window's construction, before loadConfiguration.
        let window_built = window_clock.elapsed();
        let files = RundownFiles::new(
            caspar_settings::paths::home_path(),
            opened.is_some(),
            options.safe_start,
            Instant::now(),
        );
        let mut app = Self {
            shell,
            menus,
            keyboard,
            application_keys: shortcuts::ApplicationKeys::default(),
            key_order: Default::default(),
            last_modifiers: egui::Modifiers::NONE,
            composition: Default::default(),
            live_modifiers: egui::Modifiers::NONE,
            frame_modifiers: egui::Modifiers::NONE,
            had_focus: true,
            dock,
            min_size,
            sent_min_size: None,
            rebuild_pending: false,
            native_cursors: crate::native_cursor::NativeCursors::install(window),
            layout_menu_rows: crate::panel_menu::LayoutMenuRows::default(),
            places: Vec::new(),
            chrome: crate::dock::Chrome::DEFAULT,
            dock_collapsed: Vec::new(),
            started: Instant::now(),
            start_commands: {
                let mut commands = options.start_commands;
                commands.extend(crate::smoke::start_commands_from_env());
                commands
            },
            hosted,
            recent_menu_open: false,
            recent_menu_seen: false,
            screen,
            fitted_to,
            timed_locks: TimedLocks::new(),
            help,
            whats_new_pending: true,
            show_settings: false,
            last_focus: None,
            was_modal: false,
            #[cfg(test)]
            last_context: None,
            styled: None,
            library_styled: None,
            fullscreen,
            repository: match opened.as_ref().and_then(|s| s.core.handle()) {
                Some(handle) => RepositoryHost::on_runtime(handle),
                None => RepositoryHost::new(),
            },
            services: opened,
            markers: options.startup.clone(),
            startup: options.startup,
            shut_down: false,
            notices,
            menu_enabled: BTreeMap::new(),
            frame_stats: crate::frame_stats::FrameStats::new(),
            remote_synced: None,
            first_frame: crate::perf::FirstFrame::from_env(building.elapsed()),
            milestones: crate::perf::Milestones::from_env(),
            window_title: None,
            wayland_frame: caspar_common::wayland_frame::Frame::new(
                crate::window_chrome::WINDOW_ICON_PNG,
            ),
            waker,
            files,
            tab_files: TabFiles::new(),
            rundown_bus: None,
            rundown_echo: std::collections::VecDeque::new(),
            preset_dialog: caspar_panel_library::PresetDialog::new(),
            smoke: crate::smoke::Smoke::from_env(),
            connections_seen: ConnectionsSeen::default(),
            fps_read_at: None,
            visual_areas: crate::visual_areas::VisualAreas::from_env(),
            menu_labels: BTreeMap::new(),
            lit_title: None,
            focus_return: Default::default(),
            habits: {
                let habits = crate::pointer::Habits::from_os();
                habits.apply(ctx);
                habits
            },
            #[cfg(target_os = "macos")]
            native_menu: native_menu(ctx),
            #[cfg(target_os = "macos")]
            recent_read: None,
            menu_keys: Default::default(),
            guard: crate::panel_guard::PanelGuard::new(),
            selection_menu: Default::default(),
            as_run_export: Default::default(),
            picking: None,
            drawn_since_logic: true,
            window_prompt: None,
            restarting: false,
            panel_focus: Default::default(),
            key_record: KeyRecord::default(),
            dialogs: Box::new(NativeDialogs),
            os_drags: Default::default(),
        };
        app.with_files(|files, tabs, store, _| {
            files.apply_settings(store, Instant::now());
            files.refresh_recent(tabs, store);
        });
        // A rundown named on the command line (`CommandLineArgs`).
        if let Some(rundown) = options.rundown {
            app.with_files(|files, tabs, store, dialogs| {
                files.open(tabs, store, dialogs, &rundown)
            });
            app.hosted.rundown.model.focus_active_tree();
            // The Inspector hears the open's selection now, before the
            // servers are known, as the original's does.
            let mut host = ShellHost {
                shell: &mut app.shell,
                services: app.services.as_ref(),
                writes: Vec::new(),
                servers: Vec::new(),
                timed_locks: &mut app.timed_locks,
                now: chrono::Utc::now(),
                help: Some(&app.help),
                server_downloads: Vec::new(),
                server_configs: Vec::new(),
                sheets: None,
            };
            app.hosted
                .inspector
                .follow_selection(&mut app.hosted.rundown.model, &mut host);
        }
        // Main.cpp after window.show(): the startup line, then the managers
        // that connect the servers and open the OSC ports. In this order the
        // log reads as the original's: the command line's rundown is opened
        // before any server is known, and the first AMCP comes after the
        // startup line.
        if let Some(started_at) = options.started_at {
            log::debug!(
                "Starting the client took {} ms, of which the window took {} ms",
                started_at.elapsed().as_millis(),
                window_built.as_millis()
            );
        }
        if let Some(services) = app.services.as_mut() {
            services.start_servers();
        }
        app
    }

    /// Runs `f` over the rundown tabs, the database and the file dialogs,
    /// then shows what it said on the status bar.
    fn with_files<R>(
        &mut self,
        f: impl FnOnce(
            &mut RundownFiles<caspar_rundown_tabs::TabId>,
            &mut WorkspaceTabs<'_>,
            &dyn caspar_rundown_io::Store,
            &mut dyn FileDialogs,
        ) -> R,
    ) -> R {
        self.with_files_reading_fps(true, f)
    }

    /// [`with_files`](Self::with_files); `read_fps` false reads the channel
    /// rates and preview channels from the database only when its devices
    /// changed, for the every-frame call: two queries a frame cost hundreds
    /// of allocations, but a server's INFO reply (after Settings closed, or
    /// a server connecting) changes them while no rundown is opened.
    fn with_files_reading_fps<R>(
        &mut self,
        read_fps: bool,
        f: impl FnOnce(
            &mut RundownFiles<caspar_rundown_tabs::TabId>,
            &mut WorkspaceTabs<'_>,
            &dyn caspar_rundown_io::Store,
            &mut dyn FileDialogs,
        ) -> R,
    ) -> R {
        let store: &dyn caspar_rundown_io::Store = match &self.services {
            Some(services) => &*services.core.database,
            None => &NoStore,
        };
        let revision = self
            .services
            .as_ref()
            .map(|services| services.core.database.devices_revision());
        let read_fps = read_fps || revision != self.fps_read_at;
        if let Some(services) = self.services.as_ref().filter(|_| read_fps) {
            self.fps_read_at = revision;
            // The rows' frame rates, read when rundowns are opened, made or
            // reloaded.
            let table = channel_fps(&services.core.database);
            self.hosted.rundown.model.set_channel_fps(table);
            let previews = services
                .core
                .database
                .get_devices()
                .into_iter()
                .map(|d| (d.name, d.preview_channel))
                .collect();
            self.hosted.rundown.model.set_preview_channels(previews);
        }
        let mut tabs = WorkspaceTabs::new(&mut self.tab_files, &mut self.hosted.rundown.model);
        let result = f(&mut self.files, &mut tabs, store, self.dialogs.as_mut());
        let status = self.files.take_status();
        self.shell.status.extend(status);
        // `openRundown` ends with `checkMissingMedia()`: scanned next frame.
        for tab in self.files.take_read() {
            self.hosted.rundown.model.check_missing_media_later(tab);
        }
        result
    }

    /// The File and Rundown menu entries that are about the rundown's file.
    /// File > Import Preset..., Export Preset... and Save as Preset...
    /// (`crate::host::presets`).
    #[allow(
        clippy::wildcard_enum_match_arm,
        reason = "menu commands: each part of the window handles its own; the menu sweep test (menu_hotkey_sweep) checks every command has a handler"
    )]
    fn preset_command(&mut self, command: Command) -> bool {
        use crate::host::presets::{self, PresetHost};
        match command {
            Command::ImportPreset => {
                // QDir::homePath(), with forward slashes.
                let home = caspar_settings::paths::home_path();
                let done =
                    PresetHost.import(&mut self.hosted.library, self.dialogs.as_mut(), &home);
                self.pick_later(done.is_pending(), command);
            }
            Command::ExportPreset => {
                let done = PresetHost.export(&mut self.hosted.library, self.dialogs.as_mut());
                self.pick_later(done.is_pending(), command);
            }
            Command::SaveAsPreset => presets::save_as_preset(self.hosted.rundown_vm_mut()),
            _ => return false,
        }
        true
    }

    /// The command's file dialog is up: it runs again on the next passes.
    fn pick_later(&mut self, pending: bool, command: Command) {
        if pending {
            self.picking = Some(Picking::Command(command));
        }
    }

    /// Steps waiting for a file dialog ask again, and go on once it was
    /// answered: the rundown file steps (Open, Save, the save of a close or
    /// quit prompt), the preset and run sheet exports and the As-Run export.
    fn waiting_dialogs(&mut self, ctx: &egui::Context) {
        if self.files.waiting_for_dialog() {
            let outcome =
                self.with_files(|files, tabs, store, dialogs| files.resume(tabs, store, dialogs));
            if outcome.close_window {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if !self.files.waiting_for_dialog() {
                self.hosted.rundown.model.focus_active_tree();
            }
        }
        match self.picking.take() {
            None => {}
            Some(Picking::Command(command)) => {
                self.preset_command(command);
            }
            Some(Picking::RunSheet(export)) => {
                let left =
                    crate::host::sheets::finish_export(*export, &mut self.shell, &mut self.hosted);
                self.picking = left.map(|export| Picking::RunSheet(Box::new(export)));
            }
            Some(Picking::AsRun(day)) => self.export_as_run(day),
        }
    }

    /// The sheet commands ([`crate::host::sheets::run`]); Export Run Sheet
    /// waits for its dialog.
    fn sheets_command(&mut self, command: Command) -> bool {
        let mut waiting = None;
        let handled =
            crate::host::sheets::run(command, &mut self.shell, &mut self.hosted, &mut waiting);
        if let Some(export) = waiting {
            self.picking = Some(Picking::RunSheet(Box::new(export)));
        }
        handled
    }

    /// Export As-Run Log, once a day was chosen: the save dialog, then the
    /// copy.
    fn export_as_run(&mut self, day: String) {
        let home = std::path::PathBuf::from(caspar_settings::paths::home_path());
        let mut waiting = false;
        let saved = self.as_run_export.save(&day, &home, |suggested| {
            let mut request = crate::picker::Request::save_file(crate::host::as_run_export::TITLE)
                .qt_filter(crate::host::as_run_export::FILTER);
            if let Some(name) = suggested.file_name() {
                request = request.file_name(name.to_string_lossy());
            }
            if let Some(dir) = suggested.parent() {
                request = request.directory(dir);
            }
            match crate::picker::ask(&request) {
                std::task::Poll::Ready(path) => path,
                std::task::Poll::Pending => {
                    waiting = true;
                    None
                }
            }
        });
        if waiting {
            self.picking = Some(Picking::AsRun(day));
        }
        self.shell.status.extend(saved);
    }

    #[allow(
        clippy::wildcard_enum_match_arm,
        reason = "menu commands: each part of the window handles its own; the menu sweep test (menu_hotkey_sweep) checks every command has a handler"
    )]
    fn file_command(&mut self, command: Command) -> bool {
        match command {
            Command::NewRundown => {
                self.with_files(|files, tabs, store, _| files.new_rundown(tabs, store));
                // The new tab's tree has the keys, as in the C++ client.
                self.hosted.rundown.model.focus_active_tree();
            }
            Command::OpenRundown => {
                self.with_files(|files, tabs, store, dialogs| files.open(tabs, store, dialogs, ""));
                self.hosted.rundown.model.focus_active_tree();
            }
            Command::OpenRecent(i) => {
                // The list as the submenu last showed it, read from the
                // database when it opened.
                if let Some(path) = self.files.recent().get(i).cloned() {
                    self.with_files(|files, tabs, store, dialogs| {
                        files.open(tabs, store, dialogs, &path)
                    });
                    self.hosted.rundown.model.focus_active_tree();
                }
            }
            Command::ClearOpenRecent => {
                // `clearOpenRecent`: the list lives in the database.
                self.with_files(|files, tabs, store, _| files.clear_recent(tabs, store));
            }
            Command::Save | Command::SaveAs => {
                let save_as = command == Command::SaveAs;
                self.with_files(|files, tabs, store, dialogs| {
                    files.save(tabs, store, dialogs, save_as);
                });
            }
            Command::ReloadRundown => {
                let vm = self.hosted.rundown_vm_mut();
                let repository = vm
                    .active_tab()
                    .and_then(|tab| vm.workspace().tab(tab))
                    .is_some_and(|tab| tab.is_repository_rundown());
                if repository {
                    // A repository rundown is downloaded again
                    // (`RundownWidget::reloadRundown`: the message, the
                    // reload, then an empty message); the repository host
                    // reconnects the tab.
                    self.shell
                        .status
                        .push(StatusMessage::new("Reloading rundown..."));
                    let vm = self.hosted.rundown_vm_mut();
                    vm.workspace_mut().reload_current_rundown();
                    vm.settle();
                    self.shell.status.push(StatusMessage::new(""));
                } else {
                    self.with_files(|files, tabs, store, _| files.reload(tabs, store));
                }
            }
            Command::CloseRundown => {
                // `RundownWidget::closeRundown`: the focused pane's only tab
                // in split view closes the split, not the rundown.
                if !self.hosted.rundown_vm_mut().close_split_instead() {
                    self.with_files(|files, tabs, store, _| files.close_rundown(tabs, store))
                }
            }
            _ => return false,
        }
        true
    }

    /// Tabs a part of the window asked to read again (Rundown Versions' Put
    /// Back for its own tab when another is in front).
    fn reload_requested_tabs(&mut self) {
        for tab in self.hosted.rundown_vm_mut().take_tab_reloads() {
            self.with_files(|files, tabs, store, _| files.reload_tab(tabs, store, &tab));
        }
    }

    /// Open Recent in the rundown's own menu: the chosen path opens as
    /// File > Open Recent opens one.
    fn open_recent_from_rundown(&mut self) {
        if self.hosted.rundown_vm_mut().take_recent_shown() {
            self.refresh_recent();
        }
        for path in self.hosted.rundown_vm_mut().take_recent_opens() {
            self.with_files(|files, tabs, store, dialogs| files.open(tabs, store, dialogs, &path));
            self.hosted.rundown.model.focus_active_tree();
        }
    }

    /// The window's own message boxes: the information boxes the window's
    /// parts asked for, one at a time, and `Restart the Client?`.
    fn window_prompts(&mut self, ctx: &egui::Context) {
        if self.window_prompt.is_none() && !self.shell.notices.is_empty() {
            let (title, text) = self.shell.notices.remove(0);
            self.window_prompt = Some((
                caspar_panel_settings::modal::Prompt::info(&title, text),
                WindowPrompt::Notice,
            ));
        }
        let Some((prompt, kind)) = self.window_prompt.as_mut() else {
            return;
        };
        let kind = *kind;
        let Some(answer) = prompt.show(ctx, egui::Id::unique("caspar-window-prompt")) else {
            return;
        };
        self.window_prompt = None;
        if kind == WindowPrompt::Restart && answer == caspar_panel_settings::modal::Answer::Yes {
            self.begin_restart(ctx);
        }
    }

    /// `ClientRestart::restart(this)`: close the window the ordinary way
    /// (unsaved rundowns are asked about), then start again once closed
    /// ([`Self::finish_restart`]). Windows only, as in the original.
    fn begin_restart(&mut self, ctx: &egui::Context) {
        if !cfg!(windows) {
            self.shell
                .status
                .push(StatusMessage::timed(NOT_RESTARTED, 4000));
            return;
        }
        self.restarting = true;
        let close = self
            .with_files(|files, tabs, store, dialogs| files.close_requested(tabs, store, dialogs));
        if close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// A restart whose close was cancelled at an unsaved-rundown question
    /// says so (`restart()` returned false).
    fn restart_cancelled(&mut self) {
        if self.restarting && !self.files.quitting() && !self.files.quit_in_progress() {
            self.restarting = false;
            self.shell
                .status
                .push(StatusMessage::timed(NOT_RESTARTED, 4000));
        }
    }

    /// The window has closed for a restart: the script that starts the
    /// client once this process is gone.
    fn finish_restart(&mut self) {
        if self.restarting && self.files.quitting() {
            self.restarting = false;
            if !caspar_updater::restart::restart(|| true) {
                log::warn!("{NOT_RESTARTED}");
            }
        }
    }

    /// The window's close box and File > Quit (`MainWindow::closeEvent`),
    /// the rundown file prompts and the auto-save and recovery timers.
    fn rundown_files(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) {
            let close = self.with_files(|files, tabs, store, dialogs| {
                files.close_requested(tabs, store, dialogs)
            });
            if !close {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        }
        if let Some(reply) = self.files.ui(ctx) {
            let outcome = self.with_files(|files, tabs, store, dialogs| {
                files.answer(reply, tabs, store, dialogs)
            });
            if outcome.close_window {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        self.restart_cancelled();
        let next = self.with_files_reading_fps(false, |files, tabs, store, _| {
            files.frame(tabs, store, Instant::now())
        });
        if let Some(next) = next {
            ctx.request_repaint_after(next.saturating_duration_since(Instant::now()));
        }
    }

    /// The smoke test's quit file has appeared: say what is open and close
    /// the window the normal way ([`crate::smoke`]).
    fn smoke_test(&mut self, ctx: &egui::Context) {
        match self.smoke.as_mut().and_then(|s| s.due(ctx)) {
            None => return,
            Some(crate::smoke::Step::Run(commands)) => {
                // Run this frame, after the menu (see `ui`); closed next frame.
                self.start_commands.extend(commands);
                return;
            }
            Some(crate::smoke::Step::Close) => {}
        }
        let report = crate::smoke::Report {
            rundown: active_rundown_path(&mut self.hosted),
            items: self.hosted.rundown_vm_mut().rundown().tree().len(),
            servers: self
                .server_infos()
                .into_iter()
                .map(|s| (s.name, s.connected, s.version))
                .collect(),
        };
        log::info!("{}", report.line());
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// OSC remote triggering: the open rundown's control subscriptions follow
    /// it, and what arrived since the last frame is handed to it, on this
    /// thread as the original's queued signals were. What the rows do comes
    /// out as the rundown's effects, which the hosted panels carry out.
    fn remote_triggers(&mut self) {
        let Some(services) = self.services.as_mut() else {
            return;
        };
        let vm = self.hosted.rundown_vm_mut();
        let remote = services.remote_triggers();
        // Every open rundown listens, in front or not.
        // Only when some tab's rows changed: at rest this walked every row
        // of every tab on every frame.
        if self.remote_synced != Some(vm.rows_generation()) {
            self.remote_synced = Some(vm.rows_generation());
            remote.sync(
                vm.tab_ids()
                    .into_iter()
                    .filter_map(|tab| vm.rundown_of(tab)),
            );
        }
        let received = remote.take();
        if received.is_empty() {
            return;
        }
        let config = &self.shell.config;
        let host = crate::rundown_host::CoreRundownHost {
            core: &services.core,
            config,
        };
        let situation = crate::remote::Situation {
            host: &host,
            active: vm.active_index(),
            preview_active: self.shell.preview_mode || self.shell.preview_modifier_held,
            mark_used_items: config.get("MarkUsedItems") == "true",
        };
        vm.with_rundowns(|rundowns| {
            for message in &received {
                crate::remote::deliver(message, rundowns, &situation);
            }
        });
        vm.pump(&host);
    }

    /// The rundown tabs and the rest of the client: what others fired on
    /// the bus reaches the tabs, gateways that lead to another tab are
    /// followed, and what the tabs fired or asked for goes where it belongs.
    fn rundown_tabs(&mut self) {
        use crate::rundown_vm::FileRequest;
        use caspar_core::events::Event;

        // The bus, as RundownWidget's slots hear it. The entries about a
        // rundown's file are the file host's, with its prompts.
        if let Some(services) = self.services.as_ref() {
            let bus = self
                .rundown_bus
                .get_or_insert_with(|| services.core.events.subscribe());
            let mut file_commands = Vec::new();
            for event in bus.drain() {
                if self.rundown_echo.front() == Some(&event) {
                    self.rundown_echo.pop_front();
                    continue;
                }
                match &event {
                    Event::NewRundown(_) => file_commands.push(Command::NewRundown),
                    Event::OpenRundown(e) if e.path.is_empty() => {
                        file_commands.push(Command::OpenRundown)
                    }
                    Event::SaveRundown(e) => file_commands.push(if e.save_as {
                        Command::SaveAs
                    } else {
                        Command::Save
                    }),
                    Event::CloseRundown(_) => file_commands.push(Command::CloseRundown),
                    Event::ReloadRundown(_) => file_commands.push(Command::ReloadRundown),
                    // Passed on: the rundown view model hears the rest itself.
                    Event::CurrentItemChanged(_)
                    | Event::DurationChanged(_)
                    | Event::RemoveItemFromAutoPlayQueue(_)
                    | Event::ClearCurrentPlayingItem(_)
                    | Event::ExecutePlayoutCommand(_)
                    | Event::DeleteRundown(_)
                    | Event::OpenRundown(_)
                    | Event::OpenRundownMenu(_)
                    | Event::OpenRundownFromUrl(_)
                    | Event::AddTemplateData(_)
                    | Event::OscOutputChanged(_)
                    | Event::ActiveRundownChanged(_)
                    | Event::RundownItemSelected(_)
                    | Event::LibraryItemSelected(_)
                    | Event::Statusbar(_)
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
                    | Event::AddPresetItem(_)
                    | Event::AddRundownItem(_)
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
                    | Event::LibraryFilterChanged(_)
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
                    | Event::RebuildLayout => self.hosted.rundown.model.handle_event(&event),
                }
            }
            for command in file_commands {
                self.file_command(command);
            }
        }

        match self.services.as_ref() {
            Some(services) => {
                let host = crate::rundown_host::CoreRundownHost {
                    core: &services.core,
                    config: &self.shell.config,
                };
                self.hosted.rundown.model.pump(&host);
            }
            None => {
                let host = crate::rundown_host::IdleRundownHost {
                    config: &self.shell.config,
                };
                self.hosted.rundown.model.pump(&host);
            }
        }

        for event in self.hosted.rundown.model.take_fired() {
            match self.services.as_ref() {
                Some(services) => {
                    self.rundown_echo.push_back(event.clone());
                    services.core.events.fire(event);
                }
                // Without a bus only the status bar and the menus listen.
                None => {
                    for (command, enabled) in crate::host::main_menu::changes_for(&event) {
                        self.set_menu_enabled(command, enabled);
                    }
                    if let Event::Statusbar(e) = event {
                        let mut message = StatusMessage::new(e.message);
                        if e.timeout > 0 {
                            message.timeout = Some(Duration::from_millis(e.timeout as u64));
                        }
                        message.important = e.is_error;
                        self.shell.status.push(message);
                    }
                }
            }
        }

        for request in self.hosted.rundown.model.take_file_requests() {
            match request {
                FileRequest::Choose => {
                    self.file_command(Command::OpenRundown);
                }
                FileRequest::Save { save_as, .. } => {
                    self.file_command(if save_as {
                        Command::SaveAs
                    } else {
                        Command::Save
                    });
                }
                // A tab's close button: the unsaved-changes prompt first.
                FileRequest::Close { tab } => {
                    self.with_files(|files, tabs, store, _| files.close_tab(tabs, store, tab));
                }
                // An OpenRundownEvent with a path made the tab already
                // (Open Recent in the rundown's own menu when the list
                // moved on): read the file into it.
                FileRequest::Open { tab, path, .. } => match std::fs::read(&path) {
                    Ok(bytes) => {
                        let xml = String::from_utf8_lossy(&bytes);
                        if let Err(reason) = self.hosted.rundown.model.load_xml(tab, &xml) {
                            self.shell
                                .status
                                .push(StatusMessage::timed(reason, 8000).important());
                        }
                    }
                    Err(error) => self.shell.status.push(
                        StatusMessage::timed(format!("Unable to open {path}: {error}"), 8000)
                            .important(),
                    ),
                },
            }
        }

        if self.hosted.rundown.model.take_preset_dialog().is_some() {
            self.preset_dialog.open();
        }

        // At `Rundown::MAX_NUMBER_OF_RUNDONWS` tabs New, Open and Open from
        // repository go off (`NewRundownMenuEvent` and its siblings).
        let menu = self.hosted.rundown.model.workspace().menu();
        for (command, enabled) in [
            (Command::NewRundown, menu.new_rundown_enabled),
            (Command::OpenRundown, menu.open_rundown_enabled),
            (
                Command::OpenRundownFromRepository,
                menu.open_rundown_from_url_enabled,
            ),
        ] {
            if self.menu_enabled.get(&command).copied().unwrap_or(true) != enabled {
                self.menu_enabled.insert(command, enabled);
                self.keyboard.set_enabled(Action::Command(command), enabled);
            }
        }
    }

    /// `PresetDialog`: Save as Preset... asks for the preset's name. The
    /// rows are on the clipboard already; OK stores them under the name.
    /// The dialog is the ported one (caspar-panel-library): "Save Preset",
    /// a firebrick border while the name is empty, OK refused until then,
    /// Esc to close.
    fn preset_dialog(&mut self, ctx: &egui::Context) {
        use caspar_panel_library::PresetDialogResult;
        let Some(PresetDialogResult::Accepted(name)) = self.preset_dialog.show(ctx) else {
            return;
        };
        match self.services.as_ref() {
            Some(services) => {
                let mut store = services.core.database.clone();
                self.hosted
                    .rundown
                    .model
                    .finish_save_as_preset(&name, &mut store);
            }
            None => self.shell.status.push(StatusMessage::timed(
                "Save as Preset: no database is open",
                4000,
            )),
        }
    }

    /// What has to keep running while the window is hidden, as the
    /// original's GUI thread kept running when minimized: the GPI box's
    /// pulses go to the rundown (`RundownWidget::gpiPortTriggered`), and the
    /// rundown's items play (`crate::hosted::HostedPanels::play`). Runs
    /// before each frame and, while hidden, whenever a repaint is asked for;
    /// asks for one when the next item timer is due.
    fn playout(&mut self, ctx: &egui::Context) {
        self.hosted.preview_redirect = self.shell.preview_redirect();
        self.hosted
            .autostep_mode(self.shell.autostep, self.services.as_ref());
        if let Some(services) = self.services.as_mut() {
            services.pump();
            crate::frame_stats::section("core-pump");
            let pulses = services
                .gpi_updates()
                .iter()
                .any(|u| matches!(u, caspar_core::GpiUpdate::Pulse { .. }));
            if pulses {
                let updates = services.gpi_updates().to_vec();
                let services = &*services;
                let host = crate::rundown_host::CoreRundownHost {
                    core: &services.core,
                    config: &self.shell.config,
                };
                let preview = self.shell.preview_redirect();
                self.hosted
                    .gpi_pulses(Some(services), &updates, &host, preview);
            }
        }
        // Time triggers, watch folders and the as-run log run on their
        // clocks while hidden too; what they fire plays now.
        crate::host::ops::OpsHost::background(
            &mut self.hosted,
            &self.shell.config,
            self.services.as_ref(),
            chrono::Local::now(),
        );
        self.hosted.ops_playout(self.services.as_ref());
        if let Some(services) = self.services.as_mut() {
            // The rows' server and GPI icons follow the connections. The
            // names the rows use are walked again only when some tab's rows
            // changed (every row of a large show each frame cost
            // milliseconds), and the set handed over only when a server or
            // the box came or went: at rest this allocates nothing.
            let vm = self.hosted.rundown_vm_mut();
            let cache = &mut self.connections_seen;
            if cache.revision != Some(vm.rows_generation()) {
                cache.revision = Some(vm.rows_generation());
                cache.names = vm.device_names().into_iter().collect();
                cache.flags.clear();
                // Told again after every rebuild, as before.
                cache.gpi = None;
            }
            let mut changed = cache.flags.len() != cache.names.len();
            cache.flags.resize(cache.names.len(), false);
            for (name, flag) in cache.names.iter().zip(cache.flags.iter_mut()) {
                let up = services
                    .core
                    .devices
                    .device_by_name(name)
                    .is_some_and(|d| d.is_connected());
                changed |= *flag != up;
                *flag = up;
            }
            let gpi = services.gpi().is_some_and(|g| g.is_connected());
            changed |= cache.gpi != Some(gpi);
            if changed {
                cache.gpi = Some(gpi);
                let servers = cache
                    .names
                    .iter()
                    .zip(&cache.flags)
                    .filter(|(_, up)| **up)
                    .map(|(name, _)| name.clone())
                    .collect();
                vm.set_connections(crate::rundown_vm::Connections { servers, gpi });
            }
        }
        if let Some(tab) = self.hosted.rundown_vm_mut().take_focus() {
            caspar_panel_rundown::panel::focus_tree(ctx, caspar_panel_rundown::model::TabId(tab.0));
        }
        crate::frame_stats::section("gpi-connections");
        // OSC triggers before the frame's drawing, so what they play goes out
        // first (work item 190), and also while the window is hidden.
        self.remote_triggers();
        self.hosted.play(self.services.as_ref());
        if let Some(due) = self.hosted.next_due() {
            ctx.request_repaint_after(due);
        }
    }

    /// Ctrl+] / Ctrl+[ (`Qt::ApplicationShortcut`, so from any widget).
    /// `QStackedLayout::setCurrentIndex` moves the focus to the new page only
    /// when it was on the old one (`focusWasOnOldPage`): a field outside the
    /// rundown keeps it.
    fn cycle_rundown_tab(&mut self, ctx: &egui::Context, forward: bool) {
        let old = self.hosted.rundown_vm_mut().active_tab();
        let focused = ctx.memory(|m| m.focused());
        let was_on_old_page = old.is_some_and(|tab| {
            focused
                == Some(caspar_panel_rundown::panel::tree_focus_id(
                    caspar_panel_rundown::model::TabId(tab.0),
                ))
        });
        let vm = self.hosted.rundown_vm_mut();
        vm.cycle_tab(forward);
        if !was_on_old_page {
            vm.take_focus();
        }
    }

    /// `App::logic`: before each frame, and the only thing eframe runs while
    /// the window is minimized or hidden. What the frame would otherwise do
    /// for playout runs here then (`Self::hidden_pass`).
    pub fn logic_pass(&mut self, ctx: &egui::Context) {
        let hidden = !std::mem::replace(&mut self.drawn_since_logic, false)
            || ctx.input(|i| i.viewport().visible() == Some(false));
        crate::frame_stats::watchdog_begin_pass();
        // Esc ends a drag with any modifiers held, as Qt's, before anything
        // else reads the key (egui ends one on a bare Esc only).
        caspar_common::drag_look::cancel_on_escape(ctx);
        // egui's `active` look: pressed while a mouse button is down.
        theme::follow_press(ctx);
        crate::geometry_dump::enable_if_asked(ctx);
        self.screen.apply(ctx);
        crate::frame_stats::section("screen");
        // Runs while the window is hidden too, outside the frame's own
        // catch: a panic in a GPI pulse, an OSC trigger or a timer is logged
        // and shown like one in the frame, and playout goes on next time.
        let caught = caspar_log::crash::catch("the window's playout", || {
            self.playout(ctx);
            if hidden {
                self.hidden_pass(ctx);
            }
        });
        if let Err(caught) = caught {
            self.guard.record(crate::panel_guard::PLAYOUT, caught);
            ctx.request_repaint();
        }
        crate::frame_stats::section("on-air");
        crate::frame_stats::watchdog_pause();
    }

    /// What has to go on while nobody can see the window, which the frame
    /// does when it is shown: the original's GUI thread kept serving every
    /// queued signal and timer while minimized. Remote OSC triggers, the
    /// bus and cross-tab gateways ([`Self::rundown_tabs`]), the effects and
    /// replies the panels pass on ([`HostedPanels::pump`]), what time
    /// triggers and watch folders fired, the auto-save timer, a file dialog
    /// answered meanwhile, and the close box (from the taskbar), whose
    /// unsaved-changes prompt brings the window back.
    fn hidden_pass(&mut self, ctx: &egui::Context) {
        let now = chrono::Local::now();
        // Remote OSC triggers ran in `playout` already.
        self.rundown_tabs();
        let produced = self.hosted.pump(now, self.services.as_ref());
        self.shell.status.extend(produced);
        crate::host::ops::OpsHost::pump(
            &mut self.hosted,
            &mut self.shell,
            self.services.as_ref(),
            now,
        );
        self.hosted.ops_playout(self.services.as_ref());
        self.waiting_dialogs(ctx);
        // StatusBarWidget::statusbar runs for each message as it is fired,
        // minimized too: stamped with the time it came and cleared on its
        // own timer, not all at once with the restore time.
        self.window_events(ctx, false);
        self.database_failures();
        let messages = std::mem::take(&mut self.shell.status);
        self.hosted.post_status(messages, chrono::Local::now());
        if ctx.input(|i| i.viewport().close_requested()) {
            let close = self.with_files(|files, tabs, store, dialogs| {
                files.close_requested(tabs, store, dialogs)
            });
            if !close {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                // A question is up: show the window it is asked in.
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }
        self.restart_cancelled();
        let next =
            self.with_files(|files, tabs, store, _| files.frame(tabs, store, Instant::now()));
        // What the passes above played goes out now.
        self.hosted.play(self.services.as_ref());
        // Nobody draws, so the frame's safety poll is asked for here: the
        // time triggers look at the clock once a second.
        ctx.request_repaint_after(crate::repaint::IDLE_POLL);
        if let Some(next) = next {
            ctx.request_repaint_after(next.saturating_duration_since(Instant::now()));
        }
        if let Some(due) = self.hosted.next_due() {
            ctx.request_repaint_after(due);
        }
    }

    /// The timers `main` sets once the window is up: the start counts as
    /// finished after five seconds, and the startup notices go to the status
    /// bar after a second and a half.
    fn startup_timers(&mut self, ctx: &egui::Context) {
        let up = self.started.elapsed();
        // MainWindow: `QTimer::singleShot(10000, ... showOnStartupIfEnabled)`.
        if self.whats_new_pending {
            if up >= WHATS_NEW_AFTER {
                self.whats_new_pending = false;
                self.help.whats_new_on_startup();
            } else {
                ctx.request_repaint_after(WHATS_NEW_AFTER - up);
            }
        }
        if self.startup.is_some() {
            if up >= crate::startup::STARTED_AFTER {
                if let Some(guard) = self.startup.take() {
                    guard.started();
                }
            } else {
                ctx.request_repaint_after(crate::startup::STARTED_AFTER - up);
            }
        }
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.notices)
            .into_iter()
            .partition(|(at, _)| up >= *at);
        for (_, message) in due {
            self.shell.status.push(message);
        }
        if let Some(next) = later.iter().map(|(at, _)| *at).min() {
            ctx.request_repaint_after(next - up);
        }
        self.notices = later;
    }

    /// Has the rundown auto-save timer fire on the next frame, as if its
    /// interval had just passed (the stress run's auto-save phase).
    pub fn auto_save_soon(&mut self) {
        self.files.auto_save_soon(Instant::now());
    }

    /// Whether an auto-save tick is still copying or writing.
    pub fn auto_save_busy(&self) -> bool {
        self.files.auto_save_running()
    }

    /// Whether the "Recover Rundowns" box is up.
    pub fn recovery_offered(&self) -> bool {
        matches!(
            self.files.dialog(),
            Some(crate::host::rundown_file::Dialog::Recovery(_))
        )
    }

    /// Answers the "Recover Rundowns" box with Open, as the operator's click
    /// does (the stress run's recovery check). Returns false when the box is
    /// not up.
    pub fn recover_auto_saves(&mut self) -> bool {
        if !self.recovery_offered() {
            return false;
        }
        let reply =
            crate::host::rundown_file::Reply::Recovery(caspar_rundown_io::RecoveryChoice::Open);
        self.with_files(|files, tabs, store, dialogs| {
            files.answer(reply, tabs, store, dialogs);
        });
        true
    }

    /// File > Open with `path` chosen in the dialog (or Open Recent's
    /// entry), for harnesses that drive the window from outside
    /// (`examples/stress_show.rs`).
    pub fn open_rundown_file(&mut self, path: &str) {
        self.with_files(|files, tabs, store, dialogs| files.open(tabs, store, dialogs, path));
    }

    /// Runs `command` in the next frame, as if it were picked from the menu
    /// (once the window has been up half a second, like
    /// [`Options::start_commands`]). For tests that drive the window
    /// (tests/leaks).
    pub fn queue_command(&mut self, command: Command) {
        self.start_commands.push(command);
    }

    /// Answers File > Open and Save As with `dialogs` instead of the
    /// operating system's dialogs. For tests that drive the window.
    pub fn set_file_dialogs(&mut self, dialogs: Box<dyn FileDialogs>) {
        self.dialogs = dialogs;
    }

    /// Keeps (and with [`KeyRecording::RecordOnly`], holds back) every action
    /// the keyboard comes to, with the modifiers held, for tests that press
    /// real keys in the window (tests/keys.rs). What was kept is dropped.
    pub fn record_keys(&mut self, mode: KeyRecording) {
        self.key_record = KeyRecord {
            mode,
            ran: Vec::new(),
        };
    }

    /// The actions kept since the last call ([`CasparApp::record_keys`]).
    pub fn take_key_actions(&mut self) -> Vec<(Action, shortcuts::keys::Mods)> {
        std::mem::take(&mut self.key_record.ran)
    }

    /// The shell (menus' checked state, Preview and Autostep mode, the status
    /// bar), for tests that check what a command did.
    pub fn shell(&self) -> &Shell {
        &self.shell
    }

    /// The panels the window hosts, for tests that check what a command did.
    pub fn hosted(&mut self) -> &mut HostedPanels {
        &mut self.hosted
    }

    /// Ctrl+F6 / Ctrl+Shift+F6: focus the next or previous panel, bringing
    /// its tab to the front.
    fn panel_keys(&mut self, ctx: &egui::Context) {
        let Some(step) = crate::a11y::PanelFocus::step_from_keys(ctx) else {
            return;
        };
        let tabs: Vec<(Tab, String)> = self
            .dock
            .tabs()
            .into_iter()
            .map(|tab| {
                let title = tab_title(&tab, &mut self.hosted);
                (tab, title)
            })
            .filter(|(_, title)| !title.is_empty())
            .collect();
        let names: Vec<String> = tabs.iter().map(|(_, t)| t.clone()).collect();
        let focused = ctx.memory(|m| m.focused()).is_some();
        let Some(name) = self.panel_focus.step(&names, step, focused) else {
            return;
        };
        // Every panel is its own tab widget's only page, so it is always
        // in front; the region marker takes the focus.
        let _ = name;
        ctx.request_repaint();
    }

    /// The running client, when the window was started with a database.
    pub fn services(&self) -> Option<&Services> {
        self.services.as_ref()
    }

    /// The running client, to change it as Settings does
    /// ([`Services::with_settings`]). For tests that drive the window.
    pub fn services_mut(&mut self) -> Option<&mut Services> {
        self.services.as_mut()
    }

    /// What the core fired for the window: status bar messages and layout
    /// rebuilds. `drawn` is false in [`Self::hidden_pass`]: a rebuild then
    /// waits for the next frame, which knows the window's height.
    fn window_events(&mut self, ctx: &egui::Context, drawn: bool) {
        if drawn && std::mem::take(&mut self.rebuild_pending) {
            let height = ctx.content_rect().height();
            self.rebuild_dock(height);
        }
        let Some(services) = self.services.as_mut() else {
            return;
        };
        let now = chrono::Utc::now().timestamp_millis();
        let feed = &mut services.server_status;
        feed.pump(
            &services.core.devices,
            &mut self.hosted.server_status.model,
            now,
        );
        let events = services.window_events();
        for event in events {
            match event {
                WindowEvent::Status(text, ms, error) => {
                    let mut message = StatusMessage::with_timeout_ms(text, ms.into());
                    message.important = error;
                    self.shell.status.push(message);
                }
                WindowEvent::RebuildLayout if !drawn => self.rebuild_pending = true,
                WindowEvent::RebuildLayout => {
                    let height = ctx.content_rect().height();
                    self.rebuild_dock(height);
                }
                WindowEvent::MenuEnabled(command, enabled) => {
                    self.set_menu_enabled(command, enabled);
                }
                WindowEvent::UndoLimit(limit) => {
                    // Every open rundown hears `undoLimitChanged`.
                    self.hosted
                        .rundown
                        .model
                        .set_undo_limit(limit.max(0) as usize);
                }
                WindowEvent::UnitSettingsChanged => {
                    if let Some(services) = &self.services {
                        self.shell.config = settings_from(services);
                    }
                    appearance_service::unit_settings_changed(&self.shell.config, &mut self.hosted);
                }
            }
        }
    }

    /// `QAction::setEnabled`: the entry greys and its shortcut stops.
    fn set_menu_enabled(&mut self, command: Command, enabled: bool) {
        if self.menu_enabled.get(&command) != Some(&enabled) {
            self.menu_enabled.insert(command, enabled);
            self.keyboard.set_enabled(Action::Command(command), enabled);
        }
    }

    /// The menu entries the window works out for itself rather than hears
    /// on the bus: Save as Preset from the rundown in front (so that it is
    /// right after a change of tab too) and Sheet Cache Bypass from the setting
    /// (`otherMenu` `aboutToShow`; egui draws the menu every frame it is
    /// open, so it is read every frame).
    fn follow_menus(&mut self) {
        self.follow_undo();
        let rundown = self.hosted.rundown.model.rundown();
        let selection = {
            use std::hash::{Hash, Hasher};
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            self.hosted.rundown.model.active_tab().hash(&mut hash);
            rundown.current().map(|i| i.raw()).hash(&mut hash);
            for id in rundown.selected() {
                id.raw().hash(&mut hash);
            }
            // A click on the row that is already current and selected counts
            // too: the open of the rundown may have taken the entry away
            // (EmptyRundownEvent of the tab it replaced) after it was set.
            self.hosted.rundown.model.select_count().hash(&mut hash);
            hash.finish()
        };
        let events = self.selection_menu.follow(
            rundown.current().is_some(),
            rundown.selected().len(),
            rundown.tree().len(),
            selection,
        );
        for event in &events {
            for (command, enabled) in crate::host::main_menu::changes_for(event) {
                self.set_menu_enabled(command, enabled);
            }
        }
        let bypass = self.hosted.sheets.bypass_menu_enabled();
        self.set_menu_enabled(Command::SheetCacheBypass, bypass);
    }

    /// Edit > Undo and Redo follow the undo group's active stack, as the
    /// actions `QUndoGroup::createUndoAction` / `createRedoAction` made do.
    fn follow_undo(&mut self) {
        let state = crate::host::undo::window_menu_state(&self.hosted.rundown.model);
        for (command, enabled, label) in state {
            self.set_menu_enabled(command, enabled);
            self.menu_labels.insert(command, label);
        }
    }

    /// The repository rundowns' downloads and changes, and the menu entries
    /// a repository rundown switches (`MainWindow::repositoryRundown`).
    fn repository_host(&mut self) {
        let messages = self
            .repository
            .pump(self.hosted.rundown_vm_mut(), &self.shell.config);
        self.shell.status.extend(messages);
        if let Some(states) = self.repository.take_menu_state(&self.hosted.rundown.model) {
            for (command, enabled) in states {
                self.set_menu_enabled(command, enabled);
            }
        }
    }

    fn restyle(&mut self, ctx: &egui::Context) {
        let wanted = (
            self.shell.theme,
            self.shell.font_px,
            theme::high_contrast::palette(),
        );
        if self.styled != Some(wanted) {
            theme::apply(ctx, wanted.0, wanted.1);
            self.styled = Some(wanted);
        }
        // Qt stops hinting once any screen is scaled (docs/visual/text.md).
        let native = ctx.input(|i| i.viewport().native_pixels_per_point.unwrap_or(1.0));
        let high_dpi = self
            .screen
            .high_dpi_scaling()
            .unwrap_or((native - 1.0).abs() > f32::EPSILON);
        theme::set_font_hinting(ctx, theme::font_hinting(high_dpi));
        // Qt on Windows lays text out with GDI (whole-pixel advances) until then.
        theme::set_whole_pixel_advances(theme::whole_pixel_advances(high_dpi));
        // Compared by reference: the section line is cloned only when it
        // changed, not every frame.
        let line = &self.shell.appearance.library_section_line;
        let styled = self
            .library_styled
            .as_ref()
            .is_some_and(|(theme, styled_line)| *theme == self.shell.theme && styled_line == line);
        if !styled {
            self.hosted.library.set_theme(self.shell.theme, line);
            self.library_styled = Some((self.shell.theme, line.clone()));
        }
    }

    /// Runs a menu command or a hotkey's command. False when nothing
    /// handles it, which `sweep_tests` makes sure never happens; such a
    /// command is said in the log, not on the operator's status bar.
    fn execute(&mut self, ctx: &egui::Context, command: Command) -> bool {
        if command == Command::ExportAsRunLog {
            // `exportAsRunLog`: the folder as the writer uses it.
            let folder = caspar_ops::as_run_writer::folder(&self.shell.config);
            self.as_run_export.start(&folder);
            return true;
        }
        if self.preset_command(command) {
            return true;
        }
        if self.file_command(command) {
            return true;
        }
        let handled =
            self.repository
                .run(command, &self.shell.config, self.hosted.rundown_vm_mut());
        if handled == Handled::Yes {
            return true;
        }
        match self.shell.run(command) {
            Effect::None => {
                if crate::host::commands::run(
                    command,
                    &mut self.shell,
                    &mut self.hosted,
                    self.services.as_ref(),
                ) || crate::host::preview::run(
                    command,
                    &mut self.shell,
                    &mut self.hosted,
                    self.services.as_ref(),
                ) {
                    return true;
                }
                if self.sheets_command(command) {
                    return true;
                }
                if crate::host::help::run(command, &mut self.shell, &mut self.help, ctx) {
                    return true;
                }
                if crate::host::ops::OpsHost::run(
                    command,
                    &mut self.shell,
                    &mut self.hosted,
                    self.services.as_ref(),
                    chrono::Local::now(),
                ) {
                    return true;
                }
                // The shell queues what it does not run itself (the PVW and
                // STEP toggles it does run); still queued, nothing ran it.
                if self.shell.queued.last() == Some(&command) {
                    self.shell.queued.pop();
                    log::warn!("menu command {command:?} has no handler");
                    return false;
                }
            }
            Effect::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Effect::ToggleFullscreen => {
                self.fullscreen = !self.fullscreen;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
            }
            Effect::RebuildLayout => {
                // View > Simple Mode is stored, as the C++ menu action stores
                // it, so the next start (in either client) opens in the mode
                // it was left in.
                if command == Command::SimpleMode {
                    if let Some(services) = &self.services {
                        services.core.database.update_configuration(
                            &caspar_db::ConfigurationModel::new(
                                0,
                                "SimpleMode",
                                self.shell.config.get("SimpleMode"),
                            ),
                        );
                    }
                }
                let height = ctx.content_rect().height();
                self.rebuild_dock(height);
            }
            Effect::Restyle => self.shell.reload_appearance(),
            Effect::ShowSettings => match self.services.as_mut() {
                Some(services) => {
                    services.set_template_rendering(
                        self.hosted.media.preview.template_rendering_available(),
                    );
                    services.open_settings("")
                }
                None => self.show_settings = true,
            },
            Effect::ShowAbout => self.help.about = true,
        }
        true
    }

    /// Every key through [`shortcuts::Keyboard`], in the order Qt runs it:
    /// the focused field, the shortcut map, the window's filter, the widget.
    /// Keys a shortcut took are removed, so no widget sees them as well.
    /// What the keyboard context menus need to know of the shortcuts now:
    /// whether Shift+F10 is one (then on Windows it opens no menu), and which
    /// standard edit keys are (a text field's menu leaves their key out).
    fn tell_context_menus(&self, ctx: &egui::Context, context: shortcuts::map::Context) {
        use caspar_common::context_key::{set_bound, Bound, Platform};
        use shortcuts::keys::{key, Combo, Mods};
        let has = |mods: Mods, k: i32| {
            self.keyboard
                .map()
                .has_shortcut(Combo::new(mods, k), context)
        };
        let ctrl = Mods::CTRL;
        let redo = if caspar_common::context_key::platform(ctx) == Platform::Windows {
            has(ctrl, key::Y)
        } else {
            has(ctrl | Mods::SHIFT, key::Z)
        };
        set_bound(
            ctx,
            Bound {
                shift_f10: has(Mods::SHIFT, key::F10),
                undo: has(ctrl, key::Z),
                redo,
                cut: has(ctrl, key::X),
                copy: has(ctrl, key::C),
                paste: has(ctrl, key::V),
                select_all: has(ctrl, key::A),
            },
        );
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        let shortcut_only = self.menu_keys.take_shortcut_only();
        // What the rundowns' selection reads as Qt's selection model reads
        // `keyboardModifiers()`, for every key and click of this frame.
        let held = ctx.input(|i| caspar_rundown::Held {
            ctrl: i.modifiers.command,
            shift: i.modifiers.shift,
        });
        if self.hosted.rundown.model.held() != held {
            self.hosted.rundown.model.set_held(held);
        }
        // `InspectorUndo`'s `ShortcutOverride` filter: Ctrl+Z / Ctrl+Y first
        // records the Inspector edit in progress. Then Undo and Redo are
        // switched as the stack is now (the panels may have changed it after
        // the last frame's menus), so the shortcut finds its action enabled
        // as Qt's does once `canUndoChanged` has run.
        if caspar_panel_inspector::undo::is_undo_or_redo(ctx) {
            crate::host::undo::commit_inspector_edit(&mut self.hosted.rundown.model);
        }
        self.follow_undo();
        // Keys a modeless dialog window (Client Log, Presenter View) with
        // the keyboard did not use: the application shortcuts still see
        // them, as Qt's do for any of the client's windows.
        // They go to the shortcut map only, after this window's own keys;
        // never into this window's input, where the rundown would read them.
        self.application_keys.sync(ctx, self.keyboard.map());
        let forwarded = caspar_common::os_window::take_forwarded_keys(ctx);
        // A modal dialog window is up over this one: Qt sends a blocked
        // window no keys (Alt+Tab back to it, or a click under Wayland).
        caspar_common::os_window::drop_blocked_keys(ctx);
        let focused = ctx.input(|i| i.focused);
        if self.had_focus && !focused {
            let effects = self.keyboard.focus_lost();
            self.apply_key_effects(ctx, effects);
        }
        self.had_focus = focused;

        // A modal box shadows the main window: Qt's `tryModalHelper` then
        // refuses even its application shortcuts, so Esc answers the box and
        // is never the panic clear's press. Modal here is every egui modal
        // (`caspar_common::dialog::MessageBox`, the window's own prompts, the
        // input dialogs; egui knows the top one from the last frame, the
        // frame the box was drawn in before this key arrived), and every
        // dialog the original `exec()`s that is drawn as a plain window: the
        // rundown files' Close/Quit/Recover/warning boxes, Settings (with a
        // database and without), Help/About/What's New/Update/Bug Report and
        // the help menu's server dialogs, Open Rundown from Repository and
        // the As-Run export; and the panels' own `exec()` dialogs, which say
        // so with `caspar_common::dialog::mark_exec` (the Inspector's
        // key/value dialog).
        let modal_open = self.modal_open(ctx);
        // `WindowDeactivate` (MainWindow::eventFilter): a box coming up
        // deactivates the main window, which drops a held release hotkey.
        if modal_open && !self.was_modal {
            let effects = self.keyboard.focus_lost();
            self.apply_key_effects(ctx, effects);
        }
        self.was_modal = modal_open;
        // An open menu takes Esc, the arrows and Enter itself (QMenu accepts
        // their `ShortcutOverride`), so no shortcut sees them.
        // So does an open combo box list (its own, not an egui popup).
        let popup_open = egui::Popup::is_any_open(ctx) || caspar_widgets::combo_list_open(ctx);
        // A modeless dialog (Find and Replace, Check Before Going Live,
        // Rundown Versions; `show()`n in the original) with the keys is the
        // active window: the main window's window shortcuts stop, the
        // application ones (the panic clear) still run.
        let modeless_active = caspar_common::dialog::modeless_active(ctx);
        // The search bar is never hidden while the rundown is in the window
        // (in the original either), so its Esc (a window shortcut) is live
        // whenever the main window is: with the panic clear on, Esc in the
        // main window is ambiguous and does nothing (difference
        // ui/panic-double-esc-esc-does-nothing). In Simple Mode the rundown
        // and its bar are hidden, and Esc is the panic's alone.
        let search_visible = caspar_panel_rundown::panel::search_bar_shown(ctx);
        let situation = Situation {
            context: shortcuts::map::Context {
                main_window_active: focused
                    && !modal_open
                    && !popup_open
                    && !modeless_active
                    && !self.menu_keys.active(),
                // Any of the client's windows active: the main window, or a
                // modeless dialog window that has the keys.
                application_active: (focused || modeless_active) && !modal_open,
                search_visible,
            },
            // egui says only that a text field has the keys, not which kind.
            // A text field has the keys; the rundown tree, which also takes
            // focus, is not one.
            focus: if ctx.text_edit_focused() {
                shortcuts::field::Focus::LineEdit
            } else {
                shortcuts::field::Focus::Other
            },
            split_view: false,
            now_ms: self.started.elapsed().as_millis() as u64,
        };
        #[cfg(test)]
        {
            self.last_context = Some(situation.context);
        }
        // Qt asks `hasShortcutForKeySequence` as the menu is built, before it
        // is up; with a menu up the window's shortcuts are off here.
        if !popup_open {
            self.tell_context_menus(ctx, situation.context);
        }
        // eframe sends Ctrl+X/C/V as Cut, Copy and Paste with no key press;
        // outside a text field they are the keys the rundown and the
        // shortcut map read (found by tests/keys.rs: the rundown's Ctrl+C
        // never reached it in the real window).
        if !ctx.text_edit_focused() {
            let start = self.frame_modifiers;
            ctx.input_mut(|i| shortcuts::egui_input::clipboard_keys(&mut i.events, start));
        }
        // The application shortcuts' keys a dialog window took: only the
        // application's shortcuts may fire on them, and nothing else sees
        // them (Qt sends the key to the active dialog, whose own widgets
        // never pass it to this window).
        if !forwarded.is_empty() {
            let mut at = situation;
            at.context.main_window_active = false;
            at.context.application_active = !modal_open;
            at.focus = shortcuts::field::Focus::Other;
            for event in &forwarded {
                // The key itself only: the modifiers it was pressed with
                // came down in the dialog's window, so no synthetic Ctrl
                // press may reach the preview modifier here (it would never
                // see the release and leave the preview redirect on).
                let egui::Event::Key { modifiers, .. } = event else {
                    continue;
                };
                let mut held = *modifiers;
                let Some(key_event) =
                    shortcuts::key_events(std::slice::from_ref(event), &mut held).pop()
                else {
                    continue;
                };
                let ran: Vec<_> = self
                    .keyboard
                    .key(key_event, at)
                    .into_iter()
                    .filter(|e| {
                        !matches!(
                            e,
                            shortcuts::Effect::ToWidget(_)
                                | shortcuts::Effect::PreviewModifierHeld(_)
                        )
                    })
                    .collect();
                self.apply_key_effects(ctx, ran);
            }
        }
        // Where the next frame's clipboard presses start: the modifiers egui
        // holds at the end of this one (`ModifiersChanged` included; a
        // modifier's own key event can be stamped before its change).
        self.frame_modifiers = ctx.input(|i| i.modifiers);
        let events = ctx.input(|i| i.events.clone());
        let replayed = caspar_common::text_menu::replayed(ctx);
        let mut taken = vec![false; events.len()];
        let mut effects = Vec::new();
        for (index, event) in events.iter().enumerate() {
            // What a text field's context menu put in for its entry (Undo,
            // Select All, ...): Qt calls the field, no key reaches the window,
            // and the modifiers in them are not held (the preview modifier).
            if replayed.contains(event) {
                continue;
            }
            if popup_open
                && matches!(
                    event,
                    egui::Event::Key {
                        key: egui::Key::Escape
                            | egui::Key::Enter
                            | egui::Key::ArrowUp
                            | egui::Key::ArrowDown
                            | egui::Key::ArrowLeft
                            | egui::Key::ArrowRight,
                        ..
                    }
                )
            {
                continue;
            }
            let key_events =
                shortcuts::key_events(std::slice::from_ref(event), &mut self.last_modifiers);
            // The last one is the event's own key; any before it are the
            // modifier presses egui reported only as a change of state.
            let own = if let egui::Event::Key { key, modifiers, .. } = event {
                shortcuts::egui_input::qt_key_with(*key, *modifiers)
            } else {
                None
            };
            let count = key_events.len();
            let also = shortcuts::egui_input::possible_keys(event);
            for (n, key_event) in key_events.into_iter().enumerate() {
                let out = if n + 1 == count {
                    self.keyboard.key_with(key_event, &also, situation)
                } else {
                    self.keyboard.key(key_event, situation)
                };
                if n + 1 == count
                    && own == Some(key_event.key)
                    && !out
                        .iter()
                        .any(|e| matches!(e, shortcuts::Effect::ToWidget(_)))
                {
                    taken[index] = true;
                }
                effects.extend(out);
            }
        }
        // A press a shortcut took never reaches the focused view in Qt (the
        // shortcut map eats it in ShortcutOverride), so neither may the text
        // egui sends right after that key for the same press: a list would
        // otherwise also type ahead on a plain-letter hotkey. Paired by
        // order, not by character (keyboard layouts, Shift).
        mark_taken_text(&events, &mut taken);
        // A key the lit menu bar let go of is the window shortcuts' only.
        for (key, modifiers) in shortcut_only {
            if let Some(i) = events.iter().enumerate().position(|(i, e)| {
                !taken[i]
                    && matches!(e, egui::Event::Key { key: k, modifiers: m, pressed: true, .. }
                        if *k == key && *m == modifiers)
            }) {
                taken[i] = true;
            }
        }
        // An Esc a shortcut took (the ambiguous Esc with the panic clear on,
        // the panic's own press) leaves the focus where it was in Qt. egui
        // dropped it on Esc before these keys were read, so it is given back;
        // `hideSearch` moves it to the tree itself.
        let esc_eaten = events.iter().zip(&taken).any(|(event, taken)| {
            *taken
                && matches!(
                    event,
                    egui::Event::Key {
                        key: egui::Key::Escape,
                        pressed: true,
                        ..
                    }
                )
        });
        let restore = self
            .last_focus
            .filter(|&id| esc_eaten && !ctx.memory(|m| m.has_focus(id)));
        if let Some(id) = restore.filter(|_| {
            !effects.iter().any(|e| {
                matches!(
                    e,
                    shortcuts::Effect::Run {
                        action: Action::HideSearch,
                        ..
                    }
                )
            })
        }) {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        if taken.iter().any(|t| *t) {
            ctx.input_mut(|i| {
                let mut index = 0;
                i.events.retain(|_| {
                    let keep = !taken.get(index).copied().unwrap_or(false);
                    index += 1;
                    keep
                });
            });
        }
        // The Live window (a modeless top-level `QDialog` in the C++): Qt
        // fires the application shortcuts from it, the window shortcuts not.
        let live_keys = self.hosted.media.live.take_window_keys();
        if !live_keys.is_empty() {
            let live = Situation {
                context: shortcuts::map::Context {
                    main_window_active: false,
                    application_active: !modal_open,
                    search_visible,
                },
                focus: shortcuts::field::Focus::Other,
                ..situation
            };
            for key_event in shortcuts::key_events(&live_keys, &mut self.live_modifiers) {
                effects.extend(self.keyboard.key(key_event, live));
            }
        }
        // What is left goes to the focused widget. egui's text fields also
        // edit on Ctrl+H/K/U/W (Emacs style); Qt's do not (tests/keys.rs).
        if ctx.text_edit_focused() {
            ctx.input_mut(|i| {
                i.events.retain(|e| {
                    !shortcuts::egui_input::is_emacs_edit_key(e, cfg!(target_os = "macos"))
                })
            });
        }
        self.apply_key_effects(ctx, effects);
    }

    fn apply_key_effects(&mut self, ctx: &egui::Context, effects: Vec<shortcuts::Effect>) {
        for effect in effects {
            if let shortcuts::Effect::Run { action, mods } = effect {
                match self.key_record.mode {
                    KeyRecording::Off => {}
                    KeyRecording::Record => self.key_record.ran.push((action, mods)),
                    KeyRecording::RecordOnly => {
                        self.key_record.ran.push((action, mods));
                        continue;
                    }
                }
            }
            match effect {
                shortcuts::Effect::Run {
                    action: Action::Command(Command::PanicClearAll),
                    ..
                } => self.panic(),
                shortcuts::Effect::Run {
                    action: Action::Command(command),
                    ..
                } => {
                    self.execute(ctx, command);
                }
                // `RundownWidget`'s tab cycling actions.
                shortcuts::Effect::Run {
                    action: Action::NextRundownTab,
                    ..
                } => self.cycle_rundown_tab(ctx, true),
                shortcuts::Effect::Run {
                    action: Action::PreviousRundownTab,
                    ..
                } => self.cycle_rundown_tab(ctx, false),
                // `RundownWidget::showSearch`: the window took Ctrl+F, so the
                // rundown's search field is focused from here.
                shortcuts::Effect::Run {
                    action: Action::ShowSearch,
                    ..
                } => caspar_panel_rundown::panel::show_search(ctx),
                shortcuts::Effect::Run { action, .. } => {
                    crate::host::commands::run_action(action, &mut self.hosted, ctx);
                }
                shortcuts::Effect::PreviewModifierHeld(held) => {
                    self.shell.preview_modifier_held = held
                }
                shortcuts::Effect::Status(text, ms) => {
                    self.shell.status.push(StatusMessage::timed(text, ms))
                }
                // The banner and outlines are drawn from the keyboard's state
                // every frame (`overlays`), so they follow the selection too.
                shortcuts::Effect::ReleaseHintChanged
                | shortcuts::Effect::SwitchPane
                | shortcuts::Effect::ToWidget(_) => {}
            }
        }
    }

    fn panic(&mut self) {
        let now = self.started.elapsed().as_millis() as u64;
        // With a database the device manager holds the servers and the
        // locks, and the CLEARs go to the servers. Without one there are no
        // servers: the first Esc still arms, the second clears nothing.
        if let Some(services) = self.services.as_ref() {
            crate::panic::panic_clear_all(&mut self.shell, now, &services.core);
        } else {
            self.shell.panic(now, &[], &|_, _| false);
        }
    }

    fn menu_entries(&mut self, ui: &mut Ui, entries: &[Entry], fired: &mut Vec<Command>) {
        // The actions' texts and responses, for letters typed into the open
        // menu: a label is a QAction text, so an `&` in it (an undo step
        // named "Drag & Drop" makes "Undo Drag & Drop") is a mnemonic.
        let mut letters: Vec<(String, egui::Response, Command)> = Vec::new();
        for entry in entries {
            match entry {
                Entry::Separator => {
                    caspar_common::menu::separator(ui);
                }
                Entry::Submenu { label, entries } => {
                    let button = caspar_common::menu::submenu(ui, label, |ui| {
                        crate::a11y::name_menu(ui, label);
                        self.menu_entries(ui, entries, fired)
                    });
                    self.menu_keys.submenu_button(button.response.id);
                }
                Entry::OpenRecent => {
                    let button = caspar_common::menu::submenu(ui, "Open Recent Rundown", |ui| {
                        crate::a11y::name_menu(ui, "Open Recent Rundown");
                        // `openRecentMenuHovered`: the list is read from the
                        // database again each time the submenu shows.
                        if !self.recent_menu_open {
                            self.refresh_recent();
                        }
                        self.recent_menu_seen = true;
                        // The paths are QAction texts: an `&` in a path is a
                        // mnemonic (drawn underlined, its letter triggers the
                        // entry), as in the C++ menu (caspar_common::mnemonic).
                        let recent = self.files.recent();
                        let mut responses = Vec::with_capacity(recent.len() + 1);
                        for (i, path) in recent.iter().enumerate() {
                            let r = caspar_common::menu::entry(ui, path);
                            if r.clicked() {
                                fired.push(Command::OpenRecent(i));
                            }
                            responses.push(r);
                        }
                        if !recent.is_empty() {
                            caspar_common::menu::separator(ui);
                            let r = caspar_common::menu::entry(ui, "Clear Menu");
                            if r.clicked() {
                                fired.push(Command::ClearOpenRecent);
                            }
                            responses.push(r);
                        }
                        let mut texts: Vec<&str> = recent.iter().map(String::as_str).collect();
                        if !texts.is_empty() {
                            texts.push("Clear Menu");
                        }
                        let entries: Vec<(&str, &egui::Response)> =
                            texts.iter().copied().zip(responses.iter()).collect();
                        if let Some(i) = mnemonic::menu_letters(ui, &entries) {
                            fired.push(if i < recent.len() {
                                Command::OpenRecent(i)
                            } else {
                                Command::ClearOpenRecent
                            });
                            ui.close();
                        }
                    });
                    crate::a11y::menu_role(
                        ui.ctx(),
                        button.response.id,
                        egui::accesskit::Role::MenuItem,
                        None,
                    );
                    self.menu_keys.submenu_button(button.response.id);
                }
                Entry::Action {
                    label,
                    shortcut,
                    command,
                    checkable,
                    enabled,
                    // Kept as the C++ sets it, but a QMenu shows no tooltips
                    // (`toolTipsVisible` is off): nothing on hover.
                    tooltip: _,
                } => {
                    // The playout entries show their hotkeys as loadHotkeys set them.
                    let loaded = self
                        .keyboard
                        .loaded()
                        .menu_text(*command)
                        .map(str::to_string);
                    let (label, hotkey) = match &loaded {
                        Some(text) => match text.split_once('\t') {
                            Some((name, keys)) => (name.to_string(), Some(keys.to_string())),
                            None => (
                                text.clone(),
                                self.keyboard
                                    .loaded()
                                    .shortcuts_of(Action::Command(*command))
                                    .first()
                                    .map(|s| s.to_portable()),
                            ),
                        },
                        None => (
                            self.menu_labels
                                .get(command)
                                .cloned()
                                .unwrap_or_else(|| label.to_string()),
                            None,
                        ),
                    };
                    // Laid out as QMenu lays out a QAction: check column,
                    // text, then the menu's shortcut column.
                    let keys = match hotkey {
                        Some(keys) => Some(keys),
                        None => shortcut.map(|text| menu_shortcut_text(ui, text)),
                    };
                    let enabled = self.menu_enabled.get(command).copied().unwrap_or(*enabled);
                    let mut item = caspar_common::menu::Item::new(&label)
                        .shortcut(keys.as_deref())
                        .enabled(enabled);
                    if *checkable {
                        item = item.checkable(self.shell.is_checked(*command));
                    }
                    let response = item.ui(ui);
                    if response.clicked() {
                        fired.push(*command);
                    }
                    if enabled {
                        letters.push((label, response, *command));
                    }
                }
            }
        }
        let typed: Vec<(&str, &egui::Response)> =
            letters.iter().map(|(t, r, _)| (t.as_str(), r)).collect();
        if let Some(i) = mnemonic::menu_letters(ui, &typed) {
            fired.push(letters[i].2);
            ui.close();
        }
    }

    /// Item 281: a paste key's text goes to the rundowns' clipboard for this
    /// frame (on Wayland the window's own seat read it, which every
    /// compositor serves), and on Wayland what the rundowns copied is copied
    /// through the window as well, as Qt's `QClipboard` does.
    fn clipboard_bridge(&mut self, ctx: &egui::Context) {
        let Some(bridge) = self.hosted.rundown_vm_mut().clipboard_bridge() else {
            return;
        };
        let paste = ctx.input(|i| {
            i.events.iter().find_map(|e| {
                if let egui::Event::Paste(text) = e {
                    Some(text.clone())
                } else {
                    None
                }
            })
        });
        // Only on Wayland, where the window's seat is the one source every
        // compositor serves; elsewhere the system clipboard is read as Qt
        // reads it (and a test's Paste event may carry other text).
        let wayland = crate::os_clipboard::wayland_session();
        bridge.offer_paste(paste.as_deref().filter(|_| wayland));
        if let Some(text) = bridge.take_copied() {
            if crate::os_clipboard::wayland_session() {
                ctx.copy_text(text);
            }
        }
    }

    /// Whether the menus are the system's (macOS) rather than in the window.
    fn has_native_menu(&self) -> bool {
        #[cfg(target_os = "macos")]
        return self.native_menu.is_some();
        #[cfg(not(target_os = "macos"))]
        false
    }

    /// Whether a dialog is open over the main window, so its menus and
    /// shortcuts do nothing.
    #[cfg(target_os = "macos")]
    fn dialog_open(&self, ctx: &egui::Context) -> bool {
        self.dialog_covers(ctx) || egui::Popup::is_any_open(ctx)
    }

    /// Whether one of the window's dialogs or message boxes is open.
    fn dialog_covers(&self, ctx: &egui::Context) -> bool {
        // egui modals (every `caspar_common::dialog::MessageBox`, the
        // Timed Channel Lock and Custom Delay boxes), the panels' `exec()`
        // dialogs (Inspector key/value, Sheet Actions) and the preset dialog.
        ctx.memory(|m| m.top_modal_layer()).is_some()
            || caspar_common::dialog::modal_box_open(ctx)
            || caspar_common::dialog::exec_open(ctx)
            || self.preset_dialog.is_open()
            || self.show_settings
            || self.services.as_ref().is_some_and(|s| s.settings_open())
            || self.help.modal_open()
            || self.repository.dialog_open()
            || self.files.dialog_open()
            || self.as_run_export.is_open()
            || self.window_prompt.is_some()
    }

    /// macOS: brings the native bar up to date and returns what was chosen.
    #[cfg(target_os = "macos")]
    fn native_menu_frame(&mut self, ctx: &egui::Context) -> Vec<Command> {
        // What was chosen first: an Open Recent entry's number counts in the
        // list the bar showed, so the list is not read again under it.
        let fired = self
            .native_menu
            .as_mut()
            .map(|native| native.fired())
            .unwrap_or_default();
        let chose_recent = fired.iter().any(|c| matches!(c, Command::OpenRecent(_)));
        // `openRecentMenuHovered` reads the list each time the submenu opens;
        // the native submenu cannot ask, so the list is read every 2 s.
        if !chose_recent
            && self
                .recent_read
                .is_none_or(|t| t.elapsed() > Duration::from_secs(2))
        {
            self.recent_read = Some(Instant::now());
            self.refresh_recent();
        }
        let focus = if ctx.text_edit_focused() {
            shortcuts::field::Focus::LineEdit
        } else {
            shortcuts::field::Focus::Other
        };
        let modal = self.dialog_open(ctx);
        let recent = self.files.recent().to_vec();
        let menu_enabled = &self.menu_enabled;
        let shell = &self.shell;
        let labels = &self.menu_labels;
        let loaded = self.keyboard.loaded();
        // `editMenu`'s `aboutToShow` commits an Inspector edit in progress
        // before Undo is drawn; the native menu cannot ask when it opens, so
        // Undo is on while there is one to commit.
        let inspector_edit = self.hosted.rundown.model.rundown().has_edit_capture();
        let inputs = crate::native_menu::Inputs {
            enabled: &|c, e| {
                (c == Command::Undo && inspector_edit) || menu_enabled.get(&c).copied().unwrap_or(e)
            },
            checked: &|c| shell.is_checked(c),
            label: &|c, l| {
                loaded
                    .menu_text(c)
                    .map(str::to_string)
                    .or_else(|| labels.get(&c).cloned())
                    .unwrap_or_else(|| l.to_string())
            },
            focus,
            modal,
        };
        let Some(native) = self.native_menu.as_mut() else {
            return Vec::new();
        };
        native.sync(&inputs, &recent);
        if fired.contains(&Command::Undo) || fired.contains(&Command::Redo) {
            // `editMenu` `aboutToShow`: the Inspector edit in progress is the
            // step Undo takes.
            crate::host::undo::about_to_show_edit_menu(&mut self.hosted.rundown.model);
            self.follow_undo();
        }
        fired
    }

    #[cfg(not(target_os = "macos"))]
    fn native_menu_frame(&mut self, _ctx: &egui::Context) -> Vec<Command> {
        Vec::new()
    }

    /// `refreshOpenRecent` / `openRecentMenuHovered`: the recent rundowns
    /// from the database (none without one), into the File menu's list and
    /// every rundown panel's menu.
    fn refresh_recent(&mut self) {
        let store: &dyn caspar_rundown_io::Store = match &self.services {
            Some(services) => &*services.core.database,
            None => &NoStore,
        };
        let mut tabs = WorkspaceTabs::new(&mut self.tab_files, &mut self.hosted.rundown.model);
        self.files.refresh_recent(&mut tabs, store);
    }

    fn menu_bar(&mut self, ui: &mut Ui) -> Vec<Command> {
        let mut fired = Vec::new();
        self.recent_menu_seen = false;
        let menus = self.menus.clone();
        let chrome = MenuChrome::of(self.shell.theme, &self.shell.theme.effective_palette());
        chrome.paint_bar_line(ui, ui.max_rect());
        let bar_style = chrome;
        let config = caspar_common::menu::config_with(chrome.look());
        let mut lit = None;
        let mut titles = Vec::with_capacity(menus.len());
        self.menu_keys.before_bar(ui.ctx());
        // Windows underlines menu mnemonics while the bar has the keyboard.
        mnemonic::set_menu_bar_keys(ui.ctx(), self.menu_keys.active());
        let keyboard = self.menu_keys.highlighted();
        egui::MenuBar::new()
            .config(config)
            .style(move |style: &mut egui::Style| bar_style.apply_bar(style))
            .ui(ui, |ui| {
                // egui gives the bar the role of a menu; Qt's is a menu bar.
                crate::a11y::menu_role(
                    ui.ctx(),
                    ui.unique_id(),
                    egui::accesskit::Role::MenuBar,
                    None,
                );
                for (index, menu) in menus.iter().enumerate() {
                    let highlighted = self.lit_title == Some(index) || keyboard == Some(index);
                    let (now, _, id) = chrome.title(ui, menu.title, highlighted, |ui| {
                        // `editMenu` `aboutToShow` -> `InspectorUndo::commit`:
                        // the Undo the menu offers is the edit in progress.
                        if menu.entries.iter().any(|e| {
                            matches!(
                                e,
                                Entry::Action {
                                    command: Command::Undo,
                                    ..
                                }
                            )
                        }) {
                            crate::host::undo::about_to_show_edit_menu(
                                &mut self.hosted.rundown.model,
                            );
                            self.follow_undo();
                        }
                        // `#menuView::item, #menuRundown::item, #menuOther::item
                        // { padding-left: 0px; }`
                        if matches!(menu.title, "View" | "Rundown" | "Other") {
                            caspar_common::menu::set_menu_look(
                                ui,
                                chrome.look().with_padding_left(0.0),
                            );
                        }
                        self.menu_entries(ui, &menu.entries, &mut fired);
                    });
                    titles.push(id);
                    if now {
                        lit = Some(index);
                    }
                }
            });
        self.recent_menu_open = self.recent_menu_seen;
        self.menu_keys
            .after_bar(ui.ctx(), titles, !fired.is_empty());
        if lit != self.lit_title {
            self.lit_title = lit;
            ui.ctx().request_repaint();
        }
        fired
    }

    /// The servers the status panel lists: the running client's; none
    /// without a database.
    fn server_infos(&self) -> Vec<caspar_panel_status::server_status::ServerInfo> {
        if let Some(services) = &self.services {
            return services
                .servers()
                .into_iter()
                .map(|s| caspar_panel_status::server_status::ServerInfo {
                    name: s.name,
                    channels: s.channels,
                    connected: s.connected,
                    version: s.version,
                })
                .collect();
        }
        Vec::new()
    }

    /// `updateReleaseHint`'s banner, while a release hotkey is held.
    fn release_hint(&self, ctx: &egui::Context) -> Option<shortcuts::ReleaseHint> {
        // What will fire: the selection in the rundown being shown.
        let items = self.hosted.rundown.model.release_items();
        let held = shortcuts::egui_input::mods(ctx.input(|i| i.modifiers));
        self.keyboard
            .release_hint(&items, self.shell.preview_mode, held)
    }

    fn overlays(&self, ctx: &egui::Context, rect: egui::Rect) {
        let painter = ctx.layer_painter(LayerId::new(
            Order::Foreground,
            egui::Id::unique("caspar-overlays"),
        ));
        if let Some(color) = self.shell.preview_border() {
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(3.0, color.to_color32()),
                StrokeKind::Inside,
            );
        }
        if let Some(label) = self.shell.lock_label() {
            let red = Color32::from_rgba_unmultiplied(198, 40, 40, 230);
            painter.rect_stroke(rect, 0.0, Stroke::new(3.0, red), StrokeKind::Inside);
            // "font-size: 11px; font-weight: bold".
            let galley = painter.layout_no_wrap(
                label,
                FontId::new(11.0, egui::FontFamily::Name(theme::BOLD.into())),
                Color32::WHITE,
            );
            let size = galley.size() + egui::vec2(20.0, 6.0);
            let r = egui::Rect::from_min_size(
                egui::pos2(rect.center().x - size.x / 2.0, rect.top() + 3.0),
                size,
            );
            painter.rect_filled(
                r,
                egui::CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 6,
                    se: 6,
                },
                red,
            );
            painter.galley(r.min + egui::vec2(10.0, 3.0), galley, Color32::WHITE);
        }
        if let Some(hint) = self.release_hint(ctx) {
            // White bold text, padding 6px 14px, radius 4, centred 12 px
            // above the bottom of the central widget.
            let [r, g, b, a] = hint.background();
            let fill = Color32::from_rgba_unmultiplied(r, g, b, a);
            let font = FontId::new(
                self.shell.font_px,
                egui::FontFamily::Name(theme::BOLD.into()),
            );
            let galley = painter.layout_no_wrap(hint.text, font, Color32::WHITE);
            let size = galley.size() + egui::vec2(28.0, 12.0);
            let banner = egui::Rect::from_min_size(
                egui::pos2(
                    rect.center().x - size.x / 2.0,
                    rect.bottom() - size.y - 12.0,
                ),
                size,
            );
            painter.rect_filled(banner, 4.0, fill);
            painter.galley(banner.min + egui::vec2(14.0, 6.0), galley, Color32::WHITE);
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let closed = self.services.as_mut().and_then(|s| s.settings_ui(ctx));
        crate::frame_stats::mark("settings");
        // Appearance, font size and the rundown's settings follow Settings
        // while it is open, as the original's style sheet and caches do.
        if let Some(services) = self.services.as_mut() {
            let changes = services.take_appearance_changes();
            if !changes.is_empty() {
                self.shell.config = settings_from(services);
                appearance_service::apply(&changes, &mut self.shell, &mut self.hosted);
            }
        }
        // `hotkeyChanged()` -> `loadHotkeys()`: as soon as Settings wrote a
        // hotkey, not when the dialog closes.
        if let Some(services) = self.services.as_mut() {
            if services.take_hotkeys_changed() {
                self.shell.config = settings_from(services);
                self.keyboard.reload(&self.shell.config);
            }
        }
        if let Some(caspar_panel_settings::settings_dialog::Outcome::Accepted { restart, .. }) =
            &closed
        {
            // Settings read only when the client starts (build 316).
            if !restart.is_empty() {
                self.window_prompt = Some((
                    caspar_panel_settings::modal::Prompt::question(
                        "Restart the Client?",
                        caspar_panel_settings::settings_dialog::restart_question(restart),
                    )
                    .with_default(caspar_panel_settings::modal::Answer::No),
                    WindowPrompt::Restart,
                ));
            }
        }
        if let Some(caspar_panel_settings::settings_dialog::Outcome::Accepted { .. }) = closed {
            // Settings wrote the database: the window follows it, as the
            // original's style sheet and layout are reloaded after OK.
            if let Some(services) = &self.services {
                self.shell.config = settings_from(services);
                self.shell.reload_appearance();
                self.hosted.action.set_theme(self.shell.theme);
                // The cache, template push or live run sheet may have been
                // switched on.
                self.hosted.sheets.start_cache_server();
                // A new address or interval only counts once the relay's
                // timer is rebuilt on it (`RelayClient::start`).
                self.hosted.sheets.start_relay();
                let height = ctx.content_rect().height();
                self.rebuild_dock(height);
            }
            // The auto-save settings live in that dialog
            // (`applyAutoSaveSettings` after Settings closes).
            self.with_files(|files, _, store, _| files.apply_settings(store, Instant::now()));
        }
        self.hosted.sheets.dialogs(ctx);
        crate::frame_stats::mark("sheets-dialogs");
        self.window_prompts(ctx);
        if let Some(day) = self.as_run_export.ui(ctx) {
            self.export_as_run(day);
        }
        // Settings > Check for Updates... (`SettingsDialog::openUpdateDialog`).
        if let Some(services) = self.services.as_mut() {
            if services.take_update_requested() {
                self.help.open_update();
            }
        }
        self.help.theme = self.shell.theme;
        if self.help.ui(ctx) == crate::host::help::Outcome::Quit {
            // The updater script waits for this process; quit as File > Quit.
            self.execute(ctx, Command::Quit);
        }
        if self.show_settings {
            let mut open = self.show_settings;
            let mut changed = false;
            egui::Window::new("Settings")
                .collapsible(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    egui::Grid::new("settings-appearance")
                        .num_columns(2)
                        .show(ui, |ui| {
                            ui.label("Theme:");
                            let current = self.shell.theme;
                            let themes = theme::Theme::ALL;
                            let mut index = themes
                                .iter()
                                .position(|t| *t == current)
                                .unwrap_or(usize::MAX);
                            if caspar_widgets::ComboBox::from_id_salt("theme")
                                .selected_text(current.name())
                                .show_index(ui, &mut index, themes.len(), |i| themes[i].name())
                                .changed()
                            {
                                self.shell.config.set("Theme", themes[index].name());
                                changed = true;
                            }
                            ui.end_row();
                            ui.label("Font size:");
                            let mut size = self.shell.font_px as i32;
                            if ui
                                .add(
                                    caspar_widgets::SpinBox::new(&mut size)
                                        .range(8..=24)
                                        .suffix(" px"),
                                )
                                .changed()
                            {
                                self.shell.config.set("FontSize", size.to_string());
                                changed = true;
                            }
                            ui.end_row();
                            ui.label("Preview border:");
                            let mut on = self.shell.show_preview_border;
                            if ui
                                .checkbox(&mut on, "Show while preview mode is on")
                                .changed()
                            {
                                self.shell
                                    .config
                                    .set("ShowPreviewBorder", if on { "true" } else { "false" });
                                changed = true;
                            }
                            ui.end_row();
                        });
                    ui.label(
                        egui::RichText::new("The full Settings dialog is ported with the core.")
                            .small()
                            .weak(),
                    );
                });
            self.show_settings = open;
            if changed {
                self.execute(ctx, Command::Settings);
                self.shell.reload_appearance();
                self.shell.switch_theme();
                let vm = self.hosted.rundown_vm_mut();
                let mut settings = caspar_panel_rundown::RundownViewModel::view(&*vm)
                    .settings
                    .clone();
                settings.tree = self.shell.theme.rundown_tree_colors();
                settings.tab_row = self.shell.theme.rundown_tab_row();
                vm.set_settings(settings);
            }
        }
    }
}

/// Each server's channel rates by name, channel 1 first: its
/// `ChannelFormats` (comma-separated) looked up in the Format table
/// (`RundownWidgetHelper::getChannelFps`).
fn channel_fps(database: &caspar_db::Database) -> std::collections::HashMap<String, Vec<f64>> {
    let formats: std::collections::HashMap<String, f64> = database
        .get_formats()
        .into_iter()
        .map(|f| (f.name, f.frames_per_second.trim().parse().unwrap_or(0.0)))
        .collect();
    database
        .get_devices()
        .into_iter()
        .map(|d| {
            let rates = d
                .channel_formats
                .split(',')
                .map(|name| formats.get(name).copied().unwrap_or(0.0))
                .collect();
            (d.name, rates)
        })
        .collect()
}

/// macOS: the global menu bar, installed in place of winit's default one.
/// `CASPAR_IN_WINDOW_MENU=1` keeps the in-window bar instead.
#[cfg(target_os = "macos")]
fn native_menu(ctx: &egui::Context) -> Option<crate::native_menu::mac::NativeMenu> {
    if std::env::var_os("CASPAR_IN_WINDOW_MENU").is_some_and(|v| v == "1") {
        return None;
    }
    // AppKit menus exist only on the main thread (`muda::Menu::new` panics
    // elsewhere): a window built on another thread, as libtest's window
    // tests do, keeps the in-window bar. Rust names the main thread "main".
    if std::thread::current().name() != Some("main") {
        return None;
    }
    let bar = crate::native_menu::native_bar(&menu::menu_bar(), crate::shell::APPLICATION_NAME);
    match crate::native_menu::mac::NativeMenu::new(bar, Some(ctx.clone())) {
        Ok(native) => {
            native.install();
            Some(native)
        }
        Err(error) => {
            log::warn!("The macOS menu bar could not be built, using the window's: {error}");
            None
        }
    }
}

/// The active rundown's path (`ActiveRundownChangedEvent`): the current tab
/// of the focused pane, "New Rundown" when there is none.
fn active_rundown_path(hosted: &mut HostedPanels) -> String {
    Some(hosted.rundown_vm_mut().path())
        .filter(|path| !path.is_empty())
        .unwrap_or_else(|| crate::rundown_vm::NEW_RUNDOWN.to_string())
}

/// The rundown panel's title: the active tab's.
fn rundown_title(hosted: &mut HostedPanels) -> String {
    hosted.rundown_vm_mut().title()
}

/// A shortcut as the C++ menu shows it: Qt's own text (`Ctrl+\`, `Ins`),
/// which is what `menu.rs` holds. On macOS Qt shows the symbols, as egui does.
fn menu_shortcut_text(ui: &Ui, text: &str) -> String {
    if cfg!(target_os = "macos") {
        if let Some(s) = menu::parse_shortcut(text) {
            return ui.ctx().format_shortcut(&s);
        }
    }
    text.to_string()
}

struct Viewer<'a> {
    cx: PanelContext<'a>,
    /// The panels' frames.
    style: &'a dock::FrameStyle,
    compact: bool,
    guard: &'a mut crate::panel_guard::PanelGuard,
    focus: &'a mut crate::a11y::PanelFocus,
    /// What the panels that size to their content drew this frame
    /// (`dock::sizes_to_content`): id and page height.
    content_heights: Vec<(String, f32)>,
}

/// The Appearance header colours for a panel in [`dock::OWN_TAB_WIDGET`]
/// (it draws its tab bar with `caspar_common::panel_tabs`); none for the
/// others, whose title tab the dock paints with [`Viewer::tab_look`]. The
/// high-contrast palette keeps the theme's marking, as `tab_look` does.
fn own_tab_widget_header(
    tab: &Tab,
    cx: &PanelContext<'_>,
) -> caspar_common::panel_tabs::HeaderColors {
    let Tab::Panel(id) = tab else {
        return Default::default();
    };
    let shell = &cx.host.shell;
    if !dock::OWN_TAB_WIDGET.contains(&id.as_str()) || shell.theme.effective_palette().high_contrast
    {
        return Default::default();
    }
    let colors = shell.appearance.header(HeaderOwner::Panel(id));
    caspar_common::panel_tabs::HeaderColors {
        line: colors.line.map(|c| c.to_color32()),
        block: colors.block.map(|c| c.to_color32()),
        text: colors.text.map(|c| c.to_color32()),
        own_block: shell.appearance.block_is_panels_own(id),
    }
}

/// What a panel's tab is called: on its tab, and to a screen reader.
fn tab_title(tab: &Tab, hosted: &mut HostedPanels) -> String {
    match tab {
        Tab::Panel(id) => panel_registry::display_name(id).to_string(),
        Tab::Rundown => rundown_title(hosted),
        Tab::SimpleMode => "Simple Mode".to_string(),
    }
}

impl Viewer<'_> {
    /// One panel in its `QTabWidget` frame.
    fn panel(&mut self, ui: &mut Ui, tab: &Tab, frame: &dock::PanelFrame) {
        let key = tab.key().to_string();
        let name = match tab {
            Tab::Panel(id) => panel_registry::display_name(id).to_string(),
            Tab::Rundown => "Rundown".to_string(),
            Tab::SimpleMode => "Simple Mode".to_string(),
        };
        let title = tab_title(tab, self.cx.hosted);
        let look = self.tab_look(tab);
        frame.paint(
            ui,
            egui::Id::unique(("caspar-panel-tab", key.as_str())),
            &title,
            self.style,
            look,
        );
        let mut page = frame.page_ui(ui, egui::Id::unique(("caspar-panel", key.as_str())));
        let ui = &mut page;
        // A panel without a title tab draws the header itself (its own tab
        // row): Settings > Appearance's header colours go to that row. The
        // panels of `dock::OWN_TAB_WIDGET` get theirs through
        // `own_tab_widget_header` below.
        let own_tab_widget =
            matches!(tab, Tab::Panel(id) if dock::OWN_TAB_WIDGET.contains(&id.as_str()));
        // The rundown's own tab row takes the Rundown header colours
        // (`#tabWidgetRundown QTabBar::tab:selected`, `#treeWidgetRundown {
        // border-top-color }`).
        if matches!(tab, Tab::Rundown) {
            let header = self.cx.host.shell.appearance.header(HeaderOwner::Rundown);
            caspar_panel_rundown::panel::set_header_colors(
                ui.ctx(),
                caspar_panel_rundown::panel::HeaderColors {
                    block: header.block.map(|c| c.to_color32()),
                    text: header.text.map(|c| c.to_color32()),
                    line: header.line.map(|c| c.to_color32()),
                },
            );
        }
        let tab_colors =
            (!dock::has_title_tab(tab) && !own_tab_widget && !matches!(tab, Tab::Rundown))
                .then(|| {
                    let owner = match tab {
                        Tab::Rundown => HeaderOwner::Rundown,
                        Tab::Panel(_) | Tab::SimpleMode => HeaderOwner::Panel(&key),
                    };
                    let header = self.cx.host.shell.appearance.header(owner);
                    (header != Default::default()).then(|| {
                        let saved = caspar_common::panel_tabs::colors(ui.ctx());
                        let mut colors = saved;
                        if let Some(block) = header.block {
                            colors.tab_selected = block.to_color32();
                        }
                        if let Some(text) = header.text {
                            colors.selected_text = text.to_color32();
                        }
                        if let Some(line) = header.line {
                            colors.pane_line = line.to_color32();
                        }
                        caspar_common::panel_tabs::set_colors(ui.ctx(), colors);
                        saved
                    })
                })
                .flatten();
        let Viewer {
            cx,
            compact,
            guard,
            focus,
            content_heights,
            ..
        } = self;
        let content_top = ui.min_rect().top();
        // Each panel is a named region; Ctrl+F6 lands here (item 120).
        focus.region(ui, &title);
        let _timed = crate::frame_stats::PanelTimer::start(&key);
        // A panic in a panel is caught here: the panel shows the error and
        // the rest of the client, playout included, carries on (#105).
        // A panel that draws its own tab widget gets the Appearance header
        // colours for its tab bar (`WidgetHeaderCSS` reaches every
        // QTabWidget).
        let header = own_tab_widget_header(tab, cx);
        let ctx = ui.ctx().clone();
        caspar_common::panel_tabs::with_header(&ctx, header, || {
            caspar_widgets::in_tab(ui, frame.bar, |ui| {
                guard.show(ui, &key, &name, |ui| match tab {
                    Tab::Panel(id) => match PanelKind::from_id(id) {
                        Some(kind) => panels::draw(kind, ui, cx),
                        None => {
                            ui.label(format!("{id}: no such panel"));
                        }
                    },
                    Tab::Rundown => panels::rundown(ui, cx, *compact),
                    Tab::SimpleMode => panels::simple_mode(ui, cx),
                })
            })
        });
        if let Some(saved) = tab_colors {
            caspar_common::panel_tabs::set_colors(ui.ctx(), saved);
        }
        if crate::dock::sizes_to_content(&key) {
            content_heights.push((key, ui.min_rect().bottom() - content_top));
        }
        // Curve's and Light's box, over the panel's edge. Not round the
        // rundown column or Simple Mode: `#tabWidgetRundown::pane {
        // border-width: 0px }` in every theme, and Simple Mode is a bare
        // widget in a margin-less container.
        if !matches!(tab, Tab::Rundown | Tab::SimpleMode) {
            frame.paint_pane(ui, self.style);
        }
    }

    /// The title tab's colours: the theme's, the panel's own tab fill
    /// (`#tabWidgetClock QTabBar::tab`), the Appearance header colours.
    fn tab_look(&self, tab: &Tab) -> dock::TabLook {
        let mut look = self.style.tab;
        let owner = match tab {
            Tab::Panel(id) => HeaderOwner::Panel(id),
            Tab::Rundown => HeaderOwner::Rundown,
            Tab::SimpleMode => return look,
        };
        let colors = self.cx.host.shell.appearance.header(owner);
        // Flat's single-tab panels show their title as plain text over the
        // panel (`#tabWidgetClock QTabBar::tab { transparent }`), not in a
        // blue tab. The high-contrast palette keeps every tab marked.
        let theme = self.cx.host.shell.theme;
        if let Some(fill) = theme
            .panel_tab_fill(tab.key())
            .filter(|_| !theme.effective_palette().high_contrast)
        {
            look.fill = fill.to_color32();
            if fill.a == 0 {
                look.outline = Color32::TRANSPARENT;
            }
        }
        // The panel's page under its tab bar, where the theme colours it
        // (`#tabServer { background-color }`): the whole page, edge to
        // edge, as Qt's page fills its `QTabWidget`. A panel that draws its
        // own tab row (Audio Levels) fills its page under that row itself
        // (`panel_tabs::pane`).
        look.page = theme
            .panel_page_fill(tab.key())
            .filter(|_| !theme.effective_palette().high_contrast && dock::has_title_tab(tab))
            .map(|fill| fill.to_color32());
        if let Some(block) = colors.block {
            look.fill = block.to_color32();
        }
        if let Some(text) = colors.text {
            look.text = text.to_color32();
        }
        // `WidgetHeaderCSS`: the line colour is the pane's top edge, the
        // line the tab stands on; it never boxes the tab.
        if let Some(line) = colors.line {
            look.line = Some(line.to_color32());
        }
        look
    }
}

impl eframe::App for CasparApp {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        if caspar_common::wayland_frame::drawn() {
            // Transparent around the frame's rounded corners; the frame
            // paints everything else.
            [0.0; 4]
        } else {
            // eframe's default.
            let _ = visuals;
            egui::Color32::from_rgba_unmultiplied(12, 12, 12, 180).to_normalized_gamma_f32()
        }
    }

    /// While an input method composes in a text field, the keys are its own
    /// (Qt's `QInputMethod` sees them before the shortcut map and the field).
    /// Taken out before egui reads them: egui already drops the focus on
    /// Esc when the frame begins. Then the menu bar's own keys.
    ///
    /// Item 282: wheel notches scroll as Qt's lists do.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        let field = ctx
            .text_edit_focused()
            .then(|| ctx.memory(|m| m.focused()))
            .flatten();
        self.composition.filter(field, &mut raw_input.events);
        self.menu_raw_input(ctx, raw_input);
        // A combo or spin box under the mouse steps once a notch (ten with
        // Ctrl): it gets the notches as they came, not as pixels.
        let pointer = raw_input
            .events
            .iter()
            .rev()
            .find_map(|e| {
                if let egui::Event::PointerMoved(p) = e {
                    Some(*p)
                } else {
                    None
                }
            })
            .or_else(|| ctx.input(|i| i.pointer.latest_pos()));
        let notches = if caspar_widgets::take_wheel_claim(ctx, pointer) {
            caspar_widgets::set_frame_notches(ctx, &[]);
            false
        } else {
            // The notches as they came, for a combo or spin box the wheel
            // lands on before it could claim it.
            let mut raw_notches = [caspar_widgets::Notch {
                lines: 0.0,
                ctrl: false,
            }; 8];
            let mut count = 0;
            for event in &raw_input.events {
                if let egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta,
                    modifiers,
                    ..
                } = event
                {
                    if delta.y != 0.0 && !modifiers.alt && count < raw_notches.len() {
                        raw_notches[count] = caspar_widgets::Notch {
                            lines: delta.y,
                            ctrl: modifiers.ctrl || modifiers.command,
                        };
                        count += 1;
                    }
                }
            }
            caspar_widgets::set_frame_notches(ctx, &raw_notches[..count]);
            self.habits.rewrite_wheel(raw_input)
        };
        caspar_common::wheel::mark_notches(ctx, notches);
        self.os_drags.raw_input(ctx, raw_input);
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.logic_pass(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.drawn_since_logic = true;
        let began = Instant::now();
        // When the frame had no `logic` call first.
        crate::frame_stats::watchdog_begin();
        crate::native_dialogs::install();
        self.waker.frame_began();
        self.frame_stats.begin();
        let ctx = ui.ctx().clone();
        caspar_common::drag_look::cancel_on_escape(&ctx);
        #[cfg(feature = "webview")]
        self.hosted.media.attach_template_view(frame);
        self.os_drags.attach(frame, &ctx);
        // The drawn Wayland frame (and the opaque fill under the panels) goes
        // first and on its own: a panic in the rest of the frame then still
        // leaves a window the operator can see, move and close.
        if caspar_common::wayland_frame::drawn() {
            let title = self.window_title.clone().unwrap_or_default();
            let frame = &mut self.wayland_frame;
            if let Err(caught) =
                caspar_log::crash::catch("the window frame", || frame.show(ui, &title))
            {
                self.guard.record(crate::panel_guard::FRAME, caught);
            }
        }
        // A panic outside the panels (a menu, a dialog) skips the rest of the
        // frame rather than ending the process and playout with it.
        let frame_panicked = match caspar_log::crash::catch("the window", || self.frame(ui)) {
            // Open dialogs keep their place across frames that draw none
            // (minimized, a panic): os_window::frame_drawn.
            Ok(()) => {
                caspar_common::os_window::frame_drawn(&ctx);
                false
            }
            Err(caught) => {
                self.guard.record(crate::panel_guard::FRAME, caught);
                ctx.request_repaint();
                true
            }
        };
        // The text fields' standard context menu (work item 423).
        caspar_common::context_key::end_frame(ui);
        // What this frame's keys, clicks, menus and OSC triggers played goes
        // to the servers now, as the original sends from inside the key or
        // signal handler, not at the start of the next frame, which may be
        // up to 50 ms away (work item 190, docs/performance.md#on-air-latency).
        if !self.shut_down {
            let (hosted, services) = (&mut self.hosted, self.services.as_ref());
            if let Err(caught) =
                caspar_log::crash::catch("the window's playout", || hosted.play(services))
            {
                self.guard.record(crate::panel_guard::PLAYOUT, caught);
                ctx.request_repaint();
            }
            if self.hosted.has_onair_events() {
                ctx.request_repaint();
            }
        }
        self.os_drags
            .after_frame(&ctx, &mut self.hosted.rundown.model);
        self.guard.window_banner(&ctx);
        // Every dialog has been shown: their owners and the modal block
        // (Qt's exec()) go to the operating system before the pass ends.
        crate::native_dialogs::sync(&ctx, frame_panicked);
        // Qt's message box and menu sounds (Windows), after the frame drew
        // every box and menu.
        crate::attention::pump(&ctx);
        if let Some(areas) = self.visual_areas.as_mut() {
            areas.frame(&ctx);
        }
        self.frame_stats.frame(&ctx, began, frame.info().cpu_usage);
        self.first_frame.frame_built();
        if self.milestones.pending() {
            let servers = self.services.as_ref().map_or((0, 0), |s| {
                (
                    s.core.devices.connected_count(),
                    s.core.devices.device_count(),
                )
            });
            self.milestones
                .frame(servers, self.hosted.library.listed_clips());
        }
        crate::frame_stats::watchdog_end();
    }

    /// The window has closed: `main` after `application.exec()`.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        crate::native_dialogs::release_all();
        self.finish_restart();
        self.shut_down();
    }
}

impl CasparApp {
    /// Where the keyboard is in the menu bar (tests).
    pub fn menu_mode(&self) -> crate::menu_keys::Mode {
        self.menu_keys.mode()
    }

    /// The menu bar's keys ([`crate::menu_keys`]), before egui reads the
    /// input. Not on macOS, where the system's menu bar has them.
    pub fn menu_raw_input(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if cfg!(target_os = "macos") {
            return;
        }
        // Find and Replace and the other modeless dialogs are windows of
        // their own in Qt: the main window's bar never sees their Alt.
        let blocked = !raw_input.focused
            || self.modal_open(ctx)
            || caspar_common::dialog::modeless_active(ctx);
        self.menu_keys
            .set_main_focus(self.focus_return.main_focus());
        self.menu_keys.raw_input(ctx, raw_input, blocked);
    }

    /// A dialog is up that Qt would show as a window of its own (see
    /// `handle_keys`): the main window's menu bar and shortcuts do not get
    /// the keys.
    fn modal_open(&self, ctx: &egui::Context) -> bool {
        ctx.memory(|m| m.top_modal_layer()).is_some()
            || caspar_common::dialog::exec_open(ctx)
            || self.files.dialog_open()
            || self.window_prompt.is_some()
            || self.preset_dialog.is_open()
            || self.show_settings
            || self.services.as_ref().is_some_and(|s| s.settings_open())
            // Server Download and Server Config are `show()`n, not modal.
            || self.help.modal_open()
            || self.repository.dialog_open()
            || self.as_run_export.is_open()
            // A native file dialog is up (crate::picker).
            || crate::picker::busy()
            || caspar_common::dialog::modal_box_open(ctx)
            || self.dialog_covers(ctx)
    }

    /// The window title as last sent to the window (`None` before the first
    /// frame).
    pub fn window_title(&self) -> Option<&str> {
        self.window_title.as_deref()
    }

    /// Quit ([`crate::shutdown`]): once, after the window agreed to close.
    pub fn shut_down(&mut self) -> Option<crate::shutdown::Report> {
        if std::mem::replace(&mut self.shut_down, true) {
            return None;
        }
        self.startup = None;
        let mut parts = crate::shutdown::ClientParts {
            media: Some(&mut self.hosted.media),
            sheets: Some(&self.hosted.sheets),
            services: self.services.as_mut(),
            markers: self.markers.take(),
        };
        Some(crate::shutdown::run(&mut parts))
    }

    /// Changes the database file refused (another client holding it longer
    /// than the busy timeout, a read-only or full disk): said on the status
    /// bar for ten seconds, where the C++ client only logged them (work item
    /// 291, `caspar-db/COMPATIBILITY.md`).
    fn database_failures(&mut self) {
        let Some(services) = &self.services else {
            return;
        };
        if let Some(failure) = services.core.database.take_write_failures().pop() {
            self.shell
                .status
                .push(StatusMessage::timed(failure.message(), 10000).important());
        }
    }

    /// One frame of the window.
    fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.restyle(&ctx);
        crate::frame_stats::mark("restyle");
        // MainWindow::activeRundownChanged (#51).
        let title = crate::window::title_with_rundown(
            &self.shell.title(),
            &active_rundown_path(&mut self.hosted),
        );
        // Only when it changes: every viewport command asks egui for another
        // frame at once, so sending it each frame kept the window drawing
        // flat out (item 119).
        // Again when the scale changes: winit keeps the minimum in physical
        // pixels, so a minimum sent at the old scale is wrong on the new one
        // (Qt keeps its minimum in device-independent pixels).
        let fitted = fitting_min_size(self.min_size, self.screen.max_inner());
        if let Some(min_size) =
            min_size_to_send(&mut self.sent_min_size, fitted, ctx.pixels_per_point())
        {
            // The drawn Wayland frame sits inside the window's surface.
            let min = if caspar_common::wayland_frame::drawn() {
                caspar_common::wayland_frame::outer_size(min_size)
            } else {
                min_size
            };
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(min));
        }
        if self.window_title.as_deref() != Some(title.as_str()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = Some(title);
        }
        // The window opened on another screen than the one the layout was
        // first fitted to: fit it again, once, as the C++ (which knows its
        // screen before the layout is built) would have.
        if self.started.elapsed() < STARTUP_REFIT
            && screen_height(&mut self.screen) != self.fitted_to
        {
            self.rebuild_dock(ctx.content_rect().height());
        }
        self.clipboard_bridge(&ctx);
        self.key_order.apply(&ctx);
        // Alt+letter mnemonics (buttons, rundown tabs) take their keys
        // before the window's own shortcuts see them, as Qt's shortcut map
        // does; Windows draws their underlines once Alt was pressed.
        mnemonic::set_always_underline(&ctx, crate::theme::high_contrast::keyboard_cues());
        if ctx.input(|i| {
            i.events.iter().any(
                |e| matches!(e, egui::Event::Key { pressed: true, modifiers, .. } if modifiers.alt),
            )
        }) {
            // A playout hotkey (or its Alt preview twin) on a mnemonic's key
            // takes its turn in the same ambiguity cycle.
            mnemonic::set_window_actions(&ctx, self.keyboard.alt_letters());
        }
        // A dialog with the keyboard (or an open menu) puts the main
        // window's mnemonics (the rundown tabs) out of context, even when it
        // has none of its own (Settings capturing a hotkey).
        let main_keys = !self.modal_open(&ctx)
            && !caspar_common::dialog::modeless_active(&ctx)
            && !egui::Popup::is_any_open(&ctx)
            && !caspar_widgets::combo_list_open(&ctx)
            && !self.menu_keys.active();
        mnemonic::set_main_window_keys(&ctx, main_keys);
        mnemonic::begin_pass(&ctx);
        self.handle_keys(&ctx);
        self.panel_keys(&ctx);
        self.startup_timers(&ctx);
        crate::frame_stats::section("keys");
        self.rundown_files(&ctx);
        crate::frame_stats::section("rundown-files");
        self.waiting_dialogs(&ctx);
        self.window_events(&ctx, true);
        self.smoke_test(&ctx);
        self.repository_host();
        crate::frame_stats::section("repository");
        self.follow_menus();
        crate::frame_stats::mark("pre");

        let chrome = MenuChrome::of(self.shell.theme, &self.shell.theme.effective_palette());
        // Every menu of the window (bar, ≡, right-click) in the theme's QMenu
        // look; on macOS the bar is the system's but the panels' menus are ours.
        caspar_common::menu::provide(&ctx, chrome.look());
        let fired = if self.has_native_menu() {
            self.native_menu_frame(&ctx)
        } else {
            egui::Panel::top("menu-bar")
                .frame(chrome.bar_frame())
                .exact_size(chrome.bar_height)
                .show_separator_line(false)
                .show(ui, |ui| self.menu_bar(ui))
                .inner
        };
        for command in fired {
            self.execute(&ctx, command);
        }
        crate::frame_stats::mark("menu");
        if !self.start_commands.is_empty() && self.started.elapsed().as_millis() > 500 {
            for command in std::mem::take(&mut self.start_commands) {
                self.execute(&ctx, command);
            }
        }

        self.database_failures();
        let local_now = chrono::Local::now();
        let messages = std::mem::take(&mut self.shell.status);
        self.hosted.post_status(messages, local_now);
        let palette = self.shell.theme.effective_palette();
        // Curve and Light box each panel (`QTabWidget::pane`).
        let frame_style = palette
            .frame_style(&ctx.global_style())
            .with_pane(self.shell.theme.pane_frame());
        let chrome = frame_style.chrome();
        self.chrome = chrome;
        let compact = self.shell.is_checked(Command::CompactView);
        let time = self.started.elapsed().as_secs_f64();
        let servers = self.server_infos();

        let release_outline = self.release_hint(&ctx).map(|h| h.outline());
        let sheet_status = self.hosted.sheets.status();
        self.layout_menu_rows.provide(&ctx, &self.shell.config);
        let central = egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(palette.window.to_color32())
                    .inner_margin(4.0),
            )
            .show(ui, |ui| {
                let mut host = ShellHost {
                    shell: &mut self.shell,
                    services: self.services.as_ref(),
                    writes: Vec::new(),
                    servers,
                    timed_locks: &mut self.timed_locks,
                    now: local_now.with_timezone(&chrono::Utc),
                    help: Some(&self.help),
                    server_downloads: Vec::new(),
                    server_configs: Vec::new(),
                    sheets: Some(sheet_status),
                };
                host.expire_timed_locks();
                let mut viewer = Viewer {
                    cx: PanelContext {
                        palette: &palette,
                        time,
                        hosted: &mut self.hosted,
                        host,
                        rebuild_layout: false,
                        release_outline: release_outline
                            .map(|[r, g, b]| Color32::from_rgb(r, g, b)),
                    },
                    style: &frame_style,
                    compact,
                    guard: &mut self.guard,
                    focus: &mut self.panel_focus,
                    content_heights: Vec::new(),
                };
                // A QSplitter column is never narrower than its panels (#52).
                let clock = &viewer.cx.hosted.clock.settings;
                self.dock.clock_side_by_side = clock.dual && !clock.stacked;
                // Flat's 77 px lock buttons make the lock grid wider than the
                // panel's usual minimum.
                self.dock.server_status_min_width = viewer.cx.hosted.server_status.min_width();
                // The Status Bar is as tall as its row (collapsed) or its
                // history (open), as its fixed size policy makes it in Qt.
                let wanted = viewer.cx.hosted.status_bar.wanted_height();
                self.dock.set_fixed_height("StatusBar", Some(wanted));
                let shown = self.dock.show(ui, &frame_style, &mut |ui, tab, frame| {
                    viewer.panel(ui, tab, frame)
                });
                // The dock's separators show the QSplitter cursors.
                crate::window_chrome::fix_dock_cursor(ui.ctx());
                // `PanelResizeHandle::mouseReleaseEvent` stores the height.
                for (name, value) in &shown.writes {
                    viewer.cx.host.shell.config.set(name, value);
                    viewer.cx.host.writes.push((name.clone(), value.clone()));
                }
                if shown.moved {
                    ui.ctx().request_repaint();
                }
                self.places = shown
                    .geometry
                    .tabs()
                    .into_iter()
                    .filter_map(|tab| Some((tab.clone(), shown.geometry.rect(&tab)?)))
                    .collect();
                // The lock grid's width as just drawn: a change (channels
                // arriving, Show Channel Locks, Expand/Collapse) lays the
                // columns out again at once, not at the next repaint.
                let grid_min = viewer.cx.hosted.server_status.min_width();
                if grid_min != self.dock.server_status_min_width {
                    self.dock.server_status_min_width = grid_min;
                    ui.ctx().request_repaint();
                }
                // A panel that grows with its rows lays its column out again
                // (`updateGeometry`).
                for (id, height) in std::mem::take(&mut viewer.content_heights) {
                    let cpp = height + frame_style.around(&id) - chrome.over(&id);
                    if self
                        .dock
                        .overrides
                        .content
                        .get(&id)
                        .is_none_or(|h| (h - cpp.round()).abs() >= 1.0)
                    {
                        self.dock.set_content_height(&id, cpp.round());
                        ui.ctx().request_repaint();
                    }
                }
                // CASPAR_LAYOUT_PROBE=<file>: every panel's box, for the
                // C++ comparison in tests/visual/layouts.
                static PROBE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
                if let Some(path) = PROBE.get_or_init(|| std::env::var("CASPAR_LAYOUT_PROBE").ok())
                {
                    let window = ui.ctx().content_rect();
                    let _ = std::fs::write(
                        path,
                        format!(
                            "PROBE window {}x{}\n{}",
                            window.width().round(),
                            window.height().round(),
                            shown.geometry.probe_lines(window.min)
                        ),
                    );
                }
                (
                    std::mem::take(&mut viewer.cx.host.writes),
                    viewer.cx.rebuild_layout,
                    std::mem::take(&mut viewer.cx.host.server_downloads),
                    std::mem::take(&mut viewer.cx.host.server_configs),
                )
            });
        let (mut writes, mut rebuild_layout, server_downloads, server_configs) = central.inner;
        // The panels' Size Mode / Anchor / Move / Span entries.
        rebuild_layout |=
            crate::panel_menu::apply_requests(&ctx, &mut self.shell.config, &mut writes);
        crate::frame_stats::mark("dock");
        for server in server_downloads {
            self.help.open_server_download(&server);
        }
        for server in server_configs {
            self.help.open_server_config(&server);
        }
        self.hosted.ops.windows(
            &ctx,
            &mut self.hosted.rundown.model,
            crate::host::ops::OpsConfig {
                config: &mut self.shell.config,
                writes: &mut writes,
            },
            self.services.as_ref(),
            local_now,
        );
        crate::frame_stats::mark("ops-windows");
        // Rundown Versions: Put Back reloads the rundown and Open in a New Tab
        // opens the version, both before the window's own status message
        // ("Version put back") goes up in the pump below.
        for command in self.hosted.rundown_vm_mut().take_shell_commands() {
            self.execute(&ctx, command);
        }
        self.reload_requested_tabs();
        self.open_recent_from_rundown();
        for path in self.hosted.ops.take_open_requests() {
            self.with_files(|files, tabs, store, dialogs| files.open(tabs, store, dialogs, &path));
        }
        if let Some(services) = &self.services {
            // Panel settings go to the database as the C++ panels write them.
            for (name, value) in &writes {
                services
                    .core
                    .database
                    .update_configuration(&caspar_db::ConfigurationModel::new(0, name, value));
            }
        }
        // A panel collapsed or expanded from its own menu: its cell follows
        // now (the C++ panel sets its own fixed height), from the settings
        // as stored, so the next start shows the same. Only the panels that
        // changed are written: the others' flags are read once at start, as
        // the C++ widgets read theirs, and a layout applied in Settings since
        // then keeps its own.
        let collapsed = self.hosted.collapsed_panels();
        let changed: Vec<&'static str> = if self.dock_collapsed.is_empty() {
            Vec::new()
        } else {
            collapsed
                .iter()
                .filter(|c| !self.dock_collapsed.contains(c))
                .map(|(id, _)| *id)
                .collect()
        };
        for (id, on) in collapsed.iter().filter(|(id, _)| changed.contains(id)) {
            self.shell.config.set(
                format!("PanelCollapsed_{id}"),
                if *on { "true" } else { "" },
            );
        }
        self.dock_collapsed = collapsed;
        // Only that panel's column is laid out again, as the C++ panel's own
        // setFixedHeight does: column widths and separators moved in this
        // session stay. A layout made up differently (a panel moved by it)
        // needs the whole dock built again.
        let mut rebuild = rebuild_layout;
        if !changed.is_empty() && !rebuild {
            let layout = layout::build(
                &self.shell.config,
                &Panels::new(&self.shell.config),
                self.fitted_to,
            );
            rebuild = !self.dock.refresh(layout, &changed);
        }
        if rebuild {
            let height = ctx.content_rect().height();
            self.rebuild_dock(height);
        }
        self.rundown_tabs();
        crate::frame_stats::mark("rundown-tabs");
        let produced = self.hosted.pump(local_now, self.services.as_ref());
        // The dock was drawn before the pump: a Library refresh that just
        // arrived is shown in the next frame, now rather than at the idle
        // poll (item 427). The C++ list repaints as soon as it is refilled.
        if self.hosted.library_changed {
            ctx.request_repaint();
        }
        crate::frame_stats::mark("hosted-pump");
        self.shell.status.extend(produced);
        crate::host::ops::OpsHost::pump(
            &mut self.hosted,
            &mut self.shell,
            self.services.as_ref(),
            local_now,
        );
        // Simple Mode, time triggers and the Shotbox play now.
        self.hosted.ops_playout(self.services.as_ref());
        crate::host::commands::sync_checks(&mut self.shell, &mut self.hosted);
        crate::host::sheets::sync_checks(&mut self.shell, &self.hosted);
        crate::frame_stats::mark("ops-pump");
        self.overlays(&ctx, central.response.rect);
        crate::frame_stats::mark("overlays");
        self.dialogs(&ctx);
        crate::frame_stats::mark("overlays-dialogs");
        self.hosted.media.windows(&ctx);
        self.repository
            .ui(&ctx, self.hosted.rundown_vm_mut(), &self.shell.config);
        self.preset_dialog(&ctx);
        crate::frame_stats::mark("media-repository");
        // The rundown's own menu and keys (Open Rundown from repository...,
        // Insert Repository Changes) run as the window's menu entries.
        for command in self.hosted.rundown_vm_mut().take_shell_commands() {
            self.execute(&ctx, command);
        }
        self.reload_requested_tabs();
        self.open_recent_from_rundown();
        // A field with a label just left of it is read out by that label's
        // text, as Qt's form layouts name their fields.
        caspar_common::accessible::name_from_neighbours(&ctx);
        // The dock splitters are read out by the panels either side.
        crate::a11y::name_splitters(&ctx);
        // A file dialog is up: the window is modal behind it, as behind a
        // `QFileDialog`, but keeps playing (crate::picker).
        if crate::picker::busy() {
            block_input(&ctx);
        }
        // A modal box shown from a dialog (Put Back's question over Rundown
        // Versions) blocks this window too, as Qt's exec() does.
        caspar_common::os_window::block_behind_nested_modal(&ctx);
        crate::picker::end_pass();
        // A screen reader names the window by its title, as Qt's
        // QAccessibleWidget for a top-level window does (item 357).
        if let Some(title) = &self.window_title {
            crate::a11y::name_window(&ctx, title);
        }
        // Item 283: after a dialog or a menu the main window's focus widget
        // has the keys again, as in Qt.
        let dialog = self.dialog_covers(&ctx);
        self.focus_return
            .frame(&ctx, dialog, egui::Popup::is_any_open(&ctx));
        // A drag in flight shows the drop action's cursor where it is taken
        // and Qt's forbidden cursor elsewhere.
        caspar_common::cursor::drag_feedback(&ctx);
        // Qt's cursor pictures where winit has only system ones.
        self.native_cursors.frame(ctx.output(|o| o.cursor_icon));
        // CASPAR_GEOMETRY_DUMP: every widget's box for tools/visual/geometry.
        crate::geometry_dump::write_if_asked(&ctx);
        // Panels ask for their own frames and the core wakes the window when
        // something arrives (crate::repaint); this only catches the rest.
        ctx.request_repaint_after(crate::repaint::IDLE_POLL);
        // An item timer due sooner (a Delay, a Duration, an auto-loop).
        if let Some(due) = self.hosted.next_due() {
            ctx.request_repaint_after(due);
        }
        self.last_focus = ctx.memory(|m| m.focused());
    }
}

/// Takes the pointer from everything in the window while a file dialog is
/// up: an invisible layer over the window on top of every other.
fn block_input(ctx: &egui::Context) {
    let screen = ctx.content_rect();
    let id = egui::Id::unique("caspar-file-dialog-up");
    crate::qt_timing::not_a_tooltip(ctx, id);
    egui::Area::new(id)
        .order(egui::Order::Tooltip)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            ui.allocate_rect(screen, egui::Sense::click_and_drag());
        });
}

/// Every setting in the database, as the window reads them.
pub(crate) fn settings_from(services: &Services) -> Config {
    services
        .core
        .database
        .get_all_configurations()
        .into_iter()
        .collect()
}

/// Opens the window and runs until it closes (`main` after the splash).
///
/// The window draws with OpenGL where it can and falls back to wgpu, down
/// to a software adapter, where it cannot (Remote Desktop, VMs, basic
/// display drivers): see `caspar-renderer`.
pub fn run(options: Options) -> Result<(), caspar_renderer::Error> {
    let zoom = qt_scale_factor(std::env::var_os("QT_SCALE_FACTOR").as_deref());
    let ask = options.ask_safe_start;
    // On a Wayland desktop without server-side frames (GNOME) the window
    // draws Qt's own frame around the contents (caspar_common::wayland_frame).
    let own_frame = caspar_common::wayland_frame::decide();
    let inner = if own_frame {
        // The frame is drawn in egui points, which QT_SCALE_FACTOR zooms too.
        caspar_common::wayland_frame::outer_size(crate::window::DEFAULT_SIZE) * zoom
    } else {
        crate::window::DEFAULT_SIZE * zoom
    };
    let viewport = if ask {
        // `QMessageBox box; box.exec()` before the splash and the window: the
        // window opens as the box, titled as it is, and grows into the main
        // window once it is answered (`Starting`).
        egui::ViewportBuilder::default()
            .with_title(crate::shell::APPLICATION_NAME)
            // Qt gives the box the same decoration as the main window (the
            // drawn bradient frame on GNOME, none with
            // QT_WAYLAND_DISABLE_WINDOWDECORATION).
            .with_decorations(!own_frame && !caspar_common::wayland_frame::frameless())
            .with_transparent(own_frame)
            .with_inner_size(question_size(own_frame) * zoom)
            .with_resizable(false)
            .with_icon(crate::window_chrome::window_icon())
    } else {
        egui::ViewportBuilder::default()
            .with_title(crate::shell::window_title(options.safe_start))
            .with_decorations(!own_frame && !caspar_common::wayland_frame::frameless())
            .with_transparent(own_frame)
            // MainWindow.ui's size; the minimum comes from the layout once it
            // is built (window_chrome::min_window_size, #50).
            .with_inner_size(inner)
            // MainWindow::setWindowIcon: Widgets/Images/CasparCG.png.
            .with_icon(crate::window_chrome::window_icon())
    };
    // The app id Qt gives the window (the executable's base name).
    let viewport = match std::env::current_exe()
        .ok()
        .and_then(|exe| crate::window_chrome::app_id(&exe))
    {
        Some(app_id) => viewport.with_app_id(app_id),
        None => viewport,
    };
    let native = eframe::NativeOptions {
        viewport,
        // The question sits in the middle of the screen, as a parentless
        // QMessageBox does.
        centered: ask,
        ..Default::default()
    };
    caspar_renderer::run(
        crate::shell::APPLICATION_NAME,
        native,
        options,
        move |cc, options| {
            if zoom != 1.0 {
                cc.egui_ctx.set_zoom_factor(zoom);
            }
            if ask {
                Box::new(Starting::asking(options)) as Box<dyn eframe::App>
            } else {
                Box::new(Boot::new(options))
            }
        },
    )
}

/// The window behind the splash screen (`main`'s `QSplashScreen` ...
/// `MainWindow window;` ... `splashScreen.finish(&window); window.show();`).
///
/// eframe keeps the main window hidden until its first pass has painted.
/// That first pass shows the splash (an immediate viewport, painted before
/// [`crate::splash::Splash::show`] returns), then builds [`CasparApp`] - the
/// database, the services and every panel, the work the original does under
/// its splash - and draws it, so the window appears already built. The
/// splash is not asked for again, so eframe closes it in the next pass.
struct Boot {
    options: Option<Options>,
    splash: crate::splash::Splash,
    app: Option<CasparApp>,
    /// The pass the splash was shown in, for its see-through clear colour.
    splash_up: bool,
}

impl Boot {
    fn new(options: Options) -> Self {
        Boot {
            options: Some(options),
            splash: crate::splash::Splash::default(),
            app: None,
            splash_up: false,
        }
    }
}

impl eframe::App for Boot {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // The window's menu keys, wheel habits and OS drags see every
        // event from its first pass on.
        if let Some(app) = self.app.as_mut() {
            eframe::App::raw_input_hook(app, ctx, raw_input);
        }
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Some(app) = self.app.as_mut() {
            eframe::App::logic(app, ctx, frame);
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        if self.app.is_none() {
            let ctx = ui.ctx().clone();
            self.splash_up = true;
            self.splash.show(&ctx);
            if let Some(options) = self.options.take() {
                let gl = frame.gl().cloned();
                self.app = Some(CasparApp::build(&ctx, gl.as_deref(), &*frame, options));
            }
            // The window's own first frame, as if it had been built before
            // the pass began.
            if let Some(app) = self.app.as_mut() {
                eframe::App::logic(app, &ctx, frame);
            }
        } else {
            self.splash_up = false;
        }
        if let Some(app) = self.app.as_mut() {
            eframe::App::ui(app, ui, frame);
        }
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        match self.app.as_ref() {
            // The window's own (see-through round Qt's drawn Wayland frame).
            Some(app) if !self.splash_up => eframe::App::clear_color(app, visuals),
            // The splash is see-through around its picture.
            _ => [0.0; 4],
        }
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        if let Some(app) = self.app.as_mut() {
            eframe::App::on_exit(app, gl);
        }
    }
}

/// The window's size for the safe start box, with Qt's drawn frame round
/// it when the window draws one.
fn question_size(own_frame: bool) -> egui::Vec2 {
    if own_frame {
        caspar_common::wayland_frame::outer_size(crate::startup::QUESTION_SIZE)
    } else {
        crate::startup::QUESTION_SIZE
    }
}

/// The window while `main`'s safe start question is up, then `Boot`.
/// winit opens one event loop per process, so the question cannot be a
/// window of its own before the client's: it is the same window, the size
/// of the C++ box until it is answered. As in `Main.cpp` (`box.exec()`,
/// then the markers and `startClock`, then the splash, then the window),
/// the box goes away on the answer: the window is hidden, `Boot` shows
/// the splash and builds the client in the hidden window's next pass, and
/// the window comes back as the client, already built.
pub struct Starting {
    asking: Option<(caspar_common::dialog::MessageBox, Options)>,
    frame: caspar_common::wayland_frame::Frame,
    sized: u8,
    boot: Option<Boot>,
    /// The window was hidden on the answer and is not shown again yet.
    hidden: bool,
}

impl Starting {
    /// The question, waiting to build the client from `options`.
    /// `QT_SCALE_FACTOR` is already the context's zoom factor, so viewport
    /// sizes sent from here are plain points.
    pub fn asking(options: Options) -> Self {
        Self {
            asking: Some((crate::startup::safe_start_box(), options)),
            frame: caspar_common::wayland_frame::Frame::new(crate::window_chrome::WINDOW_ICON_PNG),
            sized: 0,
            boot: None,
            hidden: false,
        }
    }

    /// The client, once the question is answered and the client built.
    pub fn app(&self) -> Option<&CasparApp> {
        self.boot.as_ref().and_then(|b| b.app.as_ref())
    }

    /// The question: `Some(safe)` once it is answered.
    fn question(&mut self, ui: &mut Ui) -> Option<bool> {
        let (question, _) = self.asking.as_mut()?;
        let ctx = ui.ctx().clone();
        crate::startup::style_question(&ctx);
        let drawn = caspar_common::wayland_frame::drawn();
        if drawn {
            self.frame.show(ui, crate::shell::APPLICATION_NAME);
        }
        // Closing the box is its escape button, Start Normally.
        let mut answer = None;
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            answer = question.escape_answer();
        }
        ui.painter()
            .rect_filled(ui.max_rect(), 0.0, crate::startup::QUESTION_FILL);
        // The box's warning sound (`QMessageBox::showEvent`): nothing else
        // plays the queue before the client exists.
        crate::attention::pump(&ctx);
        let used = egui::Frame::new()
            .fill(crate::startup::QUESTION_FILL)
            .inner_margin(egui::Margin::same(11))
            .show(ui, |ui| {
                if let Some(given) = question.show_in(ui) {
                    answer = Some(given);
                }
            })
            .response
            .rect;
        // The box takes the size its texts need, as Qt's layout does: once
        // the first frames have laid them out at the box's width.
        let want = egui::vec2(crate::startup::QUESTION_SIZE.x, used.height());
        let want = if drawn {
            caspar_common::wayland_frame::outer_size(want)
        } else {
            want
        };
        let inner = ctx.input(|i| i.viewport().inner_rect.map(|r| r.size()));
        if self.sized < 3 && inner.is_some_and(|inner| (inner.y - want.y).abs() > 1.0) {
            self.sized += 1;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(want));
        }
        answer.map(|a| a.index == crate::startup::SAFE_START_BUTTON)
    }

    /// The answer: the box goes, the window turns into the main window's
    /// (hidden), and [`Boot`] takes over.
    fn answered(&mut self, ctx: &egui::Context, safe: bool) {
        let Some((_, mut options)) = self.asking.take() else {
            return;
        };
        options.safe_start = safe;
        if safe {
            log::warn!("{}", crate::startup::safe_start_log_line());
        }
        // Main.cpp after the box: the markers, then `startClock`.
        if let Some(guard) = &options.startup {
            guard.begin();
        }
        options.started_at = Some(Instant::now());
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(crate::shell::window_title(
            safe,
        )));
        ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(true));
        let size = if caspar_common::wayland_frame::drawn() {
            caspar_common::wayland_frame::outer_size(crate::window::DEFAULT_SIZE)
        } else {
            crate::window::DEFAULT_SIZE
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        // `-f` and Start in fullscreen: the screen clamp makes the window
        // fullscreen once it is built (ScreenClamp::start_fullscreen).
        self.boot = Some(Boot::new(options));
        self.hidden = true;
        // eframe runs no ui pass for a hidden window unless asked to.
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        ctx.request_repaint();
    }
}

impl eframe::App for Starting {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        match self.boot.as_ref() {
            Some(boot) => eframe::App::clear_color(boot, visuals),
            // See-through round the drawn frame's corners.
            None if caspar_common::wayland_frame::drawn() => [0.0; 4],
            // The question paints its whole window.
            None => crate::startup::QUESTION_FILL.to_normalized_gamma_f32(),
        }
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if let Some(boot) = self.boot.as_mut() {
            eframe::App::raw_input_hook(boot, ctx, raw_input);
        }
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Some(boot) = self.boot.as_mut() {
            if boot.app.is_none() {
                // Hidden until it is built: ask again for the pass that
                // builds it.
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
                ctx.request_repaint();
            }
            eframe::App::logic(boot, ctx, frame);
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        if let Some(boot) = self.boot.as_mut() {
            eframe::App::ui(boot, ui, frame);
            if self.hidden && boot.app.is_some() {
                // `window.show()` once it is built.
                self.hidden = false;
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Visible(true));
            }
            return;
        }
        if let Some(safe) = self.question(ui) {
            let ctx = ui.ctx().clone();
            self.answered(&ctx, safe);
        }
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        if let Some(boot) = self.boot.as_mut() {
            eframe::App::on_exit(boot, gl);
        }
    }
}

/// The `QT_SCALE_FACTOR` environment variable, which the C++ client (Qt)
/// multiplies into the screen's own scale: the whole window, its size
/// included, drawn that much bigger. As Qt reads it
/// (`QHighDpiScaling::initHighDpiScaling`), a value that is not a number
/// above zero is ignored (1). The Windows side-by-side pictures use it at
/// 250 % where the runner's display cannot be scaled (item 373).
pub(crate) fn qt_scale_factor(value: Option<&std::ffi::OsStr>) -> f32 {
    value
        .and_then(|v| v.to_str())
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|f| f.is_finite() && *f > 0.0)
        .map_or(1.0, |f| f as f32)
}

#[cfg(test)]
mod boot_tests {
    use super::*;
    use crate::config::Config;

    fn wheel() -> egui::RawInput {
        egui::RawInput {
            events: vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, 1.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
                source: egui::MouseWheelSource::Wheel,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn the_window_built_behind_the_splash_keeps_its_wheel_and_alt_keys() {
        let ctx = egui::Context::default();
        let mut boot = Boot::new(Options {
            config: Some(Config::schema_defaults()),
            ..Default::default()
        });
        // Before the window is built, input passes as it is.
        let mut raw = wheel();
        eframe::App::raw_input_hook(&mut boot, &ctx, &mut raw);
        assert_eq!(raw.events, wheel().events);
        // The first pass shows the splash and builds the window behind it.
        let mut frame = eframe::Frame::_new_kittest();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            eframe::App::logic(&mut boot, ui.ctx(), &mut frame);
            eframe::App::ui(&mut boot, ui, &mut frame);
        });
        out.textures_delta.clear();
        assert!(boot.app.is_some() && boot.options.is_none());
        // From then on the window's own hook sees every event: a wheel
        // notch becomes Qt's scroll (item 282), as without the splash.
        let mut raw = wheel();
        eframe::App::raw_input_hook(&mut boot, &ctx, &mut raw);
        assert_ne!(raw.events, wheel().events);
        // And a tap of Alt alone gives the menu bar the keyboard, as
        // QMenuBar does (not on macOS, whose bar is the system's).
        if !cfg!(target_os = "macos") {
            let mut raw = egui::RawInput {
                focused: true,
                events: vec![
                    egui::Event::ModifiersChanged(egui::Modifiers::ALT),
                    egui::Event::ModifiersChanged(egui::Modifiers::NONE),
                ],
                ..Default::default()
            };
            eframe::App::raw_input_hook(&mut boot, &ctx, &mut raw);
            assert!(boot.app.as_ref().is_some_and(|app| app.menu_keys.active()));
        }
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            eframe::App::logic(&mut boot, ui.ctx(), &mut frame);
            eframe::App::ui(&mut boot, ui, &mut frame);
        });
        out.textures_delta.clear();
        assert!(!boot.splash_up);
        // Once the splash is gone the window clears as it would on its own.
        let visuals = egui::Visuals::dark();
        let window = boot.app.as_ref().expect("built");
        assert_eq!(
            eframe::App::clear_color(&boot, &visuals),
            eframe::App::clear_color(window, &visuals)
        );
    }
}

#[cfg(test)]
mod qt_scale_factor_tests {
    use super::qt_scale_factor;
    use std::ffi::OsStr;

    #[test]
    fn reads_qt_scale_factor_like_qt() {
        assert_eq!(qt_scale_factor(None), 1.0);
        assert_eq!(qt_scale_factor(Some(OsStr::new("2.5"))), 2.5);
        assert_eq!(qt_scale_factor(Some(OsStr::new(" 2 "))), 2.0);
        for ignored in ["", "0", "-1", "x", "nan", "inf"] {
            assert_eq!(
                qt_scale_factor(Some(OsStr::new(ignored))),
                1.0,
                "{ignored:?}"
            );
        }
    }
}

#[cfg(test)]
mod window_prompt_tests {
    use super::*;
    use crate::config::Config;

    fn app() -> (egui::Context, CasparApp) {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let app = CasparApp::new(
            &cc,
            Options {
                config: Some(Config::schema_defaults()),
                ..Default::default()
            },
        );
        (ctx, app)
    }

    fn frame(ctx: &egui::Context, app: &mut CasparApp) {
        let mut frame = eframe::Frame::_new_kittest();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            eframe::App::logic(app, ui.ctx(), &mut frame);
            eframe::App::ui(app, ui, &mut frame)
        });
        out.textures_delta.clear();
    }

    // difference: ui/sheet-cache-bypass-greyed-from-setting
    #[test]
    fn sheet_cache_bypass_is_greyed_from_the_setting_every_frame() {
        let (ctx, mut app) = app();
        frame(&ctx, &mut app);
        assert_eq!(
            app.menu_enabled.get(&Command::SheetCacheBypass),
            Some(&false)
        );
        // Turned on behind the menu's back: the next frame follows, with no
        // menu opened.
        app.hosted.sheets.settings.set("SheetsHostCache", "true");
        frame(&ctx, &mut app);
        assert_eq!(
            app.menu_enabled.get(&Command::SheetCacheBypass),
            Some(&true)
        );
        app.hosted.sheets.settings.set("SheetsHostCache", "false");
        frame(&ctx, &mut app);
        assert_eq!(
            app.menu_enabled.get(&Command::SheetCacheBypass),
            Some(&false)
        );
    }

    // difference: ui/settings-start-fullscreen
    #[test]
    fn settings_start_in_fullscreen_is_honoured_besides_dash_f() {
        let (_, app) = app();
        assert!(!app.fullscreen);
        let mut config = Config::schema_defaults();
        config.set("StartFullscreen", "true");
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let app = CasparApp::new(
            &cc,
            Options {
                config: Some(config),
                ..Default::default()
            },
        );
        assert!(app.fullscreen);
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let app = CasparApp::new(
            &cc,
            Options {
                config: Some(Config::schema_defaults()),
                fullscreen: true,
                ..Default::default()
            },
        );
        assert!(app.fullscreen);
    }

    fn frame_with(ctx: &egui::Context, app: &mut CasparApp, events: Vec<egui::Event>) {
        let mut frame = eframe::Frame::_new_kittest();
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1460.0, 900.0),
            )),
            events,
            ..Default::default()
        };
        // As eframe does: the window sees the input first (the menu bar's
        // keys).
        eframe::App::raw_input_hook(app, ctx, &mut raw);
        let mut out = ctx.run_ui(raw, |ui| {
            eframe::App::logic(app, ui.ctx(), &mut frame);
            eframe::App::ui(app, ui, &mut frame)
        });
        out.textures_delta.clear();
    }

    fn key(key: egui::Key) -> Vec<egui::Event> {
        [true, false]
            .into_iter()
            .map(|pressed| egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            })
            .collect()
    }

    fn click(at: egui::Pos2) -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(at),
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    }

    /// Item 283: where the keys are after each step of
    /// `tests/golden/focus.golden`, which Qt recorded (`oracle/focus`), in
    /// the real window. The Inspector steps are the same rule for another
    /// main-window widget (`focus_return` unit test).
    #[test]
    fn focus_returns_where_qt_puts_it() {
        let golden = include_str!("../tests/golden/focus.golden");
        let expected: std::collections::BTreeMap<&str, &str> =
            golden.lines().filter_map(|l| l.split_once('\t')).collect();
        let (ctx, mut app) = app();
        frame_with(&ctx, &mut app, Vec::new());
        app.hosted.rundown_vm_mut().focus_active_tree();
        frame_with(&ctx, &mut app, Vec::new());
        frame_with(&ctx, &mut app, Vec::new());
        let rundown = ctx
            .memory(|m| m.focused())
            .expect("the tree takes the focus");
        let name = |ctx: &egui::Context| match ctx.memory(|m| m.focused()) {
            Some(id) if id == rundown => "rundown",
            Some(_) => "other",
            None => "none",
        };
        let mut seen = Vec::new();
        let mut check = |step: &'static str, got: &'static str| {
            assert_eq!(Some(&got), expected.get(step), "after {step}");
            seen.push(step);
        };
        check("start", name(&ctx));

        app.show_settings = true;
        frame_with(&ctx, &mut app, Vec::new());
        assert_ne!(name(&ctx), "rundown", "the dialog has the keys");
        app.show_settings = false;
        frame_with(&ctx, &mut app, Vec::new());
        frame_with(&ctx, &mut app, Vec::new());
        check("settings-dialog-esc", name(&ctx));

        app.shell
            .notices
            .push(("Remove".into(), "Remove the rundown?".into()));
        frame_with(&ctx, &mut app, Vec::new());
        assert!(app.window_prompt.is_some());
        app.window_prompt = None;
        frame_with(&ctx, &mut app, Vec::new());
        frame_with(&ctx, &mut app, Vec::new());
        check("message-box-esc", name(&ctx));

        // The File menu, opened with a click on its title and closed with Esc.
        frame_with(&ctx, &mut app, click(egui::pos2(14.0, 10.0)));
        frame_with(&ctx, &mut app, Vec::new());
        assert!(egui::Popup::is_any_open(&ctx), "the File menu opened");
        frame_with(&ctx, &mut app, key(egui::Key::Escape));
        frame_with(&ctx, &mut app, Vec::new());
        frame_with(&ctx, &mut app, Vec::new());
        // Esc put the bar into keyboard mode with File lit (QMenu: a menu
        // of a QMenuBar). Qt's focus widget stays the rundown meanwhile (the
        // bar grabs the keys, not the focus); egui keeps that grab as the
        // title's focus, and the bar gives the keys back to the rundown.
        // macOS has no such mode: the rundown has the keys at once.
        if cfg!(target_os = "macos") {
            assert_eq!(app.menu_keys.mode(), crate::menu_keys::Mode::Off);
            check("menu-esc", name(&ctx));
        } else {
            assert!(
                matches!(app.menu_keys.mode(), crate::menu_keys::Mode::Bar(_)),
                "the bar has the keys"
            );
            let qt_focus = match app.menu_keys.return_focus() {
                Some(id) if id == rundown => "rundown",
                Some(_) => "other",
                None => "none",
            };
            check("menu-esc", qt_focus);
        }

        frame_with(&ctx, &mut app, key(egui::Key::F2));
        frame_with(&ctx, &mut app, Vec::new());
        check("f2-play", name(&ctx));
        frame_with(&ctx, &mut app, key(egui::Key::F3));
        frame_with(&ctx, &mut app, Vec::new());
        check("f3-stop", name(&ctx));

        // Find and Replace (`show()`n, modeless): its Find field takes the
        // keys; when it closes the rundown has them again.
        let layers = |ctx: &egui::Context| -> Vec<egui::LayerId> {
            ctx.viewport(|v| v.prev_pass.widgets.layer_ids().collect())
        };
        let before = layers(&ctx);
        app.hosted.ops.find = Some(caspar_ops::ui::dialogs::FindReplaceWindow::default());
        frame_with(&ctx, &mut app, Vec::new());
        let field = ctx
            .viewport(|v| {
                let pass = &v.prev_pass.widgets;
                pass.layer_ids()
                    .filter(|l| !before.contains(l))
                    .flat_map(|l| pass.get_layer(l).cloned().collect::<Vec<_>>())
                    .find(|w| w.sense.is_focusable() && w.sense.senses_drag())
                    .map(|w| w.id)
            })
            .expect("Find and Replace has a field");
        ctx.memory_mut(|m| m.request_focus(field));
        frame_with(&ctx, &mut app, Vec::new());
        assert_eq!(expected.get("find-replace-open"), Some(&"findField"));
        assert_eq!(
            ctx.memory(|m| m.focused()),
            Some(field),
            "its field has the keys"
        );
        app.hosted.ops.find = None;
        frame_with(&ctx, &mut app, Vec::new());
        frame_with(&ctx, &mut app, Vec::new());
        check("find-replace-closed", name(&ctx));

        // Steps driven elsewhere: find-replace-open is checked above (a field
        // of its own, not "other"); a menu command closes the menu like Esc;
        // the Inspector steps are the focus_return unit test's.
        let elsewhere = [
            "find-replace-open",
            "menu-command",
            "inspector-start",
            "inspector-settings-dialog-esc",
            "inspector-f2-play",
        ];
        for step in expected.keys() {
            assert!(
                seen.contains(step) || elsewhere.contains(step),
                "golden step {step} is not checked"
            );
        }
    }

    #[test]
    fn a_notice_is_shown_as_an_information_box() {
        let (ctx, mut app) = app();
        app.shell
            .notices
            .push(("Rundown Versions".into(), "Not saved.".into()));
        frame(&ctx, &mut app);
        let (prompt, kind) = app.window_prompt.clone().unwrap();
        assert_eq!(kind, WindowPrompt::Notice);
        assert_eq!(prompt.title, "Rundown Versions");
        assert_eq!(prompt.text, "Not saved.");
        assert!(app.shell.notices.is_empty());
    }

    #[test]
    fn a_restart_where_the_client_cannot_restart_says_so() {
        if cfg!(windows) {
            return;
        }
        let (ctx, mut app) = app();
        app.shell.status.clear();
        app.begin_restart(&ctx);
        assert!(!app.restarting);
        assert!(app
            .shell
            .status
            .iter()
            .any(|m| m.text == NOT_RESTARTED && m.timeout == Some(Duration::from_secs(4))));
    }

    /// Deep review of #148, finding 5: Open Recent in the rundown panel's
    /// menu opens the path the operator clicked, in the window, not what
    /// the File menu's (possibly stale) list holds at that index.
    #[test]
    fn open_recent_in_the_rundown_menu_opens_that_file() {
        use caspar_panel_rundown::menus::RundownCommand as MenuCommand;
        use caspar_panel_rundown::model::RundownAction;
        use caspar_panel_rundown::RundownViewModel;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Late show.xml");
        std::fs::write(&path, "<items></items>").unwrap();
        let path = path.to_string_lossy().to_string();
        let (ctx, mut app) = app();
        // The File menu's list was last read before this file was in it.
        app.files.refresh_recent(
            &mut WorkspaceTabs::new(&mut app.tab_files, &mut app.hosted.rundown.model),
            &NoStore,
        );
        let vm = app.hosted.rundown_vm_mut();
        vm.set_recent(vec!["/nowhere/Other.xml".into(), path.clone()]);
        let before = vm.tab_ids().len();
        vm.apply(RundownAction::Rundown(MenuCommand::OpenRecent(
            path.clone(),
        )));
        frame(&ctx, &mut app);
        let vm = app.hosted.rundown_vm_mut();
        assert_eq!(vm.tab_ids().len(), before + 1);
        assert_eq!(vm.path(), path);
    }

    fn panic_app() -> (egui::Context, CasparApp) {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut config = Config::schema_defaults();
        config.set("PanicDoubleEsc", "true");
        let app = CasparApp::new(
            &cc,
            Options {
                config: Some(config),
                ..Default::default()
            },
        );
        (ctx, app)
    }

    fn press_esc(ctx: &egui::Context, app: &mut CasparApp) {
        let mut frame = eframe::Frame::_new_kittest();
        let key = |pressed| egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let input = egui::RawInput {
            events: vec![key(true), key(false)],
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            eframe::App::logic(app, ui.ctx(), &mut frame);
            eframe::App::ui(app, ui, &mut frame)
        });
        out.textures_delta.clear();
    }

    /// Deep review batch 14: with a modeless dialog window in front (Find
    /// and Replace, Client Log), the panic's double Esc is the
    /// application's: the search bar's Esc is a main-window shortcut and
    /// does not compete, so two presses clear. The keys go to the shortcut
    /// map only, never into the main window's input where the rundown
    /// would read them.
    #[test]
    fn a_double_esc_from_a_dialog_window_is_the_panic_clear() {
        let (ctx, mut app) = panic_app();
        frame(&ctx, &mut app);
        let esc = |pressed| egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        caspar_common::os_window::leave_for_main_window(&ctx, vec![esc(true), esc(false)]);
        frame(&ctx, &mut app);
        assert!(app.shell.panic_is_armed());
        assert!(!ctx.input(|i| i
            .events
            .iter()
            .any(|e| matches!(e, egui::Event::Key { .. }))));
    }

    /// A chord a dialog window left (Ctrl+] for the next rundown tab) is
    /// the key alone: no synthetic Ctrl press turns the preview modifier
    /// on, which nothing would ever turn off again.
    #[test]
    fn a_chord_from_a_dialog_window_leaves_the_preview_modifier_alone() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut config = Config::schema_defaults();
        config.set("PreviewModifier", "Ctrl");
        let mut app = CasparApp::new(
            &cc,
            Options {
                config: Some(config),
                ..Default::default()
            },
        );
        frame(&ctx, &mut app);
        let chord = |pressed| egui::Event::Key {
            key: egui::Key::CloseBracket,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        };
        caspar_common::os_window::leave_for_main_window(&ctx, vec![chord(true), chord(false)]);
        frame(&ctx, &mut app);
        assert!(!app.shell.preview_modifier_held);
    }

    /// A key a dialog window left never lands in the main window's input,
    /// where the rundown tree would read it (Delete would remove rows).
    #[test]
    fn a_window_key_from_a_dialog_window_runs_nothing() {
        let (ctx, mut app) = app();
        frame(&ctx, &mut app);
        let delete = egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        caspar_common::os_window::leave_for_main_window(&ctx, vec![delete]);
        frame(&ctx, &mut app);
        assert!(!ctx.input(|i| i
            .events
            .iter()
            .any(|e| matches!(e, egui::Event::Key { .. }))));
    }

    /// The original's search bar is never hidden and its Esc is a window
    /// shortcut, so in the main window Esc is the search's and the panic's
    /// at once: Qt calls that ambiguous and neither fires, whatever has the
    /// focus (difference ui/panic-double-esc-esc-does-nothing).
    #[test]
    fn esc_in_the_bare_window_is_never_the_panic_clear() {
        let (ctx, mut app) = panic_app();
        frame(&ctx, &mut app);
        for _ in 0..3 {
            press_esc(&ctx, &mut app);
            assert!(!app.shell.panic_is_armed());
        }
        let context = app.last_context.unwrap();
        assert!(context.main_window_active && context.application_active);
        assert!(context.search_visible);
    }

    /// With the panic clear off, Esc anywhere in the main window is the
    /// search's `hideSearch`: the search text goes.
    #[test]
    fn esc_in_the_main_window_hides_the_search_without_the_panic_clear() {
        let (ctx, mut app) = app();
        frame(&ctx, &mut app);
        ctx.memory_mut(|m| m.request_focus(caspar_panel_rundown::panel::search_field_id()));
        frame(&ctx, &mut app);
        let mut f = eframe::Frame::_new_kittest();
        let input = egui::RawInput {
            events: vec![egui::Event::Text("clip".into())],
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            eframe::App::logic(&mut app, ui.ctx(), &mut f);
            eframe::App::ui(&mut app, ui, &mut f)
        });
        out.textures_delta.clear();
        assert_eq!(app.hosted.rundown.search_text(), "clip");
        // The focus goes to the tree first; Esc is the search's from there.
        ctx.memory_mut(|m| m.surrender_focus(caspar_panel_rundown::panel::search_field_id()));
        frame(&ctx, &mut app);
        press_esc(&ctx, &mut app);
        assert_eq!(app.hosted.rundown.search_text(), "");
        assert!(!app.shell.panic_is_armed());
    }

    fn key_frame(ctx: &egui::Context, app: &mut CasparApp, key: egui::Key, pressed: bool) {
        let mut f = eframe::Frame::_new_kittest();
        let input = egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            eframe::App::logic(app, ui.ctx(), &mut f);
            eframe::App::ui(app, ui, &mut f)
        });
        out.textures_delta.clear();
    }

    /// An open menu takes Esc itself (QMenu accepts its
    /// `ShortcutOverride`): neither the panic nor the search's Esc sees it.
    #[test]
    fn esc_on_an_open_menu_is_the_menus() {
        let (ctx, mut app) = panic_app();
        frame(&ctx, &mut app);
        egui::Popup::open_id(&ctx, egui::Id::unique("a test menu"));
        assert!(egui::Popup::is_any_open(&ctx));
        // With the panic on, the search's Esc would make the key ambiguous
        // and eat it; the menu must get it instead. The map never sees it.
        let before = app.last_context;
        key_frame(&ctx, &mut app, egui::Key::Escape, true);
        let context = app.last_context.unwrap();
        assert!(!context.main_window_active, "{before:?} {context:?}");
        // The key was left in the input for the menu.
        assert!(ctx.input(|i| i.events.iter().any(|e| matches!(
            e,
            egui::Event::Key {
                key: egui::Key::Escape,
                ..
            }
        ))));
        assert!(!app.shell.panic_is_armed());
        assert!(app.keyboard.armed_action().is_none());
    }

    /// An open combo box list has the keys (QComboBoxPrivateContainer):
    /// Esc closes it and never counts toward the panic's double Esc.
    #[test]
    fn esc_on_an_open_combo_list_is_the_lists() {
        let (ctx, mut app) = panic_app();
        frame(&ctx, &mut app);
        for _ in 0..2 {
            caspar_widgets::note_combo_list_open(&ctx);
            assert!(caspar_widgets::combo_list_open(&ctx));
            key_frame(&ctx, &mut app, egui::Key::Escape, true);
            let context = app.last_context.unwrap();
            assert!(!context.main_window_active, "{context:?}");
            key_frame(&ctx, &mut app, egui::Key::Escape, false);
        }
        assert!(!app.shell.panic_is_armed());
        assert!(app.keyboard.armed_action().is_none());
    }

    /// `WindowDeactivate`: a box coming up while a release hotkey is held
    /// drops the hold, so letting go after the box sends nothing.
    #[test]
    fn a_box_coming_up_drops_a_held_release_hotkey() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut config = Config::schema_defaults();
        config.set("HotkeyOnRelease", "true");
        let mut app = CasparApp::new(
            &cc,
            Options {
                config: Some(config),
                ..Default::default()
            },
        );
        frame(&ctx, &mut app);
        key_frame(&ctx, &mut app, egui::Key::F2, true);
        assert!(app.keyboard.armed_action().is_some());
        app.shell.notices.push(("Title".into(), "Text".into()));
        frame(&ctx, &mut app);
        frame(&ctx, &mut app);
        assert!(app.keyboard.armed_action().is_none());
    }

    /// Simple Mode hides the rundown and its search bar, so the search's
    /// Esc is out of context and Esc is the panic's alone: two clear.
    #[test]
    fn in_simple_mode_esc_is_the_panic_clear() {
        let (ctx, mut app) = panic_app();
        frame(&ctx, &mut app);
        app.execute(&ctx, Command::SimpleMode);
        frame(&ctx, &mut app);
        frame(&ctx, &mut app);
        press_esc(&ctx, &mut app);
        assert!(!app.last_context.unwrap().search_visible);
        assert!(app.shell.panic_is_armed(), "the first Esc arms it");
        press_esc(&ctx, &mut app);
        assert!(!app.shell.panic_is_armed(), "the second Esc fired it");
    }

    /// A modeless dialog with the keys (Find and Replace) is the active
    /// window: the main window's own shortcuts stop, the application ones
    /// (the panic clear) still run, and Esc is not the search's.
    #[test]
    fn a_modeless_dialog_with_the_keys_leaves_the_panic_clear_live() {
        let (ctx, mut app) = panic_app();
        frame(&ctx, &mut app);
        app.execute(&ctx, Command::FindAndReplace);
        frame(&ctx, &mut app);
        frame(&ctx, &mut app);
        press_esc(&ctx, &mut app);
        let context = app.last_context.unwrap();
        assert!(!context.main_window_active, "{context:?}");
        assert!(context.application_active, "{context:?}");
        assert!(app.shell.panic_is_armed(), "Esc is the panic's");
    }

    /// Every dialog the original `exec()`s shadows the main window: no
    /// window or application shortcut runs behind it.
    #[test]
    fn exec_dialogs_refuse_every_shortcut() {
        type Open = fn(&mut CasparApp);
        let dialogs: [(&str, Open); 6] = [
            ("About", |app| app.help.about = true),
            ("Help", |app| app.help.view_help = true),
            ("fallback Settings", |app| app.show_settings = true),
            ("rundown warning", |app| {
                app.files.warn("Open Rundown", "No.")
            }),
            ("window notice", |app| {
                app.shell.notices.push(("Title".into(), "Text".into()))
            }),
            ("Settings", |app| {
                app.services.as_mut().unwrap().open_settings("")
            }),
        ];
        for (name, open) in dialogs {
            let ctx = egui::Context::default();
            let cc = eframe::CreationContext::_new_kittest(ctx.clone());
            let mut config = Config::schema_defaults();
            config.set("PanicDoubleEsc", "true");
            let mut app = CasparApp::new(
                &cc,
                Options {
                    config: Some(config),
                    database: Some(caspar_core::client::DatabaseSource::Memory),
                    ..Default::default()
                },
            );
            frame(&ctx, &mut app);
            open(&mut app);
            frame(&ctx, &mut app);
            frame(&ctx, &mut app);
            let context = app.last_context.unwrap();
            assert!(
                !context.main_window_active && !context.application_active,
                "{name}: {context:?}"
            );
        }
    }

    /// The rundown's Custom Delay... box is `QInputDialog::getInt`, an
    /// `exec()`: while it is up no shortcut runs behind it, so F2 does not
    /// play the selected row.
    #[test]
    fn the_custom_delay_box_refuses_every_shortcut() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = CasparApp::new(
            &cc,
            Options {
                config: Some(Config::schema_defaults()),
                database: Some(caspar_core::client::DatabaseSource::Memory),
                ..Default::default()
            },
        );
        frame(&ctx, &mut app);
        app.hosted.rundown.model.edit(|r| {
            let row = r.insert_item(
                crate::rundown_vm::new_item("MOVIE", "Clip", "CLIP", "Studio A").unwrap(),
                caspar_rundown::Place::AfterCurrent,
            );
            r.select(Some(row), &[row]);
        });
        let tab = app.hosted.rundown.model.active_tab().unwrap();
        app.hosted
            .rundown
            .open_custom_delay(caspar_panel_rundown::model::TabId(tab.0), 10);
        frame(&ctx, &mut app);
        frame(&ctx, &mut app);
        assert!(app.hosted.rundown.custom_delay_open());
        let context = app.last_context.unwrap();
        assert!(
            !context.main_window_active && !context.application_active,
            "{context:?}"
        );
        key_frame(&ctx, &mut app, egui::Key::F2, true);
        key_frame(&ctx, &mut app, egui::Key::F2, false);
        frame(&ctx, &mut app);
        assert!(
            app.hosted
                .rundown
                .model
                .rundown()
                .current_playing()
                .is_empty(),
            "F2 played behind the box"
        );
        // The same press with the box gone plays the row.
        app.hosted.rundown.close_custom_delay();
        frame(&ctx, &mut app);
        frame(&ctx, &mut app);
        key_frame(&ctx, &mut app, egui::Key::F2, true);
        key_frame(&ctx, &mut app, egui::Key::F2, false);
        frame(&ctx, &mut app);
        assert!(!app
            .hosted
            .rundown
            .model
            .rundown()
            .current_playing()
            .is_empty());
    }

    /// The rundown files' boxes (Close/Quit/Recover/warnings) are plain
    /// windows, not egui modals, but `exec()`'d in the original: Esc there
    /// answers the box and is never the panic clear's press.
    #[test]
    fn esc_on_a_rundown_file_box_answers_it_and_is_never_the_panic_clear() {
        let (ctx, mut app) = panic_app();
        app.files.warn("Open Rundown", "Cannot read the file.");
        app.files
            .warn("Open Rundown", "Cannot read that one either.");
        frame(&ctx, &mut app);
        assert!(app.files.dialog_open());
        for _ in 0..2 {
            press_esc(&ctx, &mut app);
            assert!(!app.shell.panic_is_armed());
        }
        assert!(!app.files.dialog_open(), "Esc answers the boxes");
    }

    /// With the rundown search field focused, Esc is both the search's and
    /// the panic's: Qt calls that ambiguous and nothing fires
    /// (difference ui/panic-double-esc-esc-does-nothing).
    #[test]
    fn esc_in_the_rundown_search_field_is_not_the_panic_clear() {
        let (ctx, mut app) = panic_app();
        frame(&ctx, &mut app);
        ctx.memory_mut(|m| m.request_focus(caspar_panel_rundown::panel::search_field_id()));
        frame(&ctx, &mut app);
        assert!(ctx.memory(|m| m.has_focus(caspar_panel_rundown::panel::search_field_id())));
        app.shell.status.clear();
        for _ in 0..2 {
            press_esc(&ctx, &mut app);
            assert!(!app.shell.panic_is_armed());
        }
        assert!(
            !app.shell
                .status
                .iter()
                .any(|m| m.text.contains("CLEAR ALL")),
            "{:?}",
            app.shell.status
        );
    }

    /// With the panic clear off, Esc in the search field is the search's
    /// alone: it leaves the field (`hideSearch`), which keeps no focus.
    #[test]
    fn esc_in_the_rundown_search_field_leaves_it_without_the_panic_clear() {
        let (ctx, mut app) = app();
        frame(&ctx, &mut app);
        let field = caspar_panel_rundown::panel::search_field_id();
        ctx.memory_mut(|m| m.request_focus(field));
        frame(&ctx, &mut app);
        press_esc(&ctx, &mut app);
        frame(&ctx, &mut app);
        assert!(!ctx.memory(|m| m.has_focus(field)));
        assert!(!app.shell.panic_is_armed());
    }

    /// A message box shadows the main window (Qt's `tryModalHelper`): Esc
    /// answers the box and neither press reaches the panic clear, so closing
    /// a box with Esc twice in a row never clears every output.
    #[test]
    fn esc_on_a_message_box_answers_it_and_is_never_the_panic_clear() {
        let (ctx, mut app) = panic_app();
        app.shell
            .notices
            .push(("Rundown Versions".into(), "Not saved.".into()));
        app.shell
            .notices
            .push(("Rundown Versions".into(), "Still not saved.".into()));
        frame(&ctx, &mut app);
        assert!(app.window_prompt.is_some());
        app.shell.status.clear();

        // Two presses in two frames, well inside the panic window: the first
        // answers the first box, the second comes while the next box takes
        // its place.
        for _ in 0..2 {
            press_esc(&ctx, &mut app);
            assert!(!app.shell.panic_is_armed());
        }
        // Answer whatever is still up.
        for _ in 0..4 {
            if app.window_prompt.is_none() && app.shell.notices.is_empty() {
                break;
            }
            press_esc(&ctx, &mut app);
            assert!(!app.shell.panic_is_armed());
        }
        assert!(app.window_prompt.is_none() && app.shell.notices.is_empty());

        assert!(!app.shell.panic_is_armed());
        assert!(
            !app.shell
                .status
                .iter()
                .any(|m| m.text.contains("CLEAR ALL")),
            "{:?}",
            app.shell.status
        );
        // Never armed, so nothing was cleared (the window keeps no mock
        // activity list since item 326: the status line is the record).
    }

    #[test]
    fn a_cancelled_close_is_not_a_restart() {
        let (_, mut app) = app();
        app.restarting = true;
        app.shell.status.clear();
        // Nothing is being asked and quitting was not agreed to.
        app.restart_cancelled();
        assert!(!app.restarting);
        assert_eq!(app.shell.status[0].text, NOT_RESTARTED);
    }
}

#[cfg(test)]
mod sweep_tests {
    //! Item 200: every menu command and hotkey action, run as the window
    //! runs it, reaches a handler.

    use super::*;
    use crate::shortcuts::hotkeys::ROWS;
    use caspar_rundown_io::FileDialog;

    /// File dialogs that are always cancelled, so no native dialog opens.
    struct Cancelled;

    impl FileDialogs for Cancelled {
        fn open(&mut self, _: &FileDialog) -> std::task::Poll<String> {
            std::task::Poll::Ready(String::new())
        }
        fn save(&mut self, _: &FileDialog) -> std::task::Poll<String> {
            std::task::Poll::Ready(String::new())
        }
    }

    fn app() -> (egui::Context, CasparApp) {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = CasparApp::new(
            &cc,
            Options {
                config: Some(Config::schema_defaults()),
                demo: true,
                ..Default::default()
            },
        );
        app.dialogs = Box::new(Cancelled);
        (ctx, app)
    }

    fn commands_in(entries: &[Entry], out: &mut Vec<Command>) {
        for entry in entries {
            match entry {
                Entry::Action { command, .. } => out.push(*command),
                Entry::Submenu { entries, .. } => commands_in(entries, out),
                Entry::OpenRecent => out.extend([Command::OpenRecent(0), Command::ClearOpenRecent]),
                Entry::Separator => {}
            }
        }
    }

    /// Every action a menu entry or a shortcut can run.
    fn every_action() -> Vec<Action> {
        let mut commands = Vec::new();
        for menu in menu::menu_bar() {
            commands_in(&menu.entries, &mut commands);
        }
        let mut actions: Vec<Action> = commands.into_iter().map(Action::Command).collect();
        actions.extend(ROWS.iter().map(|row| row.action));
        actions.extend(shortcuts::FIXED.iter().map(|(_, action, _)| *action));
        actions.sort();
        actions.dedup();
        actions
    }

    #[test]
    fn every_command_and_action_has_a_handler() {
        let mut unhandled = Vec::new();
        for action in every_action() {
            let (ctx, mut app) = app();
            match action {
                // The panic key never reaches `execute` (`apply_key_effects`).
                Action::Command(Command::PanicClearAll) => {}
                Action::Command(command) => {
                    if !app.execute(&ctx, command) {
                        unhandled.push(action);
                    }
                }
                // Run by `apply_key_effects` itself.
                Action::NextRundownTab | Action::PreviousRundownTab | Action::ShowSearch => {}
                other @ Action::AssignBank(_) | other @ Action::HideSearch => {
                    if !crate::host::commands::run_action(other, &mut app.hosted, &ctx) {
                        unhandled.push(other);
                    }
                }
            }
        }
        assert_eq!(unhandled, Vec::<Action>::new());
    }

    #[test]
    fn view_split_entries_split_the_rundown() {
        let (ctx, mut app) = app();
        app.execute(&ctx, Command::SplitHorizontal);
        assert_eq!(
            caspar_panel_rundown::RundownViewModel::view(&app.hosted.rundown.model).split,
            Some(caspar_panel_rundown::model::SplitOrientation::Horizontal)
        );
        let (ctx, mut app) = self::app();
        app.execute(&ctx, Command::SplitVertical);
        assert_eq!(
            caspar_panel_rundown::RundownViewModel::view(&app.hosted.rundown.model).split,
            Some(caspar_panel_rundown::model::SplitOrientation::Vertical)
        );
    }
}

#[cfg(test)]
mod hidden_window_tests {
    //! What the window does while minimized: eframe runs only `App::logic`.

    use super::*;
    use crate::config::Config;
    use caspar_rundown_io::FileDialog;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::task::Poll;

    /// A save dialog that stays up until the test answers it.
    #[derive(Clone, Default)]
    struct HeldDialogs(Rc<RefCell<Option<String>>>);

    impl FileDialogs for HeldDialogs {
        fn open(&mut self, _: &FileDialog) -> Poll<String> {
            self.0
                .borrow_mut()
                .take()
                .map_or(Poll::Pending, Poll::Ready)
        }
        fn save(&mut self, _: &FileDialog) -> Poll<String> {
            self.0
                .borrow_mut()
                .take()
                .map_or(Poll::Pending, Poll::Ready)
        }
    }

    fn app() -> (egui::Context, CasparApp) {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let app = CasparApp::new(
            &cc,
            Options {
                config: Some(Config::schema_defaults()),
                ..Default::default()
            },
        );
        (ctx, app)
    }

    fn shown(ctx: &egui::Context, app: &mut CasparApp) {
        let mut frame = eframe::Frame::_new_kittest();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            eframe::App::logic(app, ui.ctx(), &mut frame);
            eframe::App::ui(app, ui, &mut frame)
        });
        out.textures_delta.clear();
    }

    /// One pass while minimized, as eframe runs it: `logic` only.
    fn minimized(
        ctx: &egui::Context,
        app: &mut CasparApp,
        close: bool,
    ) -> Vec<egui::ViewportCommand> {
        let mut raw = egui::RawInput::default();
        let mut info = egui::ViewportInfo {
            minimized: Some(true),
            ..Default::default()
        };
        if close {
            info.events.push(egui::ViewportEvent::Close);
        }
        raw.viewports.insert(egui::ViewportId::ROOT, info);
        let mut frame = eframe::Frame::_new_kittest();
        let out = ctx.run_logic(&raw, |ctx| eframe::App::logic(app, ctx, &mut frame));
        out.viewport_commands
            .get(&egui::ViewportId::ROOT)
            .cloned()
            .unwrap_or_default()
    }

    fn add_row(app: &mut CasparApp) {
        let model = caspar_panel_library::LibraryModel::new(
            0,
            "Clip",
            "AMB",
            "Studio A",
            "MOVIE",
            0,
            "00:00:10:00",
        );
        app.hosted.rundown_vm_mut().add_library_item(&model);
    }

    // difference: ui/hidden-window-keeps-playing
    #[test]
    fn a_close_from_the_taskbar_while_minimized_asks_and_shows_the_window() {
        let (ctx, mut app) = app();
        shown(&ctx, &mut app);
        add_row(&mut app);
        let commands = minimized(&ctx, &mut app, true);
        assert!(
            commands.contains(&egui::ViewportCommand::CancelClose),
            "{commands:?}"
        );
        assert!(commands.contains(&egui::ViewportCommand::Minimized(false)));
        assert!(matches!(
            app.files.dialog(),
            Some(crate::host::rundown_file::Dialog::Quit(..))
        ));
    }

    #[test]
    fn a_close_while_minimized_with_nothing_unsaved_goes_through() {
        let (ctx, mut app) = app();
        shown(&ctx, &mut app);
        let commands = minimized(&ctx, &mut app, true);
        assert!(
            !commands.contains(&egui::ViewportCommand::CancelClose),
            "{commands:?}"
        );
    }

    // StatusBarWidget::statusbar runs for each message as it is fired,
    // minimized or not: its time is when it came and its timeout runs from
    // then (deep review of #395).
    #[test]
    fn a_status_message_while_minimized_is_posted_when_it_comes() {
        let (ctx, mut app) = app();
        shown(&ctx, &mut app);
        app.shell
            .status
            .push(StatusMessage::timed("Refreshing library...", 3000));
        minimized(&ctx, &mut app, false);
        assert!(app.shell.status.is_empty());
        let posted = app.hosted.status_bar.model.history().next().cloned();
        assert_eq!(
            posted.map(|entry| entry.message),
            Some("Refreshing library...".to_string())
        );
        assert!(app.hosted.status_bar.model.clear_at().is_some());
    }

    #[test]
    fn a_shown_window_leaves_the_close_box_to_its_frame() {
        let (ctx, mut app) = app();
        shown(&ctx, &mut app);
        add_row(&mut app);
        // `logic` of a pass that will be drawn: the frame asks, not logic.
        let mut raw = egui::RawInput::default();
        let mut info = egui::ViewportInfo {
            minimized: Some(false),
            occluded: Some(false),
            ..Default::default()
        };
        info.events.push(egui::ViewportEvent::Close);
        raw.viewports.insert(egui::ViewportId::ROOT, info);
        let out = ctx.run_logic(&raw, |ctx| app.logic_pass(ctx));
        assert!(out.viewport_commands.is_empty());
        assert!(app.files.dialog().is_none());
    }

    // difference: ui/file-dialogs-do-not-stop-playout
    #[test]
    fn a_save_dialog_answered_while_minimized_saves() {
        let (ctx, mut app) = app();
        let answer = HeldDialogs::default();
        app.set_file_dialogs(Box::new(answer.clone()));
        shown(&ctx, &mut app);
        add_row(&mut app);
        assert!(app.execute(&ctx, Command::SaveAs));
        assert!(app.files.waiting_for_dialog());
        // Frames go by while the dialog is up: the window keeps running.
        shown(&ctx, &mut app);
        minimized(&ctx, &mut app, false);
        assert!(app.files.waiting_for_dialog());
        let dir = tempfile::tempdir().unwrap();
        let path = dir
            .path()
            .join("Show.xml")
            .to_string_lossy()
            .replace('\\', "/");
        *answer.0.borrow_mut() = Some(path.clone());
        minimized(&ctx, &mut app, false);
        minimized(&ctx, &mut app, false);
        assert!(!app.files.waiting_for_dialog());
        assert!(std::path::Path::new(&path).exists());
    }
}

#[cfg(test)]
mod command_line_rundown_tests {
    use super::*;
    use crate::config::Config;

    /// `--rundown <file>`: `RundownWidget`'s constructor has made the "New
    /// Rundown" tab, and `loadConfiguration` then fires `OpenRundownEvent`,
    /// which adds the file's tab beside it and brings it to the front
    /// (window-chrome item 6).
    #[test]
    fn a_rundown_named_on_the_command_line_opens_beside_new_rundown() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("smoke.xml");
        std::fs::write(
            &path,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<items>\n    <allowremotetriggering>true</allowremotetriggering>\n</items>\n",
        )
        .unwrap();
        let path = path.to_string_lossy().replace('\\', "/");
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = CasparApp::new(
            &cc,
            Options {
                config: Some(Config::schema_defaults()),
                rundown: Some(path.clone()),
                ..Default::default()
            },
        );
        // A few frames: nothing after startup takes the empty tab away.
        for _ in 0..3 {
            let mut frame = eframe::Frame::_new_kittest();
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                eframe::App::logic(&mut app, ui.ctx(), &mut frame);
                eframe::App::ui(&mut app, ui, &mut frame)
            });
            out.textures_delta.clear();
        }
        let model = &app.hosted.rundown.model;
        let workspace = model.workspace();
        let tabs: Vec<(String, String)> = workspace
            .tab_order()
            .into_iter()
            .map(|t| {
                let tab = workspace.tab(t).unwrap();
                (tab.text().to_string(), tab.active_rundown().to_string())
            })
            .collect();
        assert_eq!(
            tabs,
            [
                ("New Rundown".to_string(), "New Rundown".to_string()),
                ("smoke".to_string(), path.clone()),
            ]
        );
        let active = model.active_tab().unwrap();
        assert_eq!(workspace.tab(active).unwrap().text(), "smoke");
    }
}

#[cfg(test)]
mod open_recent_tests {
    //! Item 326: Open Recent reads and writes the database's list
    //! (`DatabaseManager::getOpenRecent` / `insertOpenRecent` /
    //! `deleteOpenRecent`) from the File menu and the rundown's own menu, as
    //! `MainWindow::openRecentMenuHovered` and `RundownWidget::refreshOpenRecent` do.
    use super::*;
    use caspar_panel_rundown::menus::RundownCommand as MenuCommand;
    use caspar_panel_rundown::model::RundownAction;
    use caspar_panel_rundown::RundownViewModel;
    use caspar_rundown_io::FileDialog;

    /// Answers every file dialog with one path.
    struct Answer(String);

    impl FileDialogs for Answer {
        fn open(&mut self, _: &FileDialog) -> std::task::Poll<String> {
            std::task::Poll::Ready(self.0.clone())
        }
        fn save(&mut self, _: &FileDialog) -> std::task::Poll<String> {
            std::task::Poll::Ready(self.0.clone())
        }
    }

    fn app() -> (egui::Context, CasparApp) {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let app = CasparApp::new(
            &cc,
            Options {
                config: Some(Config::schema_defaults()),
                database: Some(caspar_core::client::DatabaseSource::Memory),
                safe_start: true,
                ..Default::default()
            },
        );
        assert!(app.services.is_some(), "the in-memory database opened");
        (ctx, app)
    }

    fn frame(ctx: &egui::Context, app: &mut CasparApp) {
        let mut frame = eframe::Frame::_new_kittest();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            eframe::App::logic(app, ui.ctx(), &mut frame);
            eframe::App::ui(app, ui, &mut frame)
        });
        out.textures_delta.clear();
    }

    fn db(app: &CasparApp) -> &caspar_db::Database {
        &app.services.as_ref().unwrap().core.database
    }

    fn rundown(dir: &std::path::Path, name: &str) -> String {
        let path = dir.join(name);
        std::fs::write(&path, "<items></items>").unwrap();
        path.to_string_lossy().replace('\\', "/")
    }

    /// The File menu's submenu opening, as the menu bar runs it.
    fn hover_file_menu(app: &mut CasparApp) {
        app.recent_menu_open = false;
        app.refresh_recent();
    }

    #[test]
    fn the_file_menu_lists_the_database_newest_first() {
        let (ctx, mut app) = app();
        db(&app).insert_open_recent("/shows/a.xml");
        db(&app).insert_open_recent("/shows/b.xml");
        // Read when the submenu opens, not before.
        assert!(app.files.recent().is_empty());
        hover_file_menu(&mut app);
        assert_eq!(app.files.recent(), ["/shows/b.xml", "/shows/a.xml"]);
        // And the rundown's own menu holds the same list.
        assert_eq!(
            app.hosted.rundown_vm_mut().recent(),
            ["/shows/b.xml", "/shows/a.xml"]
        );
        // Another client writes to the same database: the next opening
        // shows it.
        db(&app).insert_open_recent("/shows/c.xml");
        hover_file_menu(&mut app);
        assert_eq!(app.files.recent()[0], "/shows/c.xml");
        frame(&ctx, &mut app);
    }

    #[test]
    fn file_open_recent_opens_the_entry_shown_at_that_place() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, mut app) = app();
        let first = rundown(dir.path(), "First.xml");
        let second = rundown(dir.path(), "Second.xml");
        db(&app).insert_open_recent(&first);
        db(&app).insert_open_recent(&second);
        hover_file_menu(&mut app);
        let before = app.hosted.rundown_vm_mut().tab_ids().len();
        assert!(app.file_command(Command::OpenRecent(1)));
        frame(&ctx, &mut app);
        let vm = app.hosted.rundown_vm_mut();
        assert_eq!(vm.tab_ids().len(), before + 1);
        assert_eq!(vm.path(), first);
        // An index past the list does nothing.
        assert!(app.file_command(Command::OpenRecent(7)));
        assert_eq!(app.hosted.rundown_vm_mut().tab_ids().len(), before + 1);
    }

    #[test]
    fn opening_and_saving_put_the_file_on_top_of_every_list() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, mut app) = app();
        // A rundown with rows: an empty one is not saved (`saveRundown`).
        let opened = dir
            .path()
            .join("Opened.xml")
            .to_string_lossy()
            .replace('\\', "/");
        std::fs::write(
            &opened,
            include_str!("../../caspar-e2e/tests/fixtures/smoke.xml"),
        )
        .unwrap();
        app.dialogs = Box::new(Answer(opened.clone()));
        assert!(app.file_command(Command::OpenRundown));
        frame(&ctx, &mut app);
        assert_eq!(db(&app).get_open_recent(), std::slice::from_ref(&opened));
        assert_eq!(app.files.recent(), std::slice::from_ref(&opened));
        assert_eq!(
            app.hosted.rundown_vm_mut().recent(),
            std::slice::from_ref(&opened)
        );
        // Save As under a new name (`saveRundown` -> `insertOpenRecent`).
        let saved = dir
            .path()
            .join("Saved.xml")
            .to_string_lossy()
            .replace('\\', "/");
        app.dialogs = Box::new(Answer(saved.clone()));
        assert!(app.file_command(Command::SaveAs));
        frame(&ctx, &mut app);
        assert!(std::path::Path::new(&saved).exists());
        assert_eq!(db(&app).get_open_recent(), [saved.clone(), opened.clone()]);
        assert_eq!(app.files.recent(), [saved.clone(), opened.clone()]);
        assert_eq!(app.hosted.rundown_vm_mut().recent(), [saved, opened]);
    }

    #[test]
    fn clear_menu_empties_the_database_and_both_menus() {
        let (ctx, mut app) = app();
        db(&app).insert_open_recent("/shows/a.xml");
        hover_file_menu(&mut app);
        assert!(app.file_command(Command::ClearOpenRecent));
        assert!(db(&app).get_open_recent().is_empty());
        assert!(app.files.recent().is_empty());
        assert!(app.hosted.rundown_vm_mut().recent().is_empty());
        // From the rundown's own menu too.
        db(&app).insert_open_recent("/shows/b.xml");
        hover_file_menu(&mut app);
        app.hosted
            .rundown_vm_mut()
            .apply(RundownAction::Rundown(MenuCommand::ClearRecent));
        frame(&ctx, &mut app);
        assert!(db(&app).get_open_recent().is_empty());
        assert!(app.hosted.rundown_vm_mut().recent().is_empty());
    }

    #[test]
    fn the_rundown_menu_reads_the_list_again_when_it_opens() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, mut app) = app();
        frame(&ctx, &mut app);
        let late = rundown(dir.path(), "Late.xml");
        db(&app).insert_open_recent(&late);
        assert!(app.hosted.rundown_vm_mut().recent().is_empty());
        // `aboutToShow` -> `refreshOpenRecent`.
        app.hosted
            .rundown_vm_mut()
            .apply(RundownAction::Rundown(MenuCommand::RecentShown));
        frame(&ctx, &mut app);
        assert_eq!(
            app.hosted.rundown_vm_mut().recent(),
            std::slice::from_ref(&late)
        );
        let before = app.hosted.rundown_vm_mut().tab_ids().len();
        app.hosted
            .rundown_vm_mut()
            .apply(RundownAction::Rundown(MenuCommand::OpenRecent(
                late.clone(),
            )));
        frame(&ctx, &mut app);
        let vm = app.hosted.rundown_vm_mut();
        assert_eq!(vm.tab_ids().len(), before + 1);
        assert_eq!(vm.path(), late);
    }

    /// A file in the list that is gone: `RundownWidget::openRundown` adds
    /// the tab and names it active before `openRundown(path)`'s `file.open`
    /// fails, so an empty tab comes up and nothing is read; the list keeps
    /// the path (the original never prunes it). From either menu.
    #[test]
    fn a_missing_file_in_the_list_opens_an_empty_tab_and_stays_listed() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, mut app) = app();
        let gone = dir
            .path()
            .join("Gone.xml")
            .to_string_lossy()
            .replace('\\', "/");
        db(&app).insert_open_recent(&gone);
        hover_file_menu(&mut app);
        frame(&ctx, &mut app);
        for from_rundown_menu in [false, true] {
            let tabs = app.hosted.rundown_vm_mut().tab_ids().len();
            if from_rundown_menu {
                app.hosted
                    .rundown_vm_mut()
                    .apply(RundownAction::Rundown(MenuCommand::OpenRecent(
                        gone.clone(),
                    )));
            } else {
                assert!(app.file_command(Command::OpenRecent(0)));
            }
            frame(&ctx, &mut app);
            let vm = app.hosted.rundown_vm_mut();
            assert_eq!(vm.tab_ids().len(), tabs + 1, "a tab per try");
            assert!(vm.rundown().tree().top_level().is_empty(), "nothing read");
            assert_eq!(app.files.dialog().map(|_| ()), None, "no box");
            assert_eq!(db(&app).get_open_recent(), std::slice::from_ref(&gone));
            assert_eq!(app.files.recent(), std::slice::from_ref(&gone));
        }
    }
}

#[cfg(test)]
mod rundown_menu_open_recent_tests {
    //! Item 273: Open Recent in the rundown panel's own ≡ menu, clicked in
    //! the window, opens the file as File > Open Recent does: the tab is
    //! named after the file, its path is the file, nothing is unsaved, and
    //! the recent list is left as that leaves it.

    use super::*;
    use crate::config::Config;
    use egui::accesskit::{Role, TreeUpdate};
    use egui::{Event, PointerButton, Pos2, Rect};

    const SIZE: egui::Vec2 = egui::vec2(1400.0, 900.0);

    struct Win {
        ctx: egui::Context,
        app: CasparApp,
        seen: Vec<(Role, String, Rect)>,
    }

    fn seen(update: &TreeUpdate) -> Vec<(Role, String, Rect)> {
        update
            .nodes
            .iter()
            .filter_map(|(_, node)| {
                let b = node.bounds()?;
                let text = node
                    .label()
                    .map(str::to_string)
                    .or_else(|| node.value().map(str::to_string))
                    .unwrap_or_default();
                Some((
                    node.role(),
                    text.trim().to_string(),
                    Rect::from_min_max(
                        Pos2::new(b.x0 as f32, b.y0 as f32),
                        Pos2::new(b.x1 as f32, b.y1 as f32),
                    ),
                ))
            })
            .collect()
    }

    impl Win {
        fn new() -> Self {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let cc = eframe::CreationContext::_new_kittest(ctx.clone());
            let app = CasparApp::new(
                &cc,
                Options {
                    config: Some(Config::schema_defaults()),
                    database: Some(caspar_core::client::DatabaseSource::Memory),
                    ..Default::default()
                },
            );
            Win {
                ctx,
                app,
                seen: Vec::new(),
            }
        }

        fn frame(&mut self, events: Vec<Event>) {
            let mut raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
                events,
                ..Default::default()
            };
            // As eframe does: the window sees the input first (the menu
            // bar's keys).
            eframe::App::raw_input_hook(&mut self.app, &self.ctx, &mut raw);
            let mut frame = eframe::Frame::_new_kittest();
            let app = &mut self.app;
            let mut out = self.ctx.run_ui(raw, |ui| {
                eframe::App::logic(app, ui.ctx(), &mut frame);
                eframe::App::ui(app, ui, &mut frame)
            });
            out.textures_delta.clear();
            if let Some(update) = out.platform_output.accesskit_update.take() {
                self.seen = seen(&update);
            }
        }

        fn idle(&mut self, frames: usize) {
            for _ in 0..frames {
                self.frame(Vec::new());
            }
        }

        fn click(&mut self, at: Pos2) {
            self.frame(vec![Event::PointerMoved(at)]);
            for pressed in [true, false] {
                self.frame(vec![Event::PointerButton {
                    pos: at,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
            self.idle(2);
        }

        fn find(&self, text: &str) -> Option<Rect> {
            self.seen
                .iter()
                .find(|(role, t, _)| *role != Role::Window && t == text)
                .map(|(_, _, rect)| *rect)
        }

        /// Opens the rundown panel's ≡ menu: the one whose menu has the
        /// rundown's entries.
        fn open_rundown_menu(&mut self) {
            let menus: Vec<Rect> = self
                .seen
                .iter()
                .filter(|(role, t, _)| *role == Role::Button && (t == "Menu" || t == "\u{2261}"))
                .map(|(_, _, rect)| *rect)
                .collect();
            for menu in menus {
                self.click(menu.center());
                if self.find("Open Recent Rundown").is_some() {
                    return;
                }
                self.frame(vec![Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }]);
                self.idle(1);
            }
            panic!(
                "no ≡ menu with Open Recent Rundown: {:?}",
                self.seen
                    .iter()
                    .filter(|(r, _, _)| *r == Role::Button || *r == Role::MenuItem)
                    .map(|(r, t, _)| format!("{r:?} {t}"))
                    .collect::<Vec<_>>()
            );
        }
    }

    /// QMenuBar opens a menu on the press, not the click: press on Help,
    /// and the menu is there before the button comes up; letting go on the
    /// title keeps it open; press on the title, drag to an entry and let go
    /// triggers it (QMenu::mouseReleaseEvent). Found by #368's timing
    /// measurements (egui opened on the release).
    #[test]
    fn a_menu_bar_menu_opens_on_the_press_and_takes_press_drag_release() {
        let mut win = Win::new();
        win.idle(3);
        let help = win.find("Help").expect("the Help title");
        let press = |pressed, at| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        win.frame(vec![Event::PointerMoved(help.center())]);
        win.frame(vec![press(true, help.center())]);
        win.idle(2);
        let about = win
            .find("About CasparCG Client...")
            .expect("the Help menu is open while the button is still down");
        win.frame(vec![press(false, help.center())]);
        win.idle(2);
        assert!(
            win.find("About CasparCG Client...").is_some(),
            "letting go on the title keeps the menu open"
        );
        assert!(!win.app.help.about);
        // Shut it (a press on the open title) and do it again by dragging.
        win.click(help.center());
        assert!(win.find("About CasparCG Client...").is_none(), "shut again");
        win.frame(vec![press(true, help.center())]);
        win.idle(2);
        let mid = Pos2::new(about.center().x, (help.bottom() + about.top()) / 2.0);
        win.frame(vec![Event::PointerMoved(mid)]);
        win.frame(vec![Event::PointerMoved(about.center())]);
        win.frame(vec![press(false, about.center())]);
        win.idle(2);
        assert!(win.app.help.about, "let go over About: it ran");
        win.app.help.about = false;

        // Esc in a menu opened with the mouse: the menu shuts and the bar
        // keeps the keys with Help lit (QMenu: setKeyboardMode(true)); the
        // next Esc leaves the bar.
        let esc = || Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        win.click(help.center());
        assert!(win.find("About CasparCG Client...").is_some(), "open");
        win.frame(vec![esc()]);
        win.idle(2);
        assert!(
            win.find("About CasparCG Client...").is_none(),
            "Esc shut it"
        );
        // macOS has no keyboard mode for the bar.
        assert_eq!(
            matches!(win.app.menu_keys.mode(), crate::menu_keys::Mode::Bar(_)),
            !cfg!(target_os = "macos"),
            "{:?}",
            win.app.menu_keys.mode()
        );
        win.frame(vec![esc()]);
        win.idle(1);
        assert_eq!(win.app.menu_keys.mode(), crate::menu_keys::Mode::Off);
    }

    #[test]
    fn open_recent_in_the_rundown_menu_names_the_tab_after_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let late = dir.path().join("Late show.xml");
        let early = dir.path().join("Early show.xml");
        let rundown = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<items>\n    \
            <item>\n        <type>SEPARATOR</type>\n        <label>Opening</label>\n    \
            </item>\n</items>\n";
        // Written as the client writes it, so an open file has nothing unsaved.
        let mut canonical = crate::rundown_vm::CoreRundownVm::in_memory();
        canonical.edit(|r| {
            r.open_xml(rundown).expect("opens");
        });
        let rundown = canonical.rundown().save_xml(false, "");
        std::fs::write(&late, &rundown).unwrap();
        std::fs::write(&early, &rundown).unwrap();
        let late = late.to_string_lossy().to_string();
        let early = early.to_string_lossy().to_string();

        let mut win = Win::new();
        let db = win
            .app
            .services
            .as_ref()
            .expect("database")
            .core
            .database
            .clone();
        // Early show is the most recent; Late show the one below it.
        db.insert_open_recent(&late);
        db.insert_open_recent(&early);
        // As the window reads the list at start (`refreshOpenRecent`).
        win.app
            .with_files(|files, tabs, store, _| files.refresh_recent(tabs, store));
        win.idle(3);
        let tabs_before = win.app.hosted.rundown_vm_mut().tab_ids().len();

        win.open_rundown_menu();
        let entry = win.find("Open Recent Rundown").expect("submenu");
        win.click(entry.center());
        let file = win.find(&late).unwrap_or_else(|| {
            panic!(
                "Late show not in {:?}",
                win.seen
                    .iter()
                    .map(|(r, t, _)| format!("{r:?} {t}"))
                    .collect::<Vec<_>>()
            )
        });
        win.click(file.center());
        win.idle(3);

        let vm = win.app.hosted.rundown_vm_mut();
        assert_eq!(vm.tab_ids().len(), tabs_before + 1, "a new tab");
        assert_eq!(vm.path(), late);
        assert_eq!(vm.title(), "Late show");
        let labels: Vec<String> = vm
            .rundown()
            .tree()
            .top_level()
            .iter()
            .map(|&id| vm.rundown().tree().item(id).label.clone())
            .collect();
        assert_eq!(labels, ["Opening"]);
        // The recent list is as File > Open Recent leaves it: a path already
        // in it keeps its place (`insertOpenRecent` and the table's UNIQUE).
        assert_eq!(db.get_open_recent(), [early.clone(), late.clone()]);
        assert_eq!(win.app.files.recent(), [early, late]);
        // Nothing unsaved: closing it asks nothing.
        win.app.file_command(Command::CloseRundown);
        win.idle(2);
        assert!(!win.app.files.dialog_open(), "no save prompt");
        assert_eq!(win.app.hosted.rundown_vm_mut().tab_ids().len(), tabs_before);
    }
}

/// Marks the `Event::Text` that egui sends after a taken key press (same
/// press, same frame) as taken too. Any other key event in between ends the
/// pairing.
fn mark_taken_text(events: &[egui::Event], taken: &mut [bool]) {
    let mut pending = false;
    for (index, event) in events.iter().enumerate() {
        if let egui::Event::Key { pressed, .. } = event {
            if *pressed {
                pending = taken[index];
            }
        } else {
            if pending && matches!(event, egui::Event::Text(_)) {
                taken[index] = true;
            }
            pending = false;
        }
    }
}

#[cfg(test)]
mod starting_tests {
    use super::*;
    use crate::config::Config;
    use eframe::App as _;

    /// One pass of `app` with `events`, as eframe runs it.
    fn pass(ctx: &egui::Context, app: &mut Starting, events: Vec<egui::Event>) {
        let mut frame = eframe::Frame::_new_kittest();
        let mut input = egui::RawInput {
            events,
            ..Default::default()
        };
        app.raw_input_hook(ctx, &mut input);
        let mut output = ctx.run_ui(input, |ui| {
            app.logic(ui.ctx(), &mut frame);
            app.ui(ui, &mut frame);
        });
        output.textures_delta.clear();
    }

    fn key(key: egui::Key) -> Vec<egui::Event> {
        vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]
    }

    fn wheel() -> egui::RawInput {
        egui::RawInput {
            events: vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, -1.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
                source: egui::MouseWheelSource::Wheel,
            }],
            ..Default::default()
        }
    }

    /// Main.cpp's question, answered by Esc (Start Normally), then the
    /// window built behind it: it must keep every raw-input habit of the
    /// client (Qt wheel steps, the Alt menu keys, OS drags), as a window
    /// that started without the question does.
    #[test]
    fn the_window_built_after_the_question_keeps_its_raw_input() {
        let ctx = egui::Context::default();
        let options = Options {
            config: Some(Config::schema_defaults()),
            ask_safe_start: true,
            ..Default::default()
        };
        let mut starting = Starting::asking(options.clone());
        pass(&ctx, &mut starting, Vec::new());
        assert!(starting.app().is_none(), "the question waits");
        pass(&ctx, &mut starting, key(egui::Key::Escape));
        assert!(starting.app().is_none(), "built in the next, hidden, pass");
        pass(&ctx, &mut starting, Vec::new());
        let app = starting
            .app()
            .expect("the client is built after the answer");
        assert!(!app.shell.safe_start, "Esc is Start Normally");

        let mut through_starting = wheel();
        starting.raw_input_hook(&ctx, &mut through_starting);
        let direct_ctx = egui::Context::default();
        let direct_cc = eframe::CreationContext::_new_kittest(direct_ctx.clone());
        let mut direct = CasparApp::new(&direct_cc, options);
        let mut through_client = wheel();
        direct.raw_input_hook(&direct_ctx, &mut through_client);
        assert_ne!(
            through_client.events,
            wheel().events,
            "the client rewrites a wheel notch"
        );
        assert_eq!(through_starting.events, through_client.events);
    }
}

#[cfg(test)]
mod min_size_scale_tests {
    //! The window's minimum size is given again when the display scale
    //! changes: winit keeps it in physical pixels, while Qt keeps its
    //! minimum in device-independent pixels, so a minimum given at the old
    //! scale would be too small or too big on the new one.

    use super::*;
    use crate::config::Config;
    use egui::{Pos2, Rect, ViewportCommand, ViewportId, ViewportInfo};

    #[test]
    fn min_size_is_given_again_only_when_it_or_the_scale_changes() {
        let mut sent = None;
        let min = egui::vec2(685.0, 762.0);
        assert_eq!(min_size_to_send(&mut sent, min, 1.0), Some(min));
        assert_eq!(min_size_to_send(&mut sent, min, 1.0), None);
        assert_eq!(min_size_to_send(&mut sent, min, 1.5), Some(min));
        assert_eq!(min_size_to_send(&mut sent, min, 1.5), None);
        let simple = egui::vec2(876.0, 164.0);
        assert_eq!(min_size_to_send(&mut sent, simple, 1.5), Some(simple));
        assert_eq!(min_size_to_send(&mut sent, simple, 1.0), Some(simple));
    }

    /// The minimum-size commands one window frame sends at `scale`.
    fn min_size_commands(ctx: &egui::Context, app: &mut CasparApp, scale: f32) -> Vec<egui::Vec2> {
        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1400.0, 900.0))),
            ..Default::default()
        };
        raw.viewports.insert(
            ViewportId::ROOT,
            ViewportInfo {
                native_pixels_per_point: Some(scale),
                ..Default::default()
            },
        );
        let mut frame = eframe::Frame::_new_kittest();
        let mut out = ctx.run_ui(raw, |ui| {
            eframe::App::logic(app, ui.ctx(), &mut frame);
            eframe::App::ui(app, ui, &mut frame)
        });
        out.textures_delta.clear();
        out.viewport_output
            .values()
            .flat_map(|v| v.commands.iter())
            .filter_map(|c| {
                if let ViewportCommand::MinInnerSize(size) = c {
                    Some(*size)
                } else {
                    None
                }
            })
            .collect()
    }

    #[test]
    fn the_window_gives_its_minimum_again_after_a_scale_change() {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = CasparApp::new(
            &cc,
            Options {
                config: Some(Config::schema_defaults()),
                database: Some(caspar_core::client::DatabaseSource::Memory),
                ..Default::default()
            },
        );
        let first: Vec<_> = (0..3)
            .flat_map(|_| min_size_commands(&ctx, &mut app, 1.0))
            .collect();
        assert_eq!(first.len(), 1, "given once at the start: {first:?}");
        let steady: Vec<_> = (0..3)
            .flat_map(|_| min_size_commands(&ctx, &mut app, 1.0))
            .collect();
        assert!(steady.is_empty(), "not given again each frame: {steady:?}");
        let rescaled: Vec<_> = (0..3)
            .flat_map(|_| min_size_commands(&ctx, &mut app, 2.0))
            .collect();
        assert!(
            !rescaled.is_empty(),
            "given again after the scale changed to 200 %"
        );
        assert_eq!(rescaled.last(), first.last(), "same size in points");
        let after: Vec<_> = (0..3)
            .flat_map(|_| min_size_commands(&ctx, &mut app, 2.0))
            .collect();
        assert!(after.is_empty(), "once per scale change: {after:?}");
    }
}

#[cfg(test)]
mod min_size_tests {
    use super::*;

    // difference: ui/window-fits-screen-below-layout-minimum
    #[test]
    fn the_minimum_never_outgrows_the_work_area() {
        // The default layout's C++ minimum on a 1366x768 Windows laptop at
        // 100 %: a 728 px work area, less 16x39 of borders and title bar.
        let min = egui::vec2(685.0, 762.0);
        let room = egui::vec2(1366.0 - 16.0, 728.0 - 39.0);
        assert_eq!(fitting_min_size(min, Some(room)), egui::vec2(685.0, 689.0));
        assert_eq!(
            fitting_min_size(min, Some(egui::vec2(512.0, 258.0))),
            egui::vec2(512.0, 258.0)
        );
        // Work area not known yet, or big enough: the layout's own.
        assert_eq!(fitting_min_size(min, None), min);
        assert_eq!(fitting_min_size(min, Some(egui::vec2(1904.0, 1001.0))), min);
    }
}
