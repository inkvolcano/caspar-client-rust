//! The Settings window over in-memory mock data:
//! `cargo run -p caspar-panel-settings --example settings`.
//! Also shows About, Help, What's New and the Simple Mode icon picker from the
//! menu at the top.

use caspar_panel_settings::host::DeviceModel;
use caspar_panel_settings::host::SettingsBackend;
use caspar_panel_settings::info_dialogs::{self, BuildInfo, SimpleIconDialog, WhatsNewDialog};
use caspar_panel_settings::mock::{MemoryBackend, RecordingServices};
use caspar_panel_settings::rules::{CommonLayoutRules, CommonPanels};
use caspar_panel_settings::settings_dialog::{Env, Outcome, SettingsDialog};

#[derive(PartialEq)]
enum Shown {
    Settings,
    About,
    Help,
    WhatsNew,
    Icon,
}

struct App {
    backend: MemoryBackend,
    services: RecordingServices,
    rules: CommonLayoutRules,
    panels: CommonPanels,
    dialog: Option<SettingsDialog>,
    whats_new: WhatsNewDialog,
    icon: SimpleIconDialog,
    shown: Shown,
    last: String,
}

impl App {
    fn new() -> Self {
        let mut backend = MemoryBackend::new();
        backend.insert_device(&DeviceModel {
            name: "Main".into(),
            address: "10.0.0.20".into(),
            port: 5250,
            password: "secret".into(),
            description: "Studio A".into(),
            version: "2.4.3".into(),
            shadow: "No".into(),
            channels: 2,
            ..Default::default()
        });
        let whats_new = WhatsNewDialog::new(
            &backend,
            Some("<h2>What's new</h2><p>The Rust client.</p><ul><li>egui</li></ul>"),
        );
        App {
            backend,
            services: RecordingServices::default(),
            rules: CommonLayoutRules,
            panels: CommonPanels,
            dialog: None,
            whats_new,
            icon: SimpleIconDialog::new(""),
            shown: Shown::Settings,
            last: String::new(),
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        {
            ui.horizontal(|ui| {
                for (shown, name) in [
                    (Shown::Settings, "Settings"),
                    (Shown::About, "About"),
                    (Shown::Help, "Help"),
                    (Shown::WhatsNew, "What's New"),
                    (Shown::Icon, "Icon"),
                ] {
                    if ui.selectable_label(self.shown == shown, name).clicked() {
                        self.shown = shown;
                    }
                }
                ui.label(&self.last);
            });
        }
        ui.separator();
        match self.shown {
            Shown::Settings => {
                let mut env = Env {
                    backend: &mut self.backend,
                    services: &mut self.services,
                    rules: &self.rules,
                    panels: &self.panels,
                };
                let dialog = self
                    .dialog
                    .get_or_insert_with(|| SettingsDialog::open(&mut env, ""));
                match dialog.ui(ui, &mut env) {
                    Outcome::Open => {}
                    other => {
                        self.last = format!("{other:?}");
                        self.dialog = None;
                    }
                }
            }
            Shown::About => {
                info_dialogs::about_ui(
                    ui,
                    &BuildInfo::current(2, 4, 0, "1"),
                    info_dialogs::AboutStyle::default(),
                );
            }
            Shown::Help => {
                info_dialogs::help_ui(ui);
            }
            Shown::WhatsNew => {
                self.whats_new.ui(ui, &mut self.backend);
            }
            Shown::Icon => {
                if let Some(choice) = self.icon.ui(ui) {
                    self.last = format!("{choice:?}");
                }
            }
        }
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1000.0, 720.0]),
        // glow, as the visual parity pictures expect: with wgpu also
        // enabled, eframe would default to wgpu (docs/software-rendering.md).
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native("Settings", options, Box::new(|_| Ok(Box::new(App::new()))))
}
