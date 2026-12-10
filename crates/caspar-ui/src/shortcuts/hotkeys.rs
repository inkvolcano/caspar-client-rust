//! Settings > Hotkeys and `MainWindow::loadHotkeys()`: which keys the playout
//! commands, the trigger banks and the two toggles answer to, read from the
//! `Hotkey<Name>` / `Hotkey<Name>Alt` configuration rows.

use crate::config::Config;
use crate::menu::Command;

use super::keys::{Combo, KeySequence, Mods};
use super::Action;
use caspar_common::hotkey_release::Binding;

/// `TriggerBank::BANK_COUNT`.
pub const BANK_COUNT: u8 = 9;

/// One row of Settings > Hotkeys, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HotkeyRow {
    /// The row's label.
    pub display_name: &'static str,
    /// `Hotkey<suffix>` and `Hotkey<suffix>Alt`.
    pub config_suffix: &'static str,
    /// The key it has by default.
    pub default_key: &'static str,
    /// What it does.
    pub action: Action,
}

const fn row(
    display_name: &'static str,
    config_suffix: &'static str,
    default_key: &'static str,
    action: Action,
) -> HotkeyRow {
    HotkeyRow {
        display_name,
        config_suffix,
        default_key,
        action,
    }
}

/// The rows of `SettingsDialog`'s Hotkeys tab with the defaults of
/// `restoreDefaultHotkeysClicked` (and ChangeScripts 218-221, 229).
pub const ROWS: [HotkeyRow; 23] = [
    row("Stop", "Stop", "F1", Action::Command(Command::Stop)),
    row("Play", "Play", "F2", Action::Command(Command::Play)),
    row("Play Now", "PlayNow", "", Action::Command(Command::PlayNow)),
    row("Load", "Load", "F3", Action::Command(Command::Load)),
    row(
        "Pause / Resume",
        "PauseResume",
        "F4",
        Action::Command(Command::PauseResume),
    ),
    row("Next", "Next", "F5", Action::Command(Command::Next)),
    row("Update", "Update", "F6", Action::Command(Command::Update)),
    row("Invoke", "Invoke", "F7", Action::Command(Command::Invoke)),
    row(
        "Preview",
        "Preview",
        "F8",
        Action::Command(Command::Preview),
    ),
    row("Clear", "Clear", "F10", Action::Command(Command::Clear)),
    row(
        "Clear Video Layer",
        "ClearVideoLayer",
        "F11",
        Action::Command(Command::ClearVideoLayer),
    ),
    row(
        "Clear Channel",
        "ClearChannel",
        "F12",
        Action::Command(Command::ClearChannel),
    ),
    row("Trigger Bank 1", "Bank1", "Ctrl+1", Action::AssignBank(1)),
    row("Trigger Bank 2", "Bank2", "Ctrl+2", Action::AssignBank(2)),
    row("Trigger Bank 3", "Bank3", "Ctrl+3", Action::AssignBank(3)),
    row("Trigger Bank 4", "Bank4", "Ctrl+4", Action::AssignBank(4)),
    row("Trigger Bank 5", "Bank5", "Ctrl+5", Action::AssignBank(5)),
    row("Trigger Bank 6", "Bank6", "Ctrl+6", Action::AssignBank(6)),
    row("Trigger Bank 7", "Bank7", "Ctrl+7", Action::AssignBank(7)),
    row("Trigger Bank 8", "Bank8", "Ctrl+8", Action::AssignBank(8)),
    row("Trigger Bank 9", "Bank9", "Ctrl+9", Action::AssignBank(9)),
    row(
        "Toggle Preview Mode",
        "TogglePreview",
        "Ctrl+P",
        Action::Command(Command::TogglePreviewMode),
    ),
    row(
        "Toggle Autostep Mode",
        "ToggleAutostep",
        "Ctrl+Shift+N",
        Action::Command(Command::ToggleAutostepMode),
    ),
];

/// The playout rows `loadHotkeys` walks, in its order (Play Now third, as in
/// its mapping list; the Playout menu puts it last).
pub fn playout_rows() -> impl Iterator<Item = &'static HotkeyRow> {
    ROWS[..12].iter()
}

/// The values "Restore Defaults" writes, every row and its `Alt` partner, plus
/// the three switches on the tab.
pub fn restore_defaults(config: &mut Config) {
    for r in &ROWS {
        config.set(format!("Hotkey{}", r.config_suffix), r.default_key);
        config.set(format!("Hotkey{}Alt", r.config_suffix), "");
    }
    config.set("PreviewModifier", "Shift");
    config.set("PanicDoubleEsc", "false");
    config.set("HotkeyOnRelease", "false");
}

/// The rows a new database has (`Schema.sql` + the change scripts), for
/// [`Config::schema_defaults`] until `caspar-db` supplies the real ones.
pub fn schema_rows() -> Vec<(String, String)> {
    let mut rows = Vec::new();
    for r in &ROWS {
        rows.push((
            format!("Hotkey{}", r.config_suffix),
            r.default_key.to_string(),
        ));
        rows.push((format!("Hotkey{}Alt", r.config_suffix), String::new()));
    }
    rows.push(("PreviewModifier".into(), "Shift".into()));
    rows
}

