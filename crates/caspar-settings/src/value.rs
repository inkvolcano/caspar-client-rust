//! `QVariant` as far as QSettings stores it, and the text forms QSettings gives
//! each type (`QSettingsPrivate::variantToString` / `stringToVariant`).

use std::collections::BTreeMap;

use crate::datastream;
use qtcompat::fmt_shortest as number_shortest;

/// A value as QSettings hands it over.
///
/// The INI and registry backends give most values back as [`Value::String`],
/// whatever type was stored, exactly as Qt does: a `bool` written as `true` is
/// read as the string `"true"`. Use the `to_*` conversions, which follow
/// `QVariant`'s, rather than matching on the variant.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// `QVariant()`.
    Invalid,
    /// `QString`.
    String(String),
    /// `QStringList`.
    StringList(Vec<String>),
    /// `QVariantList`.
    List(Vec<Value>),
    /// `QByteArray`.
    ByteArray(Vec<u8>),
    /// `bool`.
    Bool(bool),
    /// `int`.
    Int(i32),
    /// `uint`.
    UInt(u32),
    /// `qlonglong`.
    LongLong(i64),
    /// `qulonglong`.
    ULongLong(u64),
    /// `double`.
    Double(f64),
    /// `float`. Qt 6.4 widens it to `double` before printing it.
    Float(f32),
    /// `QRect`.
    Rect {
        /// Horizontal position.
        x: i32,
        /// Vertical position.
        y: i32,
        /// Width.
        width: i32,
        /// Height.
        height: i32,
    },
    /// `QSize`.
    Size {
        /// Width.
        width: i32,
        /// Height.
        height: i32,
    },
    /// `QPoint`.
    Point {
        /// Horizontal position.
        x: i32,
        /// Vertical position.
        y: i32,
    },
    /// `QVariantMap`.
    Map(BTreeMap<String, Value>),
    /// A `@Variant(...)` whose `QDataStream` payload holds a type this crate does
    /// not decode. Kept byte for byte so it is written back unchanged.
    Opaque(Vec<u8>),
    /// A `@DateTime(...)` payload (`QDataStream` 5.6), kept byte for byte.
    DateTime(Vec<u8>),
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Value::String(s.to_string())
    }
}

impl From<String> for Value {
    fn from(s: String) -> Self {
        Value::String(s)
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Self {
        Value::Bool(b)
    }
}

impl From<i32> for Value {
    fn from(i: i32) -> Self {
        Value::Int(i)
    }
}

impl From<Vec<u8>> for Value {
    fn from(b: Vec<u8>) -> Self {
        Value::ByteArray(b)
    }
}

impl Value {
    /// Whether it is valid.
    pub fn is_valid(&self) -> bool {
        !matches!(self, Value::Invalid)
    }

    /// `QVariant::toString()`, for the types QSettings can hand back.
    pub fn to_qstring(&self) -> String {
        match self {
            Value::Invalid => String::new(),
            Value::String(s) => s.clone(),
            Value::ByteArray(b) => String::from_utf8_lossy(b).into_owned(),
            Value::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            Value::Int(i) => i.to_string(),
            Value::UInt(i) => i.to_string(),
            Value::LongLong(i) => i.to_string(),
            Value::ULongLong(i) => i.to_string(),
            Value::Double(d) => number_shortest(*d),
            Value::Float(f) => number_shortest(*f as f64),
            // QVariant(QStringList).toString() is empty unless it has one item.
            Value::StringList(l) if l.len() == 1 => l[0].clone(),
            // A QVariantList never converts, even with one string in it
            // (Qt 6.4, oracle/settings/variant_oracle.cpp).
            _ => String::new(),
        }
    }

    /// `QVariant::toByteArray()`.
    pub fn to_byte_array(&self) -> Vec<u8> {
        match self {
            Value::ByteArray(b) => b.clone(),
            Value::String(_)
            | Value::Bool(_)
            | Value::Int(_)
            | Value::UInt(_)
            | Value::LongLong(_)
            | Value::ULongLong(_)
            | Value::Double(_)
            | Value::Float(_) => self.to_qstring().into_bytes(),
            _ => Vec::new(),
        }
    }

    /// `QVariant::toBool()`: a string is true unless it is empty, `0` or `false`
    /// (any case); a floating-point number is rounded first.
    pub fn to_bool(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Int(i) => *i != 0,
            Value::UInt(i) => *i != 0,
            Value::LongLong(i) => *i != 0,
            Value::ULongLong(i) => *i != 0,
            // Qt rounds first (qRound64): 0.1 is false, 0.5 true. Measured by
            // oracle/settings/variant_oracle.cpp; found by mutation testing.
            Value::Double(d) => d.round() != 0.0,
            Value::Float(f) => f.round() != 0.0,
            Value::String(s) => !(s.is_empty() || s == "0" || s.eq_ignore_ascii_case("false")),
            Value::ByteArray(b) => !(b.is_empty() || b == b"0" || b.eq_ignore_ascii_case(b"false")),
            _ => false,
        }
    }

    /// `QVariant::toInt(&ok)`.
    pub fn to_int(&self) -> Option<i32> {
        match self {
            Value::Bool(b) => Some(*b as i32),
            Value::Int(i) => Some(*i),
            Value::UInt(i) => Some(*i as i32),
            Value::LongLong(i) => Some(*i as i32),
            Value::ULongLong(i) => Some(*i as i32),
            // qRound64, then truncated to 32 bits: 1e10 is 1410065408.
            Value::Double(d) => Some(d.round() as i64 as i32),
            Value::Float(f) => Some(f.round() as i64 as i32),
            Value::String(s) => qtcompat::to_int(s),
            Value::ByteArray(b) => std::str::from_utf8(b).ok().and_then(qtcompat::to_int),
            _ => None,
        }
    }

