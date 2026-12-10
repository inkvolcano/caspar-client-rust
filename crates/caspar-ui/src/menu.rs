//! `MainWindow::setupMenu()`: the menu bar, as data.
//!
//! Every entry names a [`Command`]. The shell carries out the ones that are its
//! own (fullscreen, Simple Mode, quit, ...) and queues the rest for the parts of
//! the client that own them; until those are ported, the status bar says the
//! command was asked for.

use eframe::egui::{Key, KeyboardShortcut, Modifiers};

/// Everything the menus and the hidden hotkey actions can ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Command {
    NewRundown,
    OpenRundown,
    OpenRundownFromRepository,
    /// One of the recent rundowns, by its place in the list.
    OpenRecent(usize),
    ClearOpenRecent,
    ImportPreset,
    ExportPreset,
    SaveAsPreset,
    Save,
    SaveAs,
    RundownVersions,
    ExportRunSheet,
    ExportAsRunLog,
    Quit,
    Undo,
    Redo,
    FindAndReplace,
    Settings,
    CompactView,
    SimpleMode,
    SplitHorizontal,
    SplitVertical,
    ToggleFullscreen,
    RefreshLibrary,
    MarkAsUsed,
    MarkAsUnused,
    MarkAllAsUsed,
    MarkAllAsUnused,
    CopyItemProperties,
    PasteItemProperties,
    GoToTop,
    GoToBottom,
    AllowRemoteTriggering,
    LockRundown,
    ArmTimeTriggers,
    CheckBeforeGoingLive,
    PresenterViewOnChannel,
    InsertRepositoryChanges,
    ReloadRundown,
    CloseRundown,
    Stop,
    Play,
    Load,
    PauseResume,
    Next,
    Update,
    Invoke,
    Preview,
    Clear,
    ClearVideoLayer,
    ClearChannel,
    PlayNow,
    DisableCommands,
    DisconnectStream,
    SheetCacheBypass,
    ViewHelp,
    WhatsNew,
    CheckForUpdates,
    ShowLog,
    CollectBugReport,
    About,
    // Hotkey-only, no menu entry.
    TogglePreviewMode,
    ToggleAutostepMode,
    PanicClearAll,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Action {
        label: &'static str,
        shortcut: Option<&'static str>,
        command: Command,
        /// Ticked on and off rather than run.
        checkable: bool,
        enabled: bool,
        tooltip: Option<&'static str>,
    },
    Separator,
    Submenu {
        label: &'static str,
        entries: Vec<Entry>,
    },
    /// "Open Recent Rundown": the recently opened paths, then "Clear Menu"
    /// when there are any (`openRecentMenuHovered`).
    OpenRecent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    pub title: &'static str,
    pub entries: Vec<Entry>,
}

fn act(label: &'static str, command: Command) -> Entry {
    Entry::Action {
        label,
        shortcut: None,
        command,
        checkable: false,
        enabled: true,
        tooltip: None,
    }
}

fn key(label: &'static str, shortcut: &'static str, command: Command) -> Entry {
    Entry::Action {
        label,
        shortcut: Some(shortcut),
        command,
        checkable: false,
        enabled: true,
        tooltip: None,
    }
}

fn check(label: &'static str, command: Command) -> Entry {
    Entry::Action {
        label,
        shortcut: None,
        command,
        checkable: true,
        enabled: true,
        tooltip: None,
    }
}

fn with_tooltip(mut entry: Entry, text: &'static str) -> Entry {
    if let Entry::Action { tooltip, .. } = &mut entry {
        *tooltip = Some(text);
    }
    entry
}

fn disabled(mut entry: Entry) -> Entry {
    if let Entry::Action { enabled, .. } = &mut entry {
        *enabled = false;
    }
    entry
}

const SEP: Entry = Entry::Separator;

