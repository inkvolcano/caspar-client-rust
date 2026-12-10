//! CHANGES.html as the original's What's New `QTextBrowser` lays it out.
//!
//! The original calls `QTextBrowser::setHtml` on the change list, whose
//! `<style>` block Qt's rich text engine follows only in part. This module
//! parses the tags the change list uses (`h1`-`h3`, `p`, `ul`/`li` two deep,
//! `div class="toc"`, `pre`, `hr`, `table`, `b`, `i`, `code`, `a`, `br`) and
//! lays them out with what Qt 6 made of that style sheet, read off the C++
//! dialog's own `QTextDocument` (`tests/visual/whats-new`, `VISUAL_DUMP=1`):
//!
//! - the document margin is 4 px; every line advances 150 % of its own
//!   height (`line-height: 1.5`), the last one too, with the text at the top;
//! - block margins collapse to the larger of the two (the first block's top
//!   margin is dropped): `h1` 18/12, `h2` 28/12, `h3` 16/6, `p` 6/6, a list
//!   item 0/3 (the list's first 4 above, its last 8 below), `hr` 24/24, a
//!   table 8/8, `pre` 12 above its first line and below its last;
//! - sizes: body 14 px, `h1` 24 px, `h2` 18 px, `h3` 14 px (bold), the
//!   contents' `b` 15 px, `code` 13 px monospace on `#3a3a3a`;
//! - a list level indents 40 px with a disc before the text; the contents
//!   box is one block (its `<br>`s are line breaks) on `#353535`, its
//!   `padding`, `border-radius` and `display: block` ignored; `h1`/`h2`
//!   `border-bottom` is not drawn; an `hr` is a 1 px line;
//! - links are `#6cb4ee` and underlined, except in the contents
//!   (`.toc a { text-decoration: none }`);
//! - tables: 100 % wide, cells padded 5/10 px, 1 px `#555` borders, header
//!   cells bold `#e0e0e0` on `#3a3a3a`;
//! - `pre` lines do not wrap: a long one makes the browser scroll sideways.
//!
//! Text is drawn in Open Sans where the original asks for "Segoe UI",
//! Arial (DIFFERENCES.md: `panel-settings/what-s-new-renders-release-notes`).

use std::collections::HashMap;

use egui::text::{LayoutJob, TextFormat};
use egui::{Align, Color32, FontFamily, FontId, Galley, Pos2, Rect, Stroke, Ui, Vec2};
use std::sync::Arc;

/// `body { background }`: the browser's page.
pub const PAGE: Color32 = Color32::from_rgb(0x2d, 0x2d, 0x2d);
/// `body { color }`.
pub const TEXT: Color32 = Color32::from_rgb(0xdd, 0xdd, 0xdd);
/// `a { color }`.
pub const LINK: Color32 = Color32::from_rgb(0x6c, 0xb4, 0xee);
/// `code` and `th` backgrounds.
pub const CODE_BACK: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);
/// `.toc { background }`.
pub const TOC_BACK: Color32 = Color32::from_rgb(0x35, 0x35, 0x35);
/// `th, td { border }`.
pub const TABLE_BORDER: Color32 = Color32::from_rgb(0x55, 0x55, 0x55);
/// The colour Qt draws an `hr` in (the palette's shadow, as measured).
pub const RULE: Color32 = Color32::from_rgb(0x13, 0x13, 0x13);
/// `QTextDocument::documentMargin`.
pub const DOCUMENT_MARGIN: f32 = 4.0;
/// `line-height: 1.5`.
pub const LINE_HEIGHT: f32 = 1.5;
/// A list level's indent (`QTextListFormat`'s 40 px per level).
pub const LIST_INDENT: f32 = 40.0;
/// `th, td { padding: 5px 10px }`.
pub const CELL_PADDING: Vec2 = Vec2::new(10.0, 5.0);
/// What Qt adds for each collapsed cell border.
pub const CELL_BORDER: f32 = 1.5;

/// How a run of text looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RunStyle {
    /// Pixel size.
    pub size: f32,
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// Monospace on [`CODE_BACK`] (`code`).
    pub code: bool,
    /// Text colour.
    pub color: Color32,
    /// Underlined (a link outside the contents).
    pub underline: bool,
}

/// A run of text with one style, and the link it is part of.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// The text, whitespace already collapsed.
    pub text: String,
    /// How it looks.
    pub style: RunStyle,
    /// The link's target.
    pub href: Option<String>,
}

/// One table cell.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    /// A `th`.
    pub header: bool,
    /// Its text.
    pub runs: Vec<Run>,
}

/// What a block is.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// Lines of text.
    Text {
        /// The runs; `\n` breaks a line.
        runs: Vec<Run>,
        /// Wraps at the page width (not a `pre` line).
        wrap: bool,
        /// List depth: 0 outside a list.
        list: u8,
        /// The block's background (the contents box).
        background: Option<Color32>,
    },
    /// An `hr`.
    Rule,
    /// A `table`.
    Table(Vec<Vec<Cell>>),
}

/// One `QTextBlock` (or a whole table) of the change list.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// What it is.
    pub kind: Kind,
    /// Its top margin.
    pub top: f32,
    /// Its bottom margin.
    pub bottom: f32,
    /// Its heading level (`h1`..`h3`), 0 when it is not a heading.
    pub heading: u8,
}

