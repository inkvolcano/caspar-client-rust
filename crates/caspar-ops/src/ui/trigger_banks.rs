//! The Trigger Banks panel: the B1-B9 indicators and a row per assigned bank.

use egui::{Align, Button, Layout, RichText, Sense, Ui, Vec2};

use super::{channel_color, rgba};
use crate::host::ConfigStore;
use crate::trigger_banks::{row_sizes, TriggerBanks, BANK_COUNT, MIN_HEIGHTS};

/// The Trigger Banks panel.
pub struct TriggerBanksPanel {
    /// The banks.
    pub banks: TriggerBanks,
}

impl TriggerBanksPanel {
    /// A panel over `banks`.
    pub fn new(banks: TriggerBanks) -> Self {
        Self { banks }
    }

    /// Draws the panel for one frame.
    pub fn ui(&mut self, ui: &mut Ui, config: &mut dyn ConfigStore) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Trigger Banks").strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button("\u{2261}", |ui| {
                    ui.menu_button("Minimum Height", |ui| {
                        for h in MIN_HEIGHTS {
                            let text = if h == 0 {
                                "None".to_string()
                            } else {
                                format!("{h} px")
                            };
                            if ui.radio(self.banks.min_height == h, text).clicked() {
                                self.banks.set_min_height(config, h);
                                ui.close();
                            }
                        }
                    });
                    ui.separator();
                    if ui.button(self.banks.collapse_action_text()).clicked() {
                        self.banks.toggle_collapse();
                        ui.close();
                    }
                })
                .response
                .accessible_name("Menu");
            });
        });
        if self.banks.collapsed {
            return;
        }
        ui.set_min_height(self.banks.min_height as f32);
        if self.banks.show_bank_icons {
            ui.horizontal(|ui| {
                let width = ((ui.available_width() - 4.0 * (BANK_COUNT - 1) as f32)
                    / BANK_COUNT as f32)
                    .max(16.0);
                for bank in 1..=BANK_COUNT {
                    let (fill, text) = if self.banks.is_lit(bank) {
                        (rgba(255, 165, 0, 220), egui::Color32::WHITE)
                    } else {
                        // The original's grey on grey (100 on 60) vanishes
                        // on the Light theme; the unlit label stays dim but
                        // readable (item 121).
                        let fill = rgba(60, 60, 60, 200);
                        let under = ui.visuals().panel_fill;
                        let text = caspar_common::contrast::readable_text_egui(
                            egui::Color32::from_gray(170),
                            fill,
                            under,
                        );
                        (fill, text)
                    };
                    // An indicator (a QLabel in the original), not a button:
                    // read out as text with its state. Banks are assigned
                    // from the keyboard with the bank hotkeys (Ctrl+1..9).
                    let lit = self.banks.is_lit(bank);
                    ui.add_sized(
                        Vec2::new(width, 20.0),
                        Button::new(
                            RichText::new(format!("B{bank}"))
                                .size(10.0)
                                .strong()
                                .color(text),
                        )
                        .fill(fill)
                        .sense(Sense::hover()),
                    )
                    .indicator(bank_indicator_name(bank, lit));
                }
            });
        }
        let sizes = row_sizes(self.banks.big_bold);
        for entry in self.banks.entries.values() {
            ui.horizontal(|ui| {
                ui.add_sized(
                    Vec2::new(sizes.bank_width as f32, sizes.bank_height as f32),
                    Button::new(
                        RichText::new(format!("B{}", entry.bank))
                            .size(sizes.bank_font as f32)
                            .strong()
                            .color(egui::Color32::WHITE),
                    )
                    .fill(rgba(255, 165, 0, 200))
                    .sense(Sense::hover()),
                )
                .indicator(format!("Bank {}", entry.bank));
                ui.label(
                    RichText::new(&entry.label)
                        .size(sizes.item_font as f32)
                        .color(rgba(200, 200, 200, 200)),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_sized(
                        Vec2::new(sizes.channel_size.0 as f32, sizes.channel_size.1 as f32),
                        Button::new(
                            RichText::new(&entry.channel_text)
                                .size(if self.banks.big_bold { 14.0 } else { 10.0 })
                                .strong()
                                .color(egui::Color32::WHITE),
                        )
                        .fill(channel_color(entry.channel))
                        .sense(Sense::hover()),
                    )
                    .indicator(format!("Channel and layer {}", entry.channel_text));
                });
            });
        }
    }
}

/// A painted badge read out as text with this name.
trait Indicator {
    fn indicator(self, name: String);
}

impl Indicator for egui::Response {
    fn indicator(self, name: String) {
        self.widget_info(|| egui::WidgetInfo::new(egui::accesskit::Role::Label));
        // AccessKit reads a label's text from its value (as egui's own
        // labels carry it), so both are set.
        self.ctx.accesskit_node_builder(self.id, |node| {
            node.set_label(name.clone());
            node.set_value(name);
        });
    }
}

/// What a screen reader says for a B1-B9 indicator.
pub fn bank_indicator_name(bank: i32, lit: bool) -> String {
    if lit {
        format!("Bank {bank}: assigned")
    } else {
        format!("Bank {bank}: empty")
    }
}
