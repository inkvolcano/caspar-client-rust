//! The Sheets panel (`Widgets/SheetsPanelWidget` with its
//! `SheetsActionsDialog`, `caspar-sheets`) in the window, the sheet cache
//! the client hosts, and two menu commands:
//!
//! | Command | Original | Here |
//! |---|---|---|
//! | Other > Sheet Cache Bypass | `SheetCacheServer::setBypassing(checked)` | [`cache_server::set_bypassing`] on the client's settings |
//! | File > Export Run Sheet... | `RunSheet::exportPdf` on the active rundown, after `getSaveFileName` | [`export_run_sheet`] on the focused rundown tab |
//!
//! The panel's [`SheetsHost`] is [`ShellSheetsHost`]: template commands go
//! to the server by name through the device manager (`CG ADD/UPDATE/STOP`,
//! the text from `caspar_amcp::commands`), and the channel activity, as-run
//! and HTTP log lines it reports are queued and handed to the Activity and
//! HTTP Log panels once a frame ([`HostedSheets::pump`]), as the rundown's
//! own effects are.
//!
//! With a database the panel, the data resolver and the cache server run on
//! the client's settings and its tokio runtime. Without one (examples,
//! screenshots) the settings are in memory and nothing is fetched.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use caspar_amcp::commands;
use caspar_core::events::ChannelActivityEvent as ChannelActivity;
use caspar_core::DeviceManager;
use caspar_panel_rundown::model::{RundownItem, RundownTab};
use caspar_panel_rundown::timing;
use caspar_panel_rundown::RundownViewModel;
use caspar_panel_status::activity::ActivityPanel;
use caspar_panel_status::http_log::HttpLogPanel;
use caspar_panel_status::performance::SheetsKeyUsage;
use caspar_panel_status::server_status::{CacheStatus, RelayStatus};
use caspar_sheets::cache_server::{self, SheetCacheServer};
use caspar_sheets::panel::{SheetsHost, SheetsPanelModel};
use caspar_sheets::panel_ui::SheetsPanel;
use caspar_sheets::relay::{self, RelayClient};
use caspar_sheets::run_sheet::{self, Row, RunSheetSource};
use caspar_sheets::{InstallerPacks, Settings};
use eframe::egui;

use crate::hosted::HostedPanels;
use crate::menu::Command;
use crate::services::Services;
use crate::settings_services::sheets::SheetsServices;
use crate::shell::{Shell, StatusMessage};

/// The commands this module runs.
pub const COMMANDS: [Command; 2] = [Command::SheetCacheBypass, Command::ExportRunSheet];

/// The title of Export Run Sheet's file dialog and of its warning.
pub const EXPORT_TITLE: &str = "Export Run Sheet";

/// Export Run Sheet's file dialog filter (`QFileDialog::getSaveFileName`).
pub const EXPORT_FILTER: &str = "PDF (*.pdf)";

/// What the panel reported for the rest of the window, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum SheetsEffect {
    /// `EventManager::fireChannelActivityEvent`.
    ChannelActivity {
        /// Channel.
        channel: i32,
        /// Layer.
        layer: i32,
        /// Item label.
        label: String,
        /// Item type.
        kind: String,
        /// Whether it went on air.
        on_air: bool,
    },
    /// `EventManager::playoutAction`, for the as-run lines in the HTTP log.
    PlayoutAction {
        /// What was done.
        action: String,
        /// Item label.
        label: String,
        /// Server name.
        device: String,
        /// Channel.
        channel: i32,
        /// Layer.
        layer: i32,
    },
    /// `HttpResponseLog::logResponse`.
    Response {
        /// HTTP method.
        method: String,
        /// Request URL.
        url: String,
        /// Status code.
        status: i32,
        /// Response body.
        body: String,
    },
}

/// The window's side of [`SheetsHost`].
pub struct ShellSheetsHost {
    devices: Option<DeviceManager>,
    database: Option<Arc<caspar_db::Database>>,
    effects: Arc<Mutex<Vec<SheetsEffect>>>,
}

impl ShellSheetsHost {
    fn push(&self, effect: SheetsEffect) {
        self.effects
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(effect);
    }

    fn write(&self, device: &str, command: String) {
        if let Some(device) = self
            .devices
            .as_ref()
            .and_then(|devices| devices.device_by_name(device))
        {
            device.write(&command);
        }
    }
}

impl SheetsHost for ShellSheetsHost {
    fn device_connected(&self, device: &str) -> bool {
        self.devices
            .as_ref()
            .and_then(|devices| devices.device_by_name(device))
            .is_some_and(|device| device.is_connected())
    }

    fn play_template(
        &self,
        device: &str,
        channel: i32,
        layer: i32,
        flash_layer: i32,
        template: &str,
        data_xml: &str,
    ) {
        // CasparDevice::playTemplate(channel, layer, flashlayer, name, data).
        self.write(
            device,
            commands::play_template_data(channel, layer, flash_layer, template, data_xml),
        );
    }

