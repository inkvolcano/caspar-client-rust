//! Drawing the Library with egui.
//!
//! Layout, top to bottom, as `LibraryWidget`'s constructor arranges it: a tab
//! header reading "Library" with the panel menu at its right; the default
//! channel and layer for drops; the tool box of seven pages, one open at a
//! time; and the filter row (filter, sort, device filter).

use caspar_common::media_listing::SortBy;
use egui::{Align, Color32, Layout, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use caspar_common::text_fit;

use crate::style::{MEDIA_ROW_HEIGHT, TOOLBOX_TAB_HEIGHT, TOOL_ROW_HEIGHT};

use crate::drag::LibraryDrag;
use crate::panel::{LibraryPanel, MenuAction, MenuEntry, Modifiers};
use crate::rows::{col, Page};
use crate::view_model::LibraryViewModel;

/// The filter row: the 22 px line edit and device filter.
const FILTER_ROW_HEIGHT: f32 = 22.0;
/// `DEVICE_FILTER_WIDTH`.
const DEVICE_FILTER_WIDTH: f32 = 90.0;
/// The Videos timecode column.
const TIMECODE_WIDTH: f32 = 75.0;
/// Space right of the timecode text (Qt: 10 px to the tree's edge).
const TIMECODE_MARGIN: f32 = 10.0;

/// `border-color: darkorange;`
pub const DARK_ORANGE: Color32 = Color32::from_rgb(255, 140, 0);
/// `color: rgba(140, 140, 140, 200)` on the "Default" label.
const DEFAULT_LABEL: Color32 = Color32::from_rgba_unmultiplied_const(140, 140, 140, 200);

const SORT_TOOLTIP: &str = "How the Library is ordered.\n\n\
Size and date come from the server's own listing. Items it did not\n\
report a size or a date for sort to the end rather than to the top.";

impl<V: LibraryViewModel> LibraryPanel<V> {
    /// Draws the panel and handles this frame's input.
    pub fn ui(&mut self, ui: &mut Ui) {
        self.load_once();

        if self.collapsed {
            if self.own_header {
                self.header_ui(ui);
            }
            return;
        }

        // Keyboard order follows LibraryWidget.ui's <tabstops> (Tools tree,
        // filter, then the other trees), then the device filter, then what
        // the constructor adds in its order: the CH and L spin boxes and the
        // ≡ menu button. The sort combo is Qt::NoFocus. egui tabs in the
        // order widgets register, so the header's and the channel row's
        // space is reserved here and they are drawn last.
        let header = self.own_header.then(|| {
            let rect = ui
                .allocate_exact_size(
                    Vec2::new(
                        ui.available_width(),
                        text_fit::height(ui, HEADER_ROW_HEIGHT, 5.0),
                    ),
                    Sense::hover(),
                )
                .0;
            ui.separator();
            rect
        });
        let channel_row = ui
            .allocate_exact_size(
                Vec2::new(
                    ui.available_width(),
                    text_fit::height(ui, CHANNEL_ROW_HEIGHT, 9.0),
                ),
                Sense::hover(),
            )
            .0;
        if self.page == Page::Tools {
            self.tree_stop(ui, Page::Tools);
        }

        // The filter row sits at the bottom; the tool box takes what is left.
        let filter_row_height = text_fit::height(ui, FILTER_ROW_HEIGHT, 5.0);
        let toolbox_height =
            (ui.available_height() - filter_row_height).max((header_height(ui) + 1.0) * 7.0);
        ui.allocate_ui(Vec2::new(ui.available_width(), toolbox_height), |ui| {
            self.toolbox_ui(ui);
        });

        self.filter_row_ui(ui);
        ui.scope_builder(egui::UiBuilder::new().max_rect(channel_row), |ui| {
            self.channel_row_ui(ui);
        });
        if let Some(header) = header {
            ui.scope_builder(egui::UiBuilder::new().max_rect(header), |ui| {
                self.header_row_ui(ui);
            });
        }
        self.keyboard(ui);
    }

    /// The open tree's single keyboard stop. Rows are not Tab stops of their
    /// own (a QTreeWidget is one), so the tree registers one focusable widget
    /// over its last drawn area.
    fn tree_stop(&mut self, ui: &mut Ui, page: Page) {
        let id = tree_focus_id(page);
        let rect = ui.ctx().read_response(id).map_or(Rect::NOTHING, |r| r.rect);
        let rect = if rect.is_positive() {
            rect
        } else {
            self.tree_rect
        };
        let response = ui.interact(rect, id, Sense::FOCUSABLE);
        // A screen reader names the tree after its page (QTreeWidget).
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Tree, true, page.initial_title())
        });
        // Also when the focus came back in the middle of a frame (a closed
        // keyboard context menu gives it back), which egui does not report
        // as gained.
        if response.gained_focus() || response.has_focus() {
            self.focus = Some(page);
        }
        if response.lost_focus() {
            self.focus = None;
        }
        if response.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    id,
                    egui::EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        tab: false,
                        escape: false,
                    },
                )
            });
        }
    }

    fn header_ui(&mut self, ui: &mut Ui) {
        self.header_row_ui(ui);
        ui.separator();
    }

    fn header_row_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.strong("Library");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.menu_button(ui);
            });
        });
    }

    /// The ≡ panel menu (`menuButton`, the tab widget's corner widget):
    /// Collapse / Expand. Drawn in the header row, or by a host that shows
    /// the title in its own tab bar (see [`LibraryPanel::set_own_header`]).
    pub fn menu_button(&mut self, ui: &mut Ui) -> egui::Response {
        ui.menu_button("\u{2261}", |ui| {
            caspar_common::panel_layout_menu::ui::entries(ui, "Library");
            let text = if self.collapsed { "Expand" } else { "Collapse" };
            if ui.button(text).clicked() {
                self.toggle_collapsed();
                ui.close();
            }
        })
        .response
        .accessible_name("Menu")
    }

    fn channel_row_ui(&mut self, ui: &mut Ui) {
        // channelRow: margins 2, spacing 4; spin boxes fixed at 45x22 and
        // 50x22 (LibraryWidget.cpp).
        egui::Frame::NONE.inner_margin(2).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    egui::RichText::new("Default")
                        .color(DEFAULT_LABEL)
                        .size(11.0),
                );
                ui.label("CH");
                let mut channel = self.drop_channel;
                if ui
                    .add_sized(
                        spin_size(ui, CHANNEL_SPIN_SIZE),
                        egui::DragValue::new(&mut channel).range(1..=99),
                    )
                    .accessible_name("Default channel")
                    .changed()
                {
                    self.set_drop_channel(channel);
                }
                ui.label("L");
                let mut layer = self.drop_videolayer;
                if ui
                    .add_sized(
                        spin_size(ui, LAYER_SPIN_SIZE),
                        egui::DragValue::new(&mut layer).range(1..=999),
                    )
                    .accessible_name("Default video layer")
                    .changed()
                {
                    self.set_drop_videolayer(layer);
                }
            })
        });
    }

    fn toolbox_ui(&mut self, ui: &mut Ui) {
        // QToolBox: page headers 24 px with a 1 px line under each (none
        // under the last), no gaps, on the tool box's background.
        let style = self.style;
        let header = header_height(ui);
        let headers = Page::ALL.len() as f32 * (header + 1.0) - 1.0;
        let content_height = (ui.available_height() - headers).max(row_height(ui, Page::Tools));
        ui.painter().rect_filled(
            ui.available_rect_before_wrap(),
            0.0,
            style.toolbox_background,
        );
        ui.spacing_mut().item_spacing.y = 0.0;

        for (index, page) in Page::ALL.into_iter().enumerate() {
            let open = self.page == page;
            let last = index + 1 == Page::ALL.len();
            let line = if last { 0.0 } else { 1.0 };
            let (rect, response) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), header + line),
                // QToolBoxButton is Qt::NoFocus: not a Tab stop.
                Sense::CLICK,
            );
            let button = Rect::from_min_size(rect.min, Vec2::new(rect.width(), header));
            if let Some((top, bottom)) = style.tab_fill {
                crate::style::paint_vertical(ui.painter(), button, top, bottom);
            }
            if !last || open {
                let colour = if open {
                    style.tab_line_selected
                } else {
                    style.tab_line
                };
                let y = button.bottom() + 0.5;
                ui.painter()
                    .hline(rect.x_range(), y, Stroke::new(1.0, colour));
            }
            let text = if open {
                style.tab_text_selected
            } else if response.hovered() {
                style.tab_text_hover
            } else {
                style.tab_text
            };
            ui.painter().text(
                egui::pos2(button.left() + style.tab_text_x, button.center().y),
                egui::Align2::LEFT_CENTER,
                self.title(page),
                egui::TextStyle::Button.resolve(ui.style()),
                text,
            );
            if response.clicked() {
                self.set_page(page);
            }

            if open {
                let inner = ui.allocate_ui(Vec2::new(ui.available_width(), content_height), |ui| {
                    ui.set_min_height(content_height);
                    let background = if page == Page::Tools {
                        style.tool_tree_background
                    } else {
                        style.tree_background
                    };
                    ui.painter().rect_filled(ui.max_rect(), 0.0, background);
                    self.tree_ui(ui, page);
                });
                self.tree_rect = inner.response.rect;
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
        // The Menu key (Shift+F10 on Windows) on the focused tree: Qt sends
        // the tree a keyboard QContextMenuEvent, and
        // `customContextMenuRequested` shows the right-click menu for the
        // selection at the centre of the current row (work items 358, 423).
        let tree_id = tree_focus_id(page);
        let menu_key =
            enabled && self.focus == Some(page) && caspar_common::context_key::opens(ui, tree_id);
        let current = self.tree(page).current();

        let height = row_height(ui, page);
        let mut area = egui::ScrollArea::vertical()
            .id_salt(page.tree_name())
            .auto_shrink([false, false]);
        // `scrollTo(current, EnsureVisible)` after a keyboard move: the least
        // scrolling that shows the whole row.
        if let Some((_, to)) = self.reveal.take_if(|(p, _)| *p == page) {
            let (viewport, offset) = self.tree_views[page.index()];
            let top = to as f32 * height;
            if top < offset {
                area = area.vertical_scroll_offset(top);
            } else if top + height > offset + viewport {
                area = area.vertical_scroll_offset(top + height - viewport);
            }
        }
        let scrolled = area.show_rows(ui, height, visible.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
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
                        response.context_menu(|ui| menu_ui(ui, entries, &mut chosen));
                    }
                }
            }
        });
        // Where the keyboard menu opens: `visualRect(currentIndex())`, the
        // first row's when none is current (focusing the view makes it so),
        // past the indentation of the row's level.
        let row_rect = |index: usize, row: usize| {
            let indent = match page {
                Page::Tools if self.tree(page).is_top_level(row) => 10.0,
                Page::Tools => 20.0,
                _ => 0.0,
            };
            let top = scrolled.inner_rect.top() - scrolled.state.clamped_offset().y
                + index as f32 * height;
            egui::Rect::from_min_max(
                egui::pos2(scrolled.inner_rect.left() + indent, top),
                egui::pos2(scrolled.inner_rect.right(), top + height),
            )
        };
        let at = caspar_common::context_key::row_point(
            current.and_then(|c| visible.iter().position(|&r| r == c).map(|i| row_rect(i, c))),
            visible.first().map(|&r| row_rect(0, r)),
            scrolled.inner_rect,
        );
        if let Some(entries) = &menu {
            caspar_common::context_key::show(ui, tree_id, menu_key, at, |ui| {
                menu_ui(ui, entries, &mut chosen)
            });
        }
        self.tree_views[page.index()] = (
            scrolled.inner_rect.height(),
            scrolled.state.clamped_offset().y,
        );

        if clicked.is_some() || double_clicked.is_some() || secondary.is_some() {
            ui.memory_mut(|m| m.request_focus(tree_focus_id(page)));
        }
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
        let style = &self.style;
        let tree = self.tree(page);
        let item = &tree.rows[row];
        let category = page == Page::Tools && tree.is_top_level(row);

        // Rows are not Tab stops; the tree is one (see `tree_stop`).
        let sense = if enabled {
            Sense::CLICK | Sense::DRAG
        } else {
            Sense::hover()
        };
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), row_height(ui, page)), sense);
        let painter = ui.painter_at(rect);
        let selected = tree.is_selected(row);

        // `QTreeView::item:hover { background-color: transparent; }`: no
        // hover highlight.
        let mut text_color = if enabled {
            style.tree_text
        } else {
            ui.visuals().weak_text_color()
        };
        if category {
            painter.rect_filled(rect, 0.0, style.category_background);
            text_color = style.category_text;
        }
        if selected {
            painter.rect_filled(rect, 0.0, style.selected_background);
            text_color = style.selected_text;
        }
        if tree.current() == Some(row) && self.focus == Some(page) {
            painter.rect_stroke(
                rect.shrink(0.5),
                0.0,
                Stroke::new(1.0, style.selected_text),
                StrokeKind::Inside,
            );
        }

        // Where Qt puts them: the branch arrow at 3 px, a category's text
        // at 15; a tool's icon at 26 (one 10 px indentation plus the branch
        // column), other trees' icons at 6 and their text 22 px later.
        let mut x = rect.left() + if page == Page::Tools { 26.0 } else { 6.0 };
        if category {
            let arrow = if tree.is_expanded(row) {
                "\u{25BE}"
            } else {
                "\u{25B8}"
            };
            painter.text(
                egui::pos2(rect.left() + 3.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                arrow,
                egui::TextStyle::Small.resolve(ui.style()),
                text_color,
            );
            x = rect.left() + 15.0;
        }

        if let Some(source) = self.vm.icon(item.icon) {
            let icon_rect =
                Rect::from_min_size(egui::pos2(x, rect.center().y - 8.0), Vec2::splat(16.0));
            egui::Image::new(source).paint_at(ui, icon_rect);
            x += if page == Page::Tools { 20.0 } else { 22.0 };
        }

        let right = if page == Page::Movie {
            // The timecode column, right-aligned in the original's font.
            let timecode_right = rect.right() - TIMECODE_MARGIN;
            painter.text(
                egui::pos2(timecode_right, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                item.text(col::TIMECODE),
                egui::TextStyle::Body.resolve(ui.style()),
                text_color,
            );
            rect.right() - TIMECODE_WIDTH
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
            let reserved = DEVICE_FILTER_WIDTH + 130.0 + ui.spacing().item_spacing.x * 2.0;
            let width = (ui.available_width() - reserved).max(60.0);
            // clearButtonEnabled: the clear button sits inside the field. It
            // only empties the box; as in the original, the lists change
            // when Enter is pressed.
            let response =
                caspar_common::line_edit::line_edit_with_clear(ui, &mut self.filter, |edit| {
                    edit.hint_text("Filter the Library").desired_width(width)
                })
                .response
                // The placeholder is the field's only text (Qt reads it too).
                .accessible_name("Filter the Library");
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
            if self.page != Page::Tools {
                self.tree_stop(ui, self.page);
            }

            let mut sort = self.sort_by;
            // comboBoxSort->setFocusPolicy(Qt::NoFocus): when Tab lands on
            // the combo, pass it on before the combo registers this frame.
            if let Some(id) = self.sort_combo_id {
                let via = ui.memory(|m| m.has_focus(id).then(|| m.focused_via()).flatten());
                if let Some(
                    direction @ (egui::FocusDirection::Next | egui::FocusDirection::Previous),
                ) = via
                {
                    ui.memory_mut(|m| m.move_focus(direction));
                }
            }
            let sort_response = egui::ComboBox::from_id_salt("caspar-library-sort")
                .width(130.0)
                .selected_text(sort.label())
                .show_ui(ui, |ui| {
                    for option in SortBy::ALL {
                        ui.selectable_value(&mut sort, option, option.label());
                    }
                })
                .response
                .on_hover_text(SORT_TOOLTIP);
            // comboBoxSort->setFocusPolicy(Qt::NoFocus): Tab passes over it.
            self.sort_combo_id = Some(sort_response.id);
            if sort_response.has_focus() {
                // Pass the focus on next frame.
                ui.ctx().request_repaint();
            }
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
        // The selected text is empty when nothing is filtered.
        let _ = combo.response.clone().accessible_name("Device filter");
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
        let tree = tree_focus_id(page);
        if page != self.page
            || ui
                .ctx()
                .memory(|m| m.focused().is_some_and(|id| id != tree))
        {
            return;
        }
        let (up, down, home, end, delete) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::Home),
                i.key_pressed(egui::Key::End),
                i.key_pressed(egui::Key::Delete),
            )
        });
        if up {
            self.step(page, false);
        }
        if down {
            self.step(page, true);
        }
        // QAbstractItemView's MoveHome / MoveEnd (found by the keyboard-only
        // show, work item 358: the C++ show walks the Tools list from Home).
        if home {
            self.move_current(page, crate::panel::Move::Home);
        }
        if end {
            self.move_current(page, crate::panel::Move::End);
        }
        if delete {
            self.delete_key(page);
        }
        if let Some((down, shift)) = caspar_common::page_keys::take(ui) {
            self.page_step(page, down, shift, row_height(ui, page));
        }
    }
}

