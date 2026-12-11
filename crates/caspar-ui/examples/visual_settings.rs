//! The Rust half of `tests/visual/settings`: draws the Settings dialog
//! (every section and every part), the server dialog (new and edit), the OSC
//! output dialog (new and edit) and the Server Config window over the real
//! database and services, and saves one PNG per view, cut to the dialog.
//!
//! ```text
//! HOME=<fixture home> cargo run -p caspar-ui --example visual_settings -- <out-dir>
//! ```
//!
//! `tests/visual/settings/capture.sh` runs it beside the C++ harness on the
//! same fixture home; see `docs/visual/settings.md`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use caspar_common::os_window::OsWindow;
use caspar_core::client::DatabaseSource;
use caspar_panel_library::PresetDialog;
use caspar_panel_settings::catalog::SECTIONS;
use caspar_panel_settings::device_dialog::{
    DeviceDialog, DeviceForm, OscOutputDialog, OscOutputForm,
};
use caspar_ui::host::server_config::{ServerConfigWindow, ShellServerHost};
use caspar_ui::services::Services;
use caspar_ui::theme::{self, Theme};
use caspar_updater::host::{DeviceModel as Device, Devices};
use caspar_updater::process_control::System;
use eframe::egui;

#[derive(Clone, Debug)]
enum View {
    Settings(usize, usize),
    DeviceNew,
    DeviceEdit,
    OscNew,
    OscEdit,
    ServerConfig,
    Preset,
}

fn slug(text: &str) -> String {
    text.to_lowercase().replace(' ', "-")
}

fn views() -> Vec<(String, View)> {
    let mut out = Vec::new();
    for (s, (section, parts)) in SECTIONS.iter().enumerate() {
        for (p, part) in parts.iter().enumerate() {
            let name = if parts.len() == 1 {
                format!("settings-{}", slug(section))
            } else {
                format!("settings-{}-{}", slug(section), slug(part))
            };
            out.push((name, View::Settings(s, p)));
        }
    }
    out.push(("device-new".into(), View::DeviceNew));
    out.push(("device-edit".into(), View::DeviceEdit));
    out.push(("osc-output-new".into(), View::OscNew));
    out.push(("osc-output-edit".into(), View::OscEdit));
    out.push(("server-config".into(), View::ServerConfig));
    out.push(("preset".into(), View::Preset));
    out
}

/// The device table as the Server Config window reads it.
struct DbDevices(Vec<Device>);
impl Devices for DbDevices {
    fn all(&self) -> Vec<Device> {
        self.0.clone()
    }
    fn set_server_path(&self, _: &str, _: &str) {}
    fn connect_if_disconnected(&self, _: &str) {}
}

enum Child {
    Device(DeviceDialog),
    Osc(OscOutputDialog),
    Config(Box<ServerConfigWindow>, DbDevices),
    Preset(PresetDialog),
}

struct Capture {
    services: Services,
    runtime: tokio::runtime::Runtime,
    out: PathBuf,
    views: Vec<(String, View)>,
    at: usize,
    /// The view being drawn (`at` moves on once its screenshot is asked for).
    shown: usize,
    frame: u32,
    child: Option<Child>,
    /// The dialog window's title, which finds it on the X display.
    title: String,
    pending: Arc<Mutex<bool>>,
    /// The main window's first frames, before a dialog window can open.
    warmup: u32,
}

impl Capture {
    fn start_view(&mut self) {
        let (_, view) = self.views[self.at].clone();
        self.shown = self.at;
        self.child = None;
        caspar_common::geometry_dump::set_scene(Some(&self.views[self.at].0));
        match view {
            View::Settings(section, part) => {
                if !self.services.settings_open() {
                    self.services.open_settings("");
                }
                self.services.with_settings(|_, dialog| {
                    let dialog = dialog.expect("open");
                    dialog.section = section;
                    dialog.part = part;
                });
                self.title = "Settings".into();
            }
            View::DeviceNew | View::DeviceEdit => {
                let form = match view {
                    View::DeviceEdit => self
                        .services
                        .with_settings(|env, _| DeviceForm::edit(&env.backend.devices()[0])),
                    _ => DeviceForm::default(),
                };
                self.title = form.title().to_string();
                self.child = Some(Child::Device(DeviceDialog::new(form)));
            }
            View::OscNew | View::OscEdit => {
                let form = match view {
                    View::OscEdit => self
                        .services
                        .with_settings(|env, _| OscOutputForm::edit(&env.backend.osc_outputs()[0])),
                    _ => OscOutputForm::default(),
                };
                self.title = form.title().to_string();
                self.child = Some(Child::Osc(OscOutputDialog::new(form)));
            }
            View::ServerConfig => {
                let devices = self.services.with_settings(|env, _| env.backend.devices());
                let devices = DbDevices(devices);
                let server = devices.0[0].name.clone();
                let host = ShellServerHost::new(Arc::new(System), self.runtime.handle().clone());
                let window = ServerConfigWindow::open(&server, &devices, host);
                self.title = window.dialog.window_title();
                self.child = Some(Child::Config(Box::new(window), devices));
            }
            View::Preset => {
                let mut dialog = PresetDialog::new();
                dialog.open();
                self.title = "Save Preset".into();
                self.child = Some(Child::Preset(dialog));
            }
        }
    }

