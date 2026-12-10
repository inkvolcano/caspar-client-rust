//! Find and Replace, Check Before Going Live, and Rundown Versions, as egui
//! windows over [`FindReplace`], [`Readiness`] and [`RundownVersions`].

use chrono::NaiveDateTime;
use egui::{Color32, Context, RichText, Ui};

use super::rgba;
use crate::find_replace::{FindReplace, KIND_BOXES};
use crate::host::{ConfigStore, Devices, ItemId, MissingMedia, OpsEvent, Rundown, Sheets};
use crate::readiness::Readiness;
use crate::rundown_versions::RundownVersions;

fn table_row(ui: &mut Ui, cells: &[&str], selected: bool) -> egui::Response {
    let response = ui
        .horizontal(|ui| {
            for (i, text) in cells.iter().enumerate() {
                if i + 1 < cells.len() {
                    ui.add_sized([140.0, 18.0], egui::Label::new(*text).truncate());
                } else {
                    ui.label(*text);
                }
            }
        })
        .response;
    let response = ui.interact(response.rect, response.id.with("row"), egui::Sense::click());
    if selected {
        ui.painter()
            .rect_filled(response.rect, 0.0, rgba(80, 120, 180, 60));
    }
    response
}

/// Edit > Find and Replace.
pub struct FindReplaceWindow {
    /// Whether the window is open.
    pub open: bool,
    /// The window's state.
    pub model: FindReplace,
    selected: Option<usize>,
}

/// What Show asks the shell to do: bring a rundown forward and select a row.
pub type ShowTarget = (usize, ItemId);

impl Default for FindReplaceWindow {
    fn default() -> Self {
        Self {
            open: true,
            model: FindReplace::new(),
            selected: None,
        }
    }
}

impl FindReplaceWindow {
    /// Draws the window; returns the row Show asks for.
    pub fn show(
        &mut self,
        ctx: &Context,
        rundowns: &mut [&mut dyn Rundown],
        on_screen: Option<usize>,
        events: &mut Vec<OpsEvent>,
    ) -> Option<ShowTarget> {
        let mut open = self.open;
        let mut show = None;
        egui::Window::new("Find and Replace")
            .open(&mut open)
            .default_size([780.0, 520.0])
            .show(ctx, |ui| {
                let m = &mut self.model;
                let mut changed = false;
                egui::Grid::new("fr-form").num_columns(2).show(ui, |ui| {
                    ui.label("Find");
                    changed |= ui.text_edit_singleline(&mut m.find).changed();
                    ui.end_row();
                    ui.label("Replace with");
                    ui.add(
                        egui::TextEdit::singleline(&mut m.replace)
                            .hint_text("Leave empty to remove what is found"),
                    );
                    ui.end_row();
                });
                ui.horizontal(|ui| {
                    changed |=
                        caspar_widgets::checkbox(ui, &mut m.match_case, "Match case").changed();
                    changed |=
                        caspar_widgets::checkbox(ui, &mut m.whole_words, "Whole words").changed();
                    ui.separator();
                    changed |= ui
                        .radio_value(&mut m.all_rundowns, false, "This rundown")
                        .changed();
                    changed |= ui
                        .radio_value(&mut m.all_rundowns, true, "All open rundowns")
                        .changed();
                });
                ui.group(|ui| {
                    ui.label("Look in");
                    egui::Grid::new("fr-kinds").num_columns(3).show(ui, |ui| {
                        for (i, (kind, _, text)) in KIND_BOXES.iter().enumerate() {
                            let bit = *kind as i32 as u32;
                            let mut on = m.kinds & bit != 0;
                            if caspar_widgets::checkbox(ui, &mut on, *text).changed() {
                                m.kinds = if on { m.kinds | bit } else { m.kinds & !bit };
                                changed = true;
                            }
                            if i % 3 == 2 {
                                ui.end_row();
                            }
                        }
                    });
                });
                if changed {
                    m.settings_changed();
                    self.selected = None;
                }
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        table_row(ui, &["Rundown", "Item", "Where", "Text"], false);
                        for (i, row) in m.rows.iter().enumerate() {
                            let r = table_row(
                                ui,
                                &[&row.rundown, &row.item, &row.location, &row.text],
                                self.selected == Some(i),
                            )
                            .on_hover_text(row.text.clone());
                            if r.clicked() {
                                self.selected = Some(i);
                            }
                            if r.double_clicked() {
                                show = m.target_of_row(i);
                            }
                        }
                    });
                ui.label(&m.summary);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(self.selected.is_some(), egui::Button::new("Show"))
                        .clicked()
                    {
                        show = self.selected.and_then(|i| m.target_of_row(i));
                    }
                    if ui.button("Find All").clicked() {
                        m.find_all(rundowns, on_screen);
                        self.selected = None;
                    }
                    if ui
                        .add_enabled(m.can_replace, egui::Button::new("Replace All"))
                        .clicked()
                    {
                        m.replace_all(rundowns, on_screen, events);
                        self.selected = None;
                    }
                });
            });
        self.open = open;
        show
    }
}

/// Rundown > Check Before Going Live.
pub struct ReadinessWindow {
    /// Whether the window is open.
    pub open: bool,
    /// The window's state.
    pub model: Readiness,
    selected: Option<usize>,
}

