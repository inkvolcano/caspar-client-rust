//! Find and Replace, Check Before Going Live, and Rundown Versions, as egui
//! windows over [`FindReplace`], [`Readiness`] and [`RundownVersions`].

use caspar_common::button_box::{ButtonBoxSpec, ButtonRole, FixedRow, MessageSpec, StandardButton};
use caspar_common::dialog::{ButtonBox, MessageBox};
use caspar_common::item_view;
use caspar_common::os_window::OsWindow;
use caspar_common::qt_chrome::QtScrollArea as _;
use caspar_common::tool_tip::QtToolTip;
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
/// the column's edge, the whole list framed and filling `height`. The cell
/// in column `tips.0` of each row has the tooltip `tips.1[row]` when given
/// (`QTreeWidgetItem::setToolTip(column, ...)`: only that cell shows it).
/// A cell's tooltip.
enum Tip<'a> {
    /// Plain text.
    Plain(&'a str),
    /// Rich text: the text it shows, and the HTML the C++ sets (whose
    /// length sets how long the tip stays up).
    Rich(String, &'a str),
}

fn list_view(
    ui: &mut Ui,
    salt: &str,
    columns: &[Column<'_>],
    rows: &[Vec<&str>],
    tips: (usize, &[Tip]),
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
    // The tree's one keyboard stop (a QTreeWidget is one widget), single
    // selection: every key `QTreeView::keyPressEvent` takes, type-ahead on
    // the first column included (caspar_common::item_view, work item 395).
    let stop_id = egui::Id::unique(("list-view-keys", salt));
    let stop = ui.interact(body, stop_id, egui::Sense::FOCUSABLE);
    stop.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Tree, true, salt));
    let cfg = item_view::Config::tree(item_view::Mode::Single);
    // Type-ahead searches the current index's column: the one last clicked
    // (keyboard moves keep it), the first before any click.
    let column_id = stop_id.with("column");
    let search_column: usize = ui.data(|d| d.get_temp(column_id).unwrap_or(0));
    let mut model = item_view::Rows::list(rows.iter().enumerate().map(|(i, cells)| {
        (
            i,
            cells.get(search_column).copied().unwrap_or("").to_string(),
        )
    }));
    let mut view: item_view::ItemView<usize> = ui.data(|d| d.get_temp(stop_id)).unwrap_or_default();
    // The dialog owns the current row (`currentItem()`): follow it.
    if view.current().copied() != selected {
        match selected {
            Some(r) if r < rows.len() => {
                view.set_current(&model, &cfg, &r);
            }
            _ => view.clear(),
        }
    }
    let mut moved_to = None;
    if stop.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                stop_id,
                egui::EventFilter {
                    vertical_arrows: true,
                    horizontal_arrows: true,
                    ..Default::default()
                },
            )
        });
        // Focus that came by Tab (not a click) makes the first row current.
        let had_focus: bool = ui.data(|d| d.get_temp(stop_id.with("had-focus")).unwrap_or(false));
        let by_mouse = ui.input(|i| i.pointer.any_pressed() || i.pointer.any_released());
        let heights = vec![ROW_HEIGHT; rows.len()];
        let (out, shown) = item_view::drive(
            ui,
            &mut view,
            &mut model,
            &cfg,
            !had_focus && !by_mouse,
            &heights,
            body.height(),
        );
        if out.current_changed {
            moved_to = shown;
            clicked = view.current().map(|&row| Clicked { row, double: false });
        }
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body).id_salt(salt));
    // Rows touch, as a QTreeWidget's do; set before the scroll area, which
    // counts the spacing into each row's height.
    child.spacing_mut().item_spacing.y = 0.0;
    let rows_salt = egui::IdSalt::new("list-view-rows");
    let mut area = egui::ScrollArea::vertical()
        .id_salt(rows_salt)
        .auto_shrink([false, false])
        .max_height(body.height());
    // `scrollTo(current, EnsureVisible)` as QTreeView works it out
    // (`caspar_common::scroll_to`, item 424), in the same paint as the move
    // and also to a row outside the laid-out ones.
    if let Some(row) = moved_to {
        let offset = caspar_common::scroll_to::area_offset(&child, rows_salt);
        if let Some(y) = caspar_common::scroll_to::tree_offset(
            row as f32 * ROW_HEIGHT,
            ROW_HEIGHT,
            offset,
            body.height(),
            rows.len() as f32 * ROW_HEIGHT,
            caspar_common::scroll_to::ScrollHint::EnsureVisible,
        ) {
            area = area.vertical_scroll_offset(y);
        }
    }
    area
        // Only the rows in view are laid out: Find All over a big show lists
        // a thousand rows and more, which cost every frame 20 ms while the
        // window was open (item 289).
        .show_rows_qt(&mut child, ROW_HEIGHT, rows.len(), |ui, in_view| {
            // The top of the first row laid out: rows are ROW_HEIGHT apart.
            let first_top = ui.cursor().top();
            // A key that moved to a row not laid out this frame (End, Page
            // Down past the drawn rows) scrolls to where it is, as
            // `QAbstractItemView::scrollTo` does on every current change.
            if let Some(r) = moved_to.filter(|r| !in_view.contains(r)) {
                let top = first_top + (r as f32 - in_view.start as f32) * ROW_HEIGHT;
                let target = egui::Rect::from_min_size(
                    egui::pos2(body.left(), top),
                    egui::vec2(body.width(), ROW_HEIGHT),
                );
                ui.scroll_to_rect(target, None);
            }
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
                if view.is_selected(&r) {
                    ui.painter()
                        .rect_filled(row_rect, 0.0, visuals.selection.bg_fill);
                }
                let colour = if view.is_selected(&r) {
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
                    if i == tips.0 {
                        if let Some(tip) = tips.1.get(r) {
                            let cell = egui::Rect::from_x_y_ranges(x..=x + w, row_rect.y_range());
                            let id = ui.scope_id().with(("cell-tip", r));
                            let hover = ui.interact(cell, id, egui::Sense::hover());
                            match tip {
                                Tip::Plain(text) => hover.qt_tooltip(*text),
                                Tip::Rich(text, html) => hover.qt_tooltip_rich(text, html),
                            };
                        }
                    }
                    x += w;
                }
                if response.clicked() || response.double_clicked() {
                    stop.request_focus();
                    let mods = item_view::mods(ui.input(|i| i.modifiers));
                    if response.clicked() {
                        view.click(&model, &cfg, Some(&r), mods);
                        if let Some(p) = response.interact_pointer_pos() {
                            let mut right = row_rect.left();
                            let column = widths
                                .iter()
                                .position(|w| {
                                    right += w;
                                    p.x < right
                                })
                                .unwrap_or(widths.len().saturating_sub(1));
                            ui.data_mut(|d| d.insert_temp(column_id, column));
                        }
                    }
                    clicked = Some(Clicked {
                        row: r,
                        double: response.double_clicked(),
                    });
                }
            }
        });
    let focused = stop.has_focus();
    ui.data_mut(|d| {
        d.insert_temp(stop_id, view);
        d.insert_temp(stop_id.with("had-focus"), focused);
    });
    painter.rect_stroke(rect, 0.0, border, egui::StrokeKind::Inside);
    clicked
}

