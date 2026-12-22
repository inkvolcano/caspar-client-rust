//! The Help menu and the server tools behind the Server Status panel:
//! `MainWindow::showHelpDialog`, `showWhatsNewDialog`, `showUpdateDialog`,
//! `showLogViewer`, `collectBugReport` and `showAboutDialog`, and the
//! `ServerDownloadDialog`, `ServerProcessControl` and `ServerReleaseWatcher`
//! the Server Status panel reaches.
//!
//! | Command | Original | Here |
//! |---|---|---|
//! | View Help (Ctrl+H) | `HelpDialog`; the action is disabled | [`info_dialogs::help_ui`]; still disabled in the menu |
//! | What's New... | `WhatsNewDialog` over `:/CHANGES.html` | [`WhatsNewDialog`] over `docs/user/CHANGES.html`, built in |
//! | Check for Updates... | `UpdateDialog` | [`UpdateDialog`]; Install and Put Back quit the window for the script |
//! | Show Log... | `LogViewerDialog`, one at a time | [`LogViewer`] on today's `Client_*.log` |
//! | Collect a Bug Report... | `BugReport::collect` + a message box | [`BugReportDialog`]; Windows only in the menu, as there |
//! | About CasparCG Client... | `AboutDialog` | [`info_dialogs::about_ui`] |
//! | Server Status > Download Server Build... | `ServerDownloadDialog::openFor`: one window, raised on a second ask | [`ServerDownloadDialog`], one window for any server, raised on a second ask |
//! | Server Status start/stop/restart | `ServerProcessControl` | [`SystemProcesses`] over `caspar_updater::process_control` |
//! | Server Status "newer release" mark | `ServerReleaseWatcher` | [`ServerReleaseWatcher`] on the client's runtime |
//!
//! Settings > Check for Updates... opens the same update window
//! ([`Help::open_update`]).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use caspar_common::os_window::OsWindow;
use caspar_db::Database;
use caspar_panel_settings::host::SettingsBackend;
use caspar_panel_settings::info_dialogs::{self, BuildInfo, WhatsNewDialog};
use caspar_panel_settings::mock::MemoryBackend;
use caspar_panel_status::log_viewer::{LogViewer, LogViewerHost};
use caspar_panel_status::server_status::ProcessControl;
use caspar_updater::bug_report::BugReportEnv;
use caspar_updater::client_update::{ClientUpdater, UpdaterEnv};
use caspar_updater::host::{ClientFacts, DeviceModel, Devices, Settings};
use caspar_updater::http::{Http, ReqwestHttp};
use caspar_updater::process_control::Running;
use caspar_updater::process_control::{self as pc, Processes};
use caspar_updater::release_watcher::ServerReleaseWatcher;
use caspar_updater::server_download::ServerDownload;
use caspar_updater::ui::{Action, BugReportDialog, ServerDownloadDialog, UpdateDialog};
use eframe::egui;

use crate::host::server_config::{ServerConfigWindow, ShellServerHost};
use crate::menu::Command;
use crate::services::Services;
use crate::settings_host::DbBackend;
use crate::shell::{version, Shell};

/// The commands this module runs.
/// About is the shell's own ([`Effect::ShowAbout`](crate::shell::Effect))
/// and opens [`Help::about`].
pub const COMMANDS: [Command; 5] = [
    Command::ViewHelp,
    Command::WhatsNew,
    Command::CheckForUpdates,
    Command::ShowLog,
    Command::CollectBugReport,
];

/// What `CHANGES.html` the What's New window shows: the fork's change list,
/// built in as the original's Qt resource is.
pub const CHANGES_HTML: &str = include_str!("../../../../docs/user/CHANGES.html");

/// What the window has to do after [`Help::ui`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing.
    None,
    /// An updater or restore script waits for this process to end.
    Quit,
}

