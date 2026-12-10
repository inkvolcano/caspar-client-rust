//! `SimpleInspectorWidget`: Simple Mode's stripped-down inspector. Label,
//! channel and layer, and for templates the key/value data with Update.

use crate::host::{InspectorEvent, ItemId, ItemKind, KeyValue, PlayoutType, Value};
use crate::key_value_dialog::{DialogOutcome, KeyValueDialog};
use crate::section::{self, Ctx, Section};
use caspar_common::qt_chrome::QtScrollArea as _;
use caspar_common::tool_tip::QtToolTip;

/// `Panel::DEFAULT_SIMPLE_INSPECTOR_HEIGHT`.
pub const DEFAULT_HEIGHT: f32 = 320.0;
/// The height of the panel while collapsed: its tab bar.
pub const COLLAPSED_HEIGHT: f32 = 25.0;
/// `PanelHelper::isPanelCollapsed("SimpleInspector")` reads this row.
pub const COLLAPSED_CONFIG: &str = "PanelCollapsed_SimpleInspector";

/// The last part of a library label (`getLabel().split('/').last()`).
pub fn short_label(label: &str) -> &str {
    label.rsplit('/').next().unwrap_or(label)
}

#[derive(Default)]
/// The Simple Inspector panel: the selected template's fields, for operators.
pub struct SimpleInspector {
    item: Option<ItemId>,
    template: bool,
    has_item: bool,
    collapsed: bool,
    collapse_loaded: bool,
    label: String,
    channel: i32,
    videolayer: i32,
    rows: Vec<KeyValue>,
    current: Option<usize>,
    dialog: Option<(KeyValueDialog, bool)>,
}

impl SimpleInspector {
    /// An empty panel.
    pub fn new() -> Self {
        Self {
            channel: 1,
            ..Self::default()
        }
    }

    /// Whether the panel is collapsed.
    pub fn is_collapsed(&self) -> bool {
        self.collapsed
    }

    /// The fixed height the panel asks its dock cell for.
    pub fn height(&self) -> f32 {
        if self.collapsed {
            COLLAPSED_HEIGHT
        } else {
            DEFAULT_HEIGHT
        }
    }

    /// The template field rows.
    pub fn rows(&self) -> &[KeyValue] {
        &self.rows
    }

    /// The selected item's label.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// `toggleExpandCollapse`.
    pub fn toggle_collapsed(&mut self, cx: &mut Ctx) {
        self.collapsed = !self.collapsed;
        cx.host
            .set_config(COLLAPSED_CONFIG, if self.collapsed { "true" } else { "" });
    }

    fn template_item(&self, cx: &Ctx) -> Option<ItemId> {
        cx.alive(self.item).filter(|_| self.template)
    }

    /// `syncDataToCommand`.
    /// The key/value dialog was accepted: the current row changes, or a new
    /// row is appended at the end, unlike the full inspector.
    fn accept_row(&mut self, row: KeyValue, editing: bool) {
        if editing {
            if let Some(current) = self.current.and_then(|i| self.rows.get_mut(i)) {
                *current = row;
            }
        } else {
            self.rows.push(row);
            self.current = Some(self.rows.len() - 1);
        }
    }

    fn sync(&self, cx: &mut Ctx) {
        if let Some(item) = self.template_item(cx) {
            cx.set(
                item,
                "templateDataModels",
                Value::KeyValues(self.rows.clone()),
            );
        }
    }

    fn update_clicked(&self, cx: &mut Ctx) {
        if cx.alive(self.item).is_none() {
            return;
        }
        self.sync(cx);
        // Acts on the rundown's current item, the selected button's item.
        cx.fire(InspectorEvent::ExecutePlayout(PlayoutType::Update));
    }
}

impl Section for SimpleInspector {
    fn rundown_item_selected(&mut self, cx: &mut Ctx) {
        let selection = cx.selection.cloned();
        self.item = selection.as_ref().map(|s| s.item);
        self.template = selection
            .as_ref()
            .is_some_and(|s| s.kind == ItemKind::Template);
        self.has_item = selection.is_some();
        match &selection {
            Some(sel) => {
                self.label = short_label(&sel.library.label).to_string();
                self.channel = cx.get(sel.item, "baseChannel").as_int().clamp(1, 99);
                self.videolayer = cx.get(sel.item, "videolayer").as_int().clamp(0, 999);
            }
            None => self.label.clear(),
        }
        self.rows.clear();
        self.current = None;
        if let Some(item) = self.template_item(cx) {
            self.rows = cx.get(item, "templateDataModels").as_key_values();
        }
    }

