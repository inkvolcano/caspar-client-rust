//! `Widgets/RunSheet`: File > Export Run Sheet (build 304), the open rundown
//! as a PDF for whoever is not at the client - a floor manager, a presenter,
//! a producer.
//!
//! One line per item, groups indented: its name, type, channel and layer, its
//! length and start time (the timing bar's own, back-timed to the hard out
//! when the rundown has one - `run_sheet_rules`), its operator note, and its
//! reference picture small beside it. Landscape A4.
//!
//! [`html`] builds the same HTML the original handed to `QTextDocument`;
//! [`export_pdf`] draws that table with [`crate::pdf`] (the original let Qt's
//! rich-text engine lay it out, so the pages look alike but are not the same
//! bytes - DIFFERENCES.md).

use crate::deps::{run_sheet_rules, rundown_timing};
use crate::pdf::{self, Document, Font, Page, Picture};
use base64::Engine as _;

/// One item of the rundown, in tree order (depth first).
#[derive(Debug, Clone)]
pub struct Row {
    pub depth: i32,
    /// The label, or the name when there is no label.
    pub label: String,
    pub kind: String,
    /// `"<device> <channel>-<layer>"`, empty when the item has no device or
    /// channel.
    pub location: String,
    pub note: String,
    /// The reference picture as a `data:image/...;base64,` URI, or empty.
    pub picture: String,
    pub disabled: bool,
    /// Seconds from the timing bar, `-1` for none.
    pub length: f64,
}

impl Default for Row {
    fn default() -> Self {
        Self {
            depth: 0,
            label: String::new(),
            kind: String::new(),
            location: String::new(),
            note: String::new(),
            picture: String::new(),
            disabled: false,
            length: -1.0,
        }
    }
}

impl Row {
    /// `location` as the original wrote it.
    pub fn location_of(device: &str, channel: i32, layer: i32) -> String {
        if !device.is_empty() && channel > 0 {
            format!("{device} {channel}-{layer}")
        } else {
            String::new()
        }
    }
}

/// The rundown to export.
#[derive(Debug, Clone, Default)]
pub struct RunSheetSource {
    /// The rundown's path, empty for one never saved.
    pub path: String,
    /// The timing bar's hard out, empty for none.
    pub hard_out: String,
    pub rows: Vec<Row>,
}

impl RunSheetSource {
    pub fn name(&self) -> String {
        if self.path == crate::live_run_sheet::DEFAULT_RUNDOWN_NAME {
            "Untitled rundown".to_string()
        } else {
            crate::deps::complete_base_name(&self.path)
        }
    }

    fn lengths(&self) -> Vec<f64> {
        self.rows.iter().map(|r| r.length).collect()
    }
}

/// `QString::toHtmlEscaped`.
pub fn html_escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

/// The summary line under the name. `now` is the local time, written as
/// `ddd d MMM yyyy, HH:mm`.
pub fn summary(source: &RunSheetSource, now: chrono::NaiveDateTime) -> String {
    let hard_out = rundown_timing::parse_hard_out(&source.hard_out);
    let mut summary = format!(
        "Run sheet, {}. Running time {}.",
        now.format("%a %-d %b %Y, %H:%M"),
        rundown_timing::format_length(run_sheet_rules::total(&source.lengths()))
    );
    if hard_out >= 0 {
        summary += &format!(
            " Hard out {}; start times are back-timed to it.",
            rundown_timing::format_time_of_day(hard_out)
        );
    } else {
        summary += " Start times are from the top.";
    }
    summary
}

/// `ReferenceImage::decode`: a `data:image/...` URI's picture.
pub fn decode_picture(data_uri: &str) -> Option<image::DynamicImage> {
    let comma = data_uri.find(',')?;
    if !data_uri.starts_with("data:image/") {
        return None;
    }
    // QByteArray::fromBase64 skips what is not base64, stops at '=', and
    // drops bits that do not make a whole byte.
    let mut payload: String = data_uri[comma + 1..]
        .chars()
        .take_while(|&c| c != '=')
        .filter(|c| c.is_ascii_alphanumeric() || *c == '+' || *c == '/')
        .collect();
    if payload.len() % 4 == 1 {
        payload.pop();
    }
    let engine = base64::engine::GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        base64::engine::GeneralPurposeConfig::new()
            .with_decode_allow_trailing_bits(true)
            .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent),
    );
    let bytes = engine.decode(payload).ok()?;
    image::load_from_memory(&bytes).ok()
}

