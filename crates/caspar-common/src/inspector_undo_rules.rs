//! `Common/InspectorUndoRules.h`: which key presses in an Inspector field can
//! be an edit, for Inspector undo.
//!
//! An Inspector edit becomes one undo step per field: the rundown is captured
//! when work on a field starts - a click, or the first key that can change it -
//! and the step is recorded when work moves to another field, another item is
//! selected, or Undo is pressed. Capturing costs a serialisation of the whole
//! rundown, so keys that cannot edit a field must not start one: the playout
//! function keys an operator presses all show long, Escape (the panic key),
//! Tab, and bare modifiers.
//!
//! Keys are Qt's key codes (`Qt::Key`), so a key mapped from any toolkit means
//! what it meant to the original.

/// The `Qt::Key` codes these rules and their tests name.
pub mod key {
    /// Space.
    pub const SPACE: i32 = 0x20;
    /// Key 5.
    pub const KEY_5: i32 = 0x35;
    /// A.
    pub const A: i32 = 0x41;
    /// Escape.
    pub const ESCAPE: i32 = 0x0100_0000;
    /// Tab.
    pub const TAB: i32 = 0x0100_0001;
    /// Backtab.
    pub const BACKTAB: i32 = 0x0100_0002;
    /// Backspace.
    pub const BACKSPACE: i32 = 0x0100_0003;
    /// Return.
    pub const RETURN: i32 = 0x0100_0004;
    /// Enter.
    pub const ENTER: i32 = 0x0100_0005;
    /// Delete.
    pub const DELETE: i32 = 0x0100_0007;
    /// Up.
    pub const UP: i32 = 0x0100_0013;
    /// Down.
    pub const DOWN: i32 = 0x0100_0015;
    /// Shift.
    pub const SHIFT: i32 = 0x0100_0020;
    /// Control.
    pub const CONTROL: i32 = 0x0100_0021;
    /// Meta.
    pub const META: i32 = 0x0100_0022;
    /// Alt.
    pub const ALT: i32 = 0x0100_0023;
    /// Caps lock.
    pub const CAPS_LOCK: i32 = 0x0100_0024;
    /// Num lock.
    pub const NUM_LOCK: i32 = 0x0100_0025;
    /// F1.
    pub const F1: i32 = 0x0100_0030;
    /// F2.
    pub const F2: i32 = 0x0100_0031;
    /// F12.
    pub const F12: i32 = 0x0100_003b;
    /// F35.
    pub const F35: i32 = 0x0100_0052;
    /// Alt gr.
    pub const ALT_GR: i32 = 0x0100_1103;
    /// Unknown.
    pub const UNKNOWN: i32 = 0x01ff_ffff;
}

/// Whether a key press in a field may start an undo step.
pub fn key_can_edit(key: i32) -> bool {
    if (key::F1..=key::F35).contains(&key) {
        return false;
    }

    !matches!(
        key,
        key::ESCAPE
            | key::TAB
            | key::BACKTAB
            | key::SHIFT
            | key::CONTROL
            | key::ALT
            | key::META
            | key::ALT_GR
            | key::CAPS_LOCK
            | key::NUM_LOCK
            | key::UNKNOWN
    )
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-inspectorundo.cpp`: which key presses in an
    //! Inspector field may start an undo step.

    use super::key::*;
    use super::*;

    #[test]
    fn which_keys_can_edit() {
        assert!(
            key_can_edit(A) && key_can_edit(KEY_5) && key_can_edit(SPACE),
            "typing can edit"
        );
        assert!(
            key_can_edit(BACKSPACE) && key_can_edit(DELETE),
            "deleting text can edit"
        );
        assert!(
            key_can_edit(UP) && key_can_edit(DOWN),
            "arrows step a spin box"
        );
        assert!(
            key_can_edit(RETURN) && key_can_edit(ENTER),
            "Enter confirms a field"
        );
        assert!(
            !key_can_edit(F1) && !key_can_edit(F2) && !key_can_edit(F12),
            "playout keys never start one"
        );
        assert!(!key_can_edit(ESCAPE), "nor the panic key");
        assert!(
            !key_can_edit(TAB) && !key_can_edit(BACKTAB),
            "nor moving between fields"
        );
        assert!(
            !key_can_edit(SHIFT) && !key_can_edit(CONTROL) && !key_can_edit(ALT),
            "nor a bare modifier"
        );
    }
}
