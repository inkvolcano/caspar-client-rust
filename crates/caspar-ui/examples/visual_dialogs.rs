//! The Rust half of `tests/visual/dialogs`: opens each dialog, message box
//! and input box the way the client does, each in its own system window
//! (`caspar_common::os_window`), and saves a picture of that window's client
//! area per dialog, as the C++ half grabs each `QDialog`.
//!
//! ```text
//! HOME=<fixture home> VISUAL_SCALE=1 cargo run -p caspar-ui --example visual_dialogs -- <out-dir> [name...]
//! ```
//!
//! `tests/visual/dialogs/capture.sh` runs it beside the C++ harness on the
//! same fixture home; see `docs/visual/dialogs.md`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use caspar_common::button_box::{MessageSpec, StandardButton};
use caspar_common::dialog::{self, MessageBox};
use caspar_common::os_window::OsWindow;
use caspar_core::client::DatabaseSource;
use caspar_ops::ui::dialogs::{FindReplaceWindow, ReadinessWindow};
use caspar_panel_inspector::key_value_dialog::KeyValueDialog;
use caspar_panel_library::presets::PresetDialog;
use caspar_panel_rundown::open_from_url::OpenRundownFromUrlDialog;
use caspar_panel_settings::device_dialog::ImportDeviceDialog;
use caspar_panel_settings::info_dialogs::WhatsNewDialog;
use caspar_panel_settings::mock::MemoryBackend;
use caspar_panel_status::log_viewer::LogViewer;
use caspar_ui::host::help::{Help, CHANGES_HTML};
use caspar_ui::services::Services;
use caspar_ui::theme::{self, Theme};
use eframe::egui::{self, Id};

/// Every scene: its name (the picture's) and the id of its window.
const SCENES: &[&str] = &[
    "about",
    "help",
    "whats-new",
    "update",
    "log-viewer",
    "preset",
    "import-servers",
    "key-value",
    "open-from-repository",
    "server-download",
    "input-auto-loop-delay",
    "input-timed-lock",
    "input-save-layout",
    "input-as-run-day",
    "box-information",
    "box-warning",
    "box-question",
    "box-question-three",
    "box-bug-report",
    "find-replace",
    "readiness",
];

enum Open {
    None,
    Preset(PresetDialog),
    Import(ImportDeviceDialog),
    KeyValue(KeyValueDialog),
    Repository(OpenRundownFromUrlDialog),
    Input(i32, String, usize),
    Box(MessageBox),
    Find(FindReplaceWindow),
    Readiness(ReadinessWindow),
}

struct Capture {
    services: Services,
    help: Help,
    out: PathBuf,
    scenes: Vec<String>,
    at: usize,
    frame: u32,
    open: Open,
    window: Id,
    title: String,
    name: String,
    warmup: u32,
    pending: Arc<Mutex<bool>>,
}

