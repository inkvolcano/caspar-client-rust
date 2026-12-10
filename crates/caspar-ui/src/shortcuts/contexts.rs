//! The keys widgets handle themselves (`keyPressEvent` overrides and event
//! filters), as decisions the panels call when they have the focus.
//!
//! Each function answers what the original widget did for one key press; a
//! `None` means the widget passed the key on to its base class (a tree moves
//! the selection, a field types).

use crate::menu::Command;

use super::keys::{key, Combo, Mods};

/// `RundownTreeBaseWidget::keyPressEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RundownTreeKey {
    /// Insert.
    ApplyRepositoryChanges,
    /// Ctrl+C.
    Copy,
    /// Delete.
    Remove,
    /// Ctrl+Shift+D.
    Duplicate,
    /// Ctrl+D.
    ToggleDisable,
    /// Ctrl+Shift+V.
    PasteAsLinkedClones,
    /// Ctrl+V: pastes, as a move when the last copy was a Ctrl+X.
    Paste,
    /// Ctrl+G.
    Group,
    /// Ctrl+U.
    Ungroup,
    /// Ctrl+X: copy, remember it was a cut, remove.
    Cut,
    /// Ctrl+Up.
    MoveUp,
    /// Ctrl+Down.
    MoveDown,
    /// Ctrl+Left.
    MoveOutOfGroup,
    /// Ctrl+Right.
    MoveIntoGroup,
    /// Left / Right on their own: fold or unfold the current group, then the
    /// tree's own handling (moving the current row).
    Collapse,
    /// Right on a group.
    Expand,
}

/// The rundown tree. `locked` is a repository rundown (read-only): only
/// Insert, Ctrl+C and folding work.
pub fn rundown_tree(combo: Combo, locked: bool) -> Option<RundownTreeKey> {
    use RundownTreeKey::*;
    let m = combo.mods;
    let ctrl = Mods::CTRL;
    let ctrl_shift = Mods::CTRL | Mods::SHIFT;
    let fold = || match combo.key {
        key::LEFT => Some(Collapse),
        key::RIGHT => Some(Expand),
        _ => None,
    };
    if locked {
        return match combo.key {
            key::INSERT => Some(ApplyRepositoryChanges),
            key::C if m == ctrl => Some(Copy),
            _ => fold(),
        };
    }
    // Ctrl with the arrows: also from the keypad, where any other modifier
    // held alongside is let through (`modifiers & Ctrl && modifiers & Keypad`).
    let ctrl_arrow = m == ctrl || (m.contains(ctrl) && m.contains(Mods::KEYPAD));
    match combo.key {
        key::DELETE => Some(Remove),
        key::D if m == ctrl_shift => Some(Duplicate),
        key::D if m == ctrl => Some(ToggleDisable),
        key::C if m == ctrl => Some(Copy),
        key::V if m == ctrl_shift => Some(PasteAsLinkedClones),
        key::V if m == ctrl => Some(Paste),
        key::G if m == ctrl => Some(Group),
        key::U if m == ctrl => Some(Ungroup),
        key::X if m == ctrl => Some(Cut),
        key::UP if ctrl_arrow => Some(MoveUp),
        key::DOWN if ctrl_arrow => Some(MoveDown),
        key::LEFT if ctrl_arrow => Some(MoveOutOfGroup),
        key::RIGHT if ctrl_arrow => Some(MoveIntoGroup),
        _ => fold(),
    }
}

/// The data tables of the Template, HTTP GET and HTTP POST inspectors
/// (`InspectorTemplateWidget`, `InspectorHttpGetWidget`,
/// `InspectorHttpPostWidget` event filters, identical).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InspectorTableKey {
    /// Delete.
    RemoveRow,
    /// Shift+Enter.
    EditRow,
    /// Enter.
    AddRow,
    /// Ctrl+D.
    Duplicate,
    /// Ctrl+C.
    Copy,
    /// Ctrl+V.
    Paste,
}

/// What `combo` does in an Inspector data table.
pub fn inspector_table(combo: Combo) -> Option<InspectorTableKey> {
    use InspectorTableKey::*;
    let enter = combo.key == key::RETURN || combo.key == key::ENTER;
    match combo.key {
        key::DELETE => Some(RemoveRow),
        _ if enter && combo.mods == Mods::SHIFT => Some(EditRow),
        _ if enter => Some(AddRow),
        key::D if combo.mods == Mods::CTRL => Some(Duplicate),
        key::C if combo.mods == Mods::CTRL => Some(Copy),
        key::V if combo.mods == Mods::CTRL => Some(Paste),
        _ => None,
    }
}

