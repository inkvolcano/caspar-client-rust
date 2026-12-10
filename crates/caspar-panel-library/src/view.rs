//! Drawing the Library with egui.
//!
//! Layout, top to bottom, as `LibraryWidget`'s constructor arranges it: a tab
//! header reading "Library" with the panel menu at its right; the default
//! channel and layer for drops; the tool box of seven pages, one open at a
//! time; and the filter row (filter, sort, device filter).

use caspar_common::media_listing::SortBy;
use egui::{Align, Color32, Layout, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::deps::LibraryViewModel;
use crate::drag::LibraryDrag;
use crate::panel::{LibraryPanel, MenuAction, MenuEntry, Modifiers};
use crate::rows::{col, Page};

const ROW_HEIGHT: f32 = 20.0;
const HEADER_HEIGHT: f32 = 22.0;
/// `DEVICE_FILTER_WIDTH`.
const DEVICE_FILTER_WIDTH: f32 = 90.0;
/// The Videos timecode column.
const TIMECODE_WIDTH: f32 = 75.0;

/// `border-color: darkorange;`
pub const DARK_ORANGE: Color32 = Color32::from_rgb(255, 140, 0);
/// The Tools category rows: white on rgb(45, 45, 45).
const CATEGORY_BACKGROUND: Color32 = Color32::from_rgb(45, 45, 45);
/// `color: rgba(140, 140, 140, 200)` on the "Default" label.
const DEFAULT_LABEL: Color32 = Color32::from_rgba_unmultiplied_const(140, 140, 140, 200);

const SORT_TOOLTIP: &str = "How the Library is ordered.\n\n\
Size and date come from the server's own listing. Items it did not\n\
report a size or a date for sort to the end rather than to the top.";

impl<V: LibraryViewModel> LibraryPanel<V> {
    /// Draws the panel and handles this frame's input.
    pub fn ui(&mut self, ui: &mut Ui) {
        self.load_once();

        self.header_ui(ui);
        if self.collapsed {
            return;
        }

        self.channel_row_ui(ui);

        // The filter row sits at the bottom; the tool box takes what is left.
        let filter_row_height = HEADER_HEIGHT + ui.spacing().item_spacing.y * 2.0;
        let toolbox_height = (ui.available_height() - filter_row_height).max(HEADER_HEIGHT * 7.0);
        ui.allocate_ui(Vec2::new(ui.available_width(), toolbox_height), |ui| {
            self.toolbox_ui(ui);
        });

        self.filter_row_ui(ui);
        self.keyboard(ui);
    }

    fn header_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.strong("Library");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button("\u{2261}", |ui| {
                    let text = if self.collapsed { "Expand" } else { "Collapse" };
                    if ui.button(text).clicked() {
                        self.toggle_collapsed();
                        ui.close();
                    }
                });
            });
        });
        ui.separator();
    }

    fn channel_row_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Default")
                    .color(DEFAULT_LABEL)
                    .size(11.0),
            );
            ui.label("CH");
            let mut channel = self.drop_channel;
            if ui
                .add(egui::DragValue::new(&mut channel).range(1..=99))
                .changed()
            {
                self.set_drop_channel(channel);
            }
            ui.label("L");
            let mut layer = self.drop_videolayer;
            if ui
                .add(egui::DragValue::new(&mut layer).range(1..=999))
                .changed()
            {
                self.set_drop_videolayer(layer);
            }
        });
    }

    fn toolbox_ui(&mut self, ui: &mut Ui) {
        let spacing = ui.spacing().item_spacing.y;
        let headers = Page::ALL.len() as f32 * (HEADER_HEIGHT + spacing);
        let content_height = (ui.available_height() - headers).max(ROW_HEIGHT);

        for page in Page::ALL {
            let open = self.page == page;
            let (rect, response) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), HEADER_HEIGHT),
                Sense::click(),
            );
            let visuals = ui.style().interact_selectable(&response, open);
            ui.painter().rect_filled(rect, 2.0, visuals.weak_bg_fill);
            ui.painter().text(
                rect.left_center() + Vec2::new(6.0, 0.0),
                egui::Align2::LEFT_CENTER,
                self.title(page),
                egui::TextStyle::Button.resolve(ui.style()),
                visuals.text_color(),
            );
            if response.clicked() {
                self.set_page(page);
            }

            if open {
                ui.allocate_ui(Vec2::new(ui.available_width(), content_height), |ui| {
                    ui.set_min_height(content_height);
                    self.tree_ui(ui, page);
                });
            }
        }
    }

    fn tree_ui(&mut self, ui: &mut Ui, page: Page) {
        let visible = self.tree(page).visible();
        let enabled = !self.lock;

        let mut clicked: Option<(usize, Modifiers)> = None;
        let mut double_clicked: Option<usize> = None;
        let mut secondary: Option<usize> = None;
        let mut drag_started: Option<usize> = None;
        let mut chosen: Option<MenuAction> = None;
        let menu = self.context_menu(page);

        egui::ScrollArea::vertical()
            .id_salt(page.tree_name())
            .auto_shrink([false, false])
            .show_rows(ui, ROW_HEIGHT, visible.len(), |ui, range| {
                for &row in &visible[range] {
                    let response = self.row_ui(ui, page, row, enabled);
                    if !enabled {
                        continue;
                    }
                    if response.double_clicked() {
                        double_clicked = Some(row);
                    } else if response.clicked() {
                        let m = ui.input(|i| i.modifiers);
                        clicked = Some((
                            row,
                            Modifiers {
                                command: m.command,
                                shift: m.shift,
                            },
                        ));
                    }
                    if response.secondary_clicked() {
                        secondary = Some(row);
                    }
                    if response.drag_started() {
                        drag_started = Some(row);
                    }
                    if let Some(entries) = &menu {
                        if self.tree(page).is_selected(row) {
                            response.context_menu(|ui| {
                                for entry in entries {
                                    match entry {
                                        MenuEntry::Separator => {
                                            ui.separator();
                                        }
                                        MenuEntry::Action(action) => {
                                            if ui.button(action.text()).clicked() {
                                                chosen = Some(*action);
                                                ui.close();
                                            }
                                        }
                                    }
                                }
                            });
                        }
                    }
                }
            });

        if let Some((row, modifiers)) = clicked {
            self.click(page, row, modifiers);
        }
        if let Some(row) = double_clicked {
            // Qt sends the click before the double click.
            self.click(page, row, Modifiers::NONE);
            self.double_click(page, row);
        }
        if let Some(row) = secondary {
            self.secondary_click(page, row);
        }
        if let Some(action) = chosen {
            self.menu_action(page, action);
        }
        if let Some(row) = drag_started {
            if let Some(payload) = self.start_drag(page, row) {
                egui::DragAndDrop::set_payload(ui.ctx(), payload);
            }
        }

        // What is being dragged, beside the pointer.
        if let Some(payload) = egui::DragAndDrop::payload::<LibraryDrag>(ui.ctx()) {
            if let Some(pos) = ui.ctx().pointer_interact_pos() {
                let count = payload.data.split(';').count();
                let label = if count == 1 {
                    "1 item".to_string()
                } else {
                    format!("{count} items")
                };
                egui::Area::new(ui.scope_id().with("caspar-library-drag"))
                    .order(egui::Order::Tooltip)
                    .fixed_pos(pos + Vec2::new(12.0, 8.0))
                    .interactable(false)
                    .show(ui.ctx(), |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| ui.label(label));
                    });
            }
        }
    }

    fn row_ui(&self, ui: &mut Ui, page: Page, row: usize, enabled: bool) -> egui::Response {
        let tree = self.tree(page);
        let item = &tree.rows[row];
        let category = page == Page::Tools && tree.is_top_level(row);
        let indent = if page == Page::Tools && !category {
            10.0
        } else {
            0.0
        };

        let sense = if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        };
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_HEIGHT), sense);
        let painter = ui.painter_at(rect);
        let selected = tree.is_selected(row);

        let mut text_color = if enabled {
            ui.visuals().text_color()
        } else {
            ui.visuals().weak_text_color()
        };
        if category {
            painter.rect_filled(rect, 0.0, CATEGORY_BACKGROUND);
            text_color = Color32::WHITE;
        }
        if selected {
            painter.rect_filled(rect, 0.0, ui.visuals().selection.bg_fill);
            text_color = ui.visuals().selection.stroke.color;
        } else if response.hovered() && enabled {
            painter.rect_filled(rect, 0.0, ui.visuals().widgets.hovered.weak_bg_fill);
        }
        if tree.current() == Some(row) && self.focus == Some(page) {
            painter.rect_stroke(
                rect.shrink(0.5),
                0.0,
                Stroke::new(1.0, ui.visuals().selection.stroke.color),
                StrokeKind::Inside,
            );
        }

        let mut x = rect.left() + 4.0 + indent;
        if category {
            let arrow = if tree.is_expanded(row) {
                "\u{25BE}"
            } else {
                "\u{25B8}"
            };
            painter.text(
                egui::pos2(x, rect.center().y),
                egui::Align2::LEFT_CENTER,
                arrow,
                egui::TextStyle::Body.resolve(ui.style()),
                text_color,
            );
            x += 14.0;
        }

        if let Some(source) = self.vm.icon(item.icon) {
            let icon_rect =
                Rect::from_min_size(egui::pos2(x, rect.center().y - 8.0), Vec2::splat(16.0));
            egui::Image::new(source).paint_at(ui, icon_rect);
            x += 20.0;
        }

        let right = if page == Page::Movie {
            let timecode_rect = Rect::from_min_max(
                egui::pos2(rect.right() - TIMECODE_WIDTH, rect.top()),
                rect.right_bottom(),
            );
            painter.text(
                timecode_rect.left_center() + Vec2::new(2.0, 0.0),
                egui::Align2::LEFT_CENTER,
                item.text(col::TIMECODE),
                egui::TextStyle::Monospace.resolve(ui.style()),
                text_color,
            );
            timecode_rect.left()
        } else {
            rect.right()
        };

        let name_painter = painter.with_clip_rect(Rect::from_min_max(
            egui::pos2(x, rect.top()),
            egui::pos2(right - 2.0, rect.bottom()),
        ));
        name_painter.text(
            egui::pos2(x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            item.text(col::NAME),
            egui::TextStyle::Body.resolve(ui.style()),
            text_color,
        );

        match &item.tooltip {
            Some(tip) => response.on_hover_text(tip),
            None => response,
        }
    }

    fn filter_row_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let reserved = DEVICE_FILTER_WIDTH + 130.0 + 24.0 + ui.spacing().item_spacing.x * 3.0;
            let width = (ui.available_width() - reserved).max(60.0);
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("Filter the Library")
                    .desired_width(width),
            );
            if self.filter_highlighted {
                ui.painter().rect_stroke(
                    response.rect,
                    2.0,
                    Stroke::new(1.0, DARK_ORANGE),
                    StrokeKind::Outside,
                );
            }
            if response.has_focus() || response.gained_focus() {
                self.focus = None;
            }
            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.filter_library();
            }
            // The clear button only empties the box; as in the original, the
            // lists change when Enter is pressed.
            if ui
                .add_enabled(
                    !self.filter.is_empty(),
                    egui::Button::new("\u{2715}").small(),
                )
                .clicked()
            {
                self.filter.clear();
            }

            let mut sort = self.sort_by;
            egui::ComboBox::from_id_salt("caspar-library-sort")
                .width(130.0)
                .selected_text(sort.label())
                .show_ui(ui, |ui| {
                    for option in SortBy::ALL {
                        ui.selectable_value(&mut sort, option, option.label());
                    }
                })
                .response
                .on_hover_text(SORT_TOOLTIP);
            if sort != self.sort_by {
                self.set_sort(sort);
            }

            self.device_filter_ui(ui);
        });
    }

    fn device_filter_ui(&mut self, ui: &mut Ui) {
        let mut pressed = None;
        let combo = egui::ComboBox::from_id_salt("caspar-library-devices")
            .width(DEVICE_FILTER_WIDTH)
            .selected_text(self.device_filter.text().to_string())
            .show_ui(ui, |ui| {
                for (index, (name, checked)) in self.device_filter.items().iter().enumerate() {
                    let mark = if *checked { "\u{2611}" } else { "\u{2610}" };
                    if ui
                        .selectable_label(false, format!("{mark} {name}"))
                        .clicked()
                    {
                        pressed = Some(index);
                    }
                }
            });
        if self.device_filter.highlighted() {
            ui.painter().rect_stroke(
                combo.response.rect,
                2.0,
                Stroke::new(1.0, DARK_ORANGE),
                StrokeKind::Outside,
            );
        }
        if let Some(index) = pressed {
            self.press_device(index);
        }
    }

    fn keyboard(&mut self, ui: &mut Ui) {
        let Some(page) = self.focus else { return };
        if page != self.page || ui.ctx().memory(|m| m.focused().is_some()) {
            return;
        }
        let (up, down, delete) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::Delete),
            )
        });
        if up {
            self.step(page, false);
        }
        if down {
            self.step(page, true);
        }
        if delete {
            self.delete_key(page);
        }
    }
}
