//! The macOS global menu bar (item 280), as Qt's Cocoa plugin makes it from
//! `MainWindow::setupMenu()`.
//!
//! On macOS the C++ client's `QMenuBar` is the native one at the top of the
//! screen. Qt gives every action `QAction::TextHeuristicRole`, so the Cocoa
//! plugin moves three entries into the application menu by their text:
//! "About CasparCG Client..." (About), "Settings..." (Preferences, Cmd+,) and
//! "Quit" (Quit, Cmd+Q). The application menu also has Services, Hide
//! (Cmd+H), Hide Others (Opt+Cmd+H) and Show All. Qt 6.4's
//! `qcocoamenuitem.mm` (`detectMenuRole`, `mergeText`, `mergeAccel`) and
//! `qcocoamenuloader.mm` are the source for every rule here.
//!
//! This module is the plain data part, built and tested on every OS:
//! [`native_bar`] turns [`crate::menu::menu_bar`] into the application menu
//! and what is left, and [`item_states`] decides each entry's text,
//! enabling, tick and key equivalent for one frame. The `mac` part
//! (macOS only) puts that on screen with `muda` and turns a chosen entry back
//! into a [`Command`]. Windows and Linux keep the in-window menu bar.

use std::collections::BTreeMap;

use eframe::egui::KeyboardShortcut;

use crate::menu::{self, Command, Entry, Menu};
use crate::shortcuts::field::{self, Focus};
use crate::shortcuts::keys::KeySequence;

/// `QPlatformMenuItem::MenuRole`, the ones `detectMenuRole` can give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Stays where it is.
    NoRole,
    /// "About ..." (or "... about"): the application menu's first entry.
    About,
    /// "About ... Qt".
    AboutQt,
    /// "Config", "Preference", "Options", "Setting", "Setup" at the start.
    Preferences,
    /// "Quit" or "Exit" at the start.
    Quit,
    /// Exactly "Cut".
    Cut,
    /// Exactly "Copy".
    Copy,
    /// Exactly "Paste".
    Paste,
    /// Exactly "Select All".
    SelectAll,
}

fn starts_with_ci(text: &str, prefix: &str) -> bool {
    text.len() >= prefix.len()
        && text.is_char_boundary(prefix.len())
        && text[..prefix.len()].eq_ignore_ascii_case(prefix)
}

fn ends_with_ci(text: &str, suffix: &str) -> bool {
    text.len() >= suffix.len()
        && text.is_char_boundary(text.len() - suffix.len())
        && text[text.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
}

/// `detectMenuRole` (Qt 6.4, `qcocoamenuitem.mm`), with Qt's untranslated
/// English words as the client has no translations.
pub fn detect_role(caption: &str) -> Role {
    let text: String = caption.chars().filter(|c| *c != '&').collect();
    if starts_with_ci(&text, "About") || ends_with_ci(&text, "About") {
        // `contains(QRegularExpression("qt$", CaseInsensitive))`.
        return if ends_with_ci(&text, "qt") {
            Role::AboutQt
        } else {
            Role::About
        };
    }
    if ["Config", "Preference", "Options", "Setting", "Setup"]
        .iter()
        .any(|p| starts_with_ci(&text, p))
    {
        return Role::Preferences;
    }
    if starts_with_ci(&text, "Quit") || starts_with_ci(&text, "Exit") {
        return Role::Quit;
    }
    for (word, role) in [
        ("Cut", Role::Cut),
        ("Copy", Role::Copy),
        ("Paste", Role::Paste),
        ("Select All", Role::SelectAll),
    ] {
        if text.eq_ignore_ascii_case(word) {
            return role;
        }
    }
    Role::NoRole
}

/// One entry of the application menu, in `QCocoaMenuLoader`'s order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppItem {
    /// A client action Qt merged into the application menu.
    Merged {
        /// The role that moved it.
        role: Role,
        /// `mergeText()`: Qt's text, not the action's.
        label: String,
        /// `mergeAccel()`: Cmd+, and Cmd+Q whatever the action had.
        shortcut: Option<&'static str>,
        /// What it runs.
        command: Command,
    },
    /// A separator.
    Separator,
    /// Services, the system's submenu.
    Services,
    /// "Hide \<app\>", Cmd+H.
    Hide(String),
    /// "Hide Others", Opt+Cmd+H.
    HideOthers,
    /// "Show All".
    ShowAll,
}

