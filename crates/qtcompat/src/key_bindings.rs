//! The editing part of Qt 6.4's standard key bindings
//! (`QPlatformThemePrivate::keyBindings` in `qplatformtheme.cpp`), and
//! `QKeyEvent::matches`: a key press matches a `QKeySequence::StandardKey`
//! when its exact key and modifiers are one of the key's bindings in the
//! platform's scheme.
//!
//! Qt's names are kept: `CTRL` is the Command key on a Mac and `META` the
//! Control key there.

/// `QPlatformTheme::KeyboardSchemes`, as the text fields use them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    /// Windows, and Qt's `offscreen` platform.
    Windows,
    /// macOS.
    Mac,
    /// Linux and other X11/Wayland desktops (`KB_X11`, also under KDE/Gnome).
    X11,
}

impl Scheme {
    /// The scheme of the platform this was built for.
    pub fn native() -> Self {
        if cfg!(target_os = "windows") {
            Scheme::Windows
        } else if cfg!(target_os = "macos") {
            Scheme::Mac
        } else {
            Scheme::X11
        }
    }
}

/// The keys the bindings use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Backspace.
    Backspace,
    /// Delete.
    Delete,
    /// Insert.
    Insert,
    /// Home.
    Home,
    /// End.
    End,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Page Up.
    PageUp,
    /// Page Down.
    PageDown,
    /// Return (the main Enter key).
    Return,
    /// Enter on the keypad.
    Enter,
    /// Tab.
    Tab,
    /// A letter key, upper case (`'A'`..=`'Z'`).
    Letter(char),
    /// Anything else.
    Other,
}

/// Modifiers as Qt names them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    /// `Qt::ControlModifier` (Command on a Mac).
    pub ctrl: bool,
    /// `Qt::ShiftModifier`.
    pub shift: bool,
    /// `Qt::AltModifier` (Option on a Mac).
    pub alt: bool,
    /// `Qt::MetaModifier` (Control on a Mac, the Windows key elsewhere).
    pub meta: bool,
}

/// The `QKeySequence::StandardKey`s the text fields check.
#[allow(missing_docs)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StandardKey {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Delete,
    Backspace,
    DeleteStartOfWord,
    DeleteEndOfWord,
    DeleteEndOfLine,
    DeleteCompleteLine,
    MoveToNextChar,
    MoveToPreviousChar,
    MoveToNextWord,
    MoveToPreviousWord,
    MoveToNextLine,
    MoveToPreviousLine,
    MoveToNextPage,
    MoveToPreviousPage,
    MoveToStartOfLine,
    MoveToEndOfLine,
    MoveToStartOfBlock,
    MoveToEndOfBlock,
    MoveToStartOfDocument,
    MoveToEndOfDocument,
    SelectNextChar,
    SelectPreviousChar,
    SelectNextWord,
    SelectPreviousWord,
    SelectNextLine,
    SelectPreviousLine,
    SelectNextPage,
    SelectPreviousPage,
    SelectStartOfLine,
    SelectEndOfLine,
    SelectStartOfBlock,
    SelectEndOfBlock,
    SelectStartOfDocument,
    SelectEndOfDocument,
    InsertParagraphSeparator,
    InsertLineSeparator,
}

const N: u8 = 0;
const C: u8 = 1;
const S: u8 = 2;
const A: u8 = 4;
const M: u8 = 8;
const WIN: u8 = 1;
const MAC: u8 = 2;
const X11: u8 = 4;
const ALL: u8 = WIN | MAC | X11;

