//! `Common/LayoutPreset.h`: named layouts, saving the arrangement of the
//! panels under a name and putting it back later.
//!
//! A layout is a couple of dozen configuration rows: which columns exist and
//! in what order, which panels sit in each, and for every panel its size mode,
//! height, span, span direction, collapsed state and anchor. There are two
//! independent arrangements, the normal one and Simple Mode's, told apart by
//! scope; a preset saved in one is never offered in the other.
//!
//! The per-panel keys are not namespaced by mode (Simple Mode reads the same
//! ones), so they belong to the normal scope, and a Simple Mode preset carries
//! the column arrangement and the button grid rather than panel sizing.
//!
//! A preset is stored as the compact JSON `QJsonDocument` writes; [`serialise`]
//! writes the same bytes (keys in UTF-16 order, Qt's escapes), so a preset
//! saved by either client reads the same in the other.

use crate::panel_registry;
use crate::qt_json::{self, Json};
use std::collections::BTreeMap;

/// Stored in the Scope column, so these are on disk and cannot be renamed
/// without a migration.
pub const SCOPE_PANEL: &str = "panel";
/// Scope simple.
pub const SCOPE_SIMPLE: &str = "simple";

/// Whether `scope` is a known layout scope.
pub fn is_known_scope(scope: &str) -> bool {
    scope == SCOPE_PANEL || scope == SCOPE_SIMPLE
}

/// `LayoutPreset::panelIds`: every panel the layout editor can place, from
/// the registry.
pub fn panel_ids() -> Vec<&'static str> {
    panel_registry::ids()
}

/// `LayoutPreset::keysFor`: the configuration keys a preset of this scope
/// owns. Anything else is left alone when a preset is applied; an unknown
/// scope owns nothing.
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
        .map(String::from)
        .to_vec();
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
    .map(String::from)
    .to_vec();
    for panel in panel_ids() {
        keys.push(format!("PanelSizeMode_{panel}"));
        keys.push(format!("PanelCollapsed_{panel}"));
        keys.push(format!("PanelSpan_{panel}"));
        keys.push(format!("PanelSpanDir_{panel}"));
        keys.push(format!("PanelAnchor_{panel}"));
        keys.push(format!("{panel}PanelHeight"));
    }
    keys
}

