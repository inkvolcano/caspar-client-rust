//! How the client reads XML: `boost::property_tree::read_xml` on a `wptree`,
//! which is RapidXML (the copy Boost 1.83 ships) building a property tree.
//!
//! Every rundown, clipboard paste, undo snapshot and clone-group sync goes
//! through this, so its quirks are the client's: numeric character references
//! come out as the bytes of their UTF-8 encoding, one character each (`&#233;`
//! reads as `Ã©`); closing tags are not checked against their opening tag;
//! an unknown entity is kept as text; whitespace-only text between elements is
//! dropped but text next to other text keeps its spaces. The parser works on a
//! buffer of characters and writes terminators into it as it goes, exactly as
//! RapidXML does, because the line number in an error message is counted over
//! that modified buffer.
//!
//! The typed getters reproduce Boost's `stream_translator`: a `std::wistringstream`
//! in the classic locale, `>>` into the type, and nothing but whitespace after.

use std::fmt;

/// A node: its text and its children, in document order. Attributes are a
/// `<xmlattr>` child and comments `<xmlcomment>` children, as in Boost.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ptree {
    /// Data.
    pub data: String,
    /// Child items.
    pub children: Vec<(String, Ptree)>,
}

/// What `read_xml` or a `get` without a default throws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PtreeError {
    /// `xml_parser_error`: the message and the 1-based line it was found on.
    Parse {
        /// The parser's message.
        message: String,
        /// 1-based line of the error.
        line: usize,
    },
    /// `ptree_bad_path`.
    NoSuchNode(String),
    /// `ptree_bad_data`; the type is named as GCC's `typeid().name()` does.
    BadData(&'static str),
}

impl fmt::Display for PtreeError {
    /// `what()`, word for word.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PtreeError::Parse { message, line } => {
                write!(f, "<unspecified file>({line}): {message}")
            }
            PtreeError::NoSuchNode(path) => write!(f, "No such node ({path})"),
            PtreeError::BadData(type_name) => {
                write!(f, "conversion of data to type \"{type_name}\" failed")
            }
        }
    }
}

impl std::error::Error for PtreeError {}

impl Ptree {
    /// Creates a `Ptree` with the original's defaults.
    pub fn new() -> Self {
        Ptree::default()
    }

    /// `pt.count(key)`.
    pub fn count(&self, key: &str) -> usize {
        self.children.iter().filter(|(k, _)| k == key).count()
    }

    /// The first child with this key, which is what `get` and `get_child` find.
    pub fn child(&self, key: &str) -> Option<&Ptree> {
        self.children.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// `pt.get_child(key)`.
    pub fn get_child(&self, key: &str) -> Result<&Ptree, PtreeError> {
        self.child(key)
            .ok_or_else(|| PtreeError::NoSuchNode(key.to_string()))
    }

    /// `QString::fromStdWString(pt.get(key, L"default"))`, as every string
    /// the client reads is taken: the text as Boost read it, less one leading
    /// U+FEFF (see [`from_std_wstring`]).
    pub fn get_str(&self, key: &str, default: &str) -> String {
        match self.child(key) {
            Some(child) => from_std_wstring(&child.data),
            None => default.to_string(),
        }
    }

    /// `QString::fromStdWString(pt.get<std::wstring>(key))`.
    pub fn try_str(&self, key: &str) -> Result<String, PtreeError> {
        Ok(from_std_wstring(&self.get_child(key)?.data))
    }

    /// `pt.get(key, int)`: the default when missing or not an int.
    pub fn get_i32(&self, key: &str, default: i32) -> i32 {
        self.child(key)
            .and_then(|c| parse_i32(&c.data))
            .unwrap_or(default)
    }

    /// `pt.get<int>(key)`.
    pub fn try_i32(&self, key: &str) -> Result<i32, PtreeError> {
        parse_i32(&self.get_child(key)?.data).ok_or(PtreeError::BadData("i"))
    }

    /// The boolean at `key`, or `default` when it is missing or not a boolean.
    pub fn get_bool(&self, key: &str, default: bool) -> bool {
        self.child(key)
            .and_then(|c| parse_bool(&c.data))
            .unwrap_or(default)
    }

    /// The boolean at `key`, or an error when it is missing or not a boolean.
    pub fn try_bool(&self, key: &str) -> Result<bool, PtreeError> {
        parse_bool(&self.get_child(key)?.data).ok_or(PtreeError::BadData("b"))
    }

    /// The `f32` at `key`, or `default` when it is missing or not a number.
    pub fn get_f32(&self, key: &str, default: f32) -> f32 {
        self.child(key)
            .and_then(|c| parse_f32(&c.data))
            .unwrap_or(default)
    }

    /// The `f64` at `key`, or `default` when it is missing or not a number.
    pub fn get_f64(&self, key: &str, default: f64) -> f64 {
        self.child(key)
            .and_then(|c| parse_f64(&c.data))
            .unwrap_or(default)
    }

    /// `pt.put(key, value)` for a single-level key: replaces the first child
    /// with this key, or adds one.
    pub fn put(&mut self, key: &str, value: &str) {
        match self.children.iter_mut().find(|(k, _)| k == key) {
            Some((_, child)) => child.data = value.to_string(),
            None => self.children.push((
                key.to_string(),
                Ptree {
                    data: value.to_string(),
                    children: Vec::new(),
                },
            )),
        }
    }
}

// ------------------------------------------------------------------ values

/// `std::isspace` for `wchar_t` in the classic locale.
fn is_stream_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r')
}

