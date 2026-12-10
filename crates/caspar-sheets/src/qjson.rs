//! `QJsonDocument::toJson` and the `QJsonValue` conversions the sheets code uses.
//!
//! Everything this crate puts on a wire or on disk as JSON went through Qt's
//! writer in the original: the cache the templates read, the strain report,
//! `extensions.json`, the check-in, the run sheet snapshot. Qt writes it in its
//! own way, checked against Qt by `oracle/sheets` (`json.golden`):
//!
//! - object keys sorted in UTF-16 order (`QJsonObject` is a sorted map);
//! - a number that is a whole value no larger than 2^53 is written as an
//!   integer, anything else as the shorter of plain and
//!   exponent notation, the exponent at least two digits (`1e-04`, `1e+21`);
//! - `\b \f \n \r \t`, `\"` and `\\` escaped, other control characters as
//!   `\u00xx` in lower case, everything else (DEL and non-ASCII too) as UTF-8;
//! - indented output uses four spaces, puts an empty object or array on two
//!   lines (`{\n}`), and ends with a newline; compact output has no newline.

use caspar_common::qt_json::Json;
use serde_json::{Map, Number, Value};
use std::cmp::Ordering;

/// `QJsonDocument::Compact`.
pub fn compact(value: &Value) -> String {
    let mut out = String::new();
    write(&mut out, value, None);
    out
}

/// `QJsonDocument::Indented`.
pub fn indented(value: &Value) -> String {
    let mut out = String::new();
    write(&mut out, value, Some(0));
    out.push('\n');
    out
}

fn utf16_order(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// Keys in the order a `QJsonObject` holds them.
pub fn sorted_keys(map: &Map<String, Value>) -> Vec<&String> {
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort_by(|a, b| utf16_order(a, b));
    keys
}

fn write(out: &mut String, value: &Value, indent: Option<usize>) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&number(n)),
        Value::String(s) => escape_into(out, s),
        Value::Array(items) => {
            out.push('[');
            match indent {
                None => {
                    for (i, item) in items.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        write(out, item, None);
                    }
                }
                Some(level) => {
                    out.push('\n');
                    for (i, item) in items.iter().enumerate() {
                        pad(out, level + 1);
                        write(out, item, Some(level + 1));
                        if i + 1 < items.len() {
                            out.push(',');
                        }
                        out.push('\n');
                    }
                    pad(out, level);
                }
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push('{');
            let keys = sorted_keys(map);
            match indent {
                None => {
                    for (i, key) in keys.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        escape_into(out, key);
                        out.push(':');
                        write(out, &map[*key], None);
                    }
                }
                Some(level) => {
                    out.push('\n');
                    for (i, key) in keys.iter().enumerate() {
                        pad(out, level + 1);
                        escape_into(out, key);
                        out.push_str(": ");
                        write(out, &map[*key], Some(level + 1));
                        if i + 1 < keys.len() {
                            out.push(',');
                        }
                        out.push('\n');
                    }
                    pad(out, level);
                }
            }
            out.push('}');
        }
    }
}

fn pad(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str("    ");
    }
}

fn escape_into(out: &mut String, text: &str) {
    out.push('"');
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
    out.push('"');
}

/// A JSON number the way Qt writes it.
pub fn number(n: &Number) -> String {
    if let Some(i) = n.as_i64() {
        return i.to_string();
    }
    // A u64 past i64::MAX is a double to Qt.
    double(n.as_f64().unwrap_or(0.0))
}

/// A double the way `QJsonValue(double)` ends up written: a whole value that fits
/// in an `i64` is an integer, anything else `QByteArray::number(d, 'g',
/// QLocale::FloatingPointShortest)`. Not finite is `null`.
pub fn double(d: f64) -> String {
    if !d.is_finite() {
        return "null".into();
    }
    if let Some(i) = whole(d) {
        return i.to_string();
    }
    shortest_g(d)
}

fn whole(d: f64) -> Option<i64> {
    // No fraction and |d| <= 2^53: Qt's writer prints it as an integer.
    // Anything larger goes through 'g' (1e16 is "1e+16"), measured by
    // oracle/sheets/json_numbers_oracle.cpp; found by mutation testing.
    if d.fract() == 0.0 && d.abs() <= 9_007_199_254_740_992.0 {
        Some(d as i64)
    } else {
        None
    }
}

