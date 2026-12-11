//! Keys as Qt numbers them, and `QKeySequence`'s portable text.
//!
//! The hotkey settings are stored as `QKeySequence::toString()` text in the
//! `Configuration` table (`HotkeyPlay` = `F2`, `HotkeyBank1` = `Ctrl+1`, ...)
//! and read back with `QKeySequence::fromString()`. A venue moving between
//! the C++ and the Rust client keeps its hotkeys only if both read and write
//! that text the same way, so this is a port of Qt's parser and writer, checked
//! against Qt by `oracle/shortcuts` (`keyseq.golden`, `names.golden`).
//!
//! Keys are Qt's `Qt::Key` codes and modifiers Qt's `Qt::KeyboardModifier`
//! bits, so the rules ported from the C++ (`HotkeyRelease`, the widgets' key
//! handlers) read as they did there. `egui_input` turns egui's keys into these.

use super::key_names::{ALIASES, NAMES};

/// `Qt::Key` codes the ported rules name.
pub mod key {
    /// `Qt::Key_Space`.
    pub const SPACE: i32 = 0x20;
    /// `Qt::Key_Plus`.
    pub const PLUS: i32 = 0x2b;
    /// `Qt::Key_Comma`.
    pub const COMMA: i32 = 0x2c;
    /// `Qt::Key_Colon`.
    pub const COLON: i32 = 0x3a;
    /// `Qt::Key_A`.
    pub const A: i32 = 0x41;
    /// `Qt::Key_C`.
    pub const C: i32 = 0x43;
    /// `Qt::Key_D`.
    pub const D: i32 = 0x44;
    /// `Qt::Key_F`.
    pub const F: i32 = 0x46;
    /// `Qt::Key_G`.
    pub const G: i32 = 0x47;
    /// `Qt::Key_U`.
    pub const U: i32 = 0x55;
    /// `Qt::Key_V`.
    pub const V: i32 = 0x56;
    /// `Qt::Key_X`.
    pub const X: i32 = 0x58;
    /// `Qt::Key_Y`.
    pub const Y: i32 = 0x59;
    /// `Qt::Key_Z`.
    pub const Z: i32 = 0x5a;
    /// `Qt::Key_BracketLeft`.
    pub const BRACKET_LEFT: i32 = 0x5b;
    /// `Qt::Key_BracketRight`.
    pub const BRACKET_RIGHT: i32 = 0x5d;
    /// `Qt::Key_Escape`.
    pub const ESCAPE: i32 = 0x0100_0000;
    /// `Qt::Key_Tab`.
    pub const TAB: i32 = 0x0100_0001;
    /// `Qt::Key_Backtab`.
    pub const BACKTAB: i32 = 0x0100_0002;
    /// `Qt::Key_Backspace`.
    pub const BACKSPACE: i32 = 0x0100_0003;
    /// `Qt::Key_Return`.
    pub const RETURN: i32 = 0x0100_0004;
    /// `Qt::Key_Enter`.
    pub const ENTER: i32 = 0x0100_0005;
    /// `Qt::Key_Insert`.
    pub const INSERT: i32 = 0x0100_0006;
    /// `Qt::Key_Delete`.
    pub const DELETE: i32 = 0x0100_0007;
    /// `Qt::Key_Pause`.
    pub const PAUSE: i32 = 0x0100_0008;
    /// `Qt::Key_Print`.
    pub const PRINT: i32 = 0x0100_0009;
    /// `Qt::Key_Clear`.
    pub const CLEAR: i32 = 0x0100_000b;
    /// `Qt::Key_Home`.
    pub const HOME: i32 = 0x0100_0010;
    /// `Qt::Key_End`.
    pub const END: i32 = 0x0100_0011;
    /// `Qt::Key_Left`.
    pub const LEFT: i32 = 0x0100_0012;
    /// `Qt::Key_Up`.
    pub const UP: i32 = 0x0100_0013;
    /// `Qt::Key_Right`.
    pub const RIGHT: i32 = 0x0100_0014;
    /// `Qt::Key_Down`.
    pub const DOWN: i32 = 0x0100_0015;
    /// `Qt::Key_PageUp`.
    pub const PAGE_UP: i32 = 0x0100_0016;
    /// `Qt::Key_PageDown`.
    pub const PAGE_DOWN: i32 = 0x0100_0017;
    /// `Qt::Key_Shift`.
    pub const SHIFT: i32 = 0x0100_0020;
    /// `Qt::Key_Control`.
    pub const CONTROL: i32 = 0x0100_0021;
    /// `Qt::Key_Meta`.
    pub const META: i32 = 0x0100_0022;
    /// `Qt::Key_Alt`.
    pub const ALT: i32 = 0x0100_0023;
    /// `Qt::Key_CapsLock`.
    pub const CAPS_LOCK: i32 = 0x0100_0024;
    /// `Qt::Key_NumLock`.
    pub const NUM_LOCK: i32 = 0x0100_0025;
    /// `Qt::Key_ScrollLock`.
    pub const SCROLL_LOCK: i32 = 0x0100_0026;
    /// `Qt::Key_F1`.
    pub const F1: i32 = 0x0100_0030;
    /// `Qt::Key_F2`.
    pub const F2: i32 = 0x0100_0031;
    /// `Qt::Key_F3`.
    pub const F3: i32 = 0x0100_0032;
    /// `Qt::Key_F4`.
    pub const F4: i32 = 0x0100_0033;
    /// `Qt::Key_F5`.
    pub const F5: i32 = 0x0100_0034;
    /// `Qt::Key_F6`.
    pub const F6: i32 = 0x0100_0035;
    /// `Qt::Key_F7`.
    pub const F7: i32 = 0x0100_0036;
    /// `Qt::Key_F8`.
    pub const F8: i32 = 0x0100_0037;
    /// `Qt::Key_F10`.
    pub const F10: i32 = 0x0100_0039;
    /// `Qt::Key_F11`.
    pub const F11: i32 = 0x0100_003a;
    /// `Qt::Key_F12`.
    pub const F12: i32 = 0x0100_003b;
    /// `Qt::Key_F35`.
    pub const F35: i32 = 0x0100_0052;
    /// `Qt::Key_Menu`.
    pub const MENU: i32 = 0x0100_0055;
    /// `Qt::Key_Help`.
    pub const HELP: i32 = 0x0100_0058;
    /// `Qt::Key_Back`.
    pub const BACK: i32 = 0x0100_0061;
    /// `Qt::Key_Forward`.
    pub const FORWARD: i32 = 0x0100_0062;
    /// `Qt::Key_Stop`.
    pub const STOP: i32 = 0x0100_0063;
    /// `Qt::Key_Refresh`.
    pub const REFRESH: i32 = 0x0100_0064;
    /// `Qt::Key_VolumeDown`.
    pub const VOLUME_DOWN: i32 = 0x0100_0070;
    /// `Qt::Key_VolumeMute`.
    pub const VOLUME_MUTE: i32 = 0x0100_0071;
    /// `Qt::Key_VolumeUp`.
    pub const VOLUME_UP: i32 = 0x0100_0072;
    /// `Qt::Key_MediaStop`.
    pub const MEDIA_STOP: i32 = 0x0100_0081;
    /// `Qt::Key_MediaPrevious`.
    pub const MEDIA_PREVIOUS: i32 = 0x0100_0082;
    /// `Qt::Key_MediaNext`.
    pub const MEDIA_NEXT: i32 = 0x0100_0083;
    /// `Qt::Key_MediaTogglePlayPause`.
    pub const MEDIA_TOGGLE_PLAY_PAUSE: i32 = 0x0100_0086;
    /// `Qt::Key_HomePage`.
    pub const HOME_PAGE: i32 = 0x0100_0090;
    /// `Qt::Key_Favorites`.
    pub const FAVORITES: i32 = 0x0100_0091;
    /// `Qt::Key_Search`.
    pub const SEARCH: i32 = 0x0100_0092;
    /// `Qt::Key_LaunchMail`.
    pub const LAUNCH_MAIL: i32 = 0x0100_00a0;
    /// `Qt::Key_Launch0`.
    pub const LAUNCH_0: i32 = 0x0100_00a2;
    /// `Qt::Key_Launch1`.
    pub const LAUNCH_1: i32 = 0x0100_00a3;
    /// `Qt::Key_PowerOff`.
    pub const POWER_OFF: i32 = 0x0100_00b7;
    /// `Qt::Key_Eject`.
    pub const EJECT: i32 = 0x0100_00b9;
    /// `Qt::Key_Copy`.
    pub const COPY: i32 = 0x0100_00cf;
    /// `Qt::Key_Cut`.
    pub const CUT: i32 = 0x0100_00d0;
    /// `Qt::Key_Paste`.
    pub const PASTE: i32 = 0x0100_00e2;
    /// `Qt::Key_AltGr`.
    pub const ALT_GR: i32 = 0x0100_1103;
    /// `Qt::Key_Sleep`.
    pub const SLEEP: i32 = 0x0102_0004;
    /// `Qt::Key_Unknown`.
    pub const UNKNOWN: i32 = 0x01ff_ffff;
}

