//! Keyboard shortcuts and hotkeys: every `QAction` / `QShortcut` of
//! `MainWindow`, the rundown and the panels, the configurable hotkeys of
//! Settings > Hotkeys, the hotkeys-on-release rules (`Common/HotkeyRelease.h`),
//! the preview modifier and the keys the widgets handle themselves.
//!
//! The pieces, each ported from its C++ and tested on its own:
//!   - [`keys`]: Qt key codes and `QKeySequence`'s portable text, which is how
//!     the hotkeys are stored;
//!   - [`hotkeys`]: the Settings rows, their defaults and `loadHotkeys`;
//!   - `caspar_common::hotkey_release`: `HotkeyRelease` (arming, Esc to
//!     cancel, letting go fires), used here as [`release`]; [`release_hint`]
//!     is the banner shown while a key is held;
//!   - [`map`]: `QShortcutMap`'s matching (contexts, ambiguity, chords);
//!   - [`field`]: which keys a focused text field keeps from the shortcuts;
//!   - [`contexts`]: the keys of the rundown tree, inspector tables, Simple
//!     Mode, dialogs, and the split view's double tap;
//!   - [`egui_input`]: egui's keys as Qt codes.
//!
//! [`Keyboard`] puts them together in the order Qt runs them for one key
//! press (focused widget's override, shortcut map, the main window's event
//! filter, the rundown's filter, the focused widget) and hands back what to
//! do. [`table`] lists every shortcut for the docs and Settings;
//! `crates/caspar-ui/SHORTCUTS.md` is generated from it.
//!
//! Checked against Qt and the original by `oracle/shortcuts` (golden files in
//! `tests/golden/shortcuts/`).

pub mod contexts;
pub mod egui_input;
pub mod field;
pub mod hotkeys;
mod key_names;
pub mod keys;
pub mod map;

use eframe::egui;

use crate::config::Config;
use crate::menu::{Command, Entry as MenuEntry, Menu};

use caspar_common::hotkey_release::{self as release, Arming, Outcome as ReleaseOutcome};
use contexts::DoubleTap;
use field::Focus;
use hotkeys::LoadedHotkeys;
use keys::{key, Combo, KeySequence, Mods};
use map::{Context, Entry, Scope, ShortcutMap};

/// Everything a shortcut can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Action {
    /// A menu command, a playout hotkey, the two toggles or the panic clear.
    Command(Command),
    /// Settings > Hotkeys "Trigger Bank n": assign the selection to bank n
    /// (`fireAssignBankEvent`).
    AssignBank(u8),
    /// Ctrl+] / Ctrl+[ in the rundown's focused pane.
    NextRundownTab,
    /// Ctrl+[ in the rundown's focused pane.
    PreviousRundownTab,
    /// `QKeySequence::Find` (Ctrl+F): focus the rundown search field.
    ShowSearch,
    /// Esc while the rundown search bar is shown: back to the tree.
    HideSearch,
}

/// The shortcuts whose keys are fixed in code, with their scope.
pub const FIXED: [(&str, Action, Scope); 5] = [
    ("Ctrl+]", Action::NextRundownTab, Scope::Application),
    ("Ctrl+[", Action::PreviousRundownTab, Scope::Application),
    ("Ctrl+F", Action::ShowSearch, Scope::Window),
    ("Esc", Action::HideSearch, Scope::RundownSearch),
    (
        "Esc",
        Action::Command(Command::PanicClearAll),
        Scope::Application,
    ),
];

/// One key going down or up, in Qt's terms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    /// The Qt key code.
    pub key: i32,
    /// The modifiers held.
    pub mods: Mods,
    /// Pressed (true) or released.
    pub pressed: bool,
    /// An auto-repeat.
    pub repeat: bool,
    /// The key on the same key cap without Shift, when Shift made it another
    /// symbol (`|` typed as Shift+`\` on a US keyboard). Qt's
    /// `QXkbCommon::possibleKeys` offers the shortcut map both, so a menu's
    /// `Ctrl+Shift+\` fires on that key press as well as a `Ctrl+Shift+|`.
    pub base_key: Option<i32>,
}

impl KeyEvent {
    /// `key` going down.
    pub fn press(combo: Combo) -> Self {
        Self {
            key: combo.key,
            mods: combo.mods,
            pressed: true,
            repeat: false,
            base_key: None,
        }
    }

    /// `key` coming up.
    pub fn release(combo: Combo) -> Self {
        Self {
            key: combo.key,
            mods: combo.mods,
            pressed: false,
            repeat: false,
            base_key: None,
        }
    }

    /// The key and its modifiers.
    pub fn combo(self) -> Combo {
        Combo::new(self.mods, self.key)
    }
}

/// Where the keyboard is when a key arrives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Situation {
    /// Which windows are active.
    pub context: Context,
    /// Where the focus is.
    pub focus: Focus,
    /// The rundown is split in two panes (the double tap is on).
    pub split_view: bool,
    /// The time now, in milliseconds.
    pub now_ms: u64,
}

/// What a key press or release comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Run this. `mods` are the modifiers held at that moment, which the
    /// preview redirect reads (`shouldPreviewRedirect`).
    Run {
        /// What to run.
        action: Action,
        /// The modifiers held.
        mods: Mods,
    },
    /// The preview modifier went down or up (`setPreviewModifierHeld`).
    PreviewModifierHeld(bool),
    /// A release hotkey was armed, moved or let go: redraw the hint.
    ReleaseHintChanged,
    /// A status bar message, for this many milliseconds.
    Status(&'static str, u64),
    /// Split view: move the selection to the other pane.
    SwitchPane,
    /// Not taken by any shortcut: the focused widget gets the key (and its
    /// handler in [`contexts`] decides).
    ToWidget(Combo),
}