/// The Help menu's windows and the server tools, open or not.
pub struct Help {
    /// Only when the client has no runtime of its own (no database).
    _runtime: Option<tokio::runtime::Runtime>,
    handle: tokio::runtime::Handle,
    http: Arc<dyn Http>,
    settings: Arc<dyn Settings>,
    devices: Arc<dyn Devices>,
    facts: Arc<dyn ClientFacts>,
    backend: Box<dyn SettingsBackend>,
    home: PathBuf,
    watcher: Arc<ServerReleaseWatcher>,
    /// The What's New window (`HideWhatsNew` is read when it opens).
    pub whats_new: Option<WhatsNewDialog>,
    /// Help > View Help is open.
    pub view_help: bool,
    /// Help > About is open.
    pub about: bool,
    /// The theme in use, for the About box's `#labelApplicationVersion`.
    pub theme: crate::theme::Theme,
    /// Check for Updates, when open.
    pub update: Option<UpdateDialog>,
    /// The log viewer, when open.
    pub log: Option<LogViewer>,
    /// The bug report window, when open.
    pub bug_report: Option<BugReportDialog>,
    /// Download CasparCG Server: one window, whichever server it is for
    /// (`ServerDownloadDialog::openFor` keeps one).
    pub server_downloads: Vec<ServerDownloadDialog>,
    /// Server download's "Install Into" folder dialog while it is up, for
    /// the server named: asked of [`crate::picker`] every frame, so the
    /// window keeps playing behind it.
    install_into: Option<(String, crate::picker::Request)>,
    /// An open window asked for again: raised and activated next frame, as
    /// `openFor` calls `raise()` and `activateWindow()` (item 428).
    raise: Option<egui::Id>,
    /// Server Config: one window, whichever server it is for.
    pub server_config: Option<ServerConfigWindow>,
}

impl Help {
    /// The real client when `services` is there (its database, servers and
    /// runtime), otherwise settings in memory and no servers.
    pub fn new(services: Option<&Services>) -> Self {
        let home = caspar_core::client::home_dir();
        let (runtime, handle) = match services.and_then(|s| s.core.handle()) {
            Some(handle) => (None, handle),
            None => {
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(1)
                    .thread_name("help")
                    .enable_all()
                    .build()
                    .expect("a tokio runtime for the Help menu");
                let handle = runtime.handle().clone();
                (Some(runtime), handle)
            }
        };
        let http: Arc<dyn Http> = Arc::new(ReqwestHttp::new());
        let (settings, devices, backend): (
            Arc<dyn Settings>,
            Arc<dyn Devices>,
            Box<dyn SettingsBackend>,
        ) = match services {
            Some(services) => {
                let database = services.core.database.clone();
                (
                    Arc::new(DbSettings(database.clone())),
                    Arc::new(CoreDevices {
                        database: database.clone(),
                        servers: services.core.devices.clone(),
                        handle: handle.clone(),
                    }),
                    Box::new(DbBackend::new(database)),
                )
            }
            None => (
                Arc::new(MemorySettings::default()),
                Arc::new(NoDevices),
                Box::new(MemoryBackend::new()),
            ),
        };
        let relay = services.map(|s| s.relay().client().clone());
        let facts: Arc<dyn ClientFacts> = Arc::new(SettingsFacts(settings.clone(), relay));
        let watcher = ServerReleaseWatcher::new(settings.clone(), http.clone());
        if services.is_some() {
            // `MainWindow` starts the watcher with the window; it waits a
            // minute before its first look.
            let _guard = handle.enter();
            watcher.start();
        }
        Help {
            _runtime: runtime,
            handle,
            http,
            settings,
            devices,
            facts,
            backend,
            home,
            watcher,
            whats_new: None,
            view_help: false,
            about: false,
            theme: crate::theme::Theme::Flat,
            update: None,
            log: None,
            bug_report: None,
            server_downloads: Vec::new(),
            install_into: None,
            server_config: None,
            raise: None,
        }
    }

    /// Whether any of these windows is open, so the main window's shortcuts
    /// stand aside as they do for a modal Qt dialog.
    pub fn any_open(&self) -> bool {
        self.whats_new.is_some()
            || self.view_help
            || self.about
            || self.update.is_some()
            || self.bug_report.is_some()
            || !self.server_downloads.is_empty()
            || self.server_config.is_some()
    }

    /// Whether one of the windows the original `exec()`s is open (all but
    /// Server Download and Server Config, which it only `show()`s, so the
    /// main window keeps its focus and keys beside them).
    pub fn modal_open(&self) -> bool {
        self.whats_new.is_some()
            || self.view_help
            || self.about
            || self.update.is_some()
            || self.bug_report.is_some()
    }

    /// `ServerReleaseWatcher::latestStable`: "2.5.1", or `None` until a
    /// check found one.
    pub fn latest_stable_release(&self) -> Option<String> {
        Some(self.watcher.latest_stable()).filter(|v| !v.is_empty())
    }

    /// `ServerProcessControl::serverExecutableFor` of the server's
    /// configured path; `None` when it has none.
    pub fn server_executable(&self, server: &str) -> Option<String> {
        let device = self.devices.by_name(server)?;
        Some(pc::server_executable_for(&device.server_path)).filter(|e| !e.is_empty())
    }

    /// `UpdateDialog`: one window; asking again keeps the one open.
    pub fn open_update(&mut self) {
        if self.update.is_some() {
            return;
        }
        let env = UpdaterEnv::current(updater_version());
        let updater = ClientUpdater::new(env, self.settings.clone(), self.http.clone());
        let _guard = self.handle.enter();
        self.update = Some(UpdateDialog::new(updater, self.handle.clone()));
    }