/// The stream must hold nothing but whitespace after the value.
fn only_space(rest: &[char]) -> bool {
    rest.iter().all(|&c| is_stream_space(c))
}

fn skip_space(chars: &[char], mut pos: usize) -> usize {
    while pos < chars.len() && is_stream_space(chars[pos]) {
        pos += 1;
    }
    pos
}

/// `num_get` for a signed integer in base 10: where it stopped, and the value
/// if it read one that fits.
fn extract_integer(chars: &[char], start: usize) -> (usize, Option<i128>) {
    let mut pos = skip_space(chars, start);
    let mut negative = false;
    if pos < chars.len() && (chars[pos] == '+' || chars[pos] == '-') {
        negative = chars[pos] == '-';
        pos += 1;
    }
    let digits_start = pos;
    let mut value: i128 = 0;
    while pos < chars.len() && chars[pos].is_ascii_digit() {
        value = (value * 10 + chars[pos].to_digit(10).unwrap() as i128).min(i128::MAX / 100);
        pos += 1;
    }
    if pos == digits_start {
        return (pos, None);
    }
    (pos, Some(if negative { -value } else { value }))
}

/// `QString::fromStdWString`: Qt decodes the wide string as UTF-32 (UTF-16
/// where `wchar_t` is 16 bits) with a decoder that drops one leading byte
/// order mark, so a value that starts with U+FEFF loses it (one only). Found
/// by the rundown XML differential test (item 166); checked on Qt 6.4.2.
pub fn from_std_wstring(data: &str) -> String {
    data.strip_prefix('\u{FEFF}').unwrap_or(data).to_string()
}

/// `get<int>`: whitespace around it allowed, nothing else.
pub fn parse_i32(text: &str) -> Option<i32> {
    let chars: Vec<char> = text.chars().collect();
    let (pos, value) = extract_integer(&chars, 0);
    let value = i32::try_from(value?).ok()?;
    only_space(&chars[pos..]).then_some(value)
}

/// `get<bool>`: first as a number, which must be 0 or 1, and if that fails,
/// from where it failed, as the words `true` or `false` (case matters).
pub fn parse_bool(text: &str) -> Option<bool> {
    let chars: Vec<char> = text.chars().collect();
    let (pos, number) = extract_integer(&chars, 0);
    let (pos, value) = match number {
        Some(0) => (pos, Some(false)),
        Some(1) => (pos, Some(true)),
        // A number other than 0 or 1 fails, and the words are tried on what
        // is left after it: nothing that can match.
        Some(_) => (pos, None),
        None => {
            let at = skip_space(&chars, pos);
            let rest: String = chars[at..].iter().collect();
            if rest.starts_with("true") {
                (at + 4, Some(true))
            } else if rest.starts_with("false") {
                (at + 5, Some(false))
            } else {
                (at, None)
            }
        }
    };
    let value = value?;
    only_space(&chars[pos..]).then_some(value)
}

