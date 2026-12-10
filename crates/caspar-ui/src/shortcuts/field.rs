//! Which keys a focused text field keeps from the window's shortcuts.
//!
//! Qt offers every key press to the focused widget as a `ShortcutOverride`
//! first; a widget that accepts it gets the key as a plain press and no
//! shortcut fires. `QLineEdit` and `QTextEdit` accept typing and their editing
//! keys, so Shift+C is a capital C in a field and not Copy Item Properties,
//! while F2 still plays and Esc still reaches the panic clear. The release
//! hotkeys probe the focused widget the same way (`handleReleaseHotkey`).
//!
//! These are the rules of `QWidgetLineControl::processShortcutOverrideEvent`
//! and `QWidgetTextControl`'s override handling, with the standard key bindings
//! of Qt's generic platform theme; `override.golden` is the oracle's answer from
//! real widgets.

use super::keys::{key, Combo, Mods};

/// What has the keyboard focus, as far as shortcuts are concerned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    /// No text field: a tree, a button, nothing.
    #[default]
    Other,
    /// A one-line field (`QLineEdit`, a spin box's editor).
    LineEdit,
    /// A one-line field that cannot be changed.
    ReadOnlyLineEdit,
    /// A multi-line field (`QTextEdit`, `QPlainTextEdit`).
    TextEdit,
}

/// `QKeySequence::StandardKey`s the fields check, as Qt's generic theme binds
/// them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Standard {
    Copy,
    Paste,
    Cut,
    Undo,
    Redo,
    SelectAll,
    MoveToNextWord,
    MoveToPreviousWord,
    MoveToStartOfLine,
    MoveToEndOfLine,
    MoveToStartOfDocument,
    MoveToEndOfDocument,
    SelectToStartOfLine,
    SelectToEndOfLine,
    SelectToStartOfDocument,
    SelectToEndOfDocument,
    SelectNextChar,
    SelectPreviousChar,
    SelectNextWord,
    SelectPreviousWord,
    MoveToNextChar,
    MoveToPreviousChar,
}

fn bindings(standard: Standard) -> &'static [(Mods, i32)] {
    use Standard::*;
    const C: Mods = Mods::CTRL;
    const S: Mods = Mods::SHIFT;
    const CS: Mods = Mods(Mods::CTRL.0 | Mods::SHIFT.0);
    const N: Mods = Mods::NONE;
    match standard {
        Copy => &[(C, key::C), (C, key::INSERT), (N, key::COPY)],
        Paste => &[(C, key::V), (S, key::INSERT), (N, key::PASTE)],
        Cut => &[(C, key::X), (S, key::DELETE), (N, key::CUT)],
        Undo => &[(C, key::Z)],
        Redo => &[(C, key::Y), (CS, key::Z)],
        SelectAll => &[(C, key::A)],
        MoveToNextWord => &[(C, key::RIGHT)],
        MoveToPreviousWord => &[(C, key::LEFT)],
        MoveToStartOfLine => &[(N, key::HOME)],
        MoveToEndOfLine => &[(N, key::END)],
        MoveToStartOfDocument => &[(C, key::HOME)],
        MoveToEndOfDocument => &[(C, key::END)],
        SelectToStartOfLine => &[(S, key::HOME)],
        SelectToEndOfLine => &[(S, key::END)],
        SelectToStartOfDocument => &[(CS, key::HOME)],
        SelectToEndOfDocument => &[(CS, key::END)],
        SelectNextChar => &[(S, key::RIGHT)],
        SelectPreviousChar => &[(S, key::LEFT)],
        SelectNextWord => &[(CS, key::RIGHT)],
        SelectPreviousWord => &[(CS, key::LEFT)],
        MoveToNextChar => &[(N, key::RIGHT)],
        MoveToPreviousChar => &[(N, key::LEFT)],
    }
}

/// `QKeyEvent::matches(StandardKey)`: the keypad flag does not count.
fn is(combo: Combo, standard: Standard) -> bool {
    bindings(standard)
        .iter()
        .any(|&(mods, k)| combo.matches(Combo::new(mods, k)))
}

fn any(combo: Combo, list: &[Standard]) -> bool {
    list.iter().any(|&s| is(combo, s))
}