    fn empty_rundown(&mut self, _cx: &mut Ctx) {
        self.item = None;
        self.template = false;
        self.has_item = false;
        self.label.clear();
        self.rows.clear();
        self.current = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, cx: &mut Ctx) {
        if !self.collapse_loaded {
            self.collapse_loaded = true;
            self.collapsed = cx.host.config(COLLAPSED_CONFIG) == "true";
        }
        let mut toggle = false;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Inspector").strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                caspar_common::menu::menu_button(ui, "\u{2261}", |ui| {
                    caspar_common::panel_layout_menu::ui::entries(ui, "SimpleInspector");
                    if caspar_common::menu::entry(
                        ui,
                        if self.collapsed { "Expand" } else { "Collapse" },
                    )
                    .clicked()
                    {
                        toggle = true;
                        ui.close();
                    }
                })
                .response
                .accessible_name("Menu");
            });
        });
        if toggle {
            self.toggle_collapsed(cx);
        }
        if self.collapsed {
            return;
        }

        let enabled = self.has_item && cx.alive(self.item).is_some();
        egui::Grid::new("simple-inspector-form")
            .num_columns(2)
            .show(ui, |ui| {
                ui.label("Label:");
                let response = section::line_edit(ui, &mut self.label, enabled, None, "");
                // editingFinished: Enter, or focus leaving the field.
                if caspar_common::text_field::editing_finished(&response) && enabled {
                    cx.fire(InspectorEvent::LabelChanged(self.label.clone()));
                }
                ui.end_row();
                ui.label("Ch / Layer:");
                ui.horizontal(|ui| {
                    if section::spin_named(ui, &mut self.channel, 1, 99, enabled, "Channel") {
                        if let Some(item) = cx.alive(self.item) {
                            cx.set(item, "channel", Value::Int(self.channel));
                        }
                    }
                    if section::spin_named(ui, &mut self.videolayer, 0, 999, enabled, "Video layer")
                    {
                        if let Some(item) = cx.alive(self.item) {
                            cx.set(item, "videolayer", Value::Int(self.videolayer));
                        }
                    }
                });
                ui.end_row();
            });

        let mut add = false;
        let mut remove = false;
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.template {
                    remove = crate::section::dark_image_button(
                        ui,
                        "Remove.png",
                        "RemoveHover.png",
                        "Remove selected key",
                    );
                    add = crate::section::dark_image_button(
                        ui,
                        "Add.png",
                        "AddHover.png",
                        "Add a key/value (with edit mode)",
                    );
                }
                let update = egui::Button::new(
                    egui::RichText::new("Update")
                        .size(10.0)
                        .strong()
                        .color(egui::Color32::WHITE),
                )
                .fill(egui::Color32::from_rgba_unmultiplied(50, 80, 120, 220));
                if ui
                    .add_enabled(enabled, update)
                    .qt_tooltip("Send the key/values below to the on-air template")
                    .clicked()
                {
                    self.update_clicked(cx);
                }
            });
        });

        let mut edit = false;
        let mut changed = false;
        if self.template {
            egui::ScrollArea::vertical()
                .id_salt("simple-inspector-data")
                .show_qt(ui, |ui| {
                    egui::Grid::new("simple-inspector-data-grid")
                        .num_columns(2)
                        .striped(true)
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new("Key").strong());
                            ui.label(egui::RichText::new("Value").strong());
                            ui.end_row();
                            for i in 0..self.rows.len() {
                                let key = ui.add(egui::Button::selectable(
                                    self.current == Some(i),
                                    self.rows[i].key.clone(),
                                ));
                                if key.clicked() {
                                    self.current = Some(i);
                                }
                                if key.double_clicked() {
                                    self.current = Some(i);
                                    edit = true;
                                }
                                let value = ui.add(
                                    caspar_common::text_field::TextField::singleline(
                                        &mut self.rows[i].value,
                                    )
                                    .desired_width(f32::INFINITY),
                                );
                                if value.gained_focus() {
                                    self.current = Some(i);
                                }
                                changed |= value.changed();
                                ui.end_row();
                            }
                        });
                });
        }
        if changed {
            self.sync(cx);
        }
        if add && self.template_item(cx).is_some() {
            let mut dialog = KeyValueDialog::new("New Template Data").near_cursor(ui.ctx());
            dialog.set_key(&format!("f{}", self.rows.len()));
            self.dialog = Some((dialog, false));
        }
        if edit && self.template_item(cx).is_some() {
            if let Some(row) = self.current.and_then(|i| self.rows.get(i)).cloned() {
                let mut dialog = KeyValueDialog::new("Edit Template Data").near_cursor(ui.ctx());
                dialog.set_key(&row.key);
                dialog.set_value(&row.value);
                dialog.set_mode(row.mode);
                dialog.set_cycle_values(&row.cycle_values);
                self.dialog = Some((dialog, true));
            }
        }
        if remove && self.template_item(cx).is_some() {
            if let Some(i) = self.current.filter(|&i| i < self.rows.len()) {
                self.rows.remove(i);
                self.current = if self.rows.is_empty() {
                    None
                } else {
                    Some(i.min(self.rows.len() - 1))
                };
                self.sync(cx);
            }
        }
        if let Some((dialog, editing)) = &mut self.dialog {
            match dialog.show(ui.ctx()) {
                DialogOutcome::Open => {}
                DialogOutcome::Rejected => self.dialog = None,
                DialogOutcome::Accepted(result) => {
                    let row = KeyValue {
                        key: result.key,
                        value: result.value,
                        mode: result.mode,
                        cycle_values: result.cycle_values,
                    };
                    let editing = *editing;
                    self.accept_row(row, editing);
                    self.dialog = None;
                    self.sync(cx);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_label_is_its_last_part() {
        assert_eq!(short_label("folder/sub/name"), "name");
        assert_eq!(short_label("name"), "name");
        assert_eq!(short_label("folder/"), "");
    }

    // difference: panel-inspector/simple-inspector-appends-new-key-end
    #[test]
    fn a_new_key_goes_at_the_end_not_after_the_current_row() {
        let rows = vec![
            KeyValue::new("f0", "a"),
            KeyValue::new("f1", "b"),
            KeyValue::new("f2", "c"),
        ];
        let mut simple = SimpleInspector::new();
        simple.rows = rows.clone();
        simple.current = Some(0);
        simple.accept_row(KeyValue::new("new", "x"), false);
        assert_eq!(simple.rows[3].key, "new");
        assert_eq!(simple.current, Some(3));

        // The full inspector's table puts it after the current row.
        let mut table = crate::sections::KeyValueTable {
            rows,
            current: Some(0),
            ..Default::default()
        };
        assert_eq!(table.insert_after_current(KeyValue::new("new", "x")), 1);
    }
}
