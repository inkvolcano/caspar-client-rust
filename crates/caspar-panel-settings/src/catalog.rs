//! Every row of the Settings dialog that holds a setting or text worth
//! searching, with the section and part it is in.
//!
//! The original builds its rows widget by widget and finds them again by
//! walking the widget tree (search, Reset Section, the changed marks). Here the
//! rows are data: the dialog draws from this table, and search, the changed
//! marks and Reset Section read the same table, so they cannot drift apart.
//!
//! Source: src/Widgets/SettingsDialog.cpp and SettingsDialog.ui.

/// The sections down the left, with their parts (shown as tabs when there is
/// more than one), in `buildNavigation` order.
pub const SECTIONS: &[(&str, &[&str])] = &[
    ("General", &["General"]),
    ("Rundown", &["Rundown"]),
    ("Hotkeys", &["Hotkeys"]),
    ("Preview", &["Preview"]),
    ("Audio", &["Audio"]),
    ("Panels", &["Panels", "Layout"]),
    ("Look", &["Look"]),
    ("Servers", &["Servers", "Server Settings"]),
    ("Control", &["OSC", "GPI", "Live Stream"]),
    ("Sharing", &["Live Run Sheet", "Templates", "Sheets"]),
    ("Simple Mode", &["Simple Mode"]),
];

/// The section a part is in.
pub fn section_of(part: &str) -> &'static str {
    for (section, parts) in SECTIONS {
        if parts.contains(&part) {
            return section;
        }
    }
    "General"
}

/// How a check box reads what is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    /// Ticked only when the value is `on` (unset is off).
    IsOn,
    /// Ticked when unset or `on` (`wireCheckBox`).
    UnsetOrOn,
    /// Ticked unless the value is `off`.
    NotOff,
}

/// How a spin box reads what is stored.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IntRead {
    /// `addIntSetting`: a number in range, else the default.
    Strict(i32),
    /// Unset is the default; anything else is `toInt()` (0 if not a number),
    /// then clamped by the spin box.
    Clamp(i32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
/// What editor a row uses and how its value is stored.
pub enum Kind {
    /// A check box written as `on` / `off`.
    Check {
        /// Value stored when ticked.
        on: &'static str,
        /// Value stored when not ticked.
        off: &'static str,
        /// How the stored value is read back.
        read: Read,
    },
    /// A spin box written as `QString::number`.
    Int {
        /// Lowest value.
        min: i32,
        /// Highest value.
        max: i32,
        /// Step size.
        step: i32,
        /// Suffix shown after the number.
        suffix: &'static str,
        /// How the stored value is read back.
        read: IntRead,
    },
    /// `addDoubleSetting`: one decimal, steps of 0.5.
    Double {
        /// Lowest value.
        min: f64,
        /// Highest value.
        max: f64,
        /// Suffix shown after the number.
        suffix: &'static str,
        /// Value used when unset or invalid.
        default: f64,
    },
    /// A line edit, written trimmed when editing finishes.
    Text {
        /// Placeholder text.
        placeholder: &'static str,
    },
    /// A combo box: (shown, stored).
    Combo(&'static [(&'static str, &'static str)]),
    /// A colour swatch with a picker.
    Color {
        /// Whether the picker offers an alpha channel.
        alpha: bool,
        /// Colour used when unset.
        default: Rgba,
    },
    /// A channel colour slider: integer positions, stored as position / divisor.
    Slider {
        /// Lowest slider position.
        min: i32,
        /// Highest slider position.
        max: i32,
        /// Default slider position.
        default: i32,
        /// Stored value = position / divisor.
        divisor: f64,
    },
    /// A group title.
    Group,
    /// A line of text, or a label for something drawn by hand.
    Label,
    /// A row drawn by hand (lists, buttons, editors).
    Custom,
}

#[derive(Clone, Copy, Debug)]
/// One row of the Settings dialog.
pub struct Row {
    /// The configuration key when the row holds one, else a unique name.
    pub id: &'static str,
    /// The section part (tab) the row belongs to.
    pub part: &'static str,
    /// The group heading the row sits under ("" for none).
    pub group: &'static str,
    /// Text shown beside the editor.
    pub label: &'static str,
    /// Tool tip.
    pub tip: &'static str,
    /// What editor the row uses.
    pub kind: Kind,
    /// `Some(default)` when the row is tagged: changed marks, Reset Section.
    /// The default is replaced by Schema.sql's where it has one.
    pub tag: Option<&'static str>,
}

impl Row {
    /// The configuration key, for rows that hold one.
    pub fn key(&self) -> Option<&'static str> {
        match self.kind {
            Kind::Group | Kind::Label => None,
            Kind::Custom if self.tag.is_none() => None,
            _ => Some(self.id),
        }
    }
}

/// The settings read only once, when the client starts.
pub const RESTART_KEYS: &[&str] = &[
    "Theme",
    "EnableOscInputMonitor",
    "EnableOscInputControl",
    "EnableOscInputWebSocket",
    "OscMonitorPort",
    "OscControlPort",
    "OscWebSocketPort",
    "ShowSTEPButton",
    "ShowPVWButton",
    "ShowServers",
    "ShowChannelLocks",
    "LogDays",
];

/// Keys Cancel does not put back: what panels, the web server and the database
/// itself change while Settings is open.
pub fn kept_on_cancel(key: &str) -> bool {
    key == "DatabaseVersion"
        || key == "SheetsCacheBypass"
        || key == "ShotboxItems"
        || key == "NdiOutputConfig"
        || key.starts_with("MinHeight_")
        || key.ends_with("PanelHeight")
        || key.starts_with("SheetsPanel")
        || key.starts_with("SheetsHiddenCols_")
}

/// A row's tooltip as shown: a setting read only at startup says so on its row
/// (`registerSetting`).
pub fn tip(row: &Row) -> String {
    let mut tip = row.tip.to_string();
    if RESTART_KEYS.contains(&row.id) {
        if !tip.is_empty() {
            tip.push('\n');
        }
        tip.push_str("Takes effect when the client starts again.");
    }
    tip
}

/// The tooltip of a row's label, where the original gives the label one:
/// the rows `addIntSetting`/`addDoubleSetting`/`addTextSetting` build carry
/// the row's tip on the label too (without the restart line), and the
/// reference picture row has a label tip of its own. Every other label has
/// none (oracle/tooltips, settings_tooltips.golden).
pub fn label_tip(row: &Row) -> Option<&'static str> {
    match row.id {
        "ReferencePictureSource" => Some("The Inspector's From Preview button takes an item's reference picture from the server's preview channel."),
        "RundownVersionsKept" | "AsRunDays" | "AsRunFolder" | "LogDays" | "FrozenAlarmSeconds"
        | "WatchFolderSeconds" | "GatewayRecheckSeconds" | "MeterClipLevel" | "LoudnessTarget"
        | "LoudnessAmberLU" | "LoudnessRedLU" | "ScannerPort" | "ServerReleasesUrl"
        | "ServerNightliesUrl" | "RunSheetAmberSeconds" | "RunSheetRedSeconds"
        | "LiveRunSheetToken" => Some(row.tip),
        _ => None,
    }
}

/// Keys whose restore on Cancel has to restart the web server.
pub fn restarts_web_server(key: &str) -> bool {
    matches!(
        key,
        "WebServerAddress" | "LiveRunSheet" | "SheetsHostCache" | "SheetsHostCachePort"
    )
}

/// The relay fields a Test or Check writes before the dialog's OK; Cancel puts
/// back any that changed.
pub const RELAY_KEYS: &[&str] = &[
    "RelayUrl",
    "RelayToken",
    "RelayPacks",
    "RelayCheckInUrl",
    "RelayCheckInToken",
    "RelayMaster",
    "RelayPushToken",
];

