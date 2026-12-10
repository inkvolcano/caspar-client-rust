//! The egui dialogs: Check for Updates, Download CasparCG Server and Collect
//! a Bug Report. Each is a struct with `fn ui(&mut self, ui: &mut egui::Ui)`
//! over the UI-free logic in this crate; network work runs on a tokio runtime
//! handle and reports back through a queue the next frame reads, so the
//! window keeps drawing while a 300 MB download arrives.
//!
//! Release notes are Markdown in the original (QTextEdit::setMarkdown); here
//! they are shown as text until a Markdown view lands in caspar-ui.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use egui::{Color32, RichText};

use crate::bug_report::{self, BugReportEnv, Shown};
use crate::client_update::{self, CheckReply, ClientUpdater, Confirm, DownloadOutcome, Said};
use crate::host::{ClientFacts, Devices};
use crate::platform;
use crate::process_control::{self, Processes};
use crate::server_download::{self, InstallOutcome, Listing, Row, ServerDownload};

/// What the shell should do after a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Nothing.
    None,
    /// Close the dialog.
    Close,
    /// Quit the client: an updater or restore script is waiting for it.
    QuitForScript,
}

const PROBLEM: Color32 = Color32::from_rgb(230, 140, 140);

fn said(ui: &mut egui::Ui, said: &Said) {
    let text = RichText::new(&said.text);
    ui.add(
        egui::Label::new(if said.problem {
            text.color(PROBLEM)
        } else {
            text
        })
        .wrap(),
    );
}

/// A yes/no question over the dialog, as QMessageBox::question.
fn question(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    text: &str,
    informative: &str,
    ok: &str,
) -> Option<bool> {
    let mut answer = None;
    egui::Modal::new(egui::Id::unique(id)).show(ctx, |ui| {
        ui.heading(title);
        ui.label(text);
        if !informative.is_empty() {
            ui.add_space(6.0);
            ui.label(informative);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                answer = Some(false);
            }
            if ui.button(ok).clicked() {
                answer = Some(true);
            }
        });
    });
    answer
}

type Queue<T> = Arc<Mutex<Vec<T>>>;

fn drain<T>(queue: &Queue<T>) -> Vec<T> {
    std::mem::take(&mut *queue.lock().unwrap())
}

// ---- Check for Updates -------------------------------------------------------

enum UpdateEvent {
    Checked(CheckReply),
    Job(client_update::JobEvent),
    Downloaded(DownloadOutcome),
}

/// The Check for Updates dialog.
pub struct UpdateDialog {
    /// The state behind it.
    pub updater: ClientUpdater,
    runtime: tokio::runtime::Handle,
    events: Queue<UpdateEvent>,
    confirm: Option<(Confirm, bool)>,
    /// The download in flight, stopped when the dialog closes.
    download_cancel: Option<Arc<AtomicBool>>,
}

impl Drop for UpdateDialog {
    /// Closing the original's dialog destroys its `QNetworkAccessManager`,
    /// which aborts the reply: a download does not go on behind a closed
    /// window, and its `.part` file is thrown away.
    fn drop(&mut self) {
        self.cancel_download();
    }
}

impl UpdateDialog {
    /// A dialog over `updater`, running work on `runtime`.
    pub fn new(updater: ClientUpdater, runtime: tokio::runtime::Handle) -> Self {
        UpdateDialog {
            updater,
            runtime,
            events: Arc::default(),
            confirm: None,
            download_cancel: None,
        }
    }