/// `Qt::KeyboardModifiers`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Mods(pub i32);

impl Mods {
    /// No modifier.
    pub const NONE: Mods = Mods(0);
    /// `Qt::ShiftModifier`.
    pub const SHIFT: Mods = Mods(0x0200_0000);
    /// `Qt::ControlModifier`: the Command key on macOS, as Qt makes it.
    pub const CTRL: Mods = Mods(0x0400_0000);
    /// `Qt::AltModifier`.
    pub const ALT: Mods = Mods(0x0800_0000);
    /// `Qt::MetaModifier`: the Windows key, or Control on macOS.
    pub const META: Mods = Mods(0x1000_0000);
    /// `Qt::KeypadModifier`.
    pub const KEYPAD: Mods = Mods(0x2000_0000);
    /// `Qt::GroupSwitchModifier`.
    pub const GROUP_SWITCH: Mods = Mods(0x4000_0000);
    const ALL: i32 = 0x7e00_0000;

    /// Whether every modifier in `other` is held.
    pub fn contains(self, other: Mods) -> bool {
        self.0 & other.0 == other.0
    }

    /// These modifiers without `other`.
    pub fn without(self, other: Mods) -> Mods {
        Mods(self.0 & !other.0)
    }
}

impl std::ops::BitOr for Mods {
    type Output = Mods;
    fn bitor(self, rhs: Mods) -> Mods {
        Mods(self.0 | rhs.0)
    }
}

