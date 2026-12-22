//! `QJsonDocument` as the client's `Common/` headers use it: Qt 6's own JSON
//! parser and compact writer, ported from `qjsonparser.cpp` and
//! `qjsonwriter.cpp` (Qt 6.4), because three of its habits reach what the
//! client shows or sends:
//!
//! - an unknown escape in a string (`"C:\CasparCG"`, as the media scanner
//!   writes paths) is the character after the backslash, not an error;
//! - object keys are kept sorted (UTF-16 order), a repeated key keeps its last
//!   value, and a number with no fraction is an integer;
//! - numbers are written back in Qt's shortest form (`2`, `1e+20`, `1e-04`).
//!
//! Errors carry `QJsonParseError::errorString()`'s wording.
//!
//! Public because the OGraf and template rules hand its values out; meant to
//! move into `qtcompat` (its owner decides) once merged. A string
//! holding a lone UTF-16 surrogate (`"\ud800"`) cannot be a Rust `String` and
//! reads as U+FFFD.

/// Builds a [`JsonObject`] the way C++ fills a `QJsonObject` with
/// `obj["key"] = value`: `json_object! { "a" => 1, "b" => "x" }`. Each value
/// goes through `Json::from`.
#[macro_export]
macro_rules! json_object {
    ($($key:expr => $value:expr),* $(,)?) => {
        $crate::qt_json::JsonObject::new()$(.with($key, $value))*
    };
}

/// A JSON value, as `QJsonValue` holds it.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A number that fits a 64-bit integer.
    Integer(i64),
    /// Any other number.
    Double(f64),
    /// A string.
    String(String),
    /// An array.
    Array(Vec<Json>),
    /// An object.
    Object(JsonObject),
}

/// A JSON object as Qt keeps one: keys sorted in UTF-16 order, each once.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct JsonObject {
    entries: Vec<(String, Json)>,
}

impl JsonObject {
    /// Creates a `JsonObject` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    fn position(&self, key: &str) -> Result<usize, usize> {
        self.entries
            .binary_search_by(|(k, _)| qtcompat::compare_utf16(k, key))
    }

    /// The entry for the key, if any.
    pub fn get(&self, key: &str) -> Option<&Json> {
        self.position(key).ok().map(|i| &self.entries[i].1)
    }

    /// Whether the key is present.
    pub fn contains(&self, key: &str) -> bool {
        self.position(key).is_ok()
    }

    /// `QJsonObject::insert`: replaces the value of a key it already has.
    pub fn insert(&mut self, key: &str, value: Json) {
        match self.position(key) {
            Ok(i) => self.entries[i].1 = value,
            Err(i) => self.entries.insert(i, (key.to_string(), value)),
        }
    }

    /// Iterates over the entries.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Json)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether it is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `QJsonObject::keys()`: in the object's (UTF-16) order.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|(k, _)| k.as_str())
    }

    /// `QJsonObject::take`: removes the key and hands its value back.
    pub fn remove(&mut self, key: &str) -> Option<Json> {
        self.position(key).ok().map(|i| self.entries.remove(i).1)
    }

    /// `QJsonObject::insert` with anything a `QJsonValue` can be made from;
    /// returns the object for chaining.
    pub fn with(mut self, key: &str, value: impl Into<Json>) -> Self {
        self.insert(key, value.into());
        self
    }
}

impl<'a> IntoIterator for &'a JsonObject {
    type Item = (&'a str, &'a Json);
    type IntoIter = std::iter::Map<
        std::slice::Iter<'a, (String, Json)>,
        fn(&'a (String, Json)) -> (&'a str, &'a Json),
    >;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.iter().map(|(k, v)| (k.as_str(), v))
    }
}

impl Json {
    /// `QJsonValue::operator[](key)`: the member of an object, `None` for
    /// anything else.
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(object) => object.get(key),
            _ => None,
        }
    }
}

impl<K: AsRef<str>, V: Into<Json>> FromIterator<(K, V)> for JsonObject {
    /// Inserts in order, so a repeated key keeps its last value as in Qt.
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        let mut object = JsonObject::new();
        for (k, v) in iter {
            object.insert(k.as_ref(), v.into());
        }
        object
    }
}

impl From<bool> for Json {
    fn from(b: bool) -> Self {
        Json::Bool(b)
    }
}

impl From<i32> for Json {
    fn from(n: i32) -> Self {
        Json::Integer(n.into())
    }
}

impl From<u32> for Json {
    fn from(n: u32) -> Self {
        Json::Integer(n.into())
    }
}

impl From<i64> for Json {
    fn from(n: i64) -> Self {
        Json::Integer(n)
    }
}

impl From<u64> for Json {
    /// `QJsonValue(qint64(n))`; past `i64::MAX` a double, as Qt keeps it.
    fn from(n: u64) -> Self {
        i64::try_from(n).map_or(Json::Double(n as f64), Json::Integer)
    }
}

impl From<usize> for Json {
    /// `QJsonValue(qint64(n))`; past `i64::MAX` a double, as Qt keeps it.
    fn from(n: usize) -> Self {
        i64::try_from(n).map_or(Json::Double(n as f64), Json::Integer)
    }
}