/// A JSON string as `QJsonDocument` writes it: `"`, `\` and control
/// characters escaped (`\b \f \n \r \t`, otherwise `\u00xx`), everything else
/// as UTF-8, `/` included.
pub(crate) fn qt_json_string(text: &str, out: &mut String) {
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
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u00{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// `LayoutPreset::serialise`: the values as a compact JSON object.
pub fn serialise(values: &BTreeMap<String, String>) -> String {
    // QJsonObject keeps its keys in QString order, which is UTF-16 order.
    let mut entries: Vec<(&String, &String)> = values.iter().collect();
    entries.sort_by(|a, b| qtcompat::compare_utf16(a.0, b.0));

    let mut json = String::from("{");
    for (i, (key, value)) in entries.into_iter().enumerate() {
        if i > 0 {
            json.push(',');
        }
        qt_json_string(key, &mut json);
        json.push(':');
        qt_json_string(value, &mut json);
    }
    json.push('}');
    json
}

/// `LayoutPreset::deserialise`: reads a stored preset back. Only keys the
/// scope owns, and only string values, are returned, so a preset carrying
/// keys or types this client does not expect is applied as far as it can be
/// rather than refused; anything that is not a JSON object gives nothing.
pub fn deserialise(json: &str, scope: &str) -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    // QJsonDocument::fromJson(json.toUtf8()): Qt's reader, so a preset with
    // an unknown escape or a byte order mark reads as in the original, and
    // one Qt refuses (1e400, a trailing comma) gives nothing here too.
    let Some(Json::Object(object)) = qt_json::document(json.as_bytes()) else {
        return values;
    };
    for key in keys_for(scope) {
        if let Some(Json::String(value)) = object.get(&key) {
            values.insert(key, value.clone());
        }
    }
    values
}

/// `QString::simplified()`: trimmed, and every run of whitespace inside made
/// one space.
pub(crate) fn simplified(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `LayoutPreset::sanitiseName`: a name the operator typed, made safe to
/// store and show. Empty means nothing usable was given.
///
/// The cap is 60 UTF-16 units, as the original counts. Where the cut splits
/// a surrogate pair the original keeps half of it, which a Rust string cannot
/// hold: U+FFFD stands in for it, which is also what Qt writes when it saves
/// that half as UTF-8.
pub fn sanitise_name(name: &str) -> String {
    let cleaned: String = simplified(name)
        .chars()
        .filter(|&c| !matches!(c as u32, 0x00..=0x1f | 0x7f))
        .collect();

    if cleaned.encode_utf16().count() <= 60 {
        return cleaned;
    }
    let mut units = 0;
    let mut cut = String::new();
    for c in cleaned.chars() {
        units += c.len_utf16();
        if units > 60 {
            if units == 61 && c.len_utf16() == 2 {
                cut.push('\u{fffd}');
            }
            break;
        }
        cut.push(c);
    }
    cut.trim().to_string()
}

/// `LayoutPreset::sameName`: names compare without case or surrounding
/// space.
pub fn same_name(left: &str, right: &str) -> bool {
    qtcompat::compare_case_insensitive(left.trim(), right.trim()) == std::cmp::Ordering::Equal
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-layoutpreset.cpp`.

    use super::*;
    use std::collections::HashSet;

    #[test]
    fn each_scope_owns_its_own_arrangement() {
        let panel = keys_for(SCOPE_PANEL);
        let simple = keys_for(SCOPE_SIMPLE);
        let has = |keys: &[String], k: &str| keys.iter().any(|x| x == k);
        assert!(!panel.is_empty(), "the normal scope owns something");
        assert!(!simple.is_empty(), "the Simple Mode scope owns something");
        assert!(
            has(&panel, "LayoutColumnOrder"),
            "the normal scope owns the column order"
        );
        assert!(
            has(&panel, "LayoutPanel1"),
            "and the first column's contents"
        );
        assert!(has(&panel, "LayoutPanel4"), "and the fourth's");
        assert!(
            has(&simple, "SimpleLayoutColumnOrder"),
            "Simple Mode owns its own column order"
        );
        assert!(
            has(&simple, "SimpleLayoutPanel1"),
            "and its own column contents"
        );
        assert!(
            has(&simple, "SimpleModeColumns"),
            "and the button grid width"
        );
        assert!(has(&simple, "SimpleModeRows"), "and its height");
    }

    #[test]
    fn the_two_scopes_never_claim_the_same_key() {
        let panel: HashSet<String> = keys_for(SCOPE_PANEL).into_iter().collect();
        for key in keys_for(SCOPE_SIMPLE) {
            assert!(
                !panel.contains(&key),
                "\"{key}\" is claimed by only one scope"
            );
        }
    }

    #[test]
    fn every_panel_is_saved_in_every_way_it_can_be_arranged() {
        let keys = keys_for(SCOPE_PANEL);
        let panels = panel_ids();
        assert!(
            panels.len() >= 15,
            "every panel the editor offers is listed"
        );
        let has = |k: String| keys.contains(&k);
        for panel in panels {
            assert!(
                has(format!("PanelSizeMode_{panel}")),
                "{panel}: size mode is saved"
            );
            assert!(
                has(format!("PanelCollapsed_{panel}")),
                "{panel}: collapsed state is saved"
            );
            assert!(has(format!("PanelSpan_{panel}")), "{panel}: span is saved");
            assert!(
                has(format!("PanelSpanDir_{panel}")),
                "{panel}: span direction is saved"
            );
            assert!(
                has(format!("PanelAnchor_{panel}")),
                "{panel}: anchor is saved"
            );
            assert!(
                has(format!("{panel}PanelHeight")),
                "{panel}: height is saved"
            );
        }
    }

    #[test]
    fn nothing_outside_the_layout_is_owned() {
        let panel = keys_for(SCOPE_PANEL);
        let simple = keys_for(SCOPE_SIMPLE);
        for key in [
            "AutoSaveEnabled",
            "AllowShellCommands",
            "PreviewLegacyMode",
            "PreviewAutoPlayVideo",
            "RelayUrl",
            "RelayToken",
            "RelayPacks",
            "HotkeyPlay",
            "PreviewModifier",
            "DatabaseVersion",
            "Theme",
            "SheetsApiKey",
            "RundownRepository",
            "FontSize",
        ] {
            assert!(
                !panel.iter().any(|k| k == key),
                "the normal scope leaves \"{key}\" alone"
            );
            assert!(
                !simple.iter().any(|k| k == key),
                "Simple Mode leaves \"{key}\" alone"
            );
        }
    }

    #[test]
    fn an_unknown_scope_owns_nothing() {
        assert!(keys_for("").is_empty(), "an empty scope owns nothing");
        assert!(
            keys_for("nonsense").is_empty(),
            "an unknown scope owns nothing"
        );
        assert!(is_known_scope(SCOPE_PANEL), "panel is a known scope");
        assert!(is_known_scope(SCOPE_SIMPLE), "simple is a known scope");
        assert!(!is_known_scope("nonsense"), "and nonsense is not");
    }

    #[test]
    fn the_round_trip_keeps_what_was_saved() {
        let mut values = BTreeMap::new();
        for (k, v) in [
            ("LayoutColumnOrder", "panel1,mainwindow,panel2"),
            ("LayoutPanel1", "Library,Preview"),
            ("PanelSpan_Library", "2"),
            ("LibraryPanelHeight", "480"),
            ("PanelCollapsed_Clock", "true"),
        ] {
            values.insert(k.to_string(), v.to_string());
        }
        let back = deserialise(&serialise(&values), SCOPE_PANEL);
        assert_eq!(back.len(), values.len(), "every saved key came back");
        assert_eq!(
            back["LayoutColumnOrder"], "panel1,mainwindow,panel2",
            "the column order survived"
        );
        assert_eq!(
            back["LayoutPanel1"], "Library,Preview",
            "a column's contents survived"
        );
        assert_eq!(back["PanelSpan_Library"], "2", "a span survived");
        assert_eq!(back["LibraryPanelHeight"], "480", "a height survived");
        assert_eq!(
            back["PanelCollapsed_Clock"], "true",
            "a collapsed state survived"
        );
    }

    #[test]
    fn a_key_the_scope_does_not_own_is_not_applied_from_a_preset() {
        let json =
            r#"{"LayoutColumnOrder":"panel1","AllowShellCommands":"true","RelayToken":"secret"}"#;
        let values = deserialise(json, SCOPE_PANEL);
        assert!(
            values.contains_key("LayoutColumnOrder"),
            "the layout key is read"
        );
        assert!(
            !values.contains_key("AllowShellCommands"),
            "a setting outside the scope is refused"
        );
        assert!(!values.contains_key("RelayToken"), "and so is a token");
        assert_eq!(values.len(), 1, "exactly one key survived");
    }

    #[test]
    fn a_simple_preset_cannot_rewrite_the_normal_layout() {
        let json = r#"{"SimpleLayoutColumnOrder":"mainwindow","SimpleModeColumns":"6"}"#;
        assert!(
            deserialise(json, SCOPE_PANEL).is_empty(),
            "a Simple Mode preset read as a normal one applies nothing"
        );
        assert_eq!(
            deserialise(json, SCOPE_SIMPLE).len(),
            2,
            "and read as its own scope it applies both keys"
        );
    }

    #[test]
    fn rubbish_is_refused_rather_than_half_applied() {
        assert!(
            deserialise("", SCOPE_PANEL).is_empty(),
            "an empty preset applies nothing"
        );
        assert!(
            deserialise("not json at all", SCOPE_PANEL).is_empty(),
            "unparseable data applies nothing"
        );
        assert!(
            deserialise("[1,2,3]", SCOPE_PANEL).is_empty(),
            "a JSON array is not a preset"
        );
        let typed = r#"{"LayoutColumnOrder":"panel1","LayoutPanel1":42,"LayoutPanel2":true}"#;
        let values = deserialise(typed, SCOPE_PANEL);
        assert_eq!(values.len(), 1, "only the string value was taken");
        assert!(
            !values.contains_key("LayoutPanel1"),
            "a number is not turned into a setting"
        );
        assert!(
            !values.contains_key("LayoutPanel2"),
            "and neither is a boolean"
        );
    }

    #[test]
    fn names_are_tidied_rather_than_trusted() {
        assert_eq!(
            sanitise_name("  Studio A  "),
            "Studio A",
            "surrounding space goes"
        );
        assert_eq!(
            sanitise_name("Studio\tA"),
            "Studio A",
            "a tab becomes a space"
        );
        assert_eq!(
            sanitise_name("Studio\nA"),
            "Studio A",
            "and so does a newline"
        );
        assert!(
            !sanitise_name("Studio\x01A").contains('\x01'),
            "a control character is removed"
        );
        assert!(sanitise_name("").is_empty(), "an empty name stays empty");
        assert!(
            sanitise_name("     ").is_empty(),
            "and so does one of only spaces"
        );
        assert!(
            sanitise_name(&"x".repeat(500)).chars().count() <= 60,
            "a very long name is cut to something a list can show"
        );
    }

    #[test]
    fn names_collide_regardless_of_case() {
        assert!(same_name("Studio", "studio"), "case is ignored");
        assert!(
            same_name("Studio A", " Studio A "),
            "so is surrounding space"
        );
        assert!(
            !same_name("Studio A", "Studio B"),
            "but different names differ"
        );
        assert!(
            !same_name("Studio", ""),
            "and nothing matches an empty name"
        );
    }

    #[test]
    fn serialise_writes_what_qt_writes() {
        let mut values = BTreeMap::new();
        values.insert("b".to_string(), "x\"y\\z/\n\u{1}é".to_string());
        values.insert("a".to_string(), "1".to_string());
        assert_eq!(
            serialise(&values),
            "{\"a\":\"1\",\"b\":\"x\\\"y\\\\z/\\n\\u0001é\"}"
        );
        assert_eq!(serialise(&BTreeMap::new()), "{}");
    }
}