/// `PresetTreeBaseWidget::keyPressEvent`: Delete removes the selected presets.
pub fn preset_tree_removes(combo: Combo) -> bool {
    combo.key == key::DELETE
}

/// `SimpleModeWidget::keyPressEvent`: the arrows move the cursor across the
/// button grid, whatever modifiers are held.
pub fn simple_mode_step(combo: Combo) -> Option<(i32, i32)> {
    match combo.key {
        key::LEFT => Some((-1, 0)),
        key::RIGHT => Some((1, 0)),
        key::UP => Some((0, -1)),
        key::DOWN => Some((0, 1)),
        _ => None,
    }
}

/// `KeyValueDialog`'s value field: the keypad's Enter accepts the dialog;
/// Return is a new line in the value.
pub fn key_value_dialog_accepts(combo: Combo) -> bool {
    combo.key == key::ENTER
}

/// `OpenRundownFromUrlDialog`: Return or Enter on the list opens the rundown.
pub fn open_from_repository_accepts(combo: Combo) -> bool {
    combo.key == key::RETURN || combo.key == key::ENTER
}

/// `DeviceDialog` and `OscOutputDialog`: the name field refuses the typed
/// characters "," and ":" (they separate names in stored lists).
pub fn device_name_refuses(text: &str) -> bool {
    text == "," || text == ":"
}

/// `RundownTreeWidget::executePlayoutCommand`'s key dispatch, still used by
/// the rundown's Playout Command item (`RundownPlayoutCommandWidget`), which
/// fires the command it holds as the original F-key: Shift+F2 is Play Now.
pub fn legacy_playout_key(combo: Combo) -> Option<Command> {
    use Command::*;
    Some(match combo.key {
        key::F1 => Stop,
        key::F2 if combo.mods == Mods::SHIFT => PlayNow,
        key::F2 => Play,
        key::F3 => Load,
        key::F4 => PauseResume,
        key::F5 => Next,
        key::F6 => Update,
        key::F7 => Invoke,
        key::F8 => Preview,
        key::F10 => Clear,
        key::F11 => ClearVideoLayer,
        key::F12 => ClearChannel,
        _ => return None,
    })
}

/// The key a Playout Command item fires for its command (the inverse of
/// [`legacy_playout_key`]).
pub fn legacy_key_for(command: Command) -> Option<Combo> {
    use Command::*;
    Some(match command {
        Stop => Combo::plain(key::F1),
        Play => Combo::plain(key::F2),
        PlayNow => Combo::new(Mods::SHIFT, key::F2),
        Load => Combo::plain(key::F3),
        PauseResume => Combo::plain(key::F4),
        Next => Combo::plain(key::F5),
        Update => Combo::plain(key::F6),
        Invoke => Combo::plain(key::F7),
        Preview => Combo::plain(key::F8),
        Clear => Combo::plain(key::F10),
        ClearVideoLayer => Combo::plain(key::F11),
        ClearChannel => Combo::plain(key::F12),
        _ => return None,
    })
}

/// `DurationWidget::executePlayoutCommand`: the keys that reset the duration
/// bar (Stop, Clear, Clear Video Layer, Clear Channel).
pub fn duration_resets(k: i32) -> bool {
    matches!(k, key::F1 | key::F10 | key::F11 | key::F12)
}

/// `RundownWidget::eventFilter`: in split view, Left or Right pressed twice
/// within 400 ms moves the selection to the other pane, and the second press
/// is eaten. Any other key starts over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DoubleTap {
    last: Option<(i32, u64)>,
}

/// Two taps of the same key within this many milliseconds are a double tap.
pub const DOUBLE_TAP_MS: u64 = 400;

impl DoubleTap {
    /// A key press anywhere in the application while split view is on.
    /// True: switch panes and eat the press.
    pub fn press(&mut self, k: i32, now_ms: u64) -> bool {
        if k == key::LEFT || k == key::RIGHT {
            if let Some((last, at)) = self.last {
                if last == k && now_ms.saturating_sub(at) < DOUBLE_TAP_MS {
                    self.last = None;
                    return true;
                }
            }
            self.last = Some((k, now_ms));
        } else {
            self.last = None;
        }
        false
    }
}

