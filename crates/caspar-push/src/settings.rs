//! `QSettings("CasparCG", "TemplatePush")`: the tool's saved folder and clients.
//!
//! Two keys, `source` (a string) and `targets` (a `QByteArray` holding a compact
//! JSON array). They are kept where Qt keeps them, so a machine moving between
//! the C++ tool and this one keeps its list of clients:
//!
//! * Linux and other Unix: Qt's INI format at
//!   `$XDG_CONFIG_HOME/CasparCG/TemplatePush.conf` (default `~/.config`),
//!   escaped exactly as `QSettings` escapes it.
//! * Windows: the registry, `HKEY_CURRENT_USER\Software\CasparCG\TemplatePush`,
//!   both values `REG_SZ`, the byte array written as `@ByteArray(...)`.
//! * macOS: Qt uses a property list there. This port uses the INI file instead,
//!   at `~/Library/Preferences/CasparCG/TemplatePush.conf` (see PORTING.md).

use crate::qjson;
use serde_json::{json, Value};
use std::path::PathBuf;

/// One row of the clients table, as the operator typed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetRow {
    pub send: bool,
    pub name: String,
    pub address: String,
    pub token: String,
}

impl TargetRow {
    /// The row `Add` puts in.
    pub fn fresh() -> Self {
        Self {
            send: true,
            name: "Gallery".to_string(),
            address: "127.0.0.1:3000".to_string(),
            token: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Saved {
    pub source: String,
    pub targets: Vec<TargetRow>,
}

/// The `targets` value: what `saveSettings` writes.
pub fn targets_json(rows: &[TargetRow]) -> Vec<u8> {
    let entries: Vec<Value> = rows
        .iter()
        .map(|row| {
            let address = row.address.trim();

            // Stored the way it was typed, and taken apart again on the way back
            // in, so there is one reading of an address rather than two.
            let parsed = crate::target::PushTarget::from_address(address);
            json!({
                "send": row.send,
                "name": row.name,
                "host": if parsed.relay || parsed.github { address.to_string() } else { parsed.host.clone() },
                "port": parsed.port,
                "token": row.token,
            })
        })
        .collect();

    qjson::compact(&Value::Array(entries)).into_bytes()
}

/// The `targets` value read back: what `loadSettings` puts in the table.
pub fn targets_from_json(bytes: &[u8]) -> Vec<TargetRow> {
    let entries = match serde_json::from_slice::<Value>(bytes) {
        Ok(Value::Array(entries)) => entries,
        _ => return Vec::new(),
    };

    entries
        .iter()
        .map(|value| {
            let entry = qjson::as_object(value);
            let host = qjson::string(&entry, "host");
            let whole = host.contains("://") || host.to_ascii_lowercase().starts_with("github:");
            TargetRow {
                send: qjson::boolean(&entry, "send", true),
                name: qjson::string(&entry, "name"),
                address: if whole {
                    host
                } else {
                    format!("{}:{}", host, qjson::int_or(&entry, "port", 3000))
                },
                token: qjson::string(&entry, "token"),
            }
        })
        .collect()
}

// ---- where it lives ----

pub trait Store: Send {
    fn load(&self) -> Saved;
    fn save(&self, saved: &Saved);
}

/// The store the original uses on this platform.
pub fn native() -> Box<dyn Store> {
    #[cfg(windows)]
    {
        Box::new(registry::Registry)
    }
    #[cfg(not(windows))]
    {
        Box::new(IniFile::new(default_ini_path()))
    }
}

#[cfg(not(windows))]
fn default_ini_path() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let base = if cfg!(target_os = "macos") {
        home.join("Library/Preferences")
    } else {
        match std::env::var_os("XDG_CONFIG_HOME") {
            Some(dir) if std::path::Path::new(&dir).is_absolute() => PathBuf::from(dir),
            _ => home.join(".config"),
        }
    };
    base.join("CasparCG").join("TemplatePush.conf")
}

/// A `QSettings` INI file, for the two keys this tool keeps. Anything else in
/// the file is kept as it was.
pub struct IniFile {
    path: PathBuf,
}

impl IniFile {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
}

impl Store for IniFile {
    fn load(&self) -> Saved {
        let text = std::fs::read(&self.path)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        let general = ini::read_general(&text);

        let mut saved = Saved::default();
        if let Some(raw) = general.iter().find(|(k, _)| k == "source").map(|(_, v)| v) {
            saved.source = ini::string_value(raw);
        }
        if let Some(raw) = general.iter().find(|(k, _)| k == "targets").map(|(_, v)| v) {
            saved.targets = targets_from_json(&ini::bytes_value(raw));
        }
        saved
    }

    fn save(&self, saved: &Saved) {
        let text = std::fs::read(&self.path)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        let source = ini::escaped_string(&ini::variant_string(&saved.source));
        let targets = ini::escaped_string(&ini::variant_bytes(&targets_json(&saved.targets)));
        let written = ini::write_general(&text, &[("source", source), ("targets", targets)]);

        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&self.path, written);
    }
}

/// `QSettings`' INI dialect, the parts of it these two keys can reach.
pub mod ini {
    /// `variantToString` for a `QString`: a leading `@` is doubled.
    pub fn variant_string(value: &str) -> String {
        if value.starts_with('@') {
            format!("@{value}")
        } else {
            value.to_string()
        }
    }