/// The entries of a tree's context menu; the one chosen goes in `chosen`.
fn menu_ui(ui: &mut Ui, entries: &[MenuEntry], chosen: &mut Option<MenuAction>) {
    for entry in entries {
        match entry {
            MenuEntry::Separator => {
                ui.separator();
            }
            MenuEntry::Action(action) => {
                if ui.button(action.text()).clicked() {
                    *chosen = Some(*action);
                    ui.close();
                }
            }
        }
    }
}

/// Height of the header row: the 22x22 ≡ button.
const HEADER_ROW_HEIGHT: f32 = 22.0;
/// Height of the CH/L row: 22 px spin boxes plus the row's 2 px margins.
const CHANNEL_ROW_HEIGHT: f32 = 26.0;
/// `spinCh->setFixedSize(45, 22)`.
pub const CHANNEL_SPIN_SIZE: Vec2 = Vec2::new(45.0, 22.0);
/// `spinLayer->setFixedSize(50, 22)`.
pub const LAYER_SPIN_SIZE: Vec2 = Vec2::new(50.0, 22.0);

/// The fixed sizes above, grown when the font size setting needs more room
/// (`caspar_common::text_fit`); at the 12 px default they are the original's.
fn row_height(ui: &Ui, page: Page) -> f32 {
    if page == Page::Tools {
        text_fit::height(ui, TOOL_ROW_HEIGHT, 0.0)
    } else {
        text_fit::height(ui, MEDIA_ROW_HEIGHT, 2.0)
    }
}

