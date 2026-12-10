//! `Widgets/SheetsActionsDialog`: the Sheet Actions editor for one tab - the
//! row buttons and the standalone buttons, each with its label, colour,
//! template, channel and layer, data and action.

use crate::panel::{SheetsActionDef, SheetsTabActions};
use egui::{Color32, RichText};

/// The editor's form for one definition (`editDefinition`).
#[derive(Debug, Clone)]
pub struct DefinitionForm {
    /// The button's label; may contain `{COLUMN}` placeholders.
    pub label: String,
    /// Empty = default.
    pub color: String,
    /// The template it plays.
    pub template_name: String,
    /// The channel it plays on.
    pub channel: i32,
    /// The video layer it plays on.
    pub videolayer: i32,
    /// The template data, as `key=value` pairs.
    pub data: String,
    /// What the button does (play, update, stop or toggle).
    pub action: String,
    /// What OK does with it.
    pub target: FormTarget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Where a saved form goes.
pub enum FormTarget {
    /// A new row button.
    NewRow,
    /// A new standalone button.
    NewStandalone,
    /// The n-th item of the list (row buttons first, then standalone).
    Edit(usize),
}

impl DefinitionForm {
    /// A form filled from `def`, saving to `target`.
    pub fn new(def: &SheetsActionDef, target: FormTarget) -> Self {
        Self {
            label: def.label.clone(),
            color: def.color.clone(),
            template_name: def.template_name.clone(),
            channel: def.channel,
            videolayer: def.videolayer,
            data: def.data.clone(),
            action: def.action.clone(),
            target,
        }
    }

    /// OK: the definition, or `None` when the label is blank (the original
    /// dropped the edit then).
    pub fn accept(&self) -> Option<SheetsActionDef> {
        if self.label.trim().is_empty() {
            return None;
        }
        Some(SheetsActionDef {
            label: self.label.clone(),
            color: self.color.clone(),
            template_name: self.template_name.trim().to_string(),
            channel: self.channel.clamp(1, 99),
            videolayer: self.videolayer.clamp(1, 999),
            data: self.data.trim().to_string(),
            // A combo of the four; anything else shows as the first.
            action: if ["play", "stop", "update", "toggle"].contains(&self.action.as_str()) {
                self.action.clone()
            } else {
                "play".into()
            },
        })
    }
}

/// What the dialog ended with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogResult {
    /// OK: the tab's actions as edited.
    Saved(SheetsTabActions),
    /// Cancel.
    Cancelled,
}

/// The dialog.
#[derive(Debug, Clone)]
pub struct SheetsActionsDialog {
    /// The sheet tab whose actions are edited.
    pub tab_name: String,
    /// The tab's column headers, for placeholders.
    pub headers: Vec<String>,
    /// The library's template names.
    pub template_names: Vec<String>,
    /// The actions being edited.
    pub actions: SheetsTabActions,
    /// The selected entry of the list (row buttons first, then standalone).
    pub selected: Option<usize>,
    /// The definition form, while it is open.
    pub form: Option<DefinitionForm>,
}

impl SheetsActionsDialog {
    /// A dialog editing `actions` of tab `tab_name`.
    pub fn new(
        tab_name: &str,
        headers: Vec<String>,
        template_names: Vec<String>,
        actions: SheetsTabActions,
    ) -> Self {
        Self {
            tab_name: tab_name.to_string(),
            headers,
            template_names,
            actions,
            selected: None,
            form: None,
        }
    }

    /// The dialog's title.
    pub fn title(&self) -> String {
        format!("Sheet Actions \u{2014} {}", self.tab_name)
    }

    /// The list: scope, label, template, ch/layer, data, action, colour.
    pub fn items(&self) -> Vec<[String; 7]> {
        let row = |scope: &str, d: &SheetsActionDef| {
            [
                scope.to_string(),
                d.label.clone(),
                d.template_name.clone(),
                format!("{}/{}", d.channel, d.videolayer),
                d.data.clone(),
                d.action.clone(),
                d.color.clone(),
            ]
        };
        self.actions
            .row_buttons
            .iter()
            .map(|d| row("Row", d))
            .chain(self.actions.standalone.iter().map(|d| row("Standalone", d)))
            .collect()
    }

