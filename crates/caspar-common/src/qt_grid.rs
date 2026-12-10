//! A `QGridLayout` / `QFormLayout` as the client's `.ui` files lay dialogs
//! out, so a Rust dialog puts its widgets at the pixels the C++ one does
//! (item 408, `tools/visual/geometry/dialogs`).
//!
//! egui lays widgets out one after another with its own spacing; Qt's grid
//! gives each column one width (the widest label, a fixed width, or a share
//! of what is left), each row one height, and 6 px between them
//! ([`crate::dialog::QT_LAYOUT_SPACING`]). [`QtGrid`] computes the columns
//! once, then places each row's cells in their rects:
//!
//! ```ignore
//! let mut grid = QtGrid::new(ui, &[Col::Labels(&["Key", "Value"]), Col::Fill]);
//! grid.row(ui, 22.0, |r| {
//!     r.label(0, "Key", Align::Max);
//!     r.cell(1, 1, |ui| ui.add_sized(ui.available_size(), TextEdit::singleline(&mut key)));
//! });
//! grid.finish(ui);
//! ```

use egui::{Align, Layout, Pos2, Rect, Ui, UiBuilder, Vec2};

use crate::dialog::QT_LAYOUT_SPACING;

/// How wide a grid column is.
#[derive(Clone, Copy, Debug)]
pub enum Col<'a> {
    /// As wide as the widest of these label texts (`QLabel::sizeHint`).
    Labels(&'a [&'a str]),
    /// This many pixels.
    Fixed(f32),
    /// A share of what the other columns leave (equal shares, as columns
    /// with the same stretch get in Qt).
    Fill,
}

/// A grid laid out from the top-left of the space `ui` has left.
#[derive(Clone, Debug)]
pub struct QtGrid {
    left: f32,
    top: f32,
    y: f32,
    xs: Vec<f32>,
    widths: Vec<f32>,
    spacing: Vec2,
    right: f32,
}

/// The width a `QLabel` showing `text` asks for in `ui`'s body font.
pub fn text_width(ui: &Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE)
        .size()
        .x
        .ceil()
}

/// The width a `QComboBox` asks for when it lists `items` (`sizeHint`: the
/// widest item, the frame and the drop-down arrow; 67 px when it is empty),
/// measured from the C++ dialogs.
pub fn combo_width<'a>(ui: &Ui, items: impl IntoIterator<Item = &'a str>) -> f32 {
    let widest = items
        .into_iter()
        .map(|t| text_width(ui, t))
        .fold(0.0, f32::max);
    (widest + 28.0).max(67.0)
}

