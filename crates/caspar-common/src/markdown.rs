//! Release notes as the original shows them: `QTextEdit::setMarkdown`
//! (`UpdateDialog::showChosen`, `ServerDownloadDialog::showBuild`), Qt's md4c
//! importer in its GitHub dialect, read into the blocks and fragments a
//! `QTextDocument` holds. [`parse`] builds the same document; [`dump`] prints
//! it in the form `oracle/markdown` prints Qt's, which
//! `tests/markdown.rs` holds it to; [`show`] (feature `egui`) draws it.
//!
//! What Qt's importer does that plain CommonMark does not, kept here:
//!
//! - `_text_` is underlined (md4c's `MD_FLAG_UNDERLINE`), `*text*` italic;
//! - bare `http://`, `https://` and `ftp://` addresses are links (md4c's
//!   permissive autolinks);
//! - a hard line break starts a new block with the same format;
//! - every line of a code block is a block of its own, in `monospace`; only
//!   a fenced one is marked as code;
//! - a heading is bold with a font size step of `4 - level`;
//! - a list's number is the item's place in the list (the start number is
//!   not kept), and `-`, `*` and `+` lists are disc, circle and square;
//! - a table is followed by an empty block, and its header row is bold and
//!   never aligned;
//! - links carry the palette's link colour (`#0000ff` in Qt's default
//!   palette) and no underline. The dialogs' `QTextEdit` is read-only, which
//!   leaves only `Qt::TextSelectableByMouse`, so a link does not open on a
//!   click there; here it opens in the browser (a deliberate difference).
//!
//! Raw HTML is dropped (Qt 6.4 loses the rest of the paragraph after an
//! inline tag; release notes hold none).

use pulldown_cmark::{Alignment, CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

/// A list's bullet or numbering (`QTextListFormat::Style`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListStyle {
    /// `-` items: a filled circle.
    Disc,
    /// `*` items: an open circle.
    Circle,
    /// `+` items: a filled square.
    Square,
    /// `1.` items.
    Decimal,
}

/// A block's place in a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListItem {
    /// The bullet or numbering.
    pub style: ListStyle,
    /// How deep the list is, from 1 (`QTextListFormat::indent`).
    pub indent: u32,
    /// `QTextList::itemText`: "1." for numbered items, "." for bullets.
    pub marker: String,
    /// A task list item: ticked or not.
    pub task: Option<bool>,
}

/// A table cell's horizontal alignment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellAlign {
    /// Left (the default).
    Left,
    /// `:---:`.
    Center,
    /// `---:`.
    Right,
}

/// A block's place in a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    /// The row, the header being 0.
    pub row: usize,
    /// The column.
    pub column: usize,
    /// Its alignment.
    pub align: CellAlign,
    /// Which table of the document, from 0.
    pub table: usize,
}

/// A run of text with one character format (`QTextFragment`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Span {
    /// The text.
    pub text: String,
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// Inline code (`fontFixedPitch`).
    pub code: bool,
    /// Struck out.
    pub strike: bool,
    /// Underlined (`_text_`).
    pub underline: bool,
    /// `FontSizeAdjustment`: headings only.
    pub size: Option<i32>,
    /// A link's address.
    pub href: Option<String>,
    /// In the monospace family (code, inline or block).
    pub monospace: bool,
}

impl Span {
    fn same_format(&self, other: &Span) -> bool {
        self.bold == other.bold
            && self.italic == other.italic
            && self.code == other.code
            && self.strike == other.strike
            && self.underline == other.underline
            && self.size == other.size
            && self.href == other.href
            && self.monospace == other.monospace
    }
}

/// One paragraph, heading, list item, code line, rule or table cell
/// (`QTextBlock`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
    /// Heading level, 1 to 6; 0 when not a heading.
    pub heading: u8,
    /// A line of a fenced code block.
    pub code: bool,
    /// A horizontal rule.
    pub rule: bool,
    /// How deep in block quotes.
    pub quote: u32,
    /// Its list, if any.
    pub list: Option<ListItem>,
    /// Its table cell, if any.
    pub cell: Option<Cell>,
    /// Top and bottom margins, px.
    pub margins: (u32, u32),
    /// The text.
    pub spans: Vec<Span>,
}

