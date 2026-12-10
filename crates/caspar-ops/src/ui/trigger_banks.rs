//! The Trigger Banks panel: the B1-B9 indicators and a row per assigned bank.

use egui::{Align, Layout, RichText, Ui, Vec2};

use super::{channel_color, chip, rgba};
use crate::host::ConfigStore;
use crate::trigger_banks::{row_sizes, TriggerBanks, BANK_COUNT, MIN_HEIGHTS};

/// The Trigger Banks panel.
pub struct TriggerBanksPanel {
    /// The banks.
    pub banks: TriggerBanks,
    /// Whether [`TriggerBanksPanel::ui`] draws the title row with the ≡.
    /// The window turns it off: there the title is the dock tab and the ≡
    /// its corner widget ([`TriggerBanksPanel::menu_button`]), as in the
    /// original's `tabWidgetBanks`.
    own_header: bool,
}

impl TriggerBanksPanel {
    /// A panel over `banks`.
    pub fn new(banks: TriggerBanks) -> Self {
        Self {
            banks,
            own_header: true,
        }
    }

    /// Whether the panel draws its own title row ([`TriggerBanksPanel::own_header`]).
    pub fn set_own_header(&mut self, own: bool) {
        self.own_header = own;
    }

    /// The ≡ button and its menu.
    pub fn menu_button(&mut self, ui: &mut Ui, config: &mut dyn ConfigStore) {
        caspar_common::menu::menu_button(ui, "\u{2261}", |ui| {
            caspar_common::panel_layout_menu::ui::entries(ui, "TriggerBanks");
            caspar_common::menu::menu_button(ui, "Minimum Height", |ui| {
                for h in MIN_HEIGHTS {
                    let text = if h == 0 {
                        "None".to_string()
                    } else {
                        format!("{h} px")
                    };
                    if caspar_common::menu::radio_entry(ui, self.banks.min_height == h, text)
                        .clicked()
                    {
                        self.banks.set_min_height(config, h);
                        ui.close();
                    }
                }
            });
            caspar_common::menu::separator(ui);
            if caspar_common::menu::entry(ui, self.banks.collapse_action_text()).clicked() {
                self.banks.toggle_collapse();
                ui.close();
            }
        })
        .response
        .accessible_name("Menu");
    }

    /// Draws the panel for one frame.
    pub fn ui(&mut self, ui: &mut Ui, config: &mut dyn ConfigStore) {
        if self.own_header {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Trigger Banks").strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.menu_button(ui, config);
                });
            });
        }
        if self.banks.collapsed {
            return;
        }
        ui.set_min_height(self.banks.min_height as f32);
        // banksOuterLayout: 4 px apart; the icons 4 px below the header.
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
        if self.banks.show_bank_icons {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                // Nine labels sharing the row (stretch 1 each), 20 px high.
                let width = ((ui.available_width() - 4.0 * (BANK_COUNT - 1) as f32)
                    / BANK_COUNT as f32)
                    .max(16.0);
                for bank in 1..=BANK_COUNT {
                    let (fill, text) = if self.banks.is_lit(bank) {
                        (rgba(255, 165, 0, 220), egui::Color32::WHITE)
                    } else {
                        unlit_bank_label(ui.visuals().panel_fill)
                    };
                    // An indicator (a QLabel in the original), not a button:
                    // read out as text with its state. Banks are assigned
                    // from the keyboard with the bank hotkeys (Ctrl+1..9).
                    let lit = self.banks.is_lit(bank);
                    chip(
                        ui,
                        Vec2::new(width, 20.0),
                        fill,
                        &format!("B{bank}"),
                        10.0,
                        text,
                    )
                    .indicator(bank_indicator_name(bank, lit));
                }
            });
        }
        let sizes = row_sizes(self.banks.big_bold);
        // banksEntriesLayout: rows 2 px apart, 1 px margins inside each.
        ui.spacing_mut().item_spacing.y = 0.0;
        for (i, entry) in self.banks.entries.values().enumerate() {
            ui.add_space(if i == 0 { 5.0 } else { 3.0 });
            ui.horizontal(|ui| {
                let bank = Vec2::new(sizes.bank_width as f32, sizes.bank_height as f32);
                chip(
                    ui,
                    bank,
                    rgba(255, 165, 0, 200),
                    &format!("B{}", entry.bank),
                    sizes.bank_font as f32,
                    egui::Color32::WHITE,
                )
                .indicator(format!("Bank {}", entry.bank));
                let channel = Vec2::new(sizes.channel_size.0 as f32, sizes.channel_size.1 as f32);
                // The item's label takes what is left and is cut there.
                let width = (ui.available_width() - channel.x - 4.0).max(0.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(width, bank.y),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_width(width);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&entry.label)
                                    .size(sizes.item_font as f32)
                                    .color(rgba(200, 200, 200, 200)),
                            )
                            .truncate(),
                        );
                    },
                );
                chip(
                    ui,
                    channel,
                    channel_color(entry.channel),
                    &entry.channel_text,
                    if self.banks.big_bold { 14.0 } else { 10.0 },
                    egui::Color32::WHITE,
                )
                .indicator(format!("Channel and layer {}", entry.channel_text));
            });
            ui.add_space(1.0);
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

/// An unlit B1-B9 label's fill and text over the panel's background. The
/// original's grey on grey (100 on 60) vanishes on the Light theme; the unlit
/// label stays dim but readable (item 121).
fn unlit_bank_label(under: egui::Color32) -> (egui::Color32, egui::Color32) {
    let fill = rgba(60, 60, 60, 200);
    let text =
        caspar_common::contrast::readable_text_egui(egui::Color32::from_gray(170), fill, under);
    (fill, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use caspar_common::contrast::{over, ratio};

    // difference: ops/unlit-b1-b9-labels-grey-grey
    #[test]
    fn unlit_bank_labels_read_on_every_background() {
        let un = |c: egui::Color32| c.to_srgba_unmultiplied();
        for under in [
            egui::Color32::WHITE,
            egui::Color32::from_gray(240),
            egui::Color32::from_gray(45),
            egui::Color32::BLACK,
        ] {
            let (fill, text) = unlit_bank_label(under);
            let shown = over(un(fill), un(under));
            assert!(
                ratio(un(text), shown) >= 4.5,
                "B1 label {text:?} on {shown:?} (panel {under:?})"
            );
            // The original's 100 grey would not be.
            assert!(ratio([100, 100, 100, 255], shown) < 4.5);
        }
    }
}