impl From<f64> for Json {
    /// `QJsonValue(double)`: a whole value no larger than 2^53 is held as an
    /// integer (`4.25e10` is written `42500000000`), anything else stays a
    /// double, written in Qt's shortest form (`1e+16`, not
    /// `10000000000000000`). Both checked against Qt 6.4
    /// (`caspar-sheets/tests/golden/json_numbers.golden`).
    fn from(d: f64) -> Self {
        if d.fract() == 0.0 && d.abs() <= 9_007_199_254_740_992.0 {
            Json::Integer(d as i64)
        } else {
            Json::Double(d)
        }
    }
}

impl From<&str> for Json {
    fn from(s: &str) -> Self {
        Json::String(s.to_string())
    }
}

impl From<&String> for Json {
    fn from(s: &String) -> Self {
        Json::String(s.clone())
    }
}

impl From<String> for Json {
    fn from(s: String) -> Self {
        Json::String(s)
    }
}

impl From<Vec<Json>> for Json {
    fn from(items: Vec<Json>) -> Self {
        Json::Array(items)
    }
}

impl From<JsonObject> for Json {
    fn from(object: JsonObject) -> Self {
        Json::Object(object)
    }
}

/// `QJsonValue::toVariant().toString()`: a string as it is, a number as Qt
/// writes it (`2`, `2.5`, `1e+20`), a boolean as `true`/`false`, anything
/// else (null, array, object, missing) empty.
pub fn variant_string(value: &Json) -> String {
    match value {
        Json::String(s) => s.clone(),
        Json::Integer(n) => n.to_string(),
        Json::Double(d) if d.is_finite() => number_shortest(*d),
        Json::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

/// `QJsonValue` accessors, on a value that may be missing (`QJsonValue::Undefined`).
pub trait JsonValue<'a> {
    /// The JSON.
    fn json(self) -> Option<&'a Json>;

    /// `toString()`: the string, or empty.
    fn str(self) -> &'a str
    where
        Self: Sized,
    {
        self.str_or("")
    }

    /// `toString(fallback)`.
    fn str_or(self, fallback: &'a str) -> &'a str
    where
        Self: Sized,
    {
        match self.json() {
            Some(Json::String(s)) => s,
            _ => fallback,
        }
    }

    /// `toDouble()`: either kind of number, else 0.
    fn double(self) -> f64
    where
        Self: Sized,
    {
        match self.json() {
            Some(Json::Integer(n)) => *n as f64,
            Some(Json::Double(d)) => *d,
            _ => 0.0,
        }
    }

    /// `toInt(fallback)`: a whole number that fits, else the fallback.
    fn int_or(self, fallback: i32) -> i32
    where
        Self: Sized,
    {
        match self.json() {
            Some(Json::Integer(n)) => i32::try_from(*n).unwrap_or(fallback),
            Some(Json::Double(d)) => double_to_int(*d)
                .and_then(|n| i32::try_from(n).ok())
                .unwrap_or(fallback),
            _ => fallback,
        }
    }

    /// `toBool(fallback)`.
    fn bool_or(self, fallback: bool) -> bool
    where
        Self: Sized,
    {
        match self.json() {
            Some(Json::Bool(b)) => *b,
            _ => fallback,
        }
    }

    /// `isDouble()`: true for every number.
    fn numeric(self) -> bool
    where
        Self: Sized,
    {
        matches!(self.json(), Some(Json::Integer(_) | Json::Double(_)))
    }

    /// The object.
    fn object(self) -> Option<&'a JsonObject>
    where
        Self: Sized,
    {
        match self.json() {
            Some(Json::Object(o)) => Some(o),
            _ => None,
        }
    }

    /// The array.
    fn array(self) -> Option<&'a [Json]>
    where
        Self: Sized,
    {
        match self.json() {
            Some(Json::Array(a)) => Some(a),
            _ => None,
        }
    }

    /// `toArray()`: the array, or empty.
    fn items(self) -> &'a [Json]
    where
        Self: Sized,
    {
        self.array().unwrap_or(&[])
    }

    /// `toObject()`: the object, or an empty one.
    fn object_or_empty(self) -> JsonObject
    where
        Self: Sized,
    {
        self.object().cloned().unwrap_or_default()
    }
}

impl<'a> JsonValue<'a> for Option<&'a Json> {
    fn json(self) -> Option<&'a Json> {
        self
    }
}

impl<'a> JsonValue<'a> for &'a Json {
    fn json(self) -> Option<&'a Json> {
        Some(self)
    }
}

/// Qt's `convertDoubleTo<qint64>`: the whole number a double is, when it is
/// one and fits.
fn double_to_int(d: f64) -> Option<i64> {
    if d.is_finite()
        && d.fract() == 0.0
        && (-9.223372036854776e18..9.223372036854776e18).contains(&d)
    {
        Some(d as i64)
    } else {
        None
    }
}

