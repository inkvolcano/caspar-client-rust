//! The Simple Mode view: the grid of keys and the bar under it (grid size,
//! Move, Remove, hint). Arrow keys walk the cursor while the panel has focus.

use caspar_common::qt_chrome::QtScrollArea as _;
use caspar_common::tool_tip::QtToolTip;
use egui::{
    Align2, Button, Color32, CornerRadius, FontId, Key, Rect, RichText, Sense, Stroke, StrokeKind,
    Ui, UiBuilder, Vec2,
};

use super::simple_icon::{IconChoice, SimpleIconDialog};
use super::{
    active_color, badge_text, bold_family, channel_color, chip, parse_color, rgba, EguiMeasure,
};
use crate::host::{ConfigStore, ItemId, OpsEvent, PlayoutType, Rundown};
use crate::simple_mode::{
    collect_invoke_buttons, grid_size, set_grid_size, CellKind, SimpleMode, BADGE_HEIGHT,
    CELL_MARGIN, CELL_SPACING, GRID_SPACING, HEIGHTS, LABEL_SIZES, NO_ITEMS_HINT, TALLY_HEIGHT,
    WIDTHS,
};

/// What the Simple Mode panel acts through.
pub struct SimpleModeContext<'a> {
    /// The active rundown, if one is open.
    pub rundown: Option<&'a mut dyn Rundown>,
    /// The settings.
    pub config: &'a mut dyn ConfigStore,
    /// Events for the shell.
    pub events: &'a mut Vec<OpsEvent>,
}

#[derive(Default)]
/// The Simple Mode panel.
pub struct SimpleModePanel {
    /// The grid.
    pub grid: SimpleMode,
    /// Set when the rundown changed under the grid: rebuild before drawing.
    pub dirty: bool,
    /// The height the theme forces on every `QPushButton` (its rule's
    /// `min-height` = `max-height`, plus the border): the Flat theme makes a
    /// key's Play / Stop / PVW / Next 16 px high whatever
    /// `computeControlsHeight` asked for. `None` (Curve) keeps that height.
    pub button_height: Option<f32>,
    last_viewport: (i32, i32),
    icon_edit: Option<(ItemId, SimpleIconDialog)>,
}

/// What a press on the grid asks for, acted on after drawing.
enum Act {
    Select(ItemId),
    Empty(i32),
    Shotbox(ItemId),
    Fire(ItemId, PlayoutType),
    Invoke(usize, usize),
    Remove(ItemId),
    LabelSize(ItemId, i32),
    Width(ItemId, i32),
    Height(ItemId, i32),
    Icon(ItemId),
    Dropdown(ItemId, i32),
    TakeOut(ItemId),
}

impl SimpleModePanel {
    /// A panel that builds its grid before first drawing.
    pub fn new() -> Self {
        Self {
            dirty: true,
            ..Default::default()
        }
    }

