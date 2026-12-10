//! Drawing a [`Document`] as `QTextDocumentLayout` lays out what
//! `setMarkdown` built, measured against it (`tests/visual/release-notes`):
//! blocks stacked with no space between them (the importer's 6 px margins
//! do not show in a `QTextEdit`), lines as tall as Qt makes them (`ceil` of
//! ascent plus descent at the font's whole pixel size), lists 40 px in per
//! level with the bullet or number before the text,
//! block quotes 40 px in on both sides, code lines in the monospace family,
//! tables as a grid of boxed cells, headings bold at Qt's HTML size steps.
//! Text can be selected; links are drawn in the link colour and do not open,
//! as in the dialogs' read-only `QTextEdit`.

use egui::text::{LayoutJob, TextFormat};
use egui::{Align2, Color32, FontFamily, FontId, Stroke, Ui};

use super::{size_scale, Block, CellAlign, Document, ListStyle, Span};

/// `QTextDocument::indentWidth`.
const INDENT: f32 = 40.0;

fn family(ui: &Ui, span: &Span) -> (FontFamily, bool) {
    if span.monospace {
        return (FontFamily::Monospace, false);
    }
    let name = match (span.bold, span.italic) {
        (true, true) => "OpenSans-BoldItalic",
        (true, false) => "OpenSans-Bold",
        (false, true) => "OpenSans-Italic",
        (false, false) => return (FontFamily::Proportional, false),
    };
    let family = FontFamily::Name(name.into());
    if ui.fonts(|f| f.definitions().families.contains_key(&family)) {
        (family, false)
    } else if span.bold {
        // Bold is not there (tests, examples): the plain face, slanted
        // where italic was asked for.
        (FontFamily::Proportional, span.italic)
    } else {
        (FontFamily::Proportional, true)
    }
}

/// Qt's line height for Open Sans at `px` (ascent 1.0688 em, descent
/// 0.293 em, summed and rounded up), or for the monospace face.
fn line_height(px: f32, monospace: bool) -> f32 {
    if monospace {
        (px * 7.0 / 6.0).ceil()
    } else {
        (px * (1.0688 + 0.293)).ceil()
    }
}

fn job(ui: &Ui, block: &Block, width: f32) -> LayoutJob {
    let base = ui.style().text_styles[&egui::TextStyle::Body].size;
    let text = ui.visuals().text_color();
    let link = ui.visuals().hyperlink_color;
    let mut job = LayoutJob::default();
    job.wrap.max_width = width.max(10.0);
    for span in &block.spans {
        let (family, slant) = family(ui, span);
        // `QFont` keeps a whole pixel size.
        let size = (base * span.size.map_or(1.0, size_scale)).round();
        let color = if span.href.is_some() { link } else { text };
        let line = Stroke::new(1.0, color);
        job.append(
            &span.text,
            0.0,
            TextFormat {
                font_id: FontId::new(size, family),
                line_height: Some(line_height(size, span.monospace)),
                color,
                italics: slant,
                underline: if span.underline { line } else { Stroke::NONE },
                strikethrough: if span.strike { line } else { Stroke::NONE },
                ..Default::default()
            },
        );
    }
    if block.spans.is_empty() {
        // An empty block is still one line high.
        job.append(
            "",
            0.0,
            TextFormat {
                font_id: FontId::proportional(base),
                line_height: Some(line_height(base.round(), false)),
                color: text,
                ..Default::default()
            },
        );
    }
    job
}

/// The bullet, number or task box before a list item's text.
fn marker(ui: &mut Ui, block: &Block, text_left: f32, top: f32, line_height: f32) {
    let Some(list) = &block.list else { return };
    let painter = ui.painter();
    let color = ui.visuals().text_color();
    let middle = top + line_height / 2.0;
    let size = (line_height / 3.0).max(4.0);
    let right = text_left - size;
    let at = egui::pos2(right - size / 2.0, middle);
    match (list.task, list.style) {
        (Some(done), _) => {
            let rect = egui::Rect::from_center_size(at, egui::vec2(size * 1.8, size * 1.8));
            painter.rect_stroke(rect, 0.0, Stroke::new(1.0, color), egui::StrokeKind::Inside);
            if done {
                painter.line_segment(
                    [rect.left_top(), rect.right_bottom()],
                    Stroke::new(1.0, color),
                );
                painter.line_segment(
                    [rect.right_top(), rect.left_bottom()],
                    Stroke::new(1.0, color),
                );
            }
        }
        (None, ListStyle::Disc) => {
            painter.circle_filled(at, size / 2.0, color);
        }
        (None, ListStyle::Circle) => {
            painter.circle_stroke(at, size / 2.0, Stroke::new(1.0, color));
        }
        (None, ListStyle::Square) => {
            painter.rect_filled(
                egui::Rect::from_center_size(at, egui::vec2(size, size)),
                0.0,
                color,
            );
        }
        (None, ListStyle::Decimal) => {
            let base = ui.style().text_styles[&egui::TextStyle::Body].clone();
            painter.text(
                egui::pos2(text_left - size / 2.0, middle),
                Align2::RIGHT_CENTER,
                &list.marker,
                base,
                color,
            );
        }
    }
}

