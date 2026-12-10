//! Rows of `QTreeWidget`, `QListWidget` and `QTableWidget` as the sheets and
//! Fusion paint them.
//!
//! * `QTreeView::item:hover` is `transparent` in every theme, and tables
//!   have no hover rule that Fusion acts on: no hover fill.
//! * A `QListWidget` row under the pointer gets Fusion's hover panel (the
//!   focus panel's fill, [`RowLook::list_hover`]).
//! * A selected row is filled edge to edge with
//!   `QTreeWidget::item:selected` (tables: `QTableWidget::item:selected`)
//!   and its text drawn in the rule's `color`. Focus does not change it.
//! * The current row of the focused view, when it is not selected, gets
//!   Fusion's focus panel: a soft vertical gradient and a 1 px rounded
//!   outline (`QAbstractItemView { outline: 0px }` does not stop it).

use egui::{
    pos2, Color32, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetText,
};

use super::chrome;

/// Which kind of view the row is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    /// `QTreeWidget` / `QTreeView`.
    Tree,
    /// `QListWidget` / `QListView`.
    List,
    /// `QTableWidget` / `QTableView`.
    Table,
}

/// A theme's item-view rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowLook {
    /// A tree row under the pointer, if it changes at all.
    pub tree_hover: Option<Color32>,
    /// A list row under the pointer.
    pub list_hover: Option<Color32>,
    /// `QTreeWidget::item:selected { background-color }` as painted.
    pub selection: Color32,
    /// `QTableWidget::item:selected { background-color }` as painted.
    pub table_selection: Color32,
    /// `QTreeWidget::item:selected { color }`.
    pub selected_text: Color32,
    /// The focus panel's fill at its top row.
    pub focus_fill_top: Color32,
    /// The focus panel's fill at its bottom row.
    pub focus_fill_bottom: Color32,
    /// The focus panel's outline.
    pub focus_line: Color32,
    /// A one-line row's height: the font's line height (17 px at 12 px).
    pub row_height: f32,
}

impl RowLook {
    /// The fill under a row in a view of `kind`, `selected`, under the
    /// pointer or not.
    pub fn fill(&self, kind: ItemKind, selected: bool, hovered: bool) -> Option<Color32> {
        if selected {
            return Some(match kind {
                ItemKind::Table => self.table_selection,
                _ => self.selection,
            });
        }
        if hovered {
            return match kind {
                ItemKind::Tree => self.tree_hover,
                ItemKind::List => self.list_hover,
                ItemKind::Table => None,
            };
        }
        None
    }

    /// Paints Fusion's focus panel over `rect`.
    pub fn paint_focus(&self, ui: &Ui, rect: Rect) {
        let painter = ui.painter();
        let h = rect.height().max(1.0);
        // gradient top to bottom, one band per pixel row
        let rows = h.round() as i32;
        for i in 0..rows {
            let t = if rows > 1 {
                i as f32 / (rows - 1) as f32
            } else {
                0.0
            };
            let c = lerp(self.focus_fill_top, self.focus_fill_bottom, t);
            let y = rect.min.y + i as f32;
            painter.rect_filled(
                Rect::from_min_max(pos2(rect.min.x, y), pos2(rect.max.x, y + 1.0)),
                0.0,
                c,
            );
        }
        painter.rect_stroke(
            rect,
            CornerRadius::same(1),
            Stroke::new(1.0, self.focus_line),
            StrokeKind::Inside,
        );
    }
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// One row of an item view, the full width of `ui`: a click selects it
/// (the caller keeps the selection). Text starts 3 px in, as Fusion's
/// item text margin puts it.
pub fn item_row(
    ui: &mut Ui,
    kind: ItemKind,
    selected: bool,
    text: impl Into<WidgetText>,
) -> Response {
    let look = chrome(ui.ctx()).rows;
    let text: WidgetText = text.into();
    let width = ui.available_width();
    let galley = text.into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Body,
    );
    let height = look.row_height.max(galley.size().y);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::ListItem,
            ui.is_enabled(),
            selected,
            galley.text(),
        )
    });
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        if let Some(fill) = look.fill(kind, selected, hovered) {
            if kind == ItemKind::List && !selected {
                look.paint_focus(ui, rect);
            } else {
                ui.painter().rect_filled(rect, 0.0, fill);
            }
        } else if response.has_focus() && !selected {
            look.paint_focus(ui, rect);
        }
        let color = if selected {
            look.selected_text
        } else {
            ui.visuals().text_color()
        };
        let pos = pos2(rect.min.x + 3.0, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(pos, galley, color);
    }
    response
}