/// What `num_get` collects for a floating-point value before handing it to
/// `strtod`: a sign, digits with at most one point, then an exponent only
/// after some mantissa.
fn extract_float(chars: &[char]) -> (usize, String) {
    let mut pos = skip_space(chars, 0);
    let mut collected = String::new();
    if pos < chars.len() && (chars[pos] == '+' || chars[pos] == '-') {
        collected.push(chars[pos]);
        pos += 1;
    }
    let mut found_mantissa = false;
    let mut found_point = false;
    let mut found_exponent = false;
    while pos < chars.len() {
        let c = chars[pos];
        if c.is_ascii_digit() {
            collected.push(c);
            found_mantissa = true;
        } else if c == '.' && !found_point && !found_exponent {
            collected.push(c);
            found_point = true;
        } else if (c == 'e' || c == 'E') && !found_exponent && found_mantissa {
            collected.push(c);
            found_exponent = true;
            if pos + 1 < chars.len() && (chars[pos + 1] == '+' || chars[pos + 1] == '-') {
                pos += 1;
                collected.push(chars[pos]);
            }
        } else {
            break;
        }
        pos += 1;
    }
    (pos, collected)
}

/// `strtod`'s grammar for what `extract_float` collects: the whole of it must
/// be a number.
fn valid_float_text(text: &str) -> bool {
    let body = text.trim_start_matches(['+', '-']);
    let (mantissa, exponent) = match body.find(['e', 'E']) {
        Some(at) => (&body[..at], Some(&body[at + 1..])),
        None => (body, None),
    };
    if !mantissa.chars().any(|c| c.is_ascii_digit()) {
        return false;
    }
    match exponent {
        Some(e) => {
            let digits = e.trim_start_matches(['+', '-']);
            !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
        }
        None => true,
    }
}

/// `get<float>`: `strtof`, refused when it overflows; underflow is accepted.
pub fn parse_f32(text: &str) -> Option<f32> {
    let chars: Vec<char> = text.chars().collect();
    let (pos, collected) = extract_float(&chars);
    if !valid_float_text(&collected) || !only_space(&chars[pos..]) {
        return None;
    }
    let value: f32 = collected.parse().ok()?;
    // The original never gives a negative zero: `-0`, `-.0` and `-1e-400`
    // all read as 0 (get.golden).
    let value = if value == 0.0 { 0.0 } else { value };
    value.is_finite().then_some(value)
}

/// `get<double>`.
pub fn parse_f64(text: &str) -> Option<f64> {
    let chars: Vec<char> = text.chars().collect();
    let (pos, collected) = extract_float(&chars);
    if !valid_float_text(&collected) || !only_space(&chars[pos..]) {
        return None;
    }
    let value: f64 = collected.parse().ok()?;
    // The original never gives a negative zero: `-0`, `-.0` and `-1e-400`
    // all read as 0 (get.golden).
    let value = if value == 0.0 { 0.0 } else { value };
    value.is_finite().then_some(value)
}

// ------------------------------------------------------------------ parser

/// RapidXML's character classes. Anything above 127 counts as `z`.
fn class(c: u32) -> u8 {
    if c > 127 {
        b'z'
    } else {
        c as u8
    }
}

fn is_whitespace(c: u32) -> bool {
    matches!(class(c), b'\t' | b'\n' | b'\r' | b' ')
}

fn is_node_name(c: u32) -> bool {
    !matches!(
        class(c),
        0 | b'\t' | b'\n' | b'\r' | b' ' | b'/' | b'>' | b'?'
    )
}

fn is_attribute_name(c: u32) -> bool {
    !matches!(
        class(c),
        0 | b'\t' | b'\n' | b'\r' | b' ' | b'!' | b'/' | b'<' | b'=' | b'>' | b'?'
    )
}

fn is_text(c: u32) -> bool {
    !matches!(class(c), 0 | b'<')
}

fn is_text_pure(c: u32) -> bool {
    !matches!(class(c), 0 | b'&' | b'<')
}

fn is_attribute_value(c: u32, quote: u32) -> bool {
    c != 0 && c != quote
}

fn is_attribute_value_pure(c: u32, quote: u32) -> bool {
    c != 0 && c != quote && c != '&' as u32
}

/// RapidXML reads a digit through `static_cast<unsigned char>`: the low byte.
fn digit(c: u32) -> Option<u32> {
    match (c & 0xff) as u8 {
        d @ b'0'..=b'9' => Some((d - b'0') as u32),
        d @ b'a'..=b'f' => Some((d - b'a' + 10) as u32),
        d @ b'A'..=b'F' => Some((d - b'A' + 10) as u32),
        _ => None,
    }
}

