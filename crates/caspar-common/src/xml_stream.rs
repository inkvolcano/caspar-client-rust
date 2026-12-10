//! The parts of `QXmlStreamReader` the config editor depends on, as a pull
//! parser over a string.
//!
//! `ServerConfigXml::parse` keeps whatever tokens Qt's reader hands it, so the
//! tree it builds (and the file written back from it) depends on details of
//! that reader. These were checked against Qt 6.4:
//!
//! - text between tags is one `Characters` token with entity and character
//!   references resolved; `\r\n` and a lone `\r` become `\n`;
//! - a CDATA section is a token of its own, never "whitespace", even if blank;
//! - "whitespace" is only space, tab, newline and carriage return;
//! - attribute values have their references resolved and each literal tab,
//!   newline, carriage return or `\r\n` turned into one space;
//! - namespace declarations are not attributes, an element's `name()` is its
//!   local name, and an undeclared prefix is an error;
//! - entities declared in an internal DTD subset are expanded (as text);
//! - a second root element is "Extra content at end of document.";
//! - control characters (other than tab, newline and carriage return),
//!   U+FFFE and U+FFFF are refused everywhere, also as character references;
//! - element, end-tag, attribute and processing-instruction names run to the
//!   next of Qt's name delimiters (`fastScanName`); only element names are
//!   then checked ("Invalid XML name.");
//! - a qualified name holds at most one colon and never ends in one: a
//!   second colon, or one right before a delimiter, is left for the next
//!   token (`<a:/>`, `xmlns:="u"`); a processing-instruction target, an
//!   entity name or a reference ends at its first colon; a name past 4,096
//!   UTF-16 units is refused;
//! - element names are checked per UTF-16 unit against XML 1.0's character
//!   tables (`qtcompat::xml_utils`), so NEL, a no-break space, `×` or an
//!   emoji in one is "Invalid XML name.";
//! - the XML declaration is only taken at the very first character; any
//!   other `<?xml ...?>` (after a blank line, a comment or the root) is "XML
//!   declaration not at start of document.", and a processing instruction
//!   with data needs an NCName target;
//! - a `<!DOCTYPE` is taken anywhere, also inside or after the root element.
//!
//! Errors carry Qt's message and the line the reader had reached. The common
//! ones are worded exactly as Qt words them; a few rarer malformations get a
//! message of the same kind but not necessarily the same words.

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token {
    StartElement {
        /// The local name, as `QXmlStreamReader::name()`.
        name: String,
        /// `prefix:name`, as written.
        qualified_name: String,
        /// Qualified name and value, in file order, without namespace
        /// declarations.
        attributes: Vec<(String, String)>,
        /// Every attribute as written, namespace declarations (`xmlns`,
        /// `xmlns:p`) included, in file order.
        all_attributes: Vec<(String, String)>,
    },
    EndElement,
    Characters {
        text: String,
        whitespace: bool,
    },
    Comment(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct XmlError {
    pub message: String,
    pub line: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Prolog,
    Content,
    Epilog,
    Done,
}

pub(crate) struct Reader {
    chars: Vec<char>,
    pos: usize,
    line: usize,
    stage: Stage,
    /// Open elements: qualified name and how many namespace declarations
    /// were in scope before its tag.
    open: Vec<(String, usize)>,
    /// Namespace declarations in scope, prefix (empty for `xmlns`) and URI;
    /// the latest one for a prefix counts.
    namespaces: Vec<(String, String)>,
    entities: HashMap<String, String>,
    pending: Vec<Token>,
}

fn is_xml_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";
const XMLNS_NAMESPACE: &str = "http://www.w3.org/2000/xmlns/";

/// `xmlns` or `xmlns:p`: Qt keeps these out of `attributes()`.
fn is_namespace_declaration(name: &str) -> bool {
    name == "xmlns" || name.starts_with("xmlns:")
}

/// The longest name Qt's `fastScanName` takes, in UTF-16 units.
const NAME_LIMIT: usize = 4096;

fn is_name_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == ':' || (c as u32) >= 0x80
}

fn is_name_char(c: char) -> bool {
    is_name_start(c) || c.is_ascii_digit() || c == '-' || c == '.' || c == '\u{b7}'
}

/// A character Qt's reader refuses anywhere in a document: a control
/// character other than tab, newline and carriage return, or U+FFFE/U+FFFF.
fn is_invalid_char(c: char) -> bool {
    ((c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r')) || matches!(c, '\u{fffe}' | '\u{ffff}')
}

/// Characters that end a name for Qt's `fastScanName`.
fn ends_name(c: char) -> bool {
    matches!(
        c,
        '\n' | ' '
            | '\t'
            | '\r'
            | '&'
            | '#'
            | '\''
            | '"'
            | '<'
            | '>'
            | '['
            | ']'
            | '='
            | '%'
            | '/'
            | ';'
            | '?'
            | '!'
            | '^'
            | '|'
            | ','
            | '('
            | ')'
            | '+'
            | '*'
    )
}

/// Whether Qt's tokenizer makes a "letter" of the character, so the reader
/// goes on to scan a name from it.
fn starts_scanned_name(c: Option<char>) -> bool {
    c.is_some_and(|c| describe_char(Some(c)) == "[a-zA-Z]")
}

/// `QXmlUtils::isNCName` for each part of a qualified name.
fn is_valid_qualified_name(name: &str) -> bool {
    // Per UTF-16 unit against XML 1.0's tables, as Qt checks: no NEL,
    // no-break space, `×` or emoji.
    let valid = qtcompat::xml_utils::is_nc_name;
    match name.split_once(':') {
        Some((prefix, local)) => valid(prefix) && valid(local),
        None => valid(name),
    }
}

/// How Qt names a character it did not expect in its messages: the
/// spelling of the token its tokenizer makes of it (qxmlstream.g). White
/// space is `' '`, digits `[0-9]`, the punctuation the grammar knows is
/// itself, and anything else from U+0020 up is a "letter"; other control
/// characters are a token with no spelling.
fn describe_char(c: Option<char>) -> String {
    match c {
        None => "end of document".to_string(),
        Some(' ' | '\t' | '\n' | '\r') => " ".to_string(),
        Some(c) if c.is_ascii_digit() => "[0-9]".to_string(),
        Some(
            c @ ('<' | '>' | '&' | '#' | '\'' | '"' | '[' | ']' | '(' | ')' | '|' | '=' | '%' | '/'
            | ':' | ';' | ',' | '-' | '+' | '*' | '.' | '?' | '!'),
        ) => c.to_string(),
        Some(c) if (c as u32) < 0x20 || matches!(c, '\u{fffe}' | '\u{ffff}') => String::new(),
        Some(_) => "[a-zA-Z]".to_string(),
    }
}

/// `QXmlUtils::isEncName`: `[A-Za-z] ([A-Za-z0-9._] | '-')*`.
fn is_enc_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

impl Reader {
    pub(crate) fn new(text: &str) -> Self {
        let mut chars: Vec<char> = text.chars().collect();
        if chars.first() == Some(&'\u{feff}') {
            chars.remove(0);
        }
        Self {
            chars,
            pos: 0,
            line: 1,
            stage: Stage::Prolog,
            open: Vec::new(),
            // Qt declares the `xml` prefix up front.
            namespaces: vec![("xml".into(), XML_NAMESPACE.into())],
            entities: HashMap::new(),
            pending: Vec::new(),
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn starts_with(&self, text: &str) -> bool {
        text.chars()
            .enumerate()
            .all(|(i, c)| self.peek_at(i) == Some(c))
    }

    /// Takes one character, counting lines as Qt does (`\r\n` once, a lone
    /// `\r` once, but a `\r` that ends the text not at all: Qt puts it back
    /// to wait for a `\n` that never comes).
    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += 1;
        if c == '\n' || (c == '\r' && self.peek().is_some_and(|next| next != '\n')) {
            self.line += 1;
        }
        Some(c)
    }

    fn advance(&mut self, count: usize) {
        for _ in 0..count {
            self.bump();
        }
    }

    fn error<T>(&self, message: impl Into<String>) -> Result<T, XmlError> {
        Err(XmlError {
            message: message.into(),
            line: self.line,
        })
    }

    fn premature<T>(&self) -> Result<T, XmlError> {
        self.error("Premature end of document.")
    }

    /// Qt reads the token it did not expect before it reports it, so a
    /// newline there already counts. `message` gets the token's spelling.
    fn unexpected<T>(&mut self, message: impl Fn(&str) -> String) -> Result<T, XmlError> {
        let c = self.peek();
        if c.is_none() {
            return self.premature();
        }
        self.bump();
        self.error(message(&describe_char(c)))
    }

    /// Premature end inside a construct Qt scans for its terminator in one
    /// go (`scanUntil`): it puts the line count back to where the scan began.
    fn premature_from<T>(&mut self, line: usize) -> Result<T, XmlError> {
        self.line = line;
        self.premature()
    }

    /// A character `scanUntil` refuses: the error at the line the scan began.
    fn invalid_from<T>(&mut self, line: usize) -> Result<T, XmlError> {
        self.line = line;
        self.error("Invalid XML character.")
    }

    fn skip_space(&mut self) {
        while self.peek().is_some_and(is_xml_space) {
            self.bump();
        }
    }

    /// A name; anything else is Qt's "Expected `wanted`, but got ..." (the
    /// tokens its grammar allowed there).
    fn read_name(&mut self, wanted: &str) -> Result<String, XmlError> {
        match self.peek() {
            Some(c) if is_name_start(c) => {}
            None => return self.premature(),
            Some(_) => {
                return self.unexpected(|got| format!("Expected {wanted}, but got '{got}'."));
            }
        }
        let mut name = String::new();
        while let Some(c) = self.peek().filter(|&c| is_name_char(c)) {
            name.push(c);
            self.bump();
        }
        Ok(name)
    }

    /// A name as Qt's `fastScanName` takes it without a prefix (a
    /// processing-instruction target): every character up to one that ends
    /// a name or a colon.
    fn scan_name(&mut self) -> Result<String, XmlError> {
        self.scan_fast_name(false)
    }

    /// A qualified name (element, end tag, attribute) as Qt's
    /// `fastScanName(&prefix)` takes it: up to one that ends a name, with at
    /// most one colon. A second colon ends the name, and so does a colon
    /// right before a delimiter: it is left for the caller, so `<a:/>` is
    /// "Expected '>' or '/', but got ':'." and `xmlns:=` "Expected '=', but
    /// got ':'.". A name never ends in a colon, so the written file reads
    /// again (fuzz finding).
    fn scan_qualified_name(&mut self) -> Result<String, XmlError> {
        self.scan_fast_name(true)
    }

    fn scan_fast_name(&mut self, prefixed: bool) -> Result<String, XmlError> {
        let mut name = String::new();
        let mut length = 0;
        let mut colon = false;
        while let Some(c) = self.peek().filter(|&c| !ends_name(c)) {
            if c == ':' {
                let before_delimiter = self.peek_at(1).is_none_or(ends_name);
                if !prefixed || colon || before_delimiter {
                    break;
                }
                colon = true;
            }
            name.push(c);
            self.bump();
            // Qt (as Debian/Ubuntu patch 6.4.2) refuses a name past 4,096
            // UTF-16 units, with its own spelling.
            length += c.len_utf16();
            if length > NAME_LIMIT {
                return self.error(
                    "Length of XML attribute name exceeds implemnetation limits (4KiB characters).",
                );
            }
        }
        Ok(name)
    }

    fn expect(&mut self, wanted: char) -> Result<(), XmlError> {
        match self.peek() {
            Some(c) if c == wanted => {
                self.bump();
                Ok(())
            }
            _ => self.unexpected(|got| format!("Expected '{wanted}', but got '{got}'.")),
        }
    }

    /// `&...;` after the `&`: the text it stands for.
    fn read_reference(&mut self) -> Result<String, XmlError> {
        if self.peek() == Some('#') {
            self.bump();
            let hex = self.peek() == Some('x');
            if hex {
                self.bump();
            }
            let mut digits = String::new();
            while let Some(c) = self.peek().filter(|c| {
                if hex {
                    c.is_ascii_hexdigit()
                } else {
                    c.is_ascii_digit()
                }
            }) {
                digits.push(c);
                self.bump();
            }
            self.expect(';')?;
            let value = u32::from_str_radix(&digits, if hex { 16 } else { 10 }).ok();
            return match value.and_then(char::from_u32) {
                Some(c) if c != '\0' && !is_invalid_char(c) => Ok(c.to_string()),
                _ => self.error("Invalid character reference."),
            };
        }
        // Qt scans the name like a processing-instruction target.
        if !starts_scanned_name(self.peek()) {
            return self.unexpected(|got| format!("Expected '#' or '[a-zA-Z]', but got '{got}'."));
        }
        let name = self.scan_name()?;
        self.expect(';')?;
        match name.as_str() {
            "amp" => Ok("&".into()),
            "lt" => Ok("<".into()),
            "gt" => Ok(">".into()),
            "quot" => Ok("\"".into()),
            "apos" => Ok("'".into()),
            _ => match self.entities.get(&name) {
                Some(value) => Ok(value.clone()),
                None => self.error(format!("Entity '{name}' not declared.")),
            },
        }
    }

    fn read_comment(&mut self) -> Result<Token, XmlError> {
        self.advance(4); // <!--
        let start = self.line;
        let mut text = String::new();
        loop {
            if self.starts_with("--") {
                self.advance(2);
                return match self.peek() {
                    Some('>') => {
                        self.bump();
                        Ok(Token::Comment(text))
                    }
                    None => self.premature_from(start),
                    _ => self.unexpected(|got| format!("Expected '>', but got '{got}'.")),
                };
            }
            match self.peek() {
                None => return self.premature_from(start),
                Some(c) if is_invalid_char(c) => return self.invalid_from(start),
                Some('\r') => {
                    self.bump();
                    if self.peek() == Some('\n') {
                        self.bump();
                    }
                    text.push('\n');
                }
                Some(c) => {
                    self.bump();
                    text.push(c);
                }
            }
        }
    }

    fn skip_processing_instruction(&mut self) -> Result<(), XmlError> {
        self.advance(2); // <?
                         // The target is a name Qt scans to the next delimiter; then white
                         // space or the end of the instruction.
        if !starts_scanned_name(self.peek()) {
            return self.unexpected(|got| format!("Expected '[a-zA-Z]', but got '{got}'."));
        }
        let target = self.scan_name()?;
        let with_data = self.peek().is_some_and(is_xml_space);
        if !with_data && self.peek() != Some('?') {
            return self.unexpected(|got| format!("Expected ' ' or '?', but got '{got}'."));
        }
        let start = self.line;
        while !self.starts_with("?>") {
            match self.bump() {
                None => return self.premature_from(start),
                Some(c) if is_invalid_char(c) => return self.invalid_from(start),
                Some(_) => {}
            }
        }
        self.advance(2);
        // Qt checks the target once the instruction is read: `xml` in any
        // case is a declaration out of place (the real one is only taken
        // at the very first character), and with data after it the target
        // must be an NCName.
        let xml = target.eq_ignore_ascii_case("xml");
        if with_data && xml {
            self.error("XML declaration not at start of document.")
        } else if with_data && !qtcompat::xml_utils::is_nc_name(&target) {
            self.error(format!(
                "{target} is an invalid processing instruction name."
            ))
        } else if xml {
            self.error("Invalid processing instruction name.")
        } else {
            Ok(())
        }
    }

    fn read_quoted(&mut self) -> Result<String, XmlError> {
        let quote = match self.peek() {
            Some(q @ ('"' | '\'')) => q,
            _ => return self.unexpected(|got| format!("Expected ''' or '\"', but got '{got}'.")),
        };
        self.bump();
        let mut value = String::new();
        loop {
            match self.bump() {
                None => return self.premature(),
                Some(c) if c == quote => return Ok(value),
                Some(c) => value.push(c),
            }
        }
    }

    /// `<!DOCTYPE ...>`, keeping the general entities of an internal subset.
    fn read_doctype(&mut self) -> Result<(), XmlError> {
        self.advance(9); // <!DOCTYPE
        loop {
            match self.peek() {
                None => return self.premature(),
                Some('>') => {
                    self.bump();
                    return Ok(());
                }
                Some('"' | '\'') => {
                    self.read_quoted()?;
                }
                Some('[') => {
                    self.bump();
                    loop {
                        self.skip_space();
                        if self.peek() == Some(']') {
                            self.bump();
                            break;
                        }
                        if self.starts_with("<!ENTITY") {
                            self.advance(8);
                            self.skip_space();
                            let parameter = self.peek() == Some('%');
                            if parameter {
                                self.bump();
                                self.skip_space();
                            }
                            if !starts_scanned_name(self.peek()) {
                                let wanted = if parameter {
                                    "'[a-zA-Z]'"
                                } else {
                                    "'%' or '[a-zA-Z]'"
                                };
                                return self.unexpected(|got| {
                                    format!("Expected {wanted}, but got '{got}'.")
                                });
                            }
                            let name = self.scan_name()?;
                            if !self.peek().is_some_and(is_xml_space) {
                                return self
                                    .unexpected(|got| format!("Expected ' ', but got '{got}'."));
                            }
                            self.skip_space();
                            if matches!(self.peek(), Some('"' | '\'')) {
                                let value = self.read_quoted()?;
                                if !parameter {
                                    self.entities.entry(name).or_insert(value);
                                }
                            }
                            while self.peek().is_some_and(|c| c != '>') {
                                if matches!(self.peek(), Some('"' | '\'')) {
                                    self.read_quoted()?;
                                } else {
                                    self.bump();
                                }
                            }
                            self.expect('>')?;
                        } else if self.starts_with("<!--") {
                            self.read_comment()?;
                        } else if self.starts_with("<?") {
                            self.skip_processing_instruction()?;
                        } else if self.starts_with("<!") {
                            while self.peek().is_some_and(|c| c != '>') {
                                if matches!(self.peek(), Some('"' | '\'')) {
                                    self.read_quoted()?;
                                } else {
                                    self.bump();
                                }
                            }
                            self.expect('>')?;
                        } else if self.peek().is_none() {
                            return self.premature();
                        } else {
                            let c = self.peek();
                            return self.error(format!("Unexpected '{}'.", describe_char(c)));
                        }
                    }
                }
                Some(_) => {
                    self.bump();
                }
            }
        }
    }

    /// The URI a prefix stands for here (`namespaceForPrefix`).
    fn namespace_for(&self, prefix: &str) -> Option<&str> {
        self.namespaces
            .iter()
            .rev()
            .find(|(p, _)| p == prefix)
            .map(|(_, uri)| uri.as_str())
    }

    /// Takes `xmlns="..."` or `xmlns:p="..."` into scope as Qt does (other
    /// attributes are left alone). False for a declaration Qt calls illegal.
    fn declare_namespace(&mut self, name: &str, value: &str) -> bool {
        let (prefix, legal) = if name == "xmlns" {
            ("", value != XMLNS_NAMESPACE && value != XML_NAMESPACE)
        } else if let Some(prefix) = name.strip_prefix("xmlns:") {
            let legal = (prefix == "xml") == (value == XML_NAMESPACE)
                && value != XMLNS_NAMESPACE
                && !value.is_empty()
                && prefix != "xmlns";
            (prefix, legal)
        } else {
            return true;
        };
        if legal {
            self.namespaces.push((prefix.into(), value.into()));
        }
        legal
    }

    fn read_start_tag(&mut self) -> Result<(), XmlError> {
        self.bump(); // <
                     // The caller has seen a "letter" next (starts_scanned_name).
        let qualified_name = self.scan_qualified_name()?;
        if !is_valid_qualified_name(&qualified_name) {
            return self.error("Invalid XML name.");
        }

        let in_scope = self.namespaces.len();
        let mut raw: Vec<(String, String)> = Vec::new();
        let empty;
        loop {
            let had_space = self.peek().is_some_and(is_xml_space);
            self.skip_space();
            match self.peek() {
                None => return self.premature(),
                Some('>') => {
                    self.bump();
                    empty = false;
                    break;
                }
                Some('/') => {
                    self.bump();
                    self.expect('>')?;
                    empty = true;
                    break;
                }
                c if starts_scanned_name(c) && had_space => {
                    // Qt does not check an attribute's name.
                    let name = self.scan_qualified_name()?;
                    self.skip_space();
                    self.expect('=')?;
                    self.skip_space();
                    let value = self.read_attribute_value()?;
                    // Qt takes a namespace declaration as soon as its value
                    // is read, and refuses an illegal one right there.
                    if !self.declare_namespace(&name, &value) {
                        return self.error("Illegal namespace declaration.");
                    }
                    raw.push((name, value));
                }
                _ => {
                    return self.unexpected(|got| format!("Expected '>' or '/', but got '{got}'."));
                }
            }
        }

        // Qt's `resolveTag`, once the whole tag is read: the element's
        // prefix, then each attribute's prefix and whether an earlier one has
        // the same local name and namespace (so `p:x` and `q:x` clash when
        // both prefixes name one URI). A later error replaces an earlier one;
        // a repeated attribute ends the check.
        let all_attributes = raw.clone();
        let attributes: Vec<(String, String)> = raw
            .into_iter()
            .filter(|(name, _)| !is_namespace_declaration(name))
            .collect();
        let mut error = None;
        if let Some((prefix, _)) = qualified_name.split_once(':') {
            if self.namespace_for(prefix).is_none() {
                error = Some(format!("Namespace prefix '{prefix}' not declared"));
            }
        }
        let mut resolved: Vec<(&str, &str)> = Vec::new();
        for (name, _) in &attributes {
            let (uri, local) = match name.split_once(':') {
                Some((prefix, local)) => match self.namespace_for(prefix) {
                    Some(uri) => (uri, local),
                    None => {
                        error = Some(format!("Namespace prefix '{prefix}' not declared"));
                        ("", local)
                    }
                },
                None => ("", name.as_str()),
            };
            if resolved.contains(&(local, uri)) {
                error = Some(format!("Attribute '{name}' redefined."));
                break;
            }
            resolved.push((local, uri));
        }
        if let Some(error) = error {
            return self.error(error);
        }

        let name = match qualified_name.split_once(':') {
            Some((_, local)) => local.to_string(),
            None => qualified_name.clone(),
        };
        self.pending.push(Token::StartElement {
            name,
            qualified_name: qualified_name.clone(),
            attributes,
            all_attributes,
        });
        self.open.push((qualified_name, in_scope));
        self.stage = Stage::Content;
        if empty {
            self.close_element();
        }
        Ok(())
    }

    fn read_attribute_value(&mut self) -> Result<String, XmlError> {
        let quote = match self.peek() {
            Some(q @ ('"' | '\'')) => q,
            _ => return self.unexpected(|got| format!("Expected ''' or '\"', but got '{got}'.")),
        };
        self.bump();
        let mut value = String::new();
        loop {
            match self.peek() {
                None => return self.premature(),
                Some(c) if c == quote => {
                    self.bump();
                    return Ok(value);
                }
                Some('<') => return self.error("Unexpected '<'."),
                Some(c) if c == '\0' || is_invalid_char(c) => {
                    return self.unexpected(|got| format!("Unexpected '{got}'."));
                }
                Some('&') => {
                    self.bump();
                    value.push_str(&self.read_reference()?);
                }
                Some('\r') => {
                    self.bump();
                    if self.peek() == Some('\n') {
                        self.bump();
                    }
                    value.push(' ');
                }
                Some('\t' | '\n') => {
                    self.bump();
                    value.push(' ');
                }
                Some(c) => {
                    self.bump();
                    value.push(c);
                }
            }
        }
    }

    fn close_element(&mut self) {
        if let Some((_, in_scope)) = self.open.pop() {
            self.namespaces.truncate(in_scope);
        }
        self.pending.push(Token::EndElement);
        if self.open.is_empty() {
            self.stage = Stage::Epilog;
        }
    }

    fn read_end_tag(&mut self) -> Result<(), XmlError> {
        self.advance(2); // </
        if !starts_scanned_name(self.peek()) {
            return self.unexpected(|got| format!("Expected '[a-zA-Z]', but got '{got}'."));
        }
        let name = self.scan_qualified_name()?;
        self.skip_space();
        self.expect('>')?;
        match self.open.last() {
            Some((open, _)) if *open == name => {
                self.close_element();
                Ok(())
            }
            _ => self.error("Opening and ending tag mismatch."),
        }
    }

    fn read_text(&mut self) -> Result<(), XmlError> {
        let mut text = String::new();
        loop {
            match self.peek() {
                None | Some('<') => break,
                Some(c) if c == '\0' || is_invalid_char(c) => {
                    return self.unexpected(|got| format!("Unexpected '{got}'."));
                }
                Some('&') => {
                    self.bump();
                    text.push_str(&self.read_reference()?);
                }
                Some('\r') => {
                    self.bump();
                    if self.peek() == Some('\n') {
                        self.bump();
                    }
                    text.push('\n');
                }
                Some(']') if self.starts_with("]]>") => {
                    self.advance(2);
                    return self.error("Sequence ']]>' not allowed in content.");
                }
                Some(c) => {
                    self.bump();
                    text.push(c);
                }
            }
        }
        // Qt hands out text only once a '<' ends it: text running into the
        // end of the input is never reported, only the premature end.
        if self.peek().is_none() {
            return self.premature();
        }
        if !text.is_empty() {
            let whitespace = text.chars().all(is_xml_space);
            self.pending.push(Token::Characters { text, whitespace });
        }
        Ok(())
    }

    fn read_cdata(&mut self) -> Result<(), XmlError> {
        self.advance(9); // <![CDATA[
        let start = self.line;
        let mut text = String::new();
        while !self.starts_with("]]>") {
            match self.bump() {
                None => return self.premature_from(start),
                Some(c) if is_invalid_char(c) => return self.invalid_from(start),
                Some('\r') => {
                    if self.peek() == Some('\n') {
                        self.bump();
                    }
                    text.push('\n');
                }
                Some(c) => text.push(c),
            }
        }
        self.advance(3);
        self.pending.push(Token::Characters {
            text,
            whitespace: false,
        });
        Ok(())
    }

    /// `<?xml ...?>` at the very start: `xml_decl` in qxmlstream.g, then the
    /// checks of `startDocument()`. The text is already decoded, so Qt locks
    /// the encoding and only checks that its name is well formed.
    fn read_xml_declaration(&mut self) -> Result<(), XmlError> {
        self.advance(5); // <?xml
        self.skip_space();
        if !self.starts_with("version") {
            let rest: String = self.chars[self.pos..].iter().collect();
            if "version".starts_with(&rest) {
                return self.premature();
            }
            return self.unexpected(|got| format!("Expected 'version', but got '{got}'."));
        }
        self.advance(7);
        self.skip_space();
        self.expect('=')?;
        self.skip_space();
        let version = self.read_quoted()?;
        let mut attributes = Vec::new();
        loop {
            let had_space = self.peek().is_some_and(is_xml_space);
            self.skip_space();
            match self.peek() {
                Some('?') => {
                    self.bump();
                    self.expect('>')?;
                    break;
                }
                Some(c) if is_name_start(c) && had_space => {
                    let name = self.read_name("'[a-zA-Z]'")?;
                    self.skip_space();
                    self.expect('=')?;
                    self.skip_space();
                    let value = self.read_quoted()?;
                    attributes.push((name, value));
                }
                _ => return self.unexpected(|got| format!("Expected '?', but got '{got}'.")),
            }
        }

        if version != "1.0" {
            return self.error(if version.contains(' ') {
                "Invalid XML version string."
            } else {
                "Unsupported XML version."
            });
        }
        let mut has_standalone = false;
        for (key, value) in attributes {
            let mut problem = None;
            if key == "encoding" {
                if has_standalone {
                    problem = Some(
                        "The standalone pseudo attribute must appear after the encoding."
                            .to_string(),
                    );
                }
                if !is_enc_name(&value) {
                    problem = Some(format!("{value} is an invalid encoding name."));
                }
            } else if key == "standalone" {
                has_standalone = true;
                if value != "yes" && value != "no" {
                    problem = Some("Standalone accepts only yes or no.".to_string());
                }
            } else {
                problem = Some("Invalid attribute in XML declaration.".to_string());
            }
            if let Some(problem) = problem {
                return self.error(problem);
            }
        }
        Ok(())
    }

    /// `<!-` not followed by a second dash: Qt has read `<!` and a dash of
    /// a comment start, and wants the other.
    fn read_broken_comment_start(&mut self) -> Result<(), XmlError> {
        self.advance(3);
        self.unexpected(|got| format!("Expected '-', but got '{got}'."))
    }

    /// `<!` that starts none of the constructs allowed here. Input ending
    /// inside a longer keyword is a premature end; otherwise Qt names the
    /// token it got instead (`[CDATA[` is one token, so outside an element
    /// it is named whole).
    fn bad_bang<T>(&mut self, wanted: &str) -> Result<T, XmlError> {
        self.advance(2); // <!
        let rest: String = self.chars[self.pos..].iter().collect();
        if ["DOCTYPE", "[CDATA["]
            .iter()
            .any(|keyword| keyword.starts_with(rest.as_str()) && rest.len() < keyword.len())
        {
            self.advance(rest.chars().count());
            return self.premature();
        }
        if self.starts_with("[CDATA[") {
            self.advance(7);
            return self.error(format!("{wanted}, but got '[CDATA['."));
        }
        self.unexpected(|got| format!("{wanted}, but got '{got}'."))
    }

    fn step(&mut self) -> Result<(), XmlError> {
        match self.stage {
            Stage::Done => Ok(()),
            Stage::Prolog | Stage::Epilog => {
                self.skip_space();
                if self.peek().is_none() {
                    if self.stage == Stage::Prolog {
                        return self.premature();
                    }
                    self.stage = Stage::Done;
                    return Ok(());
                }
                if self.pos == 0
                    && self.starts_with("<?xml")
                    && self.peek_at(5).is_some_and(is_xml_space)
                {
                    self.read_xml_declaration()
                } else if self.starts_with("<!--") {
                    let comment = self.read_comment()?;
                    self.pending.push(comment);
                    Ok(())
                } else if self.starts_with("<!-") {
                    self.read_broken_comment_start()
                } else if self.starts_with("<!DOCTYPE") && self.peek_at(9).is_none_or(is_xml_space)
                {
                    // Qt takes a DOCTYPE after the root element too.
                    self.read_doctype()
                } else if self.starts_with("<!") {
                    self.bad_bang("Expected '-' or 'DOCTYPE'")
                } else if self.starts_with("<?") {
                    self.skip_processing_instruction()
                } else if self.peek() == Some('<') && !starts_scanned_name(self.peek_at(1)) {
                    self.bump();
                    self.unexpected(|got| {
                        format!("Expected '?', '!', or '[a-zA-Z]', but got '{got}'.")
                    })
                } else if self.stage == Stage::Epilog {
                    self.error("Extra content at end of document.")
                } else if self.peek() == Some('<') {
                    self.read_start_tag()
                } else {
                    self.error("Start tag expected.")
                }
            }
            Stage::Content => {
                if self.peek().is_none() {
                    return self.premature();
                }
                if self.starts_with("</") {
                    self.read_end_tag()
                } else if self.starts_with("<!--") {
                    let comment = self.read_comment()?;
                    self.pending.push(comment);
                    Ok(())
                } else if self.starts_with("<!-") {
                    self.read_broken_comment_start()
                } else if self.starts_with("<![CDATA[") {
                    self.read_cdata()
                } else if self.starts_with("<!DOCTYPE") && self.peek_at(9).is_none_or(is_xml_space)
                {
                    // Qt takes a DOCTYPE inside an element too.
                    self.read_doctype()
                } else if self.starts_with("<!") {
                    self.bad_bang("Expected '-', '[CDATA[', or 'DOCTYPE'")
                } else if self.starts_with("<?") {
                    self.skip_processing_instruction()
                } else if self.peek() == Some('<') {
                    if starts_scanned_name(self.peek_at(1)) {
                        self.read_start_tag()
                    } else {
                        self.bump();
                        self.unexpected(|got| format!("Unexpected '{got}'."))
                    }
                } else {
                    self.read_text()
                }
            }
        }
    }

    /// The next token, `Ok(None)` at the end of the document.
    pub(crate) fn next_token(&mut self) -> Result<Option<Token>, XmlError> {
        loop {
            if !self.pending.is_empty() {
                return Ok(Some(self.pending.remove(0)));
            }
            if self.stage == Stage::Done {
                return Ok(None);
            }
            self.step()?;
        }
    }
}

#[cfg(test)]
mod mutants_tests {
    //! Added by mutation testing (item 363, oracle/common_mutants/xml_probe.cpp);
    //! QXmlStreamReader 6.4 reads the
    //! same document as StartElement(_a)[_b=1] StartElement(_c) EndElement
    //! EndElement, and refuses ':' at the start of an element name.
    use super::*;

    fn tokens(text: &str) -> Result<Vec<Token>, XmlError> {
        let mut reader = Reader::new(text);
        let mut out = Vec::new();
        while let Some(token) = reader.next_token()? {
            out.push(token);
        }
        Ok(out)
    }

    #[test]
    fn names_may_start_with_an_underscore() {
        let read = tokens("<_a _b='1'><_c/></_a>").unwrap();
        match &read[0] {
            Token::StartElement {
                name, attributes, ..
            } => {
                assert_eq!(name, "_a");
                assert_eq!(attributes, &[("_b".to_string(), "1".to_string())]);
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(&read[1], Token::StartElement { name, .. } if name == "_c"));
        assert_eq!(read.len(), 4);
        assert_eq!(
            tokens("<:a/>").unwrap_err().message,
            "Expected '?', '!', or '[a-zA-Z]', but got ':'."
        );
    }

    fn hex(s: &str) -> String {
        s.bytes().map(|b| format!("{b:02x}")).collect()
    }

    /// Edge cases read by QXmlStreamReader 6.4 (oracle/common_mutants/
    /// xml_edge_probe.cpp): tokens, error text and error line must match.
    #[test]
    fn edge_cases_read_like_qt() {
        let golden = include_str!("../tests/golden/xml_edge/golden.txt");
        let mut diffs = Vec::new();
        for line in golden.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            let bytes: Vec<u8> = (0..f[0].len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&f[0][i..i + 2], 16).unwrap())
                .collect();
            let input = String::from_utf8(bytes).unwrap();
            let mut reader = Reader::new(&input);
            let mut out = Vec::new();
            let error = loop {
                match reader.next_token() {
                    Ok(None) => break None,
                    Ok(Some(token)) => out.push(match token {
                        Token::StartElement {
                            qualified_name,
                            attributes,
                            ..
                        } => {
                            let mut t = format!("S({})", hex(&qualified_name));
                            for (k, v) in attributes {
                                t += &format!("[{}={}]", hex(&k), hex(&v));
                            }
                            t
                        }
                        Token::EndElement => "E".to_string(),
                        Token::Characters { text, .. } => format!("C({})", hex(&text)),
                        Token::Comment(text) => format!("M({})", hex(&text)),
                    }),
                    Err(e) => break Some(e),
                }
            };
            let got = format!(
                "{}\t{}\t{}\t{}",
                f[0],
                out.join(" "),
                error.as_ref().map(|e| hex(&e.message)).unwrap_or_default(),
                error.as_ref().map_or(0, |e| e.line)
            );
            if got != line {
                diffs.push(format!("{input:?}\n  qt:   {line}\n  port: {got}"));
            }
        }
        assert!(diffs.is_empty(), "{}", diffs.join("\n"));
    }
}