impl Block {
    /// Left and right margins, px: block quotes are 40 px in per level.
    pub fn side_margins(&self) -> (u32, u32) {
        if self.quote > 0 {
            (40 * self.quote, 40)
        } else {
            (0, 0)
        }
    }

    /// The block's text.
    pub fn text(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
    }
}

/// A parsed Markdown document (`QTextDocument`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Document {
    /// The blocks, top to bottom.
    pub blocks: Vec<Block>,
}

#[derive(Default)]
struct Style {
    bold: u32,
    italic: u32,
    underline: u32,
    strike: u32,
    size: Option<i32>,
    href: Option<String>,
}

struct List {
    style: ListStyle,
    count: usize,
}

struct Builder<'a> {
    source: &'a str,
    doc: Document,
    /// The block being filled, if any.
    open: Option<Block>,
    style: Style,
    /// Open emphasis spans: underlined (`_`) or italic (`*`).
    emphasis: Vec<bool>,
    lists: Vec<List>,
    /// An item's own block, not yet given text.
    item: Option<ListItem>,
    quote: u32,
    code: Option<bool>,
    table: Option<(Vec<Alignment>, usize, usize, bool)>,
    tables: usize,
}

impl<'a> Builder<'a> {
    fn new(source: &'a str) -> Self {
        Builder {
            source,
            doc: Document::default(),
            open: None,
            style: Style::default(),
            emphasis: Vec::new(),
            lists: Vec::new(),
            item: None,
            quote: 0,
            code: None,
            table: None,
            tables: 0,
        }
    }

    fn close(&mut self) {
        if let Some(block) = self.open.take() {
            self.doc.blocks.push(block);
        }
    }

    /// Starts a block; a list item's first block takes the item.
    fn begin(&mut self, mut block: Block) {
        self.close();
        if let Some(item) = self.item.take() {
            block.list = Some(item);
            block.margins = (6, 6);
        }
        if self.quote > 0 {
            block.quote = self.quote;
        }
        self.open = Some(block);
    }

    fn paragraph(&mut self) -> Block {
        Block {
            margins: (6, 6),
            ..Default::default()
        }
    }

    fn push_text(&mut self, text: &str, code: bool) {
        if self.open.is_none() {
            let block = self.paragraph();
            self.begin(block);
        }
        let header = self.table.as_ref().is_some_and(|t| t.3);
        let span = Span {
            text: text.to_owned(),
            bold: self.style.bold > 0 || header,
            italic: self.style.italic > 0,
            code,
            strike: self.style.strike > 0,
            underline: self.style.underline > 0,
            size: self.style.size,
            href: self.style.href.clone(),
            monospace: code,
        };
        self.push_span(span);
    }

    fn push_span(&mut self, span: Span) {
        if span.text.is_empty() {
            return;
        }
        let block = self.open.as_mut().expect("a block is open");
        match block.spans.last_mut() {
            Some(last) if last.same_format(&span) => last.text.push_str(&span.text),
            _ => block.spans.push(span),
        }
    }

    /// Text outside code: bare addresses become links.
    fn text(&mut self, text: &str) {
        if self.style.href.is_some() {
            self.push_text(text, false);
            return;
        }
        let mut rest = text;
        while let Some((start, end)) = bare_url(rest) {
            self.push_text(&rest[..start], false);
            let url = &rest[start..end];
            self.style.href = Some(url.to_owned());
            self.push_text(url, false);
            self.style.href = None;
            rest = &rest[end..];
        }
        self.push_text(rest, false);
    }

    fn delimiter(&self, range: &std::ops::Range<usize>) -> u8 {
        self.source
            .as_bytes()
            .get(range.start)
            .copied()
            .unwrap_or(b'*')
    }

    fn event(&mut self, event: Event<'_>, range: std::ops::Range<usize>) {
        match event {
            Event::Start(tag) => self.start(tag, range),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => match self.code {
                Some(fenced) => self.code_lines(&text, fenced),
                None => self.text(&text),
            },
            Event::Code(text) => {
                if self.open.is_none() {
                    let block = self.paragraph();
                    self.begin(block);
                }
                self.push_text(&text, true);
            }
            Event::SoftBreak => self.text(" "),
            Event::HardBreak => {
                // A new block with the same format.
                if let Some(block) = &self.open {
                    let next = Block {
                        spans: Vec::new(),
                        ..block.clone()
                    };
                    self.close();
                    self.open = Some(next);
                }
            }
            Event::Rule => {
                self.close();
                self.doc.blocks.push(Block {
                    rule: true,
                    ..Default::default()
                });
            }
            Event::TaskListMarker(done) => {
                if let Some(item) = self.item.as_mut() {
                    item.task = Some(done);
                } else if let Some(list) = self.open.as_mut().and_then(|b| b.list.as_mut()) {
                    list.task = Some(done);
                }
            }
            // Raw HTML, footnotes, maths: not in the GitHub dialect's output.
            _ => {}
        }
    }

