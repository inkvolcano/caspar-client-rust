//! caspar_common::mnemonic in egui: Alt+letter on buttons (clash, Qt::NoFocus,
//! macOS off), the active window only, letters in an open menu, and the
//! underline drawn per platform.
#![cfg(feature = "egui")]

use caspar_common::mnemonic::{self, Os, Place};
use egui::{Context, Event, Key, Modifiers, RawInput};

/// One frame (the textures are dropped as a renderer would take them).
fn run(ctx: &Context, raw: RawInput, f: impl FnMut(&mut egui::Ui)) {
    let mut out = ctx.run_ui(raw, f);
    out.textures_delta.clear();
}

fn key(key: Key, modifiers: Modifiers) -> Vec<Event> {
    vec![
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        },
        Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers,
        },
    ]
}

/// One frame's input; egui reads the modifiers from `ModifiersChanged`.
fn input(events: Vec<Event>, alt: bool) -> RawInput {
    let held = if alt { Modifiers::ALT } else { Modifiers::NONE };
    let mut all = vec![Event::ModifiersChanged(held)];
    all.extend(events);
    RawInput {
        events: all,
        focused: true,
        ..Default::default()
    }
}

/// Runs a frame drawing `buttons` (Qt texts, focusable) in one central
/// panel; returns which were pressed and which has focus.
fn frame(
    ctx: &Context,
    buttons: &[(&str, bool)],
    events: Vec<Event>,
) -> (Vec<usize>, Option<usize>) {
    let mut pressed = Vec::new();
    let mut focus = None;
    let alt = events
        .iter()
        .any(|e| matches!(e, Event::Key { modifiers, .. } if modifiers.alt));
    run(ctx, input(events, alt), |ui| {
        mnemonic::begin_pass(ui.ctx());
        for (i, (text, focusable)) in buttons.iter().enumerate() {
            let make = |t| {
                let b = egui::Button::new(t);
                if *focusable {
                    b
                } else {
                    b.sense(egui::Sense::CLICK)
                }
            };
            let (r, p) = mnemonic::button(ui, make, text, *focusable);
            if p {
                pressed.push(i);
            }
            if r.has_focus() {
                focus = Some(i);
            }
        }
    });
    (pressed, focus)
}

fn press(
    ctx: &Context,
    buttons: &[(&str, bool)],
    k: Key,
    m: Modifiers,
) -> (Vec<usize>, Option<usize>) {
    // A frame to register, the key, then a frame for the focus to land.
    let (p, _) = frame(ctx, buttons, key(k, m));
    let (_, f) = frame(ctx, buttons, Vec::new());
    (p, f)
}

#[test]
fn alt_letter_presses_and_clashes_cycle() {
    let ctx = Context::default();
    mnemonic::set_os(&ctx, Os::Linux);
    let dialog = [("&Delete Now!", true), ("&OK", false)];
    frame(&ctx, &dialog, Vec::new());
    assert_eq!(press(&ctx, &dialog, Key::D, Modifiers::ALT).0, [0]);
    assert_eq!(press(&ctx, &dialog, Key::O, Modifiers::ALT).0, [1]);
    // Shift too: not the mnemonic (Qt: Alt+Shift+O is another key).
    assert!(
        press(&ctx, &dialog, Key::O, Modifiers::ALT | Modifiers::SHIFT)
            .0
            .is_empty()
    );
    // A letter alone is not a mnemonic in a dialog.
    assert!(press(&ctx, &dialog, Key::O, Modifiers::NONE).0.is_empty());

    let clash = [("&Do", true), ("&Delete", true)];
    frame(&ctx, &clash, Vec::new());
    let mut focus = Vec::new();
    for _ in 0..3 {
        let (p, f) = press(&ctx, &clash, Key::D, Modifiers::ALT);
        assert!(p.is_empty(), "a clash clicks nothing");
        focus.push(f);
    }
    assert_eq!(focus, [Some(0), Some(1), Some(0)]);
}

