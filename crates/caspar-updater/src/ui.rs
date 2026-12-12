//! The egui dialogs: Check for Updates, Download CasparCG Server and Collect
//! a Bug Report. Each is a struct with `fn ui(&mut self, ui: &mut egui::Ui)`
//! over the UI-free logic in this crate; network work runs on a tokio runtime
//! handle and reports back through a queue the next frame reads, so the
//! window keeps drawing while a 300 MB download arrives.
//!
//! Release notes are Markdown, read as the original's
//! `QTextEdit::setMarkdown` reads them ([`caspar_common::markdown`]).

use caspar_common::qt_chrome::QtScrollArea as _;
use caspar_common::tool_tip::QtToolTip;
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

/// A confirmation over the dialog: `QMessageBox` with the Question icon and
/// Cancel | OK, Cancel the default, OK renamed to `ok` (Install, Put Back).
fn confirm(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    text: &str,
    informative: &str,
    ok: &str,
) -> Option<bool> {
    use caspar_common::button_box::{Icon, MessageSpec, StandardButton};
    let answer = caspar_common::dialog::message_box(ctx, egui::Id::unique(id), || {
        MessageSpec::new(title)
            .icon(Icon::Question)
            .text(text)
            .informative(informative)
            .standard_buttons(&[StandardButton::Cancel, StandardButton::Ok])
            .default_button(StandardButton::Cancel)
            .rename(StandardButton::Ok, ok)
    })?;
    Some(answer.is(StandardButton::Ok))
}

