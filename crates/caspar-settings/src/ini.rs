//! QSettings' INI format, byte for byte: what `QConfFileSettingsPrivate` reads
//! and writes (`readIniLine`, `readIniFile`, `readIniSection`, `writeIniFile`,
//! `iniEscapedKey`, `iniUnescapedKey`, `iniEscapedString`,
//! `iniUnescapedStringList`).
//!
//! This is the format of the Push tool's settings on Linux, of any QSettings
//! file opened with `QSettings::IniFormat`, and what `tools/test-push.cpp`
//! redirects the tool to. The behaviour matched is Qt's on macOS and Linux,
//! where keys are case-sensitive and written in sorted order. See
//! `DIFFERENCES.md` for Windows.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::value::{
    string_list_to_variant_list, string_to_variant, variant_list_to_string_list, variant_to_string,
    Value,
};

/// A key ordered the way `QMap<QString, ...>` orders it: by UTF-16 code unit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key(pub String);

impl Ord for Key {
    fn cmp(&self, other: &Self) -> Ordering {
        qtcompat::compare_utf16(&self.0, &other.0)
    }
}

impl PartialOrd for Key {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Parsed settings, in QMap order.
pub type SettingsMap = BTreeMap<Key, Value>;

/// `QSettingsPrivate::normalizedKey`: runs of slashes collapsed, leading and
/// trailing slashes removed.
pub fn normalized_key(key: &str) -> String {
    key.split('/')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

fn hex_upper(n: u32) -> u8 {
    b"0123456789ABCDEF"[n as usize]
}

/// `iniEscapedKey`.
pub fn escape_key(key: &str, out: &mut Vec<u8>) {
    for ch in key.encode_utf16() {
        let ch = ch as u32;
        if ch == '/' as u32 {
            out.push(b'\\');
        } else if (ch >= 'a' as u32 && ch <= 'z' as u32)
            || (ch >= 'A' as u32 && ch <= 'Z' as u32)
            || (ch >= '0' as u32 && ch <= '9' as u32)
            || ch == '_' as u32
            || ch == '-' as u32
            || ch == '.' as u32
        {
            out.push(ch as u8);
        } else if ch <= 0xff {
            out.push(b'%');
            out.push(hex_upper(ch / 16));
            out.push(hex_upper(ch % 16));
        } else {
            out.extend_from_slice(b"%U");
            for shift in [12, 8, 4, 0] {
                out.push(hex_upper((ch >> shift) & 0xf));
            }
        }
    }
}

/// `iniUnescapedKey`, appending to `result` (UTF-16 units).
pub fn unescape_key(key: &[u8], result: &mut Vec<u16>) {
    let decoded: Vec<u16> = qtcompat::from_utf8(key).encode_utf16().collect();
    let size = decoded.len();
    let mut i = 0;
    while i < size {
        let ch = decoded[i];
        if ch == '\\' as u16 {
            result.push('/' as u16);
            i += 1;
            continue;
        }
        if ch != '%' as u16 || i == size - 1 {
            result.push(ch);
            i += 1;
            continue;
        }
        let mut num_digits = 2;
        let mut first = i + 1;
        if decoded[i + 1] == 'U' as u16 {
            first += 1;
            num_digits = 4;
        }
        if first + num_digits > size {
            result.push('%' as u16);
            i += 1;
            continue;
        }
        match to_ushort_hex(&decoded[first..first + num_digits]) {
            Some(v) => {
                result.push(v);
                i = first + num_digits;
            }
            None => {
                result.push('%' as u16);
                i += 1;
            }
        }
    }
}

/// `QStringView::toUShort(&ok, 16)` on a short slice.
fn to_ushort_hex(units: &[u16]) -> Option<u16> {
    let s = String::from_utf16(units).ok()?;
    let t = s.trim();
    let t = t.strip_prefix('+').unwrap_or(t);
    let t = t
        .strip_prefix("0x")
        .or_else(|| t.strip_prefix("0X"))
        .unwrap_or(t);
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u16::from_str_radix(t, 16).ok()
}

/// `iniEscapedString`.
pub fn escape_string(s: &str, out: &mut Vec<u8>) {
    let mut needs_quotes = false;
    let mut escape_next_if_digit = false;
    let use_codec = !s.starts_with("@ByteArray(")
        && !s.starts_with("@Variant(")
        && !s.starts_with("@DateTime(");
    let start = out.len();

    let units: Vec<u16> = s.encode_utf16().collect();
    let mut i = 0;
    while i < units.len() {
        let ch = units[i] as u32;
        if ch == ';' as u32 || ch == ',' as u32 || ch == '=' as u32 {
            needs_quotes = true;
        }
        if escape_next_if_digit
            && ((ch >= '0' as u32 && ch <= '9' as u32)
                || (ch >= 'a' as u32 && ch <= 'f' as u32)
                || (ch >= 'A' as u32 && ch <= 'F' as u32))
        {
            out.extend_from_slice(format!("\\x{ch:x}").as_bytes());
            i += 1;
            continue;
        }
        escape_next_if_digit = false;
        match ch {
            0 => {
                out.extend_from_slice(b"\\0");
                escape_next_if_digit = true;
            }
            0x07 => out.extend_from_slice(b"\\a"),
            0x08 => out.extend_from_slice(b"\\b"),
            0x0c => out.extend_from_slice(b"\\f"),
            0x0a => out.extend_from_slice(b"\\n"),
            0x0d => out.extend_from_slice(b"\\r"),
            0x09 => out.extend_from_slice(b"\\t"),
            0x0b => out.extend_from_slice(b"\\v"),
            0x22 | 0x5c => {
                out.push(b'\\');
                out.push(ch as u8);
            }
            _ => {
                if ch <= 0x1f || (ch >= 0x7f && !use_codec) {
                    out.extend_from_slice(format!("\\x{ch:x}").as_bytes());
                    escape_next_if_digit = true;
                } else if use_codec {
                    // One UTF-16 unit at a time through a stateful encoder: a
                    // surrogate pair comes out as one UTF-8 sequence.
                    if (0xd800..0xdc00).contains(&ch)
                        && i + 1 < units.len()
                        && (0xdc00..0xe000).contains(&(units[i + 1] as u32))
                    {
                        let s = String::from_utf16_lossy(&units[i..i + 2]);
                        out.extend_from_slice(s.as_bytes());
                        i += 2;
                        continue;
                    }
                    let s = String::from_utf16_lossy(&units[i..i + 1]);
                    out.extend_from_slice(s.as_bytes());
                } else {
                    out.push(ch as u8);
                }
            }
        }
        i += 1;
    }

    if needs_quotes || (start < out.len() && (out[start] == b' ' || out[out.len() - 1] == b' ')) {
        out.insert(start, b'"');
        out.push(b'"');
    }
}

/// `iniEscapedStringList`.
pub fn escape_string_list(list: &[String], out: &mut Vec<u8>) {
    if list.is_empty() {
        out.extend_from_slice(b"@Invalid()");
    } else {
        for (i, s) in list.iter().enumerate() {
            if i != 0 {
                out.extend_from_slice(b", ");
            }
            escape_string(s, out);
        }
    }
}

fn chop_trailing_spaces(s: &mut Vec<u16>, limit: usize) {
    while s.len() > limit {
        let last = *s.last().unwrap();
        if last == ' ' as u16 || last == '\t' as u16 {
            s.pop();
        } else {
            break;
        }
    }
}

/// What `iniUnescapedStringList` found: one string, or a list when the value
/// had an unquoted comma.
pub enum Unescaped {
    /// One string.
    String(String),
    /// A list of strings.
    List(Vec<String>),
}

/// `iniUnescapedStringList`.
pub fn unescape_string_list(s: &[u8]) -> Unescaped {
    const ESCAPES: [(u8, u16); 11] = [
        (b'a', 0x07),
        (b'b', 0x08),
        (b'f', 0x0c),
        (b'n', 0x0a),
        (b'r', 0x0d),
        (b't', 0x09),
        (b'v', 0x0b),
        (b'"', b'"' as u16),
        (b'?', b'?' as u16),
        (b'\'', b'\'' as u16),
        (b'\\', b'\\' as u16),
    ];

    enum State {
        SkipSpaces,
        Normal,
        Hex,
        Oct,
        End,
    }

    let mut is_list = false;
    let mut in_quoted = false;
    let mut current_quoted = false;
    let mut escape_val: u16 = 0;
    let mut i = 0;
    let mut result: Vec<u16> = Vec::new();
    let mut list: Vec<String> = Vec::new();
    let mut chop_limit = 0;
    let mut state = State::SkipSpaces;
    // Qt 6 decodes every unescaped run through one stateful QStringDecoder:
    // a byte order mark is dropped only as the value's first character, and
    // a sequence cut by an escape, quote or comma continues in the next run.
    let mut decoder = qtcompat::Utf8Decoder::new();

    loop {
        match state {
            State::SkipSpaces => {
                while i < s.len() && (s[i] == b' ' || s[i] == b'\t') {
                    i += 1;
                }
                state = State::Normal;
                chop_limit = result.len();
            }
            State::Normal => {
                let mut next = None;
                while i < s.len() {
                    match s[i] {
                        b'\\' => {
                            i += 1;
                            if i >= s.len() {
                                next = Some(State::End);
                                break;
                            }
                            let ch = s[i];
                            i += 1;
                            if let Some(&(_, v)) = ESCAPES.iter().find(|(c, _)| *c == ch) {
                                result.push(v);
                                // `goto StNormal` resets the chop limit.
                                chop_limit = result.len();
                                continue;
                            }
                            if ch == b'x' {
                                escape_val = 0;
                                if i >= s.len() {
                                    next = Some(State::End);
                                    break;
                                }
                                if s[i].is_ascii_hexdigit() {
                                    next = Some(State::Hex);
                                    break;
                                }
                            } else if (b'0'..=b'7').contains(&ch) {
                                escape_val = (ch - b'0') as u16;
                                next = Some(State::Oct);
                                break;
                            } else if (ch == b'\n' || ch == b'\r') && i < s.len() {
                                let ch2 = s[i];
                                if (ch2 == b'\n' || ch2 == b'\r') && ch2 != ch {
                                    i += 1;
                                }
                            }
                            chop_limit = result.len();
                        }
                        b'"' => {
                            i += 1;
                            current_quoted = true;
                            in_quoted = !in_quoted;
                            if !in_quoted {
                                next = Some(State::SkipSpaces);
                                break;
                            }
                        }
                        b',' if !in_quoted => {
                            if !current_quoted {
                                chop_trailing_spaces(&mut result, chop_limit);
                            }
                            if !is_list {
                                is_list = true;
                                list.clear();
                            }
                            list.push(String::from_utf16_lossy(&result));
                            result.clear();
                            current_quoted = false;
                            i += 1;
                            next = Some(State::SkipSpaces);
                            break;
                        }
                        _ => {
                            let mut j = i + 1;
                            while j < s.len() && !matches!(s[j], b'\\' | b'"' | b',') {
                                j += 1;
                            }
                            result.extend(decoder.decode(&s[i..j]).encode_utf16());
                            i = j;
                        }
                    }
                }
                match next {
                    Some(n) => state = n,
                    None => {
                        if !current_quoted {
                            chop_trailing_spaces(&mut result, chop_limit);
                        }
                        state = State::End;
                    }
                }
            }
            State::Hex => {
                if i >= s.len() {
                    result.push(escape_val);
                    state = State::End;
                    continue;
                }
                let ch = s[i].to_ascii_uppercase();
                if ch.is_ascii_hexdigit() {
                    escape_val = escape_val
                        .wrapping_shl(4)
                        .wrapping_add((ch as char).to_digit(16).unwrap() as u16);
                    i += 1;
                } else {
                    result.push(escape_val);
                    state = State::Normal;
                    chop_limit = result.len();
                }
            }
            State::Oct => {
                if i >= s.len() {
                    result.push(escape_val);
                    state = State::End;
                    continue;
                }
                let ch = s[i];
                if (b'0'..=b'7').contains(&ch) {
                    escape_val = escape_val.wrapping_shl(3).wrapping_add((ch - b'0') as u16);
                    i += 1;
                } else {
                    result.push(escape_val);
                    state = State::Normal;
                    chop_limit = result.len();
                }
            }
            State::End => break,
        }
    }

    if is_list {
        list.push(String::from_utf16_lossy(&result));
        Unescaped::List(list)
    } else {
        Unescaped::String(String::from_utf16_lossy(&result))
    }
}

const SPACE: u8 = 1;
const SPECIAL: u8 = 2;

fn traits(c: u8) -> u8 {
    match c {
        b'\t' | b' ' => SPACE,
        b'\n' | b'\r' => SPACE | SPECIAL,
        b'"' | b';' | b'=' | b'\\' => SPECIAL,
        _ => 0,
    }
}

/// `readIniLine`: the next logical line from `pos`, as (start, length,
/// position of its first unquoted `=`).
fn read_ini_line(data: &[u8], pos: &mut usize) -> Option<(usize, usize, Option<usize>)> {
    let len = data.len();
    let mut in_quotes = false;
    let mut equals = None;
    let mut line_start = *pos;
    while line_start < len && traits(data[line_start]) & SPACE != 0 {
        line_start += 1;
    }
    let mut i = line_start;
    'outer: while i < len {
        let mut ch = data[i];
        while traits(ch) & SPECIAL == 0 {
            i += 1;
            if i == len {
                break 'outer;
            }
            ch = data[i];
        }
        i += 1;
        match ch {
            b'=' => {
                if !in_quotes && equals.is_none() {
                    equals = Some(i - 1);
                }
            }
            b'\n' | b'\r' => {
                if i == line_start + 1 {
                    line_start += 1;
                } else if !in_quotes {
                    i -= 1;
                    break 'outer;
                }
            }
            b'\\' => {
                if i < len {
                    let ch = data[i];
                    i += 1;
                    if i < len {
                        let ch2 = data[i];
                        if (ch == b'\n' && ch2 == b'\r') || (ch == b'\r' && ch2 == b'\n') {
                            i += 1;
                        }
                    }
                }
            }
            b'"' => in_quotes = !in_quotes,
            _ => {
                // ';'
                if i == line_start + 1 {
                    while i < len && data[i] != b'\n' && data[i] != b'\r' {
                        i += 1;
                    }
                    while i < len && traits(data[i]) & SPACE != 0 {
                        i += 1;
                    }
                    line_start = i;
                } else if !in_quotes {
                    i -= 1;
                    break 'outer;
                }
            }
        }
    }
    *pos = i;
    let line_len = i - line_start;
    (line_len > 0).then_some((line_start, line_len, equals))
}

fn trimmed(mut s: &[u8]) -> &[u8] {
    // QByteArrayView::trimmed: ASCII whitespace (\t \n \v \f \r and space).
    let ws = |c: &u8| matches!(c, b'\t' | b'\n' | 0x0b | 0x0c | b'\r' | b' ');
    while s.first().is_some_and(ws) {
        s = &s[1..];
    }
    while s.last().is_some_and(ws) {
        s = &s[..s.len() - 1];
    }
    s
}

/// The outcome of reading an INI file.
#[derive(Clone, Debug, Default)]
pub struct Parsed {
    /// The keys and values read.
    pub map: SettingsMap,
    /// `readIniFile` reported a format error (a section header with no `]`).
    /// QSettings reports this as `FormatError` when the file is opened.
    pub file_format_error: bool,
    /// A line in a section had no `=` and was not a comment. QSettings sets
    /// `FormatError` for this only once that section is parsed.
    pub section_format_error: bool,
    /// Every section as `readIniFile` left it for lazy parsing (QSettings'
    /// `unparsedIniSections`), in QMap order.
    pub sections: Vec<Section>,
}

/// A section of an INI file, which QSettings parses only when a lookup needs
/// it (see [`section_for_key`]).
#[derive(Clone, Debug)]
pub struct Section {
    /// Its name with a trailing `/`, or `""` for `[General]`.
    pub name: String,
    /// Whether it parses without a format error.
    pub ok: bool,
    /// The keys it holds.
    pub keys: Vec<Key>,
}

/// `QConfFileSettingsPrivate::ensureSectionParsed`: which of the not yet
/// parsed `sections` (in QMap order, as [`Parsed::sections`]) QSettings
/// parses when `key` is looked up. Only one, and none for a key whose
/// nearest preceding section is not a prefix of it.
pub fn section_for_key<'a>(
    sections: impl IntoIterator<Item = &'a str>,
    key: &str,
) -> Option<&'a str> {
    let sections: Vec<&str> = sections.into_iter().collect();
    if key.contains('/') {
        // upperBound(key), then one back: the greatest section <= key.
        let nearest = sections
            .iter()
            .rev()
            .find(|s| qtcompat::compare_utf16(s, key) != Ordering::Greater)?;
        (!nearest.is_empty() && key.starts_with(*nearest)).then_some(*nearest)
    } else {
        sections.first().filter(|s| s.is_empty()).copied()
    }
}