    fn code_lines(&mut self, text: &str, fenced: bool) {
        let text = text.strip_suffix('\n').unwrap_or(text);
        for line in text.split('\n') {
            self.close();
            let mut block = Block {
                code: fenced,
                ..Default::default()
            };
            if let Some(item) = self.item.take() {
                block.list = Some(item);
            }
            block.quote = self.quote;
            self.open = Some(block);
            self.push_span(Span {
                text: line.to_owned(),
                monospace: true,
                ..Default::default()
            });
            self.close();
        }
    }

    fn start(&mut self, tag: Tag<'_>, range: std::ops::Range<usize>) {
        match tag {
            Tag::Paragraph => {
                // A list item's first paragraph is the item's own block.
                let item_block = self
                    .open
                    .as_ref()
                    .is_some_and(|b| b.spans.is_empty() && b.list.is_some());
                if !item_block {
                    let block = self.paragraph();
                    self.begin(block);
                }
            }
            Tag::Heading { level, .. } => {
                let level = level as u8;
                self.style.size = Some(4 - i32::from(level));
                self.style.bold += 1;
                self.begin(Block {
                    heading: level,
                    ..Default::default()
                });
            }
            Tag::BlockQuote(_) => {
                self.close();
                self.quote += 1;
            }
            Tag::CodeBlock(kind) => {
                self.close();
                self.code = Some(matches!(kind, CodeBlockKind::Fenced(_)));
            }
            Tag::List(first) => {
                self.close();
                let style = match first {
                    Some(_) => ListStyle::Decimal,
                    None => match self.source[range.start..].trim_start().as_bytes().first() {
                        Some(b'*') => ListStyle::Circle,
                        Some(b'+') => ListStyle::Square,
                        _ => ListStyle::Disc,
                    },
                };
                self.lists.push(List { style, count: 0 });
            }
            Tag::Item => {
                self.close();
                let indent = self.lists.len() as u32;
                if let Some(list) = self.lists.last_mut() {
                    list.count += 1;
                    self.item = Some(ListItem {
                        style: list.style,
                        indent,
                        marker: match list.style {
                            ListStyle::Decimal => format!("{}.", list.count),
                            _ => ".".to_owned(),
                        },
                        task: None,
                    });
                    self.begin(Block::default());
                }
            }
            Tag::Table(alignments) => {
                self.close();
                self.table = Some((alignments, 0, 0, false));
            }
            Tag::TableHead => {
                if let Some(t) = self.table.as_mut() {
                    t.1 = 0;
                    t.3 = true;
                }
            }
            Tag::TableRow => {
                if let Some(t) = self.table.as_mut() {
                    t.2 = 0;
                }
            }
            Tag::TableCell => {
                let Some((alignments, row, column, header)) = self.table.as_ref() else {
                    return;
                };
                let align = if *header {
                    CellAlign::Left
                } else {
                    match alignments.get(*column) {
                        Some(Alignment::Center) => CellAlign::Center,
                        Some(Alignment::Right) => CellAlign::Right,
                        _ => CellAlign::Left,
                    }
                };
                let cell = Cell {
                    row: *row,
                    column: *column,
                    align,
                    table: self.tables,
                };
                self.begin(Block {
                    cell: Some(cell),
                    ..Default::default()
                });
            }
            Tag::Emphasis => {
                let underline = self.delimiter(&range) == b'_';
                if underline {
                    self.style.underline += 1;
                } else {
                    self.style.italic += 1;
                }
                self.emphasis.push(underline);
            }
            Tag::Strong => self.style.bold += 1,
            Tag::Strikethrough => self.style.strike += 1,
            Tag::Link { dest_url, .. } => self.style.href = Some(dest_url.to_string()),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => {}
            TagEnd::Heading(_) => {
                self.style.size = None;
                self.style.bold = self.style.bold.saturating_sub(1);
                self.close();
            }
            TagEnd::BlockQuote(_) => {
                self.close();
                self.quote = self.quote.saturating_sub(1);
            }
            TagEnd::CodeBlock => self.code = None,
            TagEnd::List(_) => {
                self.close();
                self.lists.pop();
            }
            TagEnd::Item => self.close(),
            TagEnd::Table => {
                self.close();
                self.table = None;
                self.tables += 1;
                // The block after the table's frame.
                self.doc.blocks.push(Block::default());
            }
            TagEnd::TableHead => {
                self.close();
                if let Some(t) = self.table.as_mut() {
                    t.1 = 1;
                    t.3 = false;
                }
            }
            TagEnd::TableRow => {
                self.close();
                if let Some(t) = self.table.as_mut() {
                    t.1 += 1;
                }
            }
            TagEnd::TableCell => {
                self.close();
                if let Some(t) = self.table.as_mut() {
                    t.2 += 1;
                }
            }
            TagEnd::Emphasis => match self.emphasis.pop() {
                Some(true) => self.style.underline = self.style.underline.saturating_sub(1),
                _ => self.style.italic = self.style.italic.saturating_sub(1),
            },
            TagEnd::Strong => self.style.bold = self.style.bold.saturating_sub(1),
            TagEnd::Strikethrough => self.style.strike = self.style.strike.saturating_sub(1),
            TagEnd::Link => self.style.href = None,
            _ => {}
        }
    }
}

