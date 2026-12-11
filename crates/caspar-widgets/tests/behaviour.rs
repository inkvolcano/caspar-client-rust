//! Replays `tests/golden/behaviour.txt`, what real Qt 6.4 combo and check
//! boxes did under the keys, the wheel and the mouse
//! (`oracle/widget_behaviour/build.sh`), through the models the widgets run
//! on, and checks every state and signal. The Windows-style cases are the
//! list that drops below the box; the Fusion ones (Linux, macOS) lay the list
//! over it. The wheel sessions are also replayed through the egui widget
//! itself (`combo_box::tests::the_wheel_sessions_qt_recorded_replay_through_the_widget`).
//! Spin boxes have their own oracle (`oracle/number_fields`); their wheel and
//! guard cases here are checked by the widget tests in `src/spin_box.rs`.

use caspar_widgets::check_box::{CheckKey, CheckModel, CheckState};
use caspar_widgets::combo_keys::{ComboKey, ComboModel, Press, MAX_VISIBLE_ITEMS};

const ITEMS: [&str; 14] = [
    "Apple",
    "Banana",
    "Blueberry",
    "Cherry",
    "cherry pie",
    "Date",
    "Elderberry",
    "Fig",
    "Grape",
    "Kiwi",
    "Lemon",
    "Lime",
    "Mango",
    "Melon",
];

struct Case {
    id: String,
    kind: String,
    style: String,
    steps: Vec<(String, String)>,
}

fn cases() -> Vec<Case> {
    let golden = include_str!("golden/behaviour.txt");
    let mut out: Vec<Case> = Vec::new();
    for line in golden.lines() {
        if let Some(rest) = line.strip_prefix("case ") {
            let (id, rest) = rest.split_once(" (").unwrap();
            let (kind, rest) = rest.split_once(", ").unwrap();
            let style = rest.split_once(')').unwrap().0;
            out.push(Case {
                id: id.into(),
                kind: kind.into(),
                style: style.into(),
                steps: Vec::new(),
            });
        } else if let Some((op, state)) = line.trim().split_once(" -> ") {
            out.last_mut()
                .unwrap()
                .steps
                .push((op.into(), state.into()));
        }
    }
    out
}

/// A field of a state line, such as `idx` in `idx=3 text=..`.
fn field<'a>(state: &'a str, name: &str) -> Option<&'a str> {
    state
        .split(' ')
        .find_map(|f| f.strip_prefix(name).and_then(|v| v.strip_prefix('=')))
}

/// The signals that matter to the client (what reaches undo and the server).
fn signals(state: &str) -> Vec<String> {
    let Some(start) = state.find("sig=[") else {
        return Vec::new();
    };
    let end = state[start..].find(']').unwrap() + start;
    state[start + 5..end]
        .split(", ")
        .filter(|s| !s.starts_with("highlighted"))
        .map(str::to_string)
        .collect()
}

fn key_of(op: &str) -> Option<(ComboKey, bool, bool)> {
    Some(match op {
        "down" => (ComboKey::Down, false, false),
        "up" => (ComboKey::Up, false, false),
        "pgdn" => (ComboKey::PageDown, false, false),
        "pgup" => (ComboKey::PageUp, false, false),
        "home" => (ComboKey::Home, false, false),
        "end" => (ComboKey::End, false, false),
        "f4" => (ComboKey::F4, false, false),
        "altdown" => (ComboKey::Down, true, false),
        "altup" => (ComboKey::Up, true, false),
        "ctrldown" => (ComboKey::Down, false, true),
        "ctrlup" => (ComboKey::Up, false, true),
        "space" => (ComboKey::Space, false, false),
        "enter" => (ComboKey::Enter, false, false),
        "esc" => (ComboKey::Escape, false, false),
        "left" | "right" => (ComboKey::Other, false, false),
        _ => return None,
    })
}