impl Capture {
    fn start(&mut self) {
        let name = self.scenes[self.at].clone();
        caspar_common::geometry_dump::set_scene(Some(&name));
        self.name = name.clone();
        self.help = Help::new(Some(&self.services));
        self.open = Open::None;
        let title_id = |title: &str| Id::unique(Some(title));
        let server = self.services.core.database.get_devices()[0].name.clone();
        self.title = match name.as_str() {
            "about" => caspar_panel_settings::info_dialogs::ABOUT_TITLE.to_string(),
            "help" => "Help".into(),
            "whats-new" => "What's New".into(),
            "update" => caspar_updater::ui::UpdateDialog::title().into(),
            "log-viewer" => "Client Log".into(),
            "preset" => "Save Preset".into(),
            "import-servers" => "Import CasparCG Servers".into(),
            "key-value" => "New HTTP GET Data".into(),
            "open-from-repository" => caspar_panel_rundown::open_from_url::WINDOW_TITLE.into(),
            "server-download" => format!("Download CasparCG Server - {server}"),
            "input-auto-loop-delay" => "Auto-Loop Delay".into(),
            "input-timed-lock" => "Timed Channel Lock".into(),
            "input-save-layout" => "Save Layout".into(),
            "input-as-run-day" => "Export As-Run Log".into(),
            "box-information" => "Rundown Versions".into(),
            "box-warning" => "Put Back".into(),
            "box-question" => "Stop Download".into(),
            "box-bug-report" => "Bug Report".into(),
            "find-replace" => "Find and Replace".into(),
            "readiness" => "Check Before Going Live".into(),
            _ => "Server Config".into(),
        };
        self.window = match name.as_str() {
            "about" => {
                self.help.about = true;
                title_id(caspar_panel_settings::info_dialogs::ABOUT_TITLE)
            }
            "help" => {
                self.help.view_help = true;
                title_id("Help")
            }
            "whats-new" => {
                self.help.whats_new = Some(WhatsNewDialog::new(
                    &MemoryBackend::new(),
                    Some(CHANGES_HTML),
                ));
                title_id("What's New")
            }
            "update" => {
                self.help.open_update();
                title_id(caspar_updater::ui::UpdateDialog::title())
            }
            "log-viewer" => {
                let home = PathBuf::from(std::env::var("HOME").expect("HOME"));
                self.help.log = Some(LogViewer::new(
                    caspar_log::file::log_folder(&home.join(".CasparCG/Client")),
                    chrono::Local::now().date_naive(),
                ));
                title_id("Client Log")
            }
            "preset" => {
                let mut d = PresetDialog::new();
                d.open();
                self.open = Open::Preset(d);
                title_id("Save Preset")
            }
            "import-servers" => {
                let file = std::env::var("VISUAL_IMPORT_FILE").unwrap_or_default();
                let text = std::fs::read_to_string(file).unwrap_or_default();
                self.open = Open::Import(ImportDeviceDialog::new(&text));
                title_id("Import CasparCG Servers")
            }
            "key-value" => {
                self.open = Open::KeyValue(KeyValueDialog::new("New HTTP GET Data"));
                Id::unique(("key-value-dialog", "New HTTP GET Data"))
            }
            "open-from-repository" => {
                self.open = Open::Repository(OpenRundownFromUrlDialog::new(""));
                Id::unique("open_rundown_from_url_dialog")
            }
            "server-download" => {
                self.help.open_server_download(&server);
                Id::unique(("server-download", server.as_str()))
            }
            n if n.starts_with("input-") => {
                self.open = Open::Input(10, String::new(), 0);
                Id::unique(("visual-input", n))
            }
            "find-replace" => {
                self.open = Open::Find(FindReplaceWindow::default());
                title_id("Find and Replace")
            }
            "readiness" => {
                self.open = Open::Readiness(ReadinessWindow::default());
                title_id("Check Before Going Live")
            }
            n if n.starts_with("box-") => {
                let spec = match n {
                    "box-bug-report" => caspar_updater::ui::bug_report_message(
                        &caspar_updater::bug_report::Shown {
                            warning: false,
                            text: "Collected to\n/tmp/CasparCG Bug Report/bug-report.zip".into(),
                            informative: "Send that file with a line on what you were doing when it happened.\n\nTokens, API keys and passwords were removed from the database copy.\n\nzipped".into(),
                            folder: "/tmp/CasparCG Bug Report".into(),
                        },
                    ),
                    "box-information" => MessageSpec::information(
                        "Rundown Versions",
                        "This rundown has not been saved yet, so it has no versions.",
                    ),
                    "box-warning" => {
                        MessageSpec::warning("Put Back", "That version could not be read.")
                    }
                    "box-question" => MessageSpec::question(
                        "Stop Download",
                        "Stop the download? What has arrived so far is thrown away.",
                        &[StandardButton::Yes, StandardButton::No],
                        None,
                    ),
                    _ => MessageSpec::question(
                        "Server Config",
                        "Save the changes to casparcg.config?",
                        &[
                            StandardButton::Save,
                            StandardButton::Discard,
                            StandardButton::Cancel,
                        ],
                        Some(StandardButton::Save),
                    ),
                };
                self.open = Open::Box(MessageBox::new(spec));
                Id::unique(("visual-box", n))
            }
            other => panic!("unknown scene {other}"),
        };
    }

    fn draw(&mut self, ctx: &egui::Context) {
        let name = self.name.clone();
        let _ = self.help.ui(ctx);
        let window = self.window;
        match &mut self.open {
            Open::None => {}
            Open::Preset(d) => {
                let _ = d.show(ctx);
            }
            Open::Import(d) => {
                // As Settings draws it (`SettingsDialog::child_ui`).
                let _ = OsWindow::new("Import CasparCG Servers")
                    .default_size([680.0, 520.0])
                    .modal(true)
                    .show(ctx, |ui| d.ui(ui));
            }
            Open::KeyValue(d) => {
                let _ = d.show(ctx);
            }
            Open::Repository(d) => {
                let _ = d.ui(ctx);
            }
            Open::Input(number, text, item) => {
                let _ = match name.as_str() {
                    "input-auto-loop-delay" => dialog::input_box(
                        ctx,
                        window,
                        "Auto-Loop Delay",
                        "Seconds between fires:",
                        |ui| {
                            ui.add_sized(
                                [ui.available_width(), 22.0],
                                egui::DragValue::new(number).range(1..=3600),
                            )
                        },
                    ),
                    "input-timed-lock" => dialog::input_box(
                        ctx,
                        window,
                        "Timed Channel Lock",
                        "Lock Ch1 for how many minutes?",
                        |ui| {
                            *number = (*number).min(5);
                            ui.add_sized(
                                [ui.available_width(), 22.0],
                                egui::DragValue::new(number).range(1..=120),
                            )
                        },
                    ),
                    "input-save-layout" => {
                        dialog::input_box(ctx, window, "Save Layout", "Name this layout:", |ui| {
                            ui.add(egui::TextEdit::singleline(text).desired_width(f32::INFINITY))
                        })
                    }
                    _ => dialog::input_box(
                        ctx,
                        window,
                        "Export As-Run Log",
                        "Day to export:",
                        |ui| {
                            let days = ["2026-12-10", "2026-12-09"];
                            let width = ui.available_width();
                            egui::ComboBox::from_id_salt("visual-day")
                                .width(width)
                                .selected_text(days[*item])
                                .show_ui(ui, |ui| {
                                    for (i, day) in days.iter().enumerate() {
                                        ui.selectable_value(item, i, *day);
                                    }
                                })
                                .response
                        },
                    ),
                };
            }
            Open::Box(b) => {
                let _ = b.show(ctx, window);
            }
            Open::Find(w) => {
                let _ = w.show(ctx, &mut [], None, &mut Vec::new());
            }
            Open::Readiness(w) => {
                let _ = w.show(ctx, None, &mut false);
            }
        }
    }
}