impl Default for ReadinessWindow {
    fn default() -> Self {
        Self {
            open: true,
            model: Readiness::new(),
            selected: None,
        }
    }
}

impl ReadinessWindow {
    /// Draws the window; `check_again` is true when the operator pressed
    /// Check Again (the shell then calls `model.run_checks`). Returns the row
    /// Show asks for.
    pub fn show(
        &mut self,
        ctx: &Context,
        rundown: Option<&dyn Rundown>,
        check_again: &mut bool,
    ) -> Option<ItemId> {
        let mut open = self.open;
        let mut show = None;
        egui::Window::new("Check Before Going Live")
            .open(&mut open)
            .default_size([760.0, 420.0])
            .show(ctx, |ui| {
                let colour = if self.model.summary_is_ready() {
                    Color32::from_rgb(110, 200, 120)
                } else {
                    Color32::from_rgb(235, 170, 80)
                };
                ui.label(RichText::new(self.model.summary()).strong().color(colour));
                let rows = self.model.rows();
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        table_row(ui, &["What", "Item", "Why"], false);
                        for (i, row) in rows.iter().enumerate() {
                            let r = table_row(
                                ui,
                                &[row.what, &row.item, &row.why],
                                self.selected == Some(i),
                            )
                            .on_hover_text(row.why.clone());
                            if r.clicked() {
                                self.selected = Some(i);
                            }
                            if r.double_clicked() {
                                show = rundown.and_then(|rd| self.model.item_to_show(row.id, rd));
                            }
                        }
                    });
                ui.horizontal(|ui| {
                    let can_show = self
                        .selected
                        .and_then(|i| rows.get(i))
                        .is_some_and(|r| r.id >= 0);
                    if ui
                        .add_enabled(can_show, egui::Button::new("Show"))
                        .on_hover_text("Select the item in the rundown")
                        .clicked()
                    {
                        let id = rows[self.selected.unwrap()].id;
                        show = rundown.and_then(|rd| self.model.item_to_show(id, rd));
                    }
                    if ui.button("Check Again").clicked() {
                        *check_again = true;
                        self.selected = None;
                    }
                });
            });
        self.open = open;
        show
    }

    /// Check (and Check Again), for the shell to call with what it has.
    pub fn run(
        &mut self,
        rundown: Option<&dyn Rundown>,
        devices: &dyn Devices,
        missing: &dyn MissingMedia,
        sheets: &mut dyn Sheets,
        stamp_ms: i64,
    ) {
        self.model
            .run_checks(rundown, devices, missing, sheets, stamp_ms);
        self.selected = None;
    }
}

/// File > Rundown Versions...
pub struct RundownVersionsWindow {
    /// Whether the window is open.
    pub open: bool,
    /// The window's state.
    pub model: RundownVersions,
    confirm: Option<String>,
    warning: Option<String>,
}

impl RundownVersionsWindow {
    /// A window over `model`.
    pub fn new(model: RundownVersions) -> Self {
        Self {
            open: true,
            model,
            confirm: None,
            warning: None,
        }
    }

    /// Returns the folder Open Folder asks the shell to show, if pressed.
    pub fn show(
        &mut self,
        ctx: &Context,
        rundown: &mut dyn Rundown,
        config: &dyn ConfigStore,
        now: NaiveDateTime,
        events: &mut Vec<OpsEvent>,
    ) -> Option<std::path::PathBuf> {
        let mut open = self.open;
        let mut folder = None;
        egui::Window::new(self.model.title.clone()).open(&mut open).default_size([560.0, 380.0]).show(ctx, |ui| {
            ui.label(&self.model.info);
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                table_row(ui, &["Saved", "Size"], false);
                for (i, v) in self.model.versions.iter().enumerate() {
                    if table_row(ui, &[&v.saved, &v.size], self.model.chosen == Some(i)).clicked() {
                        self.model.chosen = Some(i);
                    }
                }
            });
            ui.horizontal(|ui| {
                let chosen = self.model.chosen.is_some();
                if ui
                    .add_enabled(chosen, egui::Button::new("Open in a New Tab"))
                    .on_hover_text("Open this version on its own, to look at it or copy items from it. The rundown is not changed.")
                    .clicked()
                {
                    self.model.open_chosen(events);
                }
                if ui
                    .add_enabled(chosen, egui::Button::new("Put Back..."))
                    .on_hover_text("Make this version the rundown again. The rundown as it is now is kept as a version first.")
                    .clicked()
                {
                    self.confirm = self.model.put_back_question();
                }
                if ui.button("Open Folder").clicked() {
                    folder = Some(self.model.folder_to_open());
                }
            });
        });
        if let Some(question) = self.confirm.clone() {
            let mut answer = None;
            egui::Modal::new(egui::Id::unique("versions-put-back")).show(ctx, |ui| {
                ui.heading("Put Back");
                ui.label(&question);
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
                self.confirm = None;
                if yes {
                    if let Err(w) = self.model.put_back(rundown, config, now, events) {
                        self.warning = Some(w);
                    }
                }
            }
        }
        if let Some(w) = self.warning.clone() {
            egui::Modal::new(egui::Id::unique("versions-warning")).show(ctx, |ui| {
                ui.heading("Put Back");
                ui.label(&w);
                if ui.button("OK").clicked() {
                    self.warning = None;
                }
            });
        }
        self.open = open;
        folder
    }
}
