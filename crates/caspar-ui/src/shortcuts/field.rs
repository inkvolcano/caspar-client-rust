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
//! of the platform's keyboard scheme (`Scheme`): Windows, macOS, or X11 on
//! Linux. `override.golden` (Windows' scheme) and `override-x11.golden` are the
//! oracle's answers from real widgets.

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

/// Qt's keyboard scheme (`QPlatformTheme::KeyboardScheme`): which of its
/// standard key bindings apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    /// Windows (`KB_Win`); also Qt's base theme, so the offscreen platform.
    Windows,
    /// macOS (`KB_Mac`). `Ctrl` is Command and `Meta` is Control there.
    Mac,
    /// The X11 scheme a Linux desktop gets (`KB_X11`; GNOME and KDE add it
    /// to their own, which bind none of the keys the fields check).
    X11,
}

impl Scheme {
    /// The scheme of the platform this build runs on.
    pub const fn current() -> Self {
        if cfg!(target_os = "windows") {
            Scheme::Windows
        } else if cfg!(target_os = "macos") {
            Scheme::Mac
        } else {
            Scheme::X11
        }
    }

    const fn flag(self) -> u8 {
        match self {
            Scheme::Windows => WIN,
            Scheme::Mac => MAC,
            Scheme::X11 => X11,
        }
    }
}

const WIN: u8 = 1;
const MAC: u8 = 2;
const X11: u8 = 4;
const ALL: u8 = WIN | MAC | X11;

/// `QKeySequence::StandardKey`s the fields check.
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
    SelectStartOfLine,
    SelectEndOfLine,
    SelectStartOfBlock,
    SelectEndOfBlock,
    SelectStartOfDocument,
    SelectEndOfDocument,
    SelectNextWord,
    SelectPreviousWord,
    DeleteCompleteLine,
}

const C: Mods = Mods::CTRL;
const S: Mods = Mods::SHIFT;
const A: Mods = Mods::ALT;
const M: Mods = Mods::META;
const N: Mods = Mods::NONE;
const CS: Mods = Mods(Mods::CTRL.0 | Mods::SHIFT.0);
const AS: Mods = Mods(Mods::ALT.0 | Mods::SHIFT.0);
const MS: Mods = Mods(Mods::META.0 | Mods::SHIFT.0);

/// `Qt::Key_E`, `Key_K` and the function keys Sun keyboards send for
/// their edit keys.
const KEY_E: i32 = 0x45;
const KEY_K: i32 = 0x4b;
const KEY_F14: i32 = 0x0100_003d;
const KEY_F16: i32 = 0x0100_003f;
const KEY_F18: i32 = 0x0100_0041;
const KEY_F20: i32 = 0x0100_0043;