    /// `ServerDownloadDialog::openFor(deviceName)`: one window at a time;
    /// while it is open, asking again (for any server) brings it to the
    /// front.
    pub fn open_server_download(&mut self, server: &str) {
        if let Some(open) = self.server_downloads.first() {
            self.raise = Some(download_window_id(&open.download.device_name));
            return;
        }
        let download = ServerDownload::new(
            server,
            self.settings.clone(),
            self.devices.clone(),
            self.http.clone(),
        );
        let _guard = self.handle.enter();
        self.server_downloads.push(ServerDownloadDialog::new(
            download,
            self.handle.clone(),
            Arc::new(pc::System),
        ));
    }

    /// `ServerConfigDialog::openFor(deviceName)`: one window at a time; while
    /// it is open, asking again (for any server) brings it to the front.
    pub fn open_server_config(&mut self, server: &str) {
        if let Some(window) = self.server_config.as_mut() {
            window.raise();
            return;
        }
        let host = ShellServerHost::new(Arc::new(pc::System), self.handle.clone());
        self.server_config = Some(ServerConfigWindow::open(
            server,
            self.devices.as_ref(),
            host,
        ));
    }

    /// `WhatsNewDialog::showOnStartupIfEnabled`: unless the operator ticked
    /// "Don't show on startup".
    pub fn whats_new_on_startup(&mut self) {
        if WhatsNewDialog::show_on_startup(self.backend.as_ref()) {
            self.open_whats_new();
        }
    }

    fn open_whats_new(&mut self) {
        self.whats_new = Some(WhatsNewDialog::new(
            self.backend.as_ref(),
            Some(CHANGES_HTML),
        ));
    }

    fn open_log(&mut self) {
        match self.log.as_mut() {
            // One viewer: asking again brings it back to the front.
            Some(log) => {
                log.open = true;
                self.raise = Some(caspar_panel_status::log_viewer::window_id());
            }
            None => {
                self.log = Some(LogViewer::new(
                    caspar_log::file::log_folder(&self.home),
                    chrono::Local::now().date_naive(),
                ))
            }
        }
    }

    fn collect_bug_report(&mut self, ctx: &egui::Context) {
        if self.bug_report.is_some() {
            return;
        }
        // ~/.CasparCG/Client, as the original: `--dbmemory` and a database
        // elsewhere are not copied into the report.
        self.bug_report = Some(BugReportDialog::start(
            BugReportEnv::current(),
            version_line(),
            self.devices.clone(),
            self.facts.clone(),
            ctx,
        ));
    }