impl std::ops::BitOrAssign for Mods {
    fn bitor_assign(&mut self, rhs: Mods) {
        self.0 |= rhs.0;
    }
}

/// `QKeyCombination`: one key with the modifiers held.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Combo {
    /// The Qt key code.
    pub key: i32,
    /// The modifiers.
    pub mods: Mods,
}

impl Combo {
    /// `key` with `mods`.
    pub const fn new(mods: Mods, key: i32) -> Self {
        Self { key, mods }
    }

    /// `key` with no modifiers.
    pub const fn plain(key: i32) -> Self {
        Self {
            key,
            mods: Mods::NONE,
        }
    }

    /// `QKeyCombination::fromCombined`.
    pub fn from_combined(combined: i32) -> Self {
        Self {
            key: combined & !Mods::ALL,
            mods: Mods(combined & Mods::ALL),
        }
    }

    /// `QKeyCombination::toCombined`.
    pub fn combined(self) -> i32 {
        self.key | self.mods.0
    }

    /// `QKeyEvent::matches` compares without the keypad and group-switch flags.
    pub fn matches(self, other: Combo) -> bool {
        let strip = Mods::KEYPAD | Mods::GROUP_SWITCH;
        self.key == other.key && self.mods.without(strip) == other.mods.without(strip)
    }

