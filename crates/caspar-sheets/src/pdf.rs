//! A small PDF writer for the run sheet: pages of text in the core Helvetica
//! fonts (WinAnsi), filled and stroked rectangles, and RGB pictures. The
//! original printed a `QTextDocument` through `QPdfWriter`; this draws the
//! same table itself (see DIFFERENCES.md).

use crate::pdf_metrics::{HELVETICA, HELVETICA_BOLD};
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::fmt::Write as _;
use std::io::Write as _;

/// The fonts a page can use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font {
    /// Helvetica.
    Regular,
    /// Helvetica Bold.
    Bold,
    /// Helvetica Oblique.
    Italic,
}

impl Font {
    fn resource(self) -> &'static str {
        match self {
            Font::Regular => "F1",
            Font::Bold => "F2",
            Font::Italic => "F3",
        }
    }
}

/// An RGB colour, 0-255 each.
pub type Rgb = (u8, u8, u8);

/// `#rrggbb`.
pub fn rgb(hex: &str) -> Rgb {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    ((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// A character in WinAnsi; anything it cannot hold is `?`.
pub fn win_ansi(c: char) -> u8 {
    let code = c as u32;
    match code {
        0x20..=0x7e | 0xa0..=0xff => code as u8,
        0x20ac => 0x80,
        0x201a => 0x82,
        0x0192 => 0x83,
        0x201e => 0x84,
        0x2026 => 0x85,
        0x2020 => 0x86,
        0x2021 => 0x87,
        0x02c6 => 0x88,
        0x2030 => 0x89,
        0x0160 => 0x8a,
        0x2039 => 0x8b,
        0x0152 => 0x8c,
        0x017d => 0x8e,
        0x2018 => 0x91,
        0x2019 => 0x92,
        0x201c => 0x93,
        0x201d => 0x94,
        0x2022 => 0x95,
        0x2013 => 0x96,
        0x2014 => 0x97,
        0x02dc => 0x98,
        0x2122 => 0x99,
        0x0161 => 0x9a,
        0x203a => 0x9b,
        0x0153 => 0x9c,
        0x017e => 0x9e,
        0x0178 => 0x9f,
        0x09 => b' ',
        _ => b'?',
    }
}

/// The width of `text` in points.
pub fn text_width(text: &str, font: Font, size: f64) -> f64 {
    let table = match font {
        Font::Bold => &HELVETICA_BOLD,
        _ => &HELVETICA,
    };
    let units: u32 = text
        .chars()
        .map(|c| {
            let b = win_ansi(c);
            if b < 32 {
                0
            } else {
                table[(b - 32) as usize] as u32
            }
        })
        .sum();
    units as f64 * size / 1000.0
}

/// A picture, RGB8 rows top to bottom.
#[derive(Debug, Clone)]
pub struct Picture {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// The pixels, 3 bytes each.
    pub rgb: Vec<u8>,
}

/// One page's drawing, in points from the bottom left.
#[derive(Debug, Default)]
pub struct Page {
    content: String,
    pictures: Vec<usize>,
}

impl Page {
    /// Fills a rectangle.
    pub fn fill_rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: Rgb) {
        let _ = writeln!(
            self.content,
            "{} rg {} {} {} {} re f",
            color_ops(color),
            n(x),
            n(y),
            n(w),
            n(h)
        );
    }

    /// Outlines a rectangle with a `line` wide stroke.
    pub fn stroke_rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: Rgb, line: f64) {
        let _ = writeln!(
            self.content,
            "{} RG {} w {} {} {} {} re S",
            color_ops(color),
            n(line),
            n(x),
            n(y),
            n(w),
            n(h)
        );
    }

    /// Text with its baseline at `y`.
    pub fn text(&mut self, x: f64, y: f64, text: &str, font: Font, size: f64, color: Rgb) {
        let mut escaped = String::new();
        for c in text.chars() {
            match win_ansi(c) {
                b'(' => escaped.push_str("\\("),
                b')' => escaped.push_str("\\)"),
                b'\\' => escaped.push_str("\\\\"),
                b if b >= 0x80 => {
                    let _ = write!(escaped, "\\{b:03o}");
                }
                b => escaped.push(b as char),
            }
        }
        let _ = writeln!(
            self.content,
            "BT {} rg /{} {} Tf {} {} Td ({escaped}) Tj ET",
            color_ops(color),
            font.resource(),
            n(size),
            n(x),
            n(y)
        );
    }

    /// Picture `index` (from [`Document::add_picture`]) in the given box.
    pub fn picture(&mut self, index: usize, x: f64, y: f64, w: f64, h: f64) {
        if !self.pictures.contains(&index) {
            self.pictures.push(index);
        }
        let _ = writeln!(
            self.content,
            "q {} 0 0 {} {} {} cm /Im{index} Do Q",
            n(w),
            n(h),
            n(x),
            n(y)
        );
    }
}

fn color_ops(c: Rgb) -> String {
    format!(
        "{} {} {}",
        n(c.0 as f64 / 255.0),
        n(c.1 as f64 / 255.0),
        n(c.2 as f64 / 255.0)
    )
}

/// A number as PDF writes it: up to three decimals, no trailing zeros.
fn n(v: f64) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() {
        "0".into()
    } else {
        s.to_string()
    }
}

