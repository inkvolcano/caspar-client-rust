//! The window shortcuts under other keyboard layouts, against Qt (item 279).
//!
//! `oracle/keyboard_layouts/build.sh` presses every key of the main block,
//! the function keys and the editing keys as X key codes under US, French
//! and Belgian AZERTY, German and Swiss QWERTZ, US Dvorak, Swedish and
//! Norwegian layouts, with Ctrl, Shift, Alt and AltGr, on a Qt window holding
//! the client's shortcuts, and records the keysym, the modifiers Qt saw, the
//! key event the focused widget got and the shortcut that fired.
//!
//! Here each press is turned into what eframe sends for it (egui-winit's
//! rule: the layout's key, else the key at that position on a US keyboard,
//! with winit's modifiers) and played through the client's [`Keyboard`]
//! with the window active and the rundown focused. The same shortcut must
//! fire, and where none does the key the widget gets must be the key Qt
//! delivers, apart from the presses listed in [`KNOWN`].

use std::collections::BTreeMap;

use caspar_ui::config::Config;
use caspar_ui::menu::menu_bar;
use caspar_ui::shortcuts::field::Focus;
use caspar_ui::shortcuts::map::{Context, Scope};
use caspar_ui::shortcuts::{hotkeys, key_events, modifier_changes, Effect, Keyboard, Situation};
use eframe::egui::{self, Key, Modifiers};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Presses where the window does differently from Qt, with the reason.
const KNOWN: &[(&str, &str)] = &[(
    "de | 51 | Ctrl+Shift",
    "egui does not say what the German #/' key is without Shift, so the key at \
     that place on a US keyboard (\\) stands in, which makes Ctrl+Shift+\\ \
     (Split Vertical); Qt tries Ctrl+Shift+# (possible_keys)",
)];

fn keyboard() -> Keyboard {
    let mut config = Config::new();
    hotkeys::restore_defaults(&mut config);
    Keyboard::new(&config, &menu_bar())
}

/// The window's and the application's shortcuts that are on by default:
/// what the oracle registers on its Qt window.
fn shortcut_list() -> String {
    let k = keyboard();
    let mut keys: Vec<String> = k
        .map()
        .entries()
        .iter()
        .filter(|e| e.enabled && matches!(e.scope, Scope::Window | Scope::Application))
        .filter(|e| e.sequence.count() == 1)
        .map(|e| e.sequence.to_portable())
        .collect();
    keys.sort();
    keys.dedup();
    format!(
        "# The client's single-key window shortcuts, for layout_oracle.\n\
         # Written by crates/caspar-ui/tests/keyboard_layouts.rs (UPDATE_LAYOUT_SHORTCUTS=1).\n{}\n",
        keys.join("\n")
    )
}

#[test]
fn the_oracle_registers_the_client_shortcuts() {
    let path = format!("{ROOT}/oracle/keyboard_layouts/shortcuts.txt");
    let wanted = shortcut_list();
    if std::env::var_os("UPDATE_LAYOUT_SHORTCUTS").is_some() {
        std::fs::write(&path, &wanted).expect("write");
    }
    let have = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(
        have, wanted,
        "shortcuts.txt is out of date: run with UPDATE_LAYOUT_SHORTCUTS=1, then oracle/keyboard_layouts/build.sh"
    );
}

/// egui-winit's `key_from_key_code` for the X key codes the oracle presses
/// (evdev code + 8, US positions).
fn physical(code: u32) -> Option<Key> {
    use Key::*;
    const ROW: [(u32, Key); 47] = [
        (10, Num1),
        (11, Num2),
        (12, Num3),
        (13, Num4),
        (14, Num5),
        (15, Num6),
        (16, Num7),
        (17, Num8),
        (18, Num9),
        (19, Num0),
        (20, Minus),
        (21, Equals),
        (24, Q),
        (25, W),
        (26, E),
        (27, R),
        (28, T),
        (29, Y),
        (30, U),
        (31, I),
        (32, O),
        (33, P),
        (34, OpenBracket),
        (35, CloseBracket),
        (38, A),
        (39, S),
        (40, D),
        (41, F),
        (42, G),
        (43, H),
        (44, J),
        (45, K),
        (46, L),
        (47, Semicolon),
        (48, Quote),
        (49, Backtick),
        (51, Backslash),
        (52, Z),
        (53, X),
        (54, C),
        (55, V),
        (56, B),
        (57, N),
        (58, M),
        (59, Comma),
        (60, Period),
        (61, Slash),
    ];
    const SPECIAL: [(u32, Key); 21] = [
        (9, Escape),
        (67, F1),
        (68, F2),
        (69, F3),
        (70, F4),
        (71, F5),
        (72, F6),
        (73, F7),
        (74, F8),
        (75, F9),
        (76, F10),
        (95, F11),
        (96, F12),
        (110, Home),
        (115, End),
        (118, Insert),
        (119, Delete),
        (36, Enter),
        (111, ArrowUp),
        (116, ArrowDown),
        (113, ArrowLeft),
    ];
    ROW.iter()
        .chain(SPECIAL.iter())
        .chain([(114, ArrowRight)].iter())
        .find(|(c, _)| *c == code)
        .map(|(_, k)| *k)
}