/// `(standard key, priority, modifiers, key, schemes)`, in Qt's table order.
#[rustfmt::skip]
const BINDINGS: &[(StandardKey, bool, u8, Key, u8)] = {
    use Key::*;
    use StandardKey as K;
    &[
        (K::Delete, false, C, Letter('D'), X11),
        (K::Delete, true, N, Delete, ALL),
        (K::Delete, false, M, Letter('D'), MAC),
        (K::Cut, true, C, Letter('X'), ALL),
        (K::Cut, false, S, Delete, WIN | X11),
        (K::Cut, false, M, Letter('K'), MAC),
        (K::Copy, false, C, Insert, X11 | WIN),
        (K::Copy, true, C, Letter('C'), ALL),
        (K::Paste, false, C | S, Insert, X11),
        (K::Paste, true, C, Letter('V'), ALL),
        (K::Paste, false, S, Insert, WIN | X11),
        (K::Paste, false, M, Letter('Y'), MAC),
        (K::Undo, false, A, Backspace, WIN),
        (K::Undo, true, C, Letter('Z'), ALL),
        (K::Redo, false, A | S, Backspace, WIN),
        (K::Redo, false, C | S, Letter('Z'), MAC),
        (K::Redo, false, C | S, Letter('Z'), WIN | X11),
        (K::Redo, true, C, Letter('Y'), WIN),
        (K::SelectAll, true, C, Letter('A'), ALL),
        (K::Backspace, false, M, Letter('H'), MAC),
        (K::MoveToNextChar, true, N, Right, ALL),
        (K::MoveToNextChar, false, M, Letter('F'), MAC),
        (K::MoveToPreviousChar, true, N, Left, ALL),
        (K::MoveToPreviousChar, false, M, Letter('B'), MAC),
        (K::MoveToNextWord, false, A, Right, MAC),
        (K::MoveToNextWord, false, C, Right, WIN | X11),
        (K::MoveToPreviousWord, false, A, Left, MAC),
        (K::MoveToPreviousWord, false, C, Left, WIN | X11),
        (K::MoveToNextLine, true, N, Down, ALL),
        (K::MoveToNextLine, false, M, Letter('N'), MAC),
        (K::MoveToPreviousLine, true, N, Up, ALL),
        (K::MoveToPreviousLine, false, M, Letter('P'), MAC),
        (K::MoveToNextPage, false, M, PageDown, MAC),
        (K::MoveToNextPage, false, M, Down, MAC),
        (K::MoveToNextPage, false, M, Letter('V'), MAC),
        (K::MoveToNextPage, false, A, PageDown, MAC),
        (K::MoveToNextPage, true, N, PageDown, ALL),
        (K::MoveToPreviousPage, false, M, PageUp, MAC),
        (K::MoveToPreviousPage, false, M, Up, MAC),
        (K::MoveToPreviousPage, false, A, PageUp, MAC),
        (K::MoveToPreviousPage, true, N, PageUp, ALL),
        (K::MoveToStartOfLine, false, M, Left, MAC),
        (K::MoveToStartOfLine, false, C, Left, MAC),
        (K::MoveToStartOfLine, false, N, Home, WIN | X11),
        (K::MoveToEndOfLine, false, M, Right, MAC),
        (K::MoveToEndOfLine, false, C, Right, MAC),
        (K::MoveToEndOfLine, false, N, End, WIN | X11),
        (K::MoveToEndOfLine, false, C, Letter('E'), X11),
        (K::MoveToStartOfBlock, false, M, Letter('A'), MAC),
        (K::MoveToStartOfBlock, true, A, Up, MAC),
        (K::MoveToEndOfBlock, false, M, Letter('E'), MAC),
        (K::MoveToEndOfBlock, true, A, Down, MAC),
        (K::MoveToStartOfDocument, true, C, Up, MAC),
        (K::MoveToStartOfDocument, false, C, Home, WIN | X11),
        (K::MoveToStartOfDocument, false, N, Home, MAC),
        (K::MoveToEndOfDocument, true, C, Down, MAC),
        (K::MoveToEndOfDocument, false, C, End, WIN | X11),
        (K::MoveToEndOfDocument, false, N, End, MAC),
        (K::SelectNextChar, false, S, Right, ALL),
        (K::SelectPreviousChar, false, S, Left, ALL),
        (K::SelectNextWord, false, A | S, Right, MAC),
        (K::SelectNextWord, false, C | S, Right, WIN | X11),
        (K::SelectPreviousWord, false, A | S, Left, MAC),
        (K::SelectPreviousWord, false, C | S, Left, WIN | X11),
        (K::SelectNextLine, false, S, Down, ALL),
        (K::SelectPreviousLine, false, S, Up, ALL),
        (K::SelectNextPage, false, S, PageDown, ALL),
        (K::SelectPreviousPage, false, S, PageUp, ALL),
        (K::SelectStartOfLine, false, M | S, Left, MAC),
        (K::SelectStartOfLine, true, C | S, Left, MAC),
        (K::SelectStartOfLine, false, S, Home, WIN | X11),
        (K::SelectEndOfLine, false, M | S, Right, MAC),
        (K::SelectEndOfLine, true, C | S, Right, MAC),
        (K::SelectEndOfLine, false, S, End, WIN | X11),
        (K::SelectStartOfBlock, true, A | S, Up, MAC),
        (K::SelectStartOfBlock, false, M | S, Letter('A'), MAC),
        (K::SelectEndOfBlock, true, A | S, Down, MAC),
        (K::SelectEndOfBlock, false, M | S, Letter('E'), MAC),
        (K::SelectStartOfDocument, true, C | S, Up, MAC),
        (K::SelectStartOfDocument, false, C | S, Home, WIN | X11),
        (K::SelectStartOfDocument, false, S, Home, MAC),
        (K::SelectEndOfDocument, true, C | S, Down, MAC),
        (K::SelectEndOfDocument, false, C | S, End, WIN | X11),
        (K::SelectEndOfDocument, false, S, End, MAC),
        (K::DeleteStartOfWord, false, A, Backspace, MAC),
        (K::DeleteStartOfWord, false, C, Backspace, X11 | WIN),
        (K::DeleteEndOfWord, false, A, Delete, MAC),
        (K::DeleteEndOfWord, false, C, Delete, X11 | WIN),
        (K::DeleteEndOfLine, false, C, Letter('K'), X11),
        (K::InsertParagraphSeparator, false, N, Enter, ALL),
        (K::InsertParagraphSeparator, false, N, Return, ALL),
        (K::InsertLineSeparator, false, M, Enter, MAC),
        (K::InsertLineSeparator, false, M, Return, MAC),
        (K::InsertLineSeparator, false, S, Enter, ALL),
        (K::InsertLineSeparator, false, S, Return, ALL),
        (K::InsertLineSeparator, false, M, Letter('O'), MAC),
        (K::DeleteCompleteLine, false, C, Letter('U'), X11),
    ]
};