#[derive(Debug)]
enum NodeKind {
    Element {
        name: (usize, usize),
        attributes: Vec<((usize, usize), (usize, usize))>,
        children: Vec<Node>,
    },
    Data((usize, usize)),
    Comment((usize, usize)),
}

#[derive(Debug)]
struct Node {
    kind: NodeKind,
}

struct Parser {
    buf: Vec<u32>,
    /// Elements open at the current position.
    depth: usize,
}

/// How deep elements may nest. A rundown nests about ten levels; RapidXML has
/// no limit and recurses once per level, so a few hundred kilobytes of nested
/// tags overflowed the stack and aborted the client (the original crashes the
/// same way). Deeper input is an error, which also keeps building the tree and
/// dropping it bounded.
pub const MAX_DEPTH: usize = 256;

type Fail = (String, usize);

fn fail<T>(message: &str, at: usize) -> Result<T, Fail> {
    Err((message.to_string(), at))
}

impl Parser {
    fn at(&self, i: usize) -> u32 {
        self.buf.get(i).copied().unwrap_or(0)
    }

    fn is(&self, i: usize, c: char) -> bool {
        self.at(i) == c as u32
    }

    fn skip(&self, mut i: usize, pred: impl Fn(u32) -> bool) -> usize {
        while pred(self.at(i)) {
            i += 1;
        }
        i
    }

    /// `insert_coded_character` without `parse_no_utf8`: the UTF-8 bytes,
    /// one character each.
    fn insert_coded(&mut self, dest: &mut usize, code: u64, at: usize) -> Result<(), Fail> {
        let mut bytes = [0u32; 4];
        let count = if code < 0x80 {
            bytes[0] = code as u32;
            1
        } else if code < 0x800 {
            bytes[1] = ((code | 0x80) & 0xbf) as u32;
            bytes[0] = ((code >> 6) | 0xc0) as u32 & 0xff;
            2
        } else if code < 0x10000 {
            bytes[2] = ((code | 0x80) & 0xbf) as u32;
            bytes[1] = (((code >> 6) | 0x80) & 0xbf) as u32;
            bytes[0] = ((code >> 12) | 0xe0) as u32 & 0xff;
            3
        } else if code < 0x110000 {
            bytes[3] = ((code | 0x80) & 0xbf) as u32;
            bytes[2] = (((code >> 6) | 0x80) & 0xbf) as u32;
            bytes[1] = (((code >> 12) | 0x80) & 0xbf) as u32;
            bytes[0] = ((code >> 18) | 0xf0) as u32 & 0xff;
            4
        } else {
            return fail("invalid numeric character entity", at);
        };
        for &b in &bytes[..count] {
            self.buf[*dest] = b;
            *dest += 1;
        }
        Ok(())
    }

    /// `skip_and_expand_character_refs`: entities replaced in place. Returns
    /// the new end of the value and moves `text` past the source.
    fn expand(
        &mut self,
        text: &mut usize,
        stop: &dyn Fn(u32) -> bool,
        pure: &dyn Fn(u32) -> bool,
    ) -> Result<usize, Fail> {
        let mut src = self.skip(*text, pure);
        let mut dest = src;
        while stop(self.at(src)) {
            if self.is(src, '&') {
                let next = self.at(src + 1);
                let m = |p: &Parser, s: &str| {
                    s.chars()
                        .enumerate()
                        .all(|(i, c)| p.at(src + 2 + i) == c as u32)
                };
                let replacement = match char::from_u32(next) {
                    Some('a') if m(self, "mp;") => Some(('&', 5)),
                    Some('a') if m(self, "pos;") => Some(('\'', 6)),
                    Some('q') if m(self, "uot;") => Some(('"', 6)),
                    Some('g') if m(self, "t;") => Some(('>', 4)),
                    Some('l') if m(self, "t;") => Some(('<', 4)),
                    _ => None,
                };
                if let Some((c, len)) = replacement {
                    self.buf[dest] = c as u32;
                    dest += 1;
                    src += len;
                    continue;
                }
                if next == '#' as u32 {
                    let (radix, mut s) = if self.is(src + 2, 'x') {
                        (16u64, src + 3)
                    } else {
                        (10u64, src + 2)
                    };
                    let mut code: u64 = 0;
                    // The digit table is the hexadecimal one for both, so
                    // `&#1a;` is 1 * 10 + 10.
                    while let Some(d) = digit(self.at(s)) {
                        code = code.wrapping_mul(radix).wrapping_add(d as u64);
                        s += 1;
                    }
                    let at = dest;
                    self.insert_coded(&mut dest, code, at)?;
                    if self.is(s, ';') {
                        src = s + 1;
                    } else {
                        return fail("expected ;", s);
                    }
                    continue;
                }
            }
            self.buf[dest] = self.buf[src];
            dest += 1;
            src += 1;
        }
        *text = src;
        Ok(dest)
    }