/// The tooltip Qt shows for `text`: `QTipLabel` reads it as rich text only
/// when `Qt::mightBeRichText` says so, else it shows the string as it is,
/// entities and all.
fn qt_tip(text: &str) -> Tip<'_> {
    if caspar_common::tool_tip::might_be_rich_text(text) {
        Tip::Rich(rich_shown(text), text)
    } else {
        Tip::Plain(text)
    }
}

/// What Qt shows for an escaped rich-text string: `<br/>` breaks the line,
/// the four entities `toHtmlEscaped` writes are characters again.
fn rich_shown(html: &str) -> String {
    html.replace("<br/>", "\n")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}

/// Reserves a dialog's bottom row of buttons (the `QDialogButtonBox` or
/// button row every dialog ends with) below the rest of the window, to be
/// drawn with [`button_row_at`] after the rest: its buttons then come last
/// when Tab moves the focus, as they do in the Qt dialog's focus chain.
fn reserve_button_row(ui: &mut Ui) -> egui::Rect {
    let height = ui.spacing().interact_size.y + 6.0;
    let room = ui.available_rect_before_wrap();
    let bottom = egui::Rect::from_min_max(egui::pos2(room.min.x, room.max.y - height), room.max);
    ui.set_max_height((room.height() - height).max(0.0));
    bottom
}