/// A PDF being built.
#[derive(Debug)]
pub struct Document {
    /// Page width in points.
    pub width: f64,
    /// Page height in points.
    pub height: f64,
    /// The document title.
    pub title: String,
    /// The creating application.
    pub creator: String,
    /// The pages.
    pub pages: Vec<Page>,
    pictures: Vec<Picture>,
}

impl Document {
    /// An empty document with `width` by `height` point pages.
    pub fn new(width: f64, height: f64) -> Self {
        Self {
            width,
            height,
            title: String::new(),
            creator: String::new(),
            pages: Vec::new(),
            pictures: Vec::new(),
        }
    }

    /// Adds a picture and returns its index, for pages to draw.
    pub fn add_picture(&mut self, picture: Picture) -> usize {
        self.pictures.push(picture);
        self.pictures.len() - 1
    }

    /// The file.
    pub fn to_bytes(&self) -> Vec<u8> {
        // Objects: 1 catalog, 2 pages, 3 info, 4-6 fonts, then per picture
        // one, then per page two (page, content).
        let mut objects: Vec<Vec<u8>> = Vec::new();
        let picture_base = 7;
        let page_base = picture_base + self.pictures.len();
        let kids: Vec<String> = (0..self.pages.len())
            .map(|i| format!("{} 0 R", page_base + i * 2))
            .collect();

        objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
        objects.push(
            format!(
                "<< /Type /Pages /Kids [{}] /Count {} >>",
                kids.join(" "),
                self.pages.len()
            )
            .into_bytes(),
        );
        objects.push(
            format!(
                "<< /Title {} /Creator {} /Producer (caspar-sheets) >>",
                pdf_text_string(&self.title),
                pdf_text_string(&self.creator)
            )
            .into_bytes(),
        );
        for base in ["Helvetica", "Helvetica-Bold", "Helvetica-Oblique"] {
            objects.push(
                format!(
                    "<< /Type /Font /Subtype /Type1 /BaseFont /{base} /Encoding /WinAnsiEncoding >>"
                )
                .into_bytes(),
            );
        }
        for picture in &self.pictures {
            let data = deflate(&picture.rgb);
            let mut object = format!(
                "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
                picture.width,
                picture.height,
                data.len()
            )
            .into_bytes();
            object.extend_from_slice(&data);
            object.extend_from_slice(b"\nendstream");
            objects.push(object);
        }
        for (i, page) in self.pages.iter().enumerate() {
            let xobjects: String = page
                .pictures
                .iter()
                .map(|p| format!("/Im{p} {} 0 R ", picture_base + p))
                .collect();
            objects.push(
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 4 0 R /F2 5 0 R /F3 6 0 R >> /XObject << {xobjects}>> >> /Contents {} 0 R >>",
                    n(self.width),
                    n(self.height),
                    page_base + i * 2 + 1
                )
                .into_bytes(),
            );
            let data = deflate(page.content.as_bytes());
            let mut object = format!(
                "<< /Filter /FlateDecode /Length {} >>\nstream\n",
                data.len()
            )
            .into_bytes();
            object.extend_from_slice(&data);
            object.extend_from_slice(b"\nendstream");
            objects.push(object);
        }