#[test]
fn macos_has_no_mnemonics() {
    let ctx = Context::default();
    mnemonic::set_os(&ctx, Os::Mac);
    let dialog = [("&OK", false)];
    frame(&ctx, &dialog, Vec::new());
    assert!(press(&ctx, &dialog, Key::O, Modifiers::ALT).0.is_empty());
}

#[test]
fn only_the_dialog_on_top_answers() {
    let ctx = Context::default();
    mnemonic::set_os(&ctx, Os::Linux);
    let mut main_pressed = 0;
    let mut dialog_pressed = 0;
    for events in [
        Vec::new(),
        Vec::new(),
        key(Key::O, Modifiers::ALT),
        Vec::new(),
    ] {
        run(&ctx, input(events, false), |ui| {
            mnemonic::begin_pass(ui.ctx());
            if mnemonic::button(ui, egui::Button::new, "&Open", true).1 {
                main_pressed += 1;
            }
            egui::Modal::new(egui::Id::unique("dialog")).show(ui.ctx(), |ui| {
                if mnemonic::button(ui, egui::Button::new, "&OK", false).1 {
                    dialog_pressed += 1;
                }
            });
        });
    }
    assert_eq!((main_pressed, dialog_pressed), (0, 1));
}

#[test]
fn space_triggers_big_and_bold_in_the_open_menu() {
    for (os, want) in [
        (Os::Linux, Some(1)),
        (Os::Windows, Some(1)),
        (Os::Mac, None),
    ] {
        let ctx = Context::default();
        mnemonic::set_os(&ctx, os);
        let mut triggered = None;
        for events in [Vec::new(), key(Key::Space, Modifiers::NONE)] {
            run(&ctx, input(events, false), |ui| {
                mnemonic::begin_pass(ui.ctx());
                let a = ui.button("Show No Activity");
                let b = ui.button(mnemonic::text(
                    ui,
                    "Big & Bold Mode",
                    egui::TextStyle::Button,
                    Place::Menu,
                ));
                let entries = [("Show No Activity", &a), ("Big & Bold Mode", &b)];
                if let Some(i) = mnemonic::menu_letters(ui, &entries) {
                    triggered = Some(i);
                }
            });
        }
        assert_eq!(triggered, want, "{os:?}");
    }
}

#[test]
fn underline_follows_the_platform() {
    let font = egui::FontId::proportional(13.0);
    let job = mnemonic::job("Big & Bold Mode", font.clone(), true);
    assert_eq!(job.text, "Big  Bold Mode");
    let under: Vec<&str> = job
        .sections
        .iter()
        .filter(|s| s.format.underline.width > 0.0)
        .map(|s| &job.text[s.byte_range.start.0..s.byte_range.end.0])
        .collect();
    assert_eq!(under, [" "]);
    let plain = mnemonic::job("&OK", font, false);
    assert_eq!(plain.text, "OK");
    assert!(plain
        .sections
        .iter()
        .all(|s| s.format.underline.width == 0.0));

    // Windows: hidden until Alt is pressed in the window.
    let ctx = Context::default();
    mnemonic::set_os(&ctx, Os::Windows);
    let mut seen = Vec::new();
    for alt in [false, true, false] {
        let raw = input(Vec::new(), alt);
        run(&ctx, raw, |ui| {
            mnemonic::begin_pass(ui.ctx());
            let _ = mnemonic::button(ui, egui::Button::new, "&OK", true);
            seen.push((
                mnemonic::shown(ui, Place::Widget),
                mnemonic::shown(ui, Place::Menu),
            ));
        });
    }
    assert_eq!(seen, [(false, false), (true, true), (true, false)]);
}