/// The header colour panels: (label, key part).
pub const HEADER_PANELS: &[(&str, &str)] = &[
    ("Library:", "Library"),
    ("Inspector:", "Inspector"),
    ("Audio Levels:", "AudioLevels"),
    ("Preview:", "Preview"),
    ("Live:", "Live"),
    ("Clock:", "Clock"),
    ("Server Status:", "ServerStatus"),
    ("Activity:", "Activity"),
    ("Trigger Banks:", "TriggerBanks"),
    ("NDI:", "NDI"),
    ("Performance:", "Performance"),
];

/// The hotkey rows: (shown, config suffix, default primary).
pub const HOTKEYS: &[(&str, &str, &str)] = &[
    ("Stop", "Stop", "F1"),
    ("Play", "Play", "F2"),
    ("Play Now", "PlayNow", ""),
    ("Load", "Load", "F3"),
    ("Pause / Resume", "PauseResume", "F4"),
    ("Next", "Next", "F5"),
    ("Update", "Update", "F6"),
    ("Invoke", "Invoke", "F7"),
    ("Preview", "Preview", "F8"),
    ("Clear", "Clear", "F10"),
    ("Clear Video Layer", "ClearVideoLayer", "F11"),
    ("Clear Channel", "ClearChannel", "F12"),
    ("Trigger Bank 1", "Bank1", "Ctrl+1"),
    ("Trigger Bank 2", "Bank2", "Ctrl+2"),
    ("Trigger Bank 3", "Bank3", "Ctrl+3"),
    ("Trigger Bank 4", "Bank4", "Ctrl+4"),
    ("Trigger Bank 5", "Bank5", "Ctrl+5"),
    ("Trigger Bank 6", "Bank6", "Ctrl+6"),
    ("Trigger Bank 7", "Bank7", "Ctrl+7"),
    ("Trigger Bank 8", "Bank8", "Ctrl+8"),
    ("Trigger Bank 9", "Bank9", "Ctrl+9"),
    ("Toggle Preview Mode", "TogglePreview", "Ctrl+P"),
    ("Toggle Autostep Mode", "ToggleAutostep", "Ctrl+Shift+N"),
];

/// What Restore Defaults on the Hotkeys tab writes, in `QMap` (key) order.
pub fn hotkey_defaults() -> Vec<(String, String)> {
    let mut values: std::collections::BTreeMap<String, String> = Default::default();
    for (_, suffix, primary) in HOTKEYS {
        values.insert(format!("Hotkey{suffix}"), primary.to_string());
        values.insert(format!("Hotkey{suffix}Alt"), String::new());
    }
    values.into_iter().collect()
}

/// Log level combo entries: (shown, stored).
pub const LOG_LEVELS: &[(&str, &str)] = &[
    ("Disable", "-1"),
    ("Info", "0"),
    ("Error", "1"),
    ("Warning", "2"),
    ("Debug", "3"),
];

/// Serial baud rate combo entries.
pub const BAUD_RATES: &[(&str, &str)] = &[("9600", "9600"), ("115200", "115200")];

/// Modifier keys that can open the preview on click.
pub const PREVIEW_MODIFIERS: &[&str] = &["Shift", "Ctrl", "Alt", "None"];

/// The loudness standards: (shown, LUFS). The combo ends in Custom.
pub const LOUDNESS_PRESETS: &[(&str, f64)] = &[
    ("EBU R128 (-23 LUFS)", -23.0),
    ("ATSC A/85 (-24 LKFS)", -24.0),
    ("Streaming (-16 LUFS)", -16.0),
    ("Streaming, loud (-14 LUFS)", -14.0),
    // No value: picking it leaves the target as it is.
    ("Custom", f64::NAN),
];

/// Which loudness standard the target is (the combo's index; the last entry
/// of [`LOUDNESS_PRESETS`] is Custom).
pub fn loudness_preset_index(target: f64) -> usize {
    let mut index = LOUDNESS_PRESETS.len() - 1;
    for (i, (_, lufs)) in LOUDNESS_PRESETS.iter().enumerate() {
        if (lufs - target).abs() < 0.05 {
            index = i;
        }
    }
    index
}

use qtcompat::color::Rgba;

const fn check(
    id: &'static str,
    part: &'static str,
    group: &'static str,
    label: &'static str,
    tip: &'static str,
    read: Read,
    tag: Option<&'static str>,
) -> Row {
    Row {
        id,
        part,
        group,
        label,
        tip,
        kind: Kind::Check {
            on: "true",
            off: "false",
            read,
        },
        tag,
    }
}

#[allow(clippy::too_many_arguments)]
const fn int(
    id: &'static str,
    part: &'static str,
    group: &'static str,
    label: &'static str,
    tip: &'static str,
    min: i32,
    max: i32,
    step: i32,
    suffix: &'static str,
    read: IntRead,
    tag: Option<&'static str>,
) -> Row {
    Row {
        id,
        part,
        group,
        label,
        tip,
        kind: Kind::Int {
            min,
            max,
            step,
            suffix,
            read,
        },
        tag,
    }
}

#[allow(clippy::too_many_arguments)]
const fn double(
    id: &'static str,
    part: &'static str,
    group: &'static str,
    label: &'static str,
    tip: &'static str,
    min: f64,
    max: f64,
    suffix: &'static str,
    default: f64,
    tag: &'static str,
) -> Row {
    Row {
        id,
        part,
        group,
        label,
        tip,
        kind: Kind::Double {
            min,
            max,
            suffix,
            default,
        },
        tag: Some(tag),
    }
}

const fn text(
    id: &'static str,
    part: &'static str,
    group: &'static str,
    label: &'static str,
    tip: &'static str,
    placeholder: &'static str,
    tag: Option<&'static str>,
) -> Row {
    Row {
        id,
        part,
        group,
        label,
        tip,
        kind: Kind::Text { placeholder },
        tag,
    }
}

const fn combo(
    id: &'static str,
    part: &'static str,
    group: &'static str,
    label: &'static str,
    tip: &'static str,
    items: &'static [(&'static str, &'static str)],
    tag: Option<&'static str>,
) -> Row {
    Row {
        id,
        part,
        group,
        label,
        tip,
        kind: Kind::Combo(items),
        tag,
    }
}

const fn color(
    id: &'static str,
    group: &'static str,
    label: &'static str,
    alpha: bool,
    default: Rgba,
    tag: &'static str,
) -> Row {
    Row {
        id,
        part: "",
        group,
        label,
        tip: "",
        kind: Kind::Color { alpha, default },
        tag: Some(tag),
    }
}

const fn label(
    id: &'static str,
    part: &'static str,
    group: &'static str,
    label: &'static str,
    tip: &'static str,
) -> Row {
    Row {
        id,
        part,
        group,
        label,
        tip,
        kind: Kind::Label,
        tag: None,
    }
}

const fn custom(
    id: &'static str,
    part: &'static str,
    group: &'static str,
    label: &'static str,
    tip: &'static str,
) -> Row {
    Row {
        id,
        part,
        group,
        label,
        tip,
        kind: Kind::Custom,
        tag: None,
    }
}

const fn group(id: &'static str, part: &'static str, title: &'static str) -> Row {
    Row {
        id,
        part,
        group: title,
        label: title,
        tip: "",
        kind: Kind::Group,
        tag: None,
    }
}

const G: &str = "General";
const R: &str = "Rundown";
const P: &str = "Preview";
const A: &str = "Audio";
const PN: &str = "Panels";
const LK: &str = "Look";
const SV: &str = "Server Settings";
const LR: &str = "Live Run Sheet";