    /// Draws every open window. Called once a frame.
    pub fn ui(&mut self, ctx: &egui::Context) -> Outcome {
        let mut outcome = Outcome::None;
        if self.view_help {
            let mut open = true;
            let mut ok = false;
            let r = OsWindow::new("Help")
                .behaviour(&caspar_common::dialog_behaviour::HELP)
                .show(ctx, |ui| ok = info_dialogs::help_ui(ui));
            open &= !r.close_requested;
            self.view_help = open && !ok;
        }
        if self.about {
            let mut open = true;
            let mut ok = false;
            let info = about_info();
            let about_style = self.theme.about_style(ctx);
            let r = OsWindow::new(info_dialogs::ABOUT_TITLE)
                .behaviour(&caspar_common::dialog_behaviour::ABOUT)
                .margin(0)
                .show(ctx, |ui| {
                    ok = info_dialogs::about_ui(ui, &info, about_style)
                });
            open &= !r.close_requested;
            self.about = open && !ok;
        }
        if let Some(dialog) = self.whats_new.as_mut() {
            let mut open = true;
            let mut ok = false;
            let backend = self.backend.as_mut();
            let r = OsWindow::new("What's New")
                .behaviour(&caspar_common::dialog_behaviour::WHATS_NEW)
                .esc_rejects(true)
                // The dialog lays out its own 11 px margins (Qt's).
                .margin(0)
                .show(ctx, |ui| ok = dialog.ui(ui, backend));
            open &= !r.close_requested;
            // The title bar's close is Qt's reject: the tick is not saved.
            if !open || ok {
                self.whats_new = None;
            }
        }
        if let Some(dialog) = self.update.as_mut() {
            let mut action = Action::None;
            let r = OsWindow::new(UpdateDialog::title())
                // `setMinimumWidth(600)`, as tall as its layout (it grows
                // when the release notes appear).
                .behaviour(&caspar_common::dialog_behaviour::UPDATE)
                .fit_content(true)
                .show(ctx, |ui| action = dialog.ui(ui));
            // The title bar's close is the dialog's reject, as its Close:
            // dropping the dialog stops a download in progress.
            if r.close_requested && action == Action::None {
                action = Action::Close;
            }
            match action {
                Action::None => {}
                Action::Close => self.update = None,
                Action::QuitForScript => outcome = Outcome::Quit,
            }
        }
        if let Some(log) = self.log.as_mut() {
            if log.open {
                log.show(ctx, &mut LogHost);
            }
        }
        if let Some((spec, folder)) = self.bug_report.as_ref().and_then(|d| d.message()) {
            // BugReport::show: a QMessageBox, Open Folder and Close.
            if let Some(answer) =
                caspar_common::dialog::message_box(ctx, egui::Id::unique("bug-report-box"), || spec)
            {
                if answer.role == caspar_common::button_box::ButtonRole::Action {
                    caspar_updater::platform::open_folder(&folder);
                }
                self.bug_report = None;
            }
        } else if let Some(dialog) = self.bug_report.as_mut() {
            // Collecting (the C++ blocks its window meanwhile).
            let mut action = Action::None;
            let r = OsWindow::new("Bug Report")
                .default_size([520.0, 300.0])
                .resizable(false)
                .modal(true)
                .keep_on_close(true)
                .show(ctx, |ui| action = dialog.ui(ui));
            // While collecting the close does nothing (the C++ blocks it);
            // the result box's close is its Close / OK.
            if r.close_requested && dialog.answered() {
                action = Action::Close;
            }
            if action == Action::Close {
                self.bug_report = None;
            }
        }
        let mut closed = Vec::new();
        for (index, dialog) in self.server_downloads.iter_mut().enumerate() {
            let mut action = Action::None;
            let close = OsWindow::new(dialog.title())
                .id(download_window_id(&dialog.download.device_name))
                .behaviour(&caspar_common::dialog_behaviour::SERVER_DOWNLOAD)
                .keep_on_close(true)
                .show(ctx, |ui| action = dialog.ui(ui))
                .close_requested;
            if close && action == Action::None {
                action = dialog.reject();
            }
            if let Some(start) = dialog.take_choose_parent() {
                // `QFileDialog::getExistingDirectory(this, "Install Into",
                // editParent->text())`, without stopping the window.
                let request =
                    crate::picker::Request::folder(caspar_updater::ui::INSTALL_INTO_TITLE)
                        .directory(start);
                self.install_into = Some((dialog.download.device_name.clone(), request));
            }
            if let Some((server, request)) = &self.install_into {
                if *server == dialog.download.device_name {
                    if let std::task::Poll::Ready(answer) = crate::picker::ask(request) {
                        if let Some(folder) = answer {
                            dialog.set_parent_folder(&folder.display().to_string());
                        }
                        self.install_into = None;
                    }
                }
            }
            match action {
                Action::None => {}
                Action::Close => closed.push(index),
                Action::QuitForScript => outcome = Outcome::Quit,
            }
        }
        for index in closed.into_iter().rev() {
            let gone = self.server_downloads.remove(index);
            // Its folder dialog's answer, if one is still coming, is nobody's.
            if self
                .install_into
                .as_ref()
                .is_some_and(|(server, _)| *server == gone.download.device_name)
            {
                self.install_into = None;
            }
        }
        if let Some(window) = self.server_config.as_mut() {
            if window.ui(ctx, self.devices.as_ref()) {
                self.server_config = None;
            }
        }
        if let Some(id) = self.raise.take() {
            caspar_common::attention::raise_window(ctx, id);
            // The dialog is a window of its own: bring that one forward.
            ctx.send_viewport_cmd_to(
                caspar_common::os_window::viewport_id(id),
                egui::ViewportCommand::Focus,
            );
        }
        outcome
    }
}

fn download_window_id(server: &str) -> egui::Id {
    egui::Id::unique(("server-download", server))
}

/// Runs `command` if it is one of [`COMMANDS`] and takes it off
/// `shell.queued`. Returns whether it ran.
pub fn run(command: Command, shell: &mut Shell, help: &mut Help, ctx: &egui::Context) -> bool {
    if !COMMANDS.contains(&command) {
        return false;
    }
    if shell.queued.last() == Some(&command) {
        shell.queued.pop();
    }
    match command {
        Command::ViewHelp => help.view_help = true,
        Command::WhatsNew => help.open_whats_new(),
        Command::CheckForUpdates => help.open_update(),
        Command::ShowLog => help.open_log(),
        Command::CollectBugReport => help.collect_bug_report(ctx),
        _ => unreachable!("COMMANDS lists every command handled above"),
    }
    true
}

