//! `Common/PanelRegistry.h`: every panel the client has, declared once.
//!
//! Adding a panel used to mean editing six shared files; miss one and the
//! panel half-worked (placeable but not sized, or sized but not saved in a
//! named layout). The iNews panel was exactly that. Everything that kept its
//! own copy of the list now reads this one.

use crate::global::panel;

/// `PanelRegistry::Entry`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// The panel's id, as layouts store it.
    pub id: &'static str,
    /// Name shown in menus.
    pub display_name: &'static str,
    /// 0 means no fixed default: the panel takes what the column gives it.
    pub default_height: i32,
    /// What a collapsed panel shrinks to; 25 is the tab header on its own.
    pub compact_height: i32,
    /// `"fixed"`, `"resizable"` or `"expanding"`.
    pub default_size_mode: &'static str,
    /// Kept for the people already using it, not offered to anyone else
    /// unless legacy panels are turned on.
    pub legacy: bool,
}

const fn entry(
    id: &'static str,
    display_name: &'static str,
    default_height: i32,
    compact_height: i32,
    default_size_mode: &'static str,
) -> Entry {
    Entry {
        id,
        display_name,
        default_height,
        compact_height,
        default_size_mode,
        legacy: false,
    }
}

const ALL: &[Entry] = &[
    entry(
        "AudioLevels",
        "Audio Levels",
        panel::DEFAULT_AUDIOLEVELS_HEIGHT,
        panel::COMPACT_AUDIOLEVELS_HEIGHT,
        "fixed",
    ),
    entry(
        "Preview",
        "Preview",
        panel::DEFAULT_PREVIEW_HEIGHT,
        panel::COMPACT_PREVIEW_HEIGHT,
        "resizable",
    ),
    entry("Library", "Library", 0, 25, "expanding"),
    // 86 lines of countdown LCD inherited at the fork and never touched, named
    // after a product most people running this client do not have.
    Entry {
        legacy: true,
        ..entry("Duration", "iNews", 0, 25, "fixed")
    },
    entry("StatusBar", "Status Bar", 0, 25, "fixed"),
    entry(
        "Clock",
        "Clock",
        panel::DEFAULT_CLOCK_HEIGHT,
        panel::COMPACT_CLOCK_HEIGHT,
        "fixed",
    ),
    entry("ServerStatus", "Server Status", 0, 25, "fixed"),
    entry("Activity", "Activity", 0, 25, "expanding"),
    entry("TriggerBanks", "Trigger Banks", 0, 25, "fixed"),
    entry(
        "Live",
        "Live",
        panel::DEFAULT_LIVE_HEIGHT,
        panel::COMPACT_LIVE_HEIGHT,
        "resizable",
    ),
    // NDI shares the Live default height and has always collapsed to a bare
    // tab header rather than to a compact height of its own.
    entry("NDI", "NDI", panel::DEFAULT_LIVE_HEIGHT, 25, "resizable"),
    entry(
        "Performance",
        "Performance",
        panel::DEFAULT_PERFORMANCE_HEIGHT,
        panel::COMPACT_PERFORMANCE_HEIGHT,
        "fixed",
    ),
    entry(
        "HttpLog",
        "Http Log",
        panel::DEFAULT_HTTPLOG_HEIGHT,
        panel::COMPACT_HTTPLOG_HEIGHT,
        "fixed",
    ),
    entry(
        "Sheets",
        "Google Sheets",
        panel::DEFAULT_SHEETS_HEIGHT,
        panel::COMPACT_SHEETS_HEIGHT,
        "resizable",
    ),
    entry(
        "Shotbox",
        "Shotbox",
        panel::DEFAULT_SHOTBOX_HEIGHT,
        panel::COMPACT_SHOTBOX_HEIGHT,
        "resizable",
    ),
    entry("Inspector", "Inspector", 0, 25, "expanding"),
    entry(
        "SimpleInspector",
        "Simple Inspector",
        panel::DEFAULT_SIMPLE_INSPECTOR_HEIGHT,
        25,
        "resizable",
    ),
];

/// `PanelRegistry::all()`, in the order the editor lists them.
pub fn all() -> &'static [Entry] {
    ALL
}

fn find(id: &str) -> Option<&'static Entry> {
    ALL.iter().find(|p| p.id == id)
}

/// `PanelRegistry::ids()`.
pub fn ids() -> Vec<&'static str> {
    ALL.iter().map(|p| p.id).collect()
}

/// `PanelRegistry::offeredIds`: what the layout editor offers. Everything
/// else still uses [`ids`], because a panel somebody already placed has to keep
/// working.
pub fn offered_ids(include_legacy: bool) -> Vec<&'static str> {
    ALL.iter()
        .filter(|p| include_legacy || !p.legacy)
        .map(|p| p.id)
        .collect()
}

