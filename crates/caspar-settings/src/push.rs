//! The Push tool's saved state: `PushWindow::loadSettings` / `saveSettings`.
//!
//! Stored in `QSettings("CasparCG", "TemplatePush")` as two values:
//! `source`, the template folder, and `targets`, a byte array holding a compact
//! JSON array of `{"host","name","port","send","token"}` objects.
//!
//! How an address is taken apart (`PushTarget::readAddress`) is the Push
//! tool's business; this module stores and returns what it is given.

use crate::store::Settings;
use crate::value::Value;
use caspar_common::qt_json::{self, Json, JsonObject, JsonValue};

/// `QSettings` organisation and application of the Push tool.
pub const ORGANIZATION: &str = "CasparCG";
/// Application.
pub const APPLICATION: &str = "TemplatePush";

/// One saved target, as stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredTarget {
    /// The "use" checkbox. Missing or not a boolean reads as checked.
    pub send: bool,
    /// Name.
    pub name: String,
    /// The host of a client, or the whole address of a relay or GitHub target.
    pub host: String,
    /// Missing, or not a whole number, reads as 3000.
    pub port: i32,
    /// Token sent with each push.
    pub token: String,
}

impl StoredTarget {
    /// The address column as `loadSettings` fills it: a relay URL or
    /// `github:` address whole, otherwise `host:port`.
    pub fn address(&self) -> String {
        let whole = self.host.contains("://")
            || self
                .host
                .get(..7)
                .is_some_and(|p| p.eq_ignore_ascii_case("github:"));
        if whole {
            self.host.clone()
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

/// What the Push tool saves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PushSettings {
    /// Source.
    pub source: String,
    /// The saved targets.
    pub targets: Vec<StoredTarget>,
}

impl PushSettings {
    /// `loadSettings`, without the table. Note the tool adds one empty row when
    /// this has no targets.
    pub fn load(settings: &Settings) -> PushSettings {
        let source = settings.string("source");
        let bytes = settings
            .value("targets")
            .map(|v| v.to_byte_array())
            .unwrap_or_default();
        let targets = match qt_json::document(&bytes) {
            Some(Json::Array(items)) => items
                .iter()
                .map(|item| {
                    let empty = JsonObject::new();
                    let entry = match item {
                        Json::Object(o) => o,
                        _ => &empty,
                    };
                    StoredTarget {
                        send: entry.get("send").bool_or(true),
                        name: entry.get("name").str().to_string(),
                        host: entry.get("host").str().to_string(),
                        port: entry.get("port").int_or(3000),
                        token: entry.get("token").str().to_string(),
                    }
                })
                .collect(),
            _ => Vec::new(),
        };
        PushSettings { source, targets }
    }

    /// The `targets` value, exactly as `saveSettings` writes it.
    pub fn targets_json(&self) -> Vec<u8> {
        let array: Vec<Json> = self
            .targets
            .iter()
            .map(|t| {
                let mut entry = JsonObject::new();
                entry.insert("send", Json::Bool(t.send));
                entry.insert("name", Json::String(t.name.clone()));
                entry.insert("host", Json::String(t.host.clone()));
                entry.insert("port", Json::Integer(t.port.into()));
                entry.insert("token", Json::String(t.token.clone()));
                Json::Object(entry)
            })
            .collect();
        qt_json::to_compact(&Json::Array(array)).into_bytes()
    }

    /// `saveSettings`. The source is stored trimmed, as the tool does.
    pub fn save(&self, settings: &mut Settings) {
        settings.set_value("source", Value::String(self.source.trim().to_string()));
        settings.set_value("targets", Value::ByteArray(self.targets_json()));
    }
}