/// `MAJOR_VERSION`, `MINOR_VERSION`, `REVISION_VERSION`, `DEV_BUILD_ID`.
pub fn updater_version() -> (i32, i32, i32, i32) {
    (
        version::MAJOR as i32,
        version::MINOR as i32,
        version::REVISION as i32,
        version::DEV_BUILD_ID.parse().unwrap_or(0),
    )
}

/// The first line of the bug report's about.txt (`MainWindow::collectBugReport`):
/// `"CasparCG Client 2.3.1 build 323 (<commit>)"`.
pub fn version_line() -> String {
    format!(
        "CasparCG Client {}.{}.{} build {} ({})",
        version::MAJOR,
        version::MINOR,
        version::REVISION,
        version::DEV_BUILD_ID,
        version::BUILD_VERSION
    )
}

/// What the About box shows: the version, and the commit and its date
/// (`BUILD_VERSION`, `BUILD_TIMESTAMP`) as the C++ About box does.
pub fn about_info() -> BuildInfo {
    let mut info = BuildInfo::current(
        version::MAJOR,
        version::MINOR,
        version::REVISION,
        version::DATABASE_VERSION,
    );
    info.build_timestamp = version::BUILD_TIMESTAMP.to_string();
    info.build_revision = version::BUILD_VERSION.to_string();
    info
}

struct LogHost;

impl LogViewerHost for LogHost {
    fn now_ms(&self) -> i64 {
        chrono::Utc::now().timestamp_millis()
    }
    fn today(&self) -> chrono::NaiveDate {
        // The log file is named by the local day (`QDate::currentDate`).
        chrono::Local::now().date_naive()
    }
    fn open_folder(&mut self, folder: &Path) {
        caspar_updater::platform::open_folder(&folder.display().to_string());
    }
}

// ── The updater's view of the client ──────────────────────────

/// The Configuration table.
pub struct DbSettings(pub Arc<Database>);

impl Settings for DbSettings {
    fn get(&self, name: &str) -> String {
        self.0.get_configuration_by_name(name).value
    }
    fn set(&self, name: &str, value: &str) {
        self.0
            .update_configuration(&caspar_db::ConfigurationModel::new(0, name, value));
    }
}

/// Settings without a database (the examples).
#[derive(Default)]
pub struct MemorySettings(Mutex<HashMap<String, String>>);

impl Settings for MemorySettings {
    fn get(&self, name: &str) -> String {
        self.0
            .lock()
            .unwrap()
            .get(name)
            .cloned()
            .unwrap_or_default()
    }
    fn set(&self, name: &str, value: &str) {
        self.0
            .lock()
            .unwrap()
            .insert(name.to_string(), value.to_string());
    }
}

/// The Device table and the device manager.
pub struct CoreDevices {
    /// The database.
    pub database: Arc<Database>,
    /// The server connections.
    pub servers: caspar_core::DeviceManager,
    /// Where background work runs.
    pub handle: tokio::runtime::Handle,
}

impl Devices for CoreDevices {
    fn all(&self) -> Vec<DeviceModel> {
        self.database.get_devices()
    }
    fn by_name(&self, name: &str) -> Option<DeviceModel> {
        let model = self.database.get_device_by_name(name);
        (!model.name.is_empty()).then_some(model)
    }
    fn set_server_path(&self, name: &str, path: &str) {
        let mut model = self.database.get_device_by_name(name);
        if model.name.is_empty() {
            return;
        }
        model.server_path = path.to_string();
        self.database.update_device(&model);
        let _guard = self.handle.enter();
        self.servers.refresh();
    }
    fn connect_if_disconnected(&self, name: &str) {
        if let Some(device) = self.servers.device_by_name(name) {
            if !device.is_connected() {
                let _guard = self.handle.enter();
                device.connect_device();
            }
        }
    }
}

/// No servers (no database).
pub struct NoDevices;

impl Devices for NoDevices {
    fn all(&self) -> Vec<DeviceModel> {
        Vec::new()
    }
    fn set_server_path(&self, _: &str, _: &str) {}
    fn connect_if_disconnected(&self, _: &str) {}
}

/// What the bug report says about the client, read from the settings the
/// owning parts read, and the running relay client's last poll (when the
/// window has one).
pub struct SettingsFacts(
    pub Arc<dyn Settings>,
    pub Option<caspar_sheets::relay::RelayClient>,
);

/// The updater's settings as the relay's, for `RelayClient`'s readers.
struct RelaySettings<'a>(&'a dyn Settings);

impl caspar_sheets::Settings for RelaySettings<'_> {
    fn get(&self, name: &str) -> String {
        self.0.get(name)
    }
    fn set(&self, name: &str, value: &str) {
        self.0.set(name, value)
    }
    fn devices(&self) -> Vec<caspar_sheets::Device> {
        Vec::new()
    }
}

