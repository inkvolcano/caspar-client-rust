//! `tools/test-inspectorundo.cpp`, through the panel's mapping of egui keys:
//! which key presses in an Inspector field may start an undo step.

use caspar_panel_inspector::deps::inspector_undo_rules::{key, key_can_edit, Key};
use egui::Key as K;

fn can(k: K) -> bool {
    key_can_edit(Key::from_egui(k, false))
}

#[test]
fn typing_can_edit() {
    assert!(
        can(K::A) && can(K::Num5) && can(K::Space),
        "typing can edit"
    );
}

#[test]
fn deleting_text_can_edit() {
    assert!(
        can(K::Backspace) && can(K::Delete),
        "deleting text can edit"
    );
}

#[test]
fn arrows_step_a_spin_box() {
    assert!(
        can(K::ArrowUp) && can(K::ArrowDown),
        "arrows step a spin box"
    );
}

#[test]
fn enter_confirms_a_field() {
    // egui has one Enter for Return and the keypad's Enter.
    assert!(can(K::Enter), "Enter confirms a field");
}

#[test]
fn playout_keys_never_start_one() {
    assert!(
        !can(K::F1) && !can(K::F2) && !can(K::F12),
        "playout keys never start one"
    );
}

#[test]
fn nor_the_panic_key() {
    assert!(!can(K::Escape), "nor the panic key");
}

#[test]
fn nor_moving_between_fields() {
    assert!(
        !can(K::Tab) && !key_can_edit(Key::from_egui(K::Tab, true)),
        "nor moving between fields"
    );
}

#[test]
fn nor_a_bare_modifier() {
    // egui reports modifiers apart from keys; the codes still say no.
    assert!(
        !key_can_edit(Key(key::SHIFT))
            && !key_can_edit(Key(key::CONTROL))
            && !key_can_edit(Key(key::ALT)),
        "nor a bare modifier"
    );
}