fn text_block(ui: &mut Ui, block: &Block) {
    let (left, right) = block.side_margins();
    let list_left = block
        .list
        .as_ref()
        .map_or(0.0, |l| l.indent as f32 * INDENT);
    let left = left as f32 + list_left;
    let width = ui.available_width() - left - right as f32;
    let job = job(ui, block, width);
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let line_height = galley.rows.first().map_or(galley.size().y, |r| r.height());
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), galley.size().y),
        egui::Sense::hover(),
    );
    let origin = egui::pos2(rect.left() + left, rect.top());
    marker(ui, block, origin.x, origin.y, line_height);
    let label = egui::Label::new(galley.clone()).selectable(true);
    let text_rect = egui::Rect::from_min_size(origin, galley.size());
    ui.put(text_rect, label);
    let _ = block;
}

fn rule(ui: &mut Ui) {
    // An empty line with the rule across its middle.
    let base = ui.style().text_styles[&egui::TextStyle::Body].size;
    let height = line_height(base.round(), false);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::hover(),
    );
    let y = rect.center().y;
    ui.painter().line_segment(
        [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
        Stroke::new(1.0, Color32::from_gray(160)),
    );
}

fn table(ui: &mut Ui, cells: &[&Block], id: usize) {
    let columns = cells
        .iter()
        .filter_map(|b| b.cell)
        .map(|c| c.column)
        .max()
        .unwrap_or(0)
        + 1;
    let border = Stroke::new(1.0, Color32::from_gray(160));
    egui::Frame::new()
        .stroke(border)
        .inner_margin(1.0)
        .show(ui, |ui| {
            egui::Grid::new(("markdown-table", id))
                .spacing(egui::vec2(2.0, 2.0))
                .show(ui, |ui| {
                    let mut row = 0;
                    let mut column = 0;
                    for block in cells {
                        let Some(cell) = block.cell else { continue };
                        while row < cell.row {
                            while column < columns {
                                ui.label("");
                                column += 1;
                            }
                            ui.end_row();
                            row += 1;
                            column = 0;
                        }
                        egui::Frame::new()
                            .stroke(border)
                            .inner_margin(egui::Margin::symmetric(2, 0))
                            .show(ui, |ui| {
                                let job = job(ui, block, f32::INFINITY);
                                let layout = match cell.align {
                                    CellAlign::Left => {
                                        egui::Layout::left_to_right(egui::Align::Center)
                                    }
                                    CellAlign::Center => egui::Layout::centered_and_justified(
                                        egui::Direction::LeftToRight,
                                    ),
                                    CellAlign::Right => {
                                        egui::Layout::right_to_left(egui::Align::Center)
                                    }
                                };
                                ui.with_layout(layout, |ui| {
                                    ui.add(egui::Label::new(job).selectable(true));
                                });
                            });
                        column = cell.column + 1;
                    }
                    ui.end_row();
                });
        });
}

/// Draws `doc` top to bottom in the space `ui` gives it.
pub fn show(ui: &mut Ui, doc: &Document) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut i = 0;
        while i < doc.blocks.len() {
            let block = &doc.blocks[i];
            if let Some(cell) = block.cell {
                let start = i;
                while i < doc.blocks.len()
                    && doc.blocks[i].cell.is_some_and(|c| c.table == cell.table)
                {
                    i += 1;
                }
                let cells: Vec<&Block> = doc.blocks[start..i].iter().collect();
                ui.add_space(4.0);
                table(ui, &cells, cell.table);
                ui.add_space(4.0);
                // The empty block after a table sits beside its frame and
                // takes no height.
                if doc
                    .blocks
                    .get(i)
                    .is_some_and(|b| b.spans.is_empty() && b.cell.is_none())
                {
                    i += 1;
                }
                continue;
            }
            if block.rule {
                rule(ui);
            } else {
                text_block(ui, block);
            }
            i += 1;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::parse;

    /// Every corpus file draws, links in the link colour, at Qt's line pitch.
    #[test]
    fn the_corpus_draws_with_qt_line_heights() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/markdown");
        for entry in std::fs::read_dir(dir).expect("corpus") {
            let text = std::fs::read_to_string(entry.expect("entry").path()).expect("read");
            let doc = parse(&text);
            let ctx = egui::Context::default();
            let mut link_shapes = 0;
            let mut height = 0.0;
            for _ in 0..2 {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(540.0, 20_000.0),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        ui.style_mut()
                            .text_styles
                            .insert(egui::TextStyle::Body, FontId::proportional(12.0));
                        let response = ui.scope(|ui| show(ui, &doc)).response;
                        height = response.rect.height();
                    },
                );
                out.textures_delta.clear();
                link_shapes =
                    out.shapes
                        .iter()
                        .filter(|s| match &s.shape {
                            egui::Shape::Text(t) => t.galley.job.sections.iter().any(|sec| {
                                sec.format.color == egui::Visuals::dark().hyperlink_color
                            }),
                            _ => false,
                        })
                        .count();
            }
            let links = doc
                .blocks
                .iter()
                .flat_map(|b| &b.spans)
                .any(|s| s.href.is_some());
            assert_eq!(links, link_shapes > 0, "links drawn in the link colour");
            assert!(height > 0.0);
        }
        // A one-line paragraph is 17 px at 12 px, as Qt lays it out.
        assert_eq!(line_height(12.0, false), 17.0);
        assert_eq!(line_height(24.0, false), 33.0);
        assert_eq!(line_height(18.0, false), 25.0);
        assert_eq!(line_height(8.0, false), 11.0);
    }
}