    /// `variantToString` for a `QByteArray`: each byte as a Latin-1 character.
    pub fn variant_bytes(bytes: &[u8]) -> String {
        let mut out = String::from("@ByteArray(");
        out.extend(bytes.iter().map(|b| *b as char));
        out.push(')');
        out
    }

    fn is_hex_digit(c: char) -> bool {
        c.is_ascii_hexdigit()
    }

    /// `QSettingsPrivate::iniEscapedString`
    pub fn escaped_string(text: &str) -> String {
        let mut needs_quotes = false;
        let mut escape_next_if_digit = false;
        let use_codec = !(text.starts_with("@ByteArray(") || text.starts_with("@Variant("));
        let mut out = String::new();

        for ch in text.chars() {
            let code = ch as u32;
            if ch == ';' || ch == ',' || ch == '=' {
                needs_quotes = true;
            }

            if escape_next_if_digit && is_hex_digit(ch) {
                out.push_str(&format!("\\x{code:x}"));
                continue;
            }
            escape_next_if_digit = false;

            match ch {
                '\0' => {
                    out.push_str("\\0");
                    escape_next_if_digit = true;
                }
                '\u{7}' => out.push_str("\\a"),
                '\u{8}' => out.push_str("\\b"),
                '\u{c}' => out.push_str("\\f"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                '\u{b}' => out.push_str("\\v"),
                '"' | '\\' => {
                    out.push('\\');
                    out.push(ch);
                }
                _ => {
                    if code <= 0x1f || (code >= 0x7f && !use_codec) {
                        out.push_str(&format!("\\x{code:x}"));
                        escape_next_if_digit = true;
                    } else {
                        out.push(ch);
                    }
                }
            }
        }

        if needs_quotes || out.starts_with(' ') || out.ends_with(' ') {
            out.insert(0, '"');
            out.push('"');
        }
        out
    }

    /// `QSettingsPrivate::iniUnescapedStringList`, joined back into one string
    /// when the value was split on commas (neither key here is a list).
    pub fn unescaped(raw: &str) -> String {
        let chars: Vec<char> = raw.trim().chars().collect();
        let mut parts: Vec<String> = vec![String::new()];
        let mut in_quotes = false;
        let mut i = 0;

        while i < chars.len() {
            let ch = chars[i];
            match ch {
                '"' => {
                    in_quotes = !in_quotes;
                    i += 1;
                }
                ',' if !in_quotes => {
                    // Qt drops the whitespace around a list separator.
                    let last = parts.last_mut().expect("never empty");
                    let trimmed = last.trim_end().to_string();
                    *last = trimmed;
                    parts.push(String::new());
                    i += 1;
                    while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
                        i += 1;
                    }
                }
                '\\' if i + 1 < chars.len() => {
                    let next = chars[i + 1];
                    i += 2;
                    let current = parts.last_mut().expect("never empty");
                    match next {
                        'a' => current.push('\u{7}'),
                        'b' => current.push('\u{8}'),
                        'f' => current.push('\u{c}'),
                        'n' => current.push('\n'),
                        'r' => current.push('\r'),
                        't' => current.push('\t'),
                        'v' => current.push('\u{b}'),
                        'x' => {
                            let mut value: u32 = 0;
                            while i < chars.len() && chars[i].is_ascii_hexdigit() {
                                value = value
                                    .wrapping_mul(16)
                                    .wrapping_add(chars[i].to_digit(16).unwrap_or(0));
                                i += 1;
                            }
                            current.push(char::from_u32(value).unwrap_or('\u{fffd}'));
                        }
                        '0'..='7' => {
                            let mut value: u32 = next.to_digit(8).unwrap_or(0);
                            while i < chars.len() && ('0'..='7').contains(&chars[i]) {
                                value = value * 8 + chars[i].to_digit(8).unwrap_or(0);
                                i += 1;
                            }
                            current.push(char::from_u32(value).unwrap_or('\u{fffd}'));
                        }
                        '\n' | '\r' => {}
                        other => current.push(other),
                    }
                }
                ';' if !in_quotes => break,
                _ => {
                    parts.last_mut().expect("never empty").push(ch);
                    i += 1;
                }
            }
        }

        parts.join(", ")
    }

    /// `stringToVariant` read as a string.
    pub fn string_value(raw: &str) -> String {
        let text = unescaped(raw);
        if let Some(rest) = text.strip_prefix("@@") {
            return format!("@{rest}");
        }
        if text.starts_with("@ByteArray(") && text.ends_with(')') {
            return text["@ByteArray(".len()..text.len() - 1].to_string();
        }
        text
    }

    /// `stringToVariant(...).toByteArray()`
    pub fn bytes_value(raw: &str) -> Vec<u8> {
        let text = unescaped(raw);
        if text.starts_with("@ByteArray(") && text.ends_with(')') {
            return text["@ByteArray(".len()..text.len() - 1]
                .chars()
                .map(|c| c as u32 as u8)
                .collect();
        }
        string_value(raw).into_bytes()
    }