/// `'g'` with `QLocale::FloatingPointShortest`: the shortest digits that read back
/// as the same double, in whichever of plain or exponent notation is shorter
/// (plain on a tie), the exponent written with at least two digits.
pub fn shortest_g(d: f64) -> String {
    if d == 0.0 {
        return "0".into();
    }
    let negative = d < 0.0;
    // Rust's `{:e}` is the shortest round-trip form: "1.2345e6".
    let formatted = format!("{:e}", d.abs());
    let (mantissa, exponent) = formatted.split_once('e').unwrap_or((&formatted, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(|c| c.is_ascii_digit()).collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let count = digits.len() as i32;
    let decpt = exponent + 1; // position of the decimal point from the left of digits

    let plain = if decpt <= 0 {
        format!("0.{}{}", "0".repeat((-decpt) as usize), digits)
    } else if decpt < count {
        format!(
            "{}.{}",
            &digits[..decpt as usize],
            &digits[decpt as usize..]
        )
    } else {
        format!("{}{}", digits, "0".repeat((decpt - count) as usize))
    };

    let mut scientific = String::new();
    scientific.push_str(&digits[..1]);
    if count > 1 {
        scientific.push('.');
        scientific.push_str(&digits[1..]);
    }
    scientific.push('e');
    scientific.push(if exponent < 0 { '-' } else { '+' });
    scientific.push_str(&format!("{:02}", exponent.abs()));

    let chosen = if plain.len() <= scientific.len() {
        plain
    } else {
        scientific
    };
    if negative {
        format!("-{chosen}")
    } else {
        chosen
    }
}

/// `QJsonValue::toVariant().toString()`: strings as they are, numbers as Qt
/// writes them, booleans as `true`/`false`, everything else empty.
pub fn variant_string(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => number(n),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

/// `QJsonValue::toString()`: a string, or empty for anything else.
pub fn to_string(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    }
}

/// `QJsonValue::toString(default)`: the default when the value is not a string.
pub fn to_string_or(value: Option<&Value>, default: &str) -> String {
    match value {
        Some(Value::String(s)) => s.clone(),
        _ => default.to_string(),
    }
}

/// `QJsonValue::toInt(default)`: a whole number inside the `int` range, else the default.
pub fn to_int(value: Option<&Value>, default: i32) -> i32 {
    match value {
        Some(Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                return i32::try_from(i).unwrap_or(default);
            }
            match n.as_f64() {
                Some(d) if d.fract() == 0.0 && d >= i32::MIN as f64 && d <= i32::MAX as f64 => {
                    d as i32
                }
                _ => default,
            }
        }
        _ => default,
    }
}

/// `QJsonValue::toDouble()`.
pub fn to_double(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// `QJsonValue::toBool()`.
pub fn to_bool(value: Option<&Value>) -> bool {
    matches!(value, Some(Value::Bool(true)))
}

/// `QJsonDocument::fromJson`: the document's object or array, or `None` when Qt
/// would not read it.
///
/// Read by `caspar_common::qt_json`, the port of Qt 6.4's own parser, because
/// serde_json reads differently where sheet data goes (all found by the random
/// sheets cases, item 176): it refuses raw control characters inside strings
/// and lone surrogates (Qt takes both), keeps a byte order mark that starts a
/// string (Qt's fast path drops it), refuses a document starting with one, and
/// can round a long decimal to the neighbouring double.
pub fn parse(bytes: &[u8]) -> Option<Value> {
    caspar_common::qt_json::parse(bytes)
        .ok()
        .map(|json| to_value(&json))
}

fn to_value(json: &Json) -> Value {
    match json {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Integer(i) => Value::from(*i),
        Json::Double(d) => Number::from_f64(*d).map_or(Value::Null, Value::Number),
        Json::String(s) => Value::String(s.clone()),
        Json::Array(items) => Value::Array(items.iter().map(to_value).collect()),
        Json::Object(object) => Value::Object(
            object
                .iter()
                .map(|(k, v)| (k.to_string(), to_value(v)))
                .collect(),
        ),
    }
}

/// `QJsonDocument::fromJson(...).object()`: an object, or empty for anything else.
pub fn parse_object(bytes: &[u8]) -> Map<String, Value> {
    match parse(bytes) {
        Some(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

/// `.toArray()` of a member: the array, or empty.
pub fn array(value: Option<&Value>) -> &[Value] {
    match value {
        Some(Value::Array(items)) => items,
        _ => &[],
    }
}

/// `.toObject()` of a member: the object, or empty.
pub fn object(value: Option<&Value>) -> Map<String, Value> {
    match value {
        Some(Value::Object(map)) => map.clone(),
        _ => Map::new(),
    }
}
