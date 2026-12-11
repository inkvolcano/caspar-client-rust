//! How the client writes XML: `QXmlStreamWriter` (Qt 6.4), as far as the client
//! uses it - a document of elements and text, optionally auto-formatted.
//!
//! The details that reach the bytes on disk: the declaration names its encoding
//! only when writing to bytes (a saved file) and not to a `QString` (an undo
//! snapshot or the clipboard); an element with nothing in it closes as `<e/>`
//! but a text element with empty text as `<e></e>`; text escapes `<`, `>`, `&`
//! and `"` but not `'`; characters XML cannot hold (controls other than tab,
//! newline and carriage return, U+FFFE, U+FFFF) are dropped; the document ends
//! with a newline whether formatted or not.

/// One writer, one document.
#[derive(Debug, Clone)]
pub struct XmlWriter {
    out: String,
    to_bytes: bool,
    auto_formatting: bool,
    indent: String,
    tags: Vec<String>,
    in_start_element: bool,
    last_was_start_element: bool,
    wrote_something: bool,
}

impl XmlWriter {
    /// `QXmlStreamWriter(QString*)`.
    pub fn to_string_target() -> Self {
        Self::new(false)
    }

    /// `QXmlStreamWriter(QByteArray*)` or a device: UTF-8 bytes.
    pub fn to_bytes_target() -> Self {
        Self::new(true)
    }

    fn new(to_bytes: bool) -> Self {
        XmlWriter {
            out: String::new(),
            to_bytes,
            auto_formatting: false,
            indent: "    ".to_string(),
            tags: Vec::new(),
            in_start_element: false,
            last_was_start_element: false,
            wrote_something: false,
        }
    }

    /// `setAutoFormatting(true)` with `setAutoFormattingIndent(spaces)`.
    pub fn with_auto_formatting(mut self, spaces: usize) -> Self {
        self.auto_formatting = true;
        self.indent = " ".repeat(spaces);
        self
    }

    fn finish_start_element(&mut self, contents: bool) -> bool {
        let had_something_written = self.wrote_something;
        self.wrote_something = contents;
        if !self.in_start_element {
            return had_something_written;
        }
        self.out.push('>');
        self.in_start_element = false;
        had_something_written
    }

    fn write_indent(&mut self, level: usize) {
        self.out.push('\n');
        for _ in 0..level {
            self.out.push_str(&self.indent);
        }
    }

    /// `QXmlStreamWriter::writeStartDocument`.
    pub fn write_start_document(&mut self) {
        self.finish_start_element(false);
        self.out.push_str("<?xml version=\"1.0");
        if self.to_bytes {
            self.out.push_str("\" encoding=\"UTF-8");
        }
        self.out.push_str("\"?>");
    }

    /// `QXmlStreamWriter::writeStartElement`.
    pub fn write_start_element(&mut self, name: &str) {
        if !self.finish_start_element(false) && self.auto_formatting {
            self.write_indent(self.tags.len());
        }
        self.out.push('<');
        self.out.push_str(name);
        self.tags.push(name.to_string());
        self.in_start_element = true;
        self.last_was_start_element = true;
    }

    /// `QXmlStreamWriter::writeEndElement`.
    pub fn write_end_element(&mut self) {
        let Some(name) = self.tags.last().cloned() else {
            return;
        };
        if self.in_start_element {
            self.out.push_str("/>");
            self.in_start_element = false;
            self.last_was_start_element = false;
            self.tags.pop();
            return;
        }
        if !self.finish_start_element(false) && !self.last_was_start_element && self.auto_formatting
        {
            self.write_indent(self.tags.len() - 1);
        }
        self.last_was_start_element = false;
        self.tags.pop();
        self.out.push_str("</");
        self.out.push_str(&name);
        self.out.push('>');
    }

    /// `QXmlStreamWriter::writeCharacters`: `text`, escaped.
    pub fn write_characters(&mut self, text: &str) {
        self.finish_start_element(true);
        escape_into(&mut self.out, text);
    }

    /// `QXmlStreamWriter::writeTextElement`.
    pub fn write_text_element(&mut self, name: &str, text: &str) {
        self.write_start_element(name);
        self.write_characters(text);
        self.write_end_element();
    }

    /// `QXmlStreamWriter::writeEndDocument`: closes every open element.
    pub fn write_end_document(&mut self) {
        while !self.tags.is_empty() {
            self.write_end_element();
        }
        self.out.push('\n');
    }

    /// What was written. For a bytes target, its UTF-8 is the file.
    pub fn into_string(self) -> String {
        self.out
    }
}

/// `writeEscaped(text, escapeWhitespace = false)`.
fn escape_into(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(c),
            '\u{0}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            other => out.push(other),
        }
    }
}
