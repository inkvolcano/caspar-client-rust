//! The Action panel in a window, filled with the 13 sample tiles the
//! original's constructor has commented out.
//!
//!     cargo run -p caspar-panel-action --example action

use caspar_panel_action::{ActionList, ActionPanel, AddActionItemEvent, Theme};
use eframe::egui;

struct App {
    panel: ActionPanel<ActionList>,
    next: usize,
    last: String,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("controls").show(ui, |ui| {
            ui.horizontal(|ui| {
                for theme in Theme::ALL {
                    if ui
                        .selectable_label(self.panel.model.theme == theme, theme.name())
                        .clicked()
                    {
                        self.panel.model.theme = theme;
                    }
                }
                ui.separator();
                if ui.button("Post AddActionItemEvent").clicked() {
                    self.next += 1;
                    let event = AddActionItemEvent::new(&format!("Action {}", self.next));
                    self.panel.model.handle(&event);
                }
                ui.separator();
                ui.label(&self.last);
            });
        });
        egui::CentralPanel::default().show(ui, |ui| {
            let response = self.panel.ui(ui);
            if response.changed {
                self.last = format!("current row: {:?}", response.current);
            }
        });
    }
}

fn main() -> eframe::Result {
    let mut list = ActionList::new(Theme::Flat);
    list.labels = vec!["123456789".to_string(); 13];
    eframe::run_native(
        "Action panel",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([499.0, 260.0]),
            // glow, as the visual parity pictures expect: with wgpu also
            // enabled, eframe would default to wgpu (docs/software-rendering.md).
            renderer: eframe::Renderer::Glow,
            ..Default::default()
        },
        Box::new(|_| {
            Ok(Box::new(App {
                panel: ActionPanel::new(list),
                next: 0,
                last: String::new(),
            }))
        }),
    )
}