    fn parse_document(&mut self) -> Result<Vec<Node>, Fail> {
        let mut text = 0;
        // parse_bom for wchar_t.
        if self.at(0) == 0xfeff {
            text = 1;
        }
        let mut nodes = Vec::new();
        loop {
            text = self.skip(text, is_whitespace);
            if self.at(text) == 0 {
                break;
            }
            if self.is(text, '<') {
                text += 1;
                if let Some(node) = self.parse_node(&mut text)? {
                    nodes.push(node);
                }
            } else {
                return fail("expected <", text);
            }
        }
        Ok(nodes)
    }

    fn parse_node(&mut self, text: &mut usize) -> Result<Option<Node>, Fail> {
        let t = *text;
        if self.is(t, '?') {
            *text += 1;
            // Declarations and processing instructions are skipped alike.
            // (RapidXML first steps over a "xml " that opens a declaration;
            // the search for "?>" below passes it the same way.)
            while !(self.is(*text, '?') && self.is(*text + 1, '>')) {
                if self.at(*text) == 0 {
                    return fail("unexpected end of data", *text);
                }
                *text += 1;
            }
            *text += 2;
            return Ok(None);
        }
        if self.is(t, '!') {
            let seq = |p: &Parser, s: &str| {
                s.chars()
                    .enumerate()
                    .all(|(i, c)| p.at(t + 1 + i) == c as u32)
            };
            if seq(self, "--") {
                *text += 3;
                return self.parse_comment(text).map(Some);
            }
            if seq(self, "[CDATA[") {
                *text += 8;
                return self.parse_cdata(text).map(Some);
            }
            if seq(self, "DOCTYPE") && is_whitespace(self.at(t + 8)) {
                *text += 9;
                self.parse_doctype(text)?;
                return Ok(None);
            }
            *text += 1;
            while !self.is(*text, '>') {
                if self.at(*text) == 0 {
                    return fail("unexpected end of data", *text);
                }
                *text += 1;
            }
            *text += 1;
            return Ok(None);
        }
        self.parse_element(text).map(Some)
    }

    fn parse_comment(&mut self, text: &mut usize) -> Result<Node, Fail> {
        let val = *text;
        while !(self.is(*text, '-') && self.is(*text + 1, '-') && self.is(*text + 2, '>')) {
            if self.at(*text) == 0 {
                return fail("unexpected end of data", *text);
            }
            *text += 1;
        }
        let end = *text;
        self.buf[end] = 0;
        *text += 3;
        Ok(Node {
            kind: NodeKind::Comment((val, end)),
        })
    }

    fn parse_cdata(&mut self, text: &mut usize) -> Result<Node, Fail> {
        let val = *text;
        while !(self.is(*text, ']') && self.is(*text + 1, ']') && self.is(*text + 2, '>')) {
            if self.at(*text) == 0 {
                return fail("unexpected end of data", *text);
            }
            *text += 1;
        }
        let end = *text;
        self.buf[end] = 0;
        *text += 3;
        Ok(Node {
            kind: NodeKind::Data((val, end)),
        })
    }

    fn parse_doctype(&mut self, text: &mut usize) -> Result<(), Fail> {
        while !self.is(*text, '>') {
            match self.at(*text) {
                0 => return fail("unexpected end of data", *text),
                c if c == '[' as u32 => {
                    *text += 1;
                    let mut depth = 1;
                    while depth > 0 {
                        match self.at(*text) {
                            0 => return fail("unexpected end of data", *text),
                            c if c == '[' as u32 => depth += 1,
                            c if c == ']' as u32 => depth -= 1,
                            _ => {}
                        }
                        *text += 1;
                    }
                }
                _ => *text += 1,
            }
        }
        *text += 1;
        Ok(())
    }

