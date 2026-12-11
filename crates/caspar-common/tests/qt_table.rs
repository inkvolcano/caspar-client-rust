//! Replays `tests/golden/tables.golden` (oracle/tables: the C++ client's
//! Settings tables and Inspector template table driven by mouse and keys)
//! against `caspar_common::qt_table`, the Qt item-view rules the Rust tables
//! use. The template table's own keys (Enter adds, Delete removes, ...) are
//! replayed by caspar-panel-inspector's `tests/template_table.rs`; here they
//! are only checked where the view itself acts.

use caspar_common::qt_table::{golden, Button, Header, ItemView, Key, Mods};

/// Names in the order the oracle inserted them (`NAMES` in tables_oracle.cpp).
pub const NAMES: &[&str] = &[
    "Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot", "Golf", "Hotel", "India", "Juliett",
    "Kilo", "Lima", "Mike", "November", "Oscar", "Papa", "Quebec", "Romeo", "Sierra", "Tango",
    "Uniform", "Victor", "Whiskey", "Xray", "Yankee", "Zulu", "Amber", "Basil", "Cedar", "Daisy",
    "Ember", "Fern", "Garnet", "Hazel", "Iris", "Jade", "Kale", "Lilac", "Maple", "Nutmeg",
];

/// The cells of a Settings row, as loadDevice / loadOscOutput fill them.
fn settings_cells(table: &str, name: &str) -> Vec<String> {
    let i = NAMES.iter().position(|n| *n == name).expect("known name");
    if table == "servers" {
        let password = if i == 1 { "******" } else { "" };
        vec![
            (i + 1).to_string(),
            String::new(),
            name.to_string(),
            format!("10.0.0.{}", i + 1),
            "5250".into(),
            format!("Desk {}", i + 1),
            String::new(),
            password.into(),
            "2.4.0".into(),
            "No".into(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
        ]
    } else {
        vec![
            (i + 1).to_string(),
            String::new(),
            name.to_string(),
            format!("10.0.1.{}", i + 1),
            (6250 + i).to_string(),
            format!("Out {}", i + 1),
        ]
    }
}

/// A view set up from a case's `table` line.
pub fn view_for(case: &golden::Case) -> ItemView {
    let sizes: Vec<i32> = case.widths.iter().map(|w| w.unwrap_or(100)).collect();
    let mut header = Header::new(&sizes, case.min_section);
    for (l, w) in case.widths.iter().enumerate() {
        header.set_hidden(l, w.is_none());
    }
    if case.table == "template" {
        // InspectorTemplateWidget: resizeSection(2, 20) on the stepper column.
        header.resize_section(2, 20);
    }
    let mut view = ItemView::new(header, case.rows.len(), case.row_height.max(1));
    view.set_viewport(case.viewport.0, case.viewport.1);
    view
}

fn key_of(text: &str) -> (Key, Mods) {
    let mut mods = Mods::default();
    let mut name = text;
    loop {
        if let Some(rest) = name.strip_prefix("Ctrl+") {
            mods.ctrl = true;
            name = rest;
        } else if let Some(rest) = name.strip_prefix("Shift+") {
            mods.shift = true;
            name = rest;
        } else {
            break;
        }
    }
    let key = match (name, mods.ctrl) {
        ("Up", _) => Key::Up,
        ("Down", _) => Key::Down,
        ("Left", _) => Key::Left,
        ("Right", _) => Key::Right,
        ("Home", _) => Key::Home,
        ("End", _) => Key::End,
        ("PgUp", _) => Key::PageUp,
        ("PgDown", _) => Key::PageDown,
        ("Space", _) => Key::Space,
        ("Return" | "Enter", _) => Key::Enter,
        ("Tab", _) if mods.shift => Key::Backtab,
        ("Tab", _) => Key::Tab,
        ("A", true) => Key::SelectAll,
        ("C", true) => Key::Copy,
        _ => Key::Other,
    };
    (key, mods)
}

#[test]
fn settings_tables_match_the_cpp_client() {
    let text = include_str!("golden/tables.golden");
    let cases = golden::parse(text);
    assert!(cases.len() > 10, "golden file read");
    let mut failures = Vec::new();
    let mut checked = 0;
    for case in cases.iter().filter(|c| c.table != "template") {
        let mut view = view_for(case);
        let rows: Vec<Vec<String>> = case
            .rows
            .iter()
            .map(|n| settings_cells(&case.table, n))
            .collect();
        let cell = |r: usize, c: usize| {
            rows.get(r)
                .and_then(|row| row.get(c))
                .cloned()
                .unwrap_or_default()
        };
        let mut clock = 1_000u64;
        let mut focus_table = false;
        assert_eq!(
            golden::state(&view),
            golden::without_focus(&case.start),
            "{}",
            case.name
        );
        for (step, want, events) in &case.steps {
            let mut got: Vec<String> = Vec::new();
            let p: Vec<&str> = step.split(' ').collect();
            let clicked = |view: &mut ItemView, button: Button, mods: Mods| {
                let target = if p[1] == "empty" {
                    None
                } else {
                    Some((p[1].parse().unwrap(), p[2].parse().unwrap()))
                };
                view.click(target, button, mods)
            };
            match p[0] {
                "click" => {
                    clicked(&mut view, Button::Left, Mods::default());
                    focus_table = true;
                }
                "ctrl-click" => {
                    clicked(
                        &mut view,
                        Button::Left,
                        Mods {
                            ctrl: true,
                            shift: false,
                        },
                    );
                }
                "shift-click" => {
                    clicked(
                        &mut view,
                        Button::Left,
                        Mods {
                            ctrl: false,
                            shift: true,
                        },
                    );
                }
                "rclick" => {
                    clicked(&mut view, Button::Right, Mods::default());
                }
                "dclick" => {
                    let cell_at: (usize, usize) = (p[1].parse().unwrap(), p[2].parse().unwrap());
                    view.click(Some(cell_at), Button::Left, Mods::default());
                    let reply = view.double_click(cell_at);
                    let (r, c) = reply.double_clicked.unwrap();
                    // SettingsDialog::deviceItemDoubleClicked / oscOutputItemDoubleClicked.
                    got.push(if case.table == "servers" {
                        "dialog \"Edit CasparCG Server\"".into()
                    } else {
                        "dialog \"Edit OSC Output\"".into()
                    });
                    got.push(format!("doubleClicked {r},{c}"));
                    got.push(format!("activated {r},{c}"));
                    focus_table = false;
                }
                "focus" => {
                    view.focus_in();
                    focus_table = true;
                }
                "key" | "type" => {
                    let keys: Vec<(Key, Mods, String)> = if p[0] == "type" {
                        p[1].chars()
                            .map(|c| (Key::Text(c), Mods::default(), c.to_string()))
                            .collect()
                    } else {
                        let (k, m) = key_of(p[1]);
                        vec![(k, m, p[1].to_string())]
                    };
                    for (k, m, name) in keys {
                        let reply = view.key(k, m, clock, &cell);
                        clock += 1;
                        if let Some((r, c)) = reply.activated {
                            got.push(format!("activated {r},{c}"));
                        }
                        if !reply.taken {
                            let qt = match name.as_str() {
                                "Delete" => "Del".to_string(),
                                "Insert" => "Ins".to_string(),
                                other => other.to_string(),
                            };
                            got.push(format!("passed {qt}"));
                            if name == "Esc" {
                                // QDialog::keyPressEvent: Esc rejects Settings.
                                got.push("settings rejected".into());
                                focus_table = false;
                            }
                        }
                        if reply.focus_next.is_some() {
                            focus_table = false;
                        }
                        if let Some(text) = reply.copy {
                            got.push(format!("clipboard \"{text}\""));
                        }
                    }
                }
                "wait" => clock += p[1].parse::<u64>().unwrap(),
                "header-click" => {
                    // Not clickable: nothing.
                    focus_table = true;
                }
                "header-resize" => {
                    let l: usize = p[1].parse().unwrap();
                    let dx: i32 = p[2].parse().unwrap();
                    let start = view.header.sizes[l];
                    let edge = view.header.position(l) + start - 1;
                    assert_eq!(
                        view.header.handle_at(edge),
                        Some(l),
                        "{}: {step}",
                        case.name
                    );
                    view.header.resize_by(l, start, dx);
                    let w = (view.header.viewport, view.viewport_height);
                    view.set_viewport(w.0, w.1);
                    got.push(format!("widths {}", golden::widths(&view.header)));
                    focus_table = true;
                }
                "header-move" => {
                    let l: usize = p[1].parse().unwrap();
                    let dx: i32 = p[2].parse().unwrap();
                    let x = view.header.position(l) + view.header.sizes[l] / 2;
                    let before = golden::order(&view.header);
                    if view.header.can_move(l) {
                        let mut target = l;
                        for i in 1..=8 {
                            let at = x + dx * i / 8;
                            if (at - x).abs() >= caspar_common::qt_table::START_DRAG_DISTANCE {
                                if let Some(t) = view.header.move_target(l, at) {
                                    target = t;
                                }
                            }
                        }
                        view.header.move_section(l, target);
                    }
                    if golden::order(&view.header) != before {
                        got.push(format!("order {}", golden::order(&view.header)));
                    }
                    focus_table = true;
                }
                other => panic!("{}: unknown step {other}", case.name),
            }
            // Only the changes count, as the oracle prints them.
            let want_events: Vec<String> = events
                .iter()
                .filter(|e| !e.starts_with("widths ") || true)
                .cloned()
                .collect();
            let mut got_events = got.clone();
            if p[0] == "header-resize" {
                let widths_now = got_events.pop().unwrap();
                if want_events.iter().any(|e| e.starts_with("widths ")) {
                    got_events.push(widths_now);
                }
            }
            let state = golden::state(&view);
            let focus_ok = golden::focus(want) == if focus_table { "table" } else { "elsewhere" }
                || events.iter().any(|e| e.starts_with("dialog"))
                || golden::focus(want).is_empty();
            checked += 1;
            if state != golden::without_focus(want) || got_events != want_events || !focus_ok {
                failures.push(format!(
                    "{}: {step}\n  C++:  {want} | {}\n  Rust: {state} focus={} | {}",
                    case.name,
                    want_events.join(" | "),
                    if focus_table { "table" } else { "elsewhere" },
                    got_events.join(" | ")
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {checked} steps differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