    /// The window title.
    pub fn title() -> &'static str {
        "Check for Updates"
    }

    /// Stops a download in progress. Close and dropping the dialog call it.
    pub fn cancel_download(&mut self) {
        if let Some(cancel) = self.download_cancel.take() {
            cancel.store(true, Ordering::SeqCst);
        }
    }

    fn check(&mut self, ctx: &egui::Context) {
        let job = self.updater.begin_check();
        let events = self.events.clone();
        let ctx = ctx.clone();
        self.runtime.spawn(async move {
            let reply = job.run().await;
            events.lock().unwrap().push(UpdateEvent::Checked(reply));
            ctx.request_repaint();
        });
    }

    /// Starts the download on the runtime, as the Download button does.
    pub fn download(&mut self, ctx: &egui::Context) {
        let Some(job) = self.updater.begin_download() else {
            return;
        };
        self.download_cancel = Some(job.canceller());
        let events = self.events.clone();
        let ctx = ctx.clone();
        self.runtime.spawn(async move {
            let progress_events = events.clone();
            let progress_ctx = ctx.clone();
            let outcome = job
                .run(move |event| {
                    progress_events
                        .lock()
                        .unwrap()
                        .push(UpdateEvent::Job(event));
                    progress_ctx.request_repaint();
                })
                .await;
            events
                .lock()
                .unwrap()
                .push(UpdateEvent::Downloaded(outcome));
            ctx.request_repaint();
        });
    }

    /// Draws the dialog for one frame.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        for event in drain(&self.events) {
            match event {
                UpdateEvent::Checked(reply) => self.updater.finish_check(reply),
                UpdateEvent::Job(event) => self.updater.apply(event),
                UpdateEvent::Downloaded(outcome) => {
                    self.download_cancel = None;
                    self.updater.finish_download(outcome)
                }
            }
        }

        let ctx = ui.ctx().clone();
        let buttons = self.updater.buttons();

        egui::Grid::new("update-grid").num_columns(2).show(ui, |ui| {
            ui.label("Running:");
            ui.label(RichText::new(self.updater.env.running_version_text()).strong());
            ui.end_row();
            ui.label("Source:");
            ui.label(self.updater.shown_source())
                .on_hover_text(ClientUpdater::source_tooltip());
            ui.end_row();
            ui.label("Build:");
            let selected = self
                .updater
                .chosen
                .and_then(|i| self.updater.labels.get(i).cloned())
                .unwrap_or_else(|| "Press Check Now to list the published builds".to_string());
            let mut choice = None;
            ui.add_enabled_ui(buttons.version_list, |ui| {
                egui::ComboBox::from_id_salt("update-build")
                    .selected_text(selected)
                    .width(420.0)
                    .show_ui(ui, |ui| {
                        for (i, label) in self.updater.labels.iter().enumerate() {
                            if ui.selectable_label(self.updater.chosen == Some(i), label).clicked() {
                                choice = Some(i);
                            }
                        }
                    })
                    .response
                    .on_hover_text("Every published build. Choose an older one to roll back to it:\nit is downloaded, verified and installed the same way.");
            });
            if let Some(i) = choice {
                self.updater.choose(i);
            }
            ui.end_row();
        });

        ui.add_space(6.0);
        said(ui, &self.updater.said);

        if let Some(notes) = &self.updater.notes {
            egui::ScrollArea::vertical()
                .max_height(220.0)
                .show(ui, |ui| {
                    ui.label(notes);
                });
        }

        if self.updater.busy {
            let bar = match self.updater.progress {
                Some(p) => egui::ProgressBar::new(p as f32 / 100.0).show_percentage(),
                None => egui::ProgressBar::new(0.0).animate(true),
            };
            ui.add(bar);
        }

        let mut action = Action::None;
        ui.horizontal(|ui| {
            if ui.add_enabled(buttons.check, egui::Button::new("Check Now")).clicked() {
                self.check(&ctx);
            }
            if ui
                .add_enabled(buttons.download, egui::Button::new(self.updater.download_label.clone()))
                .clicked()
            {
                self.download(&ctx);
            }
            if buttons.install_visible {
                if ui
                    .add_enabled(buttons.install, egui::Button::new("Install and Restart"))
                    .on_hover_text("Close the client, copy the downloaded build over this installation, and start it again.\n\nOnly available once a download has been verified against the checksum the\nrelease published. The build you are running is kept so it can be put back.")
                    .clicked()
                {
                    if let Some(confirm) = self.updater.prepare_install() {
                        self.confirm = Some((confirm, true));
                    }
                }
                if ui
                    .add_enabled(buttons.previous, egui::Button::new("Put Back Previous Build"))
                    .on_hover_text(self.updater.previous_tooltip())
                    .clicked()
                {
                    if let Some(confirm) = self.updater.prepare_restore() {
                        self.confirm = Some((confirm, false));
                    }
                }
            }
            if ui.add_enabled(buttons.reveal, egui::Button::new("Show Download")).clicked() {
                platform::open_folder(&self.updater.env.staging_folder());
            }
            if ui.button("Close").clicked() {
                self.cancel_download();
                action = Action::Close;
            }
        });

        if let Some((confirm, install)) = self.confirm.clone() {
            match question(
                &ctx,
                "update-confirm",
                &confirm.title,
                &confirm.text,
                &confirm.informative,
                &confirm.ok_label,
            ) {
                Some(true) => {
                    self.confirm = None;
                    let started = if install {
                        self.updater.start_install()
                    } else {
                        self.updater.start_restore()
                    };
                    if started {
                        action = Action::QuitForScript;
                    }
                }
                Some(false) => self.confirm = None,
                None => {}
            }
        }

        action
    }
}

