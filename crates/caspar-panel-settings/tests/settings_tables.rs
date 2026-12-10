//! The Settings Servers and OSC outputs tables driven in egui frames, step
//! by step as `oracle/tables` drove the C++ client's SettingsDialog, and
//! compared with what the C++ tables did (caspar-common's
//! `tests/golden/tables.golden`, the `servers:` and `osc:` cases).
//!
//! Each step is real input (pointer presses, key and text events) through
//! `SettingsDialog::ui`. Compared per step: the current cell, the selection,
//! scrolling, the dialog that opened (closed again as the oracle closes it),
//! keys the table passed on, Esc closing Settings, the clipboard, and the
//! column widths and order.

use caspar_common::qt_table::{golden, ItemView};
use caspar_common::qt_table_ui;
use caspar_panel_settings::host::{DeviceModel, OscOutputModel, SettingsBackend};
use caspar_panel_settings::mock::{MemoryBackend, RecordingServices};
use caspar_panel_settings::rules::{CommonLayoutRules, CommonPanels};
use caspar_panel_settings::settings_dialog::{Env, Outcome, SettingsDialog};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect};

/// Names in the order the oracle inserted them (`NAMES` in tables_oracle.cpp).
const NAMES: &[&str] = &[
    "Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot", "Golf", "Hotel", "India", "Juliett",
    "Kilo", "Lima", "Mike", "November", "Oscar", "Papa", "Quebec", "Romeo", "Sierra", "Tango",
    "Uniform", "Victor", "Whiskey", "Xray", "Yankee", "Zulu", "Amber", "Basil", "Cedar", "Daisy",
    "Ember", "Fern", "Garnet", "Hazel", "Iris", "Jade", "Kale", "Lilac", "Maple", "Nutmeg",
];

struct Harness {
    ctx: egui::Context,
    dialog: SettingsDialog,
    backend: MemoryBackend,
    services: RecordingServices,
    servers: bool,
    time: f64,
    passed: Vec<String>,
    outcome: Option<Outcome>,
    clipboard: Option<String>,
}

fn key_name(key: Key, m: Modifiers) -> String {
    let mut name = String::new();
    if m.command {
        name.push_str("Ctrl+");
    }
    if m.shift {
        name.push_str("Shift+");
    }
    name.push_str(match key {
        Key::ArrowUp => "Up",
        Key::ArrowDown => "Down",
        Key::ArrowLeft => "Left",
        Key::ArrowRight => "Right",
        Key::PageUp => "PgUp",
        Key::PageDown => "PgDown",
        Key::Delete => "Del",
        Key::Escape => "Esc",
        Key::Backspace => "Backspace",
        Key::Insert => "Ins",
        Key::Enter => "Return",
        other => other.name(),
    });
    name
}

impl Harness {
    fn new(table: &str, rows: &[String]) -> Self {
        let mut backend = MemoryBackend::new();
        let servers = table == "servers";
        // getDevice / getOscOutput list by name: insert in that order.
        for name in rows {
            let i = NAMES.iter().position(|n| n == name).expect("known name");
            if servers {
                backend.insert_device(&DeviceModel {
                    name: name.clone(),
                    address: format!("10.0.0.{}", i + 1),
                    port: 5250,
                    password: if i == 1 {
                        "secret".into()
                    } else {
                        String::new()
                    },
                    description: format!("Desk {}", i + 1),
                    version: "2.4.0".into(),
                    shadow: "No".into(),
                    ..DeviceModel::default()
                });
            } else {
                backend.insert_osc_output(&OscOutputModel {
                    id: 0,
                    name: name.clone(),
                    address: format!("10.0.1.{}", i + 1),
                    port: 6250 + i as i32,
                    description: format!("Out {}", i + 1),
                });
            }
        }
        let mut services = RecordingServices::default();
        let dialog = {
            let mut env = Env {
                backend: &mut backend,
                services: &mut services,
                rules: &CommonLayoutRules,
                panels: &CommonPanels,
            };
            SettingsDialog::open(&mut env, if servers { "Servers" } else { "Control" })
        };
        let mut h = Self {
            ctx: egui::Context::default(),
            dialog,
            backend,
            services,
            servers,
            time: 10.0,
            passed: Vec::new(),
            outcome: None,
            clipboard: None,
        };
        h.frame(Vec::new());
        h.frame(Vec::new());
        h
    }