fn header_height(ui: &Ui) -> f32 {
    text_fit::height(ui, TOOLBOX_TAB_HEIGHT, 5.0)
}

fn spin_size(ui: &Ui, fixed: Vec2) -> Vec2 {
    text_fit::size(ui, fixed, 5.0)
}

/// The keyboard stop of `page`'s tree.
pub(crate) fn tree_focus_id(page: Page) -> egui::Id {
    egui::Id::NULL.with(("caspar-library-tree", page.tree_name()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::MockViewModel;

    fn frame(
        ctx: &egui::Context,
        panel: &mut LibraryPanel<MockViewModel>,
        events: Vec<egui::Event>,
    ) -> Option<(egui::Id, Rect)> {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(400.0, 700.0),
            )),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| panel.ui(ui));
        output.textures_delta.clear();
        // The repaint egui asks for when focus is passed on.
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| panel.ui(ui));
        output.textures_delta.clear();
        let focused = ctx.memory(|m| m.focused())?;
        Some((focused, ctx.read_response(focused)?.rect))
    }

    fn tab() -> egui::Event {
        egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn tab_starts_at_the_tools_tree_then_the_filter_then_the_spin_boxes_last() {
        let ctx = egui::Context::default();
        let mut panel = LibraryPanel::new(MockViewModel::new());
        frame(&ctx, &mut panel, Vec::new());
        frame(&ctx, &mut panel, Vec::new());

        // From nothing focused, Tab lands on the Tools tree, not on the
        // channel spin box at the top or a tool box header.
        let (first, _) = frame(&ctx, &mut panel, vec![tab()]).expect("focus");
        assert_eq!(first, tree_focus_id(Page::Tools));
        assert_eq!(panel.focus, Some(Page::Tools));

        // Then the filter, at the bottom.
        let (_, filter) = frame(&ctx, &mut panel, vec![tab()]).expect("focus");
        assert!(filter.top() > 500.0, "{filter:?}");
        assert_eq!(panel.focus, None);

        // Keep tabbing: the 45x22 and 50x22 spin boxes, then the ≡ button,
        // come last; the sort combo is skipped.
        let mut sizes = Vec::new();
        for _ in 0..8 {
            let Some((id, rect)) = frame(&ctx, &mut panel, vec![tab()]) else {
                break;
            };
            if id == tree_focus_id(Page::Tools) {
                break;
            }
            sizes.push(rect.size());
        }
        let n = sizes.len();
        assert!(n >= 3, "{sizes:?}");
        assert_eq!(sizes[n - 3], CHANNEL_SPIN_SIZE);
        assert_eq!(sizes[n - 2], LAYER_SPIN_SIZE);
        assert!(
            !sizes.iter().any(|s| s.x >= 130.0),
            "sort combo in {sizes:?}"
        );
    }

    /// One frame `height` pixels high with `events`.
    fn frame_at(
        ctx: &egui::Context,
        panel: &mut LibraryPanel<MockViewModel>,
        events: Vec<egui::Event>,
        height: f32,
    ) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(400.0, height),
            )),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| panel.ui(ui));
        output.textures_delta.clear();
    }

    fn page_key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    /// Page Up/Down on a Library tree move by its visible height
    /// (`QTreeView::moveCursor`) at two window heights, scroll the row into
    /// view, and with Shift extend the selection (extended selection).
    #[test]
    fn page_keys_move_by_the_visible_height() {
        use crate::view_model::{DeviceModel, LibraryModel};
        for height in [500.0, 900.0] {
            let mut vm = MockViewModel::new();
            vm.devices = vec![DeviceModel {
                name: "Studio".into(),
                address: "10.0.0.1".into(),
                shadow: "No".into(),
                ..DeviceModel::default()
            }];
            vm.library = (0..200)
                .map(|i| {
                    let name = format!("CLIP{i:03}");
                    LibraryModel::new(i, &name, &name, "Studio", "MOVIE", 0, "")
                })
                .collect();
            let mut panel = LibraryPanel::new(vm);
            panel.load_library();
            MockViewModel::deliver(&mut panel);
            panel.set_page(Page::Movie);
            let ctx = egui::Context::default();
            let mut rh = 0.0;
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                rh = row_height(ui, Page::Movie);
            });
            out.textures_delta.clear();
            frame_at(&ctx, &mut panel, Vec::new(), height);
            frame_at(&ctx, &mut panel, Vec::new(), height);
            panel.focus = Some(Page::Movie);
            ctx.memory_mut(|m| m.request_focus(tree_focus_id(Page::Movie)));
            frame_at(&ctx, &mut panel, Vec::new(), height);

            let (viewport, _) = panel.tree_views[Page::Movie.index()];
            assert!(viewport > 100.0, "{viewport}");
            let per_page = (viewport.round() / rh.round()).floor() as usize;

            let none = egui::Modifiers::NONE;
            // From no current row: the first.
            frame_at(
                &ctx,
                &mut panel,
                vec![page_key(egui::Key::PageDown, none)],
                height,
            );
            assert_eq!(panel.tree(Page::Movie).current(), Some(0));
            frame_at(
                &ctx,
                &mut panel,
                vec![page_key(egui::Key::PageDown, none)],
                height,
            );
            assert_eq!(
                panel.tree(Page::Movie).current(),
                Some(per_page),
                "{height}"
            );
            assert_eq!(panel.tree(Page::Movie).selection(), [per_page]);
            // Scrolled so the new row shows, at the bottom.
            frame_at(&ctx, &mut panel, Vec::new(), height);
            let (_, offset) = panel.tree_views[Page::Movie.index()];
            let bottom = (per_page + 1) as f32 * rh;
            assert!(
                offset > 0.0 && bottom <= offset + viewport + 0.5,
                "{offset} {bottom} {viewport}"
            );
            // Shift+Page Down: from the anchor to a page further.
            frame_at(
                &ctx,
                &mut panel,
                vec![page_key(egui::Key::PageDown, egui::Modifiers::SHIFT)],
                height,
            );
            let mut selection = panel.tree(Page::Movie).selection().to_vec();
            selection.sort_unstable();
            assert_eq!(selection, (per_page..=2 * per_page).collect::<Vec<_>>());
            // Page Up by the same; past the top, the first row.
            frame_at(
                &ctx,
                &mut panel,
                vec![page_key(egui::Key::PageUp, none)],
                height,
            );
            let up = 2 * per_page - (viewport.round() / rh.round()).ceil() as usize;
            assert_eq!(panel.tree(Page::Movie).current(), Some(up));
            for _ in 0..3 {
                frame_at(
                    &ctx,
                    &mut panel,
                    vec![page_key(egui::Key::PageUp, none)],
                    height,
                );
            }
            assert_eq!(panel.tree(Page::Movie).current(), Some(0));
        }
    }

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Item 358: the Menu key on a focused tree opens the current row's
    /// context menu below it, as Qt's `contextMenuEvent` from the keyboard
    /// does; Down and Return then add the item.
    #[test]
    fn the_menu_key_opens_the_row_menu_and_return_adds_the_item() {
        let ctx = egui::Context::default();
        caspar_common::context_key::set_platform(&ctx, caspar_common::context_key::Platform::Linux);
        let mut panel = LibraryPanel::new(MockViewModel::new());
        frame(&ctx, &mut panel, Vec::new());
        frame(&ctx, &mut panel, Vec::new());
        let (first, tree) = frame(&ctx, &mut panel, vec![tab()]).expect("focus");
        assert_eq!(first, tree_focus_id(Page::Tools));
        // Home is a category (no menu); Down is its first tool.
        frame(&ctx, &mut panel, vec![key(egui::Key::Home)]);
        frame(&ctx, &mut panel, vec![key(egui::Key::ArrowDown)]);
        MockViewModel::deliver(&mut panel);
        frame(&ctx, &mut panel, vec![key(egui::Key::Menu)]);
        let texts = painted_after(&ctx, &mut panel);
        assert!(texts.iter().any(|t| t == "Add item"), "{texts:?}");
        // At the centre of the tool's row (item 423): its row is the second,
        // its rect starts past a 20 px indentation.
        let menu = caspar_common::context_key::menu_rect(&ctx, first).expect("menu");
        let row = TOOL_ROW_HEIGHT;
        assert_eq!(
            menu.min,
            egui::pos2(
                ((tree.left() + 20.0 + tree.right()) / 2.0).floor(),
                (tree.top() + row * 1.5).floor()
            )
        );
        frame(&ctx, &mut panel, vec![key(egui::Key::ArrowDown)]);
        frame(&ctx, &mut panel, vec![key(egui::Key::Enter)]);
        let fired = MockViewModel::deliver(&mut panel);
        assert!(
            fired
                .iter()
                .any(|e| matches!(e, crate::events::LibraryEvent::AddRundownItem(_))),
            "{fired:?}"
        );
        let texts = painted_after(&ctx, &mut panel);
        assert!(!texts.iter().any(|t| t == "Add item"), "menu closed");
    }

    /// Item 423: Esc closes the keyboard menu and the tree has the keys
    /// again; on macOS the Menu key opens nothing (Qt's Cocoa plugin makes
    /// no keyboard context menu event).
    #[test]
    fn esc_closes_the_key_menu_and_the_tree_keeps_the_keys() {
        use caspar_common::context_key::{set_platform, Platform};
        for platform in [Platform::Linux, Platform::MacOs] {
            let ctx = egui::Context::default();
            set_platform(&ctx, platform);
            let mut panel = LibraryPanel::new(MockViewModel::new());
            frame(&ctx, &mut panel, Vec::new());
            frame(&ctx, &mut panel, Vec::new());
            let (tree, _) = frame(&ctx, &mut panel, vec![tab()]).expect("focus");
            frame(&ctx, &mut panel, vec![key(egui::Key::Home)]);
            frame(&ctx, &mut panel, vec![key(egui::Key::ArrowDown)]);
            MockViewModel::deliver(&mut panel);
            frame(&ctx, &mut panel, vec![key(egui::Key::Menu)]);
            let texts = painted_after(&ctx, &mut panel);
            assert_eq!(
                texts.iter().any(|t| t == "Add item"),
                platform == Platform::Linux,
                "{platform:?}"
            );
            if platform == Platform::MacOs {
                assert!(ctx.memory(|m| m.has_focus(tree)));
                continue;
            }
            let (focused, _) =
                frame(&ctx, &mut panel, vec![key(egui::Key::Escape)]).expect("focus back");
            assert_eq!(focused, tree, "{platform:?}");
            let texts = painted_after(&ctx, &mut panel);
            assert!(!texts.iter().any(|t| t == "Add item"));
            // The tree moves again: the menu did not take the arrows away.
            let before = panel.tree(Page::Tools).current();
            frame(&ctx, &mut panel, vec![key(egui::Key::ArrowUp)]);
            assert_ne!(panel.tree(Page::Tools).current(), before);
        }
    }

    /// The texts one more frame of `panel` paints in `ctx`.
    fn painted_after(ctx: &egui::Context, panel: &mut LibraryPanel<MockViewModel>) -> Vec<String> {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(400.0, 700.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| panel.ui(ui));
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect()
    }

    /// Draws one frame with the body font at `size` px and returns the
    /// tree row heights, the tool box header height and the spin box sizes.
    fn sizes_at(size: f32) -> (f32, f32, f32, Vec2, Vec2) {
        let ctx = egui::Context::default();
        ctx.global_style_mut(|s| {
            s.text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(size));
        });
        let mut got = None;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            got = Some((
                row_height(ui, Page::Tools),
                row_height(ui, Page::Movie),
                header_height(ui),
                spin_size(ui, CHANNEL_SPIN_SIZE),
                spin_size(ui, LAYER_SPIN_SIZE),
            ));
        });
        output.textures_delta.clear();
        got.unwrap()
    }

    // difference: panel-library/fixed-sizes-grow-font-size-setting
    #[test]
    fn fixed_sizes_hold_at_the_default_font_and_grow_above_it() {
        let (tools, media, header, ch, layer) = sizes_at(12.0);
        assert_eq!(tools, crate::style::TOOL_ROW_HEIGHT);
        assert_eq!(media, crate::style::MEDIA_ROW_HEIGHT);
        assert_eq!(header, crate::style::TOOLBOX_TAB_HEIGHT);
        assert_eq!(ch, CHANNEL_SPIN_SIZE);
        assert_eq!(layer, LAYER_SPIN_SIZE);

        let (tools, media, header, ch, layer) = sizes_at(30.0);
        assert!(tools > crate::style::TOOL_ROW_HEIGHT);
        assert!(media > crate::style::MEDIA_ROW_HEIGHT);
        assert!(header > crate::style::TOOLBOX_TAB_HEIGHT);
        assert!(ch.y > 22.0 && layer.y > 22.0);
        // Spin boxes keep their shape.
        assert!((ch.x / ch.y - 45.0 / 22.0).abs() < 0.05, "{ch:?}");
        assert!((layer.x / layer.y - 50.0 / 22.0).abs() < 0.05, "{layer:?}");
    }

    /// The texts painted by one frame of `panel`.
    fn painted_texts(panel: &mut LibraryPanel<MockViewModel>) -> Vec<String> {
        let ctx = egui::Context::default();
        let mut texts = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(400.0, 700.0),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| panel.ui(ui));
            output.textures_delta.clear();
            texts = output
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect();
        }
        texts
    }

    // difference: panel-library/one-header-window
    #[test]
    fn the_header_row_is_drawn_only_when_the_host_asks_for_it() {
        let mut panel = LibraryPanel::new(MockViewModel::new());
        let own = painted_texts(&mut panel);
        assert!(own.iter().any(|t| t == "\u{2261}"), "{own:?}");

        panel.set_own_header(false);
        let hosted = painted_texts(&mut panel);
        assert!(!hosted.iter().any(|t| t == "\u{2261}"), "{hosted:?}");
        // The host draws the menu button in its own tab bar.
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            panel.menu_button(ui);
        });
        output.textures_delta.clear();
        assert!(output
            .shapes
            .iter()
            .any(|c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == "\u{2261}")));
    }

    #[test]
    fn the_panel_menu_has_no_move_actions() {
        let mut panel = LibraryPanel::new(MockViewModel::new());
        let ctx = egui::Context::default();
        let mut at = None;
        let mut texts = Vec::new();
        for frame in 0..6 {
            let events = match (frame, at) {
                (2, Some(p)) => vec![egui::Event::PointerMoved(p)],
                (3, Some(p)) | (4, Some(p)) => vec![egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed: frame == 3,
                    modifiers: egui::Modifiers::NONE,
                }],
                _ => vec![],
            };
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                at = Some(panel.menu_button(ui).rect.center());
            });
            output.textures_delta.clear();
            texts = output
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect();
        }
        // The menu is open and holds Collapse alone: Size Mode, Anchor, Move
        // and Span are the shell's (egui_dock).
        assert_eq!(texts, ["\u{2261}", "Collapse"]);
    }

    // difference: panel-library/sort-control-shown
    #[test]
    fn the_sort_control_is_shown_with_the_stored_sort() {
        let mut vm = MockViewModel::new();
        vm.configuration
            .insert("LibrarySortBy".into(), SortBy::ALL[1].to_key().into());
        let mut panel = LibraryPanel::new(vm);
        let texts = painted_texts(&mut panel);
        assert!(
            texts.iter().any(|t| t == SortBy::ALL[1].label()),
            "{texts:?}"
        );
    }
}