    fn update_template(
        &self,
        device: &str,
        channel: i32,
        layer: i32,
        flash_layer: i32,
        data_xml: &str,
    ) {
        self.write(
            device,
            commands::update_template(channel, layer, flash_layer, data_xml),
        );
    }

    fn stop_template(&self, device: &str, channel: i32, layer: i32, flash_layer: i32) {
        self.write(device, commands::stop_template(channel, layer, flash_layer));
    }

    fn channel_activity(&self, channel: i32, layer: i32, label: &str, kind: &str, on_air: bool) {
        self.push(SheetsEffect::ChannelActivity {
            channel,
            layer,
            label: label.to_string(),
            kind: kind.to_string(),
            on_air,
        });
    }

    fn playout_action(&self, action: &str, label: &str, device: &str, channel: i32, layer: i32) {
        self.push(SheetsEffect::PlayoutAction {
            action: action.to_string(),
            label: label.to_string(),
            device: device.to_string(),
            channel,
            layer,
        });
    }

    fn log_response(&self, method: &str, url: &str, status: i32, body: &str) {
        self.push(SheetsEffect::Response {
            method: method.to_string(),
            url: url.to_string(),
            status,
            body: body.to_string(),
        });
    }

    fn template_names(&self) -> Vec<String> {
        self.database
            .as_ref()
            .map(|db| {
                db.get_library_template()
                    .into_iter()
                    .map(|t| t.name)
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// The Sheets panel and what runs behind it.
pub struct HostedSheets {
    /// The Sheets panel.
    pub panel: SheetsPanel,
    /// The client's settings (the database), or settings in memory.
    pub settings: Arc<dyn Settings>,
    effects: Arc<Mutex<Vec<SheetsEffect>>>,
    /// The cache server, project registry and resolver, shared with the
    /// Settings dialog (`crate::settings_services::sheets`).
    pub services: SheetsServices,
    /// `RelayClient`: template packs pulled from a relay or GitHub. Only
    /// with a runtime; its timer runs once [`HostedSheets::start_relay`]
    /// was called.
    relay: Option<RelayClient>,
    runtime: Option<tokio::runtime::Handle>,
    /// Export Run Sheet could not write: the warning's text, until closed.
    pub warning: Option<String>,
}

impl HostedSheets {
    /// The panel over the running client when there is one, otherwise over
    /// settings in memory with nothing fetched. As `Main.cpp`, the cache
    /// server and the relay's poll start here unless this is a safe start.
    pub fn new(services: Option<&Services>, safe_start: bool) -> Self {
        let effects = Arc::new(Mutex::new(Vec::new()));
        let (sheets, host) = match services {
            Some(services) => {
                let core = &services.core;
                let host = ShellSheetsHost {
                    devices: Some(core.devices.clone()),
                    database: Some(core.database.clone()),
                    effects: effects.clone(),
                };
                let sheets = services.sheets().clone();
                (sheets, host)
            }
            None => (
                SheetsServices::in_memory(),
                ShellSheetsHost {
                    devices: None,
                    database: None,
                    effects: effects.clone(),
                },
            ),
        };
        let mut hosted = Self::with(sheets, Arc::new(host), effects);
        // One relay client, as `RelayClient::getInstance()`: the one the
        // Settings dialog tests, checks and lists packs with.
        if let Some(services) = services {
            if hosted.relay.is_some() {
                hosted.relay = Some(services.relay().client().clone());
            }
        }
        if !safe_start {
            hosted.start_cache_server();
            hosted.start_relay();
        }
        hosted
    }

    fn with(
        sheets: SheetsServices,
        host: Arc<dyn SheetsHost>,
        effects: Arc<Mutex<Vec<SheetsEffect>>>,
    ) -> Self {
        let runtime = sheets.runtime();
        let settings = sheets.settings.clone();
        let relay = runtime.as_ref().map(|_| {
            let packs = Arc::new(InstallerPacks::new(settings.clone()));
            let relay = RelayClient::new(settings.clone(), packs);
            // MainWindow's constructor: `RelayClient::setClientVersion`.
            use crate::shell::version::{DEV_BUILD_ID, MAJOR, MINOR, REVISION};
            relay.set_client_version(&format!("{MAJOR}.{MINOR}.{REVISION}"), DEV_BUILD_ID);
            relay
        });
        let model = SheetsPanelModel::new(settings, sheets.resolver.clone(), host, runtime.clone());
        Self {
            panel: SheetsPanel::new(model),
            settings: sheets.settings.clone(),
            effects,
            services: sheets,
            relay,
            runtime,
            warning: None,
        }
    }

    /// `RelayClient::start`: (re)builds the poll timer on the settings as
    /// they are now; stops it when the relay is off. Nothing without a
    /// runtime.
    pub fn start_relay(&self) {
        if let (Some(relay), Some(runtime)) = (&self.relay, &self.runtime) {
            let _entered = runtime.enter();
            relay.start();
        }
    }

    /// What the Server Status panel's cache and relay rows read, as a handle
    /// that outlives this frame's borrow of the panels.
    pub fn status(&self) -> SheetStatus {
        SheetStatus {
            settings: self.settings.clone(),
            cache_server: self.services.server.clone(),
            relay: self.relay.clone(),
            runtime: self.runtime.clone(),
        }
    }

    /// Other > Sheet Cache Bypass is greyed while the cache is off, read as
    /// the menu opens (`otherMenu` `aboutToShow`).
    pub fn bypass_menu_enabled(&self) -> bool {
        cache_server::is_enabled(&*self.settings)
    }

    /// The resolver and runtime the Inspector's expected-row box reads through.
    pub fn inspector_link(&self) -> crate::host::inspector::SheetsLink {
        crate::host::inspector::SheetsLink {
            resolver: self.panel.model.resolver.clone(),
            runtime: self.runtime.clone(),
        }
    }

    /// The resolver, runtime and settings Check Before Going Live reads
    /// sheets through.
    pub fn ops_link(&self) -> crate::host::ops::OpsSheetsLink {
        crate::host::ops::OpsSheetsLink {
            link: self.inspector_link(),
            settings: self.settings.clone(),
        }
    }

    /// The Sheets projects the resolver reads (`SheetsProjectRegistry::getInstance()`),
    /// the same registry Settings writes to.
    pub fn projects(
        &self,
    ) -> Arc<std::sync::RwLock<caspar_sheets::project::SheetsProjectRegistry>> {
        self.services.registry.clone()
    }

    /// `SheetCacheServer::start`: listens when the cache, template push or
    /// the live run sheet is switched on; does nothing when it already runs
    /// or there is no runtime.
    pub fn start_cache_server(&self) {
        self.services.start_web_server();
    }

    /// `RelayClient::stop`, on the way out: no more polling.
    pub fn stop_relay(&self) {
        if let Some(relay) = &self.relay {
            relay.stop();
        }
    }

    /// `SheetCacheServer::stop`, on the way out: the port is let go.
    pub fn stop_cache_server(&self) {
        self.services.server.stop();
    }

    /// The cache server as the Presenter View dialog reaches it: whether it
    /// runs, and Serve starting it (the same server Settings restarts).
    pub fn run_sheet_link(&self) -> crate::host::preview::RunSheetLink {
        let (running, starter) = (self.services.server.clone(), self.services.clone());
        crate::host::preview::RunSheetLink {
            is_running: Box::new(move || running.is_running()),
            start: Box::new(move || starter.start_web_server()),
        }
    }

    /// The port the cache server listens on, 0 when it does not run.
    pub fn cache_port(&self) -> u16 {
        self.services.listening_port()
    }

    /// Draws the panel.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        self.panel.ui(ui);
    }

    /// Takes what the panel reported since the last frame.
    pub fn take_effects(&self) -> Vec<SheetsEffect> {
        std::mem::take(
            &mut *self
                .effects
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }

    /// Hands the panel's reports to the Activity and HTTP Log panels.
    /// `time` is "HH:mm:ss", `now_ms` the time in ms since the epoch.
    pub fn pump(
        &mut self,
        activity: &mut ActivityPanel,
        http_log: &mut HttpLogPanel,
        time: &str,
        now_ms: i64,
    ) {
        // The panel draws only while it is placed; its fetches finish here
        // either way, as the widget's slots ran whether shown or not.
        self.panel.model.pump();
        for effect in self.take_effects() {
            match effect {
                SheetsEffect::ChannelActivity {
                    channel,
                    layer,
                    label,
                    kind,
                    on_air,
                } => activity.model.channel_activity(
                    &ChannelActivity {
                        channel,
                        videolayer: layer,
                        label,
                        item_type: kind,
                        active: on_air,
                    },
                    now_ms,
                ),
                SheetsEffect::PlayoutAction {
                    action,
                    label,
                    device,
                    channel,
                    layer,
                } => http_log
                    .log
                    .playout_action(time, &action, &label, &device, channel, layer),
                SheetsEffect::Response {
                    method,
                    url,
                    status,
                    body,
                } => http_log.log.response(time, &method, &url, status, &body),
            }
        }
    }

    /// A template row played (`SheetDataResolver::noteTemplatePlayed`): a
    /// sheet template's tab is read ahead for its next play.
    pub fn note_template_played(&self, device: &str, template: &str) {
        self.panel
            .model
            .resolver
            .note_template_played(device, template);
    }

    /// Sheets reads by key for the Performance panel, and the per-minute
    /// limit.
    pub fn usage(&self) -> (Vec<SheetsKeyUsage>, i32) {
        let resolver = &self.panel.model.resolver;
        let usage = resolver
            .quota_usage_by_key()
            .into_iter()
            .map(|u| SheetsKeyUsage {
                key_id: u.key_id,
                project: u.project,
                client_reads: u.client_reads,
                template_reads: u.template_reads,
                external_reads: u.external_reads,
            })
            .collect();
        (usage, resolver.quota_limit())
    }

    /// Draws Export Run Sheet's warning while there is one.
    pub fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(text) = self.warning.clone() else {
            return;
        };
        // QMessageBox::warning(EXPORT_TITLE, error).
        let id = egui::Id::unique("sheets-export-warning");
        let ok = caspar_common::dialog::message_box(ctx, id, || {
            caspar_common::button_box::MessageSpec::warning(EXPORT_TITLE, text)
        })
        .is_some();
        let open = true;
        if !open || ok {
            self.warning = None;
        }
    }
}

/// The sheet cache and the relay as `ServerStatusPanelWidget` reads them
/// (`updateCacheStatus`, `updateRelayStatus`) and the two buttons on their
/// rows. Cheap to clone: every part is shared.
#[derive(Clone)]
pub struct SheetStatus {
    settings: Arc<dyn Settings>,
    cache_server: Arc<SheetCacheServer>,
    relay: Option<RelayClient>,
    runtime: Option<tokio::runtime::Handle>,
}

impl SheetStatus {
    /// `SheetCacheServer::isEnabled`, `isRunning`, `isBypassing` and
    /// `configuredPort` (the configured port, not the one bound: a cache
    /// that could not bind still names the port it wanted).
    pub fn cache(&self) -> CacheStatus {
        let s = &*self.settings;
        CacheStatus {
            enabled: cache_server::is_enabled(s),
            listening: self.cache_server.is_running(),
            bypassing: cache_server::is_bypassing(s),
            port: i32::from(cache_server::configured_port(s)),
        }
    }

    /// The row's switch: `SheetCacheServer::setBypassing`.
    pub fn set_bypassing(&self, bypassing: bool) {
        cache_server::set_bypassing(&*self.settings, bypassing);
    }

    /// `RelayClient::isEnabled`, `isBusy`, `lastRun`, `lastCheckOk`,
    /// `isGitHub`, `sourceLabel` and `lastSummary`; `now` is the local time
    /// `lastRun().secsTo(currentDateTime())` counts to.
    pub fn relay(&self, now: chrono::DateTime<chrono::Local>) -> RelayStatus {
        let s = &*self.settings;
        let (busy, ran, ok, summary) = match &self.relay {
            Some(r) => (
                r.is_busy(),
                r.last_run(),
                r.last_check_ok(),
                r.last_summary(),
            ),
            None => (false, None, true, String::new()),
        };
        RelayStatus {
            enabled: relay::is_enabled(s),
            busy,
            is_github: relay::is_github(s),
            seconds_since_last_run: ran.map(|ran| (now - ran).num_seconds()),
            last_check_ok: ok,
            source_label: relay::source_label(s),
            last_summary: summary,
        }
    }

    /// The row's Check button: `RelayClient::checkNow`, which does nothing
    /// while a check runs or nothing is configured.
    pub fn relay_check_now(&self) {
        if let (Some(relay), Some(runtime)) = (&self.relay, &self.runtime) {
            let relay = relay.clone();
            runtime.spawn(async move {
                relay.check_now().await;
            });
        }
    }
}

/// Runs `command` if it is one of [`COMMANDS`], after [`Shell::run`] has
/// flipped its check mark, and takes it off `shell.queued`. Returns whether
/// it ran. Export Run Sheet asks for the file with the system dialog
/// ([`crate::picker`]); while it is up, what it asked with and the rundown
/// it read are kept in `waiting`: finish it on later passes with
/// [`finish_export`].
pub fn run(
    command: Command,
    shell: &mut Shell,
    hosted: &mut HostedPanels,
    waiting: &mut Option<RunSheetExport>,
) -> bool {
    let mut asked = None;
    let handled = run_with(command, shell, hosted, |suggested| {
        let mut request = crate::picker::Request::save_file(EXPORT_TITLE).qt_filter(EXPORT_FILTER);
        if let Some(name) = suggested.file_name() {
            request = request.file_name(name.to_string_lossy());
        }
        if let Some(dir) = suggested.parent() {
            request = request.directory(dir);
        }
        match crate::picker::ask(&request) {
            std::task::Poll::Ready(path) => path,
            std::task::Poll::Pending => {
                asked = Some(request);
                None
            }
        }
    });
    if let Some(request) = asked {
        // The rundown in front when the dialog opened is the one exported,
        // as `getSaveFileName` returned before anything else could run.
        if let Some(source) = run_sheet_source(&hosted.rundown.model) {
            *waiting = Some(RunSheetExport { request, source });
        }
    }
    handled
}

/// Export Run Sheet waiting for its save dialog: the dialog as first asked
/// and the rundown as it was then.
#[derive(Debug)]
pub struct RunSheetExport {
    request: crate::picker::Request,
    source: RunSheetSource,
}

/// Asks again with what Export Run Sheet first asked; once answered,
/// writes the rundown read then. Gives the export back while the dialog
/// is still up.
pub fn finish_export(
    export: RunSheetExport,
    shell: &mut Shell,
    hosted: &mut HostedPanels,
) -> Option<RunSheetExport> {
    finish_export_with(export, shell, hosted, crate::picker::ask)
}

fn finish_export_with(
    export: RunSheetExport,
    shell: &mut Shell,
    hosted: &mut HostedPanels,
    ask: impl FnOnce(&crate::picker::Request) -> std::task::Poll<Option<PathBuf>>,
) -> Option<RunSheetExport> {
    match ask(&export.request) {
        std::task::Poll::Pending => Some(export),
        std::task::Poll::Ready(None) => None,
        std::task::Poll::Ready(Some(path)) => {
            match export_run_sheet(Some(&export.source), &path) {
                Ok(()) => shell.status.push(run_sheet_saved(&path)),
                Err(e) => hosted.sheets.warning = Some(e),
            }
            None
        }
    }
}

/// Where Export Run Sheet suggests saving: `Run sheet.pdf` in the home
/// folder for a rundown never saved, otherwise `<name> run sheet.pdf` next
/// to the rundown file (`MainWindow::setupMenu`).
pub fn suggested_run_sheet_path(rundown_path: &str, home: &Path) -> PathBuf {
    if rundown_path.is_empty() || rundown_path == caspar_common::global::rundown::DEFAULT_NAME {
        return home.join("Run sheet.pdf");
    }
    let file = Path::new(rundown_path);
    let dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
    dir.join(format!(
        "{} run sheet.pdf",
        qtcompat::file_info::complete_base_name(rundown_path)
    ))
}

/// `"Run sheet saved to " + toNativeSeparators(path)`, up six seconds.
pub fn run_sheet_saved(path: &Path) -> StatusMessage {
    StatusMessage::timed(
        format!(
            "Run sheet saved to {}",
            caspar_updater::platform::to_native_separators(&path.to_string_lossy())
        ),
        6000,
    )
}

/// [`run`] with the save dialog given: it gets the suggested path and
/// returns the path picked, `None` when cancelled.
pub fn run_with(
    command: Command,
    shell: &mut Shell,
    hosted: &mut HostedPanels,
    pick: impl FnOnce(&Path) -> Option<PathBuf>,
) -> bool {
    if !COMMANDS.contains(&command) {
        return false;
    }
    if shell.queued.last() == Some(&command) {
        shell.queued.pop();
    }
    match command {
        Command::SheetCacheBypass => {
            let on = shell.is_checked(command);
            cache_server::set_bypassing(&*hosted.sheets.settings, on);
        }
        Command::ExportRunSheet => {
            let source = run_sheet_source(&hosted.rundown.model);
            let home = std::path::PathBuf::from(caspar_settings::paths::home_path());
            let suggested = suggested_run_sheet_path(&hosted.rundown.model.path(), &home);
            if source.is_some() {
                if let Some(path) = pick(&suggested) {
                    match export_run_sheet(source.as_ref(), &path) {
                        Ok(()) => shell.status.push(run_sheet_saved(&path)),
                        Err(e) => hosted.sheets.warning = Some(e),
                    }
                }
            } else if let Err(e) = export_run_sheet(None, Path::new("")) {
                hosted.sheets.warning = Some(e);
            }
        }
        _ => unreachable!("COMMANDS lists every command handled above"),
    }
    true
}

/// File > Export Run Sheet: the PDF to `path`, or why it was not written.
pub fn export_run_sheet(source: Option<&RunSheetSource>, path: &Path) -> Result<(), String> {
    run_sheet::export_pdf(source, path)
}

/// Other > Sheet Cache Bypass shows the setting, which Settings and
/// `/bypass?on=` change too.
pub fn sync_checks(shell: &mut Shell, hosted: &HostedPanels) {
    let on = cache_server::is_bypassing(&*hosted.sheets.settings);
    if shell.is_checked(Command::SheetCacheBypass) != on {
        shell.set_checked(Command::SheetCacheBypass, on);
    }
}

/// The focused rundown tab as the run sheet reads it, `None` when no tab is
/// open.
pub fn run_sheet_source(rundown: &impl RundownViewModel) -> Option<RunSheetSource> {
    let view = rundown.view();
    let pane = view.panes.get(view.focused_pane)?;
    let tab = pane.tabs.get(pane.current)?;
    Some(source_of(tab, &view.settings))
}

/// One tab's rows, depth first, with the timing bar's lengths: a row the bar
/// counts on its own has its seconds, any other (a group summed from its
/// children, a disabled row, a row inside a group with its own Duration)
/// has none.
pub fn source_of(
    tab: &RundownTab,
    settings: &caspar_panel_rundown::model::DisplaySettings,
) -> RunSheetSource {
    let timing = timing::compute(tab, settings);
    let mut rows = Vec::new();
    fn walk(items: &[RundownItem], depth: i32, timing: &timing::Timing, rows: &mut Vec<Row>) {
        for item in items {
            let length = timing
                .leaves
                .iter()
                .find(|leaf| leaf.item == item.id)
                .map_or(-1.0, |leaf| leaf.seconds);
            rows.push(Row {
                depth,
                label: if item.label.is_empty() {
                    item.name.clone()
                } else {
                    item.label.clone()
                },
                kind: item.item_type.clone(),
                location: Row::location_of(&item.device, item.channel, item.videolayer),
                note: item.note.clone(),
                picture: item.reference_image.clone(),
                disabled: item.disabled,
                length,
            });
            if let Some(group) = &item.group {
                walk(&group.children, depth + 1, timing, rows);
            }
        }
    }
    walk(&tab.items, 0, &timing, &mut rows);
    RunSheetSource {
        // A rundown never saved is "Untitled rundown" on the sheet.
        path: if tab.path == crate::rundown_vm::NEW_RUNDOWN {
            caspar_sheets::live_run_sheet::DEFAULT_RUNDOWN_NAME.to_string()
        } else {
            tab.path.clone()
        },
        hard_out: tab.hard_out.clone(),
        rows,
    }
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    reason = "tests may wait for threads, servers and clocks"
)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::rundown_vm::CoreRundownVm;
    use caspar_panel_rundown::model::{DisplaySettings, Group};
    use caspar_panel_status::activity::ActivitySettings;
    use caspar_panel_status::http_log::HttpLog;
    use caspar_sheets::panel::SheetsActionDef;
    use caspar_sheets::project::SheetsProject;

    fn setup() -> (Shell, HostedPanels) {
        let shell = Shell::new(Config::schema_defaults(), false);
        let mut hosted = HostedPanels::new(&shell.config, None, false);
        hosted.rundown.model = CoreRundownVm::demo();
        (shell, hosted)
    }

    // difference: ui/sheet-cache-bypass-greyed-from-setting
    #[test]
    fn bypass_follows_the_menu_and_the_menu_follows_the_setting() {
        let (mut shell, mut hosted) = setup();
        sync_checks(&mut shell, &hosted);
        assert!(!shell.is_checked(Command::SheetCacheBypass));

        shell.run(Command::SheetCacheBypass);
        assert!(run(
            Command::SheetCacheBypass,
            &mut shell,
            &mut hosted,
            &mut None
        ));
        assert!(shell.queued.is_empty());
        assert_eq!(hosted.sheets.settings.get("SheetsCacheBypass"), "true");

        // Settings or /bypass?on=0 turned it off: the check follows.
        cache_server::set_bypassing(&*hosted.sheets.settings, false);
        sync_checks(&mut shell, &hosted);
        assert!(!shell.is_checked(Command::SheetCacheBypass));
    }

    #[test]
    fn other_commands_are_left_alone() {
        let (mut shell, mut hosted) = setup();
        assert!(!run(Command::GoToTop, &mut shell, &mut hosted, &mut None));
    }

    #[test]
    fn export_run_sheet_writes_the_focused_rundown() {
        let (mut shell, mut hosted) = setup();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sheet.pdf");
        let mut suggested = PathBuf::new();
        shell.run(Command::ExportRunSheet);
        shell.status.clear();
        assert!(run_with(
            Command::ExportRunSheet,
            &mut shell,
            &mut hosted,
            |name| {
                suggested = name.to_path_buf();
                Some(path.clone())
            }
        ));
        assert!(shell.queued.is_empty());
        assert_eq!(
            suggested.file_name().unwrap().to_string_lossy(),
            "Run sheet.pdf"
        );
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(hosted.sheets.warning.is_none());
        assert_eq!(shell.status, vec![run_sheet_saved(&path)]);
        assert_eq!(
            shell.status[0].timeout,
            Some(std::time::Duration::from_secs(6))
        );
    }

    #[test]
    fn a_waiting_export_asks_again_with_what_it_first_asked_and_writes_that_rundown() {
        let (mut shell, mut hosted) = setup();
        let source = run_sheet_source(&hosted.rundown.model).expect("a tab is open");
        let request = crate::picker::Request::save_file(EXPORT_TITLE)
            .filter("PDF", &["pdf"])
            .file_name("A run sheet.pdf")
            .directory("/shows");
        let export = RunSheetExport {
            request: request.clone(),
            source,
        };
        // Whatever is in front now, the dialog is asked for as first asked.
        let export = finish_export_with(export, &mut shell, &mut hosted, |asked| {
            assert_eq!(*asked, request);
            std::task::Poll::Pending
        })
        .expect("still waiting");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("A.pdf");
        let left = finish_export_with(export, &mut shell, &mut hosted, |asked| {
            assert_eq!(*asked, request);
            std::task::Poll::Ready(Some(path.clone()))
        });
        assert!(left.is_none());
        assert!(std::fs::read(&path).unwrap().starts_with(b"%PDF-"));
        assert_eq!(shell.status, vec![run_sheet_saved(&path)]);
    }

    #[test]
    fn the_run_sheet_is_suggested_next_to_the_rundown() {
        let home = Path::new("/home/op");
        assert_eq!(
            suggested_run_sheet_path("New Rundown", home),
            home.join("Run sheet.pdf")
        );
        assert_eq!(
            suggested_run_sheet_path("/shows/Late.show.xml", home),
            Path::new("/shows").join("Late.show run sheet.pdf")
        );
    }

    #[test]
    fn export_run_sheet_cancelled_writes_nothing() {
        let (mut shell, mut hosted) = setup();
        assert!(run_with(
            Command::ExportRunSheet,
            &mut shell,
            &mut hosted,
            |_| None
        ));
        assert!(hosted.sheets.warning.is_none());
    }

    #[test]
    fn export_run_sheet_that_cannot_write_warns() {
        let (mut shell, mut hosted) = setup();
        let dir = tempfile::tempdir().unwrap();
        // A folder that does not exist.
        let path = dir.path().join("missing").join("sheet.pdf");
        run_with(Command::ExportRunSheet, &mut shell, &mut hosted, |_| {
            Some(path.clone())
        });
        let warning = hosted.sheets.warning.clone().unwrap();
        assert!(warning.ends_with("could not be written."), "{warning}");
    }

    #[test]
    fn no_rundown_open_warns_without_asking_for_a_file() {
        assert_eq!(
            export_run_sheet(None, Path::new("x.pdf")),
            Err("There is no rundown open.".to_string())
        );
    }

    fn item(id: u64, kind: &str, label: &str, duration: i32) -> RundownItem {
        let mut item = RundownItem::new(id, kind, label);
        item.device = "Studio A".into();
        item.duration = duration;
        item.fps = 25.0;
        item
    }

    #[test]
    fn rows_are_depth_first_with_the_timing_bars_lengths() {
        let mut tab = RundownTab::new(1, "/shows/news.xml");
        tab.hard_out = "19:30:00".into();
        let mut group = item(2, "GROUP", "Headlines", 0);
        group.group = Some(Group {
            expanded: true,
            notes: String::new(),
            children: vec![item(3, "TEMPLATE", "Lower third", 8000), {
                let mut off = item(4, "STILL", "Logo", 5000);
                off.disabled = true;
                off
            }],
        });
        let mut nameless = item(5, "STILL", "", 2000);
        nameless.name = "LOGO_BIG".into();
        nameless.note = "Hold".into();
        tab.items = vec![item(1, "TEMPLATE", "Open", 30000), group, nameless];
        let settings = DisplaySettings {
            duration_unit: caspar_panel_rundown::format::MILLISECONDS.into(),
            ..DisplaySettings::default()
        };
        let source = source_of(&tab, &settings);
        assert_eq!(source.name(), "news");
        assert_eq!(source.hard_out, "19:30:00");
        let rows: Vec<(i32, &str, f64, bool)> = source
            .rows
            .iter()
            .map(|r| (r.depth, r.label.as_str(), r.length, r.disabled))
            .collect();
        assert_eq!(
            rows,
            [
                (0, "Open", 30.0, false),
                (0, "Headlines", -1.0, false),
                (1, "Lower third", 8.0, false),
                (1, "Logo", -1.0, true),
                (0, "LOGO_BIG", 2.0, false),
            ]
        );
        assert_eq!(source.rows[0].location, "Studio A 1-10");
        assert_eq!(source.rows[4].note, "Hold");
    }

    struct Recorder(Mutex<Vec<String>>);

    impl SheetsHost for Recorder {
        fn device_connected(&self, _: &str) -> bool {
            true
        }
        fn play_template(&self, d: &str, c: i32, l: i32, f: i32, t: &str, x: &str) {
            self.0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(format!(
                    "{d}: {}",
                    commands::play_template_data(c, l, f, t, x)
                ));
        }
        fn update_template(&self, _: &str, _: i32, _: i32, _: i32, _: &str) {}
        fn stop_template(&self, _: &str, _: i32, _: i32, _: i32) {}
        fn channel_activity(&self, c: i32, l: i32, label: &str, kind: &str, on: bool) {
            self.0
                .lock()
                .unwrap()
                .push(format!("activity {c}-{l} {label} {kind} {on}"));
        }
        fn playout_action(&self, a: &str, label: &str, d: &str, c: i32, l: i32) {
            self.0
                .lock()
                .unwrap()
                .push(format!("as-run {a} {label} {d} {c}-{l}"));
        }
    }

    // difference: sheets/sheetshost-trait-implemented-window-caspar-ui
    #[test]
    fn the_panels_reports_reach_the_activity_and_http_log_panels() {
        let effects = Arc::new(Mutex::new(Vec::new()));
        let host = ShellSheetsHost {
            devices: None,
            database: None,
            effects: effects.clone(),
        };
        let mut sheets = HostedSheets::with(SheetsServices::in_memory(), Arc::new(host), effects);
        let mut activity = ActivityPanel::new(ActivitySettings::from_config("", "", "", ""));
        let mut http_log = HttpLogPanel::new(HttpLog::from_config("false", "true"), false);
        let host = &sheets.panel.model.host;
        host.channel_activity(1, 20, "Name", "TEMPLATE", true);
        host.playout_action("PLAY (Sheets)", "Name", "Studio A", 1, 20);
        host.log_response("GET", "https://sheets", 200, "{}");
        sheets.pump(&mut activity, &mut http_log, "10:00:00", 0);
        assert!(sheets.take_effects().is_empty());
        let log = http_log.log.text();
        assert!(log.contains("PLAY (Sheets)"), "{log}");
        assert!(log.contains("https://sheets"), "{log}");
    }

    // difference: sheets/sheetshost-trait-implemented-window-caspar-ui
    #[test]
    fn a_button_sends_cg_add_to_the_projects_server() {
        let recorder = Arc::new(Recorder(Mutex::new(Vec::new())));
        let mut sheets = HostedSheets::with(
            SheetsServices::in_memory(),
            recorder.clone(),
            Arc::default(),
        );
        let model = &mut sheets.panel.model;
        model.projects = vec![SheetsProject {
            name: "News".into(),
            device_name: "Studio A".into(),
            ..SheetsProject::default()
        }];
        model.project_index = Some(0);
        model.headers = vec!["Name".into()];
        model.rows = vec![vec!["Ann".into()]];
        let def = SheetsActionDef {
            label: "{Name}".into(),
            template_name: "LT".into(),
            channel: 1,
            videolayer: 20,
            data: "f0={Name}".into(),
            action: "play".into(),
            ..SheetsActionDef::default()
        };
        model.execute_action(&def, 0, "k");
        let sent = recorder
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        assert!(
            sent[0].starts_with("Studio A: CG 1-20 ADD 1 \"LT\" 1 \""),
            "{sent:?}"
        );
        assert_eq!(sent[1], "activity 1-20 Ann TEMPLATE true");
        assert_eq!(sent[2], "as-run PLAY (Sheets) Ann Studio A 1-20");
    }

    #[test]
    fn without_a_database_the_server_list_is_empty_and_nothing_is_sent() {
        let host = ShellSheetsHost {
            devices: None,
            database: None,
            effects: Arc::default(),
        };
        assert!(!host.device_connected("Studio A"));
        assert!(host.template_names().is_empty());
        host.play_template("Studio A", 1, 20, 1, "LT", "<templateData/>");
    }

    #[test]
    fn usage_maps_to_the_performance_panels_type() {
        let sheets = HostedSheets::new(None, false);
        let (usage, limit) = sheets.usage();
        assert!(usage.is_empty());
        assert_eq!(limit, 60);
        assert_eq!(sheets.cache_port(), 0);
    }

    // difference: ui/cache-row-s-port-configured-one
    #[test]
    fn the_cache_rows_port_is_the_configured_one_while_another_program_holds_it() {
        let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = held.local_addr().unwrap().port();
        let cache_dir = tempfile::tempdir().unwrap();
        let settings = Arc::new(
            caspar_sheets::MemorySettings::new()
                .with("SheetsHostCache", "true")
                .with("SheetsHostCachePort", &port.to_string())
                .with("WebServerAddress", "127.0.0.1")
                .with("SheetsCacheDirectory", &cache_dir.path().to_string_lossy()),
        );
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let sheets = HostedSheets::with(
            SheetsServices::new(settings.clone(), Some(runtime.handle().clone())),
            Arc::new(Recorder(Mutex::new(Vec::new()))),
            Arc::default(),
        );
        sheets.start_cache_server();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let cache = sheets.status().cache();
        assert!(cache.enabled);
        assert_eq!(cache.port, i32::from(port));
        sheets.stop_cache_server();
        drop(held);
    }

    #[test]
    fn the_presenter_view_reaches_the_cache_server() {
        // A free port: 0 would mean the default, 3000.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let cache_dir = tempfile::tempdir().unwrap();
        let settings = Arc::new(
            caspar_sheets::MemorySettings::new()
                .with("SheetsHostCachePort", &port.to_string())
                .with("WebServerAddress", "127.0.0.1")
                .with("SheetsCacheDirectory", &cache_dir.path().to_string_lossy()),
        );
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let sheets = HostedSheets::with(
            SheetsServices::new(settings.clone(), Some(runtime.handle().clone())),
            Arc::new(Recorder(Mutex::new(Vec::new()))),
            Arc::default(),
        );
        let link = sheets.run_sheet_link();
        // Nothing is switched on: Serve starts nothing.
        (link.start)();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(!(link.is_running)());
        // Presenter View: LiveRunSheet on, then Serve.
        caspar_sheets::live_run_sheet::set_enabled(&*settings, true);
        (link.start)();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !(link.is_running)() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!((link.is_running)());
        assert_eq!(sheets.cache_port(), port);
        sheets.stop_cache_server();
    }
}