/// `QJsonParseError::ParseError`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    /// `QJsonParseError::UnterminatedObject`.
    UnterminatedObject,
    /// `QJsonParseError::MissingNameSeparator`.
    MissingNameSeparator,
    /// `QJsonParseError::UnterminatedArray`.
    UnterminatedArray,
    /// `QJsonParseError::MissingValueSeparator`.
    MissingValueSeparator,
    /// `QJsonParseError::IllegalValue`.
    IllegalValue,
    /// `QJsonParseError::TerminationByNumber`.
    TerminationByNumber,
    /// `QJsonParseError::IllegalNumber`.
    IllegalNumber,
    /// `QJsonParseError::IllegalEscapeSequence`.
    IllegalEscapeSequence,
    /// `QJsonParseError::IllegalUTF8String`.
    IllegalUtf8String,
    /// `QJsonParseError::UnterminatedString`.
    UnterminatedString,
    /// `QJsonParseError::MissingObject`.
    MissingObject,
    /// `QJsonParseError::DeepNesting`.
    DeepNesting,
    /// `QJsonParseError::GarbageAtEnd`.
    GarbageAtEnd,
}

impl ParseError {
    /// `QJsonParseError::errorString()`.
    pub fn error_string(self) -> &'static str {
        match self {
            ParseError::UnterminatedObject => "unterminated object",
            ParseError::MissingNameSeparator => "missing name separator",
            ParseError::UnterminatedArray => "unterminated array",
            ParseError::MissingValueSeparator => "missing value separator",
            ParseError::IllegalValue => "illegal value",
            ParseError::TerminationByNumber => "invalid termination by number",
            ParseError::IllegalNumber => "illegal number",
            ParseError::IllegalEscapeSequence => "invalid escape sequence",
            ParseError::IllegalUtf8String => "invalid UTF8 string",
            ParseError::UnterminatedString => "unterminated string",
            ParseError::MissingObject => "object is missing after a comma",
            ParseError::DeepNesting => "too deeply nested document",
            ParseError::GarbageAtEnd => "garbage at the end of the document",
        }
    }
}

const NESTING_LIMIT: usize = 1024;

struct Parser<'a> {
    json: &'a [u8],
    at: usize,
    nesting: usize,
    /// What a lone UTF-16 surrogate in a string becomes.
    lone_surrogate: char,
}

type Parsed<T> = Result<T, ParseError>;

/// `QJsonDocument::fromJson`: an object or an array, or Qt's error.
pub fn parse(bytes: &[u8]) -> Parsed<Json> {
    parse_with(bytes, '\u{FFFD}')
}

/// [`parse`], with each string as `QString::toUtf8()` hands it on: a lone
/// UTF-16 surrogate (`"\ud800"`) becomes `?`, as Qt's UTF-8 encoder writes
/// it. For C++ that reads the parsed strings only to send them out as UTF-8
/// (the OSC-over-WebSocket listener).
pub fn parse_as_utf8(bytes: &[u8]) -> Parsed<Json> {
    parse_with(bytes, '?')
}