/// `QKeySequenceEdit::keySequenceChanged` -> `updateConfiguration`: what the
/// settings tab stores for a recorded sequence.
pub fn store(config: &mut Config, config_key: &str, sequence: &KeySequence) {
    config.set(config_key, sequence.to_portable());
}

/// The preview modifier (Settings > Hotkeys, "Preview Modifier Key (hold)").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PreviewModifier {
    #[default]
    /// Shift.
    Shift,
    /// Ctrl.
    Ctrl,
    /// Alt.
    Alt,
    /// "None", or anything else stored: no modifier redirects.
    None,
}

impl PreviewModifier {
    /// From the stored setting.
    pub fn from_config(value: &str) -> Self {
        match value {
            "Shift" => Self::Shift,
            "Ctrl" => Self::Ctrl,
            "Alt" => Self::Alt,
            _ => Self::None,
        }
    }

    /// The setting's text as `updateReleaseHint` names it ("" for none).
    pub fn name(self) -> &'static str {
        match self {
            Self::Shift => "Shift",
            Self::Ctrl => "Ctrl",
            Self::Alt => "Alt",
            Self::None => "",
        }
    }

    /// The `modPrefix` `loadHotkeys` adds to register the held-modifier twin.
    pub fn prefix(self) -> &'static str {
        match self {
            Self::Shift => "Shift+",
            Self::Ctrl => "Ctrl+",
            Self::Alt => "Alt+",
            Self::None => "",
        }
    }

    /// The modifier flag.
    pub fn flag(self) -> Mods {
        match self {
            Self::Shift => Mods::SHIFT,
            Self::Ctrl => Mods::CTRL,
            Self::Alt => Mods::ALT,
            Self::None => Mods::NONE,
        }
    }

    /// The key that is the modifier (`eventFilter`'s `isConfiguredModifier`).
    pub fn key(self) -> Option<i32> {
        use super::keys::key;
        match self {
            Self::Shift => Some(key::SHIFT),
            Self::Ctrl => Some(key::CONTROL),
            Self::Alt => Some(key::ALT),
            Self::None => None,
        }
    }

    /// `RundownTreeWidget::shouldPreviewRedirect`, given the modifiers held
    /// when the command runs and whether preview mode is toggled on.
    pub fn redirects(self, preview_mode: bool, held: Mods) -> bool {
        preview_mode || (self != Self::None && held.contains(self.flag()))
    }
}

/// What `loadHotkeys` leaves behind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoadedHotkeys {
    /// The preview modifier.
    pub preview_modifier: PreviewModifier,
    /// The panic key is on.
    pub panic_enabled: bool,
    /// Hotkeys fire on release.
    pub on_release: bool,
    /// Shortcuts by action, in registration order, duplicates kept (Qt keeps
    /// them too, and a duplicate makes the key ambiguous).
    pub shortcuts: Vec<(Action, Vec<KeySequence>)>,
    /// On release: the actions by id, the key named for each in the hint, and
    /// the single keys that arm them.
    pub release_actions: Vec<Action>,
    /// The key named for each release action.
    pub release_key_names: Vec<String>,
    /// The keys that arm release actions.
    pub release_bindings: Vec<Binding>,
    /// The Playout menu's texts: "Play", "Play (Ctrl+P)", or on release
    /// "Play\tF2, Ctrl+P" (the tab puts the keys where a shortcut shows).
    pub menu_texts: Vec<(Command, String)>,
}

impl LoadedHotkeys {
    /// The Playout menu text for `command`.
    pub fn menu_text(&self, command: Command) -> Option<&str> {
        self.menu_texts
            .iter()
            .find(|(c, _)| *c == command)
            .map(|(_, t)| t.as_str())
    }

    /// The shortcuts registered for `action`.
    pub fn shortcuts_of(&self, action: Action) -> &[KeySequence] {
        self.shortcuts
            .iter()
            .find(|(a, _)| *a == action)
            .map_or(&[], |(_, s)| s.as_slice())
    }
}