// ---- Download CasparCG Server ---------------------------------------------------

enum ServerEvent {
    Listed(Listing),
    Job(server_download::JobEvent),
    Installed(InstallOutcome),
    Switched(server_download::Said),
}

/// The Download CasparCG Server dialog.
pub struct ServerDownloadDialog {
    /// The state behind it.
    pub download: ServerDownload,
    runtime: tokio::runtime::Handle,
    processes: Arc<dyn Processes>,
    events: Queue<ServerEvent>,
    notes: String,
    percent: Option<u8>,
    ask_install: Option<String>,
    ask_switch: Option<(String, String)>,
    ask_stop: bool,
    cancel: Option<Arc<AtomicBool>>,
}

impl ServerDownloadDialog {
    /// A dialog over `download`, which starts listing builds at once.
    pub fn new(
        download: ServerDownload,
        runtime: tokio::runtime::Handle,
        processes: Arc<dyn Processes>,
    ) -> Self {
        let mut dialog = ServerDownloadDialog {
            download,
            runtime,
            processes,
            events: Arc::default(),
            notes: String::new(),
            percent: None,
            ask_install: None,
            ask_switch: None,
            ask_stop: false,
            cancel: None,
        };
        dialog.refresh(None);
        dialog
    }

    /// The window title.
    pub fn title(&self) -> String {
        self.download.title()
    }

    fn refresh(&mut self, ctx: Option<&egui::Context>) {
        let listing = self.download.begin_listing();
        let events = self.events.clone();
        let ctx = ctx.cloned();
        self.runtime.spawn(async move {
            let listing = listing.await;
            events.lock().unwrap().push(ServerEvent::Listed(listing));
            if let Some(ctx) = ctx {
                ctx.request_repaint();
            }
        });
    }

    fn install(&mut self, ctx: &egui::Context) {
        let Some(job) = self.download.begin_install() else {
            return;
        };
        self.cancel = Some(job.canceller());
        self.percent = Some(0);
        let events = self.events.clone();
        let ctx = ctx.clone();
        self.runtime.spawn(async move {
            let progress_events = events.clone();
            let progress_ctx = ctx.clone();
            let outcome = job
                .run(move |event| {
                    progress_events
                        .lock()
                        .unwrap()
                        .push(ServerEvent::Job(event));
                    progress_ctx.request_repaint();
                })
                .await;
            events.lock().unwrap().push(ServerEvent::Installed(outcome));
            ctx.request_repaint();
        });
    }

    fn switch(&mut self, ctx: &egui::Context, old: String, new: String) {
        self.download.busy = true;
        let processes = self.processes.clone();
        let events = self.events.clone();
        let ctx = ctx.clone();
        let name = self.download.device_name.clone();
        self.runtime.spawn(async move {
            let stop = vec![old.clone(), process_control::scanner_path_for(&old)];
            let start = vec![process_control::scanner_path_for(&new), new.clone()];
            let problem = process_control::stop_then_start(processes.as_ref(), &stop, &start).await;
            let said = if problem.is_empty() {
                server_download::Said {
                    text: format!(
                        "Switched: '{name}' now runs from {}.",
                        platform::to_native_separators(&platform::absolute_dir(&new))
                    ),
                    problem: false,
                }
            } else {
                server_download::Said {
                    text: problem,
                    problem: true,
                }
            };
            events.lock().unwrap().push(ServerEvent::Switched(said));
            ctx.request_repaint();
        });
    }

