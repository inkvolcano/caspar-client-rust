//! The Qt behaviour the commands depend on and that is not (yet) in
//! `qtcompat` or `caspar-common`. Moved to its owner at merge.

use std::cmp::Ordering;

/// `QString::number(int)`.
pub fn number_i32(value: i32) -> String {
    value.to_string()
}

/// `QString::number(float)`: `%g`, six significant digits.
pub fn number_f32(value: f32) -> String {
    qtcompat::fmt_g(value as f64)
}

/// `QString::number(bool)`: the bool is an int, so `1` or `0`.
pub fn number_bool(value: bool) -> String {
    if value { "1" } else { "0" }.to_string()
}

/// `value ? "true" : "false"`.
pub fn bool_text(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}

/// `qBound(min, value, max)`.
pub fn bound(min: i32, value: i32, max: i32) -> i32 {
    value.min(max).max(min)
}

/// `QString::mid(position, n)` counted in UTF-16 units, as Qt counts.
pub fn mid(text: &str, position: usize, n: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    let start = position.min(units.len());
    let end = (start + n).min(units.len());
    String::from_utf16_lossy(&units[start..end])
}

/// `QString::toInt(nullptr, 16)`: whitespace around it, an optional sign, an
/// optional `0x`, hexadecimal digits; anything else is 0.
pub fn to_int_hex(text: &str) -> i32 {
    let trimmed = text.trim_matches(|c: char| c.is_whitespace());
    let (negative, body) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    let body = body
        .strip_prefix("0x")
        .or_else(|| body.strip_prefix("0X"))
        .unwrap_or(body);
    if body.is_empty() || !body.chars().all(|c| c.is_ascii_hexdigit()) {
        return 0;
    }
    match i64::from_str_radix(body, 16) {
        Ok(v) => {
            let v = if negative { -v } else { v };
            i32::try_from(v).unwrap_or(0)
        }
        Err(_) => 0,
    }
}

/// `QString::arg(int, 2, 16, QChar('0'))`: lowercase hexadecimal, padded on
/// the left to two; a negative number keeps its sign and is padded with zeros
/// in front of the sign, as Qt pads the whole text.
pub fn hex2(value: i32) -> String {
    let text = if value < 0 {
        format!("-{:x}", value.unsigned_abs())
    } else {
        format!("{value:x}")
    };
    if text.len() < 2 {
        format!("{}{}", "0".repeat(2 - text.len()), text)
    } else {
        text
    }
}

/// `QString::trimmed`: Unicode whitespace at both ends.
pub fn trimmed(text: &str) -> &str {
    text.trim_matches(|c: char| c.is_whitespace())
}

/// `QString::toUpper`: full case mapping.
pub fn to_upper(text: &str) -> String {
    text.to_uppercase()
}

/// `QJsonDocument(object).toJson(QJsonDocument::Compact)` for an object of
/// strings: keys in Qt's order (UTF-16), the last value of a repeated key.
pub fn json_object_compact(pairs: &[(String, String)]) -> String {
    let mut object: Vec<(String, String)> = Vec::new();
    for (key, value) in pairs {
        match object.iter_mut().find(|(k, _)| k == key) {
            Some(entry) => entry.1 = value.clone(),
            None => object.push((key.clone(), value.clone())),
        }
    }
    object.sort_by(|a, b| match qtcompat::compare_utf16(&a.0, &b.0) {
        Ordering::Equal => Ordering::Equal,
        other => other,
    });
    let mut out = String::from("{");
    for (i, (key, value)) in object.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        json_string(&mut out, key);
        out.push(':');
        json_string(&mut out, value);
    }
    out.push('}');
    out
}

fn json_string(out: &mut String, text: &str) {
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

/// `Common/WatchFolderRules.h`, the three functions the group command uses.
/// caspar-common owns the header; reconciled at merge.
pub mod watch_folder {
    use super::{to_upper, trimmed};

    /// `normaliseFolder`: `incoming\`, `/Incoming/` and `INCOMING` are one folder.
    pub fn normalise_folder(folder: &str) -> String {
        let mut folder = trimmed(folder).replace('\\', "/");
        while folder.starts_with('/') {
            folder.remove(0);
        }
        while folder.ends_with('/') {
            folder.pop();
        }
        to_upper(&folder)
    }

    /// `joinSeen`.
    pub fn join_seen(seen: &[String]) -> String {
        seen.join("\n")
    }

    /// `splitSeen`: one name a line, trimmed, in capitals, each once.
    pub fn split_seen(text: &str) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for line in text.split('\n').filter(|l| !l.is_empty()) {
            let name = to_upper(trimmed(line));
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_pads_like_qt() {
        assert_eq!(hex2(0), "00");
        assert_eq!(hex2(255), "ff");
        assert_eq!(hex2(-1), "-1");
        assert_eq!(to_int_hex(" F"), 15);
        assert_eq!(to_int_hex("0x"), 0);
    }
}