fn plain_or_shift(combo: Combo) -> bool {
    combo.mods == Mods::NONE || combo.mods == Mods::SHIFT || combo.mods == Mods::KEYPAD
}

/// Whether the focused field takes this key, so no shortcut sees it.
pub fn claims(focus: Focus, combo: Combo) -> bool {
    match focus {
        Focus::Other => false,
        Focus::LineEdit => line_edit(combo, false),
        Focus::ReadOnlyLineEdit => line_edit(combo, true),
        Focus::TextEdit => text_edit(combo),
    }
}

fn line_edit(combo: Combo, read_only: bool) -> bool {
    use Standard::*;
    if any(
        combo,
        &[
            Copy,
            MoveToNextWord,
            MoveToPreviousWord,
            MoveToStartOfLine,
            MoveToEndOfLine,
            MoveToStartOfDocument,
            MoveToEndOfDocument,
            SelectToStartOfLine,
            SelectToEndOfLine,
            SelectToStartOfDocument,
            SelectToEndOfDocument,
            SelectAll,
            SelectNextChar,
            SelectPreviousChar,
            SelectNextWord,
            SelectPreviousWord,
            MoveToNextChar,
            MoveToPreviousChar,
        ],
    ) {
        return true;
    }
    if any(combo, &[Paste, Cut, Redo, Undo]) {
        return !read_only;
    }
    if plain_or_shift(combo) {
        if combo.key < key::ESCAPE {
            return !read_only;
        }
        return match combo.key {
            key::DELETE | key::BACKSPACE => !read_only,
            key::HOME | key::END | key::LEFT | key::RIGHT => true,
            _ => false,
        };
    }
    false
}

fn text_edit(combo: Combo) -> bool {
    use Standard::*;
    if plain_or_shift(combo) {
        if combo.key < key::ESCAPE {
            return true;
        }
        return matches!(
            combo.key,
            key::RETURN
                | key::ENTER
                | key::DELETE
                | key::HOME
                | key::END
                | key::BACKSPACE
                | key::LEFT
                | key::RIGHT
                | key::UP
                | key::DOWN
                | key::TAB
        );
    }
    any(
        combo,
        &[
            Copy,
            Paste,
            Cut,
            Redo,
            Undo,
            MoveToNextWord,
            MoveToPreviousWord,
            MoveToStartOfDocument,
            MoveToEndOfDocument,
            SelectNextWord,
            SelectPreviousWord,
            SelectToStartOfLine,
            SelectToEndOfLine,
            SelectToStartOfDocument,
            SelectToEndOfDocument,
            SelectAll,
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: ui/standard-key-bindings-qt-s-generic
    #[test]
    fn the_standard_keys_are_qts_generic_ones() {
        let alt = Mods::ALT;
        let alt_shift = Mods(Mods::ALT.0 | Mods::SHIFT.0);
        // Windows' Alt+Backspace (undo) and Alt+Shift+Backspace (redo) are
        // not kept from the shortcuts.
        assert!(!claims(Focus::LineEdit, Combo::new(alt, key::BACKSPACE)));
        assert!(!claims(
            Focus::LineEdit,
            Combo::new(alt_shift, key::BACKSPACE)
        ));
        assert!(!claims(Focus::TextEdit, Combo::new(alt, key::BACKSPACE)));
        // The generic ones are.
        assert!(claims(Focus::LineEdit, Combo::new(Mods::CTRL, key::Z)));
        assert!(claims(Focus::LineEdit, Combo::new(Mods::CTRL, key::Y)));
        assert!(claims(
            Focus::LineEdit,
            Combo::new(Mods(Mods::CTRL.0 | Mods::SHIFT.0), key::Z)
        ));
    }

    // difference: ui/text-fields-treated-one-line-fields
    #[test]
    fn a_one_line_field_lets_return_tab_and_up_down_go() {
        for k in [key::RETURN, key::TAB, key::UP, key::DOWN] {
            assert!(!claims(Focus::LineEdit, Combo::plain(k)), "{k:#x}");
            // A panel hosting a multi-line field says so and keeps them.
            assert!(claims(Focus::TextEdit, Combo::plain(k)), "{k:#x}");
        }
        assert!(claims(Focus::LineEdit, Combo::plain(key::LEFT)));
        assert!(!claims(Focus::Other, Combo::plain(key::LEFT)));
    }
}