    fn is_general(section: &str) -> bool {
        section.eq_ignore_ascii_case("General")
    }

    /// The keys of the `[General]` section (and any before a section header),
    /// with their raw values.
    pub fn read_general(text: &str) -> Vec<(String, String)> {
        let mut section = "General".to_string();
        let mut out = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].to_string();
                continue;
            }
            if !is_general(&section) {
                continue;
            }
            if let Some(eq) = line.find('=') {
                out.push((
                    line[..eq].trim().to_string(),
                    line[eq + 1..].trim().to_string(),
                ));
            }
        }
        out
    }

    /// The file with these keys set in `[General]`, everything else kept.
    pub fn write_general(existing: &str, values: &[(&str, String)]) -> String {
        let mut general: Vec<(String, String)> = read_general(existing)
            .into_iter()
            .filter(|(key, _)| !values.iter().any(|(k, _)| k == key))
            .collect();
        general.extend(values.iter().map(|(k, v)| (k.to_string(), v.clone())));
        general.sort_by(|a, b| a.0.cmp(&b.0));

        // Other sections, verbatim.
        let mut others = String::new();
        let mut section = "General".to_string();
        for line in existing.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                section = trimmed[1..trimmed.len() - 1].to_string();
                if !is_general(&section) {
                    others.push('\n');
                    others.push_str(trimmed);
                    others.push('\n');
                }
                continue;
            }
            if !is_general(&section) && !trimmed.is_empty() {
                others.push_str(trimmed);
                others.push('\n');
            }
        }

        let mut out = String::from("[General]\n");
        for (key, value) in general {
            out.push_str(&key);
            out.push('=');
            out.push_str(&value);
            out.push('\n');
        }
        out.push_str(&others);
        out
    }
}

#[cfg(windows)]
mod registry {
    use super::{targets_from_json, targets_json, Saved, Store};
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    const KEY: &str = "Software\\CasparCG\\TemplatePush";

    pub struct Registry;

    impl Store for Registry {
        fn load(&self) -> Saved {
            let mut saved = Saved::default();
            let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(KEY) else {
                return saved;
            };
            if let Ok(source) = key.get_value::<String, _>("source") {
                saved.source = super::ini::string_value(&format!(
                    "\"{}\"",
                    source.replace('\\', "\\\\").replace('"', "\\\"")
                ));
            }
            if let Ok(targets) = key.get_value::<String, _>("targets") {
                if let Some(inner) = targets
                    .strip_prefix("@ByteArray(")
                    .and_then(|t| t.strip_suffix(')'))
                {
                    let bytes: Vec<u8> = inner.chars().map(|c| c as u32 as u8).collect();
                    saved.targets = targets_from_json(&bytes);
                }
            }
            saved
        }

        fn save(&self, saved: &Saved) {
            let Ok((key, _)) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(KEY) else {
                return;
            };
            let _ = key.set_value("source", &super::ini::variant_string(&saved.source));
            let _ = key.set_value(
                "targets",
                &super::ini::variant_bytes(&targets_json(&saved.targets)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_round_trip() {
        let rows = vec![
            TargetRow {
                send: true,
                name: "Gallery".into(),
                address: "10.0.0.5:3000".into(),
                token: "t".into(),
            },
            TargetRow {
                send: false,
                name: "".into(),
                address: "https://example.com/relay.php".into(),
                token: "".into(),
            },
            TargetRow {
                send: true,
                name: "Hub".into(),
                address: "github:acme/templates@dev".into(),
                token: "".into(),
            },
        ];
        let json = targets_json(&rows);
        assert!(String::from_utf8_lossy(&json).starts_with(
            r#"[{"host":"10.0.0.5","name":"Gallery","port":3000,"send":true,"token":"t"}"#
        ));
        assert_eq!(targets_from_json(&json), rows);
    }

    #[test]
    fn ini_escaping_round_trips() {
        for text in [
            "plain",
            "C:\\CasparCG\\templates",
            "@at",
            " spaced ",
            "a,b;c=d",
            "quote\"d",
            "tab\there",
        ] {
            let raw = ini::escaped_string(&ini::variant_string(text));
            assert_eq!(ini::string_value(&raw), text, "{raw}");
        }
        let bytes = br#"[{"host":"x","name":"Caf\u00e9 \u00e9"}]"#.to_vec();
        let raw = ini::escaped_string(&ini::variant_bytes(&bytes));
        assert_eq!(ini::bytes_value(&raw), bytes);
    }

    #[test]
    fn a_file_keeps_what_it_does_not_own() {
        let dir = std::env::temp_dir().join(format!("caspar-push-settings-{}", std::process::id()));
        let path = dir.join("TemplatePush.conf");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, "[General]\nother=1\n\n[Window]\ngeometry=abc\n").unwrap();

        let store = IniFile::new(&path);
        let saved = Saved {
            source: "/srv/templates".into(),
            targets: vec![TargetRow::fresh()],
        };
        store.save(&saved);
        assert_eq!(store.load(), saved);

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("other=1"));
        assert!(text.contains("[Window]\ngeometry=abc"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
