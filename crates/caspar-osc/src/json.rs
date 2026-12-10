//! `QJsonDocument::fromJson` as Qt 6.4 parses it (qjsonparser.cpp), for the
//! OSC-over-WebSocket protocol.
//!
//! serde_json would reject or accept different documents: Qt accepts `.5`,
//! `1.`, unknown escapes (`\q` is `q`) and a leading byte order mark; it
//! rejects numbers that overflow or underflow to zero, and nests at most 1,024
//! deep. A document that fails anywhere yields nothing at all. Checked against
//! Qt by `tests/data/websocket.txt`.

/// A parsed JSON value. Strings are UTF-16, as `QString` holds them, so a lone
/// surrogate from `\ud800` survives until it is turned into text.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// Qt keeps integers apart internally, but `isDouble()` is true for every
    /// number and `toDouble()` reads either, so one variant does.
    Double(f64),
    /// A string, as UTF-16 code units.
    String(Vec<u16>),
    /// An array.
    Array(Vec<JsonValue>),
    /// Members in document order. Look-ups take the last of a duplicated key,
    /// as Qt keeps the last.
    Object(Vec<(Vec<u16>, JsonValue)>),
}

impl JsonValue {
    /// `QJsonObject::value(key)` on an object; `None` stands for Undefined.
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(members) => {
                let key: Vec<u16> = key.encode_utf16().collect();
                members
                    .iter()
                    .rev()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| v)
            }
            _ => None,
        }
    }
}

const NESTING_LIMIT: u32 = 1024;

/// `QJsonDocument::fromJson(bytes)`: the top-level object or array, or `None`
/// when Qt reports any parse error.
pub fn from_json(json: &[u8]) -> Option<JsonValue> {
    Parser {
        json,
        at: 0,
        nesting: 0,
    }
    .parse()
}

struct Parser<'a> {
    json: &'a [u8],
    at: usize,
    nesting: u32,
}