fn parse_with(bytes: &[u8], lone_surrogate: char) -> Parsed<Json> {
    let mut p = Parser {
        json: bytes,
        at: 0,
        nesting: 0,
        lone_surrogate,
    };
    // eatBOM
    if bytes.len() > 3 && bytes[..3] == [0xef, 0xbb, 0xbf] {
        p.at = 3;
    }
    let data = match p.next_token() {
        b'[' => Json::Array(p.parse_array()?),
        b'{' => Json::Object(p.parse_object()?),
        _ => return Err(ParseError::IllegalValue),
    };
    p.eat_space();
    if p.at < p.json.len() {
        return Err(ParseError::GarbageAtEnd);
    }
    Ok(data)
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.json.get(self.at).copied()
    }

    fn remaining(&self) -> usize {
        self.json.len() - self.at
    }

    fn eat_space(&mut self) -> bool {
        while let Some(c) = self.peek() {
            if !matches!(c, b' ' | b'\t' | b'\n' | b'\r') {
                break;
            }
            self.at += 1;
        }
        self.at < self.json.len()
    }

    fn next_token(&mut self) -> u8 {
        if !self.eat_space() {
            return 0;
        }
        let token = self.json[self.at];
        self.at += 1;
        match token {
            b'[' | b'{' | b':' | b',' | b']' | b'}' | b'"' => token,
            _ => 0,
        }
    }

    fn parse_object(&mut self) -> Parsed<JsonObject> {
        self.nesting += 1;
        if self.nesting > NESTING_LIMIT {
            return Err(ParseError::DeepNesting);
        }
        // Each key with whether QString::fromUtf8 dropped a leading BOM from it.
        let mut members: Vec<((String, bool), Json)> = Vec::new();
        let mut token = self.next_token();
        while token == b'"' {
            members.push(self.parse_member()?);
            token = self.next_token();
            if token != b',' {
                break;
            }
            token = self.next_token();
            if token == b'}' {
                return Err(ParseError::MissingObject);
            }
        }
        if token != b'}' {
            return Err(ParseError::UnterminatedObject);
        }
        self.nesting -= 1;

        // Sorted, and of equal keys the last one stays. Qt sorts the key as
        // it was stored (its UTF-8 bytes, a leading BOM included) but reads it
        // back with fromUtf8, which drops that BOM.
        let stored = |(key, bom): &(String, bool)| {
            if *bom {
                format!("\u{feff}{key}")
            } else {
                key.clone()
            }
        };
        members.sort_by(|a, b| qtcompat::compare_utf16(&stored(&a.0), &stored(&b.0)));
        let mut object = JsonObject::new();
        let mut last_stored: Option<String> = None;
        for (key, value) in members {
            let this = stored(&key);
            match object.entries.last_mut() {
                Some(last) if last_stored.as_deref() == Some(this.as_str()) => last.1 = value,
                _ => object.entries.push((key.0, value)),
            }
            last_stored = Some(this);
        }
        Ok(object)
    }

    fn parse_member(&mut self) -> Parsed<((String, bool), Json)> {
        let key = self.parse_string_bom()?;
        if self.next_token() != b':' {
            return Err(ParseError::MissingNameSeparator);
        }
        if !self.eat_space() {
            return Err(ParseError::UnterminatedObject);
        }
        let value = self.parse_value()?;
        Ok((key, value))
    }

    fn parse_array(&mut self) -> Parsed<Vec<Json>> {
        self.nesting += 1;
        if self.nesting > NESTING_LIMIT {
            return Err(ParseError::DeepNesting);
        }
        if !self.eat_space() {
            return Err(ParseError::UnterminatedArray);
        }
        let mut values = Vec::new();
        if self.peek() == Some(b']') {
            self.next_token();
        } else {
            loop {
                if !self.eat_space() {
                    return Err(ParseError::UnterminatedArray);
                }
                values.push(self.parse_value()?);
                let token = self.next_token();
                if token == b']' {
                    break;
                } else if token != b',' {
                    return Err(if !self.eat_space() {
                        ParseError::UnterminatedArray
                    } else {
                        ParseError::MissingValueSeparator
                    });
                }
            }
        }
        self.nesting -= 1;
        Ok(values)
    }

    /// `true`, `false` or `null` after its first letter: Qt wants this many
    /// bytes left, then the rest of the word.
    fn literal(&mut self, need: usize, rest: &[u8], value: Json) -> Parsed<Json> {
        if self.remaining() < need {
            return Err(ParseError::IllegalValue);
        }
        for &expected in rest {
            let c = self.json[self.at];
            self.at += 1;
            if c != expected {
                return Err(ParseError::IllegalValue);
            }
        }
        Ok(value)
    }

    fn parse_value(&mut self) -> Parsed<Json> {
        let c = self.json[self.at];
        self.at += 1;
        match c {
            b'n' => self.literal(4, b"ull", Json::Null),
            b't' => self.literal(4, b"rue", Json::Bool(true)),
            b'f' => self.literal(5, b"alse", Json::Bool(false)),
            b'"' => Ok(Json::String(self.parse_string()?)),
            b'[' => Ok(Json::Array(self.parse_array()?)),
            b'{' => Ok(Json::Object(self.parse_object()?)),
            b',' => Err(ParseError::IllegalValue),
            b'}' | b']' => Err(ParseError::MissingObject),
            _ => {
                self.at -= 1;
                self.parse_number()
            }
        }
    }

    fn digits(&mut self) {
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.at += 1;
        }
    }

    fn parse_number(&mut self) -> Parsed<Json> {
        let start = self.at;
        let mut is_int = true;
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        if self.peek() == Some(b'0') {
            self.at += 1;
        } else {
            self.digits();
        }
        if self.peek() == Some(b'.') {
            self.at += 1;
            while let Some(c @ b'0'..=b'9') = self.peek() {
                is_int = is_int && c == b'0';
                self.at += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            is_int = false;
            self.at += 1;
            if matches!(self.peek(), Some(b'-' | b'+')) {
                self.at += 1;
            }
            self.digits();
        }
        if self.at >= self.json.len() {
            return Err(ParseError::TerminationByNumber);
        }
        let number = std::str::from_utf8(&self.json[start..self.at]).expect("ASCII");
        if is_int {
            // QByteArray::toLongLong: no fraction point allowed.
            if let Ok(n) = number.parse::<i64>() {
                return Ok(Json::Integer(n));
            }
        }
        // QByteArray::toDouble: overflow and underflow are failures.
        let d: f64 = number.parse().map_err(|_| ParseError::IllegalNumber)?;
        if !d.is_finite() || (d == 0.0 && !mantissa_is_zero(number)) {
            return Err(ParseError::IllegalNumber);
        }
        Ok(match double_to_int(d) {
            Some(n) => Json::Integer(n),
            None => Json::Double(d),
        })
    }

    fn parse_string(&mut self) -> Parsed<String> {
        Ok(self.parse_string_bom()?.0)
    }

    /// The string, and whether a leading BOM was dropped from it.
    fn parse_string_bom(&mut self) -> Parsed<(String, bool)> {
        let mut units: Vec<u16> = Vec::new();
        let mut escaped = false;
        while let Some(c) = self.peek() {
            if c == b'"' {
                break;
            }
            let ch = if c == b'\\' {
                // Qt's first pass stops at the first backslash and steps past
                // it; a backslash ending the input is an unterminated string.
                if !escaped && self.at + 1 >= self.json.len() {
                    return Err(ParseError::UnterminatedString);
                }
                escaped = true;
                self.escape().ok_or(ParseError::IllegalEscapeSequence)?
            } else {
                self.utf8_char().ok_or(ParseError::IllegalUtf8String)?
            };
            // QChar::fromUcs4
            if ch >= 0x10000 {
                let v = ch - 0x10000;
                units.push(0xD800 + (v >> 10) as u16);
                units.push(0xDC00 + (v & 0x3ff) as u16);
            } else {
                units.push(ch as u16);
            }
        }
        // Past the closing quote; a string ending the input is unterminated.
        self.at += 1;
        if self.at >= self.json.len() {
            return Err(ParseError::UnterminatedString);
        }
        // A string without escapes is kept as its UTF-8 bytes and read back
        // with QString::fromUtf8, which drops one leading byte order mark.
        // With an escape it is built as UTF-16 and keeps it.
        let bom = !escaped && units.first() == Some(&0xFEFF);
        if bom {
            units.remove(0);
        }
        let text = char::decode_utf16(units)
            .map(|unit| unit.unwrap_or(self.lone_surrogate))
            .collect();
        Ok((text, bom))
    }

    fn escape(&mut self) -> Option<u32> {
        self.at += 1;
        let escaped = self.peek()?;
        self.at += 1;
        Some(match escaped {
            b'"' => '"' as u32,
            b'\\' => '\\' as u32,
            b'/' => '/' as u32,
            b'b' => 0x8,
            b'f' => 0xc,
            b'n' => 0xa,
            b'r' => 0xd,
            b't' => 0x9,
            b'u' => {
                if self.remaining() < 4 {
                    return None;
                }
                let mut ch = 0u32;
                for _ in 0..4 {
                    let digit = (self.json[self.at] as char).to_digit(16)?;
                    ch = (ch << 4) | digit;
                    self.at += 1;
                }
                ch
            }
            other => other as u32,
        })
    }

    fn utf8_char(&mut self) -> Option<u32> {
        let first = self.json[self.at];
        let len = match first {
            0x00..=0x7f => 1,
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => return None,
        };
        let bytes = self.json.get(self.at..self.at + len)?;
        let ch = std::str::from_utf8(bytes).ok()?.chars().next()?;
        self.at += len;
        Some(ch as u32)
    }
}