/// The rows of `QPlatformThemePrivate::keyBindings` (Qt 6.4) for the keys
/// the fields check: the standard key, the key and the schemes it is bound
/// in. The oracle checks the Windows rows (offscreen) and the X11 rows (xcb)
/// against real widgets; the macOS rows are copied from the same table.
const KEY_BINDINGS: &[(Standard, Mods, i32, u8)] = {
    use Standard::*;
    &[
        (Cut, C, key::X, ALL),
        (Cut, S, key::DELETE, WIN | X11),
        (Cut, N, KEY_F20, X11),
        (Cut, M, KEY_K, MAC),
        (Copy, C, key::INSERT, X11 | WIN),
        (Copy, C, key::C, ALL),
        (Copy, N, KEY_F16, X11),
        (Paste, CS, key::INSERT, X11),
        (Paste, C, key::V, ALL),
        (Paste, S, key::INSERT, WIN | X11),
        (Paste, N, KEY_F18, X11),
        (Paste, M, key::Y, MAC),
        (Undo, A, key::BACKSPACE, WIN),
        (Undo, C, key::Z, ALL),
        (Undo, N, KEY_F14, X11),
        (Redo, Mods(Mods::ALT.0 | Mods::SHIFT.0), key::BACKSPACE, WIN),
        (Redo, CS, key::Z, ALL),
        (Redo, C, key::Y, WIN),
        (SelectAll, C, key::A, ALL),
        (MoveToNextWord, A, key::RIGHT, MAC),
        (MoveToNextWord, C, key::RIGHT, WIN | X11),
        (MoveToPreviousWord, A, key::LEFT, MAC),
        (MoveToPreviousWord, C, key::LEFT, WIN | X11),
        (MoveToStartOfLine, M, key::LEFT, MAC),
        (MoveToStartOfLine, C, key::LEFT, MAC),
        (MoveToStartOfLine, N, key::HOME, WIN | X11),
        (MoveToEndOfLine, M, key::RIGHT, MAC),
        (MoveToEndOfLine, C, key::RIGHT, MAC),
        (MoveToEndOfLine, N, key::END, WIN | X11),
        (MoveToEndOfLine, C, KEY_E, X11),
        (MoveToStartOfDocument, C, key::UP, MAC),
        (MoveToStartOfDocument, C, key::HOME, WIN | X11),
        (MoveToStartOfDocument, N, key::HOME, MAC),
        (MoveToEndOfDocument, C, key::DOWN, MAC),
        (MoveToEndOfDocument, C, key::END, WIN | X11),
        (MoveToEndOfDocument, N, key::END, MAC),
        (SelectNextWord, AS, key::RIGHT, MAC),
        (SelectNextWord, CS, key::RIGHT, WIN | X11),
        (SelectPreviousWord, AS, key::LEFT, MAC),
        (SelectPreviousWord, CS, key::LEFT, WIN | X11),
        (SelectStartOfLine, MS, key::LEFT, MAC),
        (SelectStartOfLine, CS, key::LEFT, MAC),
        (SelectStartOfLine, S, key::HOME, WIN | X11),
        (SelectEndOfLine, MS, key::RIGHT, MAC),
        (SelectEndOfLine, CS, key::RIGHT, MAC),
        (SelectEndOfLine, S, key::END, WIN | X11),
        (SelectStartOfBlock, AS, key::UP, MAC),
        (SelectStartOfBlock, MS, key::A, MAC),
        (SelectEndOfBlock, AS, key::DOWN, MAC),
        (SelectEndOfBlock, MS, KEY_E, MAC),
        (SelectStartOfDocument, CS, key::UP, MAC),
        (SelectStartOfDocument, CS, key::HOME, WIN | X11),
        (SelectStartOfDocument, S, key::HOME, MAC),
        (SelectEndOfDocument, CS, key::DOWN, MAC),
        (SelectEndOfDocument, CS, key::END, WIN | X11),
        (SelectEndOfDocument, S, key::END, MAC),
        (DeleteCompleteLine, C, key::U, X11),
    ]
};

/// `QKeyEvent::matches(StandardKey)`: the keypad flag does not count.
fn is(scheme: Scheme, combo: Combo, standard: Standard) -> bool {
    KEY_BINDINGS.iter().any(|&(s, mods, k, schemes)| {
        s == standard && schemes & scheme.flag() != 0 && combo.matches(Combo::new(mods, k))
    })
}

fn any(scheme: Scheme, combo: Combo, list: &[Standard]) -> bool {
    list.iter().any(|&s| is(scheme, combo, s))
}

fn plain_or_shift(combo: Combo) -> bool {
    combo.mods == Mods::NONE || combo.mods == Mods::SHIFT || combo.mods == Mods::KEYPAD
}

/// Whether the focused field takes this key, so no shortcut sees it, under
/// this platform's keyboard scheme.
pub fn claims(focus: Focus, combo: Combo) -> bool {
    claims_in(Scheme::current(), focus, combo)
}