impl SettingsFacts {
    fn on(&self, name: &str) -> bool {
        self.0.get(name) == "true"
    }
}

impl ClientFacts for SettingsFacts {
    fn preview_legacy(&self) -> bool {
        self.on("PreviewLegacyMode")
    }
    fn preview_stills_from_file(&self) -> bool {
        self.on("PreviewShowStills")
    }
    fn preview_movies(&self) -> bool {
        self.on("PreviewShowMovies")
    }
    fn preview_templates(&self) -> bool {
        self.on("PreviewTemplates")
    }
    fn preview_audio_meters(&self) -> bool {
        self.on("PreviewAudioMeters")
    }
    fn preview_autoplay(&self) -> bool {
        self.on("PreviewAutoPlayVideo")
    }
    fn ograf_enabled(&self) -> bool {
        self.on("OgrafEnabled")
    }
    fn relay_enabled(&self) -> bool {
        caspar_sheets::relay::is_enabled(&RelaySettings(&*self.0))
    }
    fn relay_url(&self) -> String {
        caspar_sheets::relay::url(&RelaySettings(&*self.0))
    }
    fn relay_source_label(&self) -> String {
        caspar_sheets::relay::source_label(&RelaySettings(&*self.0))
    }
    fn relay_pack_filter(&self) -> Vec<String> {
        caspar_sheets::relay::pack_filter(&RelaySettings(&*self.0))
    }
    /// `RelayClient::getInstance().lastSummary()`: empty before a poll.
    fn relay_last_summary(&self) -> String {
        self.1
            .as_ref()
            .map(caspar_sheets::relay::RelayClient::last_summary)
            .unwrap_or_default()
    }
    fn template_push_enabled(&self) -> bool {
        self.on("TemplatePushEnabled")
    }
    fn is_master(&self) -> bool {
        self.on("RelayMaster")
    }
    fn toolkit_version(&self) -> String {
        "egui 0.38".to_string()
    }
}

// ── Server Status's process control ──────────────────────────

/// `ServerProcessControl` on this machine, for the Server Status panel.
/// Finding and stopping work on Windows only, as in the original.
pub struct SystemProcesses;