impl eframe::App for Capture {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default().show(ui, |_| {});
        if *self.pending.lock().unwrap() {
            // The picture is of a later frame: keep drawing the dialog.
            self.draw(&ctx);
            ctx.request_repaint();
            return;
        }
        if self.warmup > 0 {
            // The main window's first frames: it is shown after the first.
            self.warmup -= 1;
            ctx.request_repaint();
            return;
        }
        if self.frame == 0 {
            if self.at == self.scenes.len() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            self.start();
        }
        self.draw(&ctx);
        self.frame += 1;
        if self.frame == frames() {
            let path = self.out.join(format!("{}.png", self.scenes[self.at]));
            let pending = self.pending.clone();
            *pending.lock().unwrap() = true;
            let title = self.title.clone();
            // The window's client area as X has it (eframe does not take
            // pictures of immediate viewports): `import` of the window the
            // window manager-less Xvfb shows under that title.
            #[allow(
                clippy::disallowed_methods,
                reason = "runs on its own thread, never the frame's"
            )]
            std::thread::spawn(move || {
                let id = std::process::Command::new("xdotool")
                    .args(["search", "--onlyvisible", "--name"])
                    .arg(format!("^{}$", regex_escape(&title)))
                    .output()
                    .ok()
                    .and_then(|o| String::from_utf8(o.stdout).ok())
                    .and_then(|s| s.lines().last().map(str::to_string));
                match id {
                    Some(id) => {
                        let _ = std::process::Command::new("import")
                            .args(["-window", &id])
                            .arg(&path)
                            .status();
                        println!("{} {title}", path.display());
                    }
                    None => eprintln!("no window titled {title}"),
                }
                *pending.lock().unwrap() = false;
            });
            self.frame = 0;
            self.at += 1;
        }
        ctx.request_repaint();
    }
}

fn main() -> eframe::Result {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "visual-dialogs".into()));
    let only: Vec<String> = args.collect();
    let scenes: Vec<String> = SCENES
        .iter()
        .filter(|s| only.is_empty() || only.iter().any(|o| o == *s))
        .map(|s| s.to_string())
        .collect();
    std::fs::create_dir_all(&out).expect("out dir");
    let home = std::env::var("HOME").expect("HOME");
    caspar_log::logger::init(&PathBuf::from(&home).join(".CasparCG/Client"));
    let database = PathBuf::from(home).join(".CasparCG/Client/Database.s3db");
    let services = Services::start(&DatabaseSource::File(database)).expect("database");
    let db = services.core.database.clone();
    let theme_name = db.get_configuration_by_name("Theme").value;
    let font = db.get_configuration_by_name("FontSize").value;
    let scale: f32 = std::env::var("VISUAL_SCALE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1.0);
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1400.0, 1000.0])
            .with_position([0.0, 0.0]),
        // glow, as visual_settings: with wgpu also enabled eframe defaults to
        // wgpu, which finds no Vulkan driver under Xvfb.
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "visual dialogs",
        native,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(theme::fonts());
            caspar_ui::install_image_loaders(&cc.egui_ctx);
            theme::apply(
                &cc.egui_ctx,
                Theme::from_config(&theme_name),
                theme::font_size(&font),
            );
            cc.egui_ctx.set_zoom_factor(scale);
            let help = Help::new(Some(&services));
            Ok(Box::new(Capture {
                services,
                help,
                out,
                scenes,
                at: 0,
                frame: 0,
                open: Open::None,
                window: Id::NULL,
                title: String::new(),
                name: String::new(),
                warmup: std::env::var("VISUAL_WARMUP")
                    .ok()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0),
                pending: Arc::new(Mutex::new(false)),
            }))
        }),
    )
}

fn regex_escape(text: &str) -> String {
    text.chars()
        .flat_map(|c| {
            if "\\.^$|?*+()[]{}".contains(c) {
                vec!['\\', c]
            } else {
                vec![c]
            }
        })
        .collect()
}

/// Frames each dialog is drawn before its picture (`VISUAL_FRAMES`, 20).
fn frames() -> u32 {
    std::env::var("VISUAL_FRAMES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(20)
}
