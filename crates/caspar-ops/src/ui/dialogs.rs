//! Find and Replace, Check Before Going Live, and Rundown Versions, as egui
//! windows over [`FindReplace`], [`Readiness`] and [`RundownVersions`].

use chrono::NaiveDateTime;
use egui::{Color32, Context, RichText, Ui};

use crate::find_replace::{FindReplace, KIND_BOXES};
use crate::host::{ConfigStore, Devices, ItemId, MissingMedia, OpsEvent, Rundown, Sheets};
use crate::readiness::Readiness;
use crate::rundown_versions::RundownVersions;

/// How a list column is sized, as the dialogs set up their `QHeaderView`.
#[derive(Clone, Copy)]
enum Col {
    /// `setColumnWidth(n, px)`.
    Fixed(f32),
    /// `QHeaderView::ResizeToContents`.
    Contents,
    /// A stretched (last, or `QHeaderView::Stretch`) section.
    Stretch,
}

/// A column of [`list_view`]: header, sizing, right-aligned cells.
struct Column<'a>(&'a str, Col, bool);

/// What a click on a [`list_view`] row did.
struct Clicked {
    row: usize,
    double: bool,
}

/// Cell padding inside a `QTreeWidget` row and header section.
const CELL_PAD: f32 = 4.0;
/// A `QTreeWidget` row at the client's 12 px font.
const ROW_HEIGHT: f32 = 17.0;
/// A `QHeaderView` section.
const HEADER_HEIGHT: f32 = 22.0;

fn galley(ui: &Ui, text: &str, width: f32, color: Color32) -> std::sync::Arc<egui::Galley> {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping {
        max_width: width.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('\u{2026}'),
    };
    ui.fonts_mut(|f| f.layout_job(job))
}

fn text_width(ui: &Ui, text: &str) -> f32 {
    galley(ui, text, f32::INFINITY, Color32::WHITE).size().x
}

/// A `QTreeWidget` with no root decoration, as the three dialogs use it: a
/// header, cells left-aligned (or right-aligned where asked) and elided at
/// the column's edge, the whole list framed and filling `height`. Each row's
/// tooltip is `tips[row]` when given.
fn list_view(
    ui: &mut Ui,
    salt: &str,
    columns: &[Column<'_>],
    rows: &[Vec<&str>],
    tips: &[&str],
    selected: Option<usize>,
    height: f32,
) -> Option<Clicked> {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let visuals = ui.visuals().clone();
    let border = visuals.widgets.noninteractive.bg_stroke;
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, visuals.extreme_bg_color);

    // Section widths: fixed and to-contents first, the stretched one takes
    // what is left.
    let inner = rect.width() - 2.0;
    let mut widths: Vec<f32> = columns
        .iter()
        .enumerate()
        .map(|(i, c)| match c.1 {
            Col::Fixed(w) => w,
            Col::Contents => {
                rows.iter()
                    .map(|r| text_width(ui, r.get(i).copied().unwrap_or("")))
                    .fold(text_width(ui, c.0), f32::max)
                    + 2.0 * CELL_PAD
                    + 4.0
            }
            Col::Stretch => 0.0,
        })
        .collect();
    // Stretched sections share what is left equally.
    let used: f32 = widths.iter().sum();
    let stretched = columns
        .iter()
        .filter(|c| matches!(c.1, Col::Stretch))
        .count();
    for (i, c) in columns.iter().enumerate() {
        if matches!(c.1, Col::Stretch) {
            widths[i] = ((inner - used) / stretched as f32).max(40.0);
        }
    }

    let text = visuals.text_color();
    let header = egui::Rect::from_min_size(
        rect.min + egui::vec2(1.0, 1.0),
        egui::vec2(inner, HEADER_HEIGHT),
    );
    let mut x = header.left();
    for (c, w) in columns.iter().zip(&widths) {
        let g = galley(ui, c.0, w - 2.0 * CELL_PAD, text);
        painter.galley(
            egui::pos2(x + CELL_PAD, header.center().y - g.size().y / 2.0),
            g,
            text,
        );
        x += w;
        painter.vline(x - 0.5, header.y_range(), border);
    }
    painter.hline(header.x_range(), header.bottom() - 0.5, border);

    let body = egui::Rect::from_min_max(
        egui::pos2(header.left(), header.bottom()),
        rect.max - egui::vec2(1.0, 1.0),
    );
    let mut clicked = None;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body).id_salt(salt));
    // Rows touch, as a QTreeWidget's do; set before the scroll area, which
    // counts the spacing into each row's height.
    child.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .max_height(body.height())
        // Only the rows in view are laid out: Find All over a big show lists
        // a thousand rows and more, which cost every frame 20 ms while the
        // window was open (item 289).
        .show_rows(&mut child, ROW_HEIGHT, rows.len(), |ui, in_view| {
            for (r, cells) in rows
                .iter()
                .enumerate()
                .skip(in_view.start)
                .take(in_view.len())
            {
                let (row_rect, response) = ui.allocate_exact_size(
                    egui::vec2(body.width(), ROW_HEIGHT),
                    egui::Sense::click(),
                );
                let response = match tips.get(r) {
                    Some(tip) if !tip.is_empty() => response.on_hover_text(*tip),
                    _ => response,
                };
                if selected == Some(r) {
                    ui.painter()
                        .rect_filled(row_rect, 0.0, visuals.selection.bg_fill);
                }
                let colour = if selected == Some(r) {
                    visuals.selection.stroke.color
                } else {
                    text
                };
                let mut x = row_rect.left();
                for (i, w) in widths.iter().enumerate() {
                    let g = galley(
                        ui,
                        cells.get(i).copied().unwrap_or(""),
                        w - 2.0 * CELL_PAD,
                        colour,
                    );
                    let left = if columns[i].2 {
                        x + w - CELL_PAD - g.size().x
                    } else {
                        x + CELL_PAD
                    };
                    ui.painter().galley(
                        egui::pos2(left, row_rect.center().y - g.size().y / 2.0),
                        g,
                        colour,
                    );
                    x += w;
                }
                if response.clicked() || response.double_clicked() {
                    clicked = Some(Clicked {
                        row: r,
                        double: response.double_clicked(),
                    });
                }
            }
        });
    painter.rect_stroke(rect, 0.0, border, egui::StrokeKind::Inside);
    clicked
}