/// md4c's permissive URL autolink in `text`: the first `http://`,
/// `https://` or `ftp://` address not preceded by a letter or digit, up to
/// white space or `<`, without trailing punctuation or an unmatched `)`.
fn bare_url(text: &str) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut from = 0;
    while from < text.len() {
        let found = ["http://", "https://", "ftp://"]
            .iter()
            .filter_map(|scheme| text[from..].find(scheme).map(|i| (from + i, scheme.len())))
            .min()?;
        let (start, scheme) = found;
        if start > 0 && bytes[start - 1].is_ascii_alphanumeric() {
            from = start + scheme;
            continue;
        }
        let mut end = start + scheme;
        while end < text.len() {
            let c = text[end..].chars().next().expect("in range");
            if c.is_whitespace() || c == '<' {
                break;
            }
            end += c.len_utf8();
        }
        // Trailing punctuation is not the address's.
        while let Some(last) = text[..end].chars().last() {
            let unmatched_paren = last == ')'
                && text[start..end].matches('(').count() < text[start..end].matches(')').count();
            if matches!(
                last,
                '?' | '!' | '.' | ',' | ':' | '*' | '_' | '~' | '\'' | '"' | ';'
            ) || unmatched_paren
            {
                end -= last.len_utf8();
            } else {
                break;
            }
        }
        // A host is needed: at least one character after the scheme.
        if end > start + scheme {
            return Some((start, end));
        }
        from = start + scheme;
    }
    None
}

/// `QTextEdit::setMarkdown(text)` in the GitHub dialect: the document.
pub fn parse(text: &str) -> Document {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut builder = Builder::new(text);
    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        builder.event(event, range);
    }
    builder.close();
    builder.doc
}

/// A parsed document kept for the text it came from, so a dialog drawing
/// the same notes each frame parses them once.
#[derive(Default)]
pub struct Cached {
    source: Option<String>,
    doc: Document,
}