    fn parse_element(&mut self, text: &mut usize) -> Result<Node, Fail> {
        if self.depth >= MAX_DEPTH {
            return fail("elements nested too deeply", *text);
        }
        self.depth += 1;
        let element = self.parse_element_at_depth(text);
        self.depth -= 1;
        element
    }

    fn parse_element_at_depth(&mut self, text: &mut usize) -> Result<Node, Fail> {
        let n = *text;
        *text = self.skip(*text, is_node_name);
        if *text == n {
            return fail("expected element name", *text);
        }
        let name = (n, *text);
        *text = self.skip(*text, is_whitespace);
        let attributes = self.parse_attributes(text)?;
        let mut children = Vec::new();
        if self.is(*text, '>') {
            *text += 1;
            self.parse_contents(text, &mut children)?;
        } else if self.is(*text, '/') {
            *text += 1;
            if !self.is(*text, '>') {
                return fail("expected >", *text);
            }
            *text += 1;
        } else {
            return fail("expected >", *text);
        }
        self.buf[name.1] = 0;
        Ok(Node {
            kind: NodeKind::Element {
                name,
                attributes,
                children,
            },
        })
    }

    #[allow(clippy::type_complexity)]
    fn parse_attributes(
        &mut self,
        text: &mut usize,
    ) -> Result<Vec<((usize, usize), (usize, usize))>, Fail> {
        let mut attributes = Vec::new();
        while is_attribute_name(self.at(*text)) {
            let n = *text;
            *text += 1;
            *text = self.skip(*text, is_attribute_name);
            let name = (n, *text);
            *text = self.skip(*text, is_whitespace);
            if !self.is(*text, '=') {
                return fail("expected =", *text);
            }
            *text += 1;
            self.buf[name.1] = 0;
            *text = self.skip(*text, is_whitespace);
            let quote = self.at(*text);
            if quote != '\'' as u32 && quote != '"' as u32 {
                return fail("expected ' or \"", *text);
            }
            *text += 1;
            let val = *text;
            let end = self.expand(text, &move |c| is_attribute_value(c, quote), &move |c| {
                is_attribute_value_pure(c, quote)
            })?;
            if self.at(*text) != quote {
                return fail("expected ' or \"", *text);
            }
            *text += 1;
            self.buf[end] = 0;
            attributes.push((name, (val, end)));
            *text = self.skip(*text, is_whitespace);
        }
        Ok(attributes)
    }

    fn parse_contents(&mut self, text: &mut usize, children: &mut Vec<Node>) -> Result<(), Fail> {
        loop {
            let contents_start = *text;
            let mut next = self.at(*text);
            loop {
                if next == '<' as u32 {
                    if self.is(*text + 1, '/') {
                        *text += 2;
                        *text = self.skip(*text, is_node_name);
                        *text = self.skip(*text, is_whitespace);
                        if !self.is(*text, '>') {
                            return fail("expected >", *text);
                        }
                        *text += 1;
                        return Ok(());
                    }
                    *text += 1;
                    if let Some(child) = self.parse_node(text)? {
                        children.push(child);
                    }
                    break;
                } else if next == 0 {
                    return fail("unexpected end of data", *text);
                } else {
                    // parse_and_append_data, without trimming: from the start
                    // of the contents, whitespace included.
                    *text = contents_start;
                    let val = *text;
                    let end = self.expand(text, &is_text, &is_text_pure)?;
                    children.push(Node {
                        kind: NodeKind::Data((val, end)),
                    });
                    next = self.at(*text);
                    self.buf[end] = 0;
                    // Straight back to the switch, as RapidXML's goto does.
                    continue;
                }
            }
        }
    }

    fn string(&self, (start, end): (usize, usize)) -> String {
        self.buf[start..end]
            .iter()
            .map(|&c| char::from_u32(c).unwrap_or('\u{fffd}'))
            .collect()
    }

    /// A name is read as a C string: up to the first terminator.
    fn c_string(&self, (start, _): (usize, usize)) -> String {
        self.buf[start..]
            .iter()
            .take_while(|&&c| c != 0)
            .map(|&c| char::from_u32(c).unwrap_or('\u{fffd}'))
            .collect()
    }