#[test]
fn combo_boxes_do_what_qt_did() {
    let mut checked = 0;
    for case in cases().iter().filter(|c| c.kind.contains("combo")) {
        let count = if case.kind.ends_with('3') {
            3
        } else {
            ITEMS.len()
        };
        let fusion = case.style == "Fusion";
        // Windows: at most ten rows below the box; Fusion: every row, over it.
        let visible = if fusion {
            count
        } else {
            count.min(MAX_VISIBLE_ITEMS)
        };
        let guarded = case.kind.starts_with("guarded");
        let entry = |i: usize| ITEMS[i].to_string();
        let mut model = ComboModel::default();
        let mut current = Some(2);
        let mut focus = false;
        let mut now = 10.0;
        for (op, want) in &case.steps {
            let at = format!("{} {op}", case.id);
            let mut got = Vec::new();
            let mut ignored = false;
            let record = |o: caspar_widgets::combo_keys::Outcome, got: &mut Vec<String>| {
                if o.changed {
                    got.push(format!("currentIndexChanged({})", o.activated.unwrap()));
                }
                if let Some(a) = o.activated {
                    got.push(format!("activated({a})"));
                }
                o.ignored
            };
            if op == "focus" {
                focus = true;
            } else if op == "tab" {
                focus = false;
            } else if let Some(text) = op.strip_prefix("t:") {
                for ch in text.chars() {
                    if focus {
                        let t = ch.to_string();
                        let p = Press {
                            key: ComboKey::Other,
                            alt: false,
                            ctrl: false,
                            text: &t,
                        };
                        let o = model.key(&p, &mut current, count, visible, now, &entry);
                        ignored |= record(o, &mut got);
                    }
                }
            } else if let Some(ms) = op.strip_prefix("wait:") {
                now += ms.parse::<f64>().unwrap() / 1000.0;
            } else if let Some(angle) = op.strip_prefix("w:") {
                if !guarded || focus {
                    focus |= !guarded;
                    let o = model.wheel(angle.parse().unwrap(), &mut current, count);
                    record(o, &mut got);
                }
            } else if op == "click" {
                focus = true;
                if !model.open {
                    model.open(current, visible, now, true);
                }
            } else if let Some(row) = op.strip_prefix("row:") {
                let row = row.parse().unwrap();
                model.press_in_list();
                let o = model.release_on(row, &mut current, now);
                record(o, &mut got);
            } else if let Some(row) = op.strip_prefix("hover:") {
                model.pointer_moved(100.0);
                model.hover(row.parse().unwrap());
            } else if let Some(i) = op.strip_prefix("cur:") {
                let i = i.parse().unwrap();
                if current != Some(i) {
                    got.push(format!("currentIndexChanged({i})"));
                }
                current = Some(i);
            } else if let Some((key, alt, ctrl)) = key_of(op) {
                if focus {
                    let p = Press {
                        key,
                        alt,
                        ctrl,
                        text: "",
                    };
                    let o = model.key(&p, &mut current, count, visible, now, &entry);
                    ignored |= record(o, &mut got);
                }
            } else {
                panic!("{at}: unknown op");
            }
            now += 0.02;

            assert_eq!(
                field(want, "idx"),
                Some(current.unwrap().to_string().as_str()),
                "{at}: {want}"
            );
            assert_eq!(field(want, "open") == Some("1"), model.open, "{at}: {want}");
            if model.open {
                assert_eq!(
                    field(want, "hl"),
                    Some(model.highlight.unwrap().to_string().as_str()),
                    "{at}"
                );
                let rows = format!("{}-{}", model.first, model.first + visible - 1);
                assert_eq!(field(want, "rows"), Some(rows.as_str()), "{at}: {want}");
                let popup = field(want, "popup").unwrap();
                let y: i32 = popup.split(',').nth(1).unwrap().parse().unwrap();
                assert_eq!(
                    y <= 0,
                    fusion,
                    "{at}: the list is below the box only in the Windows style"
                );
            }
            assert_eq!(field(want, "focus") == Some("1"), focus, "{at}: {want}");
            assert_eq!(signals(want), got, "{at}: {want}");
            let to_parent = want.contains("parent-got:Return")
                || want.contains("parent-got:Esc")
                || want.contains("parent-got:Left")
                || want.contains("parent-got:Right")
                || want.contains("parent-got:Control");
            assert_eq!(to_parent, ignored, "{at}: {want}");
            checked += 1;
        }
    }
    assert!(checked > 150, "only {checked} steps");
}

