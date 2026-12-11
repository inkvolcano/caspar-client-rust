//! The shortcuts module against the golden files `oracle/shortcuts/build.sh`
//! writes from Qt and the original's own code.

use caspar_common::hotkey_release::{match_binding, Arming, Binding, Outcome as R};
use caspar_ui::shortcuts::field::{claims_in, Focus, Scheme};
use caspar_ui::shortcuts::keys::{key_name, Combo, KeySequence};
use caspar_ui::shortcuts::map::{Context, Entry, Outcome, Scope, ShortcutMap};
use caspar_ui::shortcuts::Action;

fn golden(name: &str) -> String {
    let path = format!(
        "{}/tests/golden/shortcuts/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn lines(name: &str) -> Vec<String> {
    golden(name).lines().map(str::to_string).collect()
}

#[test]
fn key_sequences_read_and_write_as_qt() {
    let mut failures = Vec::new();
    for line in lines("keyseq.golden") {
        let (input, rest) = line.split_once('\t').unwrap();
        let seq = KeySequence::from_portable(input);
        let mut got = format!("{}", seq.count());
        for k in &seq.keys {
            got.push_str(&format!("\t0x{:08x}", k.combined() as u32));
        }
        got.push_str(&format!("\t=> {}", seq.to_portable()));
        if got != rest {
            failures.push(format!("{input:?}: want {rest:?} got {got:?}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn every_named_key_round_trips() {
    for line in lines("names.golden") {
        let (code, name) = line.split_once('\t').unwrap();
        let code = i32::from_str_radix(code.trim_start_matches("0x"), 16).unwrap();
        assert_eq!(key_name(code).as_deref(), Some(name));
        assert_eq!(
            KeySequence::from_portable(name).keys,
            [Combo::plain(code)],
            "{name}"
        );
    }
}

/// Every case against real `QLineEdit`s and a `QTextEdit` under `scheme`.
fn check_override(golden_name: &str, scheme: Scheme) {
    let mut failures = Vec::new();
    for line in lines(golden_name) {
        let parts: Vec<&str> = line.split('\t').collect();
        let combo = KeySequence::from_portable(parts[0]).keys[0];
        for (focus, field) in [
            (Focus::LineEdit, parts[1]),
            (Focus::ReadOnlyLineEdit, parts[2]),
            (Focus::TextEdit, parts[3]),
        ] {
            let want = field.ends_with('1');
            if claims_in(scheme, focus, combo) != want {
                failures.push(format!("{} {focus:?}: want {want}", parts[0]));
            }
        }
    }
    assert!(failures.is_empty(), "{scheme:?}: {failures:#?}");
}

/// Qt's base theme (the offscreen platform) uses Windows' keyboard scheme.
#[test]
fn text_fields_claim_what_qt_widgets_claim_on_windows() {
    check_override("override.golden", Scheme::Windows);
}

/// The X11 scheme a Linux desktop gets (xcb under Xvfb).
#[test]
fn text_fields_claim_what_qt_widgets_claim_on_x11() {
    check_override("override-x11.golden", Scheme::X11);
}

fn release_key(text: &str) -> Combo {
    match text.strip_prefix("0x") {
        Some(hex) => Combo::from_combined(i32::from_str_radix(hex, 16).unwrap()),
        None => KeySequence::from_portable(text).keys[0],
    }
}

#[test]
fn hotkey_release_follows_the_original_trace() {
    let mut bindings: Vec<Binding> = Vec::new();
    let mut arming = Arming::default();
    let name = |o: R| format!("{o:?}");
    for (n, line) in lines("release.golden").iter().enumerate() {
        let (input, want) = line.split_once('\t').unwrap();
        let parts: Vec<&str> = input.split(' ').collect();
        let got = match parts[0] {
            "new" => {
                bindings.clear();
                arming = Arming::default();
                "ok".to_string()
            }
            "reset" => {
                arming.reset();
                format!("armed={}", arming.armed_action())
            }
            "bind" => {
                let c = release_key(parts[1]);
                bindings.push(Binding {
                    key: c.key,
                    modifiers: c.mods.0 as u32,
                    id: parts[2].parse().unwrap(),
                });
                "ok".to_string()
            }
            op => {
                let c = release_key(parts[1]);
                let repeat = parts[2] == "1";
                if op == "press" {
                    let binding = match_binding(&bindings, c.key, c.mods.0 as u32);
                    let o = arming.press(c.key, repeat, binding);
                    format!(
                        "match={binding} {} armed={}",
                        name(o),
                        arming.armed_action()
                    )
                } else {
                    let (o, fired) = arming.release(c.key, repeat);
                    format!("{} fired={fired} armed={}", name(o), arming.armed_action())
                }
            }
        };
        assert_eq!(got, want, "line {}: {input}", n + 1);
    }
}

// difference: ui/key-bound-twice-two-hotkeys-or
// difference: ui/panic-double-esc-esc-does-nothing
/// map.golden: actions and shortcuts on a main window, keys sent through Qt.
#[test]
fn the_shortcut_map_decides_as_qt() {
    let mut names: Vec<String> = Vec::new();
    let mut entries: Vec<Entry> = Vec::new();
    let mut map = ShortcutMap::default();
    let mut focus = Focus::Other;
    for line in lines("map.golden") {
        let (input, want) = line.split_once('\t').unwrap();
        let parts: Vec<&str> = input.split(' ').collect();
        match parts[0] {
            "window" => {
                entries.clear();
                names.clear();
                focus = Focus::Other;
                map = ShortcutMap::default();
            }
            "action" | "shortcut" => {
                names.push(parts[1].to_string());
                let action = Action::AssignBank(names.len() as u8);
                let scope = if parts[2] == "app" {
                    Scope::Application
                } else {
                    Scope::Window
                };
                for keys in parts[4..].join(" ").split(';') {
                    entries.push(Entry {
                        sequence: KeySequence::from_portable(keys),
                        action,
                        scope,
                        enabled: parts[3] == "1",
                    });
                }
                map = ShortcutMap::new(entries.clone());
            }
            "focus" => {
                focus = if parts[1] == "lineedit" {
                    Focus::LineEdit
                } else {
                    Focus::Other
                }
            }
            "key" => {
                let combo = KeySequence::from_portable(&parts[1..].join(" ")).keys[0];
                // map_oracle runs offscreen: Windows' keyboard scheme.
                let outcome = if claims_in(Scheme::Windows, focus, combo) {
                    Outcome::NotShortcut
                } else {
                    map.press(combo, Context::default())
                };
                let (fired, widget) = match outcome {
                    Outcome::Fired(Action::AssignBank(i)) => (names[i as usize - 1].clone(), false),
                    Outcome::Fired(_) => unreachable!(),
                    Outcome::Eaten => ("-".to_string(), false),
                    Outcome::NotShortcut => ("-".to_string(), true),
                };
                let (want_fired, want_widget) = want.split_once('\t').unwrap();
                let want_fired = want_fired.trim_start_matches("fired=");
                // An ambiguous QShortcut reports itself but runs nothing.
                let want_fired = if want_fired.starts_with("ambiguous:") {
                    "-"
                } else {
                    want_fired
                };
                // The widget column lists the modifier presses Qt sends first.
                let got_key = want_widget
                    .trim_start_matches("widget=")
                    .split(',')
                    .any(|k| k == combo.to_portable() || k == "Shift+Backtab");
                assert_eq!((fired.as_str(), widget), (want_fired, got_key), "{input}");
            }
            _ => panic!("{input}"),
        }
    }
}