/// The HTML the original laid out (`exportPdf`), with picture `i` as
/// `runsheet-<i>` for each row whose picture decodes.
pub fn html(source: &RunSheetSource, now: chrono::NaiveDateTime) -> String {
    let lengths = source.lengths();
    let starts = run_sheet_rules::starts(
        &lengths,
        rundown_timing::parse_hard_out(&source.hard_out),
    );
    let name = source.name();

    let mut html = String::from(
        "<html><body style=\"font-family: 'Segoe UI', Arial, sans-serif; font-size: 9pt;\">",
    );
    html += &format!(
        "<h2 style=\"margin-bottom: 2px;\">{}</h2>",
        html_escaped(&name)
    );
    html += &format!(
        "<p style=\"color: #555;\">{}</p>",
        html_escaped(&summary(source, now))
    );
    html += "<table width=\"100%\" cellspacing=\"0\" cellpadding=\"4\" border=\"1\" style=\"border-collapse: collapse; border-color: #bbb;\">";
    html += "<tr style=\"background-color: #e8e8e8;\"><th width=\"4%\">#</th><th width=\"22%\">Item</th><th width=\"8%\">Type</th>\
<th width=\"12%\">Server ch-layer</th><th width=\"7%\">Length</th><th width=\"8%\">Starts</th>\
<th width=\"25%\">Note</th><th width=\"14%\">Picture</th></tr>";

    for (i, row) in source.rows.iter().enumerate() {
        let mut label = html_escaped(&row.label);
        if row.disabled {
            label += " <i>(disabled)</i>";
        }
        let indent = "&nbsp;&nbsp;&nbsp;&nbsp;".repeat(row.depth.max(0) as usize);
        let picture = if decode_picture(&row.picture).is_some() {
            format!("<img src=\"runsheet-{i}\"/>")
        } else {
            String::new()
        };
        let note = html_escaped(&row.note).replace('\n', "<br/>");
        html += &format!(
            "<tr{}><td>{}</td><td>{}{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            if row.disabled { " style=\"color: #999;\"" } else { "" },
            i + 1,
            indent,
            label,
            html_escaped(&row.kind),
            html_escaped(&row.location),
            if row.length >= 0.0 {
                rundown_timing::format_length(row.length)
            } else {
                String::new()
            },
            starts.get(i).map(String::as_str).unwrap_or(""),
            note,
            picture
        );
    }
    html += "</table></body></html>";
    html
}

// ---- the PDF ----

const MM: f64 = 72.0 / 25.4;
/// A4 landscape.
const PAGE_W: f64 = 297.0 * MM;
const PAGE_H: f64 = 210.0 * MM;
/// The writer's 12 mm, plus the 2 cm frame margin QTextDocument::print adds.
const MARGIN: f64 = 32.0 * MM;
const BODY: f64 = 9.0;
const TITLE: f64 = 14.0;
const PAD: f64 = 4.0 * 0.75;
const LEADING: f64 = 1.2;
const COLUMNS: [f64; 8] = [4.0, 22.0, 8.0, 12.0, 7.0, 8.0, 25.0, 14.0];
const HEADERS: [&str; 8] = [
    "#",
    "Item",
    "Type",
    "Server ch-layer",
    "Length",
    "Starts",
    "Note",
    "Picture",
];

struct Cell {
    lines: Vec<Vec<(f64, String, Font)>>,
    picture: Option<(usize, f64, f64)>,
}

struct Layout {
    doc: Document,
    page: Page,
    y: f64,
}

impl Layout {
    fn new_page(&mut self) {
        let page = std::mem::take(&mut self.page);
        self.doc.pages.push(page);
        self.y = PAGE_H - MARGIN;
    }

    fn finish(mut self) -> Document {
        let page = std::mem::take(&mut self.page);
        self.doc.pages.push(page);
        // QTextDocument::print numbers the pages, bottom right.
        let count = self.doc.pages.len();
        for (i, page) in self.doc.pages.iter_mut().enumerate() {
            let number = (i + 1).to_string();
            let w = pdf::text_width(&number, Font::Regular, BODY);
            page.text(
                PAGE_W - MARGIN - w,
                (12.0 * MM + MARGIN) / 2.0 - BODY / 2.0,
                &number,
                Font::Regular,
                BODY,
                (0, 0, 0),
            );
        }
        let _ = count;
        self.doc
    }
}