impl Block {
    /// The block's text on one line, for tests and the accessibility tree.
    pub fn text(&self) -> String {
        match &self.kind {
            Kind::Text { runs, .. } => runs.iter().map(|r| r.text.as_str()).collect(),
            Kind::Rule => String::new(),
            Kind::Table(rows) => rows
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|c| c.runs.iter().map(|r| r.text.as_str()).collect::<String>())
                        .collect::<Vec<_>>()
                        .join(" | ")
                })
                .collect::<Vec<_>>()
                .join("\n"),
        }
    }

    /// Every link in the block, in order.
    pub fn links(&self) -> Vec<&str> {
        let runs: Vec<&Run> = match &self.kind {
            Kind::Text { runs, .. } => runs.iter().collect(),
            Kind::Rule => Vec::new(),
            Kind::Table(rows) => rows.iter().flatten().flat_map(|c| c.runs.iter()).collect(),
        };
        let mut out: Vec<&str> = Vec::new();
        for run in runs {
            if let Some(href) = run.href.as_deref() {
                if out.last() != Some(&href) {
                    out.push(href);
                }
            }
        }
        out
    }
}

/// The parsed change list.
#[derive(Clone, Debug, Default)]
pub struct Document {
    /// The blocks, in order.
    pub blocks: Vec<Block>,
    /// `id`/`name` -> the block it marks.
    pub anchors: HashMap<String, usize>,
}

impl Document {
    /// The block an in-page link such as `#rust-client` goes to.
    pub fn target(&self, href: &str) -> Option<usize> {
        self.anchors.get(href.strip_prefix('#')?).copied()
    }

    /// One paragraph of plain text (`setPlainText`).
    pub fn plain(text: &str) -> Self {
        Document {
            blocks: vec![Block {
                kind: Kind::Text {
                    runs: vec![Run {
                        text: text.to_string(),
                        style: body(),
                        href: None,
                    }],
                    wrap: true,
                    list: 0,
                    background: None,
                },
                top: 0.0,
                bottom: 0.0,
                heading: 0,
            }],
            anchors: HashMap::new(),
        }
    }
}

fn body() -> RunStyle {
    RunStyle {
        size: 14.0,
        bold: false,
        italic: false,
        code: false,
        color: TEXT,
        underline: false,
    }
}

/// The value of attribute `name` in a tag's inside (`a href="x"`).
fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find(name).map(|i| i + from) {
        from = at + name.len();
        let before_ok = at > 0 && lower.as_bytes()[at - 1].is_ascii_whitespace();
        let rest = lower[from..].trim_start();
        if !before_ok || !rest.starts_with('=') {
            continue;
        }
        let value_at = tag.len() - rest.len() + 1;
        let value = tag[value_at..].trim_start();
        let (quote, body) = match value.chars().next() {
            Some(q @ ('"' | '\'')) => (Some(q), &value[1..]),
            _ => (None, value),
        };
        let end = match quote {
            Some(q) => body.find(q).unwrap_or(body.len()),
            None => body
                .find(|c: char| c.is_ascii_whitespace() || c == '/')
                .unwrap_or(body.len()),
        };
        return Some(decode_entities(&body[..end]));
    }
    None
}