/// Whether a number's digits before any exponent are all zero ("0.000e5").
fn mantissa_is_zero(number: &str) -> bool {
    number
        .split(['e', 'E'])
        .next()
        .unwrap_or("")
        .bytes()
        .all(|b| !(b'1'..=b'9').contains(&b))
}

/// `QByteArray::number(d, 'g', QLocale::FloatingPointShortest)`, from `qtcompat`.
pub use qtcompat::fmt_shortest as number_shortest;

fn escaped_string(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
}

fn write_compact(value: &Json, out: &mut String) {
    match value {
        Json::Null => out.push_str("null"),
        Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Json::Integer(n) => out.push_str(&n.to_string()),
        Json::Double(d) => {
            if d.is_finite() {
                out.push_str(&number_shortest(*d));
            } else {
                out.push_str("null");
            }
        }
        Json::String(s) => {
            out.push('"');
            escaped_string(s, out);
            out.push('"');
        }
        Json::Array(values) => {
            out.push('[');
            for (i, v) in values.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_compact(v, out);
            }
            out.push(']');
        }
        Json::Object(object) => {
            out.push('{');
            for (i, (k, v)) in object.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push('"');
                escaped_string(k, out);
                out.push_str("\":");
                write_compact(v, out);
            }
            out.push('}');
        }
    }
}

/// `QJsonDocument::fromJson(...)`: the document, or `None` when Qt cannot read it.
pub fn document(bytes: &[u8]) -> Option<Json> {
    parse(bytes).ok()
}

/// `QJsonDocument::fromJson(...).object()`: the object, or an empty one for
/// anything else (an array, or a document Qt cannot read).
pub fn parse_object(bytes: &[u8]) -> JsonObject {
    match parse(bytes) {
        Ok(Json::Object(object)) => object,
        _ => JsonObject::new(),
    }
}

/// `toJson(QJsonDocument::Compact)` of a value.
pub fn to_compact(value: &Json) -> String {
    let mut out = String::new();
    write_compact(value, &mut out);
    out
}

/// `toJson(QJsonDocument::Indented)` of a value: four spaces a level,
/// `"key": value`, an empty container still opened and closed on two lines,
/// and a newline at the end (`qjsonwriter.cpp`).
pub fn to_indented(value: &Json) -> String {
    let mut out = String::new();
    write_indented(value, &mut out, 0);
    out.push('\n');
    out
}