    /// Draws the panel for one frame.
    pub fn ui(&mut self, ui: &mut Ui, cx: &mut SimpleModeContext<'_>) {
        let bar_height = 30.0;
        let viewport = (
            ui.available_width() as i32,
            (ui.available_height() - bar_height) as i32,
        );
        let resized = (viewport.0 - self.last_viewport.0).abs() > 2
            || (viewport.1 - self.last_viewport.1).abs() > 2;
        if self.dirty || resized {
            let measure = EguiMeasure(ui.ctx());
            self.grid
                .refresh(rd(&mut cx.rundown), cx.config, viewport, &measure);
            self.last_viewport = viewport;
            self.dirty = false;
        }

        let mut acts = Vec::new();
        // The QScrollArea fills the panel: the grid sits at its top left and
        // the scroll bars are at the panel's edges, not the grid's.
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .max_height(viewport.1.max(0) as f32)
            .show_qt(ui, |ui| {
                if self.grid.no_rundown {
                    ui.centered_and_justified(|ui| ui.label("No rundown open."));
                    return;
                }
                let Some(rundown) = cx.rundown.as_deref() else {
                    return;
                };
                let g = &self.grid;
                let step = (g.cell_size + GRID_SPACING) as f32;
                let size = Vec2::new(
                    step * g.columns as f32 - GRID_SPACING as f32,
                    step * g.rendered_rows as f32 - GRID_SPACING as f32,
                );
                let (area, _) = ui.allocate_exact_size(size, Sense::hover());
                for (index, cell) in g.cells.iter().enumerate() {
                    let min =
                        area.min + Vec2::new(cell.column as f32 * step, cell.row as f32 * step);
                    let rect = Rect::from_min_size(
                        min,
                        Vec2::new(
                            cell.span_cols as f32 * step - GRID_SPACING as f32,
                            cell.span_rows as f32 * step - GRID_SPACING as f32,
                        ),
                    );
                    self.cell_ui(ui, rect, index, rundown, &mut acts);
                }
                if g.slot_entries.is_empty() {
                    // A grid row of its own under the slots, spanning every
                    // column, each line centred (`Qt::AlignCenter`).
                    ui.allocate_ui_with_layout(
                        Vec2::new(size.x, 0.0),
                        egui::Layout::top_down(egui::Align::Center),
                        |ui| {
                            ui.label(
                                RichText::new(NO_ITEMS_HINT)
                                    .size(12.0)
                                    .color(rgba(150, 150, 150, 200)),
                            );
                        },
                    );
                }
            });
        self.bar_ui(ui, cx, &mut acts);

        if ui.ui_contains_pointer() || ui.memory(|m| m.focused().is_none()) {
            let keys = ui.input(|i| {
                [
                    (Key::ArrowLeft, -1, 0),
                    (Key::ArrowRight, 1, 0),
                    (Key::ArrowUp, 0, -1),
                    (Key::ArrowDown, 0, 1),
                ]
                .into_iter()
                .filter(|(k, _, _)| i.key_pressed(*k))
                .map(|(_, dx, dy)| (dx, dy))
                .collect::<Vec<_>>()
            });
            if let Some(r) = rd(&mut cx.rundown) {
                for (dx, dy) in keys {
                    self.grid.navigate_cursor(dx, dy, r);
                }
            }
        }
        self.act(acts, cx);
        self.icon_dialog(ui, cx);
    }

