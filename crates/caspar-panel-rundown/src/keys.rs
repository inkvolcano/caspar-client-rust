//! `RundownTreeBaseWidget::keyPressEvent`: which keys edit the rundown, and
//! which of them a locked rundown still honours.

/// A key the rundown tree handles itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Insert.
    Insert,
    /// Delete.
    Delete,
    /// C.
    C,
    /// D.
    D,
    /// G.
    G,
    /// U.
    U,
    /// V.
    V,
    /// X.
    X,
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Home.
    Home,
    /// End.
    End,
}

/// What a key asks of the rundown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyCommand {
    /// Insert: apply waiting repository changes.
    ApplyRepositoryChanges,
    /// Delete: remove the selection.
    Remove,
    /// Ctrl+D: duplicate the selection.
    Duplicate,
    /// D: disable or enable the selection.
    ToggleDisable,
    /// Ctrl+C.
    Copy,
    /// Ctrl+Shift+V: paste as linked clones.
    PasteAsLinkedClones,
    /// Ctrl+V. After a cut the paste keeps the cut items' clone links.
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
    /// Ctrl+Left: out of the group.
    MoveOutOfGroup,
    /// Ctrl+Right: into the group above.
    MoveIntoGroup,
    /// Left and Right on a group: close and open it, then the tree's own
    /// handling (moving the selection) still runs.
    Collapse,
    /// Right on a closed group.
    Expand,
    /// Ctrl+Home and Ctrl+End: select the first or last row (upstream #220).
    GoToTop,
    /// Ctrl+End.
    GoToBottom,
}

/// The modifiers the mapping reads. `keypad` is Qt's KeypadModifier, which
/// arrow keys on a numeric keypad carry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// Ctrl (Cmd on macOS).
    pub ctrl: bool,
    /// Shift.
    pub shift: bool,
    /// Alt.
    pub alt: bool,
    /// The key is on the numeric keypad.
    pub keypad: bool,
}

impl Modifiers {
    fn only_ctrl(self) -> bool {
        self.ctrl && !self.shift && !self.alt && !self.keypad
    }

    fn ctrl_shift(self) -> bool {
        self.ctrl && self.shift && !self.alt && !self.keypad
    }

    /// `modifiers == Ctrl || (modifiers & Ctrl && modifiers & Keypad)`.
    fn ctrl_arrow(self) -> bool {
        self.only_ctrl() || (self.ctrl && self.keypad)
    }
}

/// The original's mapping, branch for branch. `None` leaves the key to the
/// tree's own navigation.
pub fn key_command(locked: bool, key: Key, m: Modifiers) -> Option<KeyCommand> {
    use KeyCommand::*;

    if locked {
        return match key {
            Key::Insert => Some(ApplyRepositoryChanges),
            Key::C if m.only_ctrl() => Some(Copy),
            Key::Left => Some(Collapse),
            Key::Right => Some(Expand),
            _ => edge(key, m),
        };
    }

    match key {
        Key::Delete => Some(Remove),
        Key::D if m.ctrl_shift() => Some(Duplicate),
        Key::D if m.only_ctrl() => Some(ToggleDisable),
        Key::C if m.only_ctrl() => Some(Copy),
        Key::V if m.ctrl_shift() => Some(PasteAsLinkedClones),
        Key::V if m.only_ctrl() => Some(Paste),
        Key::G if m.only_ctrl() => Some(Group),
        Key::U if m.only_ctrl() => Some(Ungroup),
        Key::X if m.only_ctrl() => Some(Cut),
        Key::Up if m.ctrl_arrow() => Some(MoveUp),
        Key::Down if m.ctrl_arrow() => Some(MoveDown),
        Key::Left if m.ctrl_arrow() => Some(MoveOutOfGroup),
        Key::Right if m.ctrl_arrow() => Some(MoveIntoGroup),
        Key::Left => Some(Collapse),
        Key::Right => Some(Expand),
        _ => edge(key, m),
    }
}

/// Ctrl+Home and Ctrl+End are shortcuts on the rundown panel rather than keys
/// of the tree, so they work locked or not.
fn edge(key: Key, m: Modifiers) -> Option<KeyCommand> {
    match key {
        Key::Home if m.ctrl => Some(KeyCommand::GoToTop),
        Key::End if m.ctrl => Some(KeyCommand::GoToBottom),
        _ => None,
    }
}

/// Up and Down on their own move the selection to the row above or below on
/// screen (`QTreeWidget::keyPressEvent`, see [`crate::rows::cursor_step`]).
pub fn is_navigation(key: Key, m: Modifiers) -> bool {
    matches!(key, Key::Up | Key::Down) && !m.ctrl
}