/// HTML entities to text.
pub fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at..];
        let Some(end) = after.find(';').filter(|e| *e <= 10) else {
            out.push('&');
            rest = &after[1..];
            continue;
        };
        let entity = &after[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            "mdash" => Some('\u{2014}'),
            "ndash" => Some('\u{2013}'),
            "rarr" => Some('\u{2192}'),
            "larr" => Some('\u{2190}'),
            "middot" => Some('\u{b7}'),
            "hellip" => Some('\u{2026}'),
            "times" => Some('\u{d7}'),
            _ => entity
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &after[end + 1..];
            }
            None => {
                out.push('&');
                rest = &after[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// What the parser is filling.
#[derive(Default)]
struct Open {
    runs: Vec<Run>,
    top: f32,
    bottom: f32,
    heading: u8,
    toc: bool,
    pre: bool,
}

struct Parser {
    doc: Document,
    /// The text block being filled.
    open: Option<Open>,
    /// Ids waiting for the next block.
    ids: Vec<String>,
    bold: u32,
    italic: u32,
    code: u32,
    href: Option<String>,
    toc: bool,
    /// Open `ul`s: the index of each one's first block, once it has one.
    lists: Vec<Option<usize>>,
    /// The table being filled: rows, and whether a cell is open.
    table: Option<Vec<Vec<Cell>>>,
    cell: Option<Cell>,
    /// The last text ended in a space (collapsing).
    space: bool,
}

impl Parser {
    fn style(&self) -> RunStyle {
        let mut style = body();
        if let Some(open) = &self.open {
            match open.heading {
                1 => {
                    style.size = 24.0;
                    style.color = Color32::WHITE;
                }
                2 => {
                    style.size = 18.0;
                    style.color = Color32::from_rgb(0xe0, 0xe0, 0xe0);
                }
                3 => style.color = Color32::from_rgb(0xcc, 0xcc, 0xcc),
                _ => {}
            }
            if open.heading > 0 {
                style.bold = true;
            }
        }
        if let Some(cell) = &self.cell {
            if cell.header {
                style.bold = true;
                style.color = Color32::from_rgb(0xe0, 0xe0, 0xe0);
            }
        }
        if self.bold > 0 {
            style.bold = true;
            if self.toc {
                style.size = 15.0;
                style.color = Color32::WHITE;
            }
        }
        if self.italic > 0 {
            style.italic = true;
        }
        if self.code > 0 || self.open.as_ref().is_some_and(|o| o.pre) {
            style.code = true;
            style.size = 13.0;
        }
        if self.href.is_some() {
            style.color = LINK;
            style.underline = !self.toc;
        }
        style
    }

    fn start(&mut self, top: f32, bottom: f32, heading: u8) {
        self.finish();
        self.open = Some(Open {
            top,
            bottom,
            heading,
            toc: self.toc,
            ..Open::default()
        });
        self.space = false;
    }

    /// Ends the open text block, if it has any text.
    fn finish(&mut self) {
        let Some(mut open) = self.open.take() else {
            return;
        };
        if !open.pre {
            if let Some(last) = open.runs.last_mut() {
                // A `<br>` at the very end makes no empty line.
                let trimmed = last.text.trim_end_matches([' ', '\n']).len();
                last.text.truncate(trimmed);
            }
            open.runs.retain(|r| !r.text.is_empty());
            if open.runs.is_empty() {
                return;
            }
        }
        let index = self.doc.blocks.len();
        for id in self.ids.drain(..) {
            self.doc.anchors.entry(id).or_insert(index);
        }
        let list = self.lists.len() as u8;
        if let Some(first @ None) = self.lists.last_mut() {
            *first = Some(index);
        }
        self.doc.blocks.push(Block {
            kind: Kind::Text {
                runs: open.runs,
                wrap: !open.pre,
                list: if open.heading == 0 && !open.toc && !open.pre {
                    list
                } else {
                    0
                },
                background: open.toc.then_some(TOC_BACK),
            },
            top: open.top,
            bottom: open.bottom,
            heading: open.heading,
        });
    }

    fn push_text(&mut self, raw: &str) {
        let pre = self.open.as_ref().is_some_and(|o| o.pre);
        let text = decode_entities(raw);
        let style = self.style();
        let href = self.href.clone();
        if pre {
            // Each line of a `pre` is a block of its own.
            let mut lines = text.split('\n').peekable();
            while let Some(line) = lines.next() {
                self.append(line.to_string(), style, href.clone());
                if lines.peek().is_some() {
                    self.pre_line_break();
                }
            }
            return;
        }
        let mut collapsed = String::with_capacity(text.len());
        for c in text.chars() {
            if qtcompat::qchar::is_space(c) && c != '\u{a0}' {
                if !self.space {
                    collapsed.push(' ');
                    self.space = true;
                }
            } else {
                collapsed.push(c);
                self.space = false;
            }
        }
        if collapsed.is_empty() {
            return;
        }
        if let Some(cell) = self.cell.as_mut() {
            let text = if cell.runs.is_empty() {
                collapsed.trim_start().to_string()
            } else {
                collapsed
            };
            push_run(&mut cell.runs, text, style, href);
            return;
        }
        if self.open.is_none() {
            // Loose text (in a `ul` after its items, in the body): a paragraph.
            if collapsed.trim().is_empty() {
                return;
            }
            self.start(0.0, 0.0, 0);
        }
        self.append(collapsed, style, href);
    }

    fn append(&mut self, text: String, style: RunStyle, href: Option<String>) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        let text = if !open.pre && open.runs.iter().all(|r| r.text.is_empty()) {
            text.trim_start().to_string()
        } else {
            text
        };
        if text.is_empty() {
            return;
        }
        push_run(&mut open.runs, text, style, href);
    }

    fn pre_line_break(&mut self) {
        self.finish_pre();
        self.open = Some(Open {
            pre: true,
            ..Open::default()
        });
    }

    fn finish_pre(&mut self) {
        let Some(open) = self.open.take() else {
            return;
        };
        let index = self.doc.blocks.len();
        for id in self.ids.drain(..) {
            self.doc.anchors.entry(id).or_insert(index);
        }
        self.doc.blocks.push(Block {
            kind: Kind::Text {
                runs: open.runs,
                wrap: false,
                list: 0,
                background: None,
            },
            top: open.top,
            bottom: open.bottom,
            heading: 0,
        });
    }

    fn line_break(&mut self) {
        if self.open.is_some() {
            self.append("\n".into(), self.style(), None);
            self.space = true;
        } else if let Some(cell) = self.cell.as_mut() {
            push_run(&mut cell.runs, "\n".into(), body(), None);
        }
    }

    fn tag(&mut self, inside: &str) {
        let tag = inside.to_ascii_lowercase();
        let closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        if !closing {
            for attr in ["id", "name"] {
                if let Some(id) = attribute(inside, attr) {
                    self.ids.push(id);
                }
            }
        }
        match (name.as_str(), closing) {
            ("h1", false) => self.start(18.0, 12.0, 1),
            ("h2", false) => self.start(28.0, 12.0, 2),
            ("h3", false) => self.start(16.0, 6.0, 3),
            ("p", false) => self.start(6.0, 6.0, 0),
            ("h1" | "h2" | "h3" | "p" | "li", true) => self.finish(),
            ("li", false) => {
                // The list's first item has the list's own top margin.
                let first = self.lists.last().is_some_and(|f| f.is_none());
                self.start(if first { 4.0 } else { 0.0 }, 3.0, 0);
            }
            ("ul" | "ol", false) => {
                self.finish();
                self.lists.push(None);
            }
            ("ul" | "ol", true) => {
                self.finish();
                if let Some(Some(_)) = self.lists.pop() {
                    // The last item takes the list's bottom margin.
                    if let Some(last) = self.doc.blocks.last_mut() {
                        last.bottom = last.bottom.max(8.0);
                    }
                }
                // Text after a nested list goes on in a block of its own.
            }
            ("div", false) => {
                self.finish();
                if attribute(inside, "class")
                    .is_some_and(|c| c.split_whitespace().any(|c| c == "toc"))
                {
                    self.toc = true;
                    self.start(0.0, 20.0, 0);
                }
            }
            ("div", true) => {
                self.finish();
                self.toc = false;
            }
            ("br", _) => self.line_break(),
            ("hr", false) => {
                self.finish();
                let index = self.doc.blocks.len();
                for id in self.ids.drain(..) {
                    self.doc.anchors.entry(id).or_insert(index);
                }
                self.doc.blocks.push(Block {
                    kind: Kind::Rule,
                    top: 24.0,
                    bottom: 24.0,
                    heading: 0,
                });
            }
            ("pre", false) => {
                self.finish();
                self.open = Some(Open {
                    pre: true,
                    top: 12.0,
                    ..Open::default()
                });
            }
            ("pre", true) => {
                if let Some(open) = self.open.as_mut() {
                    open.bottom = 12.0;
                }
                self.finish_pre();
            }
            ("table", false) => {
                self.finish();
                self.table = Some(Vec::new());
            }
            ("table", true) => {
                self.cell_end();
                if let Some(rows) = self.table.take() {
                    let index = self.doc.blocks.len();
                    for id in self.ids.drain(..) {
                        self.doc.anchors.entry(id).or_insert(index);
                    }
                    self.doc.blocks.push(Block {
                        kind: Kind::Table(rows.into_iter().filter(|r| !r.is_empty()).collect()),
                        top: 8.0,
                        bottom: 8.0,
                        heading: 0,
                    });
                }
            }
            ("tr", false) => {
                self.cell_end();
                if let Some(rows) = self.table.as_mut() {
                    rows.push(Vec::new());
                }
            }
            ("th" | "td", false) => {
                self.cell_end();
                self.cell = Some(Cell {
                    header: name == "th",
                    runs: Vec::new(),
                });
                self.space = false;
            }
            ("th" | "td" | "tr", true) => self.cell_end(),
            ("b" | "strong", false) => self.bold += 1,
            ("b" | "strong", true) => self.bold = self.bold.saturating_sub(1),
            ("i" | "em", false) => self.italic += 1,
            ("i" | "em", true) => self.italic = self.italic.saturating_sub(1),
            ("code", false) => self.code += 1,
            ("code", true) => self.code = self.code.saturating_sub(1),
            ("a", false) => self.href = attribute(inside, "href"),
            ("a", true) => self.href = None,
            _ => {}
        }
    }

    fn cell_end(&mut self) {
        if let Some(mut cell) = self.cell.take() {
            if let Some(last) = cell.runs.last_mut() {
                let trimmed = last.text.trim_end().len();
                last.text.truncate(trimmed);
            }
            cell.runs.retain(|r| !r.text.is_empty());
            if let Some(row) = self.table.as_mut().and_then(|rows| rows.last_mut()) {
                row.push(cell);
            }
        }
    }
}

fn push_run(runs: &mut Vec<Run>, text: String, style: RunStyle, href: Option<String>) {
    match runs.last_mut() {
        Some(last) if last.style == style && last.href == href => last.text.push_str(&text),
        _ => runs.push(Run { text, style, href }),
    }
}

/// Parses CHANGES.html.
pub fn parse(html: &str) -> Document {
    let body = match (html.find("<body"), html.rfind("</body>")) {
        (Some(start), Some(end)) if start < end => {
            let open_end = html[start..]
                .find('>')
                .map(|i| start + i + 1)
                .unwrap_or(start);
            &html[open_end..end]
        }
        _ => html,
    };
    let mut parser = Parser {
        doc: Document::default(),
        open: None,
        ids: Vec::new(),
        bold: 0,
        italic: 0,
        code: 0,
        href: None,
        toc: false,
        lists: Vec::new(),
        table: None,
        cell: None,
        space: false,
    };
    let mut rest = body;
    while !rest.is_empty() {
        if let Some(stripped) = rest.strip_prefix('<') {
            let end = stripped.find('>').map(|i| i + 1).unwrap_or(stripped.len());
            let inside = stripped[..end.saturating_sub(1)].trim();
            rest = &stripped[end.min(stripped.len())..];
            // A newline straight after `<pre>` (or `<pre><code>`) is not text.
            let opens_pre = inside.eq_ignore_ascii_case("pre")
                || (inside.eq_ignore_ascii_case("code")
                    && parser
                        .open
                        .as_ref()
                        .is_some_and(|o| o.pre && o.runs.is_empty()));
            parser.tag(inside);
            if opens_pre {
                rest = rest.strip_prefix('\n').unwrap_or(rest);
            }
            continue;
        }
        let next = rest.find('<').unwrap_or(rest.len());
        let text = &rest[..next];
        // A pre's last newline (before `</code></pre>`) ends it, as in HTML.
        let text = if parser.open.as_ref().is_some_and(|o| o.pre)
            && rest[next..]
                .to_ascii_lowercase()
                .starts_with("</code></pre")
        {
            text.strip_suffix('\n').unwrap_or(text)
        } else {
            text
        };
        parser.push_text(text);
        rest = &rest[next..];
    }
    parser.finish();
    let last = parser.doc.blocks.len().saturating_sub(1);
    for id in parser.ids.drain(..) {
        parser.doc.anchors.entry(id).or_insert(last);
    }
    parser.doc
}

// ── Layout ────────────────────────────────────────────────────

/// Named font families the window registers (`caspar_ui::theme::fonts`);
/// without them (a bare context in a test) the default ones are used.
fn family(ui: &Ui, style: &RunStyle) -> FontFamily {
    if style.code {
        return FontFamily::Monospace;
    }
    let name = match (style.bold, style.italic) {
        (true, true) => "OpenSans-BoldItalic",
        (true, false) => "OpenSans-Bold",
        (false, true) => "OpenSans-Italic",
        (false, false) => "OpenSans-Regular",
    };
    let family = FontFamily::Name(name.into());
    if ui.fonts(|f| f.definitions().families.contains_key(&family)) {
        family
    } else {
        FontFamily::Proportional
    }
}

fn format(ui: &Ui, style: &RunStyle) -> TextFormat {
    let font_id = FontId::new(style.size, family(ui, style));
    TextFormat {
        font_id,
        color: style.color,
        background: if style.code {
            CODE_BACK
        } else {
            Color32::TRANSPARENT
        },
        italics: style.italic && !matches!(family(ui, style), FontFamily::Name(_)),
        underline: if style.underline {
            Stroke::new(1.0, style.color)
        } else {
            Stroke::NONE
        },
        ..TextFormat::default()
    }
}

/// The runs as one job, wrapped at `width` (or not).
pub fn job(ui: &Ui, runs: &[Run], width: Option<f32>) -> LayoutJob {
    let mut job = LayoutJob::default();
    for run in runs {
        job.append(&run.text, 0.0, format(ui, &run.style));
    }
    if job.sections.is_empty() {
        // An empty `pre` line still takes a line.
        job.append(" ", 0.0, format(ui, &body()));
    }
    match width {
        Some(width) => job.wrap.max_width = width,
        None => job.wrap.max_width = f32::INFINITY,
    }
    job.halign = Align::LEFT;
    job
}

/// Lays a job out and moves its lines apart as `line-height: 1.5` does: each
/// line advances half its height again, the last one too, its text at the
/// top. Mixed sizes on a line keep egui's alignment (bottoms together).
pub fn lay_out(ui: &Ui, job: LayoutJob) -> Arc<Galley> {
    let mut galley = ui.fonts_mut(|f| f.layout_job(job));
    let spaced = Arc::make_mut(&mut galley);
    let mut extra = 0.0;
    for row in &mut spaced.rows {
        row.pos.y += extra;
        extra += (row.rect().height() * (LINE_HEIGHT - 1.0)).round();
    }
    spaced.rect.max.y += extra;
    spaced.mesh_bounds.max.y += extra;
    galley
}

/// A laid-out block: where it is and how big, in document coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// Top of the block.
    pub y: f32,
    /// How far it reaches down (every line's 150 %).
    pub height: f32,
    /// How wide it is (a `pre` line can be wider than the page).
    pub width: f32,
}