/// A dialog's bottom row of buttons, below the rest of the window (the
/// `QDialogButtonBox` or button row every dialog ends with).
fn button_row<R>(ui: &mut Ui, salt: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Panel::bottom(salt)
        .frame(egui::Frame::new().inner_margin(egui::Margin {
            top: 6,
            ..Default::default()
        }))
        .show_separator_line(false)
        .resizable(false)
        .show(ui, |ui| ui.horizontal(add).inner)
        .inner
}

/// The height left for a dialog's list, above whatever is still to come.
fn list_height(ui: &Ui, below: f32) -> f32 {
    (ui.available_height() - below).max(4.0 * ROW_HEIGHT + HEADER_HEIGHT)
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

/// What a frame of [`FindReplaceWindow::ui`] asks the host to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FindReplaceClick {
    /// Nothing.
    #[default]
    None,
    /// Find All was pressed: call [`FindReplace::find_all`] with the
    /// rundowns the options name.
    FindAll,
    /// Replace All was pressed: call [`FindReplace::replace_all`].
    ReplaceAll,
    /// Show (or a double click) on a row: bring this rundown and row
    /// forward.
    Show(ShowTarget),
}

impl FindReplaceWindow {
    /// Draws the window; returns the row Show asks for. The rundowns are
    /// only read when Find All or Replace All is pressed: a host that would
    /// have to build them for every frame should use
    /// [`FindReplaceWindow::ui`] and build them on the click.
    pub fn show(
        &mut self,
        ctx: &Context,
        rundowns: &mut [&mut dyn Rundown],
        on_screen: Option<usize>,
        events: &mut Vec<OpsEvent>,
    ) -> Option<ShowTarget> {
        match self.ui(ctx) {
            FindReplaceClick::None => None,
            FindReplaceClick::FindAll => {
                self.model.find_all(rundowns, on_screen);
                None
            }
            FindReplaceClick::ReplaceAll => {
                self.model.replace_all(rundowns, on_screen, events);
                None
            }
            FindReplaceClick::Show(target) => Some(target),
        }
    }