    /// One key of `QKeySequence::toString(PortableText)`: Meta, Ctrl, Alt,
    /// Shift, Num, then the key's name. An unknown key writes nothing.
    pub fn to_portable(self) -> String {
        let Some(name) = key_name(self.key) else {
            return String::new();
        };
        let mut s = String::new();
        for (flag, text) in [
            (Mods::META, "Meta+"),
            (Mods::CTRL, "Ctrl+"),
            (Mods::ALT, "Alt+"),
            (Mods::SHIFT, "Shift+"),
            (Mods::KEYPAD, "Num+"),
        ] {
            if self.mods.contains(flag) {
                s.push_str(text);
            }
        }
        s.push_str(&name);
        s
    }
}

/// The name `toString` gives a key: the table's, `F<n>`, or the character
/// itself in upper case.
pub fn key_name(key: i32) -> Option<String> {
    if key == key::UNKNOWN || key == 0 {
        return None;
    }
    if (key::F1..=key::F35).contains(&key) {
        return Some(format!("F{}", key - key::F1 + 1));
    }
    if let Some((_, name)) = NAMES.iter().find(|(code, _)| *code == key) {
        return Some((*name).to_string());
    }
    if key < key::ESCAPE {
        return char::from_u32(key as u32).map(|c| upper_one(c).to_string());
    }
    None
}

/// `QChar::toUpper`: one character to one character; a letter whose upper case
/// is more than one character (ß) stays as it is.
fn upper_one(c: char) -> char {
    let mut upper = c.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(u), None) => u,
        _ => c,
    }
}

/// `QKeySequence`: up to four keys pressed one after the other.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct KeySequence {
    /// The keys, in order.
    pub keys: Vec<Combo>,
}

/// `QKeySequencePrivate::MaxKeyCount`.
const MAX_KEY_COUNT: usize = 4;

impl KeySequence {
    /// A sequence of one key.
    pub fn single(combo: Combo) -> Self {
        Self { keys: vec![combo] }
    }

    /// Whether it has no keys.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// `QKeySequence::count()`.
    pub fn count(&self) -> usize {
        self.keys.len()
    }

    /// `QKeySequence::fromString(text, PortableText)`. A part that is not a key
    /// becomes `Key_unknown` and still counts, as in Qt.
    pub fn from_portable(text: &str) -> Self {
        // QKeySequence::assign, on UTF-16 like QString.
        let mut rest: Vec<u16> = text.encode_utf16().collect();
        let comma = u16::from(b',');
        let space = u16::from(b' ');
        let mut keys = Vec::new();
        while !rest.is_empty() && keys.len() < MAX_KEY_COUNT {
            let mut diff = 0;
            let mut p = rest.iter().position(|&u| u == comma);
            if let Some(mut at) = p {
                if at == rest.len() - 1 {
                    // A last comma is the key: "Ctrl+,".
                    p = None;
                } else {
                    if rest[at + 1] == comma {
                        // "Ctrl+,, Shift+,"
                        at += 1;
                    }
                    if rest.get(at + 1) == Some(&space) {
                        diff = 1;
                        at += 1;
                    }
                    p = Some(at);
                }
            }
            let (part, next) = match p {
                None => (rest.clone(), Vec::new()),
                Some(at) => (rest[..at - diff].to_vec(), rest[at + 1..].to_vec()),
            };
            rest = next;
            keys.push(decode(&String::from_utf16_lossy(&part)));
        }
        Self { keys }
    }

    /// `QKeySequence::toString(PortableText)`: the keys joined by ", ".
    pub fn to_portable(&self) -> String {
        let parts: Vec<String> = self.keys.iter().map(|k| k.to_portable()).collect();
        parts.join(", ")
    }
}