    /// Draws the dialog for one frame.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let ctx = ui.ctx().clone();
        for event in drain(&self.events) {
            match event {
                ServerEvent::Listed(listing) => {
                    self.download.finish_listing(listing);
                    self.notes = self.download.choose(self.download.chosen);
                }
                ServerEvent::Job(event) => {
                    if let server_download::JobEvent::Percent(p) = event {
                        self.percent = Some(p);
                    }
                    if let server_download::JobEvent::Unpacking(_) = event {
                        self.percent = None;
                    }
                    self.download.apply(event);
                }
                ServerEvent::Installed(outcome) => {
                    self.cancel = None;
                    self.percent = None;
                    self.ask_switch = self
                        .download
                        .finish_install(outcome, self.processes.as_ref());
                }
                ServerEvent::Switched(said) => {
                    self.download.busy = false;
                    self.download.connect_device();
                    self.download.said = said;
                }
            }
        }

        let busy = self.download.busy;
        ui.add(egui::Label::new(self.download.current_text()).wrap());

        egui::ScrollArea::vertical()
            .id_salt("server-builds")
            .max_height(260.0)
            .show(ui, |ui| {
                egui::Grid::new("server-build-grid")
                    .num_columns(3)
                    .striped(true)
                    .show(ui, |ui| {
                        ui.strong("Build");
                        ui.strong("Published");
                        ui.strong("Size");
                        ui.end_row();
                        let mut chosen = None;
                        for row in self.download.rows() {
                            match row {
                                Row::Heading(text) => {
                                    ui.strong(text);
                                    ui.end_row();
                                }
                                Row::Build {
                                    index,
                                    title,
                                    published,
                                    size,
                                } => {
                                    let selected = self.download.chosen == Some(index);
                                    if ui
                                        .add_enabled(
                                            !busy,
                                            egui::Button::selectable(
                                                selected,
                                                format!("    {title}"),
                                            ),
                                        )
                                        .clicked()
                                    {
                                        chosen = Some(index);
                                    }
                                    ui.label(published);
                                    ui.label(size);
                                    ui.end_row();
                                }
                            }
                        }
                        if let Some(index) = chosen {
                            self.notes = self.download.choose(Some(index));
                        }
                    });
            });

        if ui
            .checkbox(
                &mut self.download.show_prereleases,
                "Show pre-releases (release candidates and betas)",
            )
            .changed()
        {
            self.notes = self.download.choose(self.download.chosen);
        }