    /// Draws the window; says which button was pressed. The host runs Find
    /// All and Replace All itself, after this returns, over the rundowns it
    /// builds then.
    pub fn ui(&mut self, ctx: &Context) -> FindReplaceClick {
        let mut open = self.open;
        let mut show = None;
        let mut click = FindReplaceClick::None;
        let mut close = false;
        egui::Window::new("Find and Replace")
            .open(&mut open)
            .default_size([780.0, 520.0])
            .show(ctx, |ui| {
                let m = &mut self.model;
                let mut changed = false;
                // QDialogButtonBox: Show, Find All, Replace All, then Close.
                button_row(ui, "fr-buttons", |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            close = true;
                        }
                        if ui
                            .add_enabled(m.can_replace, egui::Button::new("Replace All"))
                            .clicked()
                        {
                            click = FindReplaceClick::ReplaceAll;
                            self.selected = None;
                        }
                        if ui.button("Find All").clicked() {
                            click = FindReplaceClick::FindAll;
                            self.selected = None;
                        }
                        if ui
                            .add_enabled(self.selected.is_some(), egui::Button::new("Show"))
                            .clicked()
                        {
                            show = self.selected.and_then(|i| m.target_of_row(i));
                        }
                    });
                });
                // QFormLayout: the fields take the width beside their labels.
                egui::Grid::new("fr-form").num_columns(2).show(ui, |ui| {
                    ui.label("Find");
                    let width = ui.available_width();
                    changed |=
                        caspar_common::line_edit::line_edit_with_clear(ui, &mut m.find, |e| {
                            e.desired_width(width)
                        })
                        .changed();
                    ui.end_row();
                    ui.label("Replace with");
                    caspar_common::line_edit::line_edit_with_clear(ui, &mut m.replace, |e| {
                        e.desired_width(width)
                            .hint_text("Leave empty to remove what is found")
                    });
                    ui.end_row();
                });
                // Match case and Whole words, a stretch, then the scope.
                ui.horizontal(|ui| {
                    changed |= ui.checkbox(&mut m.match_case, "Match case").changed();
                    changed |= ui.checkbox(&mut m.whole_words, "Whole words").changed();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        changed |= ui
                            .radio_value(&mut m.all_rundowns, true, "All open rundowns")
                            .changed();
                        changed |= ui
                            .radio_value(&mut m.all_rundowns, false, "This rundown")
                            .changed();
                    });
                });
                // The Look in group box, its 3 x 2 grid in equal columns.
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label("Look in");
                    let column = ui.available_width() / 3.0;
                    egui::Grid::new("fr-kinds")
                        .num_columns(3)
                        .min_col_width(column - ui.spacing().item_spacing.x)
                        .show(ui, |ui| {
                            for (i, (kind, _, text)) in KIND_BOXES.iter().enumerate() {
                                let bit = *kind as i32 as u32;
                                let mut on = m.kinds & bit != 0;
                                if ui.checkbox(&mut on, *text).changed() {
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
                // The list takes what the summary leaves.
                let summary_height = if m.summary.is_empty() { 0.0 } else { 22.0 };
                let height = list_height(ui, summary_height);
                let rows: Vec<Vec<&str>> = m
                    .rows
                    .iter()
                    .map(|r| vec![r.rundown.as_str(), &r.item, &r.location, &r.text])
                    .collect();
                let tips: Vec<&str> = m.rows.iter().map(|r| r.text.as_str()).collect();
                let columns = [
                    Column("Rundown", Col::Fixed(140.0), false),
                    Column("Item", Col::Fixed(180.0), false),
                    Column("Where", Col::Fixed(140.0), false),
                    Column("Text", Col::Stretch, false),
                ];
                if let Some(c) =
                    list_view(ui, "fr-list", &columns, &rows, &tips, self.selected, height)
                {
                    self.selected = Some(c.row);
                    if c.double {
                        show = m.target_of_row(c.row);
                    }
                }
                if !m.summary.is_empty() {
                    ui.add(egui::Label::new(&m.summary).wrap());
                }
            });
        if close {
            open = false;
        }
        self.open = open;
        match show {
            Some(target) => FindReplaceClick::Show(target),
            None => click,
        }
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
        let mut close = false;
        egui::Window::new("Check Before Going Live")
            .open(&mut open)
            .default_size([760.0, 420.0])
            .show(ctx, |ui| {
                let rows = self.model.rows();
                // Show and Check Again on the left, Close on the right.
                button_row(ui, "ready-buttons", |ui| {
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
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            close = true;
                        }
                    });
                });
                let colour = if self.model.summary_is_ready() {
                    Color32::from_rgb(110, 200, 120)
                } else {
                    Color32::from_rgb(235, 170, 80)
                };
                ui.add(
                    egui::Label::new(RichText::new(self.model.summary()).strong().color(colour))
                        .wrap(),
                );
                let height = list_height(ui, 0.0);
                let cells: Vec<Vec<&str>> = rows
                    .iter()
                    .map(|r| vec![r.what, r.item.as_str(), r.why.as_str()])
                    .collect();
                let tips: Vec<&str> = rows.iter().map(|r| r.why.as_str()).collect();
                let columns = [
                    Column("What", Col::Contents, false),
                    Column("Item", Col::Contents, false),
                    Column("Why", Col::Stretch, false),
                ];
                if let Some(c) = list_view(
                    ui,
                    "ready-list",
                    &columns,
                    &cells,
                    &tips,
                    self.selected,
                    height,
                ) {
                    self.selected = Some(c.row);
                    if c.double {
                        show = rundown.and_then(|rd| self.model.item_to_show(rows[c.row].id, rd));
                    }
                }
            });
        if close {
            open = false;
        }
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
        let mut close = false;
        egui::Window::new(self.model.title.clone())
            .open(&mut open)
            .default_size([560.0, 380.0])
            .show(ctx, |ui| {
                // Open in a New Tab, Put Back..., a stretch, Open Folder, Close.
                button_row(ui, "versions-buttons", |ui| {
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
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            close = true;
                        }
                        if ui.button("Open Folder").clicked() {
                            folder = Some(self.model.folder_to_open());
                        }
                    });
                });
                ui.add(egui::Label::new(&self.model.info).wrap());
                let height = list_height(ui, 0.0);
                let rows: Vec<Vec<&str>> = self
                    .model
                    .versions
                    .iter()
                    .map(|v| vec![v.saved.as_str(), v.size.as_str()])
                    .collect();
                // Saved is set to stretch and Size, the last section,
                // stretches too (QTreeWidget's stretchLastSection), so Qt
                // splits the width between them. Sizes are right-aligned.
                let columns = [
                    Column("Saved", Col::Stretch, false),
                    Column("Size", Col::Stretch, true),
                ];
                if let Some(c) = list_view(ui, "versions-list", &columns, &rows, &[], self.model.chosen, height) {
                    self.model.chosen = Some(c.row);
                }
            });
        if close {
            open = false;
        }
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