/// The menu bar, in the order and with the wording of `setupMenu`.
pub fn menu_bar() -> Vec<Menu> {
    use Command::*;
    vec![
        Menu {
            title: "File",
            entries: vec![
                key("New Rundown", "Ctrl+N", NewRundown),
                key("Open Rundown...", "Ctrl+O", OpenRundown),
                key("Open Rundown from repository...", "Ctrl+Shift+O", OpenRundownFromRepository),
                SEP,
                // Filled from the recent list each time it opens.
                Entry::OpenRecent,
                SEP,
                act("Import Preset...", ImportPreset),
                act("Export Preset...", ExportPreset),
                // Enabled once a rundown item is selected.
                disabled(act("Save as Preset...", SaveAsPreset)),
                SEP,
                key("Save", "Ctrl+S", Save),
                key("Save As...", "Ctrl+Shift+S", SaveAs),
                SEP,
                act("Rundown Versions...", RundownVersions),
                act("Export Run Sheet...", ExportRunSheet),
                act("Export As-Run Log...", ExportAsRunLog),
                SEP,
                act("Quit", Quit),
            ],
        },
        Menu {
            title: "Edit",
            entries: vec![
                key("Undo", "Ctrl+Z", Undo),
                key("Redo", "Ctrl+Y", Redo),
                SEP,
                key("Find and Replace...", "Ctrl+Shift+F", FindAndReplace),
                SEP,
                key("Settings...", "Ctrl+,", Settings),
            ],
        },
        Menu {
            title: "View",
            entries: vec![
                check("Compact View", CompactView),
                SEP,
                check("Simple Mode", SimpleMode),
                SEP,
                key("Split Horizontal", "Ctrl+\\", SplitHorizontal),
                key("Split Vertical", "Ctrl+Shift+\\", SplitVertical),
                SEP,
                act("Toggle Fullscreen", ToggleFullscreen),
            ],
        },
        Menu { title: "Library", entries: vec![key("Refresh Library", "Ctrl+R", RefreshLibrary)] },
        Menu {
            title: "Rundown",
            entries: vec![
                Entry::Submenu {
                    label: "Mark Item",
                    entries: vec![
                        act("As Used", MarkAsUsed),
                        act("As Unused", MarkAsUnused),
                        act("All as Used", MarkAllAsUsed),
                        act("All as Unused", MarkAllAsUnused),
                    ],
                },
                SEP,
                key("Copy Item Properties", "Shift+C", CopyItemProperties),
                key("Paste Item Properties", "Shift+V", PasteItemProperties),
                key("Go to Top", "Ctrl+Home", GoToTop),
                key("Go to Bottom", "Ctrl+End", GoToBottom),
                check("Allow Remote Triggering", AllowRemoteTriggering),
                check("Lock Rundown", LockRundown),
                SEP,
                with_tooltip(
                    check("Arm Time Triggers", ArmTimeTriggers),
                    "Items with a Fire at time (Inspector) play when it comes, every day. Off at every start.",
                ),
                act("Check Before Going Live...", CheckBeforeGoingLive),
                act("Presenter View On A Channel...", PresenterViewOnChannel),
                SEP,
                // Enabled when the repository has changes for the open rundown.
                disabled(key("Insert Repository Changes", "Ins", InsertRepositoryChanges)),
                SEP,
                key("Reload Rundown", "Ctrl+L", ReloadRundown),
                SEP,
                key("Close Rundown", "Ctrl+W", CloseRundown),
            ],
        },
        Menu {
            title: "Playout",
            entries: vec![
                act("Stop", Stop),
                act("Play", Play),
                act("Load", Load),
                act("Pause / Resume", PauseResume),
                SEP,
                act("Next", Next),
                act("Update", Update),
                act("Invoke", Invoke),
                act("Preview", Preview),
                SEP,
                act("Clear", Clear),
                act("Clear Video Layer", ClearVideoLayer),
                act("Clear Channel", ClearChannel),
                SEP,
                act("Play Now", PlayNow),
            ],
        },
        Menu {
            title: "Other",
            entries: vec![
                check("Disable Commands", DisableCommands),
                SEP,
                act("Disconnect Stream", DisconnectStream),
                SEP,
                with_tooltip(
                    check("Sheet Cache Bypass", SheetCacheBypass),
                    "Serve nothing, keep warming. Also reachable at /bypass?on=1 while the client hosts the cache.",
                ),
            ],
        },
        Menu {
            title: "Help",
            entries: vec![
                // Disabled in the C++ too (`action->setEnabled(false)`).
                disabled(key("View Help", "Ctrl+H", ViewHelp)),
                SEP,
                act("What's New...", WhatsNew),
                act("Check for Updates...", CheckForUpdates),
                act("Show Log...", ShowLog),
                Entry::Submenu {
                    label: "Bug Report",
                    entries: vec![
                        if cfg!(windows) {
                            act("Collect a Bug Report...", CollectBugReport)
                        } else {
                            with_tooltip(
                                disabled(act("Collect a Bug Report...", CollectBugReport)),
                                "Not available on this system yet: it needs Windows.",
                            )
                        },
                        SEP,
                        with_tooltip(
                            disabled(act("Works on Windows only, for now", CollectBugReport)),
                            "The report reads the Windows event log and crash folders and zips with PowerShell.",
                        ),
                    ],
                },
                act("About CasparCG Client...", About),
            ],
        },
    ]
}

