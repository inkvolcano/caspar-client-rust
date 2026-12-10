//! How each dialog of the original opens, as Qt and the client's code make
//! it: shown with `exec()` (modal) or `show()`, the size it opens at, the
//! smallest it can be made, and whether it can be resized at all. Recorded
//! from the C++ client itself by `oracle/dialog_behaviour/build.sh`
//! (`tests/golden/dialog_behaviour.golden`), checked against it by
//! `tests/dialog_behaviour.rs`, and given to
//! [`crate::os_window::OsWindow::behaviour`] by each dialog. The full table,
//! with the focus, default button, Tab order, Enter and Esc of every dialog,
//! is docs/parity/dialogs.md.
//!
//! Sizes are Qt's device-independent pixels, which are egui points at a
//! zoom of 1. `min` is what Qt lets the frame shrink to: the larger of the
//! dialog's `minimumSize()` and its layout's `minimumSizeHint()`.

/// One dialog's window, as the original opens it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Behaviour {
    /// The oracle's name for the dialog (the golden file's `[name]`).
    pub name: &'static str,
    /// `exec()`: the window behind is blocked until it closes.
    pub modal: bool,
    /// The size it opens at (`resize()`, the `.ui` geometry, or the size hint).
    pub size: [f32; 2],
    /// The smallest the frame can be dragged to.
    pub min: [f32; 2],
    /// `setFixedSize` or a fixed layout: no resizing at all.
    pub fixed: bool,
}

const fn modal(name: &'static str, size: [f32; 2], min: [f32; 2]) -> Behaviour {
    Behaviour {
        name,
        modal: true,
        size,
        min,
        fixed: false,
    }
}

const fn modeless(name: &'static str, size: [f32; 2], min: [f32; 2]) -> Behaviour {
    Behaviour {
        name,
        modal: false,
        size,
        min,
        fixed: false,
    }
}

const fn fixed(name: &'static str, size: [f32; 2]) -> Behaviour {
    Behaviour {
        name,
        modal: true,
        size,
        min: size,
        fixed: true,
    }
}

/// Help > About.
pub const ABOUT: Behaviour = fixed("about", [541.0, 278.0]);
/// Help > Help.
pub const HELP: Behaviour = modal("help", [540.0, 460.0], [124.0, 153.0]);
/// Help > What's New (and at start).
pub const WHATS_NEW: Behaviour = modal("whats-new", [700.0, 740.0], [249.0, 153.0]);
/// Help > Check for Updates.
pub const UPDATE: Behaviour = modal("update", [600.0, 159.0], [600.0, 159.0]);
/// File > Settings.
pub const SETTINGS: Behaviour = modal("settings", [1000.0, 740.0], [500.0, 400.0]);
/// Settings > Servers > add or edit a server.
pub const DEVICE: Behaviour = fixed("device", [472.0, 370.0]);
/// Settings > OSC Output > add or edit an output.
pub const OSC_OUTPUT: Behaviour = fixed("osc-output", [450.0, 147.0]);
/// Settings > Servers > import servers.
pub const IMPORT_DEVICE: Behaviour = modal("import-device", [680.0, 520.0], [124.0, 153.0]);
/// Library > Save as Preset.
pub const PRESET: Behaviour = fixed("preset", [290.0, 98.0]);
/// Inspector > HTTP/template data: a key and its value.
pub const KEY_VALUE: Behaviour = modal("key-value", [400.0, 400.0], [163.0, 209.0]);
/// File > Open Rundown from URL.
pub const OPEN_FROM_URL: Behaviour = modal("open-from-url", [679.0, 521.0], [124.0, 153.0]);
/// Simple Mode > Select Icon.
pub const SIMPLE_ICON: Behaviour = modal("simple-icon", [504.0, 238.0], [504.0, 238.0]);
/// Sheets > a tab's actions.
pub const SHEETS_ACTIONS: Behaviour = modal("sheets-actions", [620.0, 420.0], [446.0, 216.0]);
/// Sheets > actions > Edit Action.
pub const SHEETS_EDIT_ACTION: Behaviour =
    modal("sheets-edit-action", [274.0, 270.0], [274.0, 270.0]);
/// Rundown > Find and Replace.
pub const FIND_REPLACE: Behaviour = modeless("find-replace", [780.0, 520.0], [511.0, 336.0]);
/// Rundown > Check Before Going Live.
pub const READINESS: Behaviour = modeless("readiness", [760.0, 420.0], [265.0, 176.0]);
/// Help > Client Log.
pub const LOG_VIEWER: Behaviour = modeless("log-viewer", [980.0, 600.0], [416.0, 181.0]);
/// Presenter View On A Channel.
pub const PRESENTER_OUTPUT: Behaviour =
    modeless("presenter-output", [560.0, 204.0], [265.0, 204.0]);
/// A server's Server Config.
pub const SERVER_CONFIG: Behaviour = modeless("server-config", [1000.0, 760.0], [514.0, 366.0]);
/// A server's Download Server.
pub const SERVER_DOWNLOAD: Behaviour = modeless("server-download", [760.0, 640.0], [523.0, 408.0]);

/// Every dialog above, for the check against the original.
pub const ALL: &[Behaviour] = &[
    ABOUT,
    HELP,
    WHATS_NEW,
    UPDATE,
    SETTINGS,
    DEVICE,
    OSC_OUTPUT,
    IMPORT_DEVICE,
    PRESET,
    KEY_VALUE,
    OPEN_FROM_URL,
    SIMPLE_ICON,
    SHEETS_ACTIONS,
    SHEETS_EDIT_ACTION,
    FIND_REPLACE,
    READINESS,
    LOG_VIEWER,
    PRESENTER_OUTPUT,
    SERVER_CONFIG,
    SERVER_DOWNLOAD,
];
