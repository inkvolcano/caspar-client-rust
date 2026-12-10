//! The Sheets panel in egui: project and tab pickers, refresh, the poll
//! interval, the status line, the ≡ menu (Refresh Projects, Edit Actions...,
//! Columns, Collapse), the standalone buttons and the table with its row
//! buttons. Everything it shows and does is [`SheetsPanelModel`]'s.

use crate::actions_dialog::{parse_color, DialogResult, SheetsActionsDialog};
use crate::panel::{SheetsActionDef, SheetsPanelModel, POLL_CHOICES};
use caspar_common::qt_chrome::QtScrollArea as _;
use caspar_common::tool_tip::QtToolTip;
use egui::{Color32, RichText, Stroke};

/// The Sheets panel: the model and its dialog, drawn with egui.
pub struct SheetsPanel {
    /// The panel's state.
    pub model: SheetsPanelModel,
    /// The actions dialog, while it is open.
    pub dialog: Option<SheetsActionsDialog>,
}

impl SheetsPanel {
    /// A panel over `model`.
    pub fn new(model: SheetsPanelModel) -> Self {
        Self {
            model,
            dialog: None,
        }
    }

    /// The panel's height in the dock (`Panel::DEFAULT_SHEETS_HEIGHT`, or
    /// the compact height when collapsed).
    pub fn height(&self) -> f32 {
        if self.model.collapsed {
            crate::panel::COMPACT_SHEETS_HEIGHT
        } else {
            crate::panel::DEFAULT_SHEETS_HEIGHT
        }
    }