/// Where every block goes at `width` (the browser's viewport width).
#[derive(Clone, Debug, Default)]
pub struct Layout {
    /// The viewport width it was laid out at.
    pub width: f32,
    /// One per block laid out so far, in order.
    pub placed: Vec<Placed>,
    /// The size of what is laid out so far, margins included.
    pub size: Vec2,
    /// Each table's column widths, by block.
    columns: HashMap<usize, Vec<f32>>,
    /// The next block's top before its margin, and the last one's bottom
    /// margin.
    next_y: f32,
    last_bottom: Option<f32>,
}

/// A table's column widths, as Qt lays out a `width: 100%` table.
fn columns(ui: &Ui, rows: &[Vec<Cell>], width: f32) -> Vec<f32> {
    let count = rows.iter().map(Vec::len).max().unwrap_or(0);
    if count == 0 {
        return Vec::new();
    }
    let mut widest = vec![0.0f32; count];
    let mut word = vec![0.0f32; count];
    // Measured glyph by glyph: no layout per word (a table has hundreds).
    for row in rows {
        for (c, cell) in row.iter().enumerate() {
            let mut line = 0.0f32;
            for r in &cell.runs {
                let font = FontId::new(r.style.size, family(ui, &r.style));
                ui.fonts_mut(|f| {
                    let mut current = 0.0f32;
                    for ch in r.text.chars() {
                        if ch == '\n' {
                            widest[c] = widest[c].max(line);
                            line = 0.0;
                            current = 0.0;
                            continue;
                        }
                        let w = f.glyph_width(&font, ch);
                        line += w;
                        if ch.is_whitespace() {
                            current = 0.0;
                        } else {
                            current += w;
                            word[c] = word[c].max(current);
                        }
                    }
                });
            }
            widest[c] = widest[c].max(line);
        }
    }
    let chrome = count as f32 * (2.0 * CELL_PADDING.x + CELL_BORDER) + CELL_BORDER;
    let room = (width - chrome).max(0.0);
    // qtextdocumentlayout.cpp layoutTable: every column starts at its
    // longest word; the room left is poured out evenly, a column taking no
    // more than its widest line, until nothing changes; what is still left
    // (a 100 % wide table) is shared evenly.
    let mut widths = word.clone();
    let mut remaining = room - word.iter().sum::<f32>();
    if remaining > 0.0 {
        loop {
            let last = remaining;
            for k in 0..count {
                let left = (count - k) as f32;
                let give = (widest[k] - widths[k]).min(remaining / left).max(0.0);
                widths[k] += give;
                remaining -= give;
            }
            if remaining <= 0.01 || (last - remaining).abs() < 0.01 {
                break;
            }
        }
        if remaining > 0.0 {
            for w in &mut widths {
                *w += remaining / count as f32;
            }
        }
    }
    widths
}

