//! `QShortcutMap`: which shortcut a key press is, as Qt decides it.
//!
//! What the client relies on, checked against Qt by `map.golden`:
//!   - only enabled shortcuts in a matching context take part; a disabled one
//!     is not there at all (its key reaches the focused widget);
//!   - a key that matches two shortcuts, or one action that lists it twice, is
//!     ambiguous: nothing fires and the key is still eaten (Esc with the panic
//!     clear on and the rundown search open does nothing);
//!   - a chord's first key is eaten while waiting; a key that does not go on
//!     with it ends the chord, is eaten too, and fires nothing;
//!   - a keypad key matches the plain key's shortcut when nothing is bound to
//!     the keypad key itself, and Shift+Backtab is tried as Shift+Tab;
//!   - bare modifier presses leave a chord waiting.

use super::keys::{key, Combo, KeySequence, Mods};
use super::Action;

/// `Qt::ShortcutContext`, as the client uses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// `Qt::WindowShortcut` on the main window (menus, banks, the rundown's
    /// Ctrl+F): only while the main window is the active window.
    Window,
    /// `Qt::ApplicationShortcut` (the toggles, tab cycling, the panic Esc):
    /// in every window of the client.
    Application,
    /// The rundown search box's Esc: a window shortcut that exists only while
    /// the search bar is shown.
    RundownSearch,
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// One registered shortcut.
pub struct Entry {
    /// Its keys.
    pub sequence: KeySequence,
    /// What it does.
    pub action: Action,
    /// Where it works.
    pub scope: Scope,
    /// Whether it is on.
    pub enabled: bool,
}

/// Where the keyboard is, for the contexts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    /// The main window is the active window (not a dialog, no menu open).
    pub main_window_active: bool,
    /// Any window of the client is active.
    pub application_active: bool,
    /// The rundown search bar is shown.
    pub search_visible: bool,
}

impl Default for Context {
    fn default() -> Self {
        Self {
            main_window_active: true,
            application_active: true,
            search_visible: false,
        }
    }
}

impl Context {
    fn admits(self, scope: Scope) -> bool {
        match scope {
            Scope::Window => self.main_window_active,
            Scope::Application => self.application_active,
            Scope::RundownSearch => self.main_window_active && self.search_visible,
        }
    }
}

