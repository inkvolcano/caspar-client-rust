//! Local copies of the `src/Common` pieces the shell needs before they land in
//! `caspar-common` (work item 3: `PanelRegistry.h`, `PanelFit.h` and the `Panel`
//! constants of `Global.h`).
//!
//! PORTING.md says shared code goes through its owner, so this is a stand-in, not
//! a second home: when `caspar_common::panel_registry` and `panel_fit` are merged
//! this file is deleted and its users switch to them. The values are copied from
//! the C++ exactly so that switch changes no behaviour.

/// `Global.h`, namespace `Panel`.
pub mod panel {
    pub const DEFAULT_PREVIEW_HEIGHT: i32 = 188;
    pub const DEFAULT_LIVE_HEIGHT: i32 = 188;
    pub const DEFAULT_AUDIOLEVELS_HEIGHT: i32 = 147;
    pub const DEFAULT_CLOCK_HEIGHT: i32 = 58;
    pub const COMPACT_PREVIEW_HEIGHT: i32 = 25;
    pub const COMPACT_LIVE_HEIGHT: i32 = 25;
    pub const COMPACT_AUDIOLEVELS_HEIGHT: i32 = 25;
    pub const COMPACT_CLOCK_HEIGHT: i32 = 25;
    pub const DEFAULT_PERFORMANCE_HEIGHT: i32 = 110;
    pub const COMPACT_PERFORMANCE_HEIGHT: i32 = 25;
    pub const DEFAULT_HTTPLOG_HEIGHT: i32 = 200;
    pub const COMPACT_HTTPLOG_HEIGHT: i32 = 25;
    pub const DEFAULT_SHEETS_HEIGHT: i32 = 320;
    pub const COMPACT_SHEETS_HEIGHT: i32 = 25;
    pub const DEFAULT_SHOTBOX_HEIGHT: i32 = 300;
    pub const COMPACT_SHOTBOX_HEIGHT: i32 = 25;
    pub const DEFAULT_SIMPLE_INSPECTOR_HEIGHT: i32 = 320;
}

/// `PanelRegistry.h`: every panel the client has, declared once.
pub mod panel_registry {
    use super::panel::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Entry {
        pub id: &'static str,
        pub display_name: &'static str,
        /// 0 means no fixed default: the panel takes what the column gives it.
        pub default_height: i32,
        /// What a collapsed panel shrinks to; 25 is the tab header alone.
        pub compact_height: i32,
        /// "fixed", "resizable" or "expanding".
        pub default_size_mode: &'static str,
        /// Kept for the people already using it, not offered to anyone else.
        pub legacy: bool,
    }

    const fn e(
        id: &'static str,
        display_name: &'static str,
        default_height: i32,
        compact_height: i32,
        default_size_mode: &'static str,
        legacy: bool,
    ) -> Entry {
        Entry {
            id,
            display_name,
            default_height,
            compact_height,
            default_size_mode,
            legacy,
        }
    }