impl Cached {
    /// The document for `text`, parsed again only when `text` changed.
    pub fn get(&mut self, text: &str) -> &Document {
        if self.source.as_deref() != Some(text) {
            self.doc = parse(text);
            self.source = Some(text.to_owned());
        }
        &self.doc
    }
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            '\u{fffc}' => out.push_str("\\ufffc"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The document in `oracle/markdown`'s form, one `B` line per block and one
/// line per fragment.
pub fn dump(doc: &Document) -> String {
    let mut out = String::new();
    for block in &doc.blocks {
        let mut parts: Vec<String> = Vec::new();
        if block.heading > 0 {
            parts.push(format!("h{}", block.heading));
        }
        if block.code {
            parts.push("code".into());
        }
        if block.rule {
            parts.push("hr".into());
        }
        if block.quote > 0 {
            parts.push(format!("quote={}", block.quote));
            let (left, right) = block.side_margins();
            parts.push(format!("left={left}"));
            parts.push(format!("right={right}"));
        }
        if let Some(list) = &block.list {
            let style = match list.style {
                ListStyle::Disc => "disc",
                ListStyle::Circle => "circle",
                ListStyle::Square => "square",
                ListStyle::Decimal => "decimal",
            };
            parts.push(format!(
                "list={style}:{}:{}",
                list.indent,
                quoted(&list.marker)
            ));
            match list.task {
                Some(true) => parts.push("checked".into()),
                Some(false) => parts.push("unchecked".into()),
                None => {}
            }
        }
        if let Some(cell) = &block.cell {
            parts.push(format!("cell={},{}", cell.row, cell.column));
            match cell.align {
                CellAlign::Center => parts.push("center".into()),
                CellAlign::Right => parts.push("right".into()),
                CellAlign::Left => {}
            }
        }
        parts.push(format!("margins={},{}", block.margins.0, block.margins.1));
        out.push_str("B ");
        out.push_str(&parts.join(" "));
        out.push('\n');
        for span in &block.spans {
            let mut marks: Vec<String> = Vec::new();
            if span.bold {
                marks.push("b".into());
            }
            if span.italic {
                marks.push("i".into());
            }
            if span.code {
                marks.push("c".into());
            }
            if span.strike {
                marks.push("s".into());
            }
            if span.underline {
                marks.push("u".into());
            }
            if let Some(size) = span.size {
                marks.push(format!("size={size}"));
            }
            if let Some(href) = &span.href {
                marks.push(format!("href={}", quoted(href)));
            }
            if span.monospace {
                marks.push("font=\"monospace\"".into());
            }
            if span.href.is_some() {
                marks.push("colour=#0000ff".into());
            }
            out.push_str("  ");
            out.push_str(&quoted(&span.text));
            if !marks.is_empty() {
                out.push(' ');
                out.push_str(&marks.join(" "));
            }
            out.push('\n');
        }
    }
    out
}

/// `QTextCharFormat::font()`'s scale for a `FontSizeAdjustment`: the HTML
/// sizes small to xx-large.
pub fn size_scale(adjustment: i32) -> f32 {
    const SCALES: [f32; 7] = [0.7, 0.8, 1.0, 1.2, 1.5, 2.0, 2.4];
    SCALES[(adjustment + 2).clamp(0, 6) as usize]
}

#[cfg(feature = "egui")]
mod view;
#[cfg(feature = "egui")]
pub use view::show;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_urls_end_before_punctuation_and_need_a_host() {
        fn url(t: &str) -> Option<&str> {
            bare_url(t).map(|(s, e)| &t[s..e])
        }
        assert_eq!(
            url("see https://casparcg.com."),
            Some("https://casparcg.com")
        );
        assert_eq!(url("(https://a.b/c_(d))"), Some("https://a.b/c_(d)"));
        assert_eq!(url("(https://a.b/c)"), Some("https://a.b/c"));
        assert_eq!(url("xhttps://a.b"), None);
        assert_eq!(url("https:// nothing"), None);
        assert_eq!(url("plain text"), None);
    }

    // difference: common/markdown-raw-html-dropped
    #[test]
    fn raw_html_is_dropped_and_the_text_kept() {
        let doc = parse("<b>Bold</b> and <br> a break.\n\nNext paragraph.\n");
        let texts: Vec<String> = doc.blocks.iter().map(Block::text).collect();
        assert_eq!(texts, ["Bold and  a break.", "Next paragraph."]);
    }

    // difference: common/markdown-qt-6-4-slips-not-copied
    #[test]
    fn task_marks_stay_on_task_items_and_a_table_after_a_rule_reads_whole() {
        let doc = parse("- [x] Done\n\n```\ncode\n```\n\n---\n\n| A | B |\n|---|---|\n| 1 | 2 |\n");
        let code = doc.blocks.iter().find(|b| b.code).expect("code line");
        assert!(code.list.is_none());
        let header = doc
            .blocks
            .iter()
            .find(|b| b.cell.is_some_and(|c| c.row == 0 && c.column == 0))
            .expect("first header cell");
        assert_eq!(header.text(), "A");
        assert!(header.spans[0].bold);
    }

    #[test]
    fn heading_sizes_follow_qt() {
        assert_eq!(size_scale(3), 2.0);
        assert_eq!(size_scale(0), 1.0);
        assert_eq!(size_scale(-2), 0.7);
    }
}
