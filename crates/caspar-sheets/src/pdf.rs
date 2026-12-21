//! A small PDF writer for the run sheet: pages of text in the core Helvetica
//! fonts (WinAnsi), filled and stroked rectangles, and RGB pictures. The
//! original printed a `QTextDocument` through `QPdfWriter`; this draws the
//! same table itself (see DIFFERENCES.md). Characters WinAnsi lacks are
//! drawn with a system TrueType face that has them, embedded as a subset
//! (`pdf_font`), as `QPdfWriter` embeds the fonts it falls back to.

use crate::pdf_font::{self, Face};
use crate::pdf_metrics::{HELVETICA, HELVETICA_BOLD};
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::Arc;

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

/// The face and glyph that draw `c` when WinAnsi cannot hold it, if a
/// system font has it; otherwise it prints as `?`.
fn fallback(c: char) -> Option<(Arc<Face>, u16)> {
    if c == '?' || win_ansi(c) != b'?' {
        return None;
    }
    pdf_font::fallbacks().lock().ok()?.find(c)
}

/// The width of `text` in points.
pub fn text_width(text: &str, font: Font, size: f64) -> f64 {
    let table = match font {
        Font::Bold => &HELVETICA_BOLD,
        _ => &HELVETICA,
    };
    let units: f64 = text
        .chars()
        .map(|c| {
            if let Some((face, glyph)) = fallback(c) {
                return face.width(glyph);
            }
            let b = win_ansi(c);
            if b < 32 {
                0.0
            } else {
                f64::from(table[(b - 32) as usize])
            }
        })
        .sum();
    units * size / 1000.0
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
    /// Fallback faces this page draws with (resource `/G<i>`), and the
    /// glyphs used with the character each stands for.
    faces: Vec<(Arc<Face>, BTreeMap<u16, char>)>,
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
        // Runs of WinAnsi text (`None`) and of one fallback face's glyphs.
        let mut runs: Vec<(Option<usize>, String)> = Vec::new();
        for c in text.chars() {
            let (face, piece) = match fallback(c) {
                Some((face, glyph)) => {
                    let i = match self.faces.iter().position(|(f, _)| Arc::ptr_eq(f, &face)) {
                        Some(i) => i,
                        None => {
                            self.faces.push((face, BTreeMap::new()));
                            self.faces.len() - 1
                        }
                    };
                    self.faces[i].1.insert(glyph, c);
                    (Some(i), format!("{glyph:04X}"))
                }
                None => (None, escape(win_ansi(c))),
            };
            match runs.last_mut() {
                Some((f, s)) if *f == face => s.push_str(&piece),
                _ => runs.push((face, piece)),
            }
        }
        if runs.iter().all(|(f, _)| f.is_none()) {
            let escaped: String = runs.into_iter().map(|(_, s)| s).collect();
            let _ = writeln!(
                self.content,
                "BT {} rg /{} {} Tf {} {} Td ({escaped}) Tj ET",
                color_ops(color),
                font.resource(),
                n(size),
                n(x),
                n(y)
            );
            return;
        }
        let _ = write!(
            self.content,
            "BT {} rg {} {} Td",
            color_ops(color),
            n(x),
            n(y)
        );
        for (face, s) in runs {
            match face {
                Some(i) => {
                    let _ = write!(self.content, " /G{i} {} Tf <{s}> Tj", n(size));
                }
                None => {
                    let _ = write!(
                        self.content,
                        " /{} {} Tf ({s}) Tj",
                        font.resource(),
                        n(size)
                    );
                }
            }
        }
        self.content.push_str(" ET\n");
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

/// A WinAnsi byte inside a PDF literal string.
fn escape(b: u8) -> String {
    match b {
        b'(' => "\\(".into(),
        b')' => "\\)".into(),
        b'\\' => "\\\\".into(),
        b if b >= 0x80 => format!("\\{b:03o}"),
        b => (b as char).to_string(),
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
        // one, then per page two (page, content), then per fallback face
        // five (Type0 font, CID font, descriptor, font file, ToUnicode).
        let mut objects: Vec<Vec<u8>> = Vec::new();
        let picture_base = 7;
        let page_base = picture_base + self.pictures.len();
        let face_base = page_base + 2 * self.pages.len();
        let mut faces: Vec<(Arc<Face>, BTreeMap<u16, char>)> = Vec::new();
        for page in &self.pages {
            for (face, glyphs) in &page.faces {
                match faces.iter_mut().find(|(f, _)| Arc::ptr_eq(f, face)) {
                    Some((_, all)) => all.extend(glyphs),
                    None => faces.push((face.clone(), glyphs.clone())),
                }
            }
        }
        let face_object = |face: &Arc<Face>| {
            let i = faces
                .iter()
                .position(|(f, _)| Arc::ptr_eq(f, face))
                .unwrap_or(0);
            face_base + 5 * i
        };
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
            let fallback_fonts: String = page
                .faces
                .iter()
                .enumerate()
                .map(|(g, (face, _))| format!(" /G{g} {} 0 R", face_object(face)))
                .collect();
            objects.push(
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 4 0 R /F2 5 0 R /F3 6 0 R{fallback_fonts} >> /XObject << {xobjects}>> >> /Contents {} 0 R >>",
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
        for (i, (face, glyphs)) in faces.iter().enumerate() {
            objects.extend(embedded_font(face, glyphs, i, face_base + 5 * i));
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

/// The five objects of fallback face `index`, the first numbered `first`:
/// a Type0 font with Identity-H glyph ids, its TrueType CID font, the
/// descriptor, the subset font file and a ToUnicode map so the text can be
/// copied and searched.
fn embedded_font(
    face: &Face,
    glyphs: &BTreeMap<u16, char>,
    index: usize,
    first: usize,
) -> Vec<Vec<u8>> {
    // A subset's name starts with six capitals and `+`.
    let mut tag = String::new();
    let mut k = index;
    for _ in 0..6 {
        tag.insert(0, char::from(b'A' + (k % 26) as u8));
        k /= 26;
    }
    let name = format!("{tag}+{}", face.name);
    let scale = |v: i16| n(f64::from(v) * 1000.0 / f64::from(face.units_per_em));
    let widths: String = glyphs
        .keys()
        .map(|&g| format!("{g} [{}]", n(face.width(g))))
        .collect::<Vec<_>>()
        .join(" ");
    let used = glyphs.keys().copied().collect();
    let file = face.subset(&used);
    let data = deflate(&file);
    let mut font_file = format!(
        "<< /Length1 {} /Filter /FlateDecode /Length {} >>\nstream\n",
        file.len(),
        data.len()
    )
    .into_bytes();
    font_file.extend_from_slice(&data);
    font_file.extend_from_slice(b"\nendstream");
    let mut cmap = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let pairs: Vec<(&u16, &char)> = glyphs.iter().collect();
    for chunk in pairs.chunks(100) {
        let _ = writeln!(cmap, "{} beginbfchar", chunk.len());
        for (g, c) in chunk {
            let mut units = [0u16; 2];
            let hex: String = c
                .encode_utf16(&mut units)
                .iter()
                .map(|u| format!("{u:04X}"))
                .collect();
            let _ = writeln!(cmap, "<{g:04X}> <{hex}>");
        }
        cmap.push_str("endbfchar\n");
    }
    cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend");
    let cmap_data = deflate(cmap.as_bytes());
    let mut to_unicode = format!(
        "<< /Filter /FlateDecode /Length {} >>\nstream\n",
        cmap_data.len()
    )
    .into_bytes();
    to_unicode.extend_from_slice(&cmap_data);
    to_unicode.extend_from_slice(b"\nendstream");
    vec![
        format!(
            "<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /DescendantFonts [{} 0 R] /ToUnicode {} 0 R >>",
            first + 1,
            first + 4
        )
        .into_bytes(),
        format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {} 0 R /CIDToGIDMap /Identity /DW 1000 /W [{widths}] >>",
            first + 2
        )
        .into_bytes(),
        format!(
            "<< /Type /FontDescriptor /FontName /{name} /Flags 4 /FontBBox [{} {} {} {}] /ItalicAngle 0 /Ascent {} /Descent {} /CapHeight {} /StemV 80 /FontFile2 {} 0 R >>",
            scale(face.bbox[0]),
            scale(face.bbox[1]),
            scale(face.bbox[2]),
            scale(face.bbox[3]),
            scale(face.ascent),
            scale(face.descent),
            scale(face.ascent),
            first + 3
        )
        .into_bytes(),
        font_file,
        to_unicode.to_vec(),
    ]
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
        // WinAnsi text embeds no font.
        assert!(!text.contains("/Type0"));
        assert!(!text.contains("/G0"));
    }

    fn one_line(text: &str) -> Vec<u8> {
        let mut doc = Document::new(842.0, 595.0);
        let mut page = Page::default();
        page.text(10.0, 300.0, text, Font::Regular, 12.0, (0, 0, 0));
        doc.pages.push(page);
        doc.to_bytes()
    }

    /// What poppler reads back, when it is installed.
    fn pdftotext(bytes: &[u8]) -> Option<String> {
        let dir = tempfile::tempdir().ok()?;
        let path = dir.path().join("t.pdf");
        std::fs::write(&path, bytes).ok()?;
        // Xpdf's (in Git for Windows) writes Latin-1 when not told.
        let out = std::process::Command::new("pdftotext")
            .args(["-enc", "UTF-8"])
            .arg(&path)
            .arg("-")
            .output()
            .ok()?;
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    // difference: sheets/run-sheet-pdf
    #[test]
    fn text_outside_win_ansi_is_drawn_with_an_embedded_font() {
        let text = "Ωmega Жук (é)";
        // Greek and Cyrillic take Open Sans's widths, not a `?`'s.
        let omega = text_width("Ω", Font::Regular, 1000.0);
        assert!(omega > 0.0 && omega != text_width("?", Font::Regular, 1000.0));
        let bytes = one_line(text);
        let pdf = String::from_utf8_lossy(&bytes);
        assert!(pdf.contains("/Subtype /Type0"), "{pdf}");
        assert!(pdf.contains("/Subtype /CIDFontType2"));
        assert!(pdf.contains("/BaseFont /AAAAAA+OpenSans"));
        assert!(pdf.contains("/FontFile2 "));
        assert!(pdf.contains("/G0 9 0 R"), "page names the font");
        if let Some(read) = pdftotext(&bytes) {
            assert_eq!(read, text);
        }
    }

    #[test]
    fn cjk_is_drawn_when_the_system_has_a_font_for_it() {
        let text = "中文 テスト 한국";
        if text
            .chars()
            .filter(|c| *c != ' ')
            .any(|c| fallback(c).is_none())
        {
            eprintln!("no CJK TrueType font on this machine; skipped");
            return;
        }
        let bytes = one_line(text);
        let pdf = String::from_utf8_lossy(&bytes);
        assert!(pdf.contains("/Subtype /Type0"));
        if let Some(read) = pdftotext(&bytes) {
            assert_eq!(read, text);
        }
    }
}