    /// Draws the panel for one frame.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        self.model.pump();
        if self.model.poll_seconds > 0 {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(500));
        }

        ui.horizontal(|ui| {
            ui.strong("Sheets");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.menu(ui);
            });
        });
        if self.model.collapsed {
            self.dialog_ui(ui);
            return;
        }

        self.toolbar(ui);
        self.standalone(ui);
        self.table(ui);
        self.dialog_ui(ui);
    }

    fn menu(&mut self, ui: &mut egui::Ui) {
        caspar_common::menu::menu_button(ui, "\u{2261}", |ui| {
            caspar_common::panel_layout_menu::ui::entries(ui, "Sheets");
            if caspar_common::menu::entry(ui, "Refresh Projects").clicked() {
                self.model.discover_projects();
                ui.close();
            }
            if caspar_common::menu::entry(ui, "Edit Actions...").clicked() {
                self.edit_actions();
                ui.close();
            }
            caspar_common::menu::menu_button(ui, "Columns", |ui| {
                let columns = self.model.column_menu();
                if self.model.headers.is_empty() {
                    ui.add_enabled(false, egui::Button::new("(No columns loaded)"));
                    return;
                }
                for (name, shown) in columns {
                    let mut checked = shown;
                    if caspar_common::menu::toggle_entry(ui, &mut checked, &name) {
                        self.model.set_column_hidden(&name, !checked);
                    }
                }
                caspar_common::menu::separator(ui);
                if caspar_common::menu::entry(ui, "Show All").clicked() {
                    self.model.show_all_columns();
                    ui.close();
                }
            });
            caspar_common::menu::separator(ui);
            let label = if self.model.collapsed {
                "Expand"
            } else {
                "Collapse"
            };
            if caspar_common::menu::entry(ui, label).clicked() {
                self.model.toggle_collapsed();
                ui.close();
            }
        })
        .response
        .accessible_name("Menu");
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let projects: Vec<String> =
                self.model.projects.iter().map(|p| p.name.clone()).collect();
            let mut picked = None;
            // The combo boxes at their Qt size: as wide as their empty text
            // and arrow, the poll box as wide as "30s".
            egui::ComboBox::from_id_salt("sheets-project")
                .selected_text(self.model.project_name())
                .width(56.0)
                .show_ui(ui, |ui| {
                    for (i, name) in projects.iter().enumerate() {
                        if ui
                            .selectable_label(self.model.project_index == Some(i), name)
                            .clicked()
                        {
                            picked = Some(i);
                        }
                    }
                })
                .response
                .qt_tooltip("Project (folder with project.js in a device template path)")
                .accessible_name("Project (folder with project.js in a device template path)");
            if let Some(i) = picked {
                self.model.select_project(i);
            }

            let tabs = self.model.tabs.clone();
            let mut picked = None;
            egui::ComboBox::from_id_salt("sheets-tab")
                .selected_text(self.model.current_tab())
                .width(56.0)
                .show_ui(ui, |ui| {
                    for (i, name) in tabs.iter().enumerate() {
                        if ui
                            .selectable_label(self.model.tab_index == Some(i), name)
                            .clicked()
                        {
                            picked = Some(i);
                        }
                    }
                })
                .response
                .qt_tooltip("Sheet tab")
                .accessible_name("Sheet tab");
            if let Some(i) = picked {
                self.model.select_tab(i);
            }

            // pushButtonRefresh: the ↻ glyph, its words in the tooltip
            // and for screen readers.
            if ui
                .button("\u{21BB}")
                .qt_tooltip("Refresh sheet data")
                .accessible_name("Refresh sheet data")
                .clicked()
            {
                self.model.refresh();
            }

            let current = POLL_CHOICES
                .iter()
                .find(|(_, s)| *s == self.model.poll_seconds)
                .map(|(l, _)| *l)
                .unwrap_or("30s");
            let mut poll = None;
            egui::ComboBox::from_id_salt("sheets-poll")
                .selected_text(current)
                .width(50.0)
                .show_ui(ui, |ui| {
                    for (label, seconds) in POLL_CHOICES {
                        if ui
                            .selectable_label(self.model.poll_seconds == seconds, label)
                            .clicked()
                        {
                            poll = Some(seconds);
                        }
                    }
                })
                .response
                .qt_tooltip("Auto-refresh interval")
                .accessible_name("Auto-refresh interval");
            if let Some(seconds) = poll {
                self.model.set_poll_seconds(seconds);
            }

            // labelStatus: `color: rgba(180, 180, 180, 180); font-size: 10px;`
            // in the .ui, whatever the theme.
            let status = egui::RichText::new(&self.model.status)
                .size(10.0)
                .color(egui::Color32::from_rgba_unmultiplied(180, 180, 180, 180));
            ui.add(egui::Label::new(status).truncate())
                .qt_tooltip(&self.model.status);
        });
    }

    fn standalone(&mut self, ui: &mut egui::Ui) {
        let actions = self.model.actions();
        if actions.standalone.is_empty() {
            return;
        }
        let mut pressed = None;
        ui.horizontal_wrapped(|ui| {
            for (i, label, key, lit) in self.model.standalone_buttons() {
                let def = &actions.standalone[i];
                if action_button(ui, &label, def, lit).clicked() {
                    pressed = Some((def.clone(), key));
                }
            }
        });
        if let Some((def, key)) = pressed {
            self.model.execute_action(&def, -1, &key);
        }
    }

    fn table(&mut self, ui: &mut egui::Ui) {
        let hidden = self.model.hidden_columns();
        let headers = self.model.headers.clone();
        let shown: Vec<usize> = (0..headers.len())
            .filter(|c| !hidden.contains(&headers[*c]))
            .collect();
        let actions = self.model.actions();
        let has_row_buttons = !actions.row_buttons.is_empty();
        let mut pressed = None;

        // treeWidgetData: a framed list on the input background, there even
        // before a sheet has loaded.
        let visuals = ui.visuals().clone();
        egui::Frame::new()
            .fill(visuals.extreme_bg_color)
            .stroke(visuals.widgets.noninteractive.bg_stroke)
            .inner_margin(2)
            .show(ui, |ui| {
                egui::ScrollArea::both()
                    .id_salt(("sheets-table", self.model.render_key()))
                    .auto_shrink([false, false])
                    .show_qt(ui, |ui| {
                        egui::Grid::new(("sheets-grid", self.model.render_key()))
                            .striped(true)
                            .num_columns(shown.len() + usize::from(has_row_buttons))
                            .show(ui, |ui| {
                                for &c in &shown {
                                    ui.strong(&headers[c]);
                                }
                                if has_row_buttons {
                                    ui.label("");
                                }
                                ui.end_row();

                                for (r, row) in self.model.rows.iter().enumerate() {
                                    for &c in &shown {
                                        ui.label(row.get(c).map(String::as_str).unwrap_or(""));
                                    }
                                    if has_row_buttons {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 3.0;
                                            for (i, label, key, lit) in self.model.row_buttons(r) {
                                                let def = &actions.row_buttons[i];
                                                if action_button(ui, &label, def, lit).clicked() {
                                                    pressed = Some((def.clone(), r, key));
                                                }
                                            }
                                        });
                                    }
                                    ui.end_row();
                                }
                            });
                    });
            });

        if let Some((def, row, key)) = pressed {
            self.model.execute_action(&def, row as i32, &key);
        }
    }

    fn edit_actions(&mut self) {
        let tab = self.model.current_tab();
        if tab.is_empty() {
            return;
        }
        self.dialog = Some(SheetsActionsDialog::new(
            &tab,
            self.model.headers.clone(),
            self.model.template_names(),
            self.model.actions(),
        ));
    }

    fn dialog_ui(&mut self, ui: &mut egui::Ui) {
        let Some(dialog) = self.dialog.as_mut() else {
            return;
        };
        match dialog.show(ui.ctx()) {
            Some(DialogResult::Saved(actions)) => {
                self.dialog = None;
                self.model.set_actions(actions);
            }
            Some(DialogResult::Cancelled) => self.dialog = None,
            None => {}
        }
    }
}

/// `styleActionButton`: its colour (or dark grey), white bold text, a green
/// border while its toggle is on air.
pub fn action_button(
    ui: &mut egui::Ui,
    label: &str,
    def: &SheetsActionDef,
    lit: bool,
) -> egui::Response {
    let fill = parse_color(&def.color).unwrap_or(Color32::from_rgba_unmultiplied(60, 60, 60, 220));
    let stroke = if lit {
        Stroke::new(2.0, Color32::from_rgb(0x50, 0xc8, 0x78))
    } else {
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(90, 90, 90, 200))
    };
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .color(Color32::WHITE)
                .strong()
                .size(11.0),
        )
        .fill(fill)
        .stroke(stroke)
        .corner_radius(3.0),
    )
}