/// Duration display format combo entries.
pub const DURATION_FORMATS: &[(&str, &str)] = &[
    ("Human Readable", "HumanReadable"),
    ("Timecode (HH:MM:SS)", "Timecode"),
];
/// Delay unit combo entries.
pub const DELAY_UNITS: &[(&str, &str)] = &[("Frames", "Frames"), ("Milliseconds", "Milliseconds")];
/// Reference image source combo entries.
pub const REFERENCE_SOURCES: &[(&str, &str)] = &[
    (
        "Automatic: NDI if the channel has an output, else a server still",
        "auto",
    ),
    ("NDI only", "ndi"),
    (
        "Server still only (needs the server's media folder)",
        "server",
    ),
];
/// Server disconnect behaviour combo entries.
pub const DISCONNECT_MODES: &[(&str, &str)] = &[
    ("Ask before disconnecting", "ask"),
    ("Disconnect at once", "direct"),
    ("Hidden", "hidden"),
];
/// NDI bandwidth combo entries.
pub const NDI_BANDWIDTHS: &[(&str, &str)] = &[
    ("High (Full Quality)", "high"),
    ("Low (Reduced Quality)", "low"),
];
/// NDI frame rate limit combo entries.
pub const NDI_FPS_LIMITS: &[(&str, &str)] = &[
    ("Off (Source Rate)", "0"),
    ("30 fps", "30"),
    ("15 fps", "15"),
    ("10 fps", "10"),
    ("5 fps", "5"),
];
/// NDI scaling combo entries.
pub const NDI_SCALING: &[(&str, &str)] = &[
    ("Smooth (High Quality)", "smooth"),
    ("Fast (Low CPU)", "fast"),
];
/// Theme combo entries.
pub const THEMES: &[(&str, &str)] = &[("Curve", "Curve"), ("Flat", "Flat"), ("Light", "Light")];
/// Panel size mode combo entries.
pub const SIZE_MODES: &[(&str, &str)] = &[
    ("Fixed", "fixed"),
    ("Resizable", "resizable"),
    ("Expanding", "expanding"),
];

const OSC_RATE_TIP: &str = "How often OSC readings from the servers are passed on: the audio meters, clip progress and countdowns.\nLower values give smoother audio meters and faster progress updates. Warning: values below 100ms can cause performance issues on low-performance devices.";

