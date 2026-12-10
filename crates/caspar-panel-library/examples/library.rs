//! The Library panel in a window, with mock data.
//!
//!     cargo run -p caspar-panel-library --example library

use caspar_common::qt_chrome::QtScrollArea as _;
use caspar_panel_library::mock::MockViewModel;
use caspar_panel_library::{DeviceModel, LibraryDrag, LibraryModel, LibraryPanel, PresetModel};

fn view_model() -> MockViewModel {
    let mut vm = MockViewModel::new();
    vm.devices = vec![
        DeviceModel {
            name: "Studio".into(),
            address: "10.0.0.1".into(),
            shadow: "No".into(),
            ..DeviceModel::default()
        },
        DeviceModel {
            name: "Backup".into(),
            address: "10.0.0.2".into(),
            shadow: "No".into(),
            ..DeviceModel::default()
        },
    ];
    let mut id = 0;
    let mut add = |name: &str, device: &str, kind: &str, timecode: &str, size: i64| {
        id += 1;
        vm.library.push(LibraryModel {
            size,
            timestamp: Some(format!("2025{:02}01120000", 1 + id % 12)),
            ..LibraryModel::new(id, name, name, device, kind, 0, timecode)
        });
    };
    for i in 0..400 {
        let device = if i % 3 == 0 { "Backup" } else { "Studio" };
        add(
            &format!("CLIPS/clip_{i:03}"),
            device,
            "MOVIE",
            &format!("00:{:02}:{:02}:00", i % 60, (i * 7) % 60),
            1_000_000 * (i as i64 % 37),
        );
    }
    add("AMB", "Studio", "MOVIE", "00:00:10:00", 6_445_960);
    add("jingle", "Studio", "AUDIO", "00:00:05:00", 80_000);
    add("logo", "Studio", "STILL", "", 20_000);
    add("lower3rd", "Studio", "TEMPLATE", "", -1);
    add("scores", "Studio", "DATA", "", -1);
    vm.presets.push(PresetModel {
        id: 1,
        name: "Opening".into(),
        value: "<items/>".into(),
    });
    vm
}

struct App {
    panel: LibraryPanel<MockViewModel>,
    log: Vec<String>,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::right("bus")
            .default_size(320.0)
            .show(ui, |ui| {
                ui.heading("Event bus");
                let dropped = ui
                    .label("Drop library items here")
                    .dnd_release_payload::<LibraryDrag>();
                if let Some(drag) = dropped {
                    self.log
                        .push(format!("dropped {}: {}", drag.mime, drag.data));
                }
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .show_qt(ui, |ui| {
                        for line in &self.log {
                            ui.monospace(line);
                        }
                    });
            });
        egui::CentralPanel::default().show(ui, |ui| self.panel.ui(ui));

        for event in MockViewModel::deliver(&mut self.panel) {
            self.log.push(format!("{event:?}"));
        }
    }
}

fn main() -> eframe::Result {
    let mut panel = LibraryPanel::new(view_model());
    for address in ["10.0.0.1", "10.0.0.2"] {
        panel.on_device_added(address);
    }
    eframe::run_native(
        "Library",
        eframe::NativeOptions {
            renderer: eframe::Renderer::Glow,
            ..Default::default()
        },
        Box::new(|_| {
            Ok(Box::new(App {
                panel,
                log: Vec::new(),
            }))
        }),
    )
}