    fn id(&self) -> egui::Id {
        egui::Id::unique(if self.servers {
            "settings-servers"
        } else {
            "settings-osc-outputs"
        })
    }

    fn view(&self) -> ItemView {
        if self.servers {
            self.dialog.device_view()
        } else {
            self.dialog.osc_view()
        }
        .cloned()
        .expect("the table was drawn")
    }

    fn frame(&mut self, mut events: Vec<Event>) {
        if self.outcome.is_some() {
            return;
        }
        self.time += 0.016;
        let modifiers = events
            .iter()
            .find_map(|e| match e {
                Event::Key { modifiers, .. } | Event::PointerButton { modifiers, .. } => {
                    Some(*modifiers)
                }
                _ => None,
            })
            .unwrap_or_default();
        events.insert(0, Event::ModifiersChanged(modifiers));
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 900.0))),
            time: Some(self.time),
            focused: true,
            events,
            ..Default::default()
        };
        let dialog = &mut self.dialog;
        let backend = &mut self.backend;
        let services = &mut self.services;
        let mut passed = Vec::new();
        let mut outcome = Outcome::Open;
        let mut output = self.ctx.run_ui(raw, |ui| {
            let mut env = Env {
                backend,
                services,
                rules: &CommonLayoutRules,
                panels: &CommonPanels,
            };
            outcome = dialog.ui(ui, &mut env);
            ui.input(|i| {
                for e in &i.events {
                    if let Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } = e
                    {
                        passed.push(format!("passed {}", key_name(*key, *modifiers)));
                    }
                }
            });
        });
        output.textures_delta.clear();
        for command in &output.platform_output.commands {
            if let egui::OutputCommand::CopyText(text) = command {
                self.clipboard = Some(text.clone());
            }
        }
        self.passed.extend(passed);
        if outcome != Outcome::Open {
            self.outcome = Some(outcome);
        }
    }

    fn press(&mut self, at: Pos2, button: PointerButton, modifiers: Modifiers) {
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![Event::PointerButton {
            pos: at,
            button,
            pressed: true,
            modifiers,
        }]);
        self.frame(vec![Event::PointerButton {
            pos: at,
            button,
            pressed: false,
            modifiers,
        }]);
    }

    /// The oracle waits a double-click interval after each click step.
    fn pause(&mut self) {
        self.time += 0.45;
        self.frame(Vec::new());
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let mut events = vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }];
        if modifiers.command && key == Key::C {
            events.push(Event::Copy);
        }
        if modifiers.command && key == Key::V {
            events.push(Event::Paste(String::new()));
        }
        if modifiers.command && key == Key::X {
            events.push(Event::Cut);
        }
        if key == Key::Space && !modifiers.command {
            events.push(Event::Text(" ".into()));
        }
        self.frame(events);
        self.frame(Vec::new());
    }
}

fn parse_key(text: &str) -> (Key, Modifiers) {
    let mut m = Modifiers::NONE;
    let mut name = text;
    loop {
        if let Some(rest) = name.strip_prefix("Ctrl+") {
            m.command = true;
            m.ctrl = true;
            name = rest;
        } else if let Some(rest) = name.strip_prefix("Shift+") {
            m.shift = true;
            name = rest;
        } else {
            break;
        }
    }
    let key = match name {
        "Up" => Key::ArrowUp,
        "Down" => Key::ArrowDown,
        "Left" => Key::ArrowLeft,
        "Right" => Key::ArrowRight,
        "PgUp" => Key::PageUp,
        "PgDown" => Key::PageDown,
        "Return" | "Enter" => Key::Enter,
        "Esc" => Key::Escape,
        other => Key::from_name(other).unwrap_or_else(|| panic!("key {other}")),
    };
    (key, m)
}