/// `readIniFile` followed by `readIniSection` on every section.
pub fn parse(data: &[u8]) -> Parsed {
    let mut parsed = Parsed::default();
    // UnparsedSettingsMap: section (with trailing '/') -> its lines, sections
    // with the same name merged.
    let mut sections: BTreeMap<Key, Vec<u8>> = BTreeMap::new();
    let mut current = String::new();
    let mut current_start = 0;
    let mut pos = if data.starts_with(&[0xef, 0xbb, 0xbf]) {
        3
    } else {
        0
    };

    let mut flush = |section: &str, start: usize, end: usize| {
        let entry = sections.entry(Key(section.to_string())).or_default();
        if !entry.is_empty() {
            entry.push(b'\n');
        }
        entry.extend_from_slice(&data[start..end]);
    };

    loop {
        let before = pos;
        let Some((line_start, line_len, _)) = read_ini_line(data, &mut pos) else {
            // lineStart is data.size() here.
            let _ = before;
            break;
        };
        let line = &data[line_start..line_start + line_len];
        if line.starts_with(b"[") {
            flush(&current, current_start.min(line_start), line_start);
            let idx = match line.iter().position(|&c| c == b']') {
                Some(idx) => idx,
                None => {
                    parsed.file_format_error = true;
                    line_len
                }
            };
            let name = trimmed(&line[1..idx]);
            if name.eq_ignore_ascii_case(b"general") {
                current.clear();
            } else {
                if name.eq_ignore_ascii_case(b"%general") {
                    current = qtcompat::from_utf8(&name[1..]);
                } else {
                    let mut units = Vec::new();
                    unescape_key(name, &mut units);
                    current = String::from_utf16_lossy(&units);
                }
                current.push('/');
            }
            current_start = pos;
        }
    }
    flush(&current, current_start.min(data.len()), data.len());

    for (section, lines) in &sections {
        let before = parsed.section_format_error;
        parsed.section_format_error = false;
        let keys = read_section(&section.0, lines, &mut parsed);
        parsed.sections.push(Section {
            name: section.0.clone(),
            ok: !parsed.section_format_error,
            keys,
        });
        parsed.section_format_error |= before;
    }
    parsed
}