/// What a key press did to the shortcut map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Not a shortcut: the key goes on to the focused widget.
    NotShortcut,
    /// Eaten, nothing fired (a chord waiting, a chord broken, an ambiguous key).
    Eaten,
    /// Eaten and this action fires.
    Fired(Action),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Match {
    None,
    Partial,
    Exact,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
/// The window's shortcuts and the chord being typed (`QShortcutMap`).
pub struct ShortcutMap {
    entries: Vec<Entry>,
    /// The keys of a chord typed so far.
    pending: Vec<Combo>,
}

impl ShortcutMap {
    /// A map of `entries`.
    pub fn new(entries: Vec<Entry>) -> Self {
        Self {
            entries,
            pending: Vec::new(),
        }
    }

    /// The shortcuts.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// A chord is waiting for its next key.
    pub fn is_waiting(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Drops a chord being typed.
    pub fn reset(&mut self) {
        self.pending.clear();
    }

    fn find(&self, typed: &[Combo], context: Context) -> (Match, Vec<&Entry>) {
        let mut best = Match::None;
        let mut identicals = Vec::new();
        for entry in &self.entries {
            if !entry.enabled || !context.admits(entry.scope) || entry.sequence.is_empty() {
                continue;
            }
            let keys = &entry.sequence.keys;
            if keys.len() < typed.len() || keys[..typed.len()] != *typed {
                continue;
            }
            let m = if keys.len() == typed.len() {
                Match::Exact
            } else {
                Match::Partial
            };
            if m > best {
                best = m;
                identicals.clear();
            }
            if m == best && m == Match::Exact {
                identicals.push(entry);
            }
        }
        (best, identicals)
    }

    /// `QShortcutMap::tryShortcut` for one key press.
    pub fn press(&mut self, combo: Combo, context: Context) -> Outcome {
        self.press_any(combo, &[], context)
    }

    /// [`press`](Self::press) where the keyboard layout gives the press more
    /// keys to try (`QKeyMapper::possibleKeys`, see
    /// [`super::egui_input::possible_keys`]): `combo` and each of `also` are
    /// tried, and the shortcuts that match exactly are pooled, as
    /// `QShortcutMap::find` pools its identicals over every candidate.
    pub fn press_any(&mut self, combo: Combo, also: &[Combo], context: Context) -> Outcome {
        if combo.key == key::UNKNOWN || combo.key == 0 {
            return Outcome::NotShortcut;
        }
        let was_waiting = self.is_waiting();
        // Modifiers on their own are never a shortcut, and keep a chord waiting.
        if (key::SHIFT..=key::SCROLL_LOCK).contains(&combo.key) {
            return if was_waiting {
                Outcome::Eaten
            } else {
                Outcome::NotShortcut
            };
        }

        let attempt = |pending: &[Combo], c: Combo| {
            let mut typed = pending.to_vec();
            typed.push(c);
            typed
        };
        let mut typed = attempt(&self.pending, combo);
        let (mut result, mut identicals) = self.find(&typed, context);
        for other in also {
            let other_typed = attempt(&self.pending, *other);
            let (r, found) = self.find(&other_typed, context);
            if r > result {
                result = r;
                identicals = found;
                typed = other_typed;
            } else if r == result && r == Match::Exact {
                for entry in found {
                    if !identicals.iter().any(|e| std::ptr::eq(*e, entry)) {
                        identicals.push(entry);
                    }
                }
            }
        }
        if result == Match::None && combo.mods.contains(Mods::KEYPAD) {
            typed = attempt(
                &self.pending,
                Combo::new(combo.mods.without(Mods::KEYPAD), combo.key),
            );
            (result, identicals) = self.find(&typed, context);
        }
        if result == Match::None && combo.mods.contains(Mods::SHIFT) && combo.key == key::BACKTAB {
            typed = attempt(&self.pending, Combo::new(combo.mods, key::TAB));
            (result, identicals) = self.find(&typed, context);
        }

        match result {
            Match::None => {
                drop(identicals);
                self.pending.clear();
                if was_waiting {
                    Outcome::Eaten
                } else {
                    Outcome::NotShortcut
                }
            }
            Match::Partial => {
                drop(identicals);
                self.pending = typed;
                Outcome::Eaten
            }
            Match::Exact => {
                let fired = (identicals.len() == 1).then(|| identicals[0].action);
                self.pending.clear();
                fired.map_or(Outcome::Eaten, Outcome::Fired)
            }
        }
    }

    /// `QShortcutMap::hasShortcutForKeySequence`: an enabled entry whose
    /// context admits it is the single key `combo`. Qt asks it before Windows
    /// may turn Shift+F10 into a context menu, and before a text field's
    /// menu shows an entry's key (work item 423).
    pub fn has_shortcut(&self, combo: Combo, context: Context) -> bool {
        self.entries.iter().any(|entry| {
            entry.enabled
                && context.admits(entry.scope)
                && entry.sequence.keys.len() == 1
                && entry.sequence.keys[0] == combo
        })
    }

    /// Every key that is ambiguous in a context: each sequence that two or more
    /// enabled entries share, with their actions. Settings can warn with it.
    pub fn conflicts(&self, context: Context) -> Vec<(KeySequence, Vec<Action>)> {
        let mut out: Vec<(KeySequence, Vec<Action>)> = Vec::new();
        for entry in &self.entries {
            if !entry.enabled || !context.admits(entry.scope) || entry.sequence.is_empty() {
                continue;
            }
            match out.iter_mut().find(|(s, _)| *s == entry.sequence) {
                Some((_, actions)) => actions.push(entry.action),
                None => out.push((entry.sequence.clone(), vec![entry.action])),
            }
        }
        out.retain(|(_, actions)| actions.len() > 1);
        out
    }
}