/// winit's logical key from the keysym, as egui-winit's `key_from_winit_key`
/// reads it: a named key, or the character's egui key; dead keys and
/// characters egui has no key for give nothing.
fn logical(keysym: u32) -> Option<Key> {
    let named = match keysym {
        0xff1b => Some(Key::Escape),
        0xffbe..=0xffc9 => Key::from_name(&format!("F{}", keysym - 0xffbe + 1)),
        0xff50 => Some(Key::Home),
        0xff57 => Some(Key::End),
        0xff63 => Some(Key::Insert),
        0xffff => Some(Key::Delete),
        0xff0d => Some(Key::Enter),
        0xff51 => Some(Key::ArrowLeft),
        0xff52 => Some(Key::ArrowUp),
        0xff53 => Some(Key::ArrowRight),
        0xff54 => Some(Key::ArrowDown),
        0xff09 | 0xfe20 => Some(Key::Tab),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    let c = match keysym {
        0x20..=0x7e | 0xa0..=0xff => char::from_u32(keysym),
        0x0100_0000..=0x0110_ffff => char::from_u32(keysym - 0x0100_0000),
        _ => None,
    }?;
    Key::from_name(&c.to_string())
}

struct Press {
    line: String,
    layout: String,
    code: u32,
    keysym: u32,
    qt_mods: String,
    event: String,
    fired: String,
}

fn presses() -> Vec<Press> {
    let text = std::fs::read_to_string(format!(
        "{}/tests/golden/keyboard_layouts.txt",
        env!("CARGO_MANIFEST_DIR")
    ))
    .expect("golden");
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split(" | ").map(str::trim).collect();
            Press {
                line: format!("{} | {} | {}", f[0], f[1], f[2]),
                layout: f[0].to_string(),
                code: f[1].parse().expect("code"),
                keysym: u32::from_str_radix(f[3], 16).expect("keysym"),
                qt_mods: f[4].to_string(),
                event: f[5].to_string(),
                fired: f[6].to_string(),
            }
        })
        .collect()
}

/// What the client does with one press: the shortcut fired (as its keys)
/// and the key the focused widget gets.
fn play(
    k: &mut Keyboard,
    by_action: &BTreeMap<String, Vec<String>>,
    p: &Press,
) -> (String, String) {
    let at = Situation {
        context: Context::default(),
        focus: Focus::Other,
        split_view: false,
        now_ms: 0,
    };
    let mut modifiers = Modifiers::NONE;
    modifiers.shift = p.qt_mods.contains('S');
    // Qt's Ctrl is the Command key on macOS.
    let ctrl = p.qt_mods.contains('C');
    modifiers.ctrl = ctrl && !cfg!(target_os = "macos");
    modifiers.mac_cmd = ctrl && cfg!(target_os = "macos");
    modifiers.command = ctrl;
    modifiers.alt = p.qt_mods.contains('A');
    let Some(key) = logical(p.keysym).or_else(|| physical(p.code)) else {
        return ("-".into(), "-".into());
    };
    let press = |pressed| egui::Event::Key {
        key,
        physical_key: physical(p.code),
        pressed,
        repeat: false,
        modifiers,
    };
    let mut last = Modifiers::NONE;
    let mut events = key_events(&[press(true), press(false)], &mut last);
    modifier_changes(&mut last, Modifiers::NONE, &mut events);
    let mut fired = Vec::new();
    let mut delivered = String::from("-");
    let also = caspar_ui::shortcuts::egui_input::possible_keys(&press(true));
    for e in events {
        let is_own = e.pressed && e.key == events_key(key, modifiers);
        let effects = if is_own {
            k.key_with(e, &also, at)
        } else {
            k.key(e, at)
        };
        for effect in effects {
            match effect {
                Effect::Run { action, .. } => {
                    let name = format!("{action:?}");
                    fired.push(by_action.get(&name).cloned().unwrap_or_else(|| vec![name]));
                }
                Effect::ToWidget(combo) if is_own => delivered = combo.to_portable(),
                _ => {}
            }
        }
    }
    let fired = match fired.as_slice() {
        [] => "-".to_string(),
        [one] => one.join(" or "),
        many => format!("{many:?}"),
    };
    (fired, delivered)
}