/// `QMessageBox::question(title, text, Yes | No[, default])`.
fn question(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    text: &str,
    default_no: bool,
) -> Option<bool> {
    use caspar_common::button_box::{MessageSpec, StandardButton};
    let answer = caspar_common::dialog::message_box(ctx, egui::Id::unique(id), || {
        MessageSpec::question(
            title,
            text,
            &[StandardButton::Yes, StandardButton::No],
            default_no.then_some(StandardButton::No),
        )
    })?;
    Some(answer.is(StandardButton::Yes))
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
    /// The notes, parsed once per text.
    notes_doc: caspar_common::markdown::Cached,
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
            notes_doc: Default::default(),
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

        // UpdateDialog.cpp: a QGridLayout (labels, then a stretching value
        // column) in a QVBoxLayout, the result label at least 34 high.
        use caspar_common::qt_grid::{Col, QtGrid};
        let line = caspar_common::dialog::qt_line_height(ui);
        let mut grid = QtGrid::new(
            ui,
            &[Col::Labels(&["Running:", "Source:", "Build:"]), Col::Fill],
        );
        grid.row(ui, line, |r| {
            r.label(0, "Running:", egui::Align::Min);
            r.label(
                1,
                RichText::new(self.updater.env.running_version_text()).strong(),
                egui::Align::Min,
            );
        });
        grid.row(ui, line, |r| {
            r.label(0, "Source:", egui::Align::Min);
            r.label(1, self.updater.shown_source(), egui::Align::Min)
                .qt_tooltip(ClientUpdater::source_tooltip());
        });
        let mut choice = None;
        grid.row(ui, 22.0, |r| {
            r.label(0, "Build:", egui::Align::Min);
            let selected = self
                .updater
                .chosen
                .and_then(|i| self.updater.labels.get(i).cloned())
                .unwrap_or_else(|| "Press Check Now to list the published builds".to_string());
            let labels = &self.updater.labels;
            let chosen = self.updater.chosen;
            let enabled = buttons.version_list;
            r.cell(1, 1, |ui| {
                let width = ui.available_width();
                ui.add_enabled_ui(enabled, |ui| {
                    egui::ComboBox::from_id_salt("update-build")
                        .selected_text(selected)
                        .width(width)
                        .show_ui(ui, |ui| {
                            for (i, label) in labels.iter().enumerate() {
                                if ui.selectable_label(chosen == Some(i), label).clicked() {
                                    choice = Some(i);
                                }
                            }
                        })
                        .response
                        .qt_tooltip("Every published build. Choose an older one to roll back to it:\nit is downloaded, verified and installed the same way.");
                });
            });
        });
        grid.finish(ui);
        if let Some(i) = choice {
            self.updater.choose(i);
        }

        ui.add_space(caspar_common::dialog::QT_LAYOUT_SPACING - ui.spacing().item_spacing.y);
        // setMinimumHeight(34), the text centred in it (QLabel's default
        // Qt::AlignVCenter).
        let width = ui.available_width();
        ui.allocate_ui_with_layout(
            egui::vec2(width, 34.0),
            egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
            |ui| {
                ui.set_min_size(egui::vec2(width, 34.0));
                said(ui, &self.updater.said);
            },
        );
        ui.add_space(caspar_common::dialog::QT_LAYOUT_SPACING - ui.spacing().item_spacing.y);

        if let Some(notes) = &self.updater.notes {
            let doc = self.notes_doc.get(notes);
            egui::ScrollArea::vertical()
                .max_height(220.0)
                .show_qt(ui, |ui| caspar_common::markdown::show(ui, doc));
        }

        if self.updater.busy {
            let bar = match self.updater.progress {
                Some(p) => egui::ProgressBar::new(p as f32 / 100.0).show_percentage(),
                None => egui::ProgressBar::new(0.0).animate(true),
            };
            ui.add(bar);
        }

        let mut action = Action::None;
        // QDialogButtonBox: five action-role buttons and Close, in the
        // platform's order (macOS puts the actions left and Close right).
        // Install and Put Back are hidden until there is an installation to
        // update; Esc closes.
        use caspar_common::button_box::{ButtonBoxSpec, ButtonRole, StandardButton};
        let mut spec = ButtonBoxSpec::new(&[StandardButton::Close]);
        let b_check = spec.add_button("Check Now", ButtonRole::Action);
        let b_download = spec.add_button(self.updater.download_label.clone(), ButtonRole::Action);
        let (b_install, b_previous) = if buttons.install_visible {
            (
                Some(spec.add_button("Install and Restart", ButtonRole::Action)),
                Some(spec.add_button("Put Back Previous Build", ButtonRole::Action)),
            )
        } else {
            (None, None)
        };
        if let (Some(install), Some(previous)) = (b_install, b_previous) {
            spec.set_tooltip(
                install,
                "Close the client, copy the downloaded build over this installation, and start it again.\n\nOnly available once a download has been verified against the checksum the\nrelease published. The build you are running is kept so it can be put back.",
            );
            spec.set_tooltip(previous, self.updater.previous_tooltip());
        }
        let b_reveal = spec.add_button("Show Download", ButtonRole::Action);
        let enabled = |i: usize| match i {
            i if i == b_check => buttons.check,
            i if i == b_download => buttons.download,
            i if Some(i) == b_install => buttons.install,
            i if Some(i) == b_previous => buttons.previous,
            i if i == b_reveal => buttons.reveal,
            _ => true,
        };
        let mut button_box =
            caspar_common::dialog::ButtonBox::new(&spec).keys(self.confirm.is_none());
        for i in 0..spec.buttons.len() {
            button_box = button_box.enabled(i, enabled(i));
        }
        let r = button_box.show(ui);
        match r.clicked {
            Some(i) if i == b_check => self.check(&ctx),
            Some(i) if i == b_download => self.download(&ctx),
            Some(i) if Some(i) == b_install => {
                if let Some(confirm) = self.updater.prepare_install() {
                    self.confirm = Some((confirm, true));
                }
            }
            Some(i) if Some(i) == b_previous => {
                if let Some(confirm) = self.updater.prepare_restore() {
                    self.confirm = Some((confirm, false));
                }
            }
            Some(i) if i == b_reveal => {
                platform::open_folder(&self.updater.env.staging_folder());
            }
            _ => {}
        }
        if r.rejected {
            self.cancel_download();
            action = Action::Close;
        }

        if let Some((confirm, install)) = self.confirm.clone() {
            match self::confirm(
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
    /// The notes, parsed once per text.
    notes_doc: caspar_common::markdown::Cached,
    percent: Option<u8>,
    ask_install: Option<String>,
    ask_switch: Option<(String, String)>,
    ask_stop: bool,
    cancel: Option<Arc<AtomicBool>>,
    /// Choose... was pressed: the host asks for a folder
    /// ([`Self::take_choose_parent`]).
    choose_parent: bool,
}

/// The folder picker's title for Choose... (`getExistingDirectory`).
pub const INSTALL_INTO_TITLE: &str = "Install Into";

impl ServerDownloadDialog {
    /// Choose... beside "Install into" was pressed: the host shows a folder
    /// picker titled [`INSTALL_INTO_TITLE`] starting at the field's folder,
    /// and puts a chosen folder in with [`Self::set_parent_folder`].
    pub fn take_choose_parent(&mut self) -> Option<String> {
        std::mem::take(&mut self.choose_parent).then(|| self.download.parent_folder.clone())
    }

    /// What the folder picker chose, written with native separators.
    pub fn set_parent_folder(&mut self, folder: &str) {
        if !folder.is_empty() {
            self.download.parent_folder = platform::to_native_separators(folder);
        }
    }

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
            notes_doc: Default::default(),
            percent: None,
            ask_install: None,
            ask_switch: None,
            ask_stop: false,
            cancel: None,
            choose_parent: false,
        };
        dialog.refresh(None);
        dialog
    }

    /// `ServerDownloadDialog::reject` (Close, Esc or the title bar's close):
    /// asks before stopping a download, refuses while unpacking, otherwise
    /// closes.
    pub fn reject(&mut self) -> Action {
        let busy = self.download.busy;
        self.reject_while(busy)
    }

    fn reject_while(&mut self, busy: bool) -> Action {
        if self.cancel.is_some() {
            self.ask_stop = true;
            Action::None
        } else if busy {
            self.download.said = Said {
                text: "Unpacking - this window closes once it is done.".into(),
                problem: false,
            };
            Action::None
        } else {
            Action::Close
        }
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
        // labelCurrent: Qt::TextSelectableByMouse.
        ui.add(
            egui::Label::new(self.download.current_text())
                .wrap()
                .selectable(true),
        );

        // The dialog's QVBoxLayout gives the builds tree and the notes the
        // height the rest leaves, 3:2 (`addWidget(treeBuilds, 3)`,
        // `addWidget(textNotes, 2)`); both are framed views as wide as the
        // dialog. Below them: the check box, the three option rows (22 + 18 +
        // 18 px), what was said, and the button row.
        let spacing = caspar_common::dialog::QT_LAYOUT_SPACING;
        let line = caspar_common::dialog::qt_line_height(ui);
        let said_lines = self.download.said.text.lines().count() as f32;
        let below = 18.0
            + (22.0 + 18.0 + 18.0 + 2.0 * spacing)
            + said_lines * line
            + if busy { 18.0 + spacing } else { 0.0 }
            + 23.0
            + spacing * 4.0;
        let views = (ui.available_height() - below - spacing * 2.0).max(120.0);
        let tree_height = (views * 3.0 / 5.0).round();
        let notes_height = views - tree_height;
        let width = ui.available_width();
        let frame = |ui: &mut egui::Ui, height: f32, add: &mut dyn FnMut(&mut egui::Ui)| {
            let rest = ui.visuals().widgets.inactive;
            egui::Frame::new()
                .inner_margin(1.0)
                .fill(ui.visuals().extreme_bg_color)
                .stroke(rest.bg_stroke)
                .show(ui, |ui| {
                    ui.set_width(width - 2.0);
                    ui.set_height(height - 2.0);
                    add(ui);
                })
                .response
        };
        // The builds are one QTreeWidget, one Tab stop with the focus on open: its rows take
        // clicks but not the focus. Build stretches; Published and Size fit their text.
        let mut builds_rect = egui::Rect::NOTHING;
        frame(ui, tree_height, &mut |ui| {
            let builds = egui::ScrollArea::vertical()
                .id_salt("server-builds")
                .auto_shrink([false, false])
                .max_height(tree_height - 2.0)
                .show_qt(ui, |ui| {
                    let fit = |ui: &egui::Ui, texts: &mut dyn Iterator<Item = String>| {
                        texts
                            .map(|t| caspar_common::qt_grid::text_width(ui, &t) + 12.0)
                            .fold(0.0, f32::max)
                    };
                    let rows = self.download.rows();
                    let published = fit(
                        ui,
                        &mut std::iter::once("Published".to_string()).chain(
                            rows.iter().filter_map(|r| match r {
                                Row::Build { published, .. } => Some(published.to_string()),
                                Row::Heading(_) => None,
                            }),
                        ),
                    );
                    let size = fit(
                        ui,
                        &mut std::iter::once("Size".to_string()).chain(rows.iter().filter_map(
                            |r| match r {
                                Row::Build { size, .. } => Some(size.to_string()),
                                Row::Heading(_) => None,
                            },
                        )),
                    );
                    let build = (ui.available_width() - published - size).max(80.0);
                    egui::Grid::new("server-build-grid")
                        .num_columns(3)
                        .striped(true)
                        .spacing([0.0, 0.0])
                        .min_row_height(line)
                        .show(ui, |ui| {
                            for (text, w) in
                                [("Build", build), ("Published", published), ("Size", size)]
                            {
                                // Qt header sections: text left, 5 px in.
                                let (rect, _) = ui
                                    .allocate_exact_size(egui::vec2(w, 23.0), egui::Sense::hover());
                                let label_ui = &mut ui.new_child(
                                    egui::UiBuilder::new()
                                        .max_rect(rect.shrink2(egui::vec2(5.0, 0.0)))
                                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                                );
                                label_ui.label(text);
                            }
                            ui.end_row();
                            let mut chosen = None;
                            for row in rows {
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
                                                )
                                                .sense(egui::Sense::CLICK),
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
            builds_rect = builds.inner_rect;
        });
        caspar_common::os_window::focus_on_open(caspar_common::focus::tab_stop(
            ui,
            builds_rect,
            ui.scope_id().with("server-builds-tree"),
            "Builds",
        ));

        if ui
            .checkbox(
                &mut self.download.show_prereleases,
                "Show pre-releases (release candidates and betas)",
            )
            .changed()
        {
            self.notes = self.download.choose(self.download.chosen);
        }

        // The release notes are a read-only QTextEdit: a Tab stop.
        let doc = self.notes_doc.get(&self.notes);
        let mut notes_rect = egui::Rect::NOTHING;
        frame(ui, notes_height, &mut |ui| {
            let notes = egui::ScrollArea::vertical()
                .id_salt("server-notes")
                .auto_shrink([false, false])
                .max_height(notes_height - 2.0)
                .show_qt(ui, |ui| caspar_common::markdown::show(ui, doc));
            notes_rect = notes.inner_rect;
        });
        caspar_common::focus::tab_stop(
            ui,
            notes_rect,
            ui.scope_id().with("server-notes-text"),
            "Release notes",
        );

        ui.add_enabled_ui(!busy, |ui| {
            // The options QGridLayout: the label, the field stretching, then
            // Choose...; the check boxes under the field.
            let field_x = ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = spacing;
                ui.label("Install into");
                let x = ui.cursor().left();
                let choose = caspar_common::dialog::push_button(ui, "Choose...");
                let choose_width = caspar_common::dialog::push_button_size(
                    ui,
                    "Choose...",
                    egui::vec2(75.0, 23.0),
                    caspar_common::dialog::PushKind::Plain,
                )
                .x;
                ui.add(
                    caspar_common::text_field::TextField::singleline(&mut self.download.parent_folder)
                        .desired_width(ui.available_width() - choose_width - spacing),
                )
                .qt_tooltip("Each build gets a new folder of its own inside this one. Nothing in it is replaced.");
                if ui.add(choose).clicked() {
                    self.choose_parent = true;
                }
                x
            })
            .inner;
            let indent = field_x - ui.cursor().left();
            let has_config = self.download.has_config();
            let tooltip = self.download.keep_config_tooltip();
            ui.horizontal(|ui| {
                ui.add_space(indent);
                ui.add_enabled(
                    has_config,
                    egui::Checkbox::new(&mut self.download.keep_config, "Keep this server's casparcg.config (a dated backup is written beside it first)"),
                )
                .qt_tooltip(tooltip);
            });
            let point = format!("Point '{}' at the new folder when it is installed", self.download.device_name);
            ui.horizontal(|ui| {
                ui.add_space(indent);
                ui.checkbox(&mut self.download.point_server, point)
                    .qt_tooltip("Changes the server folder in Settings \u{2192} Servers. The running server is not stopped: that is asked separately.");
            });
        });

        if busy {
            ui.add(match self.percent {
                Some(p) => egui::ProgressBar::new(p as f32 / 100.0),
                None => egui::ProgressBar::new(0.0).animate(true),
            });
        }
        said(ui, &self.download.said);

        let mut action = Action::None;
        // Plain QPushButtons: Refresh List, Open Folder, a stretch, Download
        // and Install (setDefault), Close. Esc rejects like Close.
        let row = caspar_common::button_box::FixedRow::new()
            .button("Refresh List")
            .button("Open Folder")
            .stretch()
            .button("Download and Install")
            .as_default()
            .button("Close");
        let can = [
            !busy && !self.download.listing,
            !self.download.installed_folder.is_empty(),
            !busy && self.download.chosen.is_some(),
            true,
        ];
        let asking = self.ask_install.is_some() || self.ask_switch.is_some() || self.ask_stop;
        let r = caspar_common::dialog::fixed_row(ui, &row, &|i| can[i], !asking, false);
        let close = r.rejected || r.clicked == Some(3);
        match r.clicked {
            Some(0) => self.refresh(Some(&ctx)),
            Some(1) => {
                platform::open_folder(&self.download.installed_folder);
            }
            Some(2) => {
                if let Some(plan) = self.download.prepare_install() {
                    self.ask_install = Some(plan.question);
                }
            }
            _ => {}
        }
        if close {
            action = self.reject_while(busy);
        }

        if let Some(text) = self.ask_install.clone() {
            match question(&ctx, "server-install", "Download and Install", &text, false) {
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
                true,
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
                false,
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

/// The box `BugReport::show` puts up for what was collected.
pub fn bug_report_message(shown: &Shown) -> caspar_common::button_box::MessageSpec {
    use caspar_common::button_box::{ButtonRole, Icon, MessageSpec, StandardButton};
    if shown.warning {
        return MessageSpec::standard(
            Icon::Warning,
            "Bug Report",
            shown.text.clone(),
            &[StandardButton::Ok],
            None,
        );
    }
    let mut spec = MessageSpec::new("Bug Report");
    spec.icon = Icon::Information;
    spec.text = shown.text.clone();
    spec.informative = shown.informative.clone();
    spec.add_button("Open Folder", ButtonRole::Action);
    spec.add_standard(StandardButton::Close);
    spec
}

/// Help -> Collect a Bug Report: collects on a worker thread, then shows where
/// it went with a button that opens the folder.
pub struct BugReportDialog {
    result: Arc<Mutex<Option<Shown>>>,
    sounded: bool,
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
        BugReportDialog {
            result,
            sounded: false,
        }
    }

    /// The box to show once collecting is done: `QMessageBox` "Bug Report",
    /// Information (or Warning when nothing was collected), the text and
    /// informative text, Open Folder (action role) and Close (OK on the
    /// warning). `None` while it collects.
    pub fn message(&self) -> Option<(caspar_common::button_box::MessageSpec, String)> {
        let shown = self.result.lock().unwrap().clone()?;
        Some((bug_report_message(&shown), shown.folder))
    }

    /// The result is shown: from then on the title bar's close answers the
    /// box (its escape button), as a QMessageBox's does.
    pub fn answered(&self) -> bool {
        self.result.lock().is_ok_and(|r| r.is_some())
    }

    /// Draws the dialog for one frame.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let Some(shown) = self.result.lock().unwrap().clone() else {
            ui.label("Collecting a bug report...");
            ui.add(egui::ProgressBar::new(0.0).animate(true));
            return Action::None;
        };
        if !std::mem::replace(&mut self.sounded, true) {
            // The result is a QMessageBox (Warning or Information): Qt plays
            // its system sound as it appears (item 428).
            use caspar_common::button_box::Icon;
            let icon = if shown.warning {
                Icon::Warning
            } else {
                Icon::Information
            };
            caspar_common::attention::message_box_shown(ui.ctx(), icon);
        }
        // The result is a QMessageBox: an alert to screen readers.
        caspar_common::attention::alert_window(ui);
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
        // The C++ shows this as a QMessageBox: Open Folder (action role) and
        // Close, in the platform's order; Esc presses Close.
        use caspar_common::button_box::{ButtonBoxSpec, ButtonRole, StandardButton};
        // Nothing collected: a warning box with the OK Qt adds itself.
        let close = if shown.warning {
            StandardButton::Ok
        } else {
            StandardButton::Close
        };
        let mut spec = ButtonBoxSpec::new(&[close]);
        let open =
            (!shown.folder.is_empty()).then(|| spec.add_button("Open Folder", ButtonRole::Action));
        let r = caspar_common::dialog::ButtonBox::new(&spec).show(ui);
        // A QMessageBox closes on any of its buttons; BugReport::show then
        // opens the folder when that was the one.
        let open_clicked = r.clicked.is_some() && r.clicked == open;
        if open_clicked {
            platform::open_folder(&shown.folder);
        }
        if r.rejected || r.accepted || open_clicked {
            action = Action::Close;
        }
        action
    }
}