/// The rows of the pages built by `setupGeneralTab`, in the order they are
/// drawn, plus the hand-built tabs' texts for search.
pub const ROWS: &[Row] = &[
    // ── General page ─────────────────────────────────────────
    group("g.startup", G, "Startup"),
    check("StartFullscreen", G, "Startup", "Start in fullscreen", "", Read::IsOn, Some("false")),
    combo("Theme", G, "Startup", "Theme:", "", THEMES, Some("Flat")),
    int("FontSize", G, "Startup", "Font size:", "", 0, 99, 1, " pixels", IntRead::Clamp(0), Some("12")),
    check("UseDropFrameNotation", G, "Startup", "Use drop frame notation", "", Read::IsOn, Some("false")),
    group("g.library", G, "Library"),
    check("AutoRefreshLibrary", G, "Library", "Refresh library automatically", "", Read::IsOn, Some("false")),
    int("RefreshLibraryInterval", G, "Library", "Interval:", "", 5, 99, 1, " seconds", IntRead::Clamp(0), Some("60")),
    check("ShowThumbnailTooltip", G, "Library", "Show thumbnail tooltip", "", Read::IsOn, Some("true")),
    // Not in the C++ client (item 214): off by default, so the window does
    // what the C++ does unless it is turned on.
    check("RescanAfterLibraryRefresh", G, "Library", "Rescan after refreshing the library",
        "After Refresh Library, look for Sheets projects again and, once the lists have arrived,\nmark missing media in the open rundowns again (when that setting is on).",
        Read::IsOn, Some("false")),
    group("g.database", G, "Database"),
    check("StoreThumbnailsInDatabase", G, "Database", "Store thumbnails in database", "", Read::IsOn, Some("true")),
    custom("DeleteThumbnails", G, "Database", "Delete thumbnails:", ""),
    group("g.machine", G, "This Machine"),
    Row { tag: Some("true"), ..custom("KeepAwake", G, "This Machine", "Keep this machine awake while the client runs",
        "Windows does not sleep, start the screen saver or switch the display off while the client runs.\nNothing in Windows' power settings is changed; it ends when the client closes.") },

    // ── Rundown page ─────────────────────────────────────────
    group("r.playback", R, "Playback"),
    check("ReverseOscTime", R, "Playback", "Count video progress down", "", Read::IsOn, Some("true")),
    check("DisableInAndOutPoints", R, "Playback", "Disable in and out points in video progress", "", Read::IsOn, Some("true")),
    check("MarkUsedItems", R, "Playback", "Mark used items (Windows and Linux only)", "", Read::IsOn, Some("false")),
    check("UseFreezeOnLoad", R, "Playback", "Use freeze on load for video items", "", Read::IsOn, Some("false")),
    combo("DurationFormat", R, "Playback", "Duration format:", "", DURATION_FORMATS, Some("HumanReadable")),
    combo("DelayType", R, "Playback", "Delay in:", "The unit delays and durations are typed and shown in. The Inspector's fr/ms button switches it too.", DELAY_UNITS, Some("Milliseconds")),
    combo("DurationUnit", R, "Playback", "Duration in:", "The unit delays and durations are typed and shown in. The Inspector's fr/ms button switches it too.", DELAY_UNITS, Some("Milliseconds")),
    int("OscRefreshRate", R, "Playback", "OSC update rate:", OSC_RATE_TIP, 50, 1000, 10, " ms", IntRead::Clamp(200), Some("200")),
    int("UndoHistoryLimit", R, "Playback", "Undo history limit:", "", 10, 1000, 10, "", IntRead::Clamp(50), Some("50")),
    group("r.repository", R, "Repository"),
    text("RundownRepository", R, "Repository", "Repository URL:", "http://<host>:<port>/urllist/<profile>", "URL", Some("")),
    text("RepositoryPort", R, "Repository", "Repository port:", "", "8250", Some("8250")),
    group("r.rundown", R, "Rundown"),
    check("AutoSaveEnabled", R, "Rundown", "Keep a recovery copy of unsaved rundowns",
        "Writes a copy of any rundown with unsaved changes, and offers it back if the client did not shut down cleanly.\nYour own rundown files are never written to by this.", Read::UnsetOrOn, Some("true")),
    int("AutoSaveMinutes", R, "Rundown", "Recovery copy every:", "", 1, 60, 1, " min", IntRead::Clamp(3), Some("3")),
    check("WarnMissingMedia", R, "Rundown", "Mark items whose media is missing when a rundown opens",
        "Checks each item against the server's library and the configured media and template folders.\nNothing is marked when neither source could have known.", Read::UnsetOrOn, Some("true")),
    combo("ReferencePictureSource", R, "Rundown", "Reference picture from preview",
        "Automatic uses the channel's NDI output when the server's casparcg.config declares one, else asks the server for a still and reads it from its media folder (Settings > Servers), else says why it cannot.",
        REFERENCE_SOURCES, Some("auto")),
    group("r.shell", R, "Shell Commands"),
    check("AllowShellCommands", R, "Shell Commands", "Allow Shell Command items to run",
        "Shell Command items run a program on this machine.\nLeave this off unless you trust every rundown you open here.", Read::IsOn, Some("false")),
    group("r.records", R, "Records"),
    int("RundownVersionsKept", R, "Records", "Rundown versions kept:", "How many earlier saves of each rundown File > Rundown Versions keeps.", 1, 200, 1, "", IntRead::Strict(10), Some("10")),
    int("AsRunDays", R, "Records", "As-run log kept:", "As-run CSV files older than this are deleted when a new day's file starts.", 1, 3650, 1, " days", IntRead::Strict(30), Some("30")),
    text("AsRunFolder", R, "Records", "As-run folder:", "Where the daily as-run CSV files are written - a NAS or a traffic system's drop folder.\nA full path. Takes effect with the next line written.", "empty = .CasparCG/Client/AsRun in your user folder", Some("")),
    int("LogDays", R, "Records", "Client logs kept:", "The client's own daily logs older than this are deleted. Takes effect at the next start.", 1, 3650, 1, " days", IntRead::Strict(30), Some("30")),
    group("r.timing", R, "Timing and Alarms"),
    int("FrozenAlarmSeconds", R, "Timing and Alarms", "Frozen clip alarm after:", "A playing clip whose time has not moved for this long is marked FROZEN.", 1, 60, 1, " s", IntRead::Strict(3), Some("3")),
    int("WatchFolderSeconds", R, "Timing and Alarms", "Watch folders check every:", "How often a server with a watched folder is asked for its media list (Inspector > Watch Folder on a group).", 2, 3600, 1, " s", IntRead::Strict(15), Some("15")),
    int("GatewayRecheckSeconds", R, "Timing and Alarms", "Gateway re-check every:", "How often gateway items look at their conditions again. Gateways already open keep the\nold interval until the rundown is opened again.", 1, 3600, 1, " s", IntRead::Strict(30), Some("30")),

    // ── Live Run Sheet (Sharing) ─────────────────────────────
    group("l.runsheet", LR, "Live Run Sheet"),
    Row { tag: Some("false"), ..custom("LiveRunSheet", LR, "Live Run Sheet", "Serve a live run sheet on the network", "") },
    int("RunSheetAmberSeconds", LR, "Live Run Sheet", "Countdown amber at:", "The presenter view's countdown turns amber this many seconds before the end.", 1, 3600, 1, " s left", IntRead::Strict(30), Some("30")),
    int("RunSheetRedSeconds", LR, "Live Run Sheet", "Countdown red at:", "The presenter view's countdown turns red this many seconds before the end.", 1, 3600, 1, " s left", IntRead::Strict(10), Some("10")),
    text("LiveRunSheetToken", LR, "Live Run Sheet", "Run sheet token:", "When set, the run sheet opens only with ?token=<this> in its link, and the presenter view\nput on a channel carries it. Letters and digits are simplest to type on a phone.", "empty = anyone on the network can open it", Some("")),
    custom("WebServerAddress", LR, "Live Run Sheet", "Web server listens on:", "The client's web server: the live run sheet, the sheet cache templates read, and template pushes.\n\"This machine only\" keeps servers and phones on other machines out - including a server\nthat plays the presenter view or reads sheets through this client."),

    // ── Audio ────────────────────────────────────────────────
    group("a.audio", A, "Audio"),
    double("MeterClipLevel", A, "Audio", "Clip light at:", "The audio meters latch their clip light at this level. -1 or -2 for a true-peak delivery limit.", -20.0, 0.0, " dBFS", -0.1, "-0.1"),
    custom("LoudnessPreset", A, "Audio", "Loudness standard:", ""),
    double("LoudnessTarget", A, "Audio", "Loudness target:", "The level the loudness readout beside the audio meters is judged against.", -40.0, -5.0, " LUFS", -23.0, "-23.0"),
    double("LoudnessAmberLU", A, "Audio", "Amber beyond:", "The readout turns amber when short-term loudness is this far from the target.", 0.5, 20.0, " LU", 2.0, "2.0"),
    double("LoudnessRedLU", A, "Audio", "Red beyond:", "The readout turns red when short-term loudness is this far from the target.", 0.5, 30.0, " LU", 5.0, "5.0"),
    check("MeterPeakHold", A, "Audio", "Hold the peak on the audio meters",
        "Marks the highest recent level and holds it for a moment.\n\nWithout it a transient is drawn for one refresh and gone, so a brief\noverload between two quiet readings leaves nothing on screen.", Read::NotOff, Some("true")),
    check("MeterClipIndicator", A, "Audio", "Latch the clip light until clicked",
        "Lights a lamp above the meter when a channel reaches full scale, and\nleaves it lit until you click the meter to clear it.\n\nThe question after a show is \"did it clip\", not \"is it clipping\".", Read::NotOff, Some("true")),

    // ── Server Settings ──────────────────────────────────────
    group("s.servers", SV, "Servers"),
    int("ScannerPort", SV, "Servers", "Scanner port:", "The media scanner's port for the Inspector's Media line, when a server's own casparcg.config\ncannot be read (amcp/media-server/port there wins).", 1, 65535, 1, "", IntRead::Strict(8000), Some("8000")),
    text("ServerReleasesUrl", SV, "Servers", "Server releases from:", "Where Download Server Build and the new-release notice list server releases. Empty is GitHub.\nA mirror must answer in the GitHub releases API format.", "", Some("")),
    text("ServerNightliesUrl", SV, "Servers", "Nightly builds from:", "Where Download Server Build lists nightly builds, one folder per branch. Empty is casparcg.com.", "", Some("")),
    custom("ServerReleaseNotice", SV, "Servers", "Tell me about new stable server releases", "Once a day the server menu in Server Status is marked when a newer stable CasparCG Server\nrelease is out. Nothing is downloaded."),

    // ── Preview ──────────────────────────────────────────────
    group("p.preview", P, "Preview"),
    check("ShowPreviewBorder", P, "Preview", "Show preview mode border", "", Read::UnsetOrOn, Some("true")),
    check("PreviewFreezeTemplate", P, "Preview", "Previewing a template loads it without playing it", "", Read::IsOn, Some("false")),
    check("PreviewLegacyMode", P, "Preview", "Legacy preview: server thumbnails only, nothing opened",
        "The thumbnail the server made, for stills and movies, and nothing else.\nNo file is opened, no clip is decoded and no page is rendered, so selecting\nan item costs nothing. Untick it to choose, below, what the panel opens.", Read::NotOff, Some("true")),
    label("p.parts", P, "Preview", "When legacy is off, show in the preview:", ""),
    check("PreviewShowStills", P, "Preview", "Stills: the real image from the media folder", "The full picture rather than the server's small thumbnail. Needs the\nserver's Media path to be a folder this machine can reach.", Read::IsOn, Some("false")),
    check("PreviewShowMovies", P, "Preview", "Movies: the clip itself, with transport controls", "Opens the clip in a player on selection. Needs the server's Media path.", Read::IsOn, Some("false")),
    check("PreviewAutoPlayVideo", P, "Preview", "Start playing a video as soon as it is selected", "Off by default: selecting an item during a show should not start making noise on its own.", Read::IsOn, Some("false")),
    check("PreviewAudioMeters", P, "Preview", "Audio meters over the picture (decodes the clip's audio)", "Levels are read from the file itself, so they follow scrubbing and hold while paused.", Read::IsOn, Some("false")),
    check("PreviewTemplates", P, "Preview", "Templates: render the HTML in the panel (heavy)", "Every selected template is loaded into a web view. It is the part that\nmakes selection lag, so it is off unless you want it.", Read::IsOn, Some("false")),
    check("OgrafEnabled", P, "Preview", "Enable OGraf graphics support",
        "OGraf is the EBU open specification for HTML broadcast graphics.\n\nOn: graphics in a template folder appear in the Library, render in the Preview\npanel, and fill the Inspector fields from their own manifest.\n\nOff: none of that is looked for. The Library does not walk the template folder\nand no manifest is ever read, so a client that does not use OGraf pays nothing.", Read::IsOn, Some("false")),

    // ── Panels ───────────────────────────────────────────────
    group("n.panels", PN, "Panels"),
    check("ShowSTEPButton", PN, "Panels", "Show STEP button in Server Status", "", Read::UnsetOrOn, Some("true")),
    check("ShowPVWButton", PN, "Panels", "Show PVW button in Server Status", "", Read::UnsetOrOn, Some("true")),
    check("ShowServers", PN, "Panels", "Show Servers in Server Status", "", Read::UnsetOrOn, Some("true")),
    check("ShowChannelLocks", PN, "Panels", "Show Channel Locks in Server Status", "", Read::UnsetOrOn, Some("true")),
    check("ShowChannelHeaders", PN, "Panels", "Show Channel Headers in Activity", "", Read::UnsetOrOn, Some("true")),
    check("ShowBankIcons", PN, "Panels", "Show Bank Icons in Trigger Banks", "", Read::UnsetOrOn, Some("true")),
    check("HttpLogLastOnly", PN, "Panels", "Show only last response in Http Log", "", Read::UnsetOrOn, Some("true")),
    check("ShowLastAction", PN, "Panels", "Show last action in statusbar", "", Read::UnsetOrOn, Some("true")),
    check("ActiveIndicatorPerChannel", PN, "Panels", "Mark the last item fired on each channel", "On: every channel keeps its own active marker, on the item last fired there.\nOff: one marker for the whole rundown, on the item fired last.", Read::UnsetOrOn, Some("true")),
    combo("DisconnectMode", PN, "Panels", "Server connect button:", "The connect/disconnect button beside each server in Server Status:\nask first, disconnect with one click, or not shown at all.", DISCONNECT_MODES, Some("ask")),
    Row { id: "ActivityGrowMode", part: PN, group: "Panels", label: "Activity panel grows to fill available space", tip: "", kind: Kind::Check { on: "grow", off: "fit", read: Read::NotOff }, tag: Some("grow") },
    group("n.ndi", PN, "NDI"),
    int("NdiOutputCount", PN, "NDI", "NDI Outputs:", "Number of NDI viewer outputs in the NDI panel (1-9)", 1, 9, 1, "", IntRead::Clamp(1), Some("1")),
    check("NdiRestoreOutputs", PN, "NDI", "Reconnect NDI sources on startup", "Puts each tile back on the source it was showing when the client last closed.\nSources are reconnected as discovery finds them, and a tile filled by hand is left alone.", Read::UnsetOrOn, Some("true")),
    combo("NdiBandwidth", PN, "NDI", "NDI Bandwidth:", "Low bandwidth reduces resolution and CPU usage significantly", NDI_BANDWIDTHS, Some("high")),
    combo("NdiFpsLimit", PN, "NDI", "NDI Frame Rate Limit:", "Limit received frame rate to reduce CPU usage", NDI_FPS_LIMITS, Some("0")),
    combo("NdiScalingQuality", PN, "NDI", "NDI Scaling:", "Fast scaling uses less CPU but lower visual quality", NDI_SCALING, Some("smooth")),
    group("n.clock", PN, "Clock"),
    check("ClockDualMode", PN, "Clock", "Show second clock", "", Read::UnsetOrOn, Some("true")),
    Row { tag: Some("Local"), ..custom("ClockTimezone1", PN, "Clock", "Clock Timezone 1:", "") },
    Row { tag: Some("UTC"), ..custom("ClockTimezone2", PN, "Clock", "Clock Timezone 2:", "") },
    check("ClockShowLabels", PN, "Clock", "Time zone name under each clock", "", Read::UnsetOrOn, Some("true")),
    check("ClockStacked", PN, "Clock", "One clock above the other", "", Read::IsOn, Some("false")),
    Row { part: PN, ..color("ClockColor1", "Clock", "Clock 1 color:", true, Rgba::new(220, 220, 220, 230), "#e6dcdcdc") },
    Row { part: PN, ..color("ClockColor2", "Clock", "Clock 2 color:", true, Rgba::new(80, 200, 200, 220), "#dc50c8c8") },
    Row { part: PN, ..color("ClockShadowColor", "Clock", "Shadow color:", false, Rgba::rgb(55, 55, 55), "#ff373737") },

    // ── Look ─────────────────────────────────────────────────
    group("k.channel", LK, "Channel Colors"),
    Row { id: "ChannelColorAngle", part: LK, group: "Channel Colors", label: "Color spacing:", tip: "", kind: Kind::Slider { min: 0, max: 3600, default: 1375, divisor: 10.0 }, tag: Some("137.5") },
    Row { id: "ChannelColorOffset", part: LK, group: "Channel Colors", label: "Color offset:", tip: "", kind: Kind::Slider { min: 0, max: 360, default: 120, divisor: 1.0 }, tag: Some("120") },
    Row { id: "ChannelColorSaturation", part: LK, group: "Channel Colors", label: "Saturation:", tip: "", kind: Kind::Slider { min: 0, max: 100, default: 65, divisor: 100.0 }, tag: Some("0.65") },
    Row { id: "ChannelColorLightness", part: LK, group: "Channel Colors", label: "Lightness:", tip: "", kind: Kind::Slider { min: 0, max: 100, default: 30, divisor: 100.0 }, tag: Some("0.3") },
    custom("k.preview", LK, "Channel Colors", "Preview:", ""),
    group("k.interface", LK, "Interface Colors"),
    Row { part: LK, ..color("PVWButtonColor", "Interface Colors", "PVW button:", false, Rgba::rgb(200, 150, 0), "#ffc89600") },
    Row { part: LK, ..color("STEPButtonColor", "Interface Colors", "STEP button:", false, Rgba::rgb(100, 60, 160), "#ff643ca0") },
    Row { part: LK, ..color("PreviewBorderColor", "Interface Colors", "Preview border:", true, Rgba::new(230, 200, 40, 220), "#dce6c828") },
    Row { part: LK, ..color("AutostepHighlightColor", "Interface Colors", "Autostep highlight:", true, Rgba::new(100, 60, 160, 40), "#28643ca0") },
    Row { part: LK, ..color("ActiveIndicatorColor", "Interface Colors", "Active indicator:", true, Rgba::new(0, 0, 0, 0), "#00000000") },
    Row { part: LK, ..color("LibrarySectionLineColor", "Interface Colors", "Library section line:", false, Rgba::rgb(76, 175, 80), "#ff4caf50") },
    group("k.header", LK, "Header Colors"),
    custom("k.master", LK, "Header Colors", "Master:", ""),
    custom("k.rundown", LK, "Header Colors", "Active Rundown:", ""),
    check("CustomizeWidgetHeaders", LK, "Header Colors", "Customize individually", "", Read::IsOn, Some("false")),

    // ── Hotkeys ──────────────────────────────────────────────
    custom("h.table", "Hotkeys", "", "Action", ""),
    custom("h.restore", "Hotkeys", "", "Restore Defaults", ""),
    custom("PreviewModifier", "Hotkeys", "", "Preview Modifier Key (hold):", ""),
    custom("HotkeyOnRelease", "Hotkeys", "", "Fire playout hotkeys when the key is let go", ""),
    label("h.releasehelp", "Hotkeys", "", "While the key is held, press Esc to cancel it, or hold the preview modifier to send it to the preview channel instead - whichever is held when you let go counts. Pressing another playout hotkey while holding replaces the first. Applies to the playout hotkeys (Stop to Clear Channel), not to the trigger banks or toggles.", ""),
    custom("PanicDoubleEsc", "Hotkeys", "", "Esc twice clears every output (panic)", ""),
    custom("PanicDoubleEscMs", "Hotkeys", "", "Second Esc within:", "How quickly the second Esc must follow the first (build 314)."),
    label("h.panichelp", "Hotkeys", "", "Pressing Esc twice within the time set above clears every channel on every connected server. It works in every window of the client, so while it is on Esc does not close the Server Config and Download Server Build windows. Off, Esc is an ordinary key.", ""),

    // ── Servers (list) ───────────────────────────────────────
    label("v.caspar", "Servers", "", "CasparCG", ""),
    custom("v.add", "Servers", "", "Add CasparCG Server", ""),
    custom("v.remove", "Servers", "", "Remove CasparCG Server", ""),
    custom("v.import", "Servers", "", "Import CasparCG Servers", ""),

    // ── OSC ──────────────────────────────────────────────────
    label("o.input", "OSC", "", "OSC Input", ""),
    check("EnableOscInputMonitor", "OSC", "", "Enable OSC Monitor", "", Read::IsOn, Some("true")),
    text("OscMonitorPort", "OSC", "", "UDP Port:", "", "6250", Some("6250")),
    check("EnableOscInputControl", "OSC", "", "Enable OSC Control", "", Read::IsOn, Some("true")),
    text("OscControlPort", "OSC", "", "UDP Port:", "", "3250", Some("3250")),
    check("EnableOscInputWebSocket", "OSC", "", "Enable OSC Control through Web Socket", "", Read::IsOn, Some("true")),
    text("OscWebSocketPort", "OSC", "", "Web Socket Port:", "", "4250", Some("4250")),
    label("o.output", "OSC", "", "OSC Output", ""),
    custom("o.add", "OSC", "", "Add OSC Output", ""),
    custom("o.remove", "OSC", "", "Remove OSC Output", ""),

    // ── GPI ──────────────────────────────────────────────────
    label("i.input", "GPI", "", "GPI Input", ""),
    label("i.output", "GPI", "", "GPI Output", ""),
    label("i.device", "GPI", "", "GPI Device", ""),
    text("GpiSerialPort", "GPI", "", "Serial Port:", "", "", Some("COM1")),
    combo("GpiBaudRate", "GPI", "", "Baud Rate:", "", BAUD_RATES, Some("115200")),

    // ── Live Stream ──────────────────────────────────────────
    label("t.stream", "Live Stream", "", "Live Stream", ""),
    combo("LogLevel", "Live Stream", "", "Player log level:", "", LOG_LEVELS, Some("-1")),
    Row { tag: Some("25"), ..custom("StreamQuality", "Live Stream", "", "Quality:", "") },
    int("NetworkCache", "Live Stream", "", "Network cache:", "", 0, 9999, 100, " milliseconds", IntRead::Clamp(0), Some("300")),
    text("StreamPort", "Live Stream", "", "Port:", "", "9250", Some("9250")),
    check("DisableAudioInStream", "Live Stream", "", "Disable audio in live stream", "", Read::IsOn, Some("true")),
    text("StreamParameters", "Live Stream", "", "Parameters:", "Everything after the URL in the ADD STREAM command sent to the server.\n\nEmpty means exactly what this client has always sent, so leave it alone\nif the Live panel already works.\n\n{quality}, {width}, {height} and {key} are filled in from the settings above.", "empty = the built-in parameters", Some("")),
    custom("t.try", "Live Stream", "", "Try:", ""),
    label("t.tryhelp", "Live Stream", "", "None of these can be verified from here - they are starting points to test.", ""),

    // ── Layout ───────────────────────────────────────────────
    label("y.saved", "Layout", "", "Saved Layouts", ""),
    label("y.order", "Layout", "", "Column Order (drag to reorder):", ""),
    label("y.drag", "Layout", "", "Drag widgets between panels. Changes apply on restart.", ""),
    label("y.sizing", "Layout", "Panel Sizing", "Panel Sizing", ""),
    custom("ShowEmptyPanels", "Layout", "", "Show empty panel columns", ""),
    custom("ShowLegacyPanels", "Layout", "", "Show legacy panels (iNews)", "Adds panels kept only for compatibility back to the list above.\n\nThey are hidden, not removed: a layout that already uses one keeps it,\nkeeps its sizing, and is still saved by a named layout."),

    // ── Simple Mode ──────────────────────────────────────────
    label("m.intro", "Simple Mode", "", "Panel layout used while Simple Mode is active (View \u{2192} Simple Mode):", ""),
    label("m.grid", "Simple Mode", "Button Grid", "Button Grid", ""),
    custom("SimpleModeShowPlayStop", "Simple Mode", "Button Grid", "Show play/stop controls on buttons", ""),
    custom("SimpleModeShowPreview", "Simple Mode", "Button Grid", "Show preview (PVW) control on buttons", "Adds a PVW control to each button that plays the item on the device's preview channel"),

    // ── Sheets ───────────────────────────────────────────────
    label("e.cache", "Sheets", "Cache Service", "Cache Service", ""),
    custom("SheetsCacheUrl", "Sheets", "Cache Service", "Service URL:", "The cache the client reads before it spends a call on the sheet API.\nA 404 from here simply means a live read follows, which is what bypass mode does."),
    custom("SheetsQuotaPerMinute", "Sheets", "Cache Service", "Reads per minute:", "The budget the strain meter is drawn against. Google allows sixty a minute per key."),
    label("e.host", "Sheets", "Host The Cache In This Client", "Host The Cache In This Client", ""),
    custom("SheetsHostCache", "Sheets", "Host The Cache In This Client", "Serve the sheet cache from this client", "Answers the same spreadsheetId and sheetNumber parameters the PHP service answers,\nso a template pointed at this port needs no change. Takes effect on restart."),
    custom("SheetsHostCachePort", "Sheets", "Host The Cache In This Client", "Port:", ""),
    custom("SheetsCacheDirectory", "Sheets", "Host The Cache In This Client", "Cache folder:", "File names match the PHP service, so an existing sheets_data folder can be used as it stands."),
    custom("SheetsCacheBypass", "Sheets", "Host The Cache In This Client", "Bypass \u{2014} answer nothing, keep writing", "Reads answer 404 so graphics go live to the sheet, while writes still land.\nThe cache stays warm for the moment it is switched back on.\nAlso reachable at /bypass?on=1 and /bypass?on=0 while the client is hosting."),
    label("e.projects", "Sheets", "Template Projects", "Template Projects", ""),
    label("e.projectshelp", "Sheets", "Template Projects", "Ticked, a project's templates read the cache at localhost:3000 (local = true).\nUnticked they use a relative path, which fails inside CasparCG and sends them\nstraight to Google (local = false). Templates pick this up when they next load.", ""),
    label("e.warm", "Sheets", "Warming", "Warming", ""),
    custom("SheetsWarmStaleSeconds", "Sheets", "Warming", "Treat a tab as stale after:", "A tab asked for again within this window is left alone; past it, the next demand refreshes it."),
    custom("SheetsWarmSpacingMs", "Sheets", "Warming", "Space refreshes by:", "A rundown full of sheet templates should trickle rather than arrive as a burst."),
    label("e.warmhelp", "Sheets", "Warming", "Refreshes read through the keyless proxy named in the project's project.js when it\nhas one, so they cost nothing against the per-minute budget. Without a proxy they\ncome out of the budget, and are skipped once it is half spent.", ""),
    label("e.strain", "Sheets", "Strain Reporting", "Strain Reporting", ""),
    label("e.strainhelp", "Sheets", "Strain Reporting", "This client can only count its own reads exactly; reads made inside graphics are\nestimated from the plays it fires. Publishing those figures lets something with a\nwider view \u{2014} the Salvo connector \u{2014} add them to every other source and arrive at a\nreal total.", ""),
    custom("SheetsStrainReportUrl", "Sheets", "Strain Reporting", "Report to URL:", "A JSON body is POSTed here every ten seconds while sheets are in use.\nNothing is sent when this is empty, or when no sheet has been read in the last minute."),

    // ── Templates ────────────────────────────────────────────
    label("x.intro", "Templates", "", "<b>Getting templates here</b> is the first two boxes, and they are alternatives rather than steps: <b>push</b> is a dev machine on this network sending packs in, <b>pull</b> is this machine fetching them from a relay or a GitHub repository. Both end at the same installer with the same rules &mdash; nothing is ever deleted, and project.js and extensions.json are never touched. Pick whichever suits how this machine can be reached.<br><br><b>Updating the client itself</b> is the last box, and is a different thing: it carries the program rather than the graphics, from its own repository, and only when somebody asks.", ""),
    label("x.push", "Templates", "Accept Template Pushes", "Accept Template Pushes", ""),
    custom("TemplatePushEnabled", "Templates", "Accept Template Pushes", "Let a dev machine install template packs on this client", "A template is HTML that CasparCG runs, so this stays off until it is wanted.\nIt uses the same port as the sheet cache, and turning it on starts that server\neven when the cache itself is not being hosted."),
    custom("TemplatePushToken", "Templates", "Accept Template Pushes", "Token:", "The pusher has to send this. An empty token never matches, so switching the\nfeature on without setting one leaves the endpoint shut rather than open."),
    custom("TemplatePushPath", "Templates", "Accept Template Pushes", "Install into:", "Left empty, packs go to the template path of the first device that has one,\nwhich on an ordinary setup is the right answer and needs nothing filled in."),
    label("x.pushhelp", "Templates", "Accept Template Pushes", "Needs the dev machine to be able to reach this one, so it suits a venue on the same\nnetwork. Where it cannot, use the box below instead - do not use both.\n\nproject.js and extensions.json are never written by a push: this machine owns the\nAPI key, the local flag and the Sheets panel buttons.", ""),
    label("x.relay", "Templates", "Pull Packs From A Relay Or GitHub", "Pull Packs From A Relay Or GitHub", ""),
    custom("RelayEnabled", "Templates", "Pull Packs From A Relay Or GitHub", "Check for new template packs", "This client asks what is there and fetches only the files that differ.\nIt works from behind any firewall, because nothing has to reach in to this machine.\nFiles removed at the far end are never removed from here."),
    custom("RelayUrl", "Templates", "Pull Packs From A Relay Or GitHub", "Source:", "A relay: the full address of its relay.php.\n\nA private GitHub repository: github:owner/repo, or github:owner/repo@branch\nfor a branch other than the default. Each folder at the root of the repository\nis one pack. GitHub costs nothing to run and keeps the history of every\ntemplate as a side effect."),
    custom("RelayToken", "Templates", "Pull Packs From A Relay Or GitHub", "Token:", "For a relay: its DOWNLOAD_TOKEN, the one that can only read. The upload token\nbelongs on the dev machine and should never be put here.\n\nFor GitHub: a fine-grained personal access token with read-only access to that\nrepository's contents. Give it nothing else, and nothing on any other repository."),
    label("x.tokenhelp", "Templates", "Pull Packs From A Relay Or GitHub", "GitHub: avatar \u{2192} Settings \u{2192} Developer settings \u{2192} Personal access tokens \u{2192} Fine-grained tokens \u{2192} Generate new token.\nGive it only this one repository, with Contents: read-only. The push tool needs\na second token with read and write. A relay uses its own DOWNLOAD token instead.", ""),
    custom("RelayPollMinutes", "Templates", "Pull Packs From A Relay Or GitHub", "Check every:", ""),
    custom("RelayFilesPerPoll", "Templates", "Pull Packs From A Relay Or GitHub", "Files per check:", "At most this many files are fetched per check; the rest follow on the next."),
    custom("RelayGitHubApi", "Templates", "Pull Packs From A Relay Or GitHub", "GitHub API:", "Empty for github.com. A GitHub Enterprise Server: https://<host>/api/v3.\nAlso used to look for client updates."),
    custom("RelayPacks", "Templates", "Pull Packs From A Relay Or GitHub", "Packs:", "Tick the packs this client takes. Nothing ticked follows every pack at the source.\nGet packs asks the source what it has; until then the list is what was saved here."),
    custom("RelayPacksLocal", "Templates", "Pull Packs From A Relay Or GitHub", "Ignore what this machine is assigned and use the list above", "Normally the source decides which packs this machine takes, so one\nperson can run the whole estate from one place. Tick this and the\nfield above wins here instead, for the one machine that has to differ."),
    label("x.private", "Templates", "Pull Packs From A Relay Or GitHub", "Use a PRIVATE repository. Anyone can read a public one.", ""),
    label("x.relayhelp", "Templates", "Pull Packs From A Relay Or GitHub", "The same packs as a push, fetched instead of received, so nothing inbound has to be\nopened at the venue. A relay is a PHP file you host; GitHub costs nothing to run and\nkeeps the history of every template. Either works - the address says which.\n\nNothing is ever deleted by a pull, and project.js and extensions.json are left\nalone here exactly as they are during a push.", ""),
    label("x.master", "Templates", "Push From This Client (Master)", "Push From This Client (Master)", ""),
    custom("RelayMaster", "Templates", "Push From This Client (Master)", "This client is a master: it may push its own template edits to the source", "Edits made to the packs on this machine can be sent back to the GitHub\nrepository every venue pulls from. Only from the button below, never on\nits own. Leave this off on a venue that only plays."),
    custom("RelayPushToken", "Templates", "Push From This Client (Master)", "Write token:", "A fine-grained token for this one repository with Contents: read and write.\nThe pull token above is read-only on purpose and cannot be used here."),
    label("x.masterhelp", "Templates", "Push From This Client (Master)", "Only from the button, never automatically. Sends the files that differ, as one commit,\nafter showing them and asking for a message. Never deletes anything at the source, never\nsends project.js or extensions.json, and only the packs ticked above. GitHub sources only.\nIf the repository holds files this machine has not pulled yet, it says so and refuses.", ""),
    label("x.checkin", "Templates", "Report Back To A Relay", "Report Back To A Relay", ""),
    custom("RelayCheckInUrl", "Templates", "Report Back To A Relay", "Report to:", "Where this machine says what it holds, so one person can see the whole\nestate instead of visiting every venue.\n\nA relay you pull from is its own logbook and needs nothing here. A GitHub\nrepository is not one at all - reading is what a repository does, and a\ncheck-in is a write - so a venue on that route reports to a relay instead\nwhile still pulling its templates from GitHub.\n\nA relay used only for this holds no packs. Deploy it and leave it empty."),
    custom("RelayCheckInToken", "Templates", "Report Back To A Relay", "Download token:", "The relay's DOWNLOAD_TOKEN - the second of the two defined at the top of\nrelay.php, line 60. Not the UPLOAD_TOKEN above it: that one can write\ntemplates to every venue, and a venue machine must never hold it.\n\nNot the GitHub token either. That is a repository credential and is\nnever sent to a relay, so a client with nothing here reports nowhere\nand says so.\n\nPress Test: it says which token the relay recognised."),
    custom("RelayCheckInHeartbeat", "Templates", "Report Back To A Relay", "Report at least every:", "How long this machine may stay quiet before it reports anyway.\n\nA check-in goes out as soon as anything changes - a template installed, or\na poll that started failing - so this is not how quickly you hear about a\nproblem. It is what separates a venue that is fine and idle from one that\nfell off the internet a fortnight ago.\n\nZero reports only on change, and leaves that question unanswered."),
    label("x.checkinhelp", "Templates", "Report Back To A Relay", "This machine reports what it holds, which build it runs and how its last poll\nwent. It sends nothing else, and nothing here changes where templates come\nfrom. Leave it empty and this venue simply reports nowhere.", ""),
    label("x.update", "Templates", "Update This Client", "Update This Client", ""),
    custom("UpdateSource", "Templates", "Update This Client", "Update source:", "Where builds of the client itself come from: one of the sources this build accepts.\n\nA template is a file the server reads. A build is a program that runs on\nthis machine, so where one may come from is not a setting - a text field\nhere would let anyone who can open this dialog point the client at any\nrepository, and the checksum would not catch it: it proves the download\narrived intact, not who built it."),
    custom("UpdateToken", "Templates", "Update This Client", "Update token:", "Only needed if that repository is private. A public one - which is the\nordinary case for builds - needs nothing here.\n\nRead-only is enough. This never writes to the repository."),
    label("x.updatehelp", "Templates", "Update This Client", "The program, not the graphics, and from its own repository rather than the one\nabove. Templates arrive on their own every few minutes because a template is a file\nthe server reads; this is the program running the show, so nothing is checked or\ninstalled unless you ask, and the moment to replace it is yours.", ""),
];