/// How close two taps of Left or Right must be to switch panes.
pub const DOUBLE_TAP_SECONDS: f64 = 0.4;

/// The last arrow tap `RundownWidget::eventFilter` remembers.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DoubleTap {
    last: Option<(bool, f64)>,
}

/// `RundownWidget::eventFilter` in split view: Left or Right pressed twice,
/// the second within [`DOUBLE_TAP_SECONDS`] of the first, moves the focus to
/// the other pane, and that second press goes no further. Any other key
/// (`None`, or a key that is not an arrow) forgets the first tap. `now` is in
/// seconds; `right` tells Right from Left.
pub fn double_tap_pane(state: &mut DoubleTap, arrow: Option<bool>, now: f64) -> bool {
    let Some(right) = arrow else {
        state.last = None;
        return false;
    };
    if let Some((last, at)) = state.last {
        if last == right && now - at < DOUBLE_TAP_SECONDS {
            state.last = None;
            return true;
        }
    }
    state.last = Some((right, now));
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Modifiers = Modifiers {
        ctrl: false,
        shift: false,
        alt: false,
        keypad: false,
    };
    const CTRL: Modifiers = Modifiers { ctrl: true, ..NONE };
    const CTRL_SHIFT: Modifiers = Modifiers {
        ctrl: true,
        shift: true,
        ..NONE
    };
    const CTRL_KEYPAD: Modifiers = Modifiers {
        ctrl: true,
        keypad: true,
        ..NONE
    };

    #[test]
    fn unlocked_editing_keys() {
        assert_eq!(
            key_command(false, Key::Delete, NONE),
            Some(KeyCommand::Remove)
        );
        assert_eq!(
            key_command(false, Key::D, CTRL_SHIFT),
            Some(KeyCommand::Duplicate)
        );
        assert_eq!(
            key_command(false, Key::D, CTRL),
            Some(KeyCommand::ToggleDisable)
        );
        assert_eq!(
            key_command(false, Key::V, CTRL_SHIFT),
            Some(KeyCommand::PasteAsLinkedClones)
        );
        assert_eq!(key_command(false, Key::V, CTRL), Some(KeyCommand::Paste));
        assert_eq!(key_command(false, Key::X, CTRL), Some(KeyCommand::Cut));
        assert_eq!(key_command(false, Key::G, CTRL), Some(KeyCommand::Group));
        assert_eq!(key_command(false, Key::U, CTRL), Some(KeyCommand::Ungroup));
        assert_eq!(
            key_command(false, Key::Up, CTRL_KEYPAD),
            Some(KeyCommand::MoveUp)
        );
        assert_eq!(
            key_command(false, Key::Right, CTRL),
            Some(KeyCommand::MoveIntoGroup)
        );
        assert_eq!(
            key_command(false, Key::Left, NONE),
            Some(KeyCommand::Collapse)
        );
        assert_eq!(key_command(false, Key::Up, NONE), None);
        assert_eq!(
            key_command(false, Key::G, CTRL_SHIFT),
            None,
            "exact modifiers"
        );
    }

    #[test]
    fn a_locked_rundown_copies_and_navigates_only() {
        assert_eq!(key_command(true, Key::Delete, NONE), None);
        assert_eq!(key_command(true, Key::V, CTRL), None);
        assert_eq!(key_command(true, Key::Up, CTRL), None);
        assert_eq!(key_command(true, Key::C, CTRL), Some(KeyCommand::Copy));
        assert_eq!(
            key_command(true, Key::Insert, NONE),
            Some(KeyCommand::ApplyRepositoryChanges)
        );
        assert_eq!(
            key_command(true, Key::Right, CTRL),
            Some(KeyCommand::Expand)
        );
        assert_eq!(
            key_command(true, Key::End, CTRL),
            Some(KeyCommand::GoToBottom)
        );
    }

    #[test]
    fn a_double_tap_of_one_arrow_switches_panes() {
        let mut tap = DoubleTap::default();
        assert!(!double_tap_pane(&mut tap, Some(false), 10.0));
        assert!(double_tap_pane(&mut tap, Some(false), 10.3));
        // The double tap is forgotten: a third press starts again.
        assert!(!double_tap_pane(&mut tap, Some(false), 10.5));
        // Too slow, or the other arrow, is a first tap again.
        assert!(!double_tap_pane(&mut tap, Some(false), 11.0));
        assert!(!double_tap_pane(&mut tap, Some(true), 11.1));
        assert!(double_tap_pane(&mut tap, Some(true), 11.2));
        // Another key in between resets.
        assert!(!double_tap_pane(&mut tap, Some(true), 12.0));
        assert!(!double_tap_pane(&mut tap, None, 12.1));
        assert!(!double_tap_pane(&mut tap, Some(true), 12.2));
    }
}