    /// `QVariant::toStringList()`.
    pub fn to_string_list(&self) -> Vec<String> {
        match self {
            Value::StringList(l) => l.clone(),
            Value::List(l) => l.iter().map(Value::to_qstring).collect(),
            // Only a string converts; numbers, booleans and byte arrays give
            // an empty list (oracle/settings/variant_oracle.cpp).
            Value::String(s) => vec![s.clone()],
            _ => Vec::new(),
        }
    }
}

/// `QSettingsPrivate::variantToString`.
pub fn variant_to_string(value: &Value) -> String {
    match value {
        Value::Invalid => "@Invalid()".to_string(),
        Value::ByteArray(b) => format!("@ByteArray({})", latin1(b)),
        Value::String(_)
        | Value::Bool(_)
        | Value::Int(_)
        | Value::UInt(_)
        | Value::LongLong(_)
        | Value::ULongLong(_)
        | Value::Double(_)
        | Value::Float(_) => {
            let s = value.to_qstring();
            if s.contains('\0') {
                format!("@String({s})")
            } else if s.starts_with('@') {
                format!("@{s}")
            } else {
                s
            }
        }
        Value::Rect {
            x,
            y,
            width,
            height,
        } => format!("@Rect({x} {y} {width} {height})"),
        Value::Size { width, height } => format!("@Size({width} {height})"),
        Value::Point { x, y } => format!("@Point({x} {y})"),
        Value::DateTime(raw) => format!("@DateTime({})", latin1(raw)),
        Value::Opaque(raw) => format!("@Variant({})", latin1(raw)),
        Value::StringList(_) | Value::List(_) | Value::Map(_) => {
            format!("@Variant({})", latin1(&datastream::encode(value)))
        }
    }
}

/// `QSettingsPrivate::stringToVariant`.
pub fn string_to_variant(s: &str) -> Value {
    if s.starts_with('@') {
        if s.ends_with(')') {
            if let Some(rest) = s.strip_prefix("@ByteArray(") {
                return Value::ByteArray(to_latin1(&rest[..rest.len() - 1]));
            } else if let Some(rest) = s.strip_prefix("@String(") {
                return Value::String(rest[..rest.len() - 1].to_string());
            } else if let Some(rest) = s.strip_prefix("@Variant(") {
                return datastream::decode(&to_latin1(&rest[..rest.len() - 1]));
            } else if let Some(rest) = s.strip_prefix("@DateTime(") {
                return Value::DateTime(to_latin1(&rest[..rest.len() - 1]));
            } else if s.starts_with("@Rect(") {
                let args = split_args(s, 5);
                if args.len() == 4 {
                    return Value::Rect {
                        x: to_int0(&args[0]),
                        y: to_int0(&args[1]),
                        width: to_int0(&args[2]),
                        height: to_int0(&args[3]),
                    };
                }
            } else if s.starts_with("@Size(") {
                let args = split_args(s, 5);
                if args.len() == 2 {
                    return Value::Size {
                        width: to_int0(&args[0]),
                        height: to_int0(&args[1]),
                    };
                }
            } else if s.starts_with("@Point(") {
                let args = split_args(s, 6);
                if args.len() == 2 {
                    return Value::Point {
                        x: to_int0(&args[0]),
                        y: to_int0(&args[1]),
                    };
                }
            } else if s == "@Invalid()" {
                return Value::Invalid;
            }
        }
        if let Some(rest) = s.strip_prefix("@@") {
            return Value::String(format!("@{rest}"));
        }
    }
    Value::String(s.to_string())
}

/// `QSettingsPrivate::variantListToStringList`.
pub fn variant_list_to_string_list(list: &[Value]) -> Vec<String> {
    list.iter().map(variant_to_string).collect()
}

/// `QSettingsPrivate::stringListToVariantList`: a list holding an `@` value
/// becomes a list of decoded values; otherwise `@@` is unescaped.
pub fn string_list_to_variant_list(list: &[String]) -> Value {
    let mut out = Vec::with_capacity(list.len());
    for s in list {
        if s.starts_with('@') {
            if !s.starts_with("@@") {
                return Value::List(list.iter().map(|s| string_to_variant(s)).collect());
            }
            out.push(s.strip_prefix('@').unwrap_or(s).to_string());
        } else {
            out.push(s.clone());
        }
    }
    Value::StringList(out)
}

fn to_int0(s: &str) -> i32 {
    // QString::toInt converts to a C string first, so a NUL ends the number:
    // "2\0x" is 2 (measured against Qt 6.4 by tests/differential_formats.rs).
    let s = s.split('\0').next().unwrap_or("");
    qtcompat::to_int(s).unwrap_or(0)
}

/// `QSettingsPrivate::splitArgs`: the space-separated arguments inside the
/// parentheses that start at `idx`.
fn split_args(s: &str, idx: usize) -> Vec<String> {
    let chars: Vec<char> = s.chars().collect();
    let mut result = Vec::new();
    let mut item = String::new();
    for &c in &chars[idx + 1..] {
        if c == ')' {
            // Qt appends the item here without clearing it, so an inner ')'
            // carries the item on: "@Rect(1 2)x)" gives 1, 2, 2 and "2x".
            result.push(item.clone());
        } else if c == ' ' {
            result.push(std::mem::take(&mut item));
        } else {
            item.push(c);
        }
    }
    result
}

/// Bytes as `QLatin1StringView`: each byte is one character.
pub(crate) fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

/// `QString::toLatin1()`: characters above U+00FF become `?`. Qt works per
/// UTF-16 unit, so a character outside the BMP becomes two.
pub(crate) fn to_latin1(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .map(|u| if u <= 0xff { u as u8 } else { b'?' })
        .collect()
}