    /// `read_xml_node`.
    fn build(&self, node: &Node, parent: &mut Ptree) {
        match &node.kind {
            NodeKind::Element {
                name,
                attributes,
                children,
            } => {
                let mut pt = Ptree::new();
                if !attributes.is_empty() {
                    let mut attrs = Ptree::new();
                    for (n, v) in attributes {
                        attrs.children.push((
                            self.c_string(*n),
                            Ptree {
                                data: self.string(*v),
                                children: Vec::new(),
                            },
                        ));
                    }
                    pt.children.push(("<xmlattr>".to_string(), attrs));
                }
                for child in children {
                    self.build(child, &mut pt);
                }
                parent.children.push((self.c_string(*name), pt));
            }
            NodeKind::Data(range) => parent.data.push_str(&self.string(*range)),
            NodeKind::Comment(range) => parent.children.push((
                "<xmlcomment>".to_string(),
                Ptree {
                    data: self.string(*range),
                    children: Vec::new(),
                },
            )),
        }
    }
}

/// `boost::property_tree::xml_parser::write_xml(stream, pt)` with the default
/// settings (Boost 1.83): the declaration line, then every element on one
/// line with no indentation. Attributes come from `<xmlattr>`, comments from
/// `<xmlcomment>`, and text is escaped as `encode_char_entities` does (a value
/// of spaces only starts with `&#32;`). Element names are written as they
/// are.
pub fn write_xml(pt: &Ptree) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    write_element(&mut out, "", pt, true);
    out
}

fn encode_char_entities(s: &str, out: &mut String) {
    if s.is_empty() {
        return;
    }
    if s.chars().all(|c| c == ' ') {
        out.push_str("&#32;");
        out.extend(std::iter::repeat_n(' ', s.chars().count() - 1));
        return;
    }
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
}

/// `write_xml_element` with `indent_count` 0; `root` is Boost's indent -1.
fn write_element(out: &mut String, key: &str, pt: &Ptree, root: bool) {
    let has_attrs_only = pt.data.is_empty() && pt.children.iter().all(|(k, _)| k == "<xmlattr>");
    if pt.data.is_empty() && pt.children.is_empty() {
        if !root {
            out.push('<');
            out.push_str(key);
            out.push_str("/>");
        }
        return;
    }
    if !root {
        out.push('<');
        out.push_str(key);
        if let Some((_, attrs)) = pt.children.iter().find(|(k, _)| k == "<xmlattr>") {
            for (name, value) in &attrs.children {
                out.push(' ');
                out.push_str(name);
                out.push_str("=\"");
                encode_char_entities(&value.data, out);
                out.push('"');
            }
        }
        out.push_str(if has_attrs_only { "/>" } else { ">" });
    }
    encode_char_entities(&pt.data, out);
    for (name, child) in &pt.children {
        match name.as_str() {
            "<xmlattr>" => {}
            "<xmlcomment>" => {
                out.push_str("<!--");
                out.push_str(&child.data);
                out.push_str("-->");
            }
            "<xmltext>" => encode_char_entities(&child.data, out),
            _ => write_element(out, name, child, false),
        }
    }
    if !root && !has_attrs_only {
        out.push_str("</");
        out.push_str(key);
        out.push('>');
    }
}

/// `read_xml(stream, pt)` on text that came from a `QString`.
pub fn read_xml(text: &str) -> Result<Ptree, PtreeError> {
    let mut buf: Vec<u32> = text.chars().map(|c| c as u32).collect();
    // The terminator, and room for the lookahead RapidXML does past it.
    buf.extend_from_slice(&[0; 9]);
    let mut parser = Parser { buf, depth: 0 };
    match parser.parse_document() {
        Ok(nodes) => {
            let mut root = Ptree::new();
            for node in &nodes {
                parser.build(node, &mut root);
            }
            Ok(root)
        }
        Err((message, at)) => {
            let at = at.min(parser.buf.len());
            let line = parser.buf[..at]
                .iter()
                .filter(|&&c| c == '\n' as u32)
                .count()
                + 1;
            Err(PtreeError::Parse { message, line })
        }
    }
}

#[cfg(test)]
mod depth_tests {
    use super::*;