/// `QKeySequencePrivate::decodeString`, portable text only.
fn decode(part: &str) -> Combo {
    let unknown = Combo::plain(key::UNKNOWN);
    if part.is_empty() {
        return unknown;
    }
    let accel: Vec<char> = part.to_lowercase().chars().collect();
    let modifiers = [
        ("ctrl+", Mods::CTRL),
        ("shift+", Mods::SHIFT),
        ("alt+", Mods::ALT),
        ("meta+", Mods::META),
        ("num+", Mods::KEYPAD),
    ];

    // Everything before the last '+' has to be a modifier, except a single '+'
    // at the very end ("Ctrl++").
    let mut mods = Mods::NONE;
    let mut last = 0;
    let mut i = 0;
    while let Some(found) = accel.iter().skip(i + 1).position(|&c| c == '+') {
        i = i + 1 + found;
        let sub: String = accel[last..=i].iter().collect();
        if sub.chars().count() == 1 {
            if accel.iter().rposition(|&c| c == '+') != Some(accel.len() - 1) {
                return unknown;
            }
        } else {
            match modifiers.iter().find(|(name, _)| *name == sub) {
                Some((_, flag)) => mods |= *flag,
                None => return unknown,
            }
        }
        last = i + 1;
    }

    // The key: after the last '+' that is not the final character.
    let p = if accel.len() >= 2 {
        accel[..=accel.len() - 2].iter().rposition(|&c| c == '+')
    } else {
        None
    };
    let name: Vec<char> = match p {
        Some(p) if p > 0 => accel[p + 1..].to_vec(),
        _ => accel.clone(),
    };
    let name_text: String = name.iter().collect();

    let key = if name_text.encode_utf16().count() == 1 {
        upper_one(name[0]) as i32
    } else if let Some(n) = name_text.strip_prefix('f').and_then(qt_to_int) {
        if (1..=35).contains(&n) {
            key::F1 + n - 1
        } else {
            match lookup(&name_text) {
                Some(code) => code,
                None => return unknown,
            }
        }
    } else {
        match lookup(&name_text) {
            Some(code) => code,
            None => return unknown,
        }
    };
    Combo { key, mods }
}

fn lookup(lower: &str) -> Option<i32> {
    NAMES
        .iter()
        .chain(ALIASES.iter())
        .find(|(_, name)| name.to_lowercase() == lower)
        .map(|(code, _)| *code)
}

/// `QStringView::toInt()`: decimal, surrounding whitespace allowed.
fn qt_to_int(text: &str) -> Option<i32> {
    let t = text.trim_matches(|c: char| c.is_whitespace());
    if t.is_empty() || t.starts_with('+') && t.len() == 1 {
        return None;
    }
    t.parse::<i32>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_read_as_qt_reads_them() {
        assert_eq!(
            KeySequence::from_portable("F2").keys,
            vec![Combo::plain(key::F2)]
        );
        assert_eq!(
            KeySequence::from_portable("Ctrl+Shift+N").keys,
            vec![Combo::new(Mods::CTRL | Mods::SHIFT, 0x4e)]
        );
        assert_eq!(
            KeySequence::from_portable("Ctrl++").keys,
            vec![Combo::new(Mods::CTRL, key::PLUS)]
        );
        assert_eq!(
            KeySequence::from_portable("Ctrl+,").keys,
            vec![Combo::new(Mods::CTRL, key::COMMA)]
        );
        assert!(KeySequence::from_portable("").is_empty());
    }

    #[test]
    fn writing_puts_meta_first() {
        let c = Combo::new(Mods::META | Mods::CTRL | Mods::ALT | Mods::SHIFT, key::F1);
        assert_eq!(c.to_portable(), "Meta+Ctrl+Alt+Shift+F1");
        assert_eq!(
            Combo::new(Mods::KEYPAD | Mods::CTRL, key::UP).to_portable(),
            "Ctrl+Num+Up"
        );
    }
}