fn scheme_bit(scheme: Scheme) -> u8 {
    match scheme {
        Scheme::Windows => WIN,
        Scheme::Mac => MAC,
        Scheme::X11 => X11,
    }
}

fn mod_bits(mods: Mods) -> u8 {
    (if mods.ctrl { C } else { 0 })
        | (if mods.shift { S } else { 0 })
        | (if mods.alt { A } else { 0 })
        | (if mods.meta { M } else { 0 })
}

/// `QKeyEvent::matches(standard)` for a press of `key` with `mods`.
pub fn matches(scheme: Scheme, standard: StandardKey, key: Key, mods: Mods) -> bool {
    let bit = scheme_bit(scheme);
    let mods = mod_bits(mods);
    BINDINGS
        .iter()
        .any(|&(k, _, m, b, s)| k == standard && s & bit != 0 && m == mods && b == key)
}

/// The binding Qt shows for `standard` (`QKeySequence(standard).toString()`
/// in a context menu): the priority one, else the first in the table, as
/// portable text such as `Ctrl+Z`. On a Mac Qt shows symbols; this gives
/// the portable form.
pub fn shown(scheme: Scheme, standard: StandardKey) -> Option<String> {
    let bit = scheme_bit(scheme);
    let mut found = BINDINGS
        .iter()
        .filter(|&&(k, _, _, _, s)| k == standard && s & bit != 0);
    let all: Vec<_> = found.by_ref().collect();
    let pick = all.iter().find(|b| b.1).or(all.first())?;
    let (_, _, m, key, _) = **pick;
    let mut text = String::new();
    // Qt's order: Meta (Ctrl on mac reads "Meta"), Ctrl, Alt, Shift.
    if m & C != 0 {
        text.push_str("Ctrl+");
    }
    if m & M != 0 {
        text.push_str("Meta+");
    }
    if m & A != 0 {
        text.push_str("Alt+");
    }
    if m & S != 0 {
        text.push_str("Shift+");
    }
    let name = match key {
        Key::Backspace => "Backspace".to_string(),
        Key::Delete => "Del".to_string(),
        Key::Insert => "Ins".to_string(),
        Key::Home => "Home".to_string(),
        Key::End => "End".to_string(),
        Key::Left => "Left".to_string(),
        Key::Right => "Right".to_string(),
        Key::Up => "Up".to_string(),
        Key::Down => "Down".to_string(),
        Key::PageUp => "PgUp".to_string(),
        Key::PageDown => "PgDown".to_string(),
        Key::Return => "Return".to_string(),
        Key::Enter => "Enter".to_string(),
        Key::Tab => "Tab".to_string(),
        Key::Letter(c) => c.to_string(),
        Key::Other => return None,
    };
    text.push_str(&name);
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL: Mods = Mods {
        ctrl: true,
        shift: false,
        alt: false,
        meta: false,
    };
    const CTRL_SHIFT: Mods = Mods {
        ctrl: true,
        shift: true,
        alt: false,
        meta: false,
    };

    #[test]
    fn redo_is_ctrl_y_only_on_windows() {
        let y = Key::Letter('Y');
        assert!(matches(Scheme::Windows, StandardKey::Redo, y, CTRL));
        assert!(!matches(Scheme::X11, StandardKey::Redo, y, CTRL));
        assert!(matches(
            Scheme::X11,
            StandardKey::Redo,
            Key::Letter('Z'),
            CTRL_SHIFT
        ));
        assert_eq!(
            shown(Scheme::Windows, StandardKey::Redo).as_deref(),
            Some("Ctrl+Y")
        );
        assert_eq!(
            shown(Scheme::X11, StandardKey::Redo).as_deref(),
            Some("Ctrl+Shift+Z")
        );
        assert_eq!(
            shown(Scheme::Windows, StandardKey::Undo).as_deref(),
            Some("Ctrl+Z")
        );
    }
}