/// A window hotkey on a tab's mnemonic key: the press is ambiguous, the
/// hotkey's turn comes first (it does nothing), then the tab's, as the oracle's
/// `tabs hotkey-first` case. The port always gives the hotkey the first turn.
// difference: common/mnemonic-hotkey-turn-order
#[test]
fn a_hotkey_on_a_tab_key_takes_the_first_turn() {
    let ctx = Context::default();
    mnemonic::set_os(&ctx, Os::Linux);
    mnemonic::set_window_actions(&ctx, vec![('A', false)]);
    let tab = |ctx: &Context, events: Vec<Event>| {
        let mut selected = false;
        let alt = !events.is_empty();
        run(ctx, input(events, alt), |ui| {
            mnemonic::begin_pass(ui.ctx());
            let id = egui::Id::unique("tab");
            selected = mnemonic::tab(ui, id, "Q&A Show");
        });
        selected
    };
    assert!(!tab(&ctx, vec![]), "drawn once so the key is known");
    let turns: Vec<bool> = (0..3)
        .map(|_| tab(&ctx, key(Key::A, Modifiers::ALT)))
        .collect();
    assert_eq!(turns, [false, true, false]);
}

/// `ButtonBox::keys(false)` (a modeless dialog that lost the keyboard) leaves
/// its buttons' Alt+letter keys out too: GNOME's "&Close" does not close it.
#[test]
fn an_inactive_button_box_takes_no_alt_letters() {
    use caspar_common::button_box::{ButtonBoxSpec, ButtonLayout, StandardButton};
    use caspar_common::dialog::ButtonBox;
    let spec = ButtonBoxSpec::with_layout(&[StandardButton::Close], ButtonLayout::Gnome);
    let ctx = Context::default();
    mnemonic::set_os(&ctx, Os::Linux);
    let frame = |ctx: &Context, keys: bool, events: Vec<Event>| {
        let mut clicked = None;
        let alt = !events.is_empty();
        run(ctx, input(events, alt), |ui| {
            mnemonic::begin_pass(ui.ctx());
            clicked = ButtonBox::new(&spec).keys(keys).show(ui).clicked;
        });
        clicked
    };
    frame(&ctx, false, vec![]);
    assert_eq!(frame(&ctx, false, key(Key::C, Modifiers::ALT)), None);
    frame(&ctx, true, vec![]);
    assert_eq!(frame(&ctx, true, key(Key::C, Modifiers::ALT)), Some(0));
}

/// A key typed while a submenu is open goes to the submenu (QMenu: the
/// active popup takes the keys): Space with Minimum Height open does not
/// toggle the parent's Big & Bold Mode.
#[test]
fn an_open_submenu_takes_the_letters() {
    use egui::containers::menu::{MenuState, SubMenu};
    for (sub_open, want) in [(false, Some(1)), (true, None)] {
        let ctx = Context::default();
        mnemonic::set_os(&ctx, Os::Linux);
        let mut triggered = None;
        let mut shown = false;
        for events in [Vec::new(), Vec::new(), key(Key::Space, Modifiers::NONE)] {
            run(&ctx, input(events, false), |ui| {
                mnemonic::begin_pass(ui.ctx());
                let menu = ui.button("\u{2261}");
                egui::Popup::menu(&menu).open(true).show(|ui| {
                    let a = ui.button("Show No Activity");
                    let b = ui.button(mnemonic::text(
                        ui,
                        "Big & Bold Mode",
                        egui::TextStyle::Button,
                        Place::Menu,
                    ));
                    let sub = ui.menu_button("Minimum Height", |ui| {
                        shown = true;
                        let _ = ui.button("None");
                    });
                    if sub_open {
                        let id = SubMenu::id_from_widget_id(sub.response.id);
                        MenuState::from_ui(ui, |s, _| s.open_item = Some(id));
                    }
                    let entries = [("Show No Activity", &a), ("Big & Bold Mode", &b)];
                    if let Some(i) = mnemonic::menu_letters(ui, &entries) {
                        triggered = Some(i);
                    }
                });
            });
        }
        assert_eq!(shown, sub_open, "the submenu was drawn");
        assert_eq!(triggered, want, "submenu open: {sub_open}");
    }
}