#[test]
fn check_boxes_do_what_qt_did() {
    let mut checked = 0;
    for case in cases()
        .iter()
        .filter(|c| c.kind == "check" || c.kind == "tristate")
    {
        let mut model = CheckModel::default();
        let mut state = CheckState::Unchecked;
        let tristate = case.kind == "tristate";
        let mut focus = false;
        for (op, want) in &case.steps {
            let at = format!("{} {op}", case.id);
            let mut got = Vec::new();
            let mut to_parent = false;
            let toggle = |state: &mut CheckState, got: &mut Vec<String>| {
                let before = *state;
                *state = state.next(tristate);
                if before.is_checked() != state.is_checked() {
                    got.push(format!("toggled({})", u8::from(state.is_checked())));
                }
                got.push(format!("stateChanged({})", *state as u8));
                got.push(format!("clicked({})", u8::from(state.is_checked())));
            };
            let mut key =
                |k: CheckKey, focus: &mut bool, state: &mut CheckState, got: &mut Vec<String>| {
                    match model.key_down(k) {
                        caspar_widgets::check_box::KeyAction::Press => {}
                        caspar_widgets::check_box::KeyAction::FocusPrevious
                        | caspar_widgets::check_box::KeyAction::FocusNext => *focus = false,
                        caspar_widgets::check_box::KeyAction::Ignored => return true,
                    }
                    if model.key_up(k) {
                        toggle(state, got);
                    }
                    false
                };
            match op.as_str() {
                "focus" => focus = true,
                "tab" => focus = false,
                "click" | "clicktext" => {
                    focus = true;
                    toggle(&mut state, &mut got);
                }
                "clickfar" => focus = true,
                "space" => to_parent = key(CheckKey::Space, &mut focus, &mut state, &mut got),
                "spacedown" => {
                    model.key_down(CheckKey::Space);
                }
                "spaceup" => {
                    if model.key_up(CheckKey::Space) {
                        toggle(&mut state, &mut got);
                    }
                }
                "enter" => to_parent = key(CheckKey::Enter, &mut focus, &mut state, &mut got),
                "esc" => to_parent = key(CheckKey::Escape, &mut focus, &mut state, &mut got),
                "t:x" => to_parent = key(CheckKey::Other, &mut focus, &mut state, &mut got),
                "up" => to_parent = key(CheckKey::Up, &mut focus, &mut state, &mut got),
                "down" => to_parent = key(CheckKey::Down, &mut focus, &mut state, &mut got),
                "left" => to_parent = key(CheckKey::Left, &mut focus, &mut state, &mut got),
                "right" => to_parent = key(CheckKey::Right, &mut focus, &mut state, &mut got),
                _ => panic!("{at}: unknown op"),
            }
            assert_eq!(
                field(want, "state"),
                Some((state as u8).to_string().as_str()),
                "{at}: {want}"
            );
            assert_eq!(
                field(want, "down") == Some("1"),
                model.down(),
                "{at}: {want}"
            );
            assert_eq!(field(want, "focus") == Some("1"), focus, "{at}: {want}");
            assert_eq!(signals(want), got, "{at}: {want}");
            assert_eq!(want.contains("parent-got:"), to_parent, "{at}: {want}");
            checked += 1;
        }
    }
    assert!(checked > 20, "only {checked} steps");
}