    fn cell_ui(&self, ui: &mut Ui, rect: Rect, index: usize, r: &dyn Rundown, acts: &mut Vec<Act>) {
        let g = &self.grid;
        let cell = &g.cells[index];
        let painter = ui.painter_at(rect);
        let response = ui.interact(
            rect,
            ui.scope_id().with(("simple-cell", cell.slot)),
            Sense::click(),
        );
        // The key is painted: say what it plays, or which slot is free.
        response.widget_info(|| {
            let name = match cell.item {
                Some(item) => SimpleMode::key_label(r, item),
                None => format!("Empty slot {}", cell.slot + 1),
            };
            egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, name)
        });
        let Some(item) = cell.item else {
            // An empty slot: its number, and a target while Move is armed.
            let cursor = cell.slot == g.cursor_slot;
            let (fill, stroke) = if g.move_mode {
                (
                    rgba(45, 60, 80, 140),
                    Stroke::new(
                        2.0,
                        if cursor {
                            rgba(150, 200, 250, 240)
                        } else {
                            rgba(100, 160, 220, 220)
                        },
                    ),
                )
            } else if cursor {
                (
                    rgba(55, 55, 55, 160),
                    Stroke::new(2.0, rgba(200, 200, 200, 220)),
                )
            } else {
                (
                    rgba(35, 35, 35, 120),
                    Stroke::new(1.0, rgba(80, 80, 80, 160)),
                )
            };
            painter.rect(
                rect,
                CornerRadius::same(6),
                fill,
                stroke,
                StrokeKind::Inside,
            );
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                (cell.slot + 1).to_string(),
                FontId::proportional(16.0),
                rgba(90, 90, 90, 140),
            );
            if response.clicked() {
                acts.push(Act::Empty(cell.slot));
            }
            return;
        };
        let Some(d) = r.item(item) else { return };
        let selected = g.selected == Some(item);
        let fill = parse_color(&d.color).unwrap_or(rgba(50, 50, 50, 235));
        let stroke = if selected {
            Stroke::new(3.0, Color32::from_rgb(0x50, 0xc8, 0x78))
        } else {
            Stroke::new(1.0, rgba(95, 95, 95, 220))
        };
        let label = SimpleMode::key_label(r, item);

        match &cell.kind {
            CellKind::Separator => {
                // applySelectionStyles styles a heading like a key: the
                // item's colour, its border, 8 px corners.
                painter.rect(
                    rect,
                    CornerRadius::same(8),
                    fill,
                    stroke,
                    StrokeKind::Inside,
                );
                let size = if d.simple.label_size > 0 {
                    d.simple.label_size
                } else {
                    12
                };
                let text = qtcompat::string::trimmed(&d.label).to_string();
                if !text.is_empty() {
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        text,
                        FontId::new(size as f32, bold_family(ui.ctx())),
                        rgba(210, 210, 210, 210),
                    );
                }
                if response.clicked() {
                    acts.push(Act::Select(item));
                }
                caspar_common::menu::context_menu(&response, |ui| {
                    if caspar_common::menu::entry(ui, "Remove from Grid").clicked() {
                        acts.push(Act::Remove(item));
                        ui.close();
                    }
                });
            }
            CellKind::Shotbox { rows } => {
                painter.rect(
                    rect,
                    CornerRadius::same(8),
                    fill,
                    stroke,
                    StrokeKind::Inside,
                );
                if response.clicked() {
                    acts.push(Act::Shotbox(item));
                }
                caspar_common::menu::context_menu(&response, |ui| {
                    if caspar_common::menu::entry(ui, "Remove from Grid").clicked() {
                        acts.push(Act::Remove(item));
                        ui.close();
                    }
                });
                let inner = rect.shrink2(Vec2::new(5.0, 4.0));
                ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(3.0);
                    ui.label(RichText::new(&label).size(11.0).strong().color(rgba(210, 210, 210, 200)));
                    if rows.is_empty() {
                        ui.label(RichText::new("Move items in with the Move button").size(10.0).color(rgba(130, 130, 130, 170)));
                    }
                    for &row in rows {
                        let Some(rd) = r.item(row) else { continue };
                        let row_response = ui
                            .horizontal(|ui| {
                                ui.set_height(crate::simple_mode::SHOTBOX_ROW_HEIGHT as f32 - 8.0);
                                // Elided, not wrapped: qMax(20, box->width() - 110).
                                let key_label = caspar_widgets::elide_right(ui, &SimpleMode::key_label(r, row), &egui::FontId::proportional(11.0), (rect.width() - 110.0).max(20.0));
                                ui.label(RichText::new(key_label).size(11.0).color(rgba(235, 235, 235, 230)));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let mut control = |ui: &mut Ui, glyph: &str, colour: Color32, kind: PlayoutType| {
                                        if ui.add_sized(Vec2::new(24.0, 22.0), Button::new(RichText::new(glyph).size(10.0).color(Color32::WHITE)).fill(colour)).clicked() {
                                            acts.push(Act::Fire(row, kind));
                                        }
                                    };
                                    if rd.simple.next_button {
                                        control(ui, "\u{23ED}", rgba(70, 70, 70, 220), PlayoutType::Next);
                                    }
                                    if g.show_preview_controls {
                                        control(ui, "PVW", rgba(45, 75, 120, 220), PlayoutType::Preview);
                                    }
                                    if g.show_play_stop {
                                        control(ui, "\u{25A0}", rgba(120, 45, 45, 220), PlayoutType::Stop);
                                        control(ui, "\u{25B6}", rgba(40, 110, 60, 220), PlayoutType::Play);
                                    }
                                });
                            })
                            .response;
                        caspar_common::menu::context_menu(&row_response, |ui| {
                            if caspar_common::menu::entry(ui, "Take out of Shotbox").clicked() {
                                acts.push(Act::TakeOut(row));
                                ui.close();
                            }
                        });
                    }
                });
            }
            CellKind::Key | CellKind::Empty => {
                painter.rect(
                    rect,
                    CornerRadius::same(8),
                    fill,
                    stroke,
                    StrokeKind::Inside,
                );
                if response.clicked() {
                    acts.push(Act::Select(item));
                }
                caspar_common::menu::context_menu(&response, |ui| {
                    caspar_common::menu::menu_button(ui, "Label Size", |ui| {
                        for (name, value) in LABEL_SIZES {
                            if caspar_common::menu::check_entry(
                                ui,
                                true,
                                d.simple.label_size == value,
                                name,
                            )
                            .clicked()
                            {
                                acts.push(Act::LabelSize(item, value));
                                ui.close();
                            }
                        }
                    });
                    caspar_common::menu::menu_button(ui, "Button Size", |ui| {
                        caspar_common::menu::menu_button(ui, "Width", |ui| {
                            for (name, value) in WIDTHS {
                                if caspar_common::menu::check_entry(
                                    ui,
                                    true,
                                    d.simple.width.max(1) == value,
                                    name,
                                )
                                .clicked()
                                {
                                    acts.push(Act::Width(item, value));
                                    ui.close();
                                }
                            }
                        });
                        caspar_common::menu::menu_button(ui, "Height", |ui| {
                            for (name, value) in HEIGHTS {
                                if caspar_common::menu::check_entry(
                                    ui,
                                    true,
                                    d.simple.height == value,
                                    name,
                                )
                                .clicked()
                                {
                                    acts.push(Act::Height(item, value));
                                    ui.close();
                                }
                            }
                        });
                    });
                    if caspar_common::menu::entry(ui, "Set Icon...").clicked() {
                        acts.push(Act::Icon(item));
                        ui.close();
                    }
                    caspar_common::menu::separator(ui);
                    if caspar_common::menu::entry(ui, "Remove from Grid").clicked() {
                        acts.push(Act::Remove(item));
                        ui.close();
                    }
                });
                // Tally strip along the top edge: lit while this is the last
                // thing fired on its channel.
                let inner = rect.shrink(CELL_MARGIN as f32);
                let tally =
                    Rect::from_min_size(inner.min, Vec2::new(inner.width(), TALLY_HEIGHT as f32));
                if g.is_lit(item, d.base_channel) {
                    painter.rect_filled(tally, CornerRadius::same(2), active_color(d.base_channel));
                }
                let body = Rect::from_min_max(
                    inner.min + Vec2::new(0.0, TALLY_HEIGHT as f32 + CELL_SPACING as f32),
                    inner.max,
                );
                ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(CELL_SPACING as f32);
                    let controls = g.controls_height(r, item);
                    let bold = bold_family(ui.ctx());
                    // The height the buttons really get (see `button_height`).
                    let shown = self.button_height.unwrap_or(controls as f32);
                    if controls > 0 {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().interact_size.y = shown;
                            ui.spacing_mut().button_padding = Vec2::ZERO;
                            let mut list: Vec<(&str, Color32, PlayoutType)> = Vec::new();
                            if g.show_play_stop {
                                list.push(("\u{25B6}", rgba(40, 100, 40, 230), PlayoutType::Play));
                                list.push(("\u{25A0}", rgba(120, 40, 40, 230), PlayoutType::Stop));
                            }
                            if g.show_preview_controls {
                                list.push(("PVW", rgba(125, 95, 35, 230), PlayoutType::Preview));
                            }
                            if d.simple.next_button {
                                list.push(("\u{23ED}", rgba(45, 75, 110, 230), PlayoutType::Next));
                            }
                            let n = list.len() as f32;
                            let w = (body.width() - CELL_SPACING as f32 * (n - 1.0)) / n;
                            let glyph = (controls * 2 / 5).clamp(16, 40) as f32;
                            for (text, colour, kind) in list {
                                let size = if text == "PVW" {
                                    (controls / 4).clamp(9, 18) as f32
                                } else {
                                    glyph
                                };
                                // Qt cuts a glyph taller than its button.
                                let size = size.min(shown - 2.0).max(8.0);
                                if ui
                                    .add_sized(
                                        Vec2::new(w, shown),
                                        Button::new(
                                            RichText::new(text)
                                                .size(size)
                                                .family(bold.clone())
                                                .color(Color32::WHITE),
                                        )
                                        .fill(colour)
                                        .corner_radius(4.0)
                                        .min_size(Vec2::new(0.0, shown)),
                                    )
                                    // makeControl(glyph, css, toolTip).
                                    .qt_tooltip(control_tip(kind))
                                    .clicked()
                                {
                                    acts.push(Act::Fire(item, kind));
                                }
                            }
                        });
                    }
                    chip(
                        ui,
                        Vec2::new(body.width(), BADGE_HEIGHT as f32),
                        channel_color(d.base_channel),
                        &badge_text(d.base_channel, d.videolayer),
                        10.0,
                        Color32::WHITE,
                    );
                    // The icon and label sit in the middle of what the
                    // controls, badge and invoke buttons leave (the cell's two
                    // centring stretches).
                    let invokes = collect_invoke_buttons(r, item).len() as f32;
                    let below = invokes * (22.0 + CELL_SPACING as f32);
                    let size = if d.simple.label_size > 0 {
                        d.simple.label_size
                    } else {
                        13
                    } as f32;
                    let mut content = ui
                        .painter()
                        .layout(
                            label.clone(),
                            FontId::new(size, bold.clone()),
                            Color32::WHITE,
                            body.width(),
                        )
                        .size()
                        .y;
                    if !d.simple.icon.is_empty() {
                        content += 36.0 + CELL_SPACING as f32;
                    }
                    let free = ui.available_height() - below - content;
                    if free > 0.0 && !SimpleMode::is_dropdown(r, item) {
                        ui.add_space(free / 2.0);
                    }
                    ui.vertical_centered(|ui| {
                        if !d.simple.icon.is_empty() {
                            ui.label(RichText::new(&d.simple.icon).size(26.0));
                        }
                        ui.label(
                            RichText::new(&label)
                                .size(size)
                                .family(bold.clone())
                                .color(Color32::WHITE),
                        );
                        if SimpleMode::is_dropdown(r, item) {
                            let (choices, chosen) = SimpleMode::dropdown_choices(r, item);
                            // One line, elided, the whole text as the tip
                            // (showSelection).
                            let shown = caspar_widgets::elide_right(
                                ui,
                                &choices[chosen],
                                &egui::FontId::proportional(11.0),
                                body.width() - 4.0,
                            );
                            ui.label(
                                RichText::new(shown)
                                    .size(11.0)
                                    .color(rgba(190, 200, 225, 230)),
                            )
                            .qt_tooltip(&choices[chosen]);
                            let mut index = chosen;
                            let (combo, activated) =
                                caspar_widgets::ComboBox::from_id_salt(("dropdown", item))
                                    .width(body.width())
                                    // WheelGuard::apply(chooser): the wheel
                                    // only after a click.
                                    .wheel_needs_focus(true)
                                    // setFocusPolicy(Qt::ClickFocus): Tab
                                    // passes the chooser by.
                                    .click_focus_only(true)
                                    .show_index_activated(ui, &mut index, choices.len(), |i| {
                                        choices[i].clone()
                                    });
                            combo.qt_tooltip("Choose which item in this group Play/F2 fires");
                            // QComboBox::activated: also a pick of the same
                            // entry, which makes this key the current row.
                            if let Some(index) = activated {
                                acts.push(Act::Dropdown(item, index as i32));
                            }
                        }
                    });
                    if free > 0.0 && !SimpleMode::is_dropdown(r, item) {
                        ui.add_space(free / 2.0);
                    }
                    for (i, invoke) in collect_invoke_buttons(r, item).iter().enumerate() {
                        if ui
                            .add_sized(
                                Vec2::new(body.width(), 22.0),
                                Button::new(
                                    RichText::new(&invoke.label)
                                        .size(11.0)
                                        .color(Color32::WHITE),
                                )
                                .fill(rgba(55, 55, 75, 230)),
                            )
                            .clicked()
                        {
                            acts.push(Act::Invoke(index, i));
                        }
                    }
                });
                if !d.note.trim().is_empty() {
                    // `HoverNote::attach(cell, command, QString())`.
                    response.qt_tooltip_ui(
                        &caspar_common::reference_image::hover_with_hint("", &d.note, ""),
                        |ui| caspar_common::tool_tip::note_hover(ui, &d.note, ""),
                    );
                }
            }
        }
    }

    fn bar_ui(&mut self, ui: &mut Ui, cx: &mut SimpleModeContext<'_>, acts: &mut Vec<Act>) {
        ui.horizontal(|ui| {
            let (mut columns, mut rows) = grid_size(cx.config);
            ui.label(
                RichText::new("Grid:")
                    .size(11.0)
                    .color(rgba(170, 170, 170, 200)),
            );
            let c = ui
                .add(
                    caspar_widgets::SpinBox::new(&mut columns)
                        .range(1..=12)
                        // WheelGuard: the wheel only after a click.
                        .wheel_needs_focus(true),
                )
                .qt_tooltip("Columns");
            ui.label(
                RichText::new("\u{d7}")
                    .size(11.0)
                    .color(rgba(170, 170, 170, 200)),
            );
            let r = ui
                .add(
                    caspar_widgets::SpinBox::new(&mut rows)
                        .range(1..=12)
                        // WheelGuard: the wheel only after a click.
                        .wheel_needs_focus(true),
                )
                .qt_tooltip("Rows");
            if c.changed() || r.changed() {
                set_grid_size(cx.config, columns, rows);
                self.dirty = true;
            }
            ui.add_space(12.0);
            let has = self.grid.has_selection();
            let mut moving = self.grid.move_mode;
            if ui
                .add_enabled(has, egui::Button::selectable(moving, "Move"))
                .qt_tooltip("Move the selected button: press, then click a free slot")
                .clicked()
            {
                moving = !moving;
                self.grid.set_move_mode(moving);
            }
            ui.add_space(12.0);
            if ui
                .add_enabled(has, Button::new("Remove").fill(rgba(110, 45, 45, 220)))
                .qt_tooltip(
                    "Remove the selected button from the grid (the rundown item itself is kept)",
                )
                .clicked()
            {
                if let Some(item) = self.grid.selected {
                    acts.push(Act::Remove(item));
                }
            }
            ui.label(
                RichText::new(self.grid.hint())
                    .size(10.0)
                    .color(rgba(130, 130, 130, 180)),
            );
        });
    }

    fn act(&mut self, acts: Vec<Act>, cx: &mut SimpleModeContext<'_>) {
        let Some(r) = rd(&mut cx.rundown) else { return };
        for a in acts {
            match a {
                Act::Select(item) => {
                    r.set_current(Some(item));
                    self.grid.item_selected(Some(item));
                }
                Act::Empty(slot) => self.dirty |= self.grid.empty_slot_pressed(slot, r),
                Act::Shotbox(item) => {
                    if self.grid.shotbox_pressed(item, r) {
                        self.dirty = true;
                    } else {
                        self.grid.item_selected(Some(item));
                    }
                }
                Act::Fire(item, kind) => self.grid.fire(item, kind, cx.events),
                Act::Invoke(cell, i) => {
                    if let Some(item) = self.grid.cells.get(cell).and_then(|c| c.item) {
                        if let Some(invoke) = collect_invoke_buttons(r, item).get(i) {
                            self.grid.fire_invoke(invoke, cx.events);
                        }
                    }
                }
                Act::Remove(item) => {
                    self.grid.remove_from_grid(item, r);
                    self.dirty = true;
                }
                Act::LabelSize(item, v) => {
                    self.grid.set_label_size(item, v, r);
                    self.dirty = true;
                }
                Act::Width(item, v) => {
                    self.grid.set_width(item, v, r);
                    self.dirty = true;
                }
                Act::Height(item, v) => {
                    self.grid.set_height(item, v, r);
                    self.dirty = true;
                }
                Act::Icon(item) => {
                    let icon = r
                        .item(item)
                        .map(|d| d.simple.icon.clone())
                        .unwrap_or_default();
                    self.icon_edit = Some((item, SimpleIconDialog::new(&icon)));
                }
                Act::Dropdown(item, i) => self.grid.choose_dropdown(item, i, r),
                Act::TakeOut(row) => {
                    r.set_current(Some(row));
                    r.move_current_out_of_group();
                    self.grid.structure_changed();
                    self.dirty = true;
                }
            }
        }
    }

    /// Set Icon...: `SimpleIconDialog` over the key's icon. The icon is a
    /// text glyph, so it travels in the rundown XML.
    fn icon_dialog(&mut self, ui: &mut Ui, cx: &mut SimpleModeContext<'_>) {
        let Some((item, mut dialog)) = self.icon_edit.take() else {
            return;
        };
        let mut done = None;
        // SimpleIconDialog: "Select Icon", `exec()`ed, a window of its own.
        let window = caspar_common::os_window::OsWindow::new(SimpleIconDialog::TITLE)
            .id(egui::Id::unique("simple-icon"))
            .behaviour(&caspar_common::dialog_behaviour::SIMPLE_ICON)
            .show(ui.ctx(), |ui| done = dialog.ui(ui));
        // The title bar's close is the dialog's reject().
        if done.is_none() && window.close_requested {
            done = Some(IconChoice::Cancelled);
        }
        match done {
            Some(IconChoice::Chosen(icon)) => {
                if let Some(r) = rd(&mut cx.rundown) {
                    self.grid.set_icon(item, &icon, r);
                }
                self.dirty = true;
            }
            Some(IconChoice::Cancelled) => {}
            None => self.icon_edit = Some((item, dialog)),
        }
    }
}

fn rd<'s>(o: &'s mut Option<&mut dyn Rundown>) -> Option<&'s mut dyn Rundown> {
    match o {
        Some(r) => Some(&mut **r),
        None => None,
    }
}

/// The tooltip `SimpleModeWidget` gives a key's control button
/// (`makeControl(..., "Play")` and the others).
fn control_tip(kind: PlayoutType) -> &'static str {
    match kind {
        PlayoutType::Play => "Play",
        PlayoutType::Stop => "Stop",
        PlayoutType::Preview => "Preview",
        PlayoutType::Next => "Next",
        _ => "",
    }
}
