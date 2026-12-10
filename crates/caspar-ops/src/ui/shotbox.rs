//! The Shotbox panel: up to eight rows, each with its channel badge, label
//! and Play / Stop / Next. Drag a row to reorder it, right-click to remove it;
//! rundown items and Library entries are dropped onto it by the shell, which
//! calls [`Shotbox::drop_items`](crate::shotbox::Shotbox::drop_items).

use caspar_common::drag_look;
use caspar_common::tool_tip::QtToolTip;

/// The row's own tooltip (`row.frame->setToolTip`).
const ROW_HINT: &str = "Drag to reorder. Right-click to remove.";
use egui::{Align, Button, Frame, Layout, RichText, Sense, Stroke, Ui, Vec2};

use super::{badge_text, channel_color, chip, rgba};
use crate::host::{ConfigStore, Devices, OpsEvent, PlayoutType};
use crate::shotbox::{label_of, ItemFactory, ShotPlayout, Shotbox};

/// `Panel::DEFAULT_SHOTBOX_HEIGHT` and `COMPACT_SHOTBOX_HEIGHT`.
pub const DEFAULT_HEIGHT: f32 = 300.0;
/// The panel's collapsed height.
pub const COMPACT_HEIGHT: f32 = 25.0;
const ROW_HEIGHT: f32 = 30.0;
/// `button->setFixedSize(30, 24)` on Play, Stop and Next. The theme's
/// `QPushButton` rule can overrule it: see [`ShotboxPanel::button_size`].
pub const BUTTON_SIZE: Vec2 = Vec2::new(30.0, 24.0);

/// The size Qt gives a Shotbox button under a stylesheet whose
/// `QPushButton` rule has `min-width` / `max-height` (content box, in px).
/// The row's own style sets `padding: 0` and a 1 px border, and a style
/// sheet's minimum and maximum win over `setFixedSize`: the Flat theme's
/// `min-width: 55px; max-height: 14px` makes the buttons 57 x 16, while the
/// Curve theme sets neither and keeps 30 x 24.
pub fn button_size(min_width: Option<f32>, max_height: Option<f32>) -> Vec2 {
    Vec2::new(
        min_width.map_or(BUTTON_SIZE.x, |w| (w + 2.0).max(BUTTON_SIZE.x)),
        max_height.map_or(BUTTON_SIZE.y, |h| h + 2.0),
    )
}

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

/// The Shotbox panel.
pub struct ShotboxPanel {
    /// The Shotbox.
    pub shotbox: Shotbox,
    /// Whether the panel is collapsed.
    pub collapsed: bool,
    /// Play, Stop and Next's size under the client's theme ([`button_size`]).
    pub button_size: Vec2,
    confirm_clear: bool,
}

impl Default for ShotboxPanel {
    fn default() -> Self {
        Self::new(Shotbox::default(), false)
    }
}

#[derive(Clone, Copy)]
struct RowDrag(usize);

impl ShotboxPanel {
    /// A panel over `shotbox`.
    pub fn new(shotbox: Shotbox, collapsed: bool) -> Self {
        Self {
            shotbox,
            collapsed,
            button_size: BUTTON_SIZE,
            confirm_clear: false,
        }
    }