/// Draws a dialog's bottom row into the room [`reserve_button_row`] kept.
fn button_row_at<R>(ui: &mut Ui, bottom: egui::Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(bottom.with_min_y(bottom.min.y + 6.0))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    add(&mut row)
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
        let window = OsWindow::new("Find and Replace")
            .behaviour(&caspar_common::dialog_behaviour::FIND_REPLACE)
            .show(ctx, |ui| {
                let m = &mut self.model;
                let mut changed = false;
                // QDialogButtonBox: Show, Find All, Replace All (action role)
                // and Close, in the platform's order; Find All is the default
                // (setDefault), so Enter in a field finds. Esc closes.
                let mut spec = ButtonBoxSpec::new(&[StandardButton::Close]);
                let b_show = spec.add_button("Show", ButtonRole::Action);
                let b_find = spec.add_button("Find All", ButtonRole::Action);
                let b_replace = spec.add_button("Replace All", ButtonRole::Action);
                let spec = spec.with_default(b_find);
                let keys =
                    caspar_common::dialog::window_is_active(ui, egui::Id::unique("find-replace"));
                let bottom = reserve_button_row(ui);
                // QFormLayout: the fields take the width beside their labels.
                egui::Grid::new("fr-form").num_columns(2).show(ui, |ui| {
                    ui.label("Find");
                    let width = ui.available_width();
                    let find =
                        caspar_common::line_edit::line_edit_with_clear(ui, &mut m.find, |e| {
                            e.desired_width(width)
                        });
                    // editFind->setFocus(): the Find field has the focus.
                    if caspar_common::os_window::opening(ui.ctx()) {
                        find.response.request_focus();
                    }
                    changed |= find.changed();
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
                    changed |=
                        caspar_widgets::checkbox(ui, &mut m.match_case, "Match case").changed();
                    changed |=
                        caspar_widgets::checkbox(ui, &mut m.whole_words, "Whole words").changed();
                    // Laid out left to right, so Tab meets This rundown
                    // before All open rundowns, as in Qt.
                    caspar_common::dialog::trailing(ui, |ui| {
                        changed |= ui
                            .radio_value(&mut m.all_rundowns, false, "This rundown")
                            .changed();
                        changed |= ui
                            .radio_value(&mut m.all_rundowns, true, "All open rundowns")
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
                // The list takes what the summary leaves.
                let summary_height = if m.summary.is_empty() { 0.0 } else { 22.0 };
                let height = list_height(ui, summary_height);
                let rows: Vec<Vec<&str>> = m
                    .rows
                    .iter()
                    .map(|r| vec![r.rundown.as_str(), &r.item, &r.location, &r.text])
                    .collect();
                // The full text (`hit.text.toHtmlEscaped().replace("\n", "<br/>")`),
                // on the Text cell only.
                let tips: Vec<Tip> = m.rows.iter().map(|r| qt_tip(&r.tooltip)).collect();
                let columns = [
                    Column("Rundown", Col::Fixed(140.0), false),
                    Column("Item", Col::Fixed(180.0), false),
                    Column("Where", Col::Fixed(140.0), false),
                    Column("Text", Col::Stretch, false),
                ];
                if let Some(c) = list_view(
                    ui,
                    "fr-list",
                    &columns,
                    &rows,
                    (3, &tips),
                    self.selected,
                    height,
                ) {
                    self.selected = Some(c.row);
                    if c.double {
                        show = m.target_of_row(c.row);
                    }
                }
                if !m.summary.is_empty() {
                    ui.add(egui::Label::new(&m.summary).wrap());
                }
                // Drawn last, so its buttons end the Tab order as in Qt.
                let r = button_row_at(ui, bottom, |ui| {
                    ButtonBox::new(&spec)
                        .enabled(b_replace, m.can_replace)
                        .enabled(b_show, self.selected.is_some())
                        .field_first(true)
                        .keys(keys)
                        .show(ui)
                });
                if r.rejected {
                    close = true;
                } else if r.clicked == Some(b_replace) {
                    click = FindReplaceClick::ReplaceAll;
                    self.selected = None;
                } else if r.clicked == Some(b_find) {
                    click = FindReplaceClick::FindAll;
                    self.selected = None;
                } else if r.clicked == Some(b_show) {
                    show = self.selected.and_then(|i| m.target_of_row(i));
                }
            });
        open &= !window.close_requested;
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
    /// The id the window's keyboard state is kept under
    /// (`caspar_common::dialog::window_is_active`).
    pub fn window_id() -> egui::Id {
        egui::Id::unique("readiness")
    }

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
        let window = OsWindow::new("Check Before Going Live")
            .behaviour(&caspar_common::dialog_behaviour::READINESS)
            .show(ctx, |ui| {
                let rows = self.model.rows();
                // Plain QPushButtons: Show and Check Again on the left, Close
                // on the right. Show, the first, is the dialog's default; Esc
                // closes.
                let can_show = self
                    .selected
                    .and_then(|i| rows.get(i))
                    .is_some_and(|r| r.id >= 0);
                let row = FixedRow::new()
                    .button("Show")
                    .tooltip("Select the item in the rundown")
                    .button("Check Again")
                    .stretch()
                    .button("Close");
                let keys =
                    caspar_common::dialog::window_is_active(ui, ReadinessWindow::window_id());
                let bottom = reserve_button_row(ui);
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
                // `row->setToolTip(2, finding.text)`: the Why cell only.
                let tips: Vec<Tip> = rows.iter().map(|r| Tip::Plain(r.why.as_str())).collect();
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
                    (2, &tips),
                    self.selected,
                    height,
                ) {
                    self.selected = Some(c.row);
                    if c.double {
                        show = rundown.and_then(|rd| self.model.item_to_show(rows[c.row].id, rd));
                    }
                }
                // Drawn last, so its buttons end the Tab order as in Qt.
                let r = button_row_at(ui, bottom, |ui| {
                    caspar_common::dialog::fixed_row(ui, &row, &|i| i != 0 || can_show, keys, false)
                });
                match r.clicked {
                    Some(0) => {
                        let id = rows[self.selected.unwrap()].id;
                        show = rundown.and_then(|rd| self.model.item_to_show(id, rd));
                    }
                    Some(1) => {
                        *check_again = true;
                        self.selected = None;
                    }
                    Some(_) => close = true,
                    None => close |= r.rejected,
                }
            });
        open &= !window.close_requested;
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
    /// The Put Back question and the version it asks about.
    confirm: Option<(String, usize)>,
    warning: Option<String>,
    confirm_box: Option<MessageBox>,
    warning_box: Option<MessageBox>,
}

impl RundownVersionsWindow {
    /// The Put Back question answered: on Yes, puts back `version`, the one
    /// the question was about (Qt's `exec()`ed box keeps the selection from
    /// changing while it is up), whatever is selected now.
    fn answered(
        &mut self,
        yes: bool,
        version: usize,
        rundown: &mut dyn Rundown,
        config: &dyn ConfigStore,
        now: NaiveDateTime,
        events: &mut Vec<OpsEvent>,
    ) {
        self.confirm = None;
        self.confirm_box = None;
        if yes {
            self.model.chosen = Some(version);
            if let Err(w) = self.model.put_back(rundown, config, now, events) {
                self.warning = Some(w);
            }
        }
    }

    /// A window over `model`.
    pub fn new(model: RundownVersions) -> Self {
        Self {
            open: true,
            model,
            confirm: None,
            warning: None,
            confirm_box: None,
            warning_box: None,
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
        // `setEnabled(chosen && !this->rundown.isNull())`: once the window's
        // own tab is closed, the view names another rundown (or none).
        let ours = rundown.path() == self.model.rundown_path;
        let window = OsWindow::new(self.model.title.clone())
            .default_size([560.0, 380.0])
            .show(ctx, |ui| {
                // Plain QPushButtons: Open in a New Tab, Put Back..., a stretch,
                // Open Folder, Close. Esc closes.
                let chosen = self.model.chosen.is_some();
                let row = FixedRow::new()
                    .button("Open in a New Tab")
                    .tooltip("Open this version on its own, to look at it or copy items from it. The rundown is not changed.")
                    .button("Put Back...")
                    .tooltip("Make this version the rundown again. The rundown as it is now is kept as a version first.")
                    .stretch()
                    .button("Open Folder")
                    .button("Close");
                let boxed = self.confirm.is_some() || self.warning.is_some();
                let keys = !boxed
                    && caspar_common::dialog::window_is_active(
                        ui,
                        egui::Id::unique("rundown-versions"),
                    );
                let bottom = reserve_button_row(ui);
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
                if let Some(c) = list_view(
                    ui,
                    "versions-list",
                    &columns,
                    &rows,
                    (0, &[]),
                    self.model.chosen,
                    height,
                ) {
                    // The exec()ed question or warning takes the window's
                    // input while it is up (a click on its title bar can
                    // still give it the keys outside Windows).
                    if !boxed {
                        self.model.chosen = Some(c.row);
                    }
                }
                // Drawn last, so its buttons end the Tab order as in Qt.
                let r = button_row_at(ui, bottom, |ui| {
                    caspar_common::dialog::fixed_row(ui, &row, &|i| i > 1 || (chosen && (i == 0 || ours)), keys, false)
                });
                match r.clicked.filter(|_| !boxed) {
                    Some(0) => self.model.open_chosen(events),
                    Some(1) => {
                        self.confirm = self.model.put_back_question().zip(self.model.chosen);
                    }
                    Some(2) => folder = Some(self.model.folder_to_open()),
                    Some(_) => close = true,
                    None => close |= r.rejected && !boxed,
                }
                // QMessageBox::question/warning with the Versions window as
                // parent, exec()ed: shown from this window, so they block it
                // (its list and buttons) until answered.
                if let Some((question, version)) = self.confirm.clone() {
                    // QMessageBox::question(Yes | No, No).
                    let shown = self.confirm_box.get_or_insert_with(|| {
                        MessageBox::new(MessageSpec::question(
                            "Put Back",
                            question,
                            &[StandardButton::Yes, StandardButton::No],
                            Some(StandardButton::No),
                        ))
                    });
                    if let Some(answer) = shown.show(ui.ctx(), egui::Id::unique("versions-put-back")) {
                        let yes = answer.is(StandardButton::Yes);
                        self.answered(yes, version, rundown, config, now, events);
                    }
                }
                if let Some(w) = self.warning.clone() {
                    let shown = self
                        .warning_box
                        .get_or_insert_with(|| MessageBox::new(MessageSpec::warning("Put Back", w)));
                    if shown
                        .show(ui.ctx(), egui::Id::unique("versions-warning"))
                        .is_some()
                    {
                        self.warning = None;
                        self.warning_box = None;
                    }
                }
            });
        open &= !window.close_requested;
        if close {
            open = false;
        }
        self.open = open;
        folder
    }
}

#[cfg(test)]
mod tab_order_tests {
    use super::*;

    /// FindReplaceDialog's focus chain (dialog_behaviour.golden): the
    /// fields, the scope, the six kinds, the list, then the enabled buttons
    /// (Show and Replace All are disabled when it opens).
    #[test]
    fn find_and_replace_tab_order_is_qts() {
        let ctx = Context::default();
        let mut window = FindReplaceWindow::default();
        let mut events = Vec::new();
        let chain = caspar_common::focus::tab_chain(
            &ctx,
            |ui| {
                let mut rundowns: [&mut dyn Rundown; 0] = [];
                window.show(ui.ctx(), &mut rundowns, None, &mut events);
            },
            40,
        );
        let mut expected = vec![
            "?",
            "?",
            "Match case",
            "Whole words",
            "This rundown",
            "All open rundowns",
        ];
        expected.extend(KIND_BOXES.iter().map(|(_, _, text)| *text));
        expected.extend(["Find All", "Close"]);
        // The list is one stop there (item 395's caspar_common::item_view);
        // an empty list here has no row to stop on.
        let chain: Vec<&str> = chain
            .iter()
            .map(String::as_str)
            .filter(|s| *s != "fr-list")
            .collect();
        assert_eq!(chain, expected);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    /// One frame of a 100-row list `height` high with `selected`; the row a
    /// key or click chose.
    fn frame(
        ctx: &egui::Context,
        selected: Option<usize>,
        height: f32,
        events: Vec<egui::Event>,
    ) -> Option<usize> {
        let cells: Vec<String> = (0..100).map(|i| format!("row {i}")).collect();
        let rows: Vec<Vec<&str>> = cells.iter().map(|c| vec![c.as_str()]).collect();
        let columns = [Column("Item", Col::Stretch, false)];
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(500.0, height + 50.0),
            )),
            events,
            ..Default::default()
        };
        let mut chosen = None;
        let mut output = ctx.run_ui(input, |ui| {
            chosen = list_view(ui, "fr-list", &columns, &rows, (0, &[]), selected, height)
                .map(|c| c.row);
        });
        output.textures_delta.clear();
        chosen
    }

    /// Typing a name jumps to it, as `QTreeView::keyboardSearch` does: a
    /// repeated first letter steps through the rows starting with it, more
    /// letters within 400 ms narrow the search, a pause starts a new one.
    #[test]
    fn typing_jumps_to_the_row_that_starts_with_it() {
        let names = ["Alpha", "Bravo", "Charlie", "bravo2", "Chess"];
        let rows: Vec<Vec<&str>> = names.iter().map(|c| vec![*c]).collect();
        let columns = [Column("Item", Col::Stretch, false)];
        let ctx = egui::Context::default();
        let mut selected = None;
        let run = |events: Vec<egui::Event>, time: f64, selected: &mut Option<usize>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(500.0, 300.0),
                )),
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                if let Some(c) =
                    list_view(ui, "fr-list", &columns, &rows, (0, &[]), *selected, 200.0)
                {
                    *selected = Some(c.row);
                }
            });
            output.textures_delta.clear();
        };
        run(Vec::new(), 0.0, &mut selected);
        ctx.memory_mut(|m| m.request_focus(egui::Id::unique(("list-view-keys", "fr-list"))));
        // Tab focus: the first row is current.
        run(Vec::new(), 0.1, &mut selected);
        assert_eq!(selected, Some(0));
        let text = |t: &str| egui::Event::Text(t.into());
        run(vec![text("b")], 1.0, &mut selected);
        assert_eq!(selected, Some(1));
        run(vec![text("b")], 1.1, &mut selected);
        assert_eq!(selected, Some(3), "a repeated letter steps on");
        run(vec![text("c")], 2.0, &mut selected);
        assert_eq!(selected, Some(4), "from the row after the current one");
        run(vec![text("c")], 3.0, &mut selected);
        run(vec![text("h")], 3.1, &mut selected);
        run(vec![text("a")], 3.2, &mut selected);
        assert_eq!(selected, Some(2), "cha");
    }

    /// Find and Replace's results (and the Readiness and Versions lists)
    /// take the keys a QTreeWidget does; Page Up/Down move by the list's
    /// visible height, at two heights.
    #[test]
    fn page_keys_move_by_the_visible_height() {
        let none = egui::Modifiers::NONE;
        for height in [200.0, 400.0] {
            let ctx = egui::Context::default();
            frame(&ctx, None, height, Vec::new());
            ctx.memory_mut(|m| m.request_focus(egui::Id::unique(("list-view-keys", "fr-list"))));
            frame(&ctx, None, height, Vec::new());
            // The body under the header is what scrolls.
            let viewport = height - HEADER_HEIGHT - 1.0;
            let page = (viewport.round() / ROW_HEIGHT).floor() as usize;
            assert_eq!(
                frame(&ctx, None, height, vec![key(egui::Key::PageDown, none)]),
                Some(0)
            );
            assert_eq!(
                frame(&ctx, Some(0), height, vec![key(egui::Key::PageDown, none)]),
                Some(page),
                "{height}"
            );
            assert_eq!(
                frame(
                    &ctx,
                    Some(page),
                    height,
                    vec![key(egui::Key::PageDown, egui::Modifiers::SHIFT)]
                ),
                Some(2 * page)
            );
            let up = 2 * page - (viewport.round() / ROW_HEIGHT).ceil() as usize;
            assert_eq!(
                frame(
                    &ctx,
                    Some(2 * page),
                    height,
                    vec![key(egui::Key::PageUp, none)]
                ),
                Some(up)
            );
            assert_eq!(
                frame(&ctx, Some(98), height, vec![key(egui::Key::PageDown, none)]),
                Some(99)
            );
            assert_eq!(
                frame(&ctx, Some(5), height, vec![key(egui::Key::ArrowDown, none)]),
                Some(6)
            );
            assert_eq!(
                frame(&ctx, Some(5), height, vec![key(egui::Key::End, none)]),
                Some(99)
            );
        }
    }

    /// End (and Page Down) to a row the list did not lay out scrolls to it,
    /// as `QAbstractItemView::scrollTo` does: a click at the bottom of the
    /// list then lands on the last rows, not on row 8 (deep review of #374).
    #[test]
    fn a_key_to_a_row_out_of_view_scrolls_to_it() {
        let none = egui::Modifiers::NONE;
        let height = 200.0;
        let ctx = egui::Context::default();
        // Qt's scrollTo jumps; egui's would animate over frames.
        ctx.all_styles_mut(|s| s.scroll_animation = egui::style::ScrollAnimation::none());
        frame(&ctx, None, height, Vec::new());
        ctx.memory_mut(|m| m.request_focus(egui::Id::unique(("list-view-keys", "fr-list"))));
        frame(&ctx, None, height, Vec::new());
        assert_eq!(
            frame(&ctx, Some(0), height, vec![key(egui::Key::End, none)]),
            Some(99)
        );
        for _ in 0..3 {
            frame(&ctx, Some(99), height, Vec::new());
        }
        let at = egui::pos2(100.0, height - 4.0);
        let click = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: none,
        };
        frame(&ctx, Some(99), height, vec![egui::Event::PointerMoved(at)]);
        let clicked = frame(&ctx, Some(99), height, vec![click(true), click(false)]);
        assert!(clicked.is_some_and(|row| row >= 95), "{clicked:?}");
    }
}

