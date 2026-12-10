//! The Shotbox panel: up to eight rows, each with its channel badge, label
//! and Play / Stop / Next. Drag a row to reorder it, right-click to remove it;
//! rundown items and Library entries are dropped onto it by the shell, which
//! calls [`Shotbox::drop_items`](crate::shotbox::Shotbox::drop_items).

use egui::{Align, Button, Frame, Layout, RichText, Sense, Stroke, Ui, Vec2};

use super::{badge_text, channel_color, rgba};
use crate::deps::{ConfigStore, Devices, OpsEvent, PlayoutType};
use crate::shotbox::{label_of, ItemFactory, ShotPlayout, Shotbox};

/// `Panel::DEFAULT_SHOTBOX_HEIGHT` and `COMPACT_SHOTBOX_HEIGHT`.
pub const DEFAULT_HEIGHT: f32 = 300.0;
/// The panel's collapsed height.
pub const COMPACT_HEIGHT: f32 = 25.0;
const ROW_HEIGHT: f32 = 30.0;

/// What the panel acts through.
pub struct ShotboxContext<'a> {
    /// The settings.
    pub config: &'a mut dyn ConfigStore,
    /// Builds and saves items.
    pub factory: &'a dyn ItemFactory,
    /// Fires items.
    pub playout: &'a mut dyn ShotPlayout,
    /// The servers.
    pub devices: &'a dyn Devices,
    /// Preview mode, or the preview modifier held now.
    pub preview: bool,
    /// Events for the shell.
    pub events: &'a mut Vec<OpsEvent>,
}

#[derive(Default)]
/// The Shotbox panel.
pub struct ShotboxPanel {
    /// The Shotbox.
    pub shotbox: Shotbox,
    /// Whether the panel is collapsed.
    pub collapsed: bool,
    confirm_clear: bool,
}

#[derive(Clone, Copy)]
struct RowDrag(usize);

impl ShotboxPanel {
    /// A panel over `shotbox`.
    pub fn new(shotbox: Shotbox, collapsed: bool) -> Self {
        Self {
            shotbox,
            collapsed,
            confirm_clear: false,
        }
    }

    /// Draws the panel for one frame.
    pub fn ui(&mut self, ui: &mut Ui, cx: &mut ShotboxContext<'_>) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Shotbox").strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button("\u{2261}", |ui| {
                    if ui.button("Clear Shotbox...").clicked() {
                        self.confirm_clear = self.shotbox.clear_question().is_some();
                        ui.close();
                    }
                    ui.separator();
                    if ui
                        .button(if self.collapsed { "Expand" } else { "Collapse" })
                        .clicked()
                    {
                        self.collapsed = !self.collapsed;
                        ui.close();
                    }
                })
                .response
                .accessible_name("Menu");
            });
        });
        if self.confirm_clear {
            if let Some(question) = self.shotbox.clear_question() {
                let mut answer = None;
                egui::Modal::new(egui::Id::unique("shotbox-clear")).show(ui.ctx(), |ui| {
                    ui.heading("Clear Shotbox");
                    ui.label(question);
                    ui.horizontal(|ui| {
                        if ui.button("Yes").clicked() {
                            answer = Some(true);
                        }
                        if ui.button("No").clicked() {
                            answer = Some(false);
                        }
                    });
                });
                if let Some(yes) = answer {
                    if yes {
                        self.shotbox.clear(cx.playout, cx.config, cx.factory);
                    }
                    self.confirm_clear = false;
                }
            } else {
                self.confirm_clear = false;
            }
        }
        if self.collapsed {
            return;
        }
        if self.shotbox.rows.is_empty() {
            ui.add_space(12.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new("Drag up to 8 items here from a rundown or the Library.")
                        .size(11.0)
                        .color(rgba(160, 160, 160, 200)),
                );
            });
            return;
        }

        let mut fire: Option<(usize, PlayoutType)> = None;
        let mut remove: Option<usize> = None;
        let mut moved: Option<(usize, usize)> = None;
        for (i, row) in self.shotbox.rows.iter().enumerate() {
            let (fill, border) = if row.playing {
                (rgba(40, 120, 60, 160), rgba(76, 175, 80, 220))
            } else {
                (rgba(45, 45, 45, 180), rgba(70, 70, 70, 200))
            };
            let label = label_of(&row.data);
            let frame = Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(3.0)
                .inner_margin(egui::Margin::symmetric(4, 2))
                .show(ui, |ui| {
                    ui.set_min_height(ROW_HEIGHT - 4.0);
                    ui.horizontal(|ui| {
                        let badge = badge_text(row.data.base_channel, row.data.videolayer);
                        ui.add_sized(
                            Vec2::new(55.0, 20.0),
                            Button::new(RichText::new(badge).size(10.0).strong().color(egui::Color32::WHITE))
                                .fill(channel_color(row.data.base_channel))
                                .sense(Sense::hover()),
                        );
                        let shown = if row.data.note.is_empty() { label.clone() } else { format!("\u{1F4DD} {label}") };
                        ui.label(shown).on_hover_text(format!("{} on {}", row.data.item_type, row.data.device_name));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            for (glyph, tip, kind) in [
                                ("\u{23ED}", "Next - does what the item's own Next does, and nothing for an item without one", PlayoutType::Next),
                                ("\u{25A0}", "Stop", PlayoutType::Stop),
                                ("\u{25B6}", "Play", PlayoutType::Play),
                            ] {
                                if ui.add_sized(Vec2::new(30.0, 24.0), Button::new(glyph)).on_hover_text(tip).clicked() {
                                    fire = Some((i, kind));
                                }
                            }
                        });
                    });
                });
            let response = ui
                .interact(
                    frame.response.rect,
                    ui.scope_id().with(("shotbox-row", i)),
                    Sense::click_and_drag(),
                )
                .on_hover_text("Drag to reorder. Right-click to remove.");
            response.dnd_set_drag_payload(RowDrag(i));
            if let Some(from) = response.dnd_release_payload::<RowDrag>() {
                moved = Some((from.0, i));
            }
            response.context_menu(|ui| {
                if ui.button(format!("Remove \"{label}\"")).clicked() {
                    remove = Some(i);
                    ui.close();
                }
            });
        }
        // Below the last row means the end.
        let (_, below) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), Sense::hover());
        if let Some(from) = below.dnd_release_payload::<RowDrag>() {
            moved = Some((from.0, self.shotbox.rows.len()));
        }

        if let Some((i, kind)) = fire {
            self.shotbox
                .fire(i, kind, cx.preview, cx.devices, cx.playout, cx.events);
        }
        if let Some(i) = remove {
            self.shotbox
                .remove_row(i, cx.playout, cx.config, cx.factory);
        }
        if let Some((from, to)) = moved {
            self.shotbox.move_row(from, to, cx.config, cx.factory);
        }
    }
}