impl QtGrid {
    /// Columns over the width `ui` has left, Qt's 6 px apart.
    pub fn new(ui: &Ui, cols: &[Col<'_>]) -> Self {
        Self::with_spacing(ui, cols, Vec2::splat(QT_LAYOUT_SPACING))
    }

    /// Columns with another spacing (a `.ui` that sets `horizontalSpacing` /
    /// `verticalSpacing`).
    pub fn with_spacing(ui: &Ui, cols: &[Col<'_>], spacing: Vec2) -> Self {
        let rect = ui.available_rect_before_wrap();
        let mut widths: Vec<Option<f32>> = cols
            .iter()
            .map(|c| match *c {
                Col::Labels(texts) => {
                    Some(texts.iter().map(|t| text_width(ui, t)).fold(0.0, f32::max))
                }
                Col::Fixed(w) => Some(w),
                Col::Fill => None,
            })
            .collect();
        let fixed: f32 = widths.iter().flatten().sum();
        let fills = widths.iter().filter(|w| w.is_none()).count();
        let gaps = spacing.x * cols.len().saturating_sub(1) as f32;
        let share = if fills == 0 {
            0.0
        } else {
            ((rect.width() - fixed - gaps) / fills as f32).max(0.0)
        };
        // qGeomCalc hands out whole pixels: each Fill column ends at the
        // rounded running share, so an odd remainder goes to one column
        // and every column starts on a whole pixel.
        let mut given = 0;
        for w in &mut widths {
            if w.is_none() {
                let start = (given as f32 * share).round();
                given += 1;
                *w = Some((given as f32 * share).round() - start);
            }
        }
        let widths: Vec<f32> = widths.into_iter().map(|w| w.unwrap_or(0.0)).collect();
        let mut xs = Vec::with_capacity(widths.len());
        let mut x = rect.left();
        for w in &widths {
            xs.push(x);
            x += w + spacing.x;
        }
        QtGrid {
            left: rect.left(),
            top: rect.top(),
            y: rect.top(),
            xs,
            widths,
            spacing,
            right: rect.right(),
        }
    }

    /// The left edge of column `col` (for widgets placed by hand).
    pub fn x(&self, col: usize) -> f32 {
        self.xs[col]
    }

    /// Where the next row starts.
    pub fn y(&self) -> f32 {
        self.y
    }

    /// Adds `pixels` of space before the next row (a spacer item).
    pub fn space(&mut self, pixels: f32) {
        self.y += pixels;
    }

    /// The height left between the next row and `bottom` once `below` pixels
    /// of rows after it are kept: what a stretching row gets.
    pub fn stretch_height(&self, bottom: f32, below: f32) -> f32 {
        (bottom - self.y - below - self.spacing.y).max(0.0)
    }

    /// One row `height` high; its cells are placed by `add`.
    pub fn row<R>(
        &mut self,
        ui: &mut Ui,
        height: f32,
        add: impl FnOnce(&mut GridRow<'_>) -> R,
    ) -> R {
        let mut row = GridRow {
            ui,
            grid: self,
            height,
        };
        let r = add(&mut row);
        self.y += height + self.spacing.y;
        r
    }

    /// Takes the grid's space from `ui`, so what follows comes after it.
    pub fn finish(&self, ui: &mut Ui) {
        let bottom = (self.y - self.spacing.y).max(self.top);
        let rect = Rect::from_min_max(
            Pos2::new(self.left, self.top),
            Pos2::new(self.right, bottom),
        );
        ui.allocate_rect(rect, egui::Sense::hover());
    }
}

/// The row being laid out by [`QtGrid::row`].
pub struct GridRow<'a> {
    ui: &'a mut Ui,
    grid: &'a QtGrid,
    height: f32,
}

impl GridRow<'_> {
    /// The rect of the cells from `col` over `span` columns.
    pub fn rect(&self, col: usize, span: usize) -> Rect {
        let last = (col + span.max(1) - 1).min(self.grid.widths.len() - 1);
        let right = self.grid.xs[last] + self.grid.widths[last];
        Rect::from_min_max(
            Pos2::new(self.grid.xs[col], self.grid.y),
            Pos2::new(right, self.grid.y + self.height),
        )
    }

    /// Draws `add` in the cells from `col` over `span` columns, laid out
    /// left to right and centred vertically.
    pub fn cell<R>(&mut self, col: usize, span: usize, add: impl FnOnce(&mut Ui) -> R) -> R {
        let rect = self.rect(col, span);
        self.in_rect(rect, Layout::left_to_right(Align::Center), add)
    }

    /// Draws `add` in `rect` (inside the row) with `layout`.
    pub fn in_rect<R>(&mut self, rect: Rect, layout: Layout, add: impl FnOnce(&mut Ui) -> R) -> R {
        self.ui
            .scope_builder(UiBuilder::new().max_rect(rect).layout(layout), |ui| {
                ui.spacing_mut().item_spacing.x = QT_LAYOUT_SPACING;
                add(ui)
            })
            .inner
    }

    /// A label in column `col`, aligned left (`Align::Min`) or right
    /// (`Align::Max`), centred vertically, as a `.ui` label with
    /// `Qt::AlignRight|Qt::AlignVCenter` is.
    pub fn label(
        &mut self,
        col: usize,
        text: impl Into<egui::WidgetText>,
        align: Align,
    ) -> egui::Response {
        let rect = self.rect(col, 1);
        let layout = match align {
            Align::Max => Layout::right_to_left(Align::Center),
            _ => Layout::left_to_right(Align::Center),
        };
        self.in_rect(rect, layout, |ui| ui.label(text))
    }

    /// The row's height.
    pub fn height(&self) -> f32 {
        self.height
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_share_what_is_left_after_the_spacing() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
                ..Default::default()
            },
            |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                egui::Frame::new().inner_margin(11).show(ui, |ui| {
                    ui.set_width(378.0);
                    let grid = QtGrid::new(ui, &[Col::Fixed(40.0), Col::Fill, Col::Fill]);
                    assert_eq!(grid.x(0), 11.0);
                    assert_eq!(grid.x(1), 57.0);
                    // 378 - 40 - 12 = 326, halved.
                    assert_eq!(grid.x(2), 57.0 + 163.0 + 6.0);
                });
            },
        );
        out.textures_delta.clear();
    }
}