#[cfg(test)]
mod put_back_tests {
    use super::*;
    use crate::host::MemoryConfig;
    use crate::mock::MockRundown;
    use crate::rundown_versions::keep_version;
    use chrono::{Duration, NaiveDate};
    use egui::epaint::Shape;

    fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Rect)> {
        fn walk(shape: &Shape, out: &mut Vec<(String, egui::Rect)>) {
            match shape {
                Shape::Text(t) => out.push((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        shapes.iter().for_each(|c| walk(&c.shape, &mut out));
        out
    }

    fn click(at: egui::Pos2) -> Vec<egui::Event> {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        vec![egui::Event::PointerMoved(at), button(true), button(false)]
    }

    /// Through `show`: Put Back... asks about the selected version; while
    /// the question is up a click on another row selects nothing (Qt's
    /// exec()ed box blocks the dialog); Yes puts back the version asked
    /// about.
    #[test]
    fn yes_puts_back_the_version_the_question_was_about() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Show.xml");
        let p = path.to_str().unwrap().to_string();
        let config = MemoryConfig::default();
        let mut rundown = MockRundown::new(&p);
        let t0 = NaiveDate::from_ymd_opt(2026, 11, 16)
            .unwrap()
            .and_hms_opt(14, 32, 5)
            .unwrap();
        // Versions newest first: 0 "newer" (14:32:06), 1 "older" (14:32:05).
        std::fs::write(&path, b"older").unwrap();
        keep_version(&p, b"newer", t0, 10);
        std::fs::write(&path, b"newer").unwrap();
        keep_version(&p, b"now", t0 + Duration::seconds(1), 10);
        std::fs::write(&path, b"now").unwrap();
        let mut window =
            RundownVersionsWindow::new(RundownVersions::open_for(&rundown, &config).unwrap());
        window.model.fill(&config);
        assert_eq!(window.model.versions.len(), 2);
        window.model.chosen = Some(1);
        let newer_row = window.model.versions[0].saved.clone();

        let ctx = Context::default();
        let mut events = Vec::new();
        let mut frame = |window: &mut RundownVersionsWindow, input: Vec<egui::Event>| {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 900.0),
                )),
                events: input,
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                window.show(
                    ui.ctx(),
                    &mut rundown,
                    &config,
                    t0 + Duration::seconds(60),
                    &mut events,
                );
            });
            out.textures_delta.clear();
            texts(&out.shapes)
        };
        let find = |shown: &[(String, egui::Rect)], text: &str| {
            shown
                .iter()
                .find(|(t, _)| t == text)
                .map(|(_, r)| r.center())
                .unwrap_or_else(|| panic!("{text:?} not shown: {shown:?}"))
        };
        frame(&mut window, vec![]);
        let shown = frame(&mut window, vec![]);
        let put_back = find(&shown, "Put Back...");
        frame(&mut window, click(put_back));
        frame(&mut window, vec![]);
        let shown = frame(&mut window, vec![]);
        assert!(window.confirm.is_some(), "the question is up");
        // A click on the other row while the box is up.
        frame(&mut window, click(find(&shown, &newer_row)));
        let shown = frame(&mut window, vec![]);
        assert_eq!(window.model.chosen, Some(1), "the dialog is blocked");
        frame(&mut window, click(find(&shown, "Yes")));
        frame(&mut window, vec![]);
        assert!(window.confirm.is_none());
        assert_eq!(std::fs::read(&path).unwrap(), b"older");
    }
}
