//! `Common/HotkeyRelease.h`: playout hotkeys that fire when the key is let go
//! instead of when it goes down (Settings > Hotkeys, off by default).
//!
//! Holding the key is a moment to change your mind:
//! - Esc before letting go cancels it, and nothing is sent;
//! - the preview modifier held when letting go sends it to the preview channel
//!   instead (the redirect reads the keyboard when the command runs);
//! - another playout hotkey pressed while holding the first replaces it.
//!
//! Keys and modifiers are Qt's numbers (`Qt::Key`, `Qt::KeyboardModifiers`),
//! which is what the settings store; [`key`] and [`modifier`] name the ones
//! these rules look at.

/// The `Qt::Key` values these rules and their tests use.
pub mod key {
    /// Escape.
    pub const ESCAPE: i32 = 0x0100_0000;
    /// Shift.
    pub const SHIFT: i32 = 0x0100_0020;
    /// Control.
    pub const CONTROL: i32 = 0x0100_0021;
    /// Meta.
    pub const META: i32 = 0x0100_0022;
    /// Alt.
    pub const ALT: i32 = 0x0100_0023;
    /// Alt gr.
    pub const ALT_GR: i32 = 0x0100_1103;
    /// F1.
    pub const F1: i32 = 0x0100_0030;
    /// F2.
    pub const F2: i32 = 0x0100_0031;
    /// A.
    pub const A: i32 = 0x41;
}

/// The `Qt::KeyboardModifier` flags.
pub mod modifier {
    /// None.
    pub const NONE: u32 = 0x0000_0000;
    /// Shift.
    pub const SHIFT: u32 = 0x0200_0000;
    /// Control.
    pub const CONTROL: u32 = 0x0400_0000;
    /// Alt.
    pub const ALT: u32 = 0x0800_0000;
    /// Meta.
    pub const META: u32 = 0x1000_0000;
    /// Keypad.
    pub const KEYPAD: u32 = 0x2000_0000;
    /// Group switch.
    pub const GROUP_SWITCH: u32 = 0x4000_0000;
}

/// `HotkeyRelease::Binding`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    /// Key.
    pub key: i32,
    /// Modifier keys held with the key (`Qt::KeyboardModifiers` bits).
    pub modifiers: u32,
    /// Which action fires.
    pub id: i32,
}

/// `HotkeyRelease::isModifierKey`.
pub fn is_modifier_key(k: i32) -> bool {
    matches!(
        k,
        key::SHIFT | key::CONTROL | key::ALT | key::META | key::ALT_GR
    )
}

/// `HotkeyRelease::match`: the binding a press is, or -1. The keypad flag is
/// not part of a hotkey.
pub fn match_binding(bindings: &[Binding], k: i32, modifiers: u32) -> i32 {
    let wanted = modifiers & !modifier::KEYPAD;
    bindings
        .iter()
        .find(|b| b.key == k && (b.modifiers & !modifier::KEYPAD) == wanted)
        .map_or(-1, |b| b.id)
}

/// `HotkeyRelease::Outcome`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Not a hotkey matter: the event goes on as usual.
    Ignored,
    /// A hotkey is held, waiting for its release.
    Armed,
    /// Part of a held hotkey (a repeat): nothing else sees it.
    Swallowed,
    /// Esc while holding: nothing will fire.
    Cancelled,
    /// Released: run the action.
    Fired,
}

/// `HotkeyRelease::Arming`: the hotkey being held, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arming {
    key: i32,
    armed_id: i32,
}

impl Default for Arming {
    fn default() -> Self {
        Self {
            key: 0,
            armed_id: -1,
        }
    }
}

impl Arming {
    /// Creates an `Arming` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a key press is waiting for its release.
    pub fn is_armed(&self) -> bool {
        self.armed_id >= 0
    }

    /// The action waiting for its key's release.
    pub fn armed_action(&self) -> i32 {
        self.armed_id
    }

    /// The key whose release is awaited.
    pub fn armed_key(&self) -> i32 {
        self.key
    }

    /// A key going down. `binding` is what [`match_binding`] made of it, -1
    /// for nothing.
    pub fn press(&mut self, pressed: i32, auto_repeat: bool, binding: i32) -> Outcome {
        if self.is_armed() {
            if pressed == self.key {
                return Outcome::Swallowed;
            }
            if pressed == key::ESCAPE {
                self.clear();
                return Outcome::Cancelled;
            }
            if is_modifier_key(pressed) {
                return Outcome::Ignored;
            }
            if binding >= 0 && !auto_repeat {
                // Another hotkey while holding: the newer one is meant.
                self.key = pressed;
                self.armed_id = binding;
                return Outcome::Armed;
            }
            return Outcome::Ignored;
        }

        // Held on after Esc: its repeats do not arm it again.
        if binding >= 0 && auto_repeat {
            return Outcome::Swallowed;
        }
        if binding >= 0 {
            self.key = pressed;
            self.armed_id = binding;
            return Outcome::Armed;
        }
        Outcome::Ignored
    }

    /// A key going up. On [`Outcome::Fired`] the second value is the action
    /// to run; otherwise it is -1.
    pub fn release(&mut self, released: i32, auto_repeat: bool) -> (Outcome, i32) {
        if !self.is_armed() || released != self.key {
            return (Outcome::Ignored, -1);
        }
        // Some systems send a release before every repeated press.
        if auto_repeat {
            return (Outcome::Swallowed, -1);
        }
        let fired = self.armed_id;
        self.clear();
        (Outcome::Fired, fired)
    }