/// Writes the run sheet as a PDF at `now` (local time).
pub fn pdf_bytes(source: &RunSheetSource, now: chrono::NaiveDateTime) -> Vec<u8> {
    let lengths = source.lengths();
    let starts = run_sheet_rules::starts(
        &lengths,
        rundown_timing::parse_hard_out(&source.hard_out),
    );
    let name = source.name();
    let mut doc = Document::new(PAGE_W, PAGE_H);
    doc.title = format!("{name} - run sheet");
    doc.creator = "CasparCG Client".into();
    let mut layout = Layout {
        doc,
        page: Page::default(),
        y: PAGE_H - MARGIN,
    };
    let width = PAGE_W - 2.0 * MARGIN;
    let black = (0, 0, 0);

    // The name and the summary.
    for line in pdf::wrap(&[(name.clone(), Font::Bold)], TITLE, width) {
        layout.y -= TITLE * LEADING;
        for (x, text, font) in line {
            layout
                .page
                .text(MARGIN + x, layout.y + TITLE * 0.25, &text, font, TITLE, black);
        }
    }
    layout.y -= 2.0;
    layout.y -= BODY * 0.5;
    for line in pdf::wrap(&[(summary(source, now), Font::Regular)], BODY, width) {
        layout.y -= BODY * LEADING;
        for (x, text, font) in line {
            layout.page.text(
                MARGIN + x,
                layout.y + BODY * 0.25,
                &text,
                font,
                BODY,
                pdf::rgb("#555555"),
            );
        }
    }
    layout.y -= BODY;

    let widths = column_widths(source, &starts, width);
    let header: Vec<Cell> = HEADERS
        .iter()
        .zip(&widths)
        .map(|(h, w)| Cell {
            lines: pdf::wrap(&[(h.to_string(), Font::Bold)], BODY, w - 2.0 * PAD),
            picture: None,
        })
        .collect();
    draw_row(&mut layout, &widths, &header, Some(pdf::rgb("#e8e8e8")), black, true);

    for (i, row) in source.rows.iter().enumerate() {
        let color = if row.disabled { pdf::rgb("#999999") } else { black };
        let mut label = vec![(
            format!(
                "{}{}",
                "\u{a0}".repeat(4 * row.depth.max(0) as usize),
                row.label
            ),
            Font::Regular,
        )];
        if row.disabled {
            label.push((" (disabled)".into(), Font::Italic));
        }
        let texts: [Vec<(String, Font)>; 7] = [
            vec![((i + 1).to_string(), Font::Regular)],
            label,
            vec![(row.kind.clone(), Font::Regular)],
            vec![(row.location.clone(), Font::Regular)],
            vec![(
                if row.length >= 0.0 {
                    rundown_timing::format_length(row.length)
                } else {
                    String::new()
                },
                Font::Regular,
            )],
            vec![(starts.get(i).cloned().unwrap_or_default(), Font::Regular)],
            vec![(row.note.clone(), Font::Regular)],
        ];
        let mut cells: Vec<Cell> = texts
            .iter()
            .zip(&widths)
            .map(|(runs, w)| Cell {
                lines: pdf::wrap(runs, BODY, w - 2.0 * PAD),
                picture: None,
            })
            .collect();
        // The picture, at most 160 x 90 (Qt::KeepAspectRatio) at 96 dpi,
        // and no wider than its column.
        let picture = decode_picture(&row.picture).map(|image| {
            let fitted = image.resize(160, 90, image::imageops::FilterType::Triangle);
            let rgba = fitted.to_rgba8();
            let mut rgb = Vec::with_capacity((rgba.width() * rgba.height() * 3) as usize);
            for p in rgba.pixels() {
                let a = p[3] as u32;
                for c in 0..3 {
                    rgb.push(((p[c] as u32 * a + 255 * (255 - a)) / 255) as u8);
                }
            }
            let (pw, ph) = (rgba.width(), rgba.height());
            let index = layout.doc.add_picture(Picture {
                width: pw,
                height: ph,
                rgb,
            });
            let mut w = pw as f64 * 0.75;
            let mut h = ph as f64 * 0.75;
            let room = widths[7] - 2.0 * PAD;
            if w > room {
                h *= room / w;
                w = room;
            }
            (index, w, h)
        });
        cells.push(Cell {
            lines: Vec::new(),
            picture,
        });
        draw_row(&mut layout, &widths, &cells, None, color, false);
    }

    layout.finish().to_bytes()
}