/// The header colour rows, each with its three keys and the default colours.
pub fn header_rows() -> Vec<(String, [String; 3])> {
    let mut rows = vec![
        (
            "Master:".to_string(),
            [
                "HeaderLineMaster".into(),
                "HeaderBlockMaster".into(),
                "HeaderTextMaster".into(),
            ],
        ),
        (
            "Active Rundown:".to_string(),
            [
                "HeaderLineRundown".into(),
                "HeaderBlockRundown".into(),
                "HeaderTextRundown".into(),
            ],
        ),
    ];
    for (label, panel) in HEADER_PANELS {
        rows.push((
            format!("  {label}"),
            [
                format!("HeaderLine_{panel}"),
                format!("HeaderBlock_{panel}"),
                format!("HeaderText_{panel}"),
            ],
        ));
    }
    rows
}

/// Default rundown header line colour.
pub const HEADER_LINE_DEFAULT: Rgba = Rgba::rgb(70, 115, 195);
/// Default rundown header block colour.
pub const HEADER_BLOCK_DEFAULT: Rgba = Rgba::rgb(70, 115, 195);
/// Default rundown header text colour.
pub const HEADER_TEXT_DEFAULT: Rgba = Rgba::rgb(255, 255, 255);

/// Every tagged setting: (key, built-in default, part). The default is the one
/// in code; Schema.sql's replaces it where it has one.
pub fn tagged() -> Vec<(String, String, &'static str)> {
    let mut tags: Vec<(String, String, &'static str)> = Vec::new();
    for row in ROWS {
        if let (Some(key), Some(def)) = (row.key(), row.tag) {
            tags.push((key.to_string(), def.to_string(), row.part));
        }
    }
    for (_, keys) in header_rows() {
        let defaults = [
            HEADER_LINE_DEFAULT,
            HEADER_BLOCK_DEFAULT,
            HEADER_TEXT_DEFAULT,
        ];
        for (key, def) in keys.iter().zip(defaults) {
            tags.push((key.clone(), def.name_hex_argb(), LK));
        }
    }
    tags
}

/// The catalog row with this id. Panics when there is none.
pub fn row(id: &str) -> &'static Row {
    ROWS.iter()
        .find(|r| r.id == id)
        .unwrap_or_else(|| panic!("no settings row {id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_settings_say_so_in_their_tooltip() {
        assert_eq!(
            tip(row("LogDays")).lines().last(),
            Some("Takes effect when the client starts again.")
        );
        assert!(!tip(row("DelayType")).contains("starts again"));
        assert!(label_tip(row("ReferencePictureSource"))
            .unwrap()
            .starts_with("The Inspector's From Preview"));
        // The label keeps the plain tip; the restart line is the editor's.
        assert!(!label_tip(row("LogDays")).unwrap().contains("starts again"));
        assert_eq!(label_tip(row("DelayType")), None);
    }

    #[test]
    fn every_part_belongs_to_a_section() {
        for row in ROWS {
            assert!(
                SECTIONS.iter().any(|(_, parts)| parts.contains(&row.part)),
                "{} is in part {:?}",
                row.id,
                row.part
            );
        }
    }

    // difference: panel-settings/settings-rows-data
    #[test]
    fn ids_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for row in ROWS {
            assert!(seen.insert(row.id), "{} twice", row.id);
        }
    }

    // difference: panel-settings/rescan-after-library-refresh-row
    #[test]
    fn tagged_defaults_match_the_original() {
        let tags = tagged();
        let get = |key: &str| tags.iter().find(|t| t.0 == key).map(|t| t.1.clone());
        assert_eq!(get("Theme").as_deref(), Some("Flat"));
        assert_eq!(get("FontSize").as_deref(), Some("12"));
        assert_eq!(get("ChannelColorAngle").as_deref(), Some("137.5"));
        assert_eq!(get("ChannelColorLightness").as_deref(), Some("0.3"));
        assert_eq!(get("PVWButtonColor").as_deref(), Some("#ffc89600"));
        assert_eq!(get("HeaderText_Performance").as_deref(), Some("#ffffffff"));
        assert_eq!(get("HeaderLine_Library").as_deref(), Some("#ff4673c3"));
        assert_eq!(get("ActivityGrowMode").as_deref(), Some("grow"));
        assert_eq!(get("GpiSerialPort").as_deref(), Some("COM1"));
        assert_eq!(get("DelayType").as_deref(), Some("Milliseconds"));
        assert_eq!(get("MeterClipLevel").as_deref(), Some("-0.1"));
        assert_eq!(get("LoudnessTarget").as_deref(), Some("-23.0"));
        // Rows the original never tags.
        assert_eq!(get("SheetsCacheUrl"), None);
        assert_eq!(get("HotkeyStop"), None);
        assert_eq!(get("PreviewModifier"), None);
        // 60 in buildNavigation, 34 from the shared helpers, 48 swatches,
        // and the Rust-only RescanAfterLibraryRefresh (item 214).
        assert_eq!(get("RescanAfterLibraryRefresh").as_deref(), Some("false"));
        assert_eq!(tags.len(), 143);
    }

    #[test]
    fn colour_tags_are_the_swatch_defaults() {
        for row in ROWS {
            if let Kind::Color { default, .. } = row.kind {
                assert_eq!(
                    row.tag,
                    Some(default.name_hex_argb().as_str()).map(|_| row.tag.unwrap())
                );
                assert_eq!(row.tag.unwrap(), default.name_hex_argb(), "{}", row.id);
            }
            if let Kind::Slider {
                default, divisor, ..
            } = row.kind
            {
                assert_eq!(
                    row.tag.unwrap(),
                    qtcompat::fmt_g(default as f64 / divisor),
                    "{}",
                    row.id
                );
            }
        }
    }

    #[test]
    fn hotkey_defaults_cover_every_row_and_alternative() {
        let defaults = hotkey_defaults();
        assert_eq!(defaults.len(), HOTKEYS.len() * 2);
        assert!(defaults.contains(&("HotkeyToggleAutostep".into(), "Ctrl+Shift+N".into())));
        assert!(defaults.contains(&("HotkeyPlayNow".into(), String::new())));
        assert!(defaults.contains(&("HotkeyBank9Alt".into(), String::new())));
    }

    #[test]
    fn loudness_target_picks_its_standard() {
        assert_eq!(loudness_preset_index(-23.0), 0);
        assert_eq!(loudness_preset_index(-24.04), 1);
        assert_eq!(loudness_preset_index(-14.0), 3);
        assert_eq!(loudness_preset_index(-20.0), 4);
        assert_eq!(LOUDNESS_PRESETS[loudness_preset_index(-20.0)].0, "Custom");
        assert_eq!(loudness_preset_index(f64::NAN), 4);
    }

    #[test]
    fn cancel_keeps_what_panels_change() {
        assert!(kept_on_cancel("DatabaseVersion"));
        assert!(kept_on_cancel("MinHeight_Library"));
        assert!(kept_on_cancel("LibraryPanelHeight"));
        assert!(kept_on_cancel("SheetsPanelColumns"));
        assert!(kept_on_cancel("SheetsHiddenCols_1"));
        assert!(!kept_on_cancel("Theme"));
    }
}