/// The client's keyboard: the hotkeys as loaded, the shortcut map and the
/// state held between keys.
#[derive(Clone, Debug)]
pub struct Keyboard {
    loaded: LoadedHotkeys,
    map: ShortcutMap,
    arming: Arming,
    double_tap: DoubleTap,
    /// The menus' own keys, kept to rebuild the map on reload.
    menu_entries: Vec<Entry>,
}

impl Keyboard {
    /// The keyboard with the hotkeys in `config` and the menus' shortcuts.
    pub fn new(config: &Config, menus: &[Menu]) -> Self {
        let mut keyboard = Self {
            loaded: LoadedHotkeys::default(),
            map: ShortcutMap::default(),
            arming: Arming::default(),
            double_tap: DoubleTap::default(),
            menu_entries: menu_entries(menus),
        };
        keyboard.reload(config);
        keyboard
    }

    /// `loadHotkeys()`: again after Settings changed a hotkey. A held release
    /// hotkey is dropped.
    pub fn reload(&mut self, config: &Config) {
        self.loaded = hotkeys::load(config);
        self.arming.reset();
        let mut entries = fixed_entries(self.loaded.panic_enabled);
        entries.extend(self.menu_entries.iter().cloned());
        for (action, sequences) in &self.loaded.shortcuts {
            for sequence in sequences {
                entries.push(Entry {
                    sequence: sequence.clone(),
                    action: *action,
                    scope: scope_of(*action),
                    enabled: true,
                });
            }
        }
        self.map = ShortcutMap::new(entries);
    }

    /// The hotkeys as loaded.
    pub fn loaded(&self) -> &LoadedHotkeys {
        &self.loaded
    }

    /// The shortcut map.
    pub fn map(&self) -> &ShortcutMap {
        &self.map
    }

    /// The shortcuts that are Alt and one printable key (enabled ones, by
    /// the key in upper case), with whether each is an `ApplicationShortcut`.
    /// They share Qt's shortcut map with the `&` mnemonics, so a mnemonic on
    /// the same key makes both ambiguous (see `caspar_common::mnemonic`).
    pub fn alt_letters(&self) -> Vec<(char, bool)> {
        self.map
            .entries()
            .iter()
            .filter(|e| e.enabled && e.scope != Scope::RundownSearch)
            .filter_map(|e| match e.sequence.keys.as_slice() {
                [Combo { key, mods }] if *mods == Mods::ALT && (0x20..0x7f).contains(key) => {
                    let c = char::from(u8::try_from(*key).ok()?);
                    Some((c.to_ascii_uppercase(), e.scope == Scope::Application))
                }
                _ => None,
            })
            .collect()
    }

    /// The release hotkeys being held.
    pub fn arming(&self) -> &Arming {
        &self.arming
    }

    /// The release hotkey held, by its action, for the hint.
    pub fn armed_action(&self) -> Option<Action> {
        self.loaded
            .release_actions
            .get(usize::try_from(self.arming.armed_action()).ok()?)
            .copied()
    }

    /// `updateReleaseHint`: the banner while a release hotkey is held, or
    /// `None` when nothing is held. `items` are the labels (name when the
    /// label is empty) of the rows selected in the rundown being shown;
    /// `held` is the keyboard's modifiers now (`queryKeyboardModifiers`).
    pub fn release_hint(
        &self,
        items: &[String],
        preview_mode: bool,
        held: Mods,
    ) -> Option<ReleaseHint> {
        if !self.arming.is_armed() {
            return None;
        }
        let id = usize::try_from(self.arming.armed_action()).ok();
        let name = id
            .and_then(|id| self.loaded.release_actions.get(id))
            .and_then(|&action| match action {
                Action::Command(command) => self.loaded.menu_text(command),
                _ => None,
            })
            // `action->text().section('\t', 0, 0)`.
            .map_or("Hotkey", |text| text.split('\t').next().unwrap_or(""));
        let key_name = id
            .and_then(|id| self.loaded.release_key_names.get(id))
            .map_or("", String::as_str);
        let modifier = self.loaded.preview_modifier;
        let preview = modifier.redirects(preview_mode, held);
        Some(ReleaseHint {
            text: release_hint(name, items, preview, key_name, modifier.name()),
            preview,
        })
    }

    /// Switch a shortcut's action on or off (`QAction::setEnabled`): Undo with
    /// nothing to undo, Insert Repository Changes with none waiting.
    pub fn set_enabled(&mut self, action: Action, enabled: bool) {
        let entries: Vec<Entry> = self
            .map
            .entries()
            .iter()
            .cloned()
            .map(|mut e| {
                if e.action == action {
                    e.enabled = enabled;
                }
                e
            })
            .collect();
        for e in &mut self.menu_entries {
            if e.action == action {
                e.enabled = enabled;
            }
        }
        self.map = ShortcutMap::new(entries);
    }

    /// The main window lost the keyboard (`WindowDeactivate`): a held release
    /// hotkey fires nothing, and the preview modifier is no longer held.
    pub fn focus_lost(&mut self) -> Vec<Effect> {
        let mut out = Vec::new();
        if self.arming.is_armed() {
            self.arming.reset();
            out.push(Effect::ReleaseHintChanged);
        }
        out.push(Effect::PreviewModifierHeld(false));
        out
    }