/// The columns' share of `width`, widened as Qt widens a table column to its
/// longest word, taking the room from the columns that have some to spare.
fn column_widths(source: &RunSheetSource, starts: &[String], width: f64) -> Vec<f64> {
    let mut widths: Vec<f64> = COLUMNS.iter().map(|p| width * p / 100.0).collect();
    let longest = |text: &str, font: Font| {
        text.split([' ', '\n'])
            .map(|w| pdf::text_width(w, font, BODY))
            .fold(0.0, f64::max)
            + 2.0 * PAD
    };
    let mut need: Vec<f64> = HEADERS.iter().map(|h| longest(h, Font::Bold)).collect();
    for (i, row) in source.rows.iter().enumerate() {
        let length = if row.length >= 0.0 {
            rundown_timing::format_length(row.length)
        } else {
            String::new()
        };
        let texts = [
            (i + 1).to_string(),
            String::new(),
            row.kind.clone(),
            row.location.clone(),
            length,
            starts.get(i).cloned().unwrap_or_default(),
        ];
        for (c, text) in texts.iter().enumerate() {
            need[c] = need[c].max(longest(text, Font::Regular));
        }
    }
    let short: f64 = widths.iter().zip(&need).map(|(w, n)| (n - w).max(0.0)).sum();
    let spare: f64 = widths.iter().zip(&need).map(|(w, n)| (w - n).max(0.0)).sum();
    if short > 0.0 && spare > short {
        for (w, n) in widths.iter_mut().zip(&need) {
            if *n > *w {
                *w = *n;
            } else {
                *w -= (*w - n) * short / spare;
            }
        }
    }
    widths
}

fn cell_height(cell: &Cell) -> f64 {
    let text = cell.lines.len() as f64 * BODY * LEADING;
    let picture = cell.picture.map(|p| p.2).unwrap_or(0.0);
    text.max(picture).max(BODY * LEADING) + 2.0 * PAD
}

fn draw_row(
    layout: &mut Layout,
    widths: &[f64],
    cells: &[Cell],
    fill: Option<pdf::Rgb>,
    color: pdf::Rgb,
    centered: bool,
) {
    let height = cells.iter().map(cell_height).fold(0.0, f64::max);
    if layout.y - height < MARGIN && layout.y < PAGE_H - MARGIN - 1.0 {
        layout.new_page();
    }
    let top = layout.y;
    let bottom = top - height;
    let mut x = MARGIN;
    for (cell, w) in cells.iter().zip(widths) {
        if let Some(fill) = fill {
            layout.page.fill_rect(x, bottom, *w, height, fill);
        }
        layout
            .page
            .stroke_rect(x, bottom, *w, height, pdf::rgb("#bbbbbb"), 0.5);
        let mut y = top - PAD;
        for line in &cell.lines {
            y -= BODY * LEADING;
            let line_width = line
                .last()
                .map(|(lx, t, f)| lx + pdf::text_width(t, *f, BODY))
                .unwrap_or(0.0);
            let shift = if centered {
                (w - 2.0 * PAD - line_width) / 2.0
            } else {
                0.0
            };
            for (lx, text, font) in line {
                layout.page.text(
                    x + PAD + shift + lx,
                    y + BODY * 0.25,
                    text,
                    *font,
                    BODY,
                    color,
                );
            }
        }
        if let Some((index, pw, ph)) = cell.picture {
            layout.page.picture(index, x + PAD, top - PAD - ph, pw, ph);
        }
        x += w;
    }
    layout.y = bottom;
}