    /// Draws the panel for one frame.
    pub fn ui(&mut self, ui: &mut Ui, cx: &mut ShotboxContext<'_>) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Shotbox").strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                caspar_common::menu::menu_button(ui, "\u{2261}", |ui| {
                    caspar_common::panel_layout_menu::ui::entries(ui, "Shotbox");
                    if caspar_common::menu::entry(ui, "Clear Shotbox...").clicked() {
                        self.confirm_clear = self.shotbox.clear_question().is_some();
                        ui.close();
                    }
                    caspar_common::menu::separator(ui);
                    if caspar_common::menu::entry(
                        ui,
                        if self.collapsed { "Expand" } else { "Collapse" },
                    )
                    .clicked()
                    {
                        // toggleExpandCollapse: PanelHelper::setPanelCollapsed.
                        self.collapsed = !self.collapsed;
                        cx.config.set(
                            "PanelCollapsed_Shotbox",
                            if self.collapsed { "true" } else { "" },
                        );
                        ui.close();
                    }
                })
                .response
                .accessible_name("Menu");
            });
        });
        if self.confirm_clear {
            if let Some(question) = self.shotbox.clear_question() {
                // QMessageBox::question(Yes | No): Yes is first in focus order
                // on Windows/KDE, No on macOS/GNOME; Esc presses No.
                use caspar_common::button_box::{MessageSpec, StandardButton};
                let answer = caspar_common::dialog::message_box(
                    ui.ctx(),
                    egui::Id::unique("shotbox-clear"),
                    || {
                        MessageSpec::question(
                            "Clear Shotbox",
                            question,
                            &[StandardButton::Yes, StandardButton::No],
                            None,
                        )
                    },
                )
                .map(|a| a.is(StandardButton::Yes));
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

        // The page's rows: 2 px apart (`rowsLayout->setSpacing(2)`).
        ui.spacing_mut().item_spacing.y = 2.0;
        let button = self.button_size;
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
            // What the row paints, for the picture that follows the cursor
            // while it is dragged.
            let painted_from = drag_look::mark(ui.ctx(), ui.layer_id());
            // The row's buttons keep the arrow (setCursor(Qt::ArrowCursor)).
            let mut over_button = false;
            let frame = Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(3.0)
                .inner_margin(egui::Margin::symmetric(4, 2))
                .show(ui, |ui| {
                    // 30 px in all: 1 px border and 2 px margins round 24.
                    ui.set_min_height(ROW_HEIGHT - 6.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.spacing_mut().interact_size.y = button.y;
                        ui.spacing_mut().button_padding = Vec2::ZERO;
                        let badge = badge_text(row.data.base_channel, row.data.videolayer);
                        // A 55 px label: 10 px bold white on the channel
                        // colour, 3 px corners, no border.
                        chip(ui, Vec2::new(55.0, ROW_HEIGHT - 6.0), channel_color(row.data.base_channel), &badge, 10.0, egui::Color32::WHITE);
                        let shown = if row.data.note.is_empty() { label.clone() } else { format!("\u{1F4DD} {label}") };
                        // The label takes what the buttons leave and is cut
                        // there (`QSizePolicy::Ignored`).
                        let buttons = 3.0 * button.x + 3.0 * 4.0;
                        let width = (ui.available_width() - buttons).max(0.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(width, ROW_HEIGHT - 6.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.set_width(width);
                                // The C++ label's "<type> on <server>" tooltip is
                                // never shown: the label is transparent for the
                                // mouse, so the row's hover shows instead.
                                ui.add(egui::Label::new(shown).truncate());
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            for (glyph, tip, kind) in [
                                ("\u{23ED}", "Next - does what the item's own Next does, and nothing for an item without one", PlayoutType::Next),
                                ("\u{25A0}", "Stop", PlayoutType::Stop),
                                ("\u{25B6}", "Play", PlayoutType::Play),
                            ] {
                                let pressed = ui
                                    .add_sized(
                                        button,
                                        // The row's own QPushButton style.
                                        Button::new(RichText::new(glyph).size(11.0).color(rgba(220, 220, 220, 230)))
                                            .fill(rgba(60, 60, 60, 200))
                                            .stroke(Stroke::new(1.0, rgba(80, 80, 80, 200)))
                                            .corner_radius(3.0)
                                            .min_size(button),
                                    ).qt_tooltip(tip);
                                over_button |= pressed.contains_pointer();
                                if pressed.clicked() {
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
                // `HoverNote::attach(row.frame, ..., hint)`: the note above the hint.
                .qt_tooltip_ui(
                    &caspar_common::reference_image::hover_with_hint("", &row.data.note, ROW_HINT),
                    |ui| caspar_common::tool_tip::note_hover(ui, &row.data.note, ROW_HINT),
                );
            // `QApplication::startDragDistance()`, and the row's own picture
            // (`frame->grab()`) at Qt's default hot spot: its top left 10 px
            // right of and below the cursor.
            if drag_look::drag_started(&response) {
                egui::DragAndDrop::set_payload(ui.ctx(), RowDrag(i));
            }
            if egui::DragAndDrop::payload::<RowDrag>(ui.ctx()).is_some_and(|d| d.0 == i) {
                if let Some(pointer) = ui.ctx().pointer_latest_pos() {
                    let painted_to = drag_look::mark(ui.ctx(), ui.layer_id());
                    drag_look::show_picture(
                        ui.ctx(),
                        ui.scope_id().with(("shotbox-row-picture", i)),
                        ui.layer_id(),
                        (painted_from, painted_to),
                        frame.response.rect.min,
                        pointer,
                        Vec2::from(drag_look::DEFAULT_HOT_SPOT),
                    );
                }
            }
            // ShotboxPanelWidget: row.frame->setCursor(Qt::OpenHandCursor).
            if response.contains_pointer() && !over_button {
                caspar_common::cursor::QtCursor::OpenHand.set(ui.ctx());
            }
            if response.dnd_hover_payload::<RowDrag>().is_some() {
                // dragMoveEvent: setDropAction(Qt::MoveAction).
                caspar_common::cursor::drop_here(
                    ui.ctx(),
                    caspar_common::cursor::QtCursor::DragMove,
                );
            }
            if let Some(from) = response.dnd_release_payload::<RowDrag>() {
                moved = Some((from.0, i));
            }
            caspar_common::menu::context_menu(&response, |ui| {
                if caspar_common::menu::entry(ui, format!("Remove \"{label}\"")).clicked() {
                    remove = Some(i);
                    ui.close();
                }
            });
        }
        // Below the last row means the end.
        let (_, below) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), Sense::hover());
        if below.dnd_hover_payload::<RowDrag>().is_some() {
            caspar_common::cursor::drop_here(ui.ctx(), caspar_common::cursor::QtCursor::DragMove);
        }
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