fn p0(step: &str) -> &str {
    step.split(' ').next().unwrap_or("")
}

#[test]
fn the_settings_tables_match_the_cpp_client() {
    let cases = golden::parse(include_str!(
        "../../caspar-common/tests/golden/tables.golden"
    ));
    let mut failures = Vec::new();
    let mut checked = 0;
    for case in cases
        .iter()
        .filter(|c| c.table == "servers" || c.table == "osc")
    {
        let mut h = Harness::new(&case.table, &case.rows);
        let id = h.id();
        let mut widths = golden::widths(&h.view().header);
        let mut order = golden::order(&h.view().header);
        assert_eq!(
            widths,
            golden::widths(&{
                let mut v = h.view();
                v.header.sizes = case.widths.iter().map(|w| w.unwrap_or(150)).collect();
                v.header
            }),
            "{}: starting widths",
            case.name
        );
        // The tables' viewports are the C++ ones (535 px wide trees).
        let viewport = (h.view().header.viewport, h.view().viewport_height);
        let mut focus_known = true;
        for (step, want, events) in &case.steps {
            if matches!(
                p0(step),
                "click" | "ctrl-click" | "shift-click" | "rclick" | "focus"
            ) {
                focus_known = true;
            }
            h.passed.clear();
            h.clipboard = None;
            // The window's FocusReturn gives the focus back, after a dialog,
            // to the widget that had it (a press on the table gave it there).
            let focus_before = if matches!(
                p0(step),
                "click" | "dclick" | "ctrl-click" | "shift-click" | "rclick"
            ) {
                Some(id)
            } else {
                h.ctx.memory(|m| m.focused())
            };
            let mut got: Vec<String> = Vec::new();
            let p: Vec<&str> = step.split(' ').collect();
            let cell = |h: &Harness| -> Pos2 {
                if p[1] == "empty" {
                    let (_, body) = qt_table_ui::geometry(&h.ctx, id).expect("drawn");
                    Pos2::new(body.center().x, body.bottom() - 3.0)
                } else {
                    qt_table_ui::cell_centre(
                        &h.ctx,
                        id,
                        &h.view(),
                        p[1].parse().unwrap(),
                        p[2].parse().unwrap(),
                    )
                    .expect("cell on screen")
                }
            };
            let mods = match p[0] {
                "ctrl-click" => Modifiers::COMMAND,
                "shift-click" => Modifiers::SHIFT,
                _ => Modifiers::NONE,
            };
            match p[0] {
                "click" | "ctrl-click" | "shift-click" => {
                    let at = cell(&h);
                    h.press(at, PointerButton::Primary, mods);
                    h.pause();
                }
                "rclick" => {
                    let at = cell(&h);
                    h.press(at, PointerButton::Secondary, mods);
                    h.pause();
                }
                "dclick" => {
                    let at = cell(&h);
                    h.press(at, PointerButton::Primary, mods);
                    h.press(at, PointerButton::Primary, mods);
                    h.pause();
                }
                "key" => {
                    let (k, m) = parse_key(p[1]);
                    h.key(k, m);
                    if p[1] == "Enter" {
                        // Key::Enter stands for both Qt's Return and Enter.
                        for e in &mut h.passed {
                            if e == "passed Return" {
                                *e = "passed Enter".into();
                            }
                        }
                    }
                }
                "type" => {
                    for c in p[1].chars() {
                        h.frame(vec![Event::Text(c.to_string())]);
                    }
                    h.frame(Vec::new());
                }
                "wait" => {
                    h.time += p[1].parse::<f64>().unwrap() / 1000.0;
                    h.frame(Vec::new());
                }
                "focus" => {
                    h.ctx.memory_mut(|m| m.request_focus(id));
                    h.frame(Vec::new());
                    h.frame(Vec::new());
                }
                "header-click" | "header-resize" | "header-move" => {
                    let (header, _) = qt_table_ui::geometry(&h.ctx, id).expect("drawn");
                    let l: usize = p[1].parse().unwrap();
                    let view = h.view();
                    let x0 = header.left() + view.header.position(l) as f32 - view.left as f32;
                    let x = match p[0] {
                        "header-resize" => x0 + view.header.shown_size(l) as f32 - 1.0,
                        _ => x0 + view.header.shown_size(l) as f32 / 2.0,
                    };
                    let y = header.center().y;
                    let dx: f32 = p.get(2).map(|d| d.parse().unwrap()).unwrap_or(0.0);
                    let button = |pos, pressed| Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    };
                    h.frame(vec![Event::PointerMoved(Pos2::new(x, y))]);
                    h.frame(vec![button(Pos2::new(x, y), true)]);
                    for i in 1..=8 {
                        h.frame(vec![Event::PointerMoved(Pos2::new(
                            x + dx * i as f32 / 8.0,
                            y,
                        ))]);
                    }
                    h.frame(vec![button(Pos2::new(x + dx, y), false)]);
                    h.frame(Vec::new());
                    h.pause();
                }
                other => panic!("{}: unknown step {other}", case.name),
            }
            let mut dialog_open = false;
            if let Some(title) = h.dialog.child_title() {
                got.push(format!("dialog \"{title}\""));
                h.dialog.reject_child();
                dialog_open = true;
                h.frame(Vec::new());
                if let Some(back) = focus_before {
                    h.ctx.memory_mut(|m| m.request_focus(back));
                    h.frame(Vec::new());
                }
            }
            for e in &h.passed {
                if !got.contains(e) {
                    got.push(e.clone());
                }
            }
            if h.outcome == Some(Outcome::Cancelled) {
                got.push("settings rejected".into());
            }
            if let Some(text) = h.clipboard.take() {
                got.push(format!("clipboard \"{text}\""));
            }
            let view = h.view();
            assert_eq!(
                (view.header.viewport, view.viewport_height),
                viewport,
                "{}: viewport",
                case.name
            );
            if golden::widths(&view.header) != widths {
                widths = golden::widths(&view.header);
                got.push(format!("widths {widths}"));
            }
            if golden::order(&view.header) != order {
                order = golden::order(&view.header);
                got.push(format!("order {order}"));
            }
            let focus = h.ctx.memory(|m| m.focused()) == Some(id);
            // egui moves the focus on Tab and leaves the key in the input;
            // Qt's focus chain uses it up. Same outcome.
            got.retain(|e| focus || (e != "passed Tab" && e != "passed Shift+Tab"));
            // A double click's own signals, and Enter's activated(), have no
            // receiver in the dialog but the edit dialog: not compared.
            let want_events: Vec<String> = events
                .iter()
                .filter(|e| !e.starts_with("doubleClicked") && !e.starts_with("activated"))
                .cloned()
                .collect();
            let mut got_sorted = got.clone();
            got_sorted.sort();
            let mut want_sorted = want_events.clone();
            want_sorted.sort();
            if events.iter().any(|e| e.starts_with("dialog")) {
                focus_known = false;
            }
            let focus_ok = !focus_known
                || dialog_open
                || h.outcome.is_some()
                || golden::focus(want) == if focus { "table" } else { "elsewhere" };
            let state = golden::state(&view);
            checked += 1;
            if state != golden::without_focus(want) || got_sorted != want_sorted || !focus_ok {
                failures.push(format!(
                    "{}: {step}\n  C++:  {want} | {}\n  Rust: {state} focus={} | {}",
                    case.name,
                    want_events.join(" | "),
                    if focus { "table" } else { "elsewhere" },
                    got.join(" | ")
                ));
            }
        }
    }
    assert!(checked > 80, "Settings steps replayed");
    assert!(
        failures.is_empty(),
        "{} of {checked} steps differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