    /// The window lost the keyboard: a release that never comes fires
    /// nothing.
    pub fn reset(&mut self) {
        self.clear();
    }

    fn clear(&mut self) {
        self.key = 0;
        self.armed_id = -1;
    }
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-hotkeyrelease.cpp`.

    use super::*;

    #[test]
    fn hotkeys_on_release() {
        // F2 is Play (0), with its Shift+F2 twin for the preview modifier; F1 is Stop (1).
        let bindings = [
            Binding {
                key: key::F2,
                modifiers: modifier::NONE,
                id: 0,
            },
            Binding {
                key: key::F2,
                modifiers: modifier::SHIFT,
                id: 0,
            },
            Binding {
                key: key::F1,
                modifiers: modifier::NONE,
                id: 1,
            },
        ];
        assert_eq!(
            match_binding(&bindings, key::F2, modifier::NONE),
            0,
            "F2 is Play"
        );
        assert_eq!(
            match_binding(&bindings, key::F2, modifier::SHIFT),
            0,
            "Shift+F2 is Play too"
        );
        assert_eq!(
            match_binding(&bindings, key::F2, modifier::CONTROL),
            -1,
            "Ctrl+F2 is nothing"
        );
        assert_eq!(
            match_binding(&bindings, key::F1, modifier::KEYPAD),
            1,
            "the keypad flag is not part of a hotkey"
        );
        assert_eq!(
            match_binding(&bindings, key::A, modifier::NONE),
            -1,
            "an unbound key is nothing"
        );

        // Press and let go: it fires on the release, not the press.
        let mut a = Arming::new();
        assert!(
            a.press(key::F2, false, 0) == Outcome::Armed && a.is_armed(),
            "pressing F2 arms Play"
        );
        assert_eq!(
            a.press(key::F2, true, 0),
            Outcome::Swallowed,
            "holding it repeats nothing"
        );
        assert_eq!(
            a.release(key::F2, true),
            (Outcome::Swallowed, -1),
            "a repeat's release fires nothing"
        );
        assert_eq!(
            a.release(key::F2, false),
            (Outcome::Fired, 0),
            "letting go fires Play"
        );
        assert!(!a.is_armed(), "and nothing is held after");
        assert_eq!(
            a.release(key::F2, false),
            (Outcome::Ignored, -1),
            "a second release fires nothing"
        );

        // Esc while holding: nothing fires, and holding on does not arm it again.
        let mut b = Arming::new();
        b.press(key::F2, false, 0);
        assert!(
            b.press(key::ESCAPE, false, -1) == Outcome::Cancelled && !b.is_armed(),
            "Esc while holding cancels"
        );
        assert!(
            b.press(key::F2, true, 0) == Outcome::Swallowed && !b.is_armed(),
            "the held key's repeats do not arm it again"
        );
        assert_eq!(
            b.release(key::F2, false),
            (Outcome::Ignored, -1),
            "letting go after Esc fires nothing"
        );
        assert_eq!(
            b.press(key::F2, false, 0),
            Outcome::Armed,
            "the next press is a new one"
        );

        // Shift while holding: passed on, so the preview modifier is seen; it fires on release.
        let mut c = Arming::new();
        c.press(key::F2, false, 0);
        assert!(
            c.press(key::SHIFT, false, -1) == Outcome::Ignored && c.is_armed(),
            "Shift while holding goes on to the preview modifier"
        );
        assert!(
            c.release(key::SHIFT, false).0 == Outcome::Ignored && c.is_armed(),
            "and letting go of it changes nothing held"
        );
        assert_eq!(
            c.release(key::F2, false),
            (Outcome::Fired, 0),
            "the release still fires"
        );

        // Another hotkey while holding replaces the first.
        let mut d = Arming::new();
        d.press(key::F2, false, 0);
        assert!(
            d.press(key::F1, false, 1) == Outcome::Armed && d.armed_action() == 1,
            "pressing F1 while holding F2 means Stop"
        );
        assert_eq!(
            d.release(key::F2, false),
            (Outcome::Ignored, -1),
            "letting go of F2 then fires nothing"
        );
        assert_eq!(
            d.release(key::F1, false),
            (Outcome::Fired, 1),
            "letting go of F1 fires Stop"
        );

        // Other keys while holding go on as usual.
        let mut e = Arming::new();
        e.press(key::F2, false, 0);
        assert!(
            e.press(key::A, false, -1) == Outcome::Ignored && e.is_armed(),
            "a plain key while holding goes on and keeps it held"
        );

        // The window losing the keyboard.
        let mut f = Arming::new();
        f.press(key::F2, false, 0);
        f.reset();
        assert_eq!(
            f.release(key::F2, false),
            (Outcome::Ignored, -1),
            "a release after losing focus fires nothing"
        );

        // Nothing held: other keys pass, Esc passes (it may be a hotkey of its own).
        let mut g = Arming::new();
        assert_eq!(
            g.press(key::ESCAPE, false, -1),
            Outcome::Ignored,
            "Esc with nothing held is just Esc"
        );
        assert_eq!(
            g.press(key::ESCAPE, false, 5),
            Outcome::Armed,
            "or a hotkey, if Esc is bound"
        );
    }
}