    /// One key event, through everything Qt runs it through.
    pub fn key(&mut self, event: KeyEvent, at: Situation) -> Vec<Effect> {
        let mut out = Vec::new();
        let combo = event.combo();
        let release_here = self.loaded.on_release && at.context.main_window_active;

        if event.pressed {
            // ShortcutOverride: the focused field first; while a release hotkey
            // is held, its Esc and its own key belong to the main window.
            let held_key = release_here
                && self.arming.is_armed()
                && (event.key == key::ESCAPE || event.key == self.arming.armed_key());
            let field_takes = field::claims(at.focus, combo);
            if !held_key && !field_takes {
                let mut outcome = self.map.press(combo, at.context);
                if let (map::Outcome::NotShortcut, Some(base)) = (&outcome, event.base_key) {
                    outcome = self.map.press(Combo::new(event.mods, base), at.context);
                }
                match outcome {
                    map::Outcome::Fired(action) => {
                        out.push(Effect::Run {
                            action,
                            mods: event.mods,
                        });
                        return out;
                    }
                    map::Outcome::Eaten => return out,
                    map::Outcome::NotShortcut => {}
                }
            }

            // MainWindow::eventFilter: release hotkeys, then the preview modifier.
            if release_here && self.release_press(event, field_takes, &mut out) {
                return out;
            }
            self.track_preview_modifier(event, &mut out);

            // RundownWidget::eventFilter: the double tap.
            if at.split_view && self.double_tap.press(event.key, at.now_ms) {
                out.push(Effect::SwitchPane);
                return out;
            }
            out.push(Effect::ToWidget(combo));
            return out;
        }

        if release_here {
            match self.arming.release(event.key, event.repeat) {
                (ReleaseOutcome::Fired, id) => {
                    out.push(Effect::ReleaseHintChanged);
                    if let Some(&action) = self.loaded.release_actions.get(id as usize) {
                        // Run now, while the keys are as they are: the preview
                        // redirect reads the modifier held at this moment.
                        out.push(Effect::Run {
                            action,
                            mods: event.mods,
                        });
                    }
                    return out;
                }
                (ReleaseOutcome::Swallowed, _) => return out,
                _ => {
                    if self.arming.is_armed() && release::is_modifier_key(event.key) {
                        out.push(Effect::ReleaseHintChanged);
                    }
                }
            }
        }
        self.track_preview_modifier(event, &mut out);
        out
    }

    /// `handleReleaseHotkey` for a press; true when it took the key.
    fn release_press(&mut self, event: KeyEvent, field_takes: bool, out: &mut Vec<Effect>) -> bool {
        let mut binding = release::match_binding(
            &self.loaded.release_bindings,
            event.key,
            event.mods.0 as u32,
        );
        // A field that takes the key keeps it, as it would from a shortcut.
        if binding >= 0 && !event.repeat && !self.arming.is_armed() && field_takes {
            binding = -1;
        }
        match self.arming.press(event.key, event.repeat, binding) {
            ReleaseOutcome::Armed => {
                out.push(Effect::ReleaseHintChanged);
                true
            }
            ReleaseOutcome::Swallowed => true,
            ReleaseOutcome::Cancelled => {
                out.push(Effect::ReleaseHintChanged);
                out.push(Effect::Status("Hotkey cancelled: nothing was sent", 2000));
                true
            }
            _ => {
                // The preview modifier, or an arrow moving the selection, while
                // holding: the hint and the outlines follow.
                if self.arming.is_armed() {
                    out.push(Effect::ReleaseHintChanged);
                }
                false
            }
        }
    }

    fn track_preview_modifier(&self, event: KeyEvent, out: &mut Vec<Effect>) {
        if event.repeat {
            return;
        }
        // Only Shift, Ctrl and Alt are looked at, and only the one configured.
        if matches!(event.key, key::SHIFT | key::CONTROL | key::ALT)
            && self.loaded.preview_modifier.key() == Some(event.key)
        {
            out.push(Effect::PreviewModifierHeld(event.pressed));
        }
    }
}

/// The banner `updateReleaseHint` shows over the bottom of the window while
/// a release hotkey is held.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseHint {
    /// The banner's text.
    pub text: String,
    /// Green and "to PREVIEW" when true, red and "to PROGRAM" otherwise.
    pub preview: bool,
}

impl ReleaseHint {
    /// The label's background: `rgba(40, 140, 60, 230)` for preview,
    /// `rgba(190, 50, 40, 230)` for program (straight alpha, as Qt's).
    pub fn background(&self) -> [u8; 4] {
        if self.preview {
            [40, 140, 60, 230]
        } else {
            [190, 50, 40, 230]
        }
    }

    /// The 3 px outline over each row that will fire: `rgb(60, 190, 90)` or
    /// `rgb(230, 70, 55)`.
    pub fn outline(&self) -> [u8; 3] {
        if self.preview {
            [60, 190, 90]
        } else {
            [230, 70, 55]
        }
    }
}

/// The text of `updateReleaseHint`'s banner. `modifier` is the
/// `PreviewModifier` setting as stored ("Shift", "Ctrl", "Alt", or anything
/// else for none).
pub fn release_hint(
    name: &str,
    items: &[String],
    preview: bool,
    key_name: &str,
    modifier: &str,
) -> String {
    let what = match items {
        [] => name.to_string(),
        [one] => format!("{name} '{one}'"),
        [first, rest @ ..] => format!("{name} '{first}' and {} more", rest.len()),
    };
    let mut text = format!(
        "{what} {} - let go of {key_name} to send, Esc cancels",
        if preview { "to PREVIEW" } else { "to PROGRAM" }
    );
    if !preview && matches!(modifier, "Shift" | "Ctrl" | "Alt") {
        text += &format!(", hold {modifier} for preview");
    }
    text
}