/// A table row's height, and each cell's galley.
fn table_rows(ui: &Ui, rows: &[Vec<Cell>], cols: &[f32]) -> Vec<(f32, Vec<Arc<Galley>>)> {
    rows.iter()
        .map(|row| {
            let galleys: Vec<Arc<Galley>> = row
                .iter()
                .enumerate()
                .map(|(c, cell)| {
                    let w = cols.get(c).copied().unwrap_or(0.0);
                    {
                        let job = job(ui, &cell.runs, Some(w));
                        lay_out(ui, job)
                    }
                })
                .collect();
            let font = FontId::new(14.0, family(ui, &body()));
            let natural = ui.fonts_mut(|f| f.row_height(&font));
            let content = galleys
                .iter()
                .map(|g| g.size().y)
                .fold(natural * LINE_HEIGHT, f32::max);
            (content + 2.0 * CELL_PADDING.y + CELL_BORDER, galleys)
        })
        .collect()
}

fn text_left(list: u8) -> f32 {
    f32::from(list) * LIST_INDENT
}

/// The page width at a viewport width.
pub fn page_width(viewport: f32) -> f32 {
    (viewport - 2.0 * DOCUMENT_MARGIN).max(1.0)
}

fn rule_height(ui: &Ui) -> f32 {
    // An hr's block is one line of the document's default font (the
    // application font, 12 px).
    {
        let font = FontId::new(12.0, family(ui, &body()));
        ui.fonts_mut(|f| f.row_height(&font)) * LINE_HEIGHT
    }
}