/// Whether panel `id` is a legacy panel.
pub fn is_legacy(id: &str) -> bool {
    find(id).is_some_and(|p| p.legacy)
}

/// Whether `id` is a known panel.
pub fn contains(id: &str) -> bool {
    find(id).is_some()
}

/// The display name, falling back to the id.
pub fn display_name(id: &str) -> String {
    match find(id) {
        Some(p) if !p.display_name.is_empty() => p.display_name.to_string(),
        _ => id.to_string(),
    }
}

/// The default height of panel `id`; 0 for an unknown panel.
pub fn default_height(id: &str) -> i32 {
    find(id).map_or(0, |p| p.default_height)
}

/// Just the tab header for an unknown panel.
pub fn compact_height(id: &str) -> i32 {
    find(id).map_or(25, |p| p.compact_height)
}

/// The default size mode of panel `id`; `"fixed"` for an unknown panel.
pub fn default_size_mode(id: &str) -> &'static str {
    find(id).map_or("fixed", |p| p.default_size_mode)
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-panelregistry.cpp`: every consumer answering
    //! from the same list, and no id existing in one place and not another.

    use super::*;
    use crate::layout_preset;
    use std::collections::HashSet;

    #[test]
    fn every_panel_is_fully_described() {
        let panels = all();
        assert!(
            panels.len() >= 16,
            "every panel the client has is registered"
        );
        let mut seen_ids = HashSet::new();
        let mut seen_names = HashSet::new();
        for p in panels {
            assert!(!p.id.is_empty(), "a panel has an id");
            assert!(
                !p.display_name.is_empty(),
                "\"{}\" has something to call itself",
                p.id
            );
            assert!(seen_ids.insert(p.id), "\"{}\" is registered once", p.id);
            assert!(
                seen_names.insert(p.display_name),
                "\"{}\" is not a name another panel already uses",
                p.display_name
            );
            assert!(
                p.compact_height > 0,
                "\"{}\" leaves something to click when collapsed",
                p.id
            );
            assert!(
                p.default_height == 0 || p.default_height >= p.compact_height,
                "\"{}\" opens no smaller than it collapses",
                p.id
            );
            assert!(
                matches!(p.default_size_mode, "fixed" | "resizable" | "expanding"),
                "\"{}\" starts in a mode the combo offers",
                p.id
            );
        }
    }

    #[test]
    fn a_named_layout_saves_every_panel_that_can_be_placed() {
        let registered = ids();
        let saved = layout_preset::panel_ids();
        assert_eq!(
            saved.len(),
            registered.len(),
            "a named layout covers exactly the registered panels"
        );
        for id in &registered {
            assert!(saved.contains(id), "\"{id}\" is saved by a named layout");
        }
        for id in &saved {
            assert!(
                registered.contains(id),
                "\"{id}\" is a panel that still exists"
            );
        }
    }

    #[test]
    fn every_panel_owns_its_keys() {
        let keys = layout_preset::keys_for(layout_preset::SCOPE_PANEL);
        for p in all() {
            assert!(
                keys.contains(&format!("PanelSizeMode_{}", p.id)),
                "\"{}\" saves its size mode",
                p.id
            );
            assert!(
                keys.contains(&format!("{}PanelHeight", p.id)),
                "\"{}\" saves its height",
                p.id
            );
            assert!(
                keys.contains(&format!("PanelSpan_{}", p.id)),
                "\"{}\" saves its span",
                p.id
            );
            assert!(
                keys.contains(&format!("PanelCollapsed_{}", p.id)),
                "\"{}\" saves whether it is collapsed",
                p.id
            );
        }
    }

    #[test]
    fn the_ones_that_were_missed_are_there() {
        assert!(contains("Duration"), "iNews is registered");
        assert_eq!(
            display_name("Duration"),
            "iNews",
            "and is called what the operator calls it, not what the code does"
        );
        assert!(
            layout_preset::panel_ids().contains(&"Duration"),
            "and a named layout saves it"
        );
        assert_eq!(
            default_size_mode("Duration"),
            "fixed",
            "and it has a sizing mode to start from"
        );
    }

    #[test]
    fn a_legacy_panel_is_hidden_and_not_removed() {
        assert!(is_legacy("Duration"), "iNews is legacy");
        assert!(
            !offered_ids(false).contains(&"Duration"),
            "and is not offered by default"
        );
        assert!(
            offered_ids(true).contains(&"Duration"),
            "and comes back when legacy panels are turned on"
        );
        assert!(contains("Duration"), "it is still registered");
        assert!(
            layout_preset::panel_ids().contains(&"Duration"),
            "a named layout still saves it"
        );
        assert_eq!(display_name("Duration"), "iNews", "it still has its name");
        assert_eq!(
            default_size_mode("Duration"),
            "fixed",
            "and its sizing mode"
        );
        assert_eq!(
            compact_height("Duration"),
            25,
            "and still collapses to a header"
        );

        let offered = offered_ids(false);
        for p in all().iter().filter(|p| !p.legacy) {
            assert!(offered.contains(&p.id), "\"{}\" is still offered", p.id);
        }
        assert_eq!(
            offered_ids(true).len(),
            ids().len(),
            "with legacy on, everything registered is offered"
        );
        assert!(
            offered_ids(false).len() < ids().len(),
            "and with it off, something is actually being held back"
        );
        assert!(!is_legacy("Preview"), "Preview is not legacy");
        assert!(
            !is_legacy("Teleprompter"),
            "and neither is a panel that does not exist"
        );
    }

    #[test]
    fn the_heights_are_the_ones_the_client_already_used() {
        assert_eq!(default_height("Preview"), 188, "Preview keeps its height");
        assert_eq!(default_height("Live"), 188, "Live keeps its height");
        assert_eq!(default_height("NDI"), 188, "NDI still borrows Live's");
        assert_eq!(
            default_height("AudioLevels"),
            147,
            "Audio Levels keeps its height"
        );
        assert_eq!(default_height("Clock"), 58, "Clock keeps its height");
        assert_eq!(
            default_height("Performance"),
            110,
            "Performance keeps its height"
        );
        assert_eq!(default_height("HttpLog"), 200, "Http Log keeps its height");
        assert_eq!(
            default_height("Sheets"),
            320,
            "Google Sheets keeps its height"
        );
        assert_eq!(
            default_height("SimpleInspector"),
            320,
            "Simple Inspector keeps its height"
        );
        assert_eq!(
            default_height("Library"),
            0,
            "Library still takes what it is given"
        );
        assert_eq!(default_height("Inspector"), 0, "and so does Inspector");
        assert_eq!(default_height("Duration"), 0, "and so does iNews");
        assert_eq!(
            compact_height("Preview"),
            25,
            "Preview collapses to its header"
        );
        assert_eq!(compact_height("Library"), 25, "and Library to its");
        assert_eq!(compact_height("NDI"), 25, "and NDI to its");
    }

    #[test]
    fn the_sizing_modes_are_the_ones_the_dialog_already_showed() {
        for (id, mode, what) in [
            ("AudioLevels", "fixed", "Audio Levels is fixed"),
            ("Preview", "resizable", "Preview is resizable"),
            ("Library", "expanding", "Library expands"),
            ("Inspector", "expanding", "Inspector expands"),
            ("Activity", "expanding", "Activity expands"),
            ("ServerStatus", "fixed", "Server Status is fixed"),
            ("TriggerBanks", "fixed", "Trigger Banks is fixed"),
            ("Live", "resizable", "Live is resizable"),
            ("NDI", "resizable", "NDI is resizable"),
            ("Sheets", "resizable", "Google Sheets is resizable"),
            (
                "SimpleInspector",
                "resizable",
                "Simple Inspector is resizable",
            ),
            ("Clock", "fixed", "Clock is fixed"),
            ("StatusBar", "fixed", "the Status Bar is fixed"),
        ] {
            assert_eq!(default_size_mode(id), mode, "{what}");
        }
    }

    #[test]
    fn an_unknown_id_is_harmless() {
        assert!(
            !contains("Teleprompter"),
            "an unregistered id is not registered"
        );
        assert_eq!(
            display_name("Teleprompter"),
            "Teleprompter",
            "and shows as itself rather than as blank"
        );
        assert_eq!(
            default_height("Teleprompter"),
            0,
            "and asks for no particular height"
        );
        assert_eq!(
            compact_height("Teleprompter"),
            25,
            "and still leaves a header to click"
        );
        assert_eq!(
            default_size_mode("Teleprompter"),
            "fixed",
            "and sits in the mode that disturbs the column least"
        );
        assert_eq!(display_name(""), "", "an empty id is not a panel");
        assert!(!contains(""), "and is not registered");
    }

    #[test]
    fn the_ids_are_safe_to_store() {
        for p in all() {
            assert!(
                !p.id.contains(','),
                "\"{}\" survives being joined into a column",
                p.id
            );
            assert_eq!(p.id.trim(), p.id, "\"{}\" has no edge whitespace", p.id);
            assert!(
                !p.id.contains(' '),
                "\"{}\" makes a key that matches itself",
                p.id
            );
        }
    }
}