impl ProcessControl for SystemProcesses {
    fn supported(&self) -> bool {
        pc::supported()
    }
    fn scanner_path_for(&self, server_executable: &str) -> String {
        pc::scanner_path_for(server_executable)
    }
    fn running_named(&self, file_name: &str) -> Vec<Running> {
        pc::running_named(file_name)
    }
    fn running_from(&self, executable: &str) -> Vec<u32> {
        pc::running_from(executable)
    }
    fn same_path(&self, left: &str, right: &str) -> bool {
        pc::same_path(left, right)
    }
    fn is_file(&self, path: &str) -> bool {
        pc::System.is_file(path)
    }
    fn is_running(&self, pid: u32) -> bool {
        pc::is_running(pid)
    }
    fn terminate(&self, pid: u32) -> bool {
        pc::terminate(pid)
    }
    fn start_detached(&self, executable: &str) -> bool {
        pc::start_detached(executable, &[])
    }
    fn native_separators(&self, path: &str) -> String {
        caspar_updater::platform::to_native_separators(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The About box drawn as the window draws it: the theme's fonts and
    /// style. Returns every text shape: its text, top left and row count.
    fn about_texts(theme: crate::theme::Theme) -> Vec<(String, egui::Pos2, usize)> {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::theme::fonts());
        crate::theme::apply(&ctx, theme, 12.0);
        let mut texts = Vec::new();
        for _ in 0..2 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let style = theme.about_style(ui.ctx());
                let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(541.0, 278.0));
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                info_dialogs::about_ui(&mut child, &about_info(), style);
            });
            out.textures_delta.clear();
            texts = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => {
                        Some((t.galley.text().to_string(), t.pos, t.galley.rows.len()))
                    }
                    _ => None,
                })
                .collect();
        }
        texts
    }

    // Item 404: the licence label wraps where Qt's does (three lines, the
    // empty paragraph, two lines) at 17 px a line, from (233, 119).
    #[test]
    fn the_about_licence_wraps_like_the_cpp_label() {
        let texts = about_texts(crate::theme::Theme::Flat);
        let (_, pos, rows) = texts
            .iter()
            .find(|(t, _, _)| t.starts_with("CasparCG Client is distributed"))
            .expect("licence");
        assert_eq!(*rows, 6, "{texts:?}");
        assert_eq!(*pos, egui::pos2(233.0, 119.0));
    }

    // `#labelApplicationVersion { font-size }`: 14 px in Flat on Linux,
    // 13 px in the themes' Extended.css.
    #[test]
    fn the_about_version_line_takes_the_themes_size() {
        let flat = crate::theme::Theme::Flat.stylesheet_for("Linux");
        assert_eq!(flat.px("#labelApplicationVersion", "font-size"), Some(14.0));
        let curve = crate::theme::Theme::Curve.stylesheet_for("Windows");
        assert_eq!(
            curve.px("#labelApplicationVersion", "font-size"),
            Some(13.0)
        );
    }

    /// The tag a release of this build gets (release.yml checks it), the
    /// last C++ build's tag, and what each client makes of the other.
    #[test]
    fn the_updater_orders_cpp_and_rust_builds_both_ways() {
        use caspar_common::client_release::{self as cr, Direction};
        let (major, minor, revision, build) = updater_version();
        let rust = cr::parse(&format!("v{major}.{minor}.{revision}-{build}"));
        let cpp = cr::parse(&format!("v2.3.1-{}", version::LAST_CPP_BUILD));
        // A C++ venue is offered this build as an update...
        assert_eq!(cr::direction_of(&rust, &cpp), Direction::Upgrade);
        // ...and once on it, sees the C++ build as a rollback.
        assert_eq!(cr::direction_of(&cpp, &rust), Direction::Rollback);
        // The running version the updater reads parses to the same build.
        let running = cr::parse(&format!("{major}.{minor}.{revision} build {build}"));
        assert_eq!(cr::direction_of(&rust, &running), Direction::Same);
    }

    #[test]
    fn version_matches_the_title() {
        let build = version::DEV_BUILD_ID;
        assert_eq!(updater_version(), (2, 3, 1, build.parse().unwrap()));
        assert_eq!(
            version_line(),
            format!(
                "CasparCG Client 2.3.1 build {build} ({})",
                version::BUILD_VERSION
            )
        );
        let about = about_info().lines();
        assert_eq!(about[0], "CasparCG Client 2.3.1");
        assert_eq!(about[2], format!("Built on {}", version::BUILD_TIMESTAMP));
        assert_eq!(
            about[3],
            format!("From revision {}", version::BUILD_VERSION)
        );
    }

    /// `LogViewerDialog::openFor` / `ServerConfigDialog::openFor` on an open
    /// window: `raise()` + `activateWindow()` (item 428).
    #[test]
    fn asking_again_raises_the_open_window() {
        let ctx = egui::Context::default();
        let mut help = Help::new(None);
        let frame = |help: &mut Help| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                help.ui(ui.ctx());
            });
            out.textures_delta.clear();
        };
        let top = || ctx.memory(|m| m.areas().top_layer_id(egui::Order::Middle));
        let log = egui::LayerId::new(
            egui::Order::Middle,
            caspar_panel_status::log_viewer::window_id(),
        );
        help.open_log();
        frame(&mut help);
        frame(&mut help);
        assert_eq!(top(), Some(log));
        help.open_server_config("Studio A");
        frame(&mut help);
        frame(&mut help);
        assert_ne!(top(), Some(log), "Server Config opened over it");
        help.open_log();
        frame(&mut help);
        assert_eq!(top(), Some(log), "Show Log... again raises the viewer");
        help.open_server_config("Studio B");
        frame(&mut help);
        assert_ne!(top(), Some(log), "Server Config... again raises it");
        assert_eq!(
            help.server_config.as_ref().unwrap().dialog.device_name,
            "Studio A"
        );
    }

    // difference: ui/what-s-new-reads-change-list
    #[test]
    fn changes_html_is_built_in_and_shown() {
        let dialog = WhatsNewDialog::new(&MemoryBackend::new(), Some(CHANGES_HTML));
        assert!(
            dialog.doc.blocks.len() > 3,
            "CHANGES.html gave {:?}",
            dialog.doc.blocks
        );
    }

    // difference: ui/bug-report-s-about-txt-reads
    #[test]
    fn facts_read_the_settings() {
        let settings: Arc<dyn Settings> = Arc::new(MemorySettings::default());
        settings.set("PreviewLegacyMode", "true");
        settings.set("RelayPacks", "news, sport,,");
        settings.set("RelayUrl", " https://relay.example/ ");
        let facts = SettingsFacts(settings.clone(), None);
        assert!(facts.preview_legacy());
        assert!(!facts.preview_movies());
        assert_eq!(facts.relay_pack_filter(), ["news", "sport"]);
        assert_eq!(facts.relay_url(), "https://relay.example/");
        assert_eq!(facts.relay_source_label(), "https://relay.example/");
        assert_eq!(facts.relay_last_summary(), "");
        settings.set("RelayUrl", "GitHub:owner/repo@main");
        assert_eq!(facts.relay_source_label(), "github.com/owner/repo (main)");
        assert!(facts.toolkit_version().starts_with("egui "));
    }

    #[test]
    fn processes_match_the_updater() {
        let control = SystemProcesses;
        assert_eq!(control.supported(), cfg!(windows));
        assert!(control.same_path("C:/CasparCG/casparcg.exe", "c:/casparcg/CASPARCG.EXE."));
        assert!(control.scanner_path_for("").is_empty());
        assert!(control.running_from("").is_empty());
    }

    #[test]
    fn commands_open_their_windows_once() {
        let ctx = egui::Context::default();
        let mut shell = Shell::new(crate::config::Config::schema_defaults(), false);
        let mut help = Help::new(None);
        assert!(!help.any_open());
        for command in [Command::WhatsNew, Command::ViewHelp] {
            shell.queued.push(command);
            assert!(run(command, &mut shell, &mut help, &ctx));
            assert!(shell.queued.is_empty());
        }
        assert!(help.whats_new.is_some() && help.view_help);
        assert!(!run(Command::About, &mut shell, &mut help, &ctx));
        assert!(!run(Command::Save, &mut shell, &mut help, &ctx));

        assert!(run(Command::CheckForUpdates, &mut shell, &mut help, &ctx));
        assert!(help.update.is_some());

        help.open_server_download("Studio A");
        help.open_server_download("Studio A");
        // One window, as `ServerDownloadDialog::openFor` keeps: another
        // server raises the one open (item 428).
        help.open_server_download("Studio B");
        assert_eq!(help.server_downloads.len(), 1);
        assert_eq!(help.raise, Some(download_window_id("Studio A")));
        assert_eq!(
            help.server_downloads[0].title(),
            "Download CasparCG Server - Studio A"
        );
        assert!(help.server_executable("Studio A").is_none());
        assert!(help.latest_stable_release().is_none());

        // No server folder set: the window opens on no file and says so.
        help.open_server_config("Studio A");
        help.open_server_config("Studio B");
        let window = help.server_config.as_ref().unwrap();
        assert_eq!(window.dialog.device_name, "Studio A");
        assert_eq!(window.dialog.file_label, "No file.");
        assert!(window.dialog.result.1);
        assert!(help.any_open());
    }

    // difference: ui/what-s-new-reads-change-list
    #[test]
    fn whats_new_on_startup_follows_the_tick() {
        let mut help = Help::new(None);
        help.whats_new_on_startup();
        assert!(help.whats_new.is_some());
        help.whats_new = None;
        help.backend.set_config("HideWhatsNew", "true");
        help.whats_new_on_startup();
        assert!(help.whats_new.is_none());
    }
}