impl Layout {
    /// A layout at viewport width `viewport` with nothing laid out yet:
    /// [`Self::advance`] lays the blocks out, a slice of time at a time.
    pub fn start(viewport: f32) -> Self {
        let page = page_width(viewport);
        Layout {
            width: viewport,
            placed: Vec::new(),
            size: Vec2::new(page + 2.0 * DOCUMENT_MARGIN, 2.0 * DOCUMENT_MARGIN),
            columns: HashMap::new(),
            next_y: DOCUMENT_MARGIN,
            last_bottom: None,
        }
    }

    /// Lays out every block at viewport width `viewport`.
    pub fn new(ui: &Ui, doc: &Document, viewport: f32) -> Self {
        let mut layout = Self::start(viewport);
        while !layout.advance(ui, doc, std::time::Duration::MAX) {}
        layout
    }

    /// Whether every block is laid out.
    pub fn done(&self, doc: &Document) -> bool {
        self.placed.len() >= doc.blocks.len()
    }

    /// Lays out further blocks until `budget` is spent (at least one).
    /// True once every block is laid out. CHANGES.html has some 1,800
    /// blocks: laying them all out in one frame would hold the window
    /// past its frame budget (docs/ui-thread.md).
    pub fn advance(&mut self, ui: &Ui, doc: &Document, budget: std::time::Duration) -> bool {
        let began = std::time::Instant::now();
        let page = page_width(self.width);
        while let Some(block) = doc.blocks.get(self.placed.len()) {
            let index = self.placed.len();
            let mut y = self.next_y;
            if let Some(bottom) = self.last_bottom {
                y += bottom.max(block.top);
            }
            let (height, width) = match &block.kind {
                Kind::Text {
                    runs, wrap, list, ..
                } => {
                    let left = text_left(*list);
                    let galley = lay_out(ui, job(ui, runs, wrap.then_some(page - left)));
                    (galley.size().y, (left + galley.size().x).max(page))
                }
                Kind::Rule => (rule_height(ui), page),
                Kind::Table(rows) => {
                    let cols = columns(ui, rows, page);
                    let laid = table_rows(ui, rows, &cols);
                    self.columns.insert(index, cols);
                    (laid.iter().map(|(h, _)| h).sum::<f32>() + CELL_BORDER, page)
                }
            };
            self.placed.push(Placed { y, height, width });
            self.size.x = self.size.x.max(width + 2.0 * DOCUMENT_MARGIN);
            self.next_y = y + height;
            self.size.y = self.next_y + DOCUMENT_MARGIN;
            self.last_bottom = Some(block.bottom);
            if began.elapsed() >= budget {
                break;
            }
        }
        self.done(doc)
    }

    /// The blocks that reach into `top..bottom`.
    pub fn visible(&self, top: f32, bottom: f32) -> impl Iterator<Item = usize> + '_ {
        let first = self.placed.partition_point(|p| p.y + p.height < top);
        (first..self.placed.len()).take_while(move |&i| self.placed[i].y <= bottom)
    }
}

/// Where block `index` is on screen with the document's origin at
/// `origin`: the page's width, its lines' height.
pub fn block_rect(layout: &Layout, index: usize, origin: Pos2) -> Option<Rect> {
    let placed = layout.placed.get(index)?;
    Some(Rect::from_min_size(
        Pos2::new(origin.x + DOCUMENT_MARGIN, origin.y + placed.y),
        Vec2::new(page_width(layout.width).max(placed.width), placed.height),
    ))
}

/// Where a link was painted: one piece per line it runs over.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkArea {
    /// Where it goes.
    pub href: String,
    /// The text of this piece.
    pub text: String,
    /// Where it is on screen.
    pub rect: Rect,
    /// Which anchor of the block it is part of (pieces of one `<a>` share
    /// it).
    pub anchor: usize,
}