/// [`claims`] under `scheme`.
pub fn claims_in(scheme: Scheme, focus: Focus, combo: Combo) -> bool {
    match focus {
        Focus::Other => false,
        Focus::LineEdit => line_edit(scheme, combo, false),
        Focus::ReadOnlyLineEdit => line_edit(scheme, combo, true),
        Focus::TextEdit => text_edit(scheme, combo),
    }
}

/// `QWidgetLineControl::processShortcutOverrideEvent`.
fn line_edit(scheme: Scheme, combo: Combo, read_only: bool) -> bool {
    use Standard::*;
    if any(
        scheme,
        combo,
        &[
            Copy,
            MoveToNextWord,
            MoveToPreviousWord,
            MoveToStartOfLine,
            MoveToEndOfLine,
            MoveToStartOfDocument,
            MoveToEndOfDocument,
            SelectNextWord,
            SelectPreviousWord,
            SelectStartOfLine,
            SelectEndOfLine,
            SelectStartOfBlock,
            SelectEndOfBlock,
            SelectStartOfDocument,
            SelectAll,
            SelectEndOfDocument,
        ],
    ) {
        return true;
    }
    if any(scheme, combo, &[Paste, Cut, Redo, Undo, DeleteCompleteLine]) {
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

/// `QInputControl::isCommonTextEditShortcut`, which `QWidgetTextControl`
/// answers the override with.
fn text_edit(scheme: Scheme, combo: Combo) -> bool {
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
        scheme,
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
            SelectStartOfLine,
            SelectEndOfLine,
            SelectStartOfBlock,
            SelectEndOfBlock,
            SelectStartOfDocument,
            SelectEndOfDocument,
            SelectAll,
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each platform's own standard keys: Windows' Alt+Backspace undo and
    /// Ctrl+Y redo, X11's Ctrl+U and Sun keys, macOS' Option word moves.
    #[test]
    fn each_platform_keeps_its_own_standard_keys() {
        let alt = Mods::ALT;
        let alt_shift = Mods(Mods::ALT.0 | Mods::SHIFT.0);
        let backspace = Combo::new(alt, key::BACKSPACE);
        let redo = Combo::new(alt_shift, key::BACKSPACE);
        let ctrl_y = Combo::new(Mods::CTRL, key::Y);
        for focus in [Focus::LineEdit, Focus::TextEdit] {
            assert!(claims_in(Scheme::Windows, focus, backspace));
            assert!(claims_in(Scheme::Windows, focus, redo));
            assert!(claims_in(Scheme::Windows, focus, ctrl_y));
            assert!(!claims_in(Scheme::X11, focus, backspace));
            assert!(!claims_in(Scheme::X11, focus, ctrl_y));
            assert!(!claims_in(Scheme::Mac, focus, backspace));
            // Option+Right is a word move on macOS only.
            let word = Combo::new(alt, key::RIGHT);
            assert!(claims_in(Scheme::Mac, focus, word));
            assert!(!claims_in(Scheme::Windows, focus, word));
            // Ctrl+Shift+Z is Redo everywhere.
            let z = Combo::new(Mods(Mods::CTRL.0 | Mods::SHIFT.0), key::Z);
            for scheme in [Scheme::Windows, Scheme::Mac, Scheme::X11] {
                assert!(claims_in(scheme, focus, z), "{scheme:?}");
            }
        }
        // X11's DeleteCompleteLine, a one-line field's only.
        let ctrl_u = Combo::new(Mods::CTRL, key::U);
        assert!(claims_in(Scheme::X11, Focus::LineEdit, ctrl_u));
        assert!(!claims_in(Scheme::X11, Focus::ReadOnlyLineEdit, ctrl_u));
        assert!(!claims_in(Scheme::X11, Focus::TextEdit, ctrl_u));
        assert!(!claims_in(Scheme::Windows, Focus::LineEdit, ctrl_u));
        // The build's own scheme.
        assert_eq!(
            claims(Focus::LineEdit, backspace),
            claims_in(Scheme::current(), Focus::LineEdit, backspace)
        );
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