/// File > Export Run Sheet: writes the PDF to `path`.
pub fn export_pdf(source: Option<&RunSheetSource>, path: &std::path::Path) -> Result<(), String> {
    let Some(source) = source else {
        return Err("There is no rundown open.".into());
    };
    let bytes = pdf_bytes(source, chrono::Local::now().naive_local());
    let written = std::fs::write(path, bytes).is_ok()
        && std::fs::metadata(path).map(|m| m.is_file() && m.len() > 0).unwrap_or(false);
    if !written {
        return Err(format!(
            "{} could not be written.",
            qtcompat_path(path)
        ));
    }
    Ok(())
}

fn qtcompat_path(path: &std::path::Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at() -> chrono::NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 12, 4)
            .unwrap()
            .and_hms_opt(19, 5, 0)
            .unwrap()
    }

    // A 1x1 red PNG.
    const RED: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==";

    fn source() -> RunSheetSource {
        RunSheetSource {
            path: "C:/Shows/Late <show>.xml".into(),
            hard_out: String::new(),
            rows: vec![
                Row {
                    label: "Open & titles".into(),
                    kind: "MOVIE".into(),
                    location: Row::location_of("Main", 1, 10),
                    note: "Cue \"go\"\nthen wait".into(),
                    picture: RED.into(),
                    length: 75.0,
                    ..Default::default()
                },
                Row {
                    depth: 1,
                    label: "Lower third".into(),
                    kind: "TEMPLATE".into(),
                    disabled: true,
                    ..Default::default()
                },
            ],
        }
    }

    #[test]
    fn html_is_the_originals() {
        let html = html(&source(), at());
        assert_eq!(
            html,
            concat!(
                "<html><body style=\"font-family: 'Segoe UI', Arial, sans-serif; font-size: 9pt;\">",
                "<h2 style=\"margin-bottom: 2px;\">Late &lt;show&gt;</h2>",
                "<p style=\"color: #555;\">Run sheet, Fri 4 Dec 2026, 19:05. Running time 1:15. Start times are from the top.</p>",
                "<table width=\"100%\" cellspacing=\"0\" cellpadding=\"4\" border=\"1\" style=\"border-collapse: collapse; border-color: #bbb;\">",
                "<tr style=\"background-color: #e8e8e8;\"><th width=\"4%\">#</th><th width=\"22%\">Item</th><th width=\"8%\">Type</th>",
                "<th width=\"12%\">Server ch-layer</th><th width=\"7%\">Length</th><th width=\"8%\">Starts</th>",
                "<th width=\"25%\">Note</th><th width=\"14%\">Picture</th></tr>",
                "<tr><td>1</td><td>Open &amp; titles</td><td>MOVIE</td><td>Main 1-10</td><td>1:15</td><td>+0:00</td><td>Cue &quot;go&quot;<br/>then wait</td><td><img src=\"runsheet-0\"/></td></tr>",
                "<tr style=\"color: #999;\"><td>2</td><td>&nbsp;&nbsp;&nbsp;&nbsp;Lower third <i>(disabled)</i></td><td>TEMPLATE</td><td></td><td></td><td></td><td></td><td></td></tr>",
                "</table></body></html>"
            )
        );
    }

    #[test]
    fn hard_out_summary() {
        let mut s = source();
        s.hard_out = "19:30:00".into();
        let text = summary(&s, at());
        assert!(text.ends_with(" Hard out 19:30:00; start times are back-timed to it."), "{text}");
    }

    #[test]
    fn pdf_has_the_picture_and_the_title() {
        let bytes = pdf_bytes(&source(), at());
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("/Subtype /Image /Width 90 /Height 90"));
        assert!(text.contains("/Creator <FEFF"));
        assert_eq!(text.matches("/Type /Page ").count(), 1);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sheet.pdf");
        export_pdf(Some(&source()), &path).unwrap();
        assert!(std::fs::metadata(&path).unwrap().len() > 0);
        assert_eq!(
            export_pdf(None, &path).unwrap_err(),
            "There is no rundown open."
        );
    }

    #[test]
    fn many_rows_take_more_pages() {
        let mut s = source();
        s.rows = (0..120)
            .map(|i| Row {
                label: format!("Item {i}"),
                length: 10.0,
                ..Default::default()
            })
            .collect();
        let bytes = pdf_bytes(&s, at());
        let pages = String::from_utf8_lossy(&bytes).matches("/Type /Page ").count();
        assert!(pages >= 3, "{pages}");
    }
}