fn scope_of(action: Action) -> Scope {
    match action {
        Action::Command(
            Command::TogglePreviewMode | Command::ToggleAutostepMode | Command::PanicClearAll,
        )
        | Action::NextRundownTab
        | Action::PreviousRundownTab => Scope::Application,
        Action::HideSearch => Scope::RundownSearch,
        _ => Scope::Window,
    }
}

fn fixed_entries(panic_enabled: bool) -> Vec<Entry> {
    FIXED
        .iter()
        .map(|&(keys, action, scope)| Entry {
            sequence: KeySequence::from_portable(keys),
            action,
            scope,
            enabled: action != Action::Command(Command::PanicClearAll) || panic_enabled,
        })
        .collect()
}

/// The menus' fixed shortcuts (`setupMenu`), enabled as the entries are.
fn menu_entries(menus: &[Menu]) -> Vec<Entry> {
    fn walk(entries: &[MenuEntry], out: &mut Vec<Entry>) {
        for entry in entries {
            match entry {
                MenuEntry::Action {
                    shortcut: Some(s),
                    command,
                    enabled,
                    ..
                } => out.push(Entry {
                    sequence: KeySequence::from_portable(s),
                    action: Action::Command(*command),
                    scope: Scope::Window,
                    enabled: *enabled,
                }),
                MenuEntry::Submenu { entries, .. } => walk(entries, out),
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

/// egui's input for one frame as Qt key events. egui reports modifier keys
/// only as a change of state, so a change between events becomes a press or
/// release of that modifier key, before the event that shows it.
pub fn key_events(events: &[egui::Event], last: &mut egui::Modifiers) -> Vec<KeyEvent> {
    let mut out = Vec::new();
    for event in events {
        let egui::Event::Key {
            key: k,
            physical_key,
            pressed,
            repeat,
            modifiers,
        } = event
        else {
            continue;
        };
        modifier_changes(last, *modifiers, &mut out);
        // Modifier keys themselves were just handled from the state change.
        if matches!(
            k,
            egui::Key::ShiftLeft
                | egui::Key::ShiftRight
                | egui::Key::ControlLeft
                | egui::Key::ControlRight
                | egui::Key::AltLeft
                | egui::Key::AltRight
                | egui::Key::SuperLeft
                | egui::Key::SuperRight
        ) {
            continue;
        }
        if let Some(code) = egui_input::qt_key_with(*k, *modifiers) {
            let base_key = physical_key
                .filter(|p| modifiers.shift && p != k)
                .and_then(|p| egui_input::qt_key_with(p, *modifiers))
                .filter(|&b| b != code);
            out.push(KeyEvent {
                key: code,
                mods: egui_input::mods(*modifiers),
                pressed: *pressed,
                repeat: *repeat,
                base_key,
            });
        }
    }
    out
}

/// Presses and releases of the modifier keys between two modifier states.
pub fn modifier_changes(last: &mut egui::Modifiers, now: egui::Modifiers, out: &mut Vec<KeyEvent>) {
    let before = egui_input::mods(*last);
    let after = egui_input::mods(now);
    for (flag, code) in [
        (Mods::SHIFT, key::SHIFT),
        (Mods::CTRL, key::CONTROL),
        (Mods::ALT, key::ALT),
        (Mods::META, key::META),
    ] {
        let (was, is) = (before.contains(flag), after.contains(flag));
        if was != is {
            out.push(KeyEvent {
                key: code,
                mods: after,
                pressed: is,
                repeat: false,
                base_key: None,
            });
        }
    }
    *last = now;
}

/// One line of the shortcut table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Where the key works.
    pub context: &'static str,
    /// The keys.
    pub keys: String,
    /// What they do.
    pub does: String,
    /// The C++ it comes from.
    pub source: &'static str,
}

/// Every shortcut of the client, with the hotkeys as `config` has them.
pub fn table(config: &Config, menus: &[Menu]) -> Vec<Row> {
    let loaded = hotkeys::load(config);
    let mut rows = Vec::new();
    let mut push = |context, keys: &str, does: &str, source| {
        rows.push(Row {
            context,
            keys: keys.to_string(),
            does: does.to_string(),
            source,
        });
    };

    fn walk(menu: &str, entries: &[MenuEntry], out: &mut Vec<(String, &'static str, bool)>) {
        for entry in entries {
            match entry {
                MenuEntry::Action {
                    shortcut: Some(s),
                    label,
                    enabled,
                    ..
                } => {
                    out.push((format!("{menu} > {label}"), s, *enabled));
                }
                MenuEntry::Submenu { label, entries } => {
                    walk(&format!("{menu} > {label}"), entries, out)
                }
                _ => {}
            }
        }
    }
    let mut menu_rows = Vec::new();
    for menu in menus {
        walk(menu.title, &menu.entries, &mut menu_rows);
    }
    for (what, keys, enabled) in &menu_rows {
        let what = if *enabled {
            what.clone()
        } else {
            format!("{what} (when enabled)")
        };
        push(
            "Main window",
            keys,
            &what,
            "Widgets/MainWindow.cpp setupMenu",
        );
    }

    let source = "Widgets/MainWindow.cpp loadHotkeys";
    for r in &hotkeys::ROWS {
        let primary = config.get(&format!("Hotkey{}", r.config_suffix));
        let alt = config.get(&format!("Hotkey{}Alt", r.config_suffix));
        let mut keys: Vec<&str> = [primary, alt]
            .into_iter()
            .filter(|k| !k.is_empty())
            .collect();
        if keys.is_empty() {
            keys.push("(none)");
        }
        let (context, what) = match r.action {
            Action::Command(Command::TogglePreviewMode | Command::ToggleAutostepMode) => {
                ("Any window", r.display_name.to_string())
            }
            Action::AssignBank(n) => (
                "Main window",
                format!("Assign the selection to trigger bank {n}"),
            ),
            _ => {
                let mut what = format!("Playout > {}", r.display_name);
                if loaded.preview_modifier != hotkeys::PreviewModifier::None {
                    what.push_str(&format!(
                        "; with {} held, to the preview channel",
                        loaded.preview_modifier.prefix().trim_end_matches('+')
                    ));
                }
                if loaded.on_release {
                    what.push_str("; fires when let go, Esc while holding cancels");
                }
                ("Main window", what)
            }
        };
        push(context, &keys.join(", "), &what, source);
    }

    let panic = if loaded.panic_enabled {
        "Clear every output (panic), twice within the set time"
    } else {
        "Panic clear, when switched on in Settings > Hotkeys (off)"
    };
    push(
        "Any window",
        "Esc, Esc",
        panic,
        "Widgets/MainWindow.cpp panicClearAll",
    );
    if loaded.on_release {
        push(
            "Main window",
            "Esc",
            "While a playout hotkey is held: cancel it",
            "Common/HotkeyRelease.h",
        );
    }
    push(
        "Any window",
        "Ctrl+]",
        "Next rundown tab in the focused pane",
        "Widgets/Rundown/RundownWidget.cpp",
    );
    push(
        "Any window",
        "Ctrl+[",
        "Previous rundown tab in the focused pane",
        "Widgets/Rundown/RundownWidget.cpp",
    );
    push(
        "Main window",
        "Ctrl+F",
        "Search the rundown",
        "Widgets/Rundown/RundownWidget.cpp",
    );
    push(
        "Rundown search",
        "Esc",
        "Back to the rundown",
        "Widgets/Rundown/RundownWidget.cpp",
    );
    push(
        "Rundown search",
        "Return",
        "Next match",
        "Widgets/Rundown/RundownWidget.cpp",
    );
    push(
        "Split view",
        "Left, Left / Right, Right",
        "Within 400 ms: move to the other pane",
        "Widgets/Rundown/RundownWidget.cpp eventFilter",
    );

    let tree = "Widgets/Rundown/RundownTreeBaseWidget.cpp keyPressEvent";
    for (keys, what) in [
        ("Del", "Remove the selected items"),
        ("Ctrl+X", "Cut"),
        ("Ctrl+C", "Copy (also in a repository rundown)"),
        ("Ctrl+V", "Paste (moves after a cut)"),
        ("Ctrl+Shift+V", "Paste as linked clones"),
        ("Ctrl+D", "Disable / enable the selected items"),
        ("Ctrl+Shift+D", "Duplicate"),
        ("Ctrl+G", "Group"),
        ("Ctrl+U", "Ungroup"),
        ("Ctrl+Up / Ctrl+Down", "Move up / down (keypad arrows too)"),
        ("Ctrl+Left / Ctrl+Right", "Move out of / into a group"),
        ("Left / Right", "Collapse / expand the group"),
        ("Ins", "Repository rundown: apply the repository's changes"),
    ] {
        push("Rundown", keys, what, tree);
    }

    let table_src = "Widgets/Inspector/Inspector{Template,HttpGet,HttpPost}Widget.cpp eventFilter";
    for (keys, what) in [
        ("Return / Enter", "Add a row"),
        ("Shift+Return", "Edit the row"),
        ("Del", "Remove the row"),
        ("Ctrl+D", "Duplicate the row"),
        ("Ctrl+C / Ctrl+V", "Copy / paste the row"),
    ] {
        push("Inspector data table", keys, what, table_src);
    }
    push(
        "Inspector field",
        "Ctrl+Z / Ctrl+Y",
        "Record the edit in progress, then undo / redo",
        "Widgets/InspectorUndo.cpp",
    );
    push(
        "Library presets",
        "Del",
        "Delete the selected presets",
        "Widgets/Library/PresetTreeBaseWidget.cpp",
    );
    push(
        "Simple Mode",
        "Arrows",
        "Move the cursor across the buttons",
        "Widgets/SimpleModeWidget.cpp",
    );
    push(
        "Key / value dialog",
        "Enter (keypad)",
        "OK (Return is a new line)",
        "Widgets/Inspector/KeyValueDialog.cpp",
    );
    push(
        "Open from repository",
        "Return / Enter",
        "Open the selected rundown",
        "Widgets/Rundown/OpenRundownFromUrlDialog.cpp",
    );
    push(
        "Server / OSC output name",
        ", and :",
        "Not typed (they separate stored names)",
        "Widgets/DeviceDialog.cpp, OscOutputDialog.cpp",
    );
    rows
}

/// [`table`] as the Markdown of `SHORTCUTS.md`.
pub fn table_markdown(rows: &[Row]) -> String {
    let mut s = String::from(
        "# Keyboard shortcuts\n\n\
         Generated from `caspar-ui/src/shortcuts.rs` with the default hotkeys\n\
         (`cargo test -p caspar-ui shortcuts_md` checks it; set\n\
         `UPDATE_SHORTCUTS_MD=1` to rewrite it). Ctrl is Command on macOS.\n\
         The playout keys, banks and toggles are set in Settings > Hotkeys.\n\n\
         | Where | Keys | Does | From |\n|---|---|---|---|\n",
    );
    for r in rows {
        let esc = |t: &str| t.replace('|', "\\|");
        s.push_str(&format!(
            "| {} | {} | {} | `{}` |\n",
            r.context,
            esc(&r.keys),
            esc(&r.does),
            r.source
        ));
    }
    s
}

/// The keys of the application's own shortcuts (`Qt::ApplicationShortcut`),
/// shared with the dialog windows (`caspar_common::os_window`): a modeless
/// dialog window with the keyboard leaves these for the shortcut map and
/// keeps every other key itself.
#[derive(Clone, Default)]
pub struct ApplicationKeys {
    combos: std::sync::Arc<std::sync::Mutex<Vec<Combo>>>,
    installed: bool,
}

impl ApplicationKeys {
    /// Brings the shared keys up to date with `map` (enabled application
    /// shortcuts of one key) and hands them to the dialog windows once.
    /// Allocates only when they change.
    pub fn sync(&mut self, ctx: &egui::Context, map: &ShortcutMap) {
        let live = || {
            map.entries()
                .iter()
                .filter(|e| e.scope == Scope::Application && e.enabled)
                .filter_map(|e| match e.sequence.keys.as_slice() {
                    [one] => Some(*one),
                    _ => None,
                })
        };
        if let Ok(mut combos) = self.combos.lock() {
            if !combos.iter().copied().eq(live()) {
                combos.clear();
                combos.extend(live());
            }
        }
        if !self.installed {
            self.installed = true;
            let combos = self.combos.clone();
            caspar_common::os_window::set_application_keys(
                ctx,
                caspar_common::os_window::ApplicationKeys(std::sync::Arc::new(
                    move |event: &egui::Event| application_key(&combos, event),
                )),
            );
        }
    }
}

/// Whether `event` presses one of `combos`, or releases its key.
fn application_key(combos: &std::sync::Mutex<Vec<Combo>>, event: &egui::Event) -> bool {
    let egui::Event::Key { pressed, .. } = event else {
        return false;
    };
    let mut held = egui::Modifiers::default();
    let Some(own) = key_events(std::slice::from_ref(event), &mut held).pop() else {
        return false;
    };
    combos.lock().is_ok_and(|combos| {
        combos
            .iter()
            .any(|c| c.key == own.key && (!pressed || c.mods == own.mods))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::menu_bar;

    fn config() -> Config {
        let mut c = Config::new();
        hotkeys::restore_defaults(&mut c);
        c
    }

    fn press(k: &mut Keyboard, text: &str, at: Situation) -> Vec<Effect> {
        k.key(
            KeyEvent::press(KeySequence::from_portable(text).keys[0]),
            at,
        )
    }

    fn release(k: &mut Keyboard, text: &str, at: Situation) -> Vec<Effect> {
        k.key(
            KeyEvent::release(KeySequence::from_portable(text).keys[0]),
            at,
        )
    }

    fn run(action: Action, mods: Mods) -> Effect {
        Effect::Run { action, mods }
    }

    const PLAY: Action = Action::Command(Command::Play);

    #[test]
    fn the_defaults_fire_on_the_press() {
        let mut k = Keyboard::new(&config(), &menu_bar());
        let at = Situation::default();
        assert_eq!(press(&mut k, "F2", at), [run(PLAY, Mods::NONE)]);
        assert_eq!(press(&mut k, "Shift+F2", at), [run(PLAY, Mods::SHIFT)]);
        assert_eq!(
            press(&mut k, "Ctrl+2", at),
            [run(Action::AssignBank(2), Mods::CTRL)]
        );
        assert_eq!(
            press(&mut k, "Ctrl+S", at),
            [run(Action::Command(Command::Save), Mods::CTRL)]
        );
        // View Help is disabled: Ctrl+H goes on to the widget.
        assert_eq!(
            press(&mut k, "Ctrl+H", at),
            [Effect::ToWidget(Combo::new(Mods::CTRL, 0x48))]
        );
    }

    // difference: ui/text-fields-treated-one-line-fields
    #[test]
    fn a_field_keeps_its_typing_but_not_the_playout_keys() {
        let mut k = Keyboard::new(&config(), &menu_bar());
        let at = Situation {
            focus: Focus::LineEdit,
            ..Default::default()
        };
        assert_eq!(
            press(&mut k, "Shift+C", at),
            [Effect::ToWidget(Combo::new(Mods::SHIFT, key::C))]
        );
        assert_eq!(press(&mut k, "F2", at), [run(PLAY, Mods::NONE)]);
        let tree = Situation::default();
        assert_eq!(
            press(&mut k, "Shift+C", tree),
            [run(
                Action::Command(Command::CopyItemProperties),
                Mods::SHIFT
            )]
        );
    }

    #[test]
    fn dialogs_get_only_the_application_shortcuts() {
        let mut k = Keyboard::new(&config(), &menu_bar());
        let dialog = Situation {
            context: Context {
                main_window_active: false,
                application_active: true,
                search_visible: false,
            },
            ..Default::default()
        };
        assert_eq!(
            press(&mut k, "F2", dialog),
            [Effect::ToWidget(Combo::plain(key::F2))]
        );
        assert_eq!(
            press(&mut k, "Ctrl+P", dialog),
            [run(Action::Command(Command::TogglePreviewMode), Mods::CTRL)]
        );
    }

    // difference: ui/key-bound-twice-two-hotkeys-or
    #[test]
    fn a_key_bound_twice_does_nothing() {
        let mut c = config();
        c.set("HotkeyPlayAlt", "F1");
        let mut k = Keyboard::new(&c, &menu_bar());
        assert!(press(&mut k, "F1", Situation::default()).is_empty());
        assert!(!k.map().conflicts(Context::default()).is_empty());
    }

    // difference: ui/panic-double-esc-esc-does-nothing
    #[test]
    fn panic_and_search_both_on_esc_are_ambiguous() {
        let mut c = config();
        c.set("PanicDoubleEsc", "true");
        let mut k = Keyboard::new(&c, &menu_bar());
        let panic = Action::Command(Command::PanicClearAll);
        assert_eq!(
            press(&mut k, "Esc", Situation::default()),
            [run(panic, Mods::NONE)]
        );
        let searching = Situation {
            context: Context {
                search_visible: true,
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(press(&mut k, "Esc", searching).is_empty());
    }

    #[test]
    fn a_modal_box_stops_the_panic_esc() {
        // Qt 6.4: with a modal QMessageBox open, the ApplicationShortcut panic
        // Esc does not fire; the box takes Esc. The window passes both
        // contexts as inactive while `dialog::modal_box_open` is true.
        let mut c = config();
        c.set("PanicDoubleEsc", "true");
        let mut k = Keyboard::new(&c, &menu_bar());
        let blocked = Situation {
            context: Context {
                main_window_active: false,
                application_active: false,
                ..Default::default()
            },
            ..Default::default()
        };
        let panic = run(Action::Command(Command::PanicClearAll), Mods::NONE);
        for _ in 0..2 {
            let effects = press(&mut k, "Esc", blocked);
            assert!(!effects.contains(&panic), "{effects:?}");
            assert!(
                matches!(effects.as_slice(), [Effect::ToWidget(_)]),
                "Esc goes on to the box: {effects:?}"
            );
        }
    }

    #[test]
    fn on_release_a_held_key_fires_when_let_go() {
        let mut c = config();
        c.set("HotkeyOnRelease", "true");
        c.set("PanicDoubleEsc", "true");
        let mut k = Keyboard::new(&c, &menu_bar());
        let at = Situation::default();
        assert_eq!(press(&mut k, "F2", at), [Effect::ReleaseHintChanged]);
        assert_eq!(k.armed_action(), Some(PLAY));
        // Shift goes down while holding: the preview modifier, and the hint.
        assert_eq!(
            k.key(KeyEvent::press(Combo::new(Mods::SHIFT, key::SHIFT)), at),
            [
                Effect::ReleaseHintChanged,
                Effect::PreviewModifierHeld(true),
                Effect::ToWidget(Combo::new(Mods::SHIFT, key::SHIFT))
            ]
        );
        assert_eq!(
            k.key(KeyEvent::release(Combo::new(Mods::SHIFT, key::F2)), at),
            [Effect::ReleaseHintChanged, run(PLAY, Mods::SHIFT)]
        );

        // Esc while holding cancels, and is not the panic's first press.
        press(&mut k, "F1", at);
        assert_eq!(
            press(&mut k, "Esc", at),
            [
                Effect::ReleaseHintChanged,
                Effect::Status("Hotkey cancelled: nothing was sent", 2000)
            ]
        );
        assert!(release(&mut k, "F1", at).is_empty());
        // Nothing held: Esc is the panic again.
        assert_eq!(
            press(&mut k, "Esc", at),
            [run(Action::Command(Command::PanicClearAll), Mods::NONE)]
        );
    }

    #[test]
    fn on_release_the_banner_says_what_fires_where() {
        let mut c = config();
        c.set("HotkeyOnRelease", "true");
        let mut k = Keyboard::new(&c, &menu_bar());
        let at = Situation::default();
        assert_eq!(k.release_hint(&[], false, Mods::NONE), None);
        press(&mut k, "F2", at);
        let hint = k.release_hint(&[], false, Mods::NONE).unwrap();
        assert_eq!(
            hint.text,
            "Play to PROGRAM - let go of F2 to send, Esc cancels, hold Shift for preview"
        );
        assert_eq!(hint.background(), [190, 50, 40, 230]);
        assert_eq!(hint.outline(), [230, 70, 55]);
        let items = ["Intro".to_string()];
        let hint = k.release_hint(&items, false, Mods::SHIFT).unwrap();
        assert_eq!(
            hint.text,
            "Play 'Intro' to PREVIEW - let go of F2 to send, Esc cancels"
        );
        assert!(hint.preview);
        assert_eq!(hint.background(), [40, 140, 60, 230]);
        // Preview mode on: preview without the modifier.
        assert!(k.release_hint(&[], true, Mods::NONE).unwrap().preview);
        // The configured modifier only: Ctrl is not Shift.
        assert!(!k.release_hint(&[], false, Mods::CTRL).unwrap().preview);
    }

    #[test]
    fn the_release_banner_text_is_the_originals() {
        let items = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            release_hint("Stop", &items(&["A", "B", "C"]), false, "F1", "Ctrl"),
            "Stop 'A' and 2 more to PROGRAM - let go of F1 to send, Esc cancels, hold Ctrl for preview"
        );
        assert_eq!(
            release_hint("Stop", &[], false, "F1", "None"),
            "Stop to PROGRAM - let go of F1 to send, Esc cancels"
        );
        assert_eq!(
            release_hint("Hotkey", &items(&["A", "B"]), true, "", "Alt"),
            "Hotkey 'A' and 1 more to PREVIEW - let go of  to send, Esc cancels"
        );
    }

    #[test]
    fn on_release_a_field_that_takes_the_key_keeps_it() {
        let mut c = config();
        c.set("HotkeyOnRelease", "true");
        c.set("HotkeyPlay", "Space");
        let mut k = Keyboard::new(&c, &menu_bar());
        let typing = Situation {
            focus: Focus::LineEdit,
            ..Default::default()
        };
        assert_eq!(
            press(&mut k, "Space", typing),
            [Effect::ToWidget(Combo::plain(key::SPACE))]
        );
        assert_eq!(
            press(&mut k, "Space", Situation::default()),
            [Effect::ReleaseHintChanged]
        );
        assert_eq!(
            k.focus_lost(),
            [
                Effect::ReleaseHintChanged,
                Effect::PreviewModifierHeld(false)
            ]
        );
        assert!(release(&mut k, "Space", Situation::default()).is_empty());
    }

    // difference: ui/split-view-holding-left-or-right
    #[test]
    fn split_view_double_tap() {
        let mut k = Keyboard::new(&config(), &menu_bar());
        let at = |now_ms| Situation {
            split_view: true,
            now_ms,
            ..Default::default()
        };
        assert_eq!(
            press(&mut k, "Left", at(0)),
            [Effect::ToWidget(Combo::plain(key::LEFT))]
        );
        assert_eq!(press(&mut k, "Left", at(100)), [Effect::SwitchPane]);
    }

    // difference: ui/split-view-holding-left-or-right
    #[test]
    fn holding_left_in_split_view_switches_panes_over_and_over() {
        let mut k = Keyboard::new(&config(), &menu_bar());
        let at = |now_ms| Situation {
            split_view: true,
            now_ms,
            ..Default::default()
        };
        // Auto-repeat about every 33 ms: the double tap does not skip it, so
        // after the first press every repeat switches again.
        let held = |k: &mut Keyboard, now_ms| {
            k.key(
                KeyEvent {
                    repeat: now_ms > 0,
                    ..KeyEvent::press(KeySequence::from_portable("Left").keys[0])
                },
                at(now_ms),
            )
        };
        assert_eq!(held(&mut k, 0), [Effect::ToWidget(Combo::plain(key::LEFT))]);
        let switches = (1..=6)
            .filter(|n| held(&mut k, n * 33) == [Effect::SwitchPane])
            .count();
        assert!(switches >= 3, "{switches} of 6 repeats switched");
    }

    // difference: ui/no-keypad-flag-one-enter
    #[test]
    fn a_hotkey_stored_with_num_never_matches() {
        let mut c = config();
        c.set("HotkeyPlay", "Num+5");
        let mut k = Keyboard::new(&c, &menu_bar());
        assert_eq!(
            press(&mut k, "5", Situation::default()),
            [Effect::ToWidget(Combo::plain(0x35))]
        );
    }

    #[test]
    fn shifted_symbol_fires_the_shortcut_on_its_unshifted_key() {
        // Ctrl+Shift+\ on a US keyboard arrives as Ctrl+Shift+| (egui's
        // logical key), with the \ key cap as the physical key; Qt's
        // possibleKeys tries both, so View > Split Vertical fires.
        let mut k = Keyboard::new(&config(), &menu_bar());
        // As egui-winit reports Ctrl off macOS: ctrl and command both set.
        let held = egui::Modifiers::CTRL | egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        let mut last = held;
        let events = [egui::Event::Key {
            key: egui::Key::Pipe,
            physical_key: Some(egui::Key::Backslash),
            pressed: true,
            repeat: false,
            modifiers: held,
        }];
        let keys = key_events(&events, &mut last);
        assert_eq!(keys.len(), 1);
        assert_eq!(
            k.key(keys[0], Situation::default()),
            [Effect::Run {
                action: Action::Command(Command::SplitVertical),
                mods: Mods::CTRL | Mods::SHIFT,
            }]
        );
    }

    #[test]
    fn egui_modifier_changes_become_key_events() {
        let mut last = egui::Modifiers::NONE;
        let events = [egui::Event::Key {
            key: egui::Key::F2,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::SHIFT,
        }];
        let out = key_events(&events, &mut last);
        assert_eq!(
            out,
            [
                KeyEvent {
                    key: key::SHIFT,
                    mods: Mods::SHIFT,
                    pressed: true,
                    repeat: false,
                    base_key: None,
                },
                KeyEvent {
                    key: key::F2,
                    mods: Mods::SHIFT,
                    pressed: true,
                    repeat: false,
                    base_key: None,
                },
            ]
        );
    }

    #[test]
    fn shortcuts_md_is_current() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("SHORTCUTS.md");
        let wanted = table_markdown(&table(&config(), &menu_bar()));
        if std::env::var_os("UPDATE_SHORTCUTS_MD").is_some() {
            std::fs::write(&path, &wanted).unwrap();
        }
        let have = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            have == wanted,
            "SHORTCUTS.md is out of date: run with UPDATE_SHORTCUTS_MD=1"
        );
    }

    #[test]
    fn dialog_windows_leave_only_the_application_keys() {
        let config = crate::config::Config::default();
        let keyboard = Keyboard::new(&config, &crate::menu::menu_bar());
        let ctx = egui::Context::default();
        let mut keys = ApplicationKeys::default();
        keys.sync(&ctx, keyboard.map());
        let combos = keys.combos.clone();
        let press = |key, modifiers| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let esc = press(egui::Key::Escape, egui::Modifiers::NONE);
        let panic_on = keyboard.loaded().panic_enabled;
        assert_eq!(application_key(&combos, &esc), panic_on);
        // Ctrl+] cycles the rundown tabs from any window.
        let ctrl = egui::Modifiers::COMMAND;
        assert!(application_key(
            &combos,
            &press(egui::Key::CloseBracket, ctrl)
        ));
        // Window shortcuts and plain keys stay the dialog's.
        for key in [
            egui::Key::Delete,
            egui::Key::ArrowUp,
            egui::Key::F2,
            egui::Key::Home,
        ] {
            assert!(
                !application_key(&combos, &press(key, egui::Modifiers::NONE)),
                "{key:?}"
            );
        }
        assert!(!application_key(
            &combos,
            &press(egui::Key::ArrowLeft, ctrl)
        ));
    }
}