    fn draw(&mut self, ctx: &egui::Context) {
        let View::Settings(..) = self.views[self.shown].1 else {
            // The child dialogs are drawn as Settings draws them
            // (`SettingsDialog::child_ui`), or as the shell draws Server Config.
            match self.child.as_mut() {
                Some(Child::Device(dialog)) => {
                    let title = dialog.form.title();
                    self.services.with_settings(|env, _| {
                        OsWindow::new(title)
                            .behaviour(&caspar_common::dialog_behaviour::DEVICE)
                            .show(ctx, |ui| {
                                dialog.ui(ui, env.backend, env.services);
                            });
                    });
                }
                Some(Child::Osc(dialog)) => {
                    let title = dialog.form.title();
                    self.services.with_settings(|env, _| {
                        OsWindow::new(title)
                            .behaviour(&caspar_common::dialog_behaviour::OSC_OUTPUT)
                            .show(ctx, |ui| {
                                dialog.ui(ui, env.backend);
                            });
                    });
                }
                Some(Child::Config(window, devices)) => {
                    window.ui(ctx, devices);
                }
                Some(Child::Preset(dialog)) => {
                    let _ = dialog.show(ctx);
                }
                None => {}
            }
            return;
        };
        self.services.settings_ui(ctx);
    }
}

impl eframe::App for Capture {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default().show(ui, |_| {});
        if *self.pending.lock().unwrap() {
            // The screenshot is of the frame after the request: keep drawing
            // the view it is of.
            self.draw(&ctx);
            ctx.request_repaint();
            return;
        }
        if self.warmup > 0 {
            self.warmup -= 1;
            ctx.request_repaint();
            return;
        }
        if self.frame == 0 {
            if self.at == self.views.len() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            self.start_view();
        }
        self.draw(&ctx);
        self.frame += 1;
        if self.frame == 12 {
            let path = self.out.join(format!("{}.png", self.views[self.at].0));
            let pending = self.pending.clone();
            *pending.lock().unwrap() = true;
            let title = self.title.clone();
            // The dialog's own system window, as X has it (eframe takes no
            // pictures of immediate viewports).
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
    let out = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "visual-settings".into()),
    );
    std::fs::create_dir_all(&out).expect("out dir");
    let home = std::env::var("HOME").expect("HOME");
    let database = PathBuf::from(home).join(".CasparCG/Client/Database.s3db");
    let services = Services::start(&DatabaseSource::File(database)).expect("database");
    let (theme_name, font) = services.with_settings_config();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1400.0, 1000.0]),
        // glow, as the visual parity pictures expect: with wgpu also
        // enabled, eframe would default to wgpu (docs/software-rendering.md).
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "visual settings",
        native,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(theme::fonts());
            theme::apply(
                &cc.egui_ctx,
                Theme::from_config(&theme_name),
                theme::font_size(&font),
            );
            Ok(Box::new(Capture {
                services,
                runtime,
                out,
                views: views(),
                at: 0,
                shown: 0,
                frame: 0,
                child: None,
                title: String::new(),
                warmup: caspar_common::os_window::FIRST_WINDOW_FRAME as u32 + 2,
                pending: Arc::new(Mutex::new(false)),
            }))
        }),
    )
}

trait ConfigRead {
    fn with_settings_config(&self) -> (String, String);
}

impl ConfigRead for Services {
    fn with_settings_config(&self) -> (String, String) {
        let db = &self.core.database;
        (
            db.get_configuration_by_name("Theme").value,
            db.get_configuration_by_name("FontSize").value,
        )
    }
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
