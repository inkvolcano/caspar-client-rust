//! Drawing the Library with egui.
//!
//! Layout, top to bottom, as `LibraryWidget`'s constructor arranges it: the
//! `tabWidgetLibrary` tab bar with one tab, "Library", and the panel menu in
//! its corner; then, in the tab's page, the default channel and layer for
//! drops; the tool box of seven pages, one open at a time; and the filter
//! row (filter, sort, device filter).

use caspar_common::media_listing::SortBy;
use caspar_common::tool_tip::QtToolTip;
use egui::{Align, Color32, Layout, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use caspar_common::text_fit;

use crate::style::{MEDIA_ROW_HEIGHT, TOOLBOX_TAB_HEIGHT, TOOL_ROW_HEIGHT};

use crate::panel::{LibraryPanel, MenuAction, MenuEntry, Modifiers, ScrollHint};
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
        self.poll_media();
        self.load_once();

        if self.collapsed {
            // PanelHelper::setPanelCollapsed: only the tab bar is left.
            if self.own_header {
                self.tab_bar_ui(ui);
            }
            return;
        }

        // The tab bar's room first; it is drawn after the page so its ≡ is
        // the last Tab stop, as the constructor adds the corner widget last.
        let full = ui.available_rect_before_wrap();
        let bar_height = if self.own_header {
            tab_bar(&self.titles_for_bar()).total_height(ui)
        } else {
            0.0
        };
        let bar = Rect::from_min_size(full.min, Vec2::new(full.width(), bar_height));
        let pane = Rect::from_min_max(egui::pos2(full.left(), bar.bottom()), full.max);
        // The tab widget's pane round the page: its sides and bottom border.
        let page = crate::style::paint_pane(ui.painter(), pane, &self.style);
        let mut page_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(page)
                .layout(Layout::top_down(Align::Min)),
        );
        self.page_ui(&mut page_ui);
        if self.own_header {
            let mut bar_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(bar)
                    .layout(Layout::top_down(Align::Min)),
            );
            self.tab_bar_ui(&mut bar_ui);
        }
        ui.allocate_rect(full, Sense::hover());
    }

    fn titles_for_bar(&self) -> [String; 1] {
        [PANEL_TITLE.to_string()]
    }

    /// `tabWidgetLibrary`'s bar: the one "Library" tab, transparent in Flat
    /// (`#tabWidgetLibrary QTabBar::tab`), the theme's selected tab in Curve
    /// and Light, 3 px under its title (`:selected { padding-bottom }`), and
    /// the ≡ corner button with the panel menu.
    fn tab_bar_ui(&mut self, ui: &mut Ui) {
        let titles = self.titles_for_bar();
        tab_bar(&titles).show(ui, |ui| self.menu_entries(ui));
    }

    /// The tab page: channel row, tool box and filter row.
    fn page_ui(&mut self, ui: &mut Ui) {
        // tabLayout: a QVBoxLayout with spacing 0 (LibraryWidget.cpp).
        ui.spacing_mut().item_spacing.y = 0.0;

        // Keyboard order follows LibraryWidget.ui's <tabstops> (Tools tree,
        // filter, then the other trees), then the device filter, then what
        // the constructor adds in its order: the CH and L spin boxes and the
        // ≡ menu button. The sort combo is Qt::NoFocus. egui tabs in the
        // order widgets register, so the channel row's space is reserved
        // here and it is drawn last (the tab bar after the whole page).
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
        // egui's gained_focus misses focus given back between frames (the
        // menu bar or a context menu closing), so compare with our own note.
        if response.has_focus() && self.focus != Some(page) {
            self.focus = Some(page);
            // Tab (not a click) into a tree with no current row: its first
            // row becomes current, unselected (`focusInEvent`).
            if !std::mem::take(&mut self.focus_by_click) {
                self.focus_in(page);
            }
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

    /// The ≡ panel menu (`menuButton`, the tab widget's corner widget) as a
    /// plain button, for a host that draws the panel's title itself (see
    /// [`LibraryPanel::set_own_header`]).
    pub fn menu_button(&mut self, ui: &mut Ui) -> egui::Response {
        caspar_common::menu::menu_button(ui, "\u{2261}", |ui| self.menu_entries(ui))
            .response
            .accessible_name("Menu")
    }

    /// The panel menu: `PanelHelper::addMoveActions`, a separator, then
    /// Collapse / Expand.
    fn menu_entries(&mut self, ui: &mut Ui) {
        caspar_common::panel_layout_menu::ui::entries(ui, "Library");
        let text = if self.collapsed { "Expand" } else { "Collapse" };
        if caspar_common::menu::entry(ui, text).clicked() {
            self.toggle_collapsed();
            ui.close();
        }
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
                    .add(
                        caspar_widgets::SpinBox::new(&mut channel)
                            .range(1..=99)
                            .width(spin_size(ui, CHANNEL_SPIN_SIZE).x),
                    )
                    .accessible_name("Default channel")
                    .changed()
                {
                    self.set_drop_channel(channel);
                }
                ui.label("L");
                let mut layer = self.drop_videolayer;
                if ui
                    .add(
                        caspar_widgets::SpinBox::new(&mut layer)
                            .range(1..=999)
                            .width(spin_size(ui, LAYER_SPIN_SIZE).x),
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
        // QToolBox: a 1 px frame (rounded in Curve and Light) round page
        // buttons 25 px tall with their borders inside them: a bottom border
        // under every one but the last (and under the open one), a top border
        // over every one but the first where the theme sets one. The open
        // page's tree takes the rest.
        let style = self.style;
        let outer = ui.available_rect_before_wrap();
        crate::style::paint_frame(
            ui.painter(),
            outer,
            style.toolbox_background,
            style.toolbox_border,
            style.toolbox_radius,
        );
        let inner = outer.shrink(1.0);
        let tab_height = header_height(ui) + 1.0;
        let tabs = Page::ALL.len() as f32 * tab_height;
        let content_height = (inner.height() - tabs).max(row_height(ui, Page::Tools));
        ui.allocate_rect(outer, Sense::hover());
        let mut ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::top_down(Align::Min)),
        );
        let ui = &mut ui;
        ui.spacing_mut().item_spacing.y = 0.0;

        for (index, page) in Page::ALL.into_iter().enumerate() {
            let open = self.page == page;
            let first = index == 0;
            let last = index + 1 == Page::ALL.len();
            let (rect, response) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), tab_height),
                // QToolBoxButton is Qt::NoFocus: not a Tab stop.
                Sense::CLICK,
            );
            let top_border = !first && style.tab_top_border;
            let bottom_border = !last || open;
            let fill = Rect::from_min_max(
                egui::pos2(rect.left(), rect.top() + if top_border { 1.0 } else { 0.0 }),
                egui::pos2(
                    rect.right(),
                    rect.bottom() - if bottom_border { 1.0 } else { 0.0 },
                ),
            );
            if let Some((top, bottom)) = style.tab_fill {
                caspar_common::panel_tabs::Gradient { top, bottom }.paint_part(
                    ui.painter(),
                    rect,
                    fill,
                );
            }
            if top_border {
                ui.painter().hline(
                    rect.x_range(),
                    rect.top() + 0.5,
                    Stroke::new(1.0, style.tab_line),
                );
            }
            if bottom_border {
                let colour = if open {
                    style.tab_line_selected
                } else {
                    style.tab_line
                };
                ui.painter().hline(
                    rect.x_range(),
                    rect.bottom() - 0.5,
                    Stroke::new(1.0, colour),
                );
            }
            let text = if open {
                style.tab_text_selected
            } else if response.hovered() {
                style.tab_text_hover
            } else {
                style.tab_text
            };
            // Qt centres the 17 px line in the button's contents (inside the
            // borders); egui's 16 px galley sits 2 px lower to share the
            // baseline.
            let top = fill.top() + ((fill.height() - 17.0) / 2.0).floor() + 2.0;
            ui.painter().text(
                egui::pos2(rect.left() + style.tab_text_x, top),
                egui::Align2::LEFT_TOP,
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
        // The row pressed this frame, and how many presses reached it (both
        // presses of a double click can arrive in one frame).
        let mut pressed: Option<(usize, usize)> = None;
        let mut chosen: Option<MenuAction> = None;
        let mut menu = self.context_menu(page);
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
            .auto_shrink([false, false])
            // Item 282: a wheel notch moves three of Qt's steps for these rows.
            .wheel_scroll_multiplier(caspar_common::wheel::multiplier(
                ui.ctx(),
                caspar_common::wheel::list_factor(height),
            ));
        // A press scrolls its row into view only after Qt's delay, and a key
        // to the tree stops that (`delayedAutoScroll`).
        let now = ui.input(|i| i.time);
        if self.pressed.is_some_and(|(p, ..)| p == page)
            && ui.memory(|m| m.has_focus(tree_focus_id(page)))
            && ui.input(|i| {
                i.events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
            })
        {
            self.pressed = None;
        }
        if let Some((_, row, at)) = self.pressed.filter(|(p, ..)| *p == page) {
            let due = at + caspar_common::scroll_to::delayed_auto_scroll_ms() as f64 / 1000.0;
            if now >= due {
                self.pressed = None;
                if self.tree(page).current() == Some(row) {
                    self.reveal = Some((page, row, ScrollHint::EnsureVisible));
                }
            } else {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(due - now));
            }
        }
        // `scrollTo(row, hint)` after a keyboard move, a delayed press scroll
        // or [`LibraryPanel::scroll_to`], as `QTreeView::scrollTo` works it
        // out (`caspar_common::scroll_to`, item 424).
        let mut revealed = false;
        if let Some((_, row, hint)) = self.reveal.take_if(|(p, _, _)| *p == page) {
            if let Some(to) = visible.iter().position(|&r| r == row) {
                // This frame's height, not the last drawn one (a page never
                // drawn has none).
                let viewport = ui.available_height();
                let offset = self.tree_views[page.index()].1;
                // Only `treeWidgetTool` is `ScrollPerPixel`
                // (LibraryWidget.ui); the media trees keep Qt's default
                // `ScrollPerItem`.
                let y = if page == Page::Tools {
                    caspar_common::scroll_to::tree_offset(
                        to as f32 * height,
                        height,
                        offset,
                        viewport,
                        visible.len() as f32 * height,
                        hint,
                    )
                } else {
                    caspar_common::scroll_to::tree_offset_per_item(
                        to,
                        visible.len(),
                        height,
                        offset,
                        viewport,
                        hint,
                    )
                };
                if let Some(y) = y {
                    area = area.vertical_scroll_offset(y);
                    revealed = true;
                }
            }
        }
        // A refresh made the list shorter than where it was scrolled: this
        // frame is drawn at the end, as Qt clamps its scroll bar before the
        // one paint after `setUpdatesEnabled(true)`, not at the old offset
        // with blank rows under the last one. This frame's height, not the
        // last drawn one (a page never drawn has none).
        if !revealed {
            let max = (visible.len() as f32 * height - ui.available_height()).max(0.0);
            if self.tree_views[page.index()].1 > max + 0.5 {
                area = area.vertical_scroll_offset(max);
            }
        }
        let mut drawn = 0..0;
        // The row a press landed on, for the delayed scroll.
        let mut press_row: Option<usize> = None;
        let scrolled = area.show_rows(ui, height, visible.len(), |ui, range| {
            drawn = range.clone();
            ui.spacing_mut().item_spacing.y = 0.0;
            for &row in &visible[range] {
                let response = self.row_ui(ui, page, row, enabled);
                if !enabled {
                    continue;
                }
                if response.contains_pointer() && ui.input(|i| i.pointer.any_pressed()) {
                    press_row = Some(row);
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
                    // Qt selects the row under a right click before the
                    // menu opens, so the menu is the one for that row. A
                    // refresh between the press and the release leaves no
                    // selection for the menu (see `press_before_refresh`).
                    if self.press_current(page, 1) {
                        self.secondary_click(page, row);
                    } else {
                        self.press_before_refresh(false);
                    }
                    menu = self.context_menu(page);
                }
                // Qt's 10 px, not egui's 6 px or a long press.
                if caspar_common::drag_look::drag_started(&response) {
                    drag_started = Some(row);
                }
                if response.contains_pointer() {
                    let presses = ui.input(|i| {
                        i.events
                            .iter()
                            .filter(|e| {
                                matches!(
                                    e,
                                    egui::Event::PointerButton {
                                        pressed: true,
                                        button: egui::PointerButton::Primary
                                            | egui::PointerButton::Secondary,
                                        ..
                                    }
                                )
                            })
                            .count()
                    });
                    if presses > 0 {
                        pressed = Some((row, presses));
                    }
                }
                if let Some(entries) = &menu {
                    if self.tree(page).is_selected(row) {
                        caspar_common::menu::context_menu(&response, |ui| {
                            menu_ui(ui, entries, &mut chosen)
                        });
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
        self.drawn_rows[page.index()] = drawn;
        if let Some(row) = press_row {
            // The second press of a double click on the same row cancels
            // the delayed scroll (Qt's `mouseDoubleClickEvent`).
            self.pressed = match self.pressed {
                Some((p, r, at))
                    if caspar_common::scroll_to::is_double_press(
                        p == page && r == row,
                        at,
                        now,
                    ) =>
                {
                    None
                }
                _ => Some((page, row, now)),
            };
        }

        if clicked.is_some() || double_clicked.is_some() || secondary.is_some() {
            if !ui.memory(|m| m.has_focus(tree_focus_id(page))) {
                self.focus_by_click = true;
            }
            ui.memory_mut(|m| m.request_focus(tree_focus_id(page)));
        }
        if let Some((row, presses)) = pressed {
            for _ in 0..presses.min(2) {
                self.note_press(page, row);
            }
        }
        // A refresh rebuilt the list between a press and what egui reports
        // at the release: the row under the pointer is another entry now.
        // Qt acted at the press, then `clear()` invalidated `pressedIndex`:
        // the pressed entry became current (and was announced), the release
        // clicks nothing, the right press leaves no selection for a menu,
        // and the drag carries the cleared selection, which is nothing. A
        // double click ran at its second press: it added the entry pressed
        // when both presses were on the same rows, and was only a press when
        // the refresh came between them (item 427 follow-ups).
        let pressed_current = self.press_current(page, 1);
        if let Some((row, modifiers)) = clicked {
            if pressed_current {
                self.click(page, row, modifiers);
            } else {
                self.press_before_refresh(false);
            }
        }
        if let Some(row) = double_clicked {
            if pressed_current {
                // Qt sends the click before the double click.
                self.click(page, row, Modifiers::NONE);
                if self.press_current(page, 0) {
                    self.double_click(page, row);
                }
            } else {
                let double = self.presses_same_rows(page);
                self.press_before_refresh(double);
            }
        }
        if let Some(action) = chosen {
            self.menu_action(page, action);
        }
        if let Some(row) = drag_started {
            if pressed_current {
                if let Some(payload) = self.start_drag(page, row) {
                    egui::DragAndDrop::set_payload(ui.ctx(), payload);
                }
            } else {
                // Also a still press held past egui's click limit.
                self.press_before_refresh(false);
            }
        }

        // Nothing travels with the cursor but the drag cursor: the Library
        // trees' QDrag has no pixmap (see caspar_common::drag_look).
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
            // `QTreeWidget::branch:open/closed:has-children { image }`: the
            // original's pictures, centred in the branch column.
            let (arrow, size, left) = if tree.is_expanded(row) {
                ("ArrowDown.png", Vec2::new(8.0, 5.0), 3.0)
            } else {
                ("ArrowRight.png", Vec2::new(5.0, 8.0), 4.0)
            };
            let top = (rect.top() + (rect.height() - size.y) / 2.0).floor();
            caspar_common::images::paint(
                &painter,
                arrow,
                Rect::from_min_size(egui::pos2(rect.left() + left, top), size),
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

        // QTreeView's ElideRight: a long name ends in "…", cut between
        // whole characters (item 276).
        let font = egui::TextStyle::Body.resolve(ui.style());
        let name = caspar_widgets::elide_right(ui, item.text(col::NAME), &font, right - 2.0 - x);
        painter.text(
            egui::pos2(x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            name,
            font,
            text_color,
        );

        match &item.tooltip {
            Some(tip) => response.qt_tooltip(tip),
            None => response,
        }
    }

    fn filter_row_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            // filterRow: spacing 4, the field Expanding, the device filter
            // fixed at 90; the sort combo asks for its widest entry and
            // gives way before the field drops under 40 px.
            ui.spacing_mut().item_spacing.x = 4.0;
            let rest = ui.available_width() - DEVICE_FILTER_WIDTH - 8.0;
            let font_size = egui::TextStyle::Body.resolve(ui.style()).size;
            let sort_hint = match self.sort_hint {
                Some((size, hint)) if size == font_size => hint,
                _ => {
                    let hint = caspar_common::qt_grid::combo_width(
                        ui,
                        SortBy::ALL.iter().map(|sort| sort.label()),
                    );
                    self.sort_hint = Some((font_size, hint));
                    hint
                }
            };
            let width = (rest - sort_hint).max(40.0);
            let sort_width = (rest - width).clamp(50.0, sort_hint);
            // clearButtonEnabled: the clear button sits inside the field. It
            // only empties the box; as in the original, the lists change
            // when Enter is pressed.
            let edit =
                caspar_common::line_edit::line_edit_with_clear(ui, &mut self.filter, |edit| {
                    edit.hint_text("Filter the Library").desired_width(width)
                });
            let filter_returned = edit.return_pressed;
            let response = edit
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
            // returnPressed: the field keeps the focus, as a QLineEdit does.
            if filter_returned {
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
                .width(sort_width)
                .selected_text(sort.label())
                .show_ui(ui, |ui| {
                    for option in SortBy::ALL {
                        ui.selectable_value(&mut sort, option, option.label());
                    }
                })
                .response
                .qt_tooltip(SORT_TOOLTIP);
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
        // An open menu (the right-click one keeps the tree focused) has the
        // keyboard, as a QMenu grabs it: the tree behind sees no keys.
        if egui::Popup::is_any_open(ui.ctx()) {
            return;
        }
        let tree = tree_focus_id(page);
        if page != self.page
            || ui
                .ctx()
                .memory(|m| m.focused().is_some_and(|id| id != tree))
        {
            return;
        }
        // Every key `QTreeView::keyPressEvent` takes (work item 395): the
        // arrows, Home/End, Left/Right and + - * on the Tools categories,
        // Shift/Ctrl selection, Space, Ctrl+A and type-ahead. Delete is the
        // Presets tree's own (`PresetTreeBaseWidget::keyPressEvent`).
        let now = ui.input(|i| i.time);
        let delete = ui.input(|i| i.key_pressed(egui::Key::Delete));
        for (key, mods) in caspar_common::item_view::take_keys(ui) {
            self.key(page, &key, mods, now);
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
                caspar_common::menu::separator(ui);
            }
            MenuEntry::Action(action) => {
                // Drawn as QMenu draws a QAction; a click closes the menu.
                if caspar_common::menu::entry(ui, action.text()).clicked() {
                    *chosen = Some(*action);
                }
            }
        }
    }
}

/// The tab's title (`tabWidgetLibrary->addTab(tabPage, "Library")`).
const PANEL_TITLE: &str = "Library";

/// `tabWidgetLibrary`'s bar: its tabs are transparent in Flat, selected or
/// not, and its `::pane` rule (`top: 0px`) puts the pane's line on a row of
/// its own under the 23 px tab.
fn tab_bar(titles: &[String]) -> caspar_common::panel_tabs::TabBar<'_> {
    caspar_common::panel_tabs::TabBar::new(titles, 0)
        .plain_selected()
        .flush_top()
}
/// Height of the CH/L row: 22 px spin boxes plus the row's 2 px margins.
const CHANNEL_ROW_HEIGHT: f32 = 26.0;
/// `spinCh->setFixedSize(45, 22)`.
pub const CHANNEL_SPIN_SIZE: Vec2 = Vec2::new(45.0, 22.0);
/// `spinLayer->setFixedSize(50, 22)`.
pub const LAYER_SPIN_SIZE: Vec2 = Vec2::new(50.0, 22.0);

/// The fixed sizes above, grown when the font size setting needs more room
/// (`caspar_common::text_fit`); at the 12 px default they are the original's.
pub(crate) fn row_height(ui: &Ui, page: Page) -> f32 {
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

        // Keep tabbing: the 45x22 and 50x22 spin boxes, then the tab bar
        // (its one tab, then the 22x22 ≡ corner button) come last; the sort
        // combo is skipped. The spin boxes' stops are their line edits,
        // inside the boxes.
        let mut sizes = Vec::new();
        let mut spins = Vec::new();
        for _ in 0..8 {
            let Some((id, rect)) = frame(&ctx, &mut panel, vec![tab()]) else {
                break;
            };
            if id == tree_focus_id(Page::Tools) {
                break;
            }
            sizes.push(rect.size());
            spins.push(caspar_widgets::line_edit(&ctx, id).is_some());
        }
        let n = sizes.len();
        assert!(n >= 4, "{sizes:?}");
        assert_eq!(spins[n - 4..], [true, true, false, false], "{sizes:?}");
        assert!(sizes[n - 4].x < CHANNEL_SPIN_SIZE.x, "{sizes:?}");
        assert!(sizes[n - 3].x < LAYER_SPIN_SIZE.x, "{sizes:?}");
        assert!(sizes[n - 4].x < sizes[n - 3].x, "{sizes:?}");
        assert_eq!(sizes[n - 1], Vec2::splat(22.0), "the ≡ last: {sizes:?}");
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

    /// A click on a row cut by the bottom edge makes it current at once, but
    /// the tree scrolls it into view only after Qt's delay
    /// (`delayedAutoScroll`: double-click interval + 100 ms), item 424.
    #[test]
    fn a_clicked_row_scrolls_into_view_after_qts_delay() {
        for double in [false, true] {
            clicked_row_scrolls(double);
        }
    }

    /// A click on a cut-off row scrolls it in after Qt's delay; a double
    /// click does not scroll it at all (`mouseDoubleClickEvent` clears
    /// `pressedIndex`, so the delayed scroll finds nothing to do).
    fn clicked_row_scrolls(double: bool) {
        use crate::view_model::{DeviceModel, LibraryModel};
        let delay = caspar_common::scroll_to::delayed_auto_scroll_ms() as f64 / 1000.0;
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
        let at = |time: f64, events: Vec<egui::Event>| egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(400.0, 600.0),
            )),
            time: Some(time),
            events,
            ..Default::default()
        };
        let run = |panel: &mut LibraryPanel<MockViewModel>, input| {
            let mut out = ctx.run_ui(input, |ui| panel.ui(ui));
            out.textures_delta.clear();
        };
        run(&mut panel, at(0.0, Vec::new()));
        run(&mut panel, at(0.1, Vec::new()));
        let (viewport, offset) = panel.tree_views[Page::Movie.index()];
        assert_eq!(offset, 0.0);
        let pos = egui::pos2(100.0, panel.tree_rect.top() + viewport - 2.0);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        run(
            &mut panel,
            at(1.0, vec![egui::Event::PointerMoved(pos), button(true)]),
        );
        run(&mut panel, at(1.05, vec![button(false)]));
        if double {
            run(&mut panel, at(1.07, vec![button(true)]));
            run(&mut panel, at(1.09, vec![button(false)]));
        }
        let current = panel
            .tree(Page::Movie)
            .current()
            .expect("clicked row current");
        run(&mut panel, at(1.1, Vec::new()));
        assert_eq!(panel.tree_views[Page::Movie.index()].1, 0.0, "not at once");
        run(&mut panel, at(1.0 + delay - 0.02, Vec::new()));
        assert_eq!(
            panel.tree_views[Page::Movie.index()].1,
            0.0,
            "not before the delay"
        );
        run(&mut panel, at(1.0 + delay, Vec::new()));
        run(&mut panel, at(1.0 + delay + 0.05, Vec::new()));
        // Past the delay counted from the second press too.
        run(&mut panel, at(1.0 + delay + 0.2, Vec::new()));
        run(&mut panel, at(1.0 + delay + 0.25, Vec::new()));
        let (_, offset) = panel.tree_views[Page::Movie.index()];
        if double {
            assert_eq!(offset, 0.0, "a double click does not scroll");
            assert!(panel.pressed.is_none());
        } else {
            assert!(offset > 0.0, "scrolled to row {current}");
        }
        assert_eq!(panel.tree(Page::Movie).current(), Some(current));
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
            // Scrolled so the new row shows, at the bottom: the media trees
            // scroll per item in Qt, so the view's top row is the first one
            // that leaves the new row whole at the bottom (here row 1).
            frame_at(&ctx, &mut panel, Vec::new(), height);
            let (_, offset) = panel.tree_views[Page::Movie.index()];
            assert!(
                (offset - rh.round()).abs() <= 0.5,
                "{offset} {rh} {viewport}"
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
        page_key(key, egui::Modifiers::NONE)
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
        // Qt's `closePopup` gives the tree the keyboard back, also after an
        // entry ran with Return.
        frame(&ctx, &mut panel, Vec::new());
        assert!(ctx.memory(|m| m.has_focus(first)), "the tree has the keys");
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
        // Its own: the tab widget's bar with the one "Library" tab (the ≡
        // is painted as Qt's glyph, not text).
        let mut panel = LibraryPanel::new(MockViewModel::new());
        // "Library" is also the Tools tree's first category.
        let count = |texts: &[String]| texts.iter().filter(|t| *t == "Library").count();
        let own = painted_texts(&mut panel);
        assert_eq!(count(&own), 2, "{own:?}");

        panel.set_own_header(false);
        let hosted = painted_texts(&mut panel);
        assert_eq!(count(&hosted), 1, "{hosted:?}");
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
        // and Span are the shell's (caspar_ui::panel_menu).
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