/// Paints block `index` with its top-left at `origin` (the document's
/// origin on screen). Gives where its links went, for the browser to make
/// them links (the pointer, Tab, Enter and screen readers).
pub fn paint(
    ui: &Ui,
    doc: &Document,
    layout: &Layout,
    index: usize,
    origin: Pos2,
) -> Vec<LinkArea> {
    let (Some(block), Some(placed)) = (doc.blocks.get(index), layout.placed.get(index)) else {
        return Vec::new();
    };
    let page = page_width(layout.width);
    let painter = ui.painter();
    let left = origin.x + DOCUMENT_MARGIN;
    let top = origin.y + placed.y;
    match &block.kind {
        Kind::Text {
            runs,
            wrap,
            list,
            background,
        } => {
            if let Some(fill) = background {
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(left, top), Vec2::new(page, placed.height)),
                    0.0,
                    *fill,
                );
            }
            let x = left + text_left(*list);
            let galley = {
                let job = job(ui, runs, wrap.then_some(page - text_left(*list)));
                lay_out(ui, job)
            };
            if *list > 0 {
                // The disc, just before the text, on the first line's middle.
                if let Some(row) = galley.rows.first() {
                    let h = row.rect().height();
                    let r = (runs.first().map_or(14.0, |r| r.style.size) / 5.0).max(1.5);
                    painter.circle_filled(
                        Pos2::new(x - r - 4.0, top + row.pos.y + h * 0.58),
                        r,
                        TEXT,
                    );
                }
            }
            let pos = Pos2::new(x, top);
            let links = link_areas(&galley, runs, pos, 0);
            painter.galley(pos, galley, TEXT);
            links
        }
        Kind::Rule => {
            let y = (top + rule_height(ui) / LINE_HEIGHT / 2.0).round() + 0.5;
            painter.hline(left..=left + page, y, Stroke::new(1.0, RULE));
            Vec::new()
        }
        Kind::Table(rows) => {
            let cols = match layout.columns.get(&index) {
                Some(cols) => cols.clone(),
                None => columns(ui, rows, page),
            };
            let laid = table_rows(ui, rows, &cols);
            let mut y = top;
            let mut links = Vec::new();
            let mut base = 0;
            let stroke = Stroke::new(1.0, TABLE_BORDER);
            let right = left
                + cols.iter().sum::<f32>()
                + cols.len() as f32 * (2.0 * CELL_PADDING.x + CELL_BORDER);
            for (row, (height, galleys)) in rows.iter().zip(laid) {
                let mut x = left;
                for (c, galley) in galleys.into_iter().enumerate() {
                    let w =
                        cols.get(c).copied().unwrap_or(0.0) + 2.0 * CELL_PADDING.x + CELL_BORDER;
                    let cell = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, height));
                    if row.get(c).is_some_and(|c| c.header) {
                        painter.rect_filled(cell, 0.0, CODE_BACK);
                    }
                    let pos = Pos2::new(
                        x + CELL_BORDER + CELL_PADDING.x,
                        y + CELL_BORDER + CELL_PADDING.y,
                    );
                    if let Some(cell) = row.get(c) {
                        links.extend(link_areas(&galley, &cell.runs, pos, base));
                        base += cell.runs.len();
                    }
                    painter.galley(pos, galley, TEXT);
                    painter.vline(x.round() + 0.5, y..=y + height, stroke);
                    x += w;
                }
                painter.vline(right.round() + 0.5, y..=y + height, stroke);
                painter.hline(left..=right, y.round() + 0.5, stroke);
                y += height;
            }
            painter.hline(left..=right, y.round() + 0.5, stroke);
            links
        }
    }
}

/// Where the linked runs of a galley drawn at `pos` are: the glyphs of
/// each link, counted through the rows, one rectangle per row.
/// `base` numbers the anchors after those of earlier cells.
fn link_areas(galley: &Galley, runs: &[Run], pos: Pos2, base: usize) -> Vec<LinkArea> {
    // Runs next to each other with the same target are one anchor.
    let mut anchor_of = Vec::with_capacity(runs.len());
    for (r, run) in runs.iter().enumerate() {
        let joined = r > 0 && run.href.is_some() && runs[r - 1].href == run.href;
        anchor_of.push(if joined { anchor_of[r - 1] } else { base + r });
    }
    // The run each character belongs to.
    let mut owner = Vec::new();
    for (r, run) in runs.iter().enumerate() {
        owner.extend(std::iter::repeat_n(r, run.text.chars().count()));
    }
    let chars: Vec<char> = runs.iter().flat_map(|r| r.text.chars()).collect();
    let mut out: Vec<LinkArea> = Vec::new();
    let mut index = 0usize;
    for placed in &galley.rows {
        let rows = placed.rect();
        // The piece being gathered on this row: its run and its area.
        let mut piece: Option<(usize, Rect, String)> = None;
        for (i, glyph) in placed.row.glyphs.iter().enumerate() {
            let at = index + i;
            let run = owner.get(at).copied();
            let href = run.and_then(|r| runs[r].href.as_ref());
            let x = placed.pos.x + glyph.pos.x;
            let rect = Rect::from_min_max(
                pos + Vec2::new(x, rows.min.y),
                pos + Vec2::new(x + glyph.advance_width, rows.max.y),
            );
            match (&mut piece, run, href) {
                (Some((r, area, text)), Some(run), Some(_)) if *r == run => {
                    *area = area.union(rect);
                    text.extend(chars.get(at));
                }
                (_, Some(run), Some(_)) => {
                    if let Some((r, rect, text)) = piece.take() {
                        out.push(area(runs, &anchor_of, r, rect, text));
                    }
                    piece = Some((run, rect, chars.get(at).iter().copied().collect()));
                }
                _ => {
                    if let Some((r, rect, text)) = piece.take() {
                        out.push(area(runs, &anchor_of, r, rect, text));
                    }
                }
            }
        }
        if let Some((r, rect, text)) = piece.take() {
            out.push(area(runs, &anchor_of, r, rect, text));
        }
        index += placed.row.glyphs.len() + usize::from(placed.ends_with_newline);
    }
    // A link split over runs (a styled word inside it) is one piece per row.
    let mut merged: Vec<LinkArea> = Vec::new();
    for link in out {
        match merged.last_mut() {
            Some(last)
                if last.anchor == link.anchor
                    && (last.rect.center().y - link.rect.center().y).abs() < 1.0
                    && (link.rect.min.x - last.rect.max.x).abs() < 1.0 =>
            {
                last.rect = last.rect.union(link.rect);
                last.text.push_str(&link.text);
            }
            _ => merged.push(link),
        }
    }
    for link in &mut merged {
        link.text = link.text.trim().to_owned();
    }
    merged
}

