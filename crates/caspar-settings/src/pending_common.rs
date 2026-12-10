//! Temporary copy of what this crate needs from `Common/PanelRegistry.h`,
//! until caspar-common batch C (work item 3) merges; then this becomes a
//! re-export. caspar-ui keeps the same list in its own `pending_common.rs`.

/// `PanelRegistry::ids()`, in registry order.
pub const PANEL_IDS: [&str; 17] = [
    "AudioLevels",
    "Preview",
    "Library",
    "Duration",
    "StatusBar",
    "Clock",
    "ServerStatus",
    "Activity",
    "TriggerBanks",
    "Live",
    "NDI",
    "Performance",
    "HttpLog",
    "Sheets",
    "Shotbox",
    "Inspector",
    "SimpleInspector",
];