    // difference: commands/xml-nesting-limit
    #[test]
    fn deeply_nested_elements_are_an_error_not_a_stack_overflow() {
        let nested =
            |levels: usize| format!("{}{}", "<item>".repeat(levels), "</item>".repeat(levels));
        assert!(read_xml(&nested(MAX_DEPTH)).is_ok());
        let error = read_xml(&nested(MAX_DEPTH + 1)).unwrap_err();
        assert!(error.to_string().contains("nested too deeply"), "{error}");
        // Far past what overflowed an 8 MB stack before.
        assert!(read_xml(&nested(100_000)).is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn put_replaces_the_first_child_of_that_key_or_adds_one() {
        let mut pt = Ptree::new();
        pt.put("a", "1");
        pt.put("b", "2");
        pt.put("a", "3");
        pt.put("c", "4");
        let pairs: Vec<(&str, &str)> = pt
            .children
            .iter()
            .map(|(k, c)| (k.as_str(), c.data.as_str()))
            .collect();
        assert_eq!(pairs, [("a", "3"), ("b", "2"), ("c", "4")]);
    }

    #[test]
    fn character_references_in_hex_and_decimal() {
        // A reference becomes its UTF-8 bytes, one character each, as
        // RapidXML's insert_coded_character writes them into a char buffer.
        let text = |xml: &str| read_xml(xml).unwrap().get_child("r").unwrap().data.clone();
        let bytes = |s: &str| s.bytes().map(char::from).collect::<String>();
        assert_eq!(
            text("<r>&#xe9;&#xE9;&#233;</r>"),
            bytes("\u{e9}\u{e9}\u{e9}")
        );
        assert_eq!(text("<r>&#x41;&#x7f;&#x80;</r>"), bytes("A\u{7f}\u{80}"));
        assert_eq!(
            text("<r>&#x7ff;&#x800;&#xffff;&#x10000;</r>"),
            bytes("\u{7ff}\u{800}\u{ffff}\u{10000}")
        );
        assert_eq!(
            text("<r>&#xaf;&#xFa;&#xbc;</r>"),
            bytes("\u{af}\u{fa}\u{bc}")
        );
    }

    #[test]
    fn only_the_five_named_entities_are_expanded() {
        let text = |xml: &str| read_xml(xml).unwrap().get_child("r").unwrap().data.clone();
        assert_eq!(text("<r>&amp;&apos;&quot;&gt;&lt;</r>"), "&'\"><");
        assert_eq!(
            text("<r>&amx;&apx;&qux;&gx;&lx;&zz;</r>"),
            "&amx;&apx;&qux;&gx;&lx;&zz;"
        );
        let pt = read_xml("<?xml version=\"1.0\"?><?pi x?><r a=\"&lt;&gx;\">x</r>").unwrap();
        assert_eq!(pt.get_child("r").unwrap().data, "x");
    }

    #[test]
    fn comments_cdata_doctype_and_attributes_are_read_through() {
        let pt = read_xml(
            "<!DOCTYPE r [ <!ELEMENT r ANY> [nested] ]>\
             <r a = \"1\" b='2'><!-- a - b -- c --><k>v</k><![CDATA[x]y]]z]]></r>",
        )
        .unwrap();
        let r = pt.get_child("r").unwrap();
        assert_eq!(r.get_child("k").unwrap().data, "v");
        assert_eq!(r.data, "x]y]]z");
        let attributes = r.get_child("<xmlattr>").unwrap();
        assert_eq!(attributes.get_child("a").unwrap().data, "1");
        assert_eq!(attributes.get_child("b").unwrap().data, "2");
        for broken in [
            "<!DOCTYPE r [ <!ELEMENT r ANY>",
            "<!DOCTYPE r",
            "<r><!-- never closed</r>",
            "<r><![CDATA[never closed</r>",
            "<r a=1>t</r>",
        ] {
            assert!(read_xml(broken).is_err(), "{broken}");
        }
    }

    #[test]
    fn only_the_real_end_marks_end_a_comment_cdata_doctype_or_instruction() {
        let pt = read_xml(
            "<?pi a>b?><!DOCTYPE r [ [x] <!ELEMENT r ANY> ]>\
             <r><!-- a-x> --><![CDATA[a]x>b]]></r>",
        )
        .unwrap();
        assert_eq!(pt.get_child("r").unwrap().data, "a]x>b");
        assert_eq!(pt.count("r"), 1);
        let r = pt.get_child("r").unwrap();
        assert_eq!(r.get_child("<xmlcomment>").unwrap().data, " a-x> ");
    }

    #[test]
    fn text_next_to_elements_keeps_its_spaces() {
        let pt = read_xml("<r>  a <k>v</k> b  </r>").unwrap();
        assert_eq!(pt.get_child("r").unwrap().data, "  a  b  ");
    }
}