        let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
        let mut offsets = Vec::new();
        for (i, object) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            out.extend_from_slice(object);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len();
        let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
        for offset in offsets {
            let _ = writeln!(table, "{offset:010} 00000 n ");
        }
        let _ = write!(
            table,
            "trailer\n<< /Size {} /Root 1 0 R /Info 3 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        );
        out.extend_from_slice(table.as_bytes());
        out
    }
}

/// A text string: UTF-16BE with a byte order mark, so any title survives.
fn pdf_text_string(text: &str) -> String {
    let mut s = String::from("<FEFF");
    for unit in text.encode_utf16() {
        let _ = write!(s, "{unit:04X}");
    }
    s.push('>');
    s
}

fn deflate(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    let _ = encoder.write_all(bytes);
    encoder.finish().unwrap_or_default()
}

/// Words of runs laid into lines no wider than `width`: each line is a list
/// of (x offset, text, font). A word wider than a line is broken by
/// character. `\n` in a run starts a new line.
pub fn wrap(runs: &[(String, Font)], size: f64, width: f64) -> Vec<Vec<(f64, String, Font)>> {
    let mut lines: Vec<Vec<(f64, String, Font)>> = vec![Vec::new()];
    let mut x = 0.0;
    let space = |font| text_width(" ", font, size);
    for (text, font) in runs {
        let font = *font;
        for (pi, paragraph) in text.split('\n').enumerate() {
            if pi > 0 {
                lines.push(Vec::new());
                x = 0.0;
            }
            for (wi, word) in paragraph.split(' ').enumerate() {
                // A space before every word but a run's first; a run that
                // starts with a space gets it from its empty first word.
                if wi > 0 && x > 0.0 {
                    x += space(font);
                }
                if word.is_empty() {
                    continue;
                }
                let mut word = word.to_string();
                loop {
                    let w = text_width(&word, font, size);
                    if x > 0.0 && x + w > width {
                        lines.push(Vec::new());
                        x = 0.0;
                    }
                    if w <= width || word.chars().count() <= 1 {
                        lines.last_mut().unwrap().push((x, word.clone(), font));
                        x += w;
                        break;
                    }
                    // Break the word where it stops fitting.
                    let mut cut = 0;
                    let mut acc = 0.0;
                    for (i, c) in word.char_indices() {
                        let cw = text_width(&c.to_string(), font, size);
                        if acc + cw > width && i > 0 {
                            break;
                        }
                        acc += cw;
                        cut = i + c.len_utf8();
                    }
                    let rest = word.split_off(cut);
                    lines.last_mut().unwrap().push((0.0, word, font));
                    lines.push(Vec::new());
                    x = 0.0;
                    word = rest;
                }
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_and_wrapping() {
        assert_eq!(text_width("a", Font::Regular, 1000.0), 556.0);
        assert_eq!(text_width("W", Font::Bold, 10.0), 9.44);
        let lines = wrap(&[("aa aa aa".into(), Font::Regular)], 10.0, 26.0);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].len(), 2);
        let lines = wrap(&[("x\ny".into(), Font::Regular)], 10.0, 100.0);
        assert_eq!(lines.len(), 2);
        let lines = wrap(&[("aaaaaaaaaa".into(), Font::Regular)], 10.0, 12.0);
        assert_eq!(lines.len(), 5);
    }

    // difference: sheets/run-sheet-pdf
    #[test]
    fn document_is_well_formed() {
        let mut doc = Document::new(842.0, 595.0);
        doc.title = "Évening - run sheet".into();
        let mut page = Page::default();
        page.text(10.0, 10.0, "(a) é €", Font::Regular, 9.0, (0, 0, 0));
        doc.pages.push(page);
        let bytes = doc.to_bytes();
        assert!(bytes.starts_with(b"%PDF-1.4"));
        assert!(bytes.ends_with(b"%%EOF\n"));
        let text = String::from_utf8_lossy(&bytes);
        let xref: usize = text
            .rsplit("startxref\n")
            .next()
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(bytes[xref..].starts_with(b"xref"));
    }
}