fn events_key(key: Key, modifiers: Modifiers) -> i32 {
    caspar_ui::shortcuts::egui_input::qt_key_with(key, modifiers).unwrap_or(-1)
}

// difference: ui/layout-keys-without-egui-key
// difference: ui/azerty-banks-without-shift
#[test]
fn every_layout_fires_what_qt_fires() {
    let mut k = keyboard();
    let mut by_action: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for e in k.map().entries() {
        by_action
            .entry(format!("{:?}", e.action))
            .or_default()
            .push(e.sequence.to_portable());
    }
    let mut known: BTreeMap<String, &str> =
        KNOWN.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    for layout in ["fr", "be"] {
        for code in 10..=18 {
            known.insert(
                format!("{layout} | {code} | Ctrl+Shift"),
                "AZERTY: egui sends Shift+& as the 1 key, as it sends US Shift+2 (@, \
                 which egui has no key for); the banks are Ctrl+& there instead",
            );
        }
    }
    let mut differ = Vec::new();
    let mut stale = Vec::new();
    let mut fallback = Vec::new();
    let all = presses();
    assert!(all.len() > 1000, "only {} presses", all.len());
    for p in &all {
        let (fired, delivered) = play(&mut k, &by_action, p);
        let fired_ok = if p.fired == "-" {
            fired == "-"
        } else {
            fired.split(" or ").any(|s| s == p.fired)
        };
        let delivered_ok =
            p.fired != "-" || p.event == "-" || !widget_key(&p.event) || delivered == p.event;
        let same = fired_ok && delivered_ok;
        // egui-winit's own rule: a character egui has no key for (é, ç, «,
        // $) is sent as the key at that place on a US keyboard. Qt does that
        // only for non-Latin layouts with Ctrl held. DIFFERENCES.md
        // ui/layout-keys-without-egui-key.
        if !same && logical(p.keysym).is_none() && physical(p.code).is_some() {
            fallback.push(format!(
                "{}: Qt fired {}, the client fired {fired}",
                p.line, p.fired
            ));
            continue;
        }
        match (same, known.contains_key(&p.line)) {
            (false, false) => differ.push(format!(
                "{}: Qt fired {} (widget got {}), the client fired {fired} (widget got {delivered})",
                p.line, p.fired, p.event
            )),
            (true, true) => stale.push(p.line.clone()),
            _ => {}
        }
        let _ = &p.layout;
    }
    assert!(
        differ.is_empty(),
        "{} of {} presses differ from Qt:\n{}",
        differ.len(),
        all.len(),
        differ.join("\n")
    );
    assert!(
        stale.is_empty(),
        "known differences now the same: {stale:?}"
    );
    if std::env::var_os("LAYOUT_FALLBACKS").is_some() {
        eprintln!("{}", fallback.join("\n"));
    }
    // Every layout but US and Dvorak has characters egui has no key for.
    assert!(
        fallback.len() < all.len() / 5,
        "{} fallbacks",
        fallback.len()
    );
}

/// A key the client's widgets act on (the rundown's Ctrl+letters, Del,
/// arrows, Return, Esc, the function keys): its name is a letter or a word.
/// egui has no keys for most other characters (`@`, `$`, `É`), so for those
/// only the shortcut decision is compared.
fn widget_key(event: &str) -> bool {
    let name = event.rsplit('+').next().unwrap_or("");
    let name = if name.is_empty() { "+" } else { name };
    name.len() > 1 && name.chars().all(|c| c.is_ascii_alphanumeric())
        || name.len() == 1 && name.chars().all(|c| c.is_ascii_uppercase())
}
