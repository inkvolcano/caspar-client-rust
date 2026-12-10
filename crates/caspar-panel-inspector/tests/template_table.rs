//! The template data table driven in egui frames, step by step as
//! `oracle/tables` drove the C++ client's InspectorTemplateWidget, and
//! compared with what the C++ table did (caspar-common's
//! `tests/golden/tables.golden`, the `template:` cases).
//!
//! Each step is real input (pointer presses, key and text events) through
//! `TemplateSection::ui`, so the eventFilter keys, the Qt view under the table
//! and the writes to the item are all the shipping code. Compared per step:
//! the current cell, the selection, scrolling, the rows, the clipboard, the
//! dialog that opened (closed again as the oracle closes it), keys the table
//! passed on, the column widths, and what was written to the item. A write
//! that leaves the item's data as it was (the C++ writes the whole table on
//! every current-row change) changes nothing and is not compared.

use caspar_common::qt_table::golden;
use caspar_common::qt_table_ui;
use caspar_panel_inspector::host::{InspectorHost, KeyValue, Value};
use caspar_panel_inspector::mock::MockHost;
use caspar_panel_inspector::section::{Ctx, Section, Selection};
use caspar_panel_inspector::template::TemplateSection;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect};

const NAMES: &[&str] = &[
    "alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel",
];
use caspar_panel_inspector::template::TABLE_ID as TABLE;

struct Harness {
    ctx: egui::Context,
    section: TemplateSection,
    host: MockHost,
    selection: Selection,
    item: u64,
    time: f64,
    width: f32,
    /// Keys left in the input after the section's frame.
    passed: Vec<String>,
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
    fn new(rows: usize) -> Self {
        let mut host = MockHost::new();
        let item = host.add_template();
        let data: Vec<KeyValue> = (0..rows)
            .map(|i| KeyValue::new(format!("f{i}"), NAMES[i]))
            .collect();
        host.set(item, "templateDataModels", Value::KeyValues(data));
        host.writes.clear();
        host.clipboard = "clip#board".into();
        let selection = host.select(item);
        let mut section = TemplateSection::new();
        let mut out = Vec::new();
        section.rundown_item_selected(&mut Ctx {
            host: &mut host,
            selection: Some(&selection),
            out: &mut out,
        });
        let mut h = Self {
            ctx: egui::Context::default(),
            section,
            host,
            selection,
            item,
            time: 10.0,
            width: 400.0,
            passed: Vec::new(),
        };
        h.frame(Vec::new());
        h.frame(Vec::new());
        h
    }

    fn table_id() -> egui::Id {
        egui::Id::unique(TABLE)
    }