fn write_indented(value: &Json, out: &mut String, indent: usize) {
    let pad = |out: &mut String, level: usize| out.push_str(&" ".repeat(4 * level));
    match value {
        Json::Array(values) => {
            out.push_str("[\n");
            for (i, v) in values.iter().enumerate() {
                pad(out, indent + 1);
                write_indented(v, out, indent + 1);
                out.push_str(if i + 1 == values.len() { "\n" } else { ",\n" });
            }
            pad(out, indent);
            out.push(']');
        }
        Json::Object(object) => {
            out.push_str("{\n");
            let count = object.len();
            for (i, (k, v)) in object.iter().enumerate() {
                pad(out, indent + 1);
                out.push('"');
                escaped_string(k, out);
                out.push_str("\": ");
                write_indented(v, out, indent + 1);
                out.push_str(if i + 1 == count { "\n" } else { ",\n" });
            }
            pad(out, indent);
            out.push('}');
        }
        scalar => write_compact(scalar, out),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(text: &str) -> String {
        match parse(text.as_bytes()) {
            Ok(doc) => to_compact(&doc),
            Err(e) => e.error_string().to_string(),
        }
    }

    #[test]
    fn as_qt_6_4_read_and_wrote_them() {
        // Every pair is what Qt 6.4.2 printed (QJsonParseError::errorString or
        // the compact document) for the same input.
        let cases: &[(&str, &str)] = &[
            ("{ this is not json", "unterminated object"),
            ("[1,2,3]", "[1,2,3]"),
            ("{\"a\":1,}", "object is missing after a comma"),
            ("{\"a\" 1}", "missing name separator"),
            ("{\"a\":1", "invalid termination by number"),
            ("[1,2", "invalid termination by number"),
            ("{\"a\":\"x", "unterminated string"),
            ("{\"a\":tru}", "illegal value"),
            ("{} x", "garbage at the end of the document"),
            ("{\"a\":01}", "unterminated object"),
            ("{\"a\":\"\\q\"}", "{\"a\":\"q\"}"),
            ("{\"a\":1}x", "garbage at the end of the document"),
            ("[1E400]", "illegal number"),
            ("[1e-400]", "illegal number"),
            ("[\"a\u{ff}\"]", "{}"),
            ("[nul]", "illegal value"),
            ("[null]", "[null]"),
            ("{\"a\":nul}", "illegal value"),
            ("\u{feff}[1]", "[1]"),
            // Qt 6.4 drops one byte order mark opening a string that has no
            // escape, in values and in keys (found by caspar-preview's
            // differential test, item 179).
            ("[\"\u{feff}a\"]", "[\"a\"]"),
            ("[\"\u{feff}\u{feff}a\"]", "[\"\u{feff}a\"]"),
            ("[\"\u{feff}\"]", "[\"\"]"),
            ("[\"a\u{feff}\"]", "[\"a\u{feff}\"]"),
            ("[\"\u{feff}\\n\"]", "[\"\u{feff}\\n\"]"),
            ("[\"\\ufeffa\"]", "[\"\u{feff}a\"]"),
            ("{\"\u{feff}k\":\"\u{feff}v\"}", "{\"k\":\"v\"}"),
            // Found by the caspar-common differential test (item 168): a key
            // that lost its BOM still sorts where the BOM put it, and a
            // backslash ending the input leaves the string unterminated.
            ("{\"b\":1,\"\u{feff}a\":2,\"[\":3}", "{\"[\":3,\"b\":1,\"a\":2}"),
            ("[\"A\\", "unterminated string"),
            ("[\"\\", "unterminated string"),
            ("[\"A\\u12", "invalid escape sequence"),
            ("{\"\u{feff}a\":1,\"a\":2}", "{\"a\":2,\"a\":1}"),
            ("[-]", "illegal number"),
            ("[1 2]", "missing value separator"),
            ("[1,]", "object is missing after a comma"),
            ("[,1]", "illegal value"),
            ("{\"a\":1 \"b\":2}", "unterminated object"),
            ("{,}", "unterminated object"),
            ("{\"a\"}", "missing name separator"),
            ("[\"x\"]  ", "[\"x\"]"),
            (
                "{\"a\":[1.0,2.50,1e2,-0.0,0.1, 9007199254740993, 18446744073709551616,1e300, -5, \"\\u00e9\\t\\u0001/\u{7f}x\\ud83d\\ude00\"],\"b\":{\"z\":1,\"a\":null,\"\u{e9}\":2,\"Z\":3,\"z\":4}}",
                "{\"a\":[1,2.5,100,0,0.1,9007199254740993,18446744073709552000,1e+300,-5,\"\u{e9}\\t\\u0001/\u{7f}x\u{1F600}\"],\"b\":{\"Z\":3,\"a\":null,\"z\":4,\"\u{e9}\":2}}",
            ),
        ];
        for (input, expected) in cases {
            if *expected == "{}" {
                // A byte that is not UTF-8 (written as U+00FF here, two valid
                // bytes) is covered by the raw-byte case below.
                continue;
            }
            assert_eq!(round(input), *expected, "input {input:?}");
        }
        assert_eq!(
            parse(b"[\"a\xff\"]").unwrap_err().error_string(),
            "invalid UTF8 string"
        );
    }

    #[test]
    fn shortest_numbers_as_qt_writes_them() {
        // QByteArray::number(d, 'g', QLocale::FloatingPointShortest), Qt 6.4.2.
        let cases: &[(f64, &str)] = &[
            (2.0, "2"),
            (2.5, "2.5"),
            (1e20, "1e+20"),
            (1e16, "1e+16"),
            (1e17, "1e+17"),
            (123456789012.0, "123456789012"),
            (0.0001, "1e-04"),
            (0.00001, "1e-05"),
            (1.0 / 3.0, "0.3333333333333333"),
            (1e-7, "1e-07"),
            (1234567.0, "1234567"),
            (12345678901234567890.0, "12345678901234567000"),
            (-0.0, "0"),
            (100.0, "100"),
        ];
        for (d, expected) in cases {
            assert_eq!(number_shortest(*d), *expected, "{d}");
        }
    }

    #[test]
    fn indented_has_qt_spacing() {
        // What Qt 6.4 wrote for the push tool's assignments file (the push
        // oracle checks more shapes through caspar-push).
        let doc = parse(br#"{"x":[],"*":["A","B"],"o":{}}"#).unwrap();
        assert_eq!(
            to_indented(&doc),
            "{\n    \"*\": [\n        \"A\",\n        \"B\"\n    ],\n    \"o\": {\n    },\n    \"x\": [\n    ]\n}\n"
        );
        assert_eq!(to_indented(&Json::Object(JsonObject::new())), "{\n}\n");
    }

    // From the facades caspar-settings and caspar-push kept over this module
    // (folded in by item 314), so the accessors keep their checks.

    fn first(json: &str) -> JsonObject {
        match document(json.as_bytes()) {
            Some(Json::Array(items)) => items[0].object_or_empty(),
            other => panic!("{json}: {other:?}"),
        }
    }

    #[test]
    fn numbers_read_as_qt_reads_them() {
        let o = first(
            r#"[{"a":3000,"b":3000.0,"c":3e3,"d":1.5,"e":-0,"f":2147483648,"g":-2147483648,"h":18446744073709551616}]"#,
        );
        assert_eq!(o.get("a"), Some(&Json::Integer(3000)));
        assert_eq!(o.get("b").int_or(7), 3000);
        assert_eq!(o.get("c").int_or(7), 3000);
        assert_eq!(o.get("d").int_or(7), 7);
        assert_eq!(o.get("e").int_or(7), 0);
        assert_eq!(o.get("f").int_or(7), 7);
        assert_eq!(o.get("g").int_or(7), i32::MIN);
        assert_eq!(o.get("h").int_or(7), 7);
        assert_eq!(o.get("missing").int_or(7), 7);
    }

    #[test]
    fn escapes_read_as_qt_reads_them() {
        let o = first(r#"[{"a":"C:\Temp\new","b":"\u00e9\/","c":"\ud83c\udfac","d":"\ud83c"}]"#);
        assert_eq!(o.get("a").str(), "C:Temp\new");
        assert_eq!(o.get("b").str(), "é/");
        assert_eq!(o.get("c").str(), "🎬");
        assert_eq!(o.get("d").str(), "\u{fffd}");
        let paths = parse_object(br#"{"templatesRoot": "C:\CasparCG\templates"}"#);
        assert_eq!(paths.get("templatesRoot").str(), "C:CasparCG\templates");
    }

    #[test]
    fn invalid_documents_are_none() {
        let bad: [&[u8]; 11] = [
            b"",
            b"5",
            b"\"str\"",
            b"[1,]",
            b"[1 2]",
            b"{\"a\" 1}",
            b"[\"open",
            b"[01]",
            b"[1] x",
            b"[\"\\u12\"]",
            b"[\"\xff\"]",
        ];
        for bad in bad {
            assert_eq!(document(bad), None, "{:?}", String::from_utf8_lossy(bad));
        }
        assert!(document(b"[\"\x01\"]").is_some(), "a raw control is kept");
        assert!(document(b"\xef\xbb\xbf[]").is_some(), "a BOM is skipped");
        assert!(document(b" \t\r\n[ ] \n").is_some());
        assert!(parse_object(b"not json").is_empty());
        assert!(parse_object(b"[1]").is_empty());
    }

    #[test]
    fn accessors_answer_like_qjsonvalue() {
        let map = parse_object(br#"{"n": 3, "f": 2.5, "s": "x", "b": true, "a": [1]}"#);
        assert_eq!(map.get("n").int_or(0), 3);
        assert_eq!(map.get("f").int_or(0), 0);
        assert_eq!(map.get("s").int_or(0), 0);
        assert_eq!(map.get("n").str(), "");
        assert_eq!(map.get("s").str_or("d"), "x");
        assert_eq!(map.get("n").str_or("d"), "d");
        assert!(map.get("b").bool_or(false));
        assert!(map.get("missing").bool_or(true));
        assert_eq!(map.get("a").items().len(), 1);
        assert!(map.get("s").items().is_empty());
        assert!(map.get("s").object_or_empty().is_empty());
        assert_eq!(map.get("f").double(), 2.5);
    }

    #[test]
    fn repeated_key_keeps_the_last_value() {
        let o = first(r#"[{"port":1,"port":2}]"#);
        assert_eq!(o.get("port").int_or(0), 2);
    }

    #[test]
    fn writes_sorted_compact() {
        let o = crate::json_object! {
            "send" => true,
            "host" => "a\"b\\\u{1}é",
            "port" => 3000,
            "ratio" => 1e20,
        };
        assert_eq!(
            to_compact(&Json::Array(vec![Json::Object(o)])),
            "[{\"host\":\"a\\\"b\\\\\\u0001é\",\"port\":3000,\"ratio\":1e+20,\"send\":true}]"
        );
        let mut body = JsonObject::new();
        for key in ["message", "content", "sha", "branch"] {
            body.insert(key, Json::from(&key[..1]));
        }
        assert_eq!(
            to_compact(&Json::Object(body)),
            r#"{"branch":"b","content":"c","message":"m","sha":"s"}"#
        );
    }

    #[test]
    fn variant_string_reads_values_as_qvariant_text() {
        let doc = document(br#"[1, 2.5, 1e20, true, null, "x", [], {}]"#).unwrap();
        let texts: Vec<String> = doc.items().iter().map(variant_string).collect();
        assert_eq!(texts, ["1", "2.5", "1e+20", "true", "", "x", "", ""]);
    }

    #[test]
    fn a_constructed_double_stays_a_double() {
        // Qt 6.4: QJsonArray{QJsonValue(1e16), QJsonValue(2.0)} writes
        // [1e+16,2] (a parsed 1e16 is an integer, as the parser makes it).
        let doc = Json::Array(vec![Json::from(1e16), Json::from(2.0)]);
        assert_eq!(to_compact(&doc), "[1e+16,2]");
        assert_eq!(
            to_compact(&document(b"[1e16]").unwrap()),
            "[10000000000000000]"
        );
    }
}

#[cfg(test)]
mod mutants_tests {
    //! Added by mutation testing (item 363). Each expectation is what Qt 6.4's
    //! QJsonDocument does with the same input (oracle/common_mutants/probe.cpp).
    use super::*;

    fn nested(open: &str, inner: &str, close: &str, depth: usize) -> Vec<u8> {
        format!("{}{inner}{}", open.repeat(depth), close.repeat(depth)).into_bytes()
    }

    #[test]
    fn nesting_stops_after_1024_levels() {
        // The window's thread has 1 MB of stack on Windows, and the deepest
        // text allowed must fit it. A debug build's frames are several times
        // larger.
        let stack = if cfg!(debug_assertions) { 16 } else { 1 } * 1024 * 1024;
        std::thread::Builder::new()
            .stack_size(stack)
            .spawn(nesting_limits)
            .unwrap()
            .join()
            .unwrap();
    }

    fn nesting_limits() {
        assert!(parse(&nested("[", "", "]", 1024)).is_ok());
        assert_eq!(
            parse(&nested("[", "", "]", 1025)),
            Err(ParseError::DeepNesting)
        );
        assert!(parse(&nested("{\"a\":", "1", "}", 1024)).is_ok());
        assert_eq!(
            parse(&nested("{\"a\":", "1", "}", 1025)),
            Err(ParseError::DeepNesting)
        );
    }

    #[test]
    fn siblings_do_not_add_up_to_nesting() {
        let arrays = format!("[{}]", vec!["[]"; 1100].join(","));
        assert!(parse(arrays.as_bytes()).is_ok());
        let objects = format!(
            "{{{}}}",
            (0..1100)
                .map(|i| format!("\"k{i}\":{{}}"))
                .collect::<Vec<_>>()
                .join(",")
        );
        assert!(parse(objects.as_bytes()).is_ok());
    }

    #[test]
    fn errors_at_the_very_end() {
        // four hex digits and then nothing: the string is what is unfinished
        assert_eq!(parse(b"[\"\\u0041"), Err(ParseError::UnterminatedString));
        assert_eq!(parse(b"[\"\\u004"), Err(ParseError::IllegalEscapeSequence));
        // a byte order mark alone is not skipped, and is no value
        assert_eq!(parse(b"\xef\xbb\xbf"), Err(ParseError::IllegalValue));
        assert!(parse(b"\xef\xbb\xbf[]").is_ok());
    }

    #[test]
    fn whole_doubles_convert_to_int() {
        assert_eq!(Json::Double(-3.0).int_or(7), -3);
        assert_eq!(Json::Double(3.0).int_or(7), 3);
        assert_eq!(Json::Double(2.5).int_or(7), 7);
        assert_eq!(Json::Double(1e10).int_or(7), 7);
        assert!(Json::Double(0.5).numeric() && Json::Integer(1).numeric());
        assert!(!Json::String("1".into()).numeric() && !Some(&Json::Null).numeric());
    }

    #[test]
    fn indented_arrays_put_a_comma_after_all_but_the_last() {
        let value = parse(b"[1,2,[3,4],{\"k\":[5]}]").unwrap();
        assert_eq!(
            to_indented(&value),
            "[\n    1,\n    2,\n    [\n        3,\n        4\n    ],\n    {\n        \"k\": [\n            5\n        ]\n    }\n]\n"
        );
    }
}