    fn definition(&self, index: usize) -> Option<&SheetsActionDef> {
        let rows = self.actions.row_buttons.len();
        if index < rows {
            self.actions.row_buttons.get(index)
        } else {
            self.actions.standalone.get(index - rows)
        }
    }

    /// Opens the form for a new row button.
    pub fn add_row_button(&mut self) {
        self.form = Some(DefinitionForm::new(
            &SheetsActionDef::default(),
            FormTarget::NewRow,
        ));
    }

    /// Opens the form for a new standalone button.
    pub fn add_standalone_button(&mut self) {
        self.form = Some(DefinitionForm::new(
            &SheetsActionDef::default(),
            FormTarget::NewStandalone,
        ));
    }

    /// Opens the form on the selected definition.
    pub fn edit_selected(&mut self) {
        if let Some(index) = self.selected {
            if let Some(def) = self.definition(index).cloned() {
                self.form = Some(DefinitionForm::new(&def, FormTarget::Edit(index)));
            }
        }
    }

    /// Removes the selected definition.
    pub fn remove_selected(&mut self) {
        let Some(index) = self.selected else { return };
        let rows = self.actions.row_buttons.len();
        if index < rows {
            self.actions.row_buttons.remove(index);
        } else if index - rows < self.actions.standalone.len() {
            self.actions.standalone.remove(index - rows);
        }
        self.selected = None;
    }

    /// The form's OK.
    pub fn accept_form(&mut self) {
        let Some(form) = self.form.take() else { return };
        let Some(def) = form.accept() else { return };
        match form.target {
            FormTarget::NewRow => self.actions.row_buttons.push(def),
            FormTarget::NewStandalone => self.actions.standalone.push(def),
            FormTarget::Edit(index) => {
                let rows = self.actions.row_buttons.len();
                if index < rows {
                    self.actions.row_buttons[index] = def;
                } else if let Some(slot) = self.actions.standalone.get_mut(index - rows) {
                    *slot = def;
                }
            }
        }
    }