/// `readIniSection`; returns the keys it read.
fn read_section(section: &str, data: &[u8], parsed: &mut Parsed) -> Vec<Key> {
    let mut keys = Vec::new();
    let mut pos = 0;
    while let Some((start, len, equals)) = read_ini_line(data, &mut pos) {
        let line = &data[start..start + len];
        let Some(equals) = equals else {
            if !line.starts_with(b";") {
                parsed.section_format_error = true;
            }
            continue;
        };
        let equals = equals - start;
        let key = trimmed(&line[..equals]);
        let value = &line[equals + 1..];

        let mut units: Vec<u16> = section.encode_utf16().collect();
        unescape_key(key, &mut units);
        let key = String::from_utf16_lossy(&units);

        let value = match unescape_string_list(value) {
            Unescaped::List(list) => string_list_to_variant_list(&list),
            Unescaped::String(s) => string_to_variant(&s),
        };
        keys.push(Key(key.clone()));
        parsed.map.insert(Key(key), value);
    }
    keys
}

/// `writeIniFile`, with the line ending Qt uses on the platform (`"\n"`, or
/// `"\r\n"` on Windows).
pub fn write(map: &SettingsMap, eol: &str) -> Vec<u8> {
    // Section -> keys, both in QString order (every position is -1 off Windows).
    let mut sections: BTreeMap<Key, Vec<(String, &Value)>> = BTreeMap::new();
    for (key, value) in map {
        let (section, rest) = match key.0.find('/') {
            Some(p) => (key.0[..p].to_string(), key.0[p + 1..].to_string()),
            None => (String::new(), key.0.clone()),
        };
        sections
            .entry(Key(section))
            .or_default()
            .push((rest, value));
    }

    let mut out = Vec::new();
    for (n, (section, entries)) in sections.iter_mut().enumerate() {
        let mut header = Vec::new();
        escape_key(&section.0, &mut header);
        let header = if header.is_empty() {
            b"[General]".to_vec()
        } else if header.eq_ignore_ascii_case(b"general") {
            b"[%General]".to_vec()
        } else {
            let mut h = vec![b'['];
            h.extend(header);
            h.push(b']');
            h
        };
        if n != 0 {
            out.extend_from_slice(eol.as_bytes());
        }
        out.extend(header);
        out.extend_from_slice(eol.as_bytes());

        // A QMap keyed by the rest of the key: sorted, and a later duplicate
        // wins. Keys can collide: an INI line `\=x` reads as the key "/",
        // which is written as section "" and key "", as `=x` is.
        entries.sort_by(|a, b| qtcompat::compare_utf16(&a.0, &b.0));
        let mut deduped: Vec<(String, &Value)> = Vec::with_capacity(entries.len());
        for entry in entries.drain(..) {
            match deduped.last_mut() {
                Some(last) if last.0 == entry.0 => *last = entry,
                _ => deduped.push(entry),
            }
        }
        *entries = deduped;
        for (key, value) in entries.iter() {
            escape_key(key, &mut out);
            out.push(b'=');
            match value {
                Value::StringList(list) => {
                    let as_values: Vec<Value> =
                        list.iter().map(|s| Value::String(s.clone())).collect();
                    escape_string_list(&variant_list_to_string_list(&as_values), &mut out);
                }
                Value::List(list) if list.len() != 1 => {
                    escape_string_list(&variant_list_to_string_list(list), &mut out);
                }
                other => escape_string(&variant_to_string(other), &mut out),
            }
            out.extend_from_slice(eol.as_bytes());
        }
    }
    out
}