fn area(runs: &[Run], anchor_of: &[usize], run: usize, rect: Rect, text: String) -> LinkArea {
    LinkArea {
        href: runs[run].href.clone().unwrap_or_default(),
        text,
        rect,
        anchor: anchor_of[run],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(doc: &Document) -> Vec<String> {
        doc.blocks.iter().map(Block::text).collect()
    }

    #[test]
    fn blocks_take_qts_margins() {
        let doc = parse(
            "<body><h1>Title</h1>\n<p>One <b>two</b>\n three</p><h2 id=\"x\">Two</h2><h3>Three</h3>\
             <ul>\n<li>a</li>\n<li>b\n<ul><li>c</li></ul></li><li>d</li></ul><hr><p>e</p></body>",
        );
        assert_eq!(
            texts(&doc),
            [
                "Title",
                "One two three",
                "Two",
                "Three",
                "a",
                "b",
                "c",
                "d",
                "",
                "e"
            ]
        );
        let margins: Vec<(f32, f32)> = doc.blocks.iter().map(|b| (b.top, b.bottom)).collect();
        assert_eq!(
            margins,
            [
                (18.0, 12.0),
                (6.0, 6.0),
                (28.0, 12.0),
                (16.0, 6.0),
                (4.0, 3.0),
                (0.0, 3.0),
                (4.0, 8.0),
                (0.0, 8.0),
                (24.0, 24.0),
                (6.0, 6.0),
            ]
        );
        let lists: Vec<u8> = doc
            .blocks
            .iter()
            .map(|b| match b.kind {
                Kind::Text { list, .. } => list,
                _ => 9,
            })
            .collect();
        assert_eq!(lists, [0, 0, 0, 0, 1, 1, 2, 1, 9, 0]);
        assert_eq!(doc.target("#x"), Some(2));
        let Kind::Text { runs, .. } = &doc.blocks[1].kind else {
            panic!()
        };
        assert!(runs[1].style.bold && !runs[0].style.bold);
        let Kind::Text { runs, .. } = &doc.blocks[0].kind else {
            panic!()
        };
        assert_eq!(
            (runs[0].style.size, runs[0].style.color),
            (24.0, Color32::WHITE)
        );
    }

    #[test]
    fn the_contents_are_one_block_on_their_own_background() {
        let doc = parse(
            "<body><div class=\"toc\">\n<b>Contents</b>\n<a href=\"#a\">A</a><br>\n<a href=\"#b\">B &mdash; c</a><br>\n</div>\n<hr></body>",
        );
        assert_eq!(texts(&doc)[0], "Contents A\nB \u{2014} c");
        let Kind::Text {
            runs, background, ..
        } = &doc.blocks[0].kind
        else {
            panic!()
        };
        assert_eq!(*background, Some(TOC_BACK));
        assert_eq!((runs[0].style.size, runs[0].style.bold), (15.0, true));
        let link = runs
            .iter()
            .find(|r| r.href.as_deref() == Some("#a"))
            .unwrap();
        assert_eq!(link.style.color, LINK);
        assert!(!link.style.underline, ".toc a has no underline");
        assert_eq!((doc.blocks[0].top, doc.blocks[0].bottom), (0.0, 20.0));
        assert_eq!(doc.blocks[0].links(), ["#a", "#b"]);
    }

    #[test]
    fn pre_lines_are_blocks_that_keep_their_spaces() {
        let doc = parse(
            "<body><p>x <code>y()</code> <a href=\"https://e.x/\">z</a></p><pre><code>a   = 1;\n  b\n</code></pre><p>after</p></body>",
        );
        assert_eq!(texts(&doc), ["x y() z", "a   = 1;", "  b", "after"]);
        let Kind::Text { runs, .. } = &doc.blocks[0].kind else {
            panic!()
        };
        assert!(runs[1].style.code && runs[1].style.size == 13.0);
        assert!(runs[3].style.underline, "a link outside the contents");
        let pre: Vec<(f32, f32, bool)> = doc.blocks[1..3]
            .iter()
            .map(|b| match &b.kind {
                Kind::Text { wrap, runs, .. } => (b.top, b.bottom, *wrap || !runs[0].style.code),
                _ => panic!(),
            })
            .collect();
        assert_eq!(pre, [(12.0, 0.0, false), (0.0, 12.0, false)]);
    }

    #[test]
    fn tables_keep_their_cells() {
        let doc = parse(
            "<body><table>\n<tr><th>Setting</th><th>Default</th></tr>\n<tr><td>Theme</td><td><code>Flat</code></td></tr>\n</table></body>",
        );
        let Kind::Table(rows) = &doc.blocks[0].kind else {
            panic!()
        };
        assert_eq!(rows.len(), 2);
        assert!(rows[0][0].header && !rows[1][0].header);
        assert_eq!(doc.blocks[0].text(), "Setting | Default\nTheme | Flat");
        assert!(rows[0][0].runs[0].style.bold);
    }

    #[test]
    fn layout_collapses_margins_and_spaces_lines_by_half_again() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let doc = parse("<body><h1>T</h1><p>a</p><p>b</p><hr><h2>c</h2></body>");
            let layout = Layout::new(ui, &doc, 660.0);
            let line = |size: f32| {
                ui.fonts_mut(|f| f.row_height(&FontId::new(size, FontFamily::Proportional)))
                    * LINE_HEIGHT
            };
            let p = &layout.placed;
            assert_eq!(p[0].y, DOCUMENT_MARGIN, "the first top margin is dropped");
            assert!(
                (p[0].height - line(24.0)).abs() < 1.0,
                "{} vs {}",
                p[0].height,
                line(24.0)
            );
            assert!((p[1].y - (p[0].y + p[0].height + 12.0)).abs() < 0.01);
            assert!((p[2].y - (p[1].y + p[1].height + 6.0)).abs() < 0.01);
            assert!((p[3].y - (p[2].y + p[2].height + 24.0)).abs() < 0.01);
            assert!((p[4].y - (p[3].y + p[3].height + 28.0)).abs() < 0.01);
            assert_eq!(layout.visible(0.0, 10.0).collect::<Vec<_>>(), [0]);
        });
        out.textures_delta.clear();
    }
}