/// `RundownWidget`'s tab cycling (Ctrl+] / Ctrl+[): the tab after or before
/// `current` among `count`, wrapping; nothing with one tab or none.
pub fn cycle_tab(current: usize, count: usize, forward: bool) -> Option<usize> {
    if count <= 1 {
        return None;
    }
    Some(if forward {
        (current + 1) % count
    } else {
        (current + count - 1) % count
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(m: Mods, k: i32) -> Combo {
        Combo::new(m, k)
    }

    #[test]
    fn the_rundown_tree_keys() {
        use RundownTreeKey::*;
        assert_eq!(
            rundown_tree(c(Mods::NONE, key::DELETE), false),
            Some(Remove)
        );
        assert_eq!(
            rundown_tree(c(Mods::CTRL | Mods::SHIFT, key::D), false),
            Some(Duplicate)
        );
        assert_eq!(
            rundown_tree(c(Mods::CTRL, key::D), false),
            Some(ToggleDisable)
        );
        assert_eq!(
            rundown_tree(c(Mods::CTRL | Mods::SHIFT, key::V), false),
            Some(PasteAsLinkedClones)
        );
        assert_eq!(rundown_tree(c(Mods::CTRL, key::X), false), Some(Cut));
        assert_eq!(
            rundown_tree(c(Mods::CTRL | Mods::KEYPAD, key::UP), false),
            Some(MoveUp)
        );
        // Keypad lets any other modifier through; the main arrows do not.
        assert_eq!(
            rundown_tree(c(Mods::CTRL | Mods::SHIFT | Mods::KEYPAD, key::UP), false),
            Some(MoveUp)
        );
        assert_eq!(
            rundown_tree(c(Mods::CTRL | Mods::SHIFT, key::UP), false),
            None
        );
        assert_eq!(
            rundown_tree(c(Mods::CTRL | Mods::SHIFT, key::LEFT), false),
            Some(Collapse)
        );
        assert_eq!(rundown_tree(c(Mods::NONE, key::RIGHT), false), Some(Expand));
        // A repository rundown: no editing.
        assert_eq!(rundown_tree(c(Mods::NONE, key::DELETE), true), None);
        assert_eq!(rundown_tree(c(Mods::CTRL, key::LEFT), true), Some(Collapse));
        assert_eq!(
            rundown_tree(c(Mods::NONE, key::INSERT), true),
            Some(ApplyRepositoryChanges)
        );
        assert_eq!(rundown_tree(c(Mods::NONE, key::INSERT), false), None);
    }

    #[test]
    fn the_inspector_tables() {
        use InspectorTableKey::*;
        assert_eq!(inspector_table(c(Mods::SHIFT, key::RETURN)), Some(EditRow));
        assert_eq!(
            inspector_table(c(Mods::SHIFT | Mods::KEYPAD, key::ENTER)),
            Some(AddRow)
        );
        assert_eq!(inspector_table(c(Mods::NONE, key::ENTER)), Some(AddRow));
        assert_eq!(inspector_table(c(Mods::CTRL, key::D)), Some(Duplicate));
        assert_eq!(inspector_table(c(Mods::CTRL | Mods::SHIFT, key::D)), None);
    }

    #[test]
    fn legacy_keys_round_trip() {
        for command in [
            Command::Stop,
            Command::Play,
            Command::PlayNow,
            Command::ClearChannel,
        ] {
            assert_eq!(
                legacy_playout_key(legacy_key_for(command).unwrap()),
                Some(command)
            );
        }
        assert_eq!(legacy_playout_key(Combo::plain(key::F12 - 3)), None); // F9
    }

    #[test]
    fn double_tap_inside_400_ms() {
        let mut d = DoubleTap::default();
        assert!(!d.press(key::LEFT, 0));
        assert!(d.press(key::LEFT, 399));
        assert!(!d.press(key::LEFT, 500));
        assert!(!d.press(key::LEFT, 900));
        assert!(!d.press(key::RIGHT, 950));
        assert!(!d.press(key::A, 960));
        assert!(!d.press(key::RIGHT, 970));
        assert!(d.press(key::RIGHT, 1000));
    }

    #[test]
    fn tabs_wrap() {
        assert_eq!(cycle_tab(2, 3, true), Some(0));
        assert_eq!(cycle_tab(0, 3, false), Some(2));
        assert_eq!(cycle_tab(0, 1, true), None);
    }
}