    /// Same order as the C++ registry; the order is visible in the layout editor.
    pub static ALL: &[Entry] = &[
        e(
            "AudioLevels",
            "Audio Levels",
            DEFAULT_AUDIOLEVELS_HEIGHT,
            COMPACT_AUDIOLEVELS_HEIGHT,
            "fixed",
            false,
        ),
        e(
            "Preview",
            "Preview",
            DEFAULT_PREVIEW_HEIGHT,
            COMPACT_PREVIEW_HEIGHT,
            "resizable",
            false,
        ),
        e("Library", "Library", 0, 25, "expanding", false),
        e("Duration", "iNews", 0, 25, "fixed", true),
        e("StatusBar", "Status Bar", 0, 25, "fixed", false),
        e(
            "Clock",
            "Clock",
            DEFAULT_CLOCK_HEIGHT,
            COMPACT_CLOCK_HEIGHT,
            "fixed",
            false,
        ),
        e("ServerStatus", "Server Status", 0, 25, "fixed", false),
        e("Activity", "Activity", 0, 25, "expanding", false),
        e("TriggerBanks", "Trigger Banks", 0, 25, "fixed", false),
        e(
            "Live",
            "Live",
            DEFAULT_LIVE_HEIGHT,
            COMPACT_LIVE_HEIGHT,
            "resizable",
            false,
        ),
        e("NDI", "NDI", DEFAULT_LIVE_HEIGHT, 25, "resizable", false),
        e(
            "Performance",
            "Performance",
            DEFAULT_PERFORMANCE_HEIGHT,
            COMPACT_PERFORMANCE_HEIGHT,
            "fixed",
            false,
        ),
        e(
            "HttpLog",
            "Http Log",
            DEFAULT_HTTPLOG_HEIGHT,
            COMPACT_HTTPLOG_HEIGHT,
            "fixed",
            false,
        ),
        e(
            "Sheets",
            "Google Sheets",
            DEFAULT_SHEETS_HEIGHT,
            COMPACT_SHEETS_HEIGHT,
            "resizable",
            false,
        ),
        e(
            "Shotbox",
            "Shotbox",
            DEFAULT_SHOTBOX_HEIGHT,
            COMPACT_SHOTBOX_HEIGHT,
            "resizable",
            false,
        ),
        e("Inspector", "Inspector", 0, 25, "expanding", false),
        e(
            "SimpleInspector",
            "Simple Inspector",
            DEFAULT_SIMPLE_INSPECTOR_HEIGHT,
            25,
            "resizable",
            false,
        ),
    ];

    fn find(id: &str) -> Option<&'static Entry> {
        ALL.iter().find(|p| p.id == id)
    }

    pub fn ids() -> Vec<&'static str> {
        ALL.iter().map(|p| p.id).collect()
    }

    pub fn offered_ids(include_legacy: bool) -> Vec<&'static str> {
        ALL.iter()
            .filter(|p| include_legacy || !p.legacy)
            .map(|p| p.id)
            .collect()
    }

    pub fn contains(id: &str) -> bool {
        find(id).is_some()
    }

    pub fn is_legacy(id: &str) -> bool {
        find(id).is_some_and(|p| p.legacy)
    }

    /// The display name, falling back to the id.
    pub fn display_name(id: &str) -> String {
        match find(id) {
            Some(p) if !p.display_name.is_empty() => p.display_name.to_string(),
            _ => id.to_string(),
        }
    }

    pub fn default_height(id: &str) -> i32 {
        find(id).map_or(0, |p| p.default_height)
    }

    /// Just the tab header for an unknown panel.
    pub fn compact_height(id: &str) -> i32 {
        find(id).map_or(25, |p| p.compact_height)
    }

    pub fn default_size_mode(id: &str) -> &'static str {
        find(id).map_or("fixed", |p| p.default_size_mode)
    }
}

/// `PanelFit.h`: keeping a column of panels on the screen.
pub mod panel_fit {
    /// No panel is squeezed below this.
    pub const FLOOR: i32 = 80;
    /// Menu bar, tab headers and margins the panels do not get.
    pub const CHROME: i32 = 120;

    /// How much of what a column asked for it can actually have, as a factor.
    pub fn panel_column_scale(wanted_total: i32, available_height: i32) -> f64 {
        if available_height <= 0 || wanted_total <= 0 {
            return 1.0;
        }
        let budget = (available_height - CHROME).max(FLOOR);
        if wanted_total <= budget {
            return 1.0;
        }
        f64::from(budget) / f64::from(wanted_total)
    }

    /// One panel's height under that factor, never below the floor.
    pub fn fit_panel_height(stored: i32, scale: f64) -> i32 {
        if stored <= 0 {
            return stored;
        }
        if scale >= 1.0 {
            return stored;
        }
        // static_cast<int> truncates toward zero, as `as` does.
        let scaled = (f64::from(stored) * scale) as i32;
        FLOOR.max(stored.min(scaled))
    }
}