impl Parser<'_> {
    fn end(&self) -> usize {
        self.json.len()
    }

    fn parse(mut self) -> Option<JsonValue> {
        // eatBOM: only when more than three bytes remain.
        if self.end() > 3 && self.json.starts_with(b"\xef\xbb\xbf") {
            self.at = 3;
        }
        let data = match self.next_token() {
            b'[' => self.parse_array()?,
            b'{' => self.parse_object()?,
            _ => return None,
        };
        self.eat_space();
        if self.at < self.end() {
            return None; // GarbageAtEnd
        }
        Some(data)
    }

    fn eat_space(&mut self) -> bool {
        while self.at < self.end() {
            match self.json[self.at] {
                b' ' | b'\t' | b'\n' | b'\r' => self.at += 1,
                _ => break,
            }
        }
        self.at < self.end()
    }

    /// Consumes one byte and returns it if it is structural, else 0.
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

    fn parse_object(&mut self) -> Option<JsonValue> {
        self.nesting += 1;
        if self.nesting > NESTING_LIMIT {
            return None;
        }
        let mut members = Vec::new();
        let mut token = self.next_token();
        while token == b'"' {
            let key = self.parse_string()?;
            if self.next_token() != b':' {
                return None;
            }
            if !self.eat_space() {
                return None;
            }
            let value = self.parse_value()?;
            members.push((key, value));
            token = self.next_token();
            if token != b',' {
                break;
            }
            token = self.next_token();
            if token == b'}' {
                return None; // MissingObject
            }
        }
        if token != b'}' {
            return None;
        }
        self.nesting -= 1;
        Some(JsonValue::Object(members))
    }

    fn parse_array(&mut self) -> Option<JsonValue> {
        self.nesting += 1;
        if self.nesting > NESTING_LIMIT {
            return None;
        }
        if !self.eat_space() {
            return None;
        }
        let mut values = Vec::new();
        if self.json[self.at] == b']' {
            self.next_token();
        } else {
            loop {
                if !self.eat_space() {
                    return None;
                }
                values.push(self.parse_value()?);
                match self.next_token() {
                    b']' => break,
                    b',' => {}
                    _ => return None,
                }
            }
        }
        self.nesting -= 1;
        Some(JsonValue::Array(values))
    }

    /// Called with at least one byte left.
    fn parse_value(&mut self) -> Option<JsonValue> {
        let first = self.json[self.at];
        self.at += 1;
        let literal = |p: &mut Self, rest: &[u8], min_left: usize, value: JsonValue| {
            if p.end() - p.at < min_left {
                return None;
            }
            for &expected in rest {
                let got = p.json[p.at];
                p.at += 1;
                if got != expected {
                    return None;
                }
            }
            Some(value)
        };
        match first {
            b'n' => literal(self, b"ull", 4, JsonValue::Null),
            b't' => literal(self, b"rue", 4, JsonValue::Bool(true)),
            b'f' => literal(self, b"alse", 5, JsonValue::Bool(false)),
            b'"' => self.parse_string().map(JsonValue::String),
            b'[' => self.parse_array(),
            b'{' => self.parse_object(),
            b',' | b'}' | b']' => None,
            _ => {
                self.at -= 1;
                self.parse_number()
            }
        }
    }

    fn parse_number(&mut self) -> Option<JsonValue> {
        let start = self.at;
        let end = self.end();
        let digit = |p: &Self| p.at < end && p.json[p.at].is_ascii_digit();
        let mut is_int = true;

        if self.at < end && self.json[self.at] == b'-' {
            self.at += 1;
        }
        if self.at < end && self.json[self.at] == b'0' {
            self.at += 1;
        } else {
            while digit(self) {
                self.at += 1;
            }
        }
        if self.at < end && self.json[self.at] == b'.' {
            // Qt keeps "1.0" as an integer, but i64 parsing never takes a
            // '.', so such text goes through to_double either way.
            is_int = false;
            self.at += 1;
            while digit(self) {
                self.at += 1;
            }
        }
        if self.at < end && matches!(self.json[self.at], b'e' | b'E') {
            is_int = false;
            self.at += 1;
            if self.at < end && matches!(self.json[self.at], b'-' | b'+') {
                self.at += 1;
            }
            while digit(self) {
                self.at += 1;
            }
        }
        if self.at >= end {
            return None; // TerminationByNumber
        }

        // Only ASCII digits, signs, '.', 'e' and 'E' were consumed.
        let text = std::str::from_utf8(&self.json[start..self.at]).ok()?;
        if is_int {
            if let Ok(n) = text.parse::<i64>() {
                return Some(JsonValue::Double(n as f64));
            }
        }
        let d = to_double(text)?;
        // convertDoubleTo(d, &qint64) succeeds for -0.0, which is then stored
        // as the integer 0.
        Some(JsonValue::Double(if d == 0.0 { 0.0 } else { d }))
    }

    /// Called just past the opening quote; returns the string as UTF-16.
    fn parse_string(&mut self) -> Option<Vec<u16>> {
        let end = self.end();
        let mut units = Vec::new();
        while self.at < end {
            let byte = self.json[self.at];
            if byte == b'"' {
                break;
            }
            let ch = if byte == b'\\' {
                self.scan_escape()?
            } else {
                self.scan_utf8_char()?
            };
            push_ucs4(&mut units, ch);
        }
        // `++json; if (json >= end) UnterminatedString`: the closing quote
        // must not be the last byte of the document.
        self.at += 1;
        if self.at >= end {
            return None;
        }
        Some(units)
    }

    fn scan_escape(&mut self) -> Option<u32> {
        let end = self.end();
        self.at += 1;
        if self.at >= end {
            return None;
        }
        let escaped = self.json[self.at];
        self.at += 1;
        Some(match escaped {
            b'"' => u32::from(b'"'),
            b'\\' => u32::from(b'\\'),
            b'/' => u32::from(b'/'),
            b'b' => 0x8,
            b'f' => 0xc,
            b'n' => 0xa,
            b'r' => 0xd,
            b't' => 0x9,
            b'u' => {
                if self.at + 4 > end {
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
            // "not as strict as one could be": any other byte stands for itself.
            other => u32::from(other),
        })
    }

    fn scan_utf8_char(&mut self) -> Option<u32> {
        let lead = self.json[self.at];
        let len = match lead {
            0x00..=0x7f => 1,
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => return None,
        };
        let bytes = self.json.get(self.at..self.at + len)?;
        let ch = std::str::from_utf8(bytes).ok()?.chars().next()?;
        self.at += len;
        Some(u32::from(ch))
    }
}

/// `QString::append(QChar::fromUcs4(ch))`.
fn push_ucs4(units: &mut Vec<u16>, ch: u32) {
    if ch > 0xffff {
        let c = ch - 0x10000;
        units.push(0xd800 + (c >> 10) as u16);
        units.push(0xdc00 + (c & 0x3ff) as u16);
    } else {
        units.push(ch as u16);
    }
}

/// `QByteArray::toDouble(&ok)` on the text the number scan consumed: fails on
/// anything malformed, on overflow, and on underflow to zero.
fn to_double(text: &str) -> Option<f64> {
    let d: f64 = text.parse().ok()?;
    if d.is_infinite() {
        return None;
    }
    if d == 0.0 {
        let mantissa = text.split(['e', 'E']).next().unwrap_or("");
        if mantissa.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
            return None;
        }
    }
    Some(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(text: &str) -> Option<f64> {
        match from_json(format!("[{text}]").as_bytes())? {
            JsonValue::Array(v) => match v.first()? {
                JsonValue::Double(d) => Some(*d),
                _ => None,
            },
            _ => None,
        }
    }

    #[test]
    fn numbers_as_qt_reads_them() {
        assert_eq!(number(".5"), Some(0.5));
        assert_eq!(number("1."), Some(1.0));
        assert_eq!(number("-0").map(f64::to_bits), Some(0));
        assert_eq!(number("-0.0").map(f64::to_bits), Some(0));
        assert_eq!(number("1e400"), None);
        assert_eq!(number("5e-325"), None);
        assert_eq!(number("0e5"), Some(0.0));
        assert_eq!(number("01"), None);
        assert_eq!(number("+1"), None);
        assert_eq!(number("9007199254740993"), Some(9007199254740992.0));
    }

    #[test]
    fn duplicate_keys_keep_the_last() {
        let doc = from_json(br#"{"a":1,"a":2}"#).unwrap();
        assert_eq!(doc.get("a"), Some(&JsonValue::Double(2.0)));
    }

    #[test]
    fn object_nesting_stops_at_1024_too() {
        let ok = format!("{}1{}", r#"{"a":"#.repeat(1024), "}".repeat(1024));
        let deep = format!("{}1{}", r#"{"a":"#.repeat(1025), "}".repeat(1025));
        assert!(from_json(ok.as_bytes()).is_some());
        assert!(from_json(deep.as_bytes()).is_none());
    }

    #[test]
    fn siblings_do_not_add_to_the_nesting() {
        // Each closed object or array gives its level back.
        let objects = format!("[{}{{}}]", "{},".repeat(2000));
        let arrays = format!("[{}[]]", "[],".repeat(2000));
        let mixed = format!("[{}1]", r#"{"a":[1]},"#.repeat(2000));
        for doc in [objects, arrays, mixed] {
            assert!(from_json(doc.as_bytes()).is_some(), "{}", &doc[..20]);
        }
    }

    #[test]
    fn literals_and_numbers_at_the_end_are_errors_not_panics() {
        // Qt wants one byte more than the literal before it reads it.
        assert_eq!(
            from_json(b"[true]"),
            Some(JsonValue::Array(vec![JsonValue::Bool(true)]))
        );
        assert_eq!(
            from_json(b"[false,null]"),
            Some(JsonValue::Array(vec![
                JsonValue::Bool(false),
                JsonValue::Null
            ]))
        );
        for text in [
            &b"[tru"[..],
            b"[true",
            b"[fals",
            b"[nul",
            b"[n",
            b"[1",
            b"[-",
            b"[0",
            b"[1.",
            b"[1e",
            b"[1e+",
            b"[1.5",
            b"[12",
            b"[1e5",
            b"[-0",
            b"{\"a\":tru",
            b"{\"a\":12",
            b"[\"abc",
            b"[\"\\u00",
            b"[\"\\u",
            b"{\"abc",
        ] {
            assert_eq!(from_json(text), None, "{}", String::from_utf8_lossy(text));
        }
    }

    #[test]
    fn the_last_utf16_code_point_is_one_unit() {
        let units = |doc: &[u8]| match from_json(doc) {
            Some(JsonValue::Array(v)) => match &v[0] {
                JsonValue::String(s) => s.clone(),
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        };
        assert_eq!(units(b"[\"\\uffff\"]"), [0xffff]);
        assert_eq!(units("[\"\u{10000}\"]".as_bytes()), [0xd800, 0xdc00]);
        assert_eq!(units(b"[\"\\u0041\"]"), [0x41]);
    }

    #[test]
    fn a_missing_value_is_an_error() {
        for text in [
            &b"[,1]"[..],
            b"[1,]",
            b"{\"a\":}",
            b"{\"a\":]}",
            b"[}]",
            b"[]]",
        ] {
            assert_eq!(from_json(text), None, "{}", String::from_utf8_lossy(text));
        }
    }

    #[test]
    fn nesting_stops_at_1024() {
        let ok = format!("{}{}", "[".repeat(1024), "]".repeat(1024));
        let deep = format!("{}{}", "[".repeat(1025), "]".repeat(1025));
        assert!(from_json(ok.as_bytes()).is_some());
        assert!(from_json(deep.as_bytes()).is_none());
    }
}
