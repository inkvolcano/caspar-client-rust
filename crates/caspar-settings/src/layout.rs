//! Named layouts (`Common/LayoutPreset.h` and what `LayoutPresetBar` does with
//! it): which configuration rows make up a panel arrangement, and the JSON a
//! preset is stored as in the `LayoutPreset` table's `Data` column.
//!
//! The arrangement itself is configuration rows in the client's database
//! (`LayoutColumnOrder`, `LayoutPanel1`..`4`, and per panel its size mode,
//! height, span, anchor and collapsed state), so it moves between the C++ and
//! the Rust client with the database. A preset's JSON is the portable form of
//! one arrangement: [`capture`] reads it out of a configuration exactly as the
//! C++ "Save" does, and [`apply`] gives the rows the C++ "Apply" would write.
//!
//! Checked against the original header by the oracle (`layout.golden`).

use std::collections::BTreeMap;

use crate::ini::Key;
use caspar_common::panel_registry;
use caspar_common::qt_json::{self, Json, JsonObject};

/// Stored in the `Scope` column; on disk, so never renamed.
pub const SCOPE_PANEL: &str = "panel";
/// Scope simple.
pub const SCOPE_SIMPLE: &str = "simple";

/// Whether `scope` is a known layout scope.
pub fn is_known_scope(scope: &str) -> bool {
    scope == SCOPE_PANEL || scope == SCOPE_SIMPLE
}

/// `LayoutPreset::keysFor`: the configuration keys a preset of this scope
/// owns, in the original's order. Empty for an unknown scope.
pub fn keys_for(scope: &str) -> Vec<String> {
    if scope == SCOPE_SIMPLE {
        return [
            "SimpleLayoutColumnOrder",
            "SimpleLayoutPanel1",
            "SimpleLayoutPanel2",
            "SimpleLayoutPanel3",
            "SimpleLayoutPanel4",
            "SimpleModeColumns",
            "SimpleModeRows",
            "SimpleModeShowPlayStop",
            "SimpleModeShowPreview",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
    }
    if scope != SCOPE_PANEL {
        return Vec::new();
    }
    let mut keys: Vec<String> = [
        "LayoutColumnOrder",
        "LayoutPanel1",
        "LayoutPanel2",
        "LayoutPanel3",
        "LayoutPanel4",
        "ShowEmptyPanels",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for panel in panel_registry::ids() {
        keys.push(format!("PanelSizeMode_{panel}"));
        keys.push(format!("PanelCollapsed_{panel}"));
        keys.push(format!("PanelSpan_{panel}"));
        keys.push(format!("PanelSpanDir_{panel}"));
        keys.push(format!("PanelAnchor_{panel}"));
        keys.push(format!("{panel}PanelHeight"));
    }
    keys
}

/// `LayoutPreset::serialise`: a compact JSON object of strings, keys in QMap
/// (UTF-16) order.
pub fn serialise(values: &BTreeMap<String, String>) -> String {
    let mut object = JsonObject::new();
    for (k, v) in values {
        object.insert(k, Json::String(v.clone()));
    }
    String::from_utf8(qt_json::to_compact(&Json::Object(object)).into_bytes())
        .expect("the JSON writer produces UTF-8")
}

/// `LayoutPreset::deserialise`: only the keys the scope owns, and only string
/// values, so a preset from a later version applies as far as it can and a
/// hand-written non-string is skipped rather than stored as "true".
pub fn deserialise(json: &str, scope: &str) -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    let Some(Json::Object(object)) = qt_json::document(json.as_bytes()) else {
        return values;
    };
    for key in keys_for(scope) {
        if let Some(Json::String(s)) = object.get(&key) {
            values.insert(key, s.clone());
        }
    }
    values
}

/// Keys of a map from [`deserialise`] or [`capture`] in QMap order (UTF-16).
pub fn ordered(values: &BTreeMap<String, String>) -> Vec<(&String, &String)> {
    let mut v: Vec<_> = values.iter().collect();
    v.sort_by_key(|e| Key(e.0.clone()));
    v
}

/// What "Save" in the layout preset bar stores: every key the scope owns that
/// has a non-empty value. `config` is `getConfigurationByName(key).getValue()`
/// (empty for a missing row).
pub fn capture(scope: &str, config: impl Fn(&str) -> String) -> BTreeMap<String, String> {
    keys_for(scope)
        .into_iter()
        .filter_map(|key| {
            let value = config(&key);
            (!value.is_empty()).then_some((key, value))
        })
        .collect()
}

/// What "Apply" writes for a stored preset: every key the scope owns, with the
/// preset's value or empty (a key the preset lacks was at its default when it
/// was saved). `None` when the preset holds nothing this version understands,
/// in which case the original changes nothing.
pub fn apply(json: &str, scope: &str) -> Option<Vec<(String, String)>> {
    let values = deserialise(json, scope);
    if values.is_empty() {
        return None;
    }
    Some(
        keys_for(scope)
            .into_iter()
            .map(|key| {
                let value = values.get(&key).cloned().unwrap_or_default();
                (key, value)
            })
            .collect(),
    )
}

/// `QChar::isSpace`.
fn is_qt_space(c: char) -> bool {
    // Below U+0100 Qt lists them; above, it is the Unicode separators (Zs, Zl,
    // Zp), which is what `char::is_whitespace` holds up there.
    matches!(c, '\t'..='\r' | ' ' | '\u{85}' | '\u{a0}') || (c as u32 > 0xff && c.is_whitespace())
}

/// `QString::simplified`.
fn simplified(s: &str) -> String {
    s.split(is_qt_space)
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `LayoutPreset::sanitiseName`: whitespace collapsed, control characters
/// removed, at most 60 characters (UTF-16 units). Empty means decline.
pub fn sanitise_name(name: &str) -> String {
    let cleaned: String = simplified(name)
        .chars()
        .filter(|&c| !(c <= '\u{1f}' || c == '\u{7f}'))
        .collect();
    let units: Vec<u16> = cleaned.encode_utf16().collect();
    if units.len() > 60 {
        String::from_utf16_lossy(&units[..60])
            .trim_matches(is_qt_space)
            .to_string()
    } else {
        cleaned
    }
}

/// `LayoutPreset::sameName`: trimmed and compared case-insensitively.
pub fn same_name(left: &str, right: &str) -> bool {
    qtcompat::compare_case_insensitive(
        left.trim_matches(is_qt_space),
        right.trim_matches(is_qt_space),
    )
    .is_eq()
}

#[cfg(test)]
mod mutants_tests {
    //! Added by mutation testing (item 365).
    use super::*;

    #[test]
    fn known_scopes() {
        assert!(is_known_scope(SCOPE_PANEL));
        assert!(is_known_scope(SCOPE_SIMPLE));
        assert!(!is_known_scope("Panel"));
        assert!(!is_known_scope(""));
    }

    #[test]
    fn names_are_simplified_like_qstring() {
        assert_eq!(sanitise_name(" a\u{a0}\u{85}\u{2003}b\t"), "a b");
        assert_eq!(sanitise_name("中文 name"), "中文 name");
        assert_eq!(sanitise_name("a\u{1}b\u{7f}"), "ab");
        let sixty = "x".repeat(60);
        assert_eq!(sanitise_name(&sixty), sixty);
        assert_eq!(
            sanitise_name(&format!("{} yz", "x".repeat(59))),
            "x".repeat(59)
        );
    }
}