#[cfg(test)]
mod tab_order_tests {
    use super::*;

    /// A network that never answers, so that the server builds stay "being
    /// listed", with Refresh List disabled, however fast the machine's own
    /// network refuses.
    struct Unanswered;

    impl Http for Unanswered {
        fn send(
            &self,
            _: caspar_updater::http::Request,
        ) -> futures_util::future::BoxFuture<'static, Result<caspar_updater::http::Response, String>>
        {
            Box::pin(std::future::pending())
        }
    }

    fn chain(help: &mut Help) -> Vec<String> {
        let ctx = egui::Context::default();
        caspar_common::focus::tab_chain(
            &ctx,
            |ui| {
                help.ui(ui.ctx());
            },
            20,
        )
    }

    /// The chains the C++ dialogs have (dialog_behaviour.golden). A label
    /// or text browser with links is one stop in Qt that Tab then walks link
    /// by link; here each link is a stop, which Tab walks the same way.
    #[test]
    fn help_menu_dialogs_tab_order_is_qts() {
        let ctx = egui::Context::default();
        let mut shell = Shell::new(crate::config::Config::schema_defaults(), false);
        let mut help = Help::new(None);
        help.http = Arc::new(Unanswered);
        help.view_help = true;
        assert_eq!(chain(&mut help).len(), 1);
        help.view_help = false;
        help.about = true;
        assert_eq!(chain(&mut help), ["LICENSE", "casparcg.com", "ndi.video"]);
        help.about = false;
        run(Command::WhatsNew, &mut shell, &mut help, &ctx);
        assert_eq!(&chain(&mut help)[..2], ["?", "OK"]);
        help.whats_new = None;
        help.open_update();
        assert_eq!(chain(&mut help), ["Check Now", "Close"]);
        help.update = None;
        help.open_server_download("Studio A");
        // The builds tree has the focus on open (its label is not
        // reported then).
        assert_eq!(
            &chain(&mut help)[1..],
            [
                "Show pre-releases (release candidates and betas)",
                "Release notes",
                "?",
                "Choose...",
                "Point 'Studio A' at the new folder when it is installed",
                "Close"
            ]
        );
    }
}