    /// Draws the dialog as a window; `Some` once it is saved or cancelled.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<DialogResult> {
        // `exec()`'d in the original: the window's shortcuts stop behind it.
        caspar_common::dialog::mark_exec(ctx);
        let mut result = None;
        let mut open = true;
        egui::Window::new(self.title())
            .open(&mut open)
            .default_size([620.0, 420.0])
            .collapsible(false)
            .show(ctx, |ui| {
                result = self.ui(ui);
            });
        if !open {
            result = Some(DialogResult::Cancelled);
        }
        if self.form.is_some() {
            self.form_window(ctx);
        }
        result
    }

    fn ui(&mut self, ui: &mut egui::Ui) -> Option<DialogResult> {
        let mut result = None;
        let items = self.items();
        egui::ScrollArea::vertical()
            .max_height(300.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("sheets-actions-list")
                    .striped(true)
                    .num_columns(6)
                    .show(ui, |ui| {
                        for header in ["Scope", "Label", "Template", "Ch/Layer", "Data", "Action"] {
                            ui.strong(header);
                        }
                        ui.end_row();
                        for (i, item) in items.iter().enumerate() {
                            let selected = self.selected == Some(i);
                            let scope = ui.selectable_label(selected, &item[0]);
                            if scope.clicked() {
                                self.selected = Some(i);
                            }
                            if scope.double_clicked() {
                                self.selected = Some(i);
                                self.edit_selected();
                            }
                            let mut label = RichText::new(&item[1]);
                            if let Some(color) = parse_color(&item[6]) {
                                label = label.background_color(color);
                            }
                            ui.label(label);
                            for text in &item[2..6] {
                                ui.label(text);
                            }
                            ui.end_row();
                        }
                    });
            });
        ui.horizontal(|ui| {
            if ui.button("Add Row Button").clicked() {
                self.add_row_button();
            }
            if ui.button("Add Standalone Button").clicked() {
                self.add_standalone_button();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Remove").clicked() {
                    self.remove_selected();
                }
                if ui.button("Edit").clicked() {
                    self.edit_selected();
                }
            });
        });
        ui.label(
            RichText::new(
                "Row buttons appear next to every data row; use {COLUMN} placeholders in Label and Data.\n\
Data format: key=value,key2={COLUMN} \u{2014} sent to the template as componentData.",
            )
            .size(10.0)
            .color(Color32::from_rgba_unmultiplied(170, 170, 170, 200)),
        );
        // QDialogButtonBox(Save | Cancel), in the platform's order. Save is
        // the default (first accept button); Esc cancels. Keys go to the
        // Edit Action dialog while it is open.
        use caspar_common::button_box::{ButtonBoxSpec, StandardButton};
        let spec = ButtonBoxSpec::new(&[StandardButton::Save, StandardButton::Cancel]);
        let r = caspar_common::dialog::ButtonBox::new(&spec)
            .keys(self.form.is_none())
            .show(ui);
        if r.accepted {
            result = Some(DialogResult::Saved(self.actions.clone()));
        } else if r.rejected {
            result = Some(DialogResult::Cancelled);
        }
        result
    }

    fn form_window(&mut self, ctx: &egui::Context) {
        let headers = self.headers.clone();
        let templates = self.template_names.clone();
        let mut accept = false;
        let mut cancel = false;
        let Some(form) = self.form.as_mut() else {
            return;
        };
        caspar_common::dialog::mark_exec(ctx);
        egui::Window::new("Edit Action")
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                egui::Grid::new("sheets-action-form")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label("Label:");
                        ui.add(caspar_common::text_field::TextField::singleline(
                            &mut form.label,
                        ));
                        ui.end_row();

                        ui.label("Color:");
                        ui.horizontal(|ui| {
                            let mut rgb = parse_color(&form.color)
                                .map(|c| [c.r(), c.g(), c.b()])
                                .unwrap_or([128, 128, 128]);
                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                form.color = format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
                            }
                            ui.label(if form.color.is_empty() {
                                "Default"
                            } else {
                                &form.color
                            });
                            if !form.color.is_empty() && ui.small_button("Default").clicked() {
                                form.color.clear();
                            }
                        });
                        ui.end_row();

                        ui.label("Template:");
                        ui.horizontal(|ui| {
                            ui.add(
                                caspar_common::text_field::TextField::singleline(
                                    &mut form.template_name,
                                )
                                .hint_text("e.g. SEVILLE/card"),
                            );
                            egui::ComboBox::from_id_salt("sheets-template-pick")
                                .selected_text("")
                                .width(20.0)
                                .show_ui(ui, |ui| {
                                    for name in &templates {
                                        if ui
                                            .selectable_label(form.template_name == *name, name)
                                            .clicked()
                                        {
                                            form.template_name = name.clone();
                                        }
                                    }
                                });
                        });
                        ui.end_row();

                        ui.label("Channel:");
                        let response =
                            ui.add(egui::DragValue::new(&mut form.channel).range(1..=99));
                        caspar_common::text_menu::stepped(response, &mut form.channel, 1..=99, 1.0);
                        ui.end_row();

                        ui.label("Video layer:");
                        let response =
                            ui.add(egui::DragValue::new(&mut form.videolayer).range(1..=999));
                        caspar_common::text_menu::stepped(
                            response,
                            &mut form.videolayer,
                            1..=999,
                            1.0,
                        );
                        ui.end_row();

                        ui.label("Data:");
                        ui.add(
                            caspar_common::text_field::TextField::singleline(&mut form.data)
                                .hint_text("name={NAME},number={NUMBER},card=yellow"),
                        );
                        ui.end_row();

                        // Placeholder helper: a column picked is added to the data.
                        if !headers.is_empty() {
                            ui.label("");
                            egui::ComboBox::from_id_salt("sheets-placeholder-pick")
                                .selected_text("Insert column placeholder...")
                                .show_ui(ui, |ui| {
                                    for header in &headers {
                                        if ui.selectable_label(false, header).clicked() {
                                            form.data.push_str(&format!("{{{header}}}"));
                                        }
                                    }
                                });
                            ui.end_row();
                        }

                        ui.label("Action:");
                        egui::ComboBox::from_id_salt("sheets-action-pick")
                            .selected_text(form.action.clone())
                            .show_ui(ui, |ui| {
                                for action in ["play", "stop", "update", "toggle"] {
                                    ui.selectable_value(
                                        &mut form.action,
                                        action.to_string(),
                                        action,
                                    );
                                }
                            });
                        ui.end_row();
                    });
                // QDialogButtonBox(Ok | Cancel); the label field has focus,
                // so Enter presses OK. Esc cancels.
                use caspar_common::button_box::{ButtonBoxSpec, StandardButton};
                let spec = ButtonBoxSpec::new(&[StandardButton::Ok, StandardButton::Cancel]);
                let r = caspar_common::dialog::ButtonBox::new(&spec)
                    .field_first(true)
                    .show(ui);
                accept |= r.accepted;
                cancel |= r.rejected;
            });
        if accept {
            self.accept_form();
        } else if cancel {
            self.form = None;
        }
    }
}