/// `QKeySequence::fromString` for the shortcuts the menus use. `Ctrl` is the
/// platform's command key, as Qt makes it on macOS.
pub fn parse_shortcut(text: &str) -> Option<KeyboardShortcut> {
    let mut modifiers = Modifiers::NONE;
    let parts: Vec<&str> = text.split('+').collect();
    // "Ctrl++" would split into an empty last part; none of ours do that.
    let (key_name, mods) = parts.split_last()?;
    for m in mods {
        match *m {
            "Ctrl" => modifiers |= Modifiers::COMMAND,
            "Shift" => modifiers |= Modifiers::SHIFT,
            "Alt" => modifiers |= Modifiers::ALT,
            _ => return None,
        }
    }
    let key = match *key_name {
        "," => Key::Comma,
        "\\" => Key::Backslash,
        "Home" => Key::Home,
        "End" => Key::End,
        "Ins" => Key::Insert,
        "Esc" => Key::Escape,
        "Del" => Key::Delete,
        other => Key::from_name(other)?,
    };
    Some(KeyboardShortcut::new(modifiers, key))
}

/// Every shortcut in the menus with the command it runs.
pub fn shortcuts(menus: &[Menu]) -> Vec<(KeyboardShortcut, Command)> {
    fn walk(entries: &[Entry], out: &mut Vec<(KeyboardShortcut, Command)>) {
        for entry in entries {
            match entry {
                Entry::Action {
                    shortcut: Some(s),
                    command,
                    enabled: true,
                    ..
                } => {
                    if let Some(parsed) = parse_shortcut(s) {
                        out.push((parsed, *command));
                    }
                }
                Entry::Submenu { entries, .. } => walk(entries, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for menu in menus {
        walk(&menu.entries, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_titles_in_order() {
        let titles: Vec<_> = menu_bar().iter().map(|m| m.title).collect();
        assert_eq!(
            titles,
            ["File", "Edit", "View", "Library", "Rundown", "Playout", "Other", "Help"]
        );
    }

    #[test]
    fn every_shortcut_parses() {
        fn walk(entries: &[Entry]) {
            for entry in entries {
                match entry {
                    Entry::Action {
                        shortcut: Some(s),
                        label,
                        ..
                    } => {
                        assert!(parse_shortcut(s).is_some(), "{label}: {s}");
                    }
                    Entry::Submenu { entries, .. } => walk(entries),
                    _ => {}
                }
            }
        }
        for menu in menu_bar() {
            walk(&menu.entries);
        }
    }

    #[test]
    fn no_shortcut_is_used_twice() {
        let all = shortcuts(&menu_bar());
        for (i, (a, _)) in all.iter().enumerate() {
            for (b, _) in &all[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn shortcuts_map_as_in_qt() {
        assert_eq!(
            parse_shortcut("Ctrl+Shift+O"),
            Some(KeyboardShortcut::new(
                Modifiers::COMMAND | Modifiers::SHIFT,
                Key::O
            ))
        );
        assert_eq!(
            parse_shortcut("Ctrl+,"),
            Some(KeyboardShortcut::new(Modifiers::COMMAND, Key::Comma))
        );
        assert_eq!(
            parse_shortcut("Ins"),
            Some(KeyboardShortcut::new(Modifiers::NONE, Key::Insert))
        );
        assert_eq!(parse_shortcut("Hyper+X"), None);
    }

    #[test]
    fn disabled_entries_have_no_live_shortcut() {
        let all = shortcuts(&menu_bar());
        assert!(!all.iter().any(|(_, c)| *c == Command::ViewHelp));
        assert!(!all
            .iter()
            .any(|(_, c)| *c == Command::InsertRepositoryChanges));
        assert!(all.iter().any(|(_, c)| *c == Command::Save));
    }
}