/// `MainWindow::loadHotkeys()`.
pub fn load(config: &Config) -> LoadedHotkeys {
    let preview_modifier = PreviewModifier::from_config(config.get("PreviewModifier"));
    let mod_prefix = preview_modifier.prefix();
    let mut out = LoadedHotkeys {
        preview_modifier,
        panic_enabled: config.get("PanicDoubleEsc") == "true",
        on_release: config.get("HotkeyOnRelease") == "true",
        ..Default::default()
    };

    for r in playout_rows() {
        let Action::Command(command) = r.action else {
            continue;
        };
        let primary = config.get(&format!("Hotkey{}", r.config_suffix));
        let alt = config.get(&format!("Hotkey{}Alt", r.config_suffix));

        let mut shortcuts = Vec::new();
        if !primary.is_empty() {
            shortcuts.push(KeySequence::from_portable(primary));
            if !mod_prefix.is_empty() {
                shortcuts.push(KeySequence::from_portable(&format!(
                    "{mod_prefix}{primary}"
                )));
            }
        }
        if !alt.is_empty() {
            shortcuts.push(KeySequence::from_portable(alt));
            if !mod_prefix.is_empty() {
                shortcuts.push(KeySequence::from_portable(&format!("{mod_prefix}{alt}")));
            }
        }

        if out.on_release {
            let id = out.release_actions.len() as i32;
            out.release_actions.push(r.action);
            out.release_key_names
                .push(if primary.is_empty() { alt } else { primary }.to_string());
            for sequence in &shortcuts {
                // A chord ("Ctrl+K, P") has no single key to let go of.
                if sequence.count() != 1 {
                    continue;
                }
                let Combo { key, mods } = sequence.keys[0];
                out.release_bindings.push(Binding {
                    key,
                    modifiers: mods.0 as u32,
                    id,
                });
            }
            out.shortcuts.push((r.action, Vec::new()));

            // The menu still names the keys, in the place a shortcut is shown.
            let keys: Vec<&str> = [primary, alt]
                .into_iter()
                .filter(|k| !k.is_empty())
                .collect();
            let text = if keys.is_empty() {
                r.display_name.to_string()
            } else {
                format!("{}\t{}", r.display_name, keys.join(", "))
            };
            out.menu_texts.push((command, text));
            continue;
        }

        out.shortcuts.push((r.action, shortcuts));
        // Both shortcuts in the menu text when an alt is set.
        let text = if !primary.is_empty() && !alt.is_empty() {
            format!("{} ({})", r.display_name, alt)
        } else {
            r.display_name.to_string()
        };
        out.menu_texts.push((command, text));
    }

    // The banks and the two toggles: no preview twin.
    for r in &ROWS[12..] {
        let mut shortcuts = Vec::new();
        for name in [
            format!("Hotkey{}", r.config_suffix),
            format!("Hotkey{}Alt", r.config_suffix),
        ] {
            let value = config.get(&name);
            if !value.is_empty() {
                shortcuts.push(KeySequence::from_portable(value));
            }
        }
        out.shortcuts.push((r.action, shortcuts));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shortcuts::keys::key;

    fn defaults() -> Config {
        let mut c = Config::new();
        restore_defaults(&mut c);
        c
    }

    #[test]
    fn defaults_register_the_shift_twins() {
        let loaded = load(&defaults());
        let play = loaded.shortcuts_of(Action::Command(Command::Play));
        let texts: Vec<String> = play.iter().map(|s| s.to_portable()).collect();
        assert_eq!(texts, ["F2", "Shift+F2"]);
        assert!(loaded
            .shortcuts_of(Action::Command(Command::PlayNow))
            .is_empty());
        let bank = loaded.shortcuts_of(Action::AssignBank(3));
        assert_eq!(bank, [KeySequence::from_portable("Ctrl+3")]);
        assert_eq!(loaded.menu_text(Command::Play), Some("Play"));
    }

    #[test]
    fn an_alt_key_is_named_in_the_menu() {
        let mut c = defaults();
        c.set("HotkeyPlayAlt", "Ctrl+Space");
        c.set("PreviewModifier", "None");
        let loaded = load(&c);
        assert_eq!(loaded.menu_text(Command::Play), Some("Play (Ctrl+Space)"));
        let texts: Vec<String> = loaded
            .shortcuts_of(Action::Command(Command::Play))
            .iter()
            .map(|s| s.to_portable())
            .collect();
        assert_eq!(texts, ["F2", "Ctrl+Space"]);
    }

    #[test]
    fn on_release_the_actions_lose_their_shortcuts() {
        let mut c = defaults();
        c.set("HotkeyOnRelease", "true");
        c.set("HotkeyStopAlt", "Ctrl+K, S");
        let loaded = load(&c);
        assert!(loaded
            .shortcuts_of(Action::Command(Command::Play))
            .is_empty());
        assert_eq!(loaded.menu_text(Command::Stop), Some("Stop\tF1, Ctrl+K, S"));
        assert_eq!(loaded.menu_text(Command::PlayNow), Some("Play Now"));
        // Stop is id 0: F1 and Shift+F1; the chord and its twin have no single key.
        let stop: Vec<_> = loaded
            .release_bindings
            .iter()
            .filter(|b| b.id == 0)
            .collect();
        assert_eq!(stop.len(), 2);
        assert_eq!(
            (stop[1].key, stop[1].modifiers),
            (key::F1, Mods::SHIFT.0 as u32)
        );
        // The banks keep theirs.
        assert!(!loaded.shortcuts_of(Action::AssignBank(1)).is_empty());
        assert_eq!(loaded.release_key_names[2], "");
    }

    #[test]
    fn the_preview_redirect_reads_the_modifier_held() {
        let p = PreviewModifier::from_config("Ctrl");
        assert!(p.redirects(false, Mods::CTRL | Mods::SHIFT));
        assert!(!p.redirects(false, Mods::SHIFT));
        assert!(p.redirects(true, Mods::NONE));
        assert!(!PreviewModifier::from_config("").redirects(false, Mods::SHIFT));
    }
}