/// The native menu bar: the application menu, then the client's menus with
/// the merged entries gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeBar {
    /// The application menu (titled with the application's name by macOS).
    pub app_menu: Vec<AppItem>,
    /// File ... Help, as [`menu::menu_bar`] has them minus the merged entries.
    pub menus: Vec<Menu>,
}

/// The first action of each role, searched where Qt searches: the menus
/// under the bar and their submenus (`depth < 3`).
fn find_roles(menus: &[Menu]) -> Vec<(Role, &'static str, Command)> {
    fn walk(entries: &[Entry], depth: usize, out: &mut Vec<(Role, &'static str, Command)>) {
        for entry in entries {
            match entry {
                Entry::Action { label, command, .. } => {
                    let role = detect_role(label);
                    if role != Role::NoRole && !out.iter().any(|(r, _, _)| *r == role) {
                        out.push((role, label, *command));
                    }
                }
                Entry::Submenu { entries, .. } if depth < 2 => walk(entries, depth + 1, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for menu in menus {
        walk(&menu.entries, 1, &mut out);
    }
    out
}

/// `QCocoaMenu::syncSeparatorsCollapsible(true)`: no separator first, last
/// or after another. Submenus too: each is a `QMenu` of its own.
fn collapse(entries: Vec<Entry>) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for entry in entries {
        let entry = match entry {
            Entry::Submenu { label, entries } => Entry::Submenu {
                label,
                entries: collapse(entries),
            },
            other => other,
        };
        if entry == Entry::Separator && matches!(out.last(), None | Some(Entry::Separator)) {
            continue;
        }
        out.push(entry);
    }
    if out.last() == Some(&Entry::Separator) {
        out.pop();
    }
    out
}

fn without(entries: &[Entry], merged: &[Command], depth: usize) -> Vec<Entry> {
    entries
        .iter()
        .filter(|e| !matches!(e, Entry::Action { command, .. } if merged.contains(command)))
        .map(|e| match e {
            Entry::Submenu { label, entries } if depth < 2 => Entry::Submenu {
                label,
                entries: without(entries, merged, depth + 1),
            },
            other => other.clone(),
        })
        .collect()
}

/// The bar Qt builds on macOS from `menus`, the application named `app_name`
/// (`qt_mac_applicationName`: the bundle's `CFBundleName`, "CasparCG Client").
pub fn native_bar(menus: &[Menu], app_name: &str) -> NativeBar {
    let roles = find_roles(menus);
    let merged = |role: Role| roles.iter().find(|(r, _, _)| *r == role);
    let mut app_menu = Vec::new();
    // About and About Qt are hidden until an action takes them.
    if let Some((_, _, command)) = merged(Role::About) {
        app_menu.push(AppItem::Merged {
            role: Role::About,
            label: format!("About {app_name}"),
            shortcut: None,
            command: *command,
        });
    }
    if let Some((_, label, command)) = merged(Role::AboutQt) {
        app_menu.push(AppItem::Merged {
            role: Role::AboutQt,
            label: label.to_string(),
            shortcut: None,
            command: *command,
        });
    }
    app_menu.push(AppItem::Separator);
    if let Some((_, _, command)) = merged(Role::Preferences) {
        app_menu.push(AppItem::Merged {
            role: Role::Preferences,
            // `qt_mac_applicationmenu_string(PreferencesAppMenuItem)`.
            label: "Preferences...".to_string(),
            shortcut: Some("Ctrl+,"),
            command: *command,
        });
    }
    app_menu.push(AppItem::Separator);
    app_menu.push(AppItem::Services);
    app_menu.push(AppItem::Separator);
    app_menu.push(AppItem::Hide(format!("Hide {app_name}")));
    app_menu.push(AppItem::HideOthers);
    app_menu.push(AppItem::ShowAll);
    app_menu.push(AppItem::Separator);
    if let Some((_, _, command)) = merged(Role::Quit) {
        app_menu.push(AppItem::Merged {
            role: Role::Quit,
            label: format!("Quit {app_name}"),
            shortcut: Some("Ctrl+Q"),
            command: *command,
        });
    }
    // Cut/Copy/Paste/Select All merge into the bar's own Edit items, which
    // the client has none of: those stay put.
    let moved: Vec<Command> = roles
        .iter()
        .filter(|(r, _, _)| {
            matches!(
                r,
                Role::About | Role::AboutQt | Role::Preferences | Role::Quit
            )
        })
        .map(|(_, _, c)| *c)
        .collect();
    let menus = menus
        .iter()
        .map(|m| Menu {
            title: m.title,
            entries: collapse(without(&m.entries, &moved, 1)),
        })
        .collect();
    NativeBar { app_menu, menus }
}

/// One native entry's state for a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemState {
    /// The text.
    pub label: String,
    /// Whether it can be chosen.
    pub enabled: bool,
    /// Ticked, for a checkable entry.
    pub checked: Option<bool>,
    /// The key equivalent, if the menu takes the key now.
    pub shortcut: Option<KeyboardShortcut>,
}

/// What the window knows that the entries follow.
pub struct Inputs<'a> {
    /// `MainWindow`'s enabling (from the bus), by command.
    pub enabled: &'a dyn Fn(Command, bool) -> bool,
    /// Ticked state of a checkable entry.
    pub checked: &'a dyn Fn(Command) -> bool,
    /// The text a command shows now (Undo/Redo name the step; the playout
    /// entries carry their loaded hotkey after a tab).
    pub label: &'a dyn Fn(Command, &str) -> String,
    /// What has the keyboard focus: a field keeps its editing keys, as it
    /// does by accepting Qt's `ShortcutOverride` before the menu sees them.
    pub focus: Focus,
    /// A dialog is open over the main window: Qt greys the bar.
    pub modal: bool,
}

/// The key equivalent `text` gives in a field that has `focus`: none when
/// the field keeps that key.
fn equivalent(text: &str, focus: Focus) -> Option<KeyboardShortcut> {
    let parsed = menu::parse_shortcut(text)?;
    let sequence = KeySequence::from_portable(text);
    match sequence.keys.first() {
        Some(combo) if field::claims(focus, *combo) => None,
        _ => Some(parsed),
    }
}

/// Every native entry's state for this frame, by command.
pub fn item_states(bar: &NativeBar, inputs: &Inputs<'_>) -> BTreeMap<Command, ItemState> {
    fn walk(entries: &[Entry], inputs: &Inputs<'_>, out: &mut BTreeMap<Command, ItemState>) {
        for entry in entries {
            match entry {
                Entry::Action {
                    label,
                    shortcut,
                    command,
                    checkable,
                    enabled,
                    ..
                } => {
                    let text = (inputs.label)(*command, label);
                    // `mergeText`/`mergeAccel`: a tab ends the text, and
                    // what follows it is the key Qt would bind. The playout
                    // hotkeys stay with the window's own keyboard handling
                    // (release hotkeys, focus rules), so only the text.
                    let (text, from_text) = match text.split_once('\t') {
                        Some((name, _)) => (name.to_string(), true),
                        None => (text, false),
                    };
                    let shortcut = match shortcut {
                        Some(s) if !from_text => equivalent(s, inputs.focus),
                        _ => None,
                    };
                    out.insert(
                        *command,
                        ItemState {
                            label: text,
                            enabled: !inputs.modal && (inputs.enabled)(*command, *enabled),
                            checked: checkable.then(|| (inputs.checked)(*command)),
                            shortcut,
                        },
                    );
                }
                Entry::Submenu { entries, .. } => walk(entries, inputs, out),
                _ => {}
            }
        }
    }
    let mut out = BTreeMap::new();
    for menu in &bar.menus {
        walk(&menu.entries, inputs, &mut out);
    }
    for item in &bar.app_menu {
        if let AppItem::Merged {
            label,
            shortcut,
            command,
            ..
        } = item
        {
            out.insert(
                *command,
                ItemState {
                    label: label.clone(),
                    enabled: !inputs.modal && (inputs.enabled)(*command, true),
                    checked: None,
                    shortcut: shortcut.and_then(|s| equivalent(s, inputs.focus)),
                },
            );
        }
    }
    out
}

/// The id a command's native entry has.
pub fn item_id(command: Command) -> String {
    format!("{command:?}")
}

/// The command a native entry's id names.
pub fn command_of(id: &str, bar: &NativeBar, recent: usize) -> Option<Command> {
    if let Some(n) = id
        .strip_prefix("OpenRecent(")
        .and_then(|s| s.strip_suffix(')'))
        .and_then(|s| s.parse::<usize>().ok())
    {
        return (n < recent).then_some(Command::OpenRecent(n));
    }
    if id == item_id(Command::ClearOpenRecent) {
        return Some(Command::ClearOpenRecent);
    }
    let states = item_states(
        bar,
        &Inputs {
            enabled: &|_, e| e,
            checked: &|_| false,
            label: &|_, l| l.to_string(),
            focus: Focus::Other,
            modal: false,
        },
    );
    states.keys().copied().find(|c| item_id(*c) == id)
}

#[cfg(target_os = "macos")]
pub mod mac;

#[cfg(test)]
mod tests {
    use super::*;

    fn bar() -> NativeBar {
        native_bar(&menu::menu_bar(), crate::shell::APPLICATION_NAME)
    }

    fn labels(entries: &[Entry]) -> Vec<String> {
        entries
            .iter()
            .map(|e| match e {
                Entry::Action { label, .. } => label.to_string(),
                Entry::Separator => "-".into(),
                Entry::Submenu { label, .. } => format!("{label} >"),
                Entry::OpenRecent => "Open Recent Rundown >".into(),
            })
            .collect()
    }

    #[test]
    fn roles_as_qt_detects_them() {
        assert_eq!(detect_role("About CasparCG Client..."), Role::About);
        assert_eq!(detect_role("&About"), Role::About);
        assert_eq!(detect_role("Tell me about"), Role::About);
        assert_eq!(detect_role("About Qt"), Role::AboutQt);
        assert_eq!(detect_role("Settings..."), Role::Preferences);
        assert_eq!(detect_role("setup"), Role::Preferences);
        assert_eq!(detect_role("Configure"), Role::Preferences);
        assert_eq!(detect_role("Quit"), Role::Quit);
        assert_eq!(detect_role("E&xit"), Role::Quit);
        assert_eq!(detect_role("Copy"), Role::Copy);
        assert_eq!(detect_role("Copy Item Properties"), Role::NoRole);
        assert_eq!(detect_role("Select All"), Role::SelectAll);
        assert_eq!(detect_role("Show Log..."), Role::NoRole);
    }

    #[test]
    fn only_about_settings_and_quit_move() {
        let mut moved = Vec::new();
        for (role, label, _) in find_roles(&menu::menu_bar()) {
            moved.push((role, label));
        }
        assert_eq!(
            moved,
            [
                (Role::Quit, "Quit"),
                (Role::Preferences, "Settings..."),
                (Role::About, "About CasparCG Client..."),
            ]
        );
    }

    #[test]
    fn application_menu_as_qt_builds_it() {
        let app: Vec<String> = bar()
            .app_menu
            .iter()
            .map(|i| match i {
                AppItem::Merged {
                    label, shortcut, ..
                } => format!("{label} {}", shortcut.unwrap_or(""))
                    .trim()
                    .to_string(),
                AppItem::Separator => "-".into(),
                AppItem::Services => "Services >".into(),
                AppItem::Hide(l) => format!("{l} Ctrl+H"),
                AppItem::HideOthers => "Hide Others Ctrl+Alt+H".into(),
                AppItem::ShowAll => "Show All".into(),
            })
            .collect();
        assert_eq!(
            app,
            [
                "About CasparCG Client",
                "-",
                "Preferences... Ctrl+,",
                "-",
                "Services >",
                "-",
                "Hide CasparCG Client Ctrl+H",
                "Hide Others Ctrl+Alt+H",
                "Show All",
                "-",
                "Quit CasparCG Client Ctrl+Q",
            ]
        );
    }

    #[test]
    fn merged_entries_leave_no_stray_separator() {
        let b = bar();
        let file = &b.menus[0];
        assert_eq!(
            labels(&file.entries).last().map(String::as_str),
            Some("Export As-Run Log...")
        );
        let edit = &b.menus[1];
        assert_eq!(
            labels(&edit.entries),
            ["Undo", "Redo", "-", "Find and Replace..."]
        );
        let help = b.menus.last().unwrap();
        assert_eq!(
            labels(&help.entries),
            [
                "View Help",
                "-",
                "What's New...",
                "Check for Updates...",
                "Show Log...",
                "Bug Report >"
            ]
        );
        let titles: Vec<_> = b.menus.iter().map(|m| m.title).collect();
        assert_eq!(
            titles,
            ["File", "Edit", "View", "Library", "Rundown", "Playout", "Other", "Help"]
        );
    }

    fn inputs<'a>(focus: Focus, modal: bool) -> Inputs<'a> {
        Inputs {
            enabled: &|c, e| c != Command::Save && e,
            checked: &|c| c == Command::CompactView,
            label: &|c, l| match c {
                Command::Play => "Play\tF2".to_string(),
                Command::Undo => "Undo Move".to_string(),
                _ => l.to_string(),
            },
            focus,
            modal,
        }
    }

    // difference: ui/mac-menu-playout-hotkeys-unbound
    #[test]
    fn states_follow_the_window() {
        let states = item_states(&bar(), &inputs(Focus::Other, false));
        assert!(!states[&Command::Save].enabled);
        assert!(states[&Command::SaveAs].enabled);
        assert!(!states[&Command::ViewHelp].enabled);
        assert_eq!(states[&Command::CompactView].checked, Some(true));
        assert_eq!(states[&Command::SimpleMode].checked, Some(false));
        assert_eq!(states[&Command::Undo].label, "Undo Move");
        // The loaded hotkey is text after a tab; the window keeps the key.
        assert_eq!(states[&Command::Play].label, "Play");
        assert_eq!(states[&Command::Play].shortcut, None);
        assert_eq!(states[&Command::Settings].label, "Preferences...");
        assert!(states[&Command::Quit].shortcut.is_some());
        assert!(states[&Command::Undo].shortcut.is_some());
    }

    #[test]
    fn a_field_keeps_its_editing_keys_from_the_menu() {
        let states = item_states(&bar(), &inputs(Focus::LineEdit, false));
        // Cmd+Z and Shift+C are the field's.
        for command in [Command::Undo, Command::CopyItemProperties] {
            assert_eq!(states[&command].shortcut, None, "{command:?}");
        }
        // Ctrl+Home is the start of the document in Qt's Windows and X11
        // schemes; macOS' fields use plain Home, so the menu keeps Cmd+Home.
        assert_eq!(
            states[&Command::GoToTop].shortcut.is_none(),
            !cfg!(target_os = "macos"),
            "GoToTop"
        );
        // Cmd+Y is Redo in a field only in Qt's Windows key scheme; macOS'
        // and X11's fields redo with Shift+Cmd+Z, so the menu keeps Cmd+Y.
        assert_eq!(
            states[&Command::Redo].shortcut.is_none(),
            cfg!(windows),
            "Redo"
        );
        // Cmd+S, Cmd+, and Cmd+Q are not.
        for command in [Command::Save, Command::Settings, Command::Quit] {
            assert!(states[&command].shortcut.is_some(), "{command:?}");
        }
    }

    #[test]
    fn a_dialog_greys_the_bar() {
        let states = item_states(&bar(), &inputs(Focus::Other, true));
        assert!(states.values().all(|s| !s.enabled));
    }

    #[test]
    fn ids_name_their_commands() {
        let b = bar();
        assert_eq!(command_of("Quit", &b, 0), Some(Command::Quit));
        assert_eq!(command_of("About", &b, 0), Some(Command::About));
        assert_eq!(
            command_of("OpenRecent(1)", &b, 2),
            Some(Command::OpenRecent(1))
        );
        assert_eq!(command_of("OpenRecent(2)", &b, 2), None);
        assert_eq!(
            command_of("ClearOpenRecent", &b, 2),
            Some(Command::ClearOpenRecent)
        );
        assert_eq!(command_of("Nope", &b, 0), None);
    }
}