/// `QColor(name)` for the `#rgb`/`#rrggbb` names the editor writes.
pub fn parse_color(name: &str) -> Option<Color32> {
    let hex = name.strip_prefix('#')?;
    let value = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(Color32::from_rgb(
            (value >> 16) as u8,
            (value >> 8) as u8,
            value as u8,
        )),
        3 => {
            let expand = |v: u32| (v * 17) as u8;
            Some(Color32::from_rgb(
                expand((value >> 8) & 0xf),
                expand((value >> 4) & 0xf),
                expand(value & 0xf),
            ))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `exec()`'d in the original: the dialog and its Edit Action window
    /// tell the window that a modal dialog is up.
    #[test]
    fn the_dialog_and_its_form_count_as_modal() {
        fn run(ctx: &egui::Context, mut f: impl FnMut(&egui::Context)) {
            let mut out = ctx.run_ui(Default::default(), |ui| f(ui.ctx()));
            out.textures_delta.clear();
        }
        let mut dialog = SheetsActionsDialog::new(
            "LINEUP",
            vec!["NAME".into()],
            vec![],
            SheetsTabActions::default(),
        );
        let ctx = egui::Context::default();
        run(&ctx, |_| {});
        run(&ctx, |_| {});
        assert!(!caspar_common::dialog::exec_open(&ctx));
        run(&ctx, |ctx| {
            dialog.show(ctx);
        });
        assert!(caspar_common::dialog::exec_open(&ctx));
        dialog.add_row_button();
        let ctx = egui::Context::default();
        run(&ctx, |ctx| dialog.form_window(ctx));
        assert!(caspar_common::dialog::exec_open(&ctx));
    }

    #[test]
    fn add_edit_remove() {
        let mut dialog = SheetsActionsDialog::new(
            "LINEUP",
            vec!["NAME".into()],
            vec![],
            SheetsTabActions::default(),
        );
        dialog.add_row_button();
        dialog.form.as_mut().unwrap().label = "  ".into();
        dialog.accept_form();
        assert!(dialog.actions.row_buttons.is_empty());

        dialog.add_row_button();
        let form = dialog.form.as_mut().unwrap();
        form.label = "{NAME}".into();
        form.template_name = " SEVILLE/card ".into();
        form.data = " name={NAME} ".into();
        form.action = "toggle".into();
        dialog.accept_form();
        dialog.add_standalone_button();
        dialog.form.as_mut().unwrap().label = "Clear".into();
        dialog.accept_form();

        assert_eq!(dialog.items().len(), 2);
        let def = &dialog.actions.row_buttons[0];
        assert_eq!(
            (def.template_name.as_str(), def.data.as_str()),
            ("SEVILLE/card", "name={NAME}")
        );
        assert_eq!(dialog.actions.standalone[0].action, "play");
        assert_eq!(dialog.items()[1][3], "1/20");

        dialog.selected = Some(1);
        dialog.edit_selected();
        dialog.form.as_mut().unwrap().channel = 3;
        dialog.accept_form();
        assert_eq!(dialog.actions.standalone[0].channel, 3);

        dialog.selected = Some(0);
        dialog.remove_selected();
        assert!(dialog.actions.row_buttons.is_empty());
        assert_eq!(dialog.title(), "Sheet Actions \u{2014} LINEUP");
    }
}