    fn frame(&mut self, mut events: Vec<Event>) {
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
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(self.width + 40.0, 900.0),
            )),
            time: Some(self.time),
            focused: true,
            events,
            ..Default::default()
        };
        let section = &mut self.section;
        let host = &mut self.host;
        let selection = &self.selection;
        let width = self.width;
        let mut passed = Vec::new();
        let mut output = self.ctx.run_ui(raw, |ui| {
            ui.set_max_width(width);
            let mut out = Vec::new();
            section.ui(
                ui,
                &mut Ctx {
                    host,
                    selection: Some(selection),
                    out: &mut out,
                },
            );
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
        self.passed.extend(passed);
    }

    fn rows_text(&self) -> String {
        let r: Vec<String> = self
            .section
            .rows()
            .iter()
            .map(|r| format!("{}={}", r.key, r.value))
            .collect();
        format!("[{}]", r.join(","))
    }

    fn view(&self) -> caspar_common::qt_table::ItemView {
        self.section
            .table()
            .view
            .clone()
            .expect("the table was drawn")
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

    /// The oracle waits a double-click interval after each click step, so
    /// the next click is a click of its own.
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
        // eframe sends Ctrl+C / Ctrl+V as the clipboard events too.
        if modifiers.command && key == Key::C {
            events.push(Event::Copy);
        }
        if modifiers.command && key == Key::V {
            events.push(Event::Paste(String::new()));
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

fn rows_of(value: &Value) -> String {
    let r: Vec<String> = value
        .as_key_values()
        .iter()
        .map(|r| format!("{}={}", r.key, r.value))
        .collect();
    format!("[{}]", r.join(","))
}

#[test]
fn the_template_table_matches_the_cpp_client() {
    let cases = golden::parse(include_str!(
        "../../caspar-common/tests/golden/tables.golden"
    ));
    let mut failures = Vec::new();
    let mut checked = 0;
    for case in cases.iter().filter(|c| c.table == "template") {
        let mut h = Harness::new(case.rows.len());
        assert_eq!(
            h.rows_text(),
            format!("[{}]", case.rows.join(",")),
            "{}",
            case.name
        );
        h.width = case.viewport.0 as f32 + 2.0;
        h.frame(Vec::new());
        h.frame(Vec::new());
        let id = Harness::table_id();
        let mut clip = h.host.clipboard.clone();
        let mut widths = golden::widths(&h.view().header);
        let mut order = golden::order(&h.view().header);
        let mut rows = h.rows_text();
        // After a dialog closes, the offscreen Qt leaves no window active, so
        // the oracle's focus means nothing until the next click.
        let mut focus_known = true;
        for (step, want, events) in &case.steps {
            if matches!(p0(step), "click" | "ctrl-click" | "rclick" | "focus") {
                focus_known = true;
            }
            h.passed.clear();
            // The window's FocusReturn gives the focus back, after a dialog,
            // to the widget that had it (a press on the table gave it there).
            let focus_before = if matches!(p0(step), "click" | "dclick" | "ctrl-click" | "rclick") {
                Some(id)
            } else {
                h.ctx.memory(|m| m.focused())
            };
            let stored_before = rows_of(&h.host.get(h.item, "templateDataModels"));
            h.host.writes.clear();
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
            match p[0] {
                "click" => {
                    let at = cell(&h);
                    h.press(at, PointerButton::Primary, Modifiers::NONE);
                    h.pause();
                }
                "ctrl-click" => {
                    let at = cell(&h);
                    h.press(at, PointerButton::Primary, Modifiers::COMMAND);
                    h.pause();
                }
                "rclick" => {
                    let at = cell(&h);
                    h.press(at, PointerButton::Secondary, Modifiers::NONE);
                    h.pause();
                }
                "dclick" => {
                    let at = cell(&h);
                    h.press(at, PointerButton::Primary, Modifiers::NONE);
                    h.press(at, PointerButton::Primary, Modifiers::NONE);
                    h.pause();
                }
                "key" => {
                    let (k, m) = parse_key(p[1]);
                    h.key(k, m);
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
                    // Tab into the table, as a person would reach it by keys.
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
                    h.frame(vec![Event::PointerMoved(Pos2::new(x, y))]);
                    h.frame(vec![Event::PointerButton {
                        pos: Pos2::new(x, y),
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                    }]);
                    for i in 1..=8 {
                        h.frame(vec![Event::PointerMoved(Pos2::new(
                            x + dx * i as f32 / 8.0,
                            y,
                        ))]);
                    }
                    h.frame(vec![Event::PointerButton {
                        pos: Pos2::new(x + dx, y),
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers: Modifiers::NONE,
                    }]);
                    h.frame(Vec::new());
                }
                "viewport-width" => {
                    h.width = p[1].parse::<f32>().unwrap() + 2.0;
                    h.frame(Vec::new());
                    h.frame(Vec::new());
                    got.push(format!("viewport {}", p[1]));
                }
                other => panic!("{}: unknown step {other}", case.name),
            }
            // Writes that changed the item, then the dialog the step opened.
            let mut stored = stored_before.clone();
            for (_, property, value) in &h.host.writes {
                if property == "templateDataModels" && rows_of(value) != stored {
                    stored = rows_of(value);
                    got.push(format!("write {stored}"));
                }
            }
            let mut dialog_open = false;
            if let Some(title) = h.section.dialog_title() {
                got.push(format!("dialog \"{title}\""));
                h.section.reject_dialog();
                dialog_open = true;
                h.frame(Vec::new());
                if let Some(back) = focus_before {
                    h.ctx.memory_mut(|m| m.request_focus(back));
                    h.frame(Vec::new());
                }
            }
            let focus = h.ctx.memory(|m| m.focused()) == Some(id);
            for e in &h.passed {
                // egui moves the focus on Tab and leaves the key in the
                // input; Qt's focus chain uses it up. Same outcome.
                if !focus && (e == "passed Tab" || e == "passed Shift+Tab") {
                    continue;
                }
                if !got.contains(e) {
                    got.push(e.clone());
                }
            }
            if h.host.clipboard != clip {
                clip = h.host.clipboard.clone();
                got.push(format!("clipboard \"{clip}\""));
            }
            let view = h.view();
            if golden::widths(&view.header) != widths {
                widths = golden::widths(&view.header);
                got.push(format!("widths {widths}"));
            }
            if golden::order(&view.header) != order {
                order = golden::order(&view.header);
                got.push(format!("order {order}"));
            }
            if h.rows_text() != rows {
                rows = h.rows_text();
                got.push(format!("rows {rows}"));
            }
            // The C++ side's events, with writes that changed nothing taken out.
            let mut want_events: Vec<String> = Vec::new();
            let mut cpp_stored = stored_before.clone();
            for e in events {
                if let Some(w) = e.strip_prefix("write ") {
                    if w == cpp_stored {
                        continue;
                    }
                    cpp_stored = w.to_string();
                }
                if e.starts_with("doubleClicked")
                    || e.starts_with("activated")
                    || e.starts_with("passed Shift+Shift")
                {
                    continue;
                }
                want_events.push(e.clone());
            }
            let mut got_sorted = got.clone();
            got_sorted.sort();
            let mut want_sorted = want_events.clone();
            want_sorted.sort();
            if events.iter().any(|e| e.starts_with("dialog")) {
                focus_known = false;
            }
            let focus_ok = !focus_known
                || dialog_open
                || events.iter().any(|e| e.starts_with("dialog"))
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
    assert!(checked > 40, "template steps replayed");
    assert!(
        failures.is_empty(),
        "{} of {checked} steps differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