        egui::ScrollArea::vertical()
            .id_salt("server-notes")
            .max_height(160.0)
            .show(ui, |ui| {
                ui.label(&self.notes);
            });

        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal(|ui| {
                ui.label("Install into");
                ui.text_edit_singleline(&mut self.download.parent_folder)
                    .on_hover_text("Each build gets a new folder of its own inside this one. Nothing in it is replaced.");
            });
            let has_config = self.download.has_config();
            let tooltip = self.download.keep_config_tooltip();
            ui.add_enabled(
                has_config,
                egui::Checkbox::new(&mut self.download.keep_config, "Keep this server's casparcg.config (a dated backup is written beside it first)"),
            )
            .on_hover_text(tooltip);
            let point = format!("Point '{}' at the new folder when it is installed", self.download.device_name);
            ui.checkbox(&mut self.download.point_server, point)
                .on_hover_text("Changes the server folder in Settings \u{2192} Servers. The running server is not stopped: that is asked separately.");
        });

        if busy {
            ui.add(match self.percent {
                Some(p) => egui::ProgressBar::new(p as f32 / 100.0),
                None => egui::ProgressBar::new(0.0).animate(true),
            });
        }
        said(ui, &self.download.said);

        let mut action = Action::None;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !busy && !self.download.listing,
                    egui::Button::new("Refresh List"),
                )
                .clicked()
            {
                self.refresh(Some(&ctx));
            }
            if ui
                .add_enabled(
                    !self.download.installed_folder.is_empty(),
                    egui::Button::new("Open Folder"),
                )
                .clicked()
            {
                platform::open_folder(&self.download.installed_folder);
            }
            if ui
                .add_enabled(
                    !busy && self.download.chosen.is_some(),
                    egui::Button::new("Download and Install"),
                )
                .clicked()
            {
                if let Some(plan) = self.download.prepare_install() {
                    self.ask_install = Some(plan.question);
                }
            }
            if ui.button("Close").clicked() {
                if self.cancel.is_some() {
                    self.ask_stop = true;
                } else if busy {
                    self.download.said = Said {
                        text: "Unpacking - this window closes once it is done.".into(),
                        problem: false,
                    };
                } else {
                    action = Action::Close;
                }
            }
        });

        if let Some(text) = self.ask_install.clone() {
            match question(
                &ctx,
                "server-install",
                "Download and Install",
                &text,
                "",
                "Yes",
            ) {
                Some(true) => {
                    self.ask_install = None;
                    self.install(&ctx);
                }
                Some(false) => self.ask_install = None,
                None => {}
            }
        }
        if let Some((old, new)) = self.ask_switch.clone() {
            match question(
                &ctx,
                "server-switch",
                "Switch Server",
                &self.download.switch_question(),
                "",
                "Yes",
            ) {
                Some(true) => {
                    self.ask_switch = None;
                    self.download.said = Said {
                        text: "Stopping the old server...".into(),
                        problem: false,
                    };
                    self.switch(&ctx, old, new);
                }
                Some(false) => self.ask_switch = None,
                None => {}
            }
        }
        if self.ask_stop {
            match question(
                &ctx,
                "server-stop",
                "Stop Download",
                "Stop the download? What has arrived so far is thrown away.",
                "",
                "Yes",
            ) {
                Some(true) => {
                    self.ask_stop = false;
                    if let Some(cancel) = &self.cancel {
                        cancel.store(true, Ordering::SeqCst);
                    }
                    action = Action::Close;
                }
                Some(false) => self.ask_stop = false,
                None => {}
            }
        }

        action
    }
}

// ---- Collect a Bug Report ----------------------------------------------------------

/// Help -> Collect a Bug Report: collects on a worker thread, then shows where
/// it went with a button that opens the folder.
pub struct BugReportDialog {
    result: Arc<Mutex<Option<Shown>>>,
}

impl BugReportDialog {
    /// Starts collecting on a worker thread.
    pub fn start(
        env: BugReportEnv,
        version_line: String,
        devices: Arc<dyn Devices>,
        facts: Arc<dyn ClientFacts>,
        ctx: &egui::Context,
    ) -> Self {
        let result: Arc<Mutex<Option<Shown>>> = Arc::default();
        let slot = result.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let collected =
                bug_report::collect(&env, &version_line, devices.as_ref(), facts.as_ref());
            *slot.lock().unwrap() = Some(bug_report::shown(&collected));
            ctx.request_repaint();
        });
        BugReportDialog { result }
    }

    /// Draws the dialog for one frame.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let Some(shown) = self.result.lock().unwrap().clone() else {
            ui.label("Collecting a bug report...");
            ui.add(egui::ProgressBar::new(0.0).animate(true));
            return Action::None;
        };
        let text = RichText::new(&shown.text);
        ui.label(if shown.warning {
            text.color(PROBLEM)
        } else {
            text
        });
        if !shown.informative.is_empty() {
            ui.add_space(6.0);
            ui.label(&shown.informative);
        }
        let mut action = Action::None;
        ui.horizontal(|ui| {
            if !shown.folder.is_empty() && ui.button("Open Folder").clicked() {
                platform::open_folder(&shown.folder);
            }
            if ui.button("Close").clicked() {
                action = Action::Close;
            }
        });
        action
    }
}
