//! The shared text field in an egui window, typed into as a person types:
//! every case of `qtcompat`'s `golden/text_fields/cases.txt` that uses only
//! the keyboard and the clipboard runs through `TextField` with egui key and
//! text events and must leave what real Qt widgets left (`windows.golden`,
//! `x11.golden`). The mouse and menu steps are checked on the engines in
//! `qtcompat/tests/text_fields.rs`; the menu and the mouse in the window are
//! checked by the tests at the end.
#![cfg(feature = "egui")]

use std::sync::{Arc, Mutex};

use caspar_common::text_field::{set_clipboard_reader, set_key_scheme, TextField};
use egui::{Event, Key, Modifiers, RawInput};
use qtcompat::key_bindings::Scheme;
use qtcompat::line_control::Validity;

const CASES: &str = include_str!("../../qtcompat/tests/golden/text_fields/cases.txt");

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('s') => out.push(' '),
                Some(o) => out.push(o),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
        .replace('"', "\\\"")
}

struct Window {
    ctx: egui::Context,
    text: String,
    multiline: bool,
    read_only: bool,
    password: bool,
    tab_focus: bool,
    max: Option<usize>,
    validator: Option<caspar_common::text_field::ValidatorFn>,
    clipboard: Arc<Mutex<String>>,
    field_id: egui::Id,
    after_id: egui::Id,
    before_id: egui::Id,
    /// The last frame asked the window for the input method.
    ime: bool,
}

impl Window {
    fn frame(&mut self, events: Vec<Event>, _modifiers: Modifiers) {
        let input = RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 400.0),
            )),
            ..Default::default()
        };
        let text = &mut self.text;
        let (multiline, ro, pw, tf, max, v) = (
            self.multiline,
            self.read_only,
            self.password,
            self.tab_focus,
            self.max,
            self.validator.clone(),
        );
        let field_id = self.field_id;
        let mut ids = (egui::Id::NULL, egui::Id::NULL);
        let out = self.ctx.run_ui(input, |ui| {
            let before = ui.button("before");
            let mut f = if multiline {
                TextField::multiline(text)
            } else {
                TextField::singleline(text)
            };
            f = f
                .id(field_id)
                .read_only(ro)
                .password(pw)
                .tab_changes_focus(tf);
            if let Some(m) = max {
                f = f.max_length(m);
            }
            if let Some(v) = &v {
                f = f.validator(v.clone());
            }
            f.show(ui);
            let after = ui.button("after");
            ids = (before.id, after.id);
        });
        self.before_id = ids.0;
        self.after_id = ids.1;
        let mut out = out;
        out.textures_delta.clear();
        self.ime = out.platform_output.ime.is_some();
        for cmd in std::mem::take(&mut out.platform_output.commands) {
            if let egui::OutputCommand::CopyText(t) = cmd {
                *self.clipboard.lock().unwrap() = t;
            }
        }
    }

    fn state(&self) -> (usize, usize) {
        let s = egui::TextEdit::load_state(&self.ctx, self.field_id).unwrap();
        let r = s.cursor.char_range().unwrap();
        (r.primary.index.0, r.secondary.index.0)
    }

    fn focus(&self) -> &'static str {
        let f = self.ctx.memory(|m| m.focused());
        if f == Some(self.field_id) {
            "field"
        } else if f == Some(self.after_id) {
            "after"
        } else if f == Some(self.before_id) {
            "before"
        } else {
            "other"
        }
    }
}

fn egui_key(name: &str) -> (Key, Modifiers) {
    let parts: Vec<&str> = name.split('+').collect();
    let mut m = Modifiers::default();
    for p in &parts[..parts.len() - 1] {
        match *p {
            "Ctrl" => {
                m.ctrl = true;
                m.command = true;
            }
            "Shift" => m.shift = true,
            "Alt" => m.alt = true,
            other => panic!("{other}"),
        }
    }
    let key = match parts[parts.len() - 1] {
        "Return" => Key::Enter,
        "Tab" => Key::Tab,
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "Insert" => Key::Insert,
        "Home" => Key::Home,
        "End" => Key::End,
        "Left" => Key::ArrowLeft,
        "Right" => Key::ArrowRight,
        "Up" => Key::ArrowUp,
        "Down" => Key::ArrowDown,
        k => Key::from_name(k).unwrap_or_else(|| panic!("key {k}")),
    };
    (key, m)
}

fn key_event(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Runs the keyboard-only cases; returns (ours, Qt's) for every step line.
fn run(scheme: Scheme, golden: &str) -> Vec<(String, String)> {
    let golden_lines: Vec<&str> = golden.lines().collect();
    let mut compared = Vec::new();
    let mut blocks: Vec<Vec<&str>> = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    for line in CASES.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        cur.push(line);
        if t == "end" {
            blocks.push(std::mem::take(&mut cur));
        }
    }
    for block in blocks {
        let steps = &block[1..block.len() - 1];
        let keyboard_only = steps.iter().all(|s| {
            let v = s.split(' ').next().unwrap();
            matches!(v, "type" | "key" | "clip" | "tab" | "backtab")
        });
        let header = block[0];
        let words: Vec<&str> = header.split(' ').collect();
        if !keyboard_only || words.contains(&"selectable=0") {
            continue;
        }
        let name = words[1];
        let gi = golden_lines
            .iter()
            .position(|l| l.starts_with(&format!("case {name} ")))
            .expect("case in golden");
        let mut initial = String::new();
        let mut w = Window {
            ctx: egui::Context::default(),
            text: String::new(),
            multiline: words[2] != "line",
            read_only: words.contains(&"readonly"),
            password: words.contains(&"password"),
            tab_focus: words.contains(&"tabfocus"),
            max: None,
            validator: None,
            clipboard: Arc::new(Mutex::new(String::new())),
            field_id: egui::Id::NULL.with("field"),
            after_id: egui::Id::NULL,
            before_id: egui::Id::NULL,
            ime: false,
        };
        for word in &words[3..] {
            if let Some(n) = word.strip_prefix("maxlen=") {
                w.max = Some(n.parse().unwrap());
            } else if let Some(v) = word.strip_prefix("validator=") {
                let re = regex::Regex::new(&unescape(v)).unwrap();
                w.validator = Some(Arc::new(move |t: &str| {
                    if re.is_match(t) {
                        Validity::Acceptable
                    } else {
                        Validity::Invalid
                    }
                }));
            } else if word.starts_with("text=") {
                initial = unescape(&header[header.find("text=").unwrap() + 5..]);
                break;
            }
        }
        w.text = initial;
        set_key_scheme(&w.ctx, scheme);
        let clip = w.clipboard.clone();
        set_clipboard_reader(&w.ctx, Arc::new(move || Some(clip.lock().unwrap().clone())));
        w.frame(vec![], Modifiers::default());
        w.ctx.memory_mut(|m| m.request_focus(w.field_id));
        w.frame(vec![], Modifiers::default());
        for (i, step) in steps.iter().enumerate() {
            let (verb, arg) = step.split_once(' ').unwrap_or((step, ""));
            let mut extra = String::new();
            match verb {
                "type" => {
                    // One frame per key, as typing comes.
                    for ch in unescape(arg).chars() {
                        w.frame(vec![Event::Text(ch.to_string())], Modifiers::default());
                    }
                }
                "key" => {
                    let (key, m) = egui_key(arg.trim());
                    // egui-winit turns the clipboard keys into these events.
                    let ev = if m.command && !m.shift && !m.alt && key == Key::C {
                        Event::Copy
                    } else if m.command && !m.shift && !m.alt && key == Key::X {
                        Event::Cut
                    } else if m.command && !m.shift && !m.alt && key == Key::V {
                        Event::Paste(w.clipboard.lock().unwrap().clone())
                    } else {
                        key_event(key, m)
                    };
                    w.frame(vec![ev], m);
                }
                "clip" => *w.clipboard.lock().unwrap() = unescape(arg),
                "tab" | "backtab" => {
                    let m = Modifiers {
                        shift: verb == "backtab",
                        ..Default::default()
                    };
                    w.frame(vec![key_event(Key::Tab, m)], m);
                    w.frame(vec![], Modifiers::default());
                    extra = format!(" focus={}", w.focus());
                }
                _ => unreachable!(),
            }
            let (cursor, anchor) = w.state();
            let ours = format!(
                "  {} => text=\"{}\" cursor={} anchor={}{}",
                step.trim(),
                escape(&w.text),
                cursor,
                anchor,
                extra
            );
            let qt = golden_lines[gi + 2 + i];
            // The engines' undo flags are checked in qtcompat; drop them here.
            let qt_short = {
                let (head, tail) = qt.split_once(" undo=").unwrap();
                let tail = tail.split_once(' ').map_or("", |(_, rest)| rest);
                let tail = tail.split_once(' ').map_or("", |(_, rest)| rest);
                if tail.is_empty() {
                    head.to_string()
                } else {
                    format!("{head} {tail}")
                }
            };
            compared.push((ours, qt_short));
            if verb == "tab" || verb == "backtab" {
                w.ctx.memory_mut(|m| m.request_focus(w.field_id));
                w.frame(vec![], Modifiers::default());
            }
        }
    }
    compared
}

fn check(scheme: Scheme, golden: &str) {
    let lines = run(scheme, golden);
    assert!(lines.len() > 100, "only {} steps ran", lines.len());
    let bad: Vec<_> = lines.iter().filter(|(a, b)| a != b).collect();
    if !bad.is_empty() {
        let mut msg = String::new();
        for (a, b) in bad.iter().take(12) {
            msg.push_str(&format!("window: {a}\n    qt: {b}\n"));
        }
        panic!(
            "{} of {} steps differ from Qt:\n{msg}",
            bad.len(),
            lines.len()
        );
    }
}

#[test]
fn typing_in_the_window_matches_qt_windows_keys() {
    check(
        Scheme::Windows,
        include_str!("../../qtcompat/tests/golden/text_fields/windows.golden"),
    );
}

#[test]
fn typing_in_the_window_matches_qt_x11_keys() {
    check(
        Scheme::X11,
        include_str!("../../qtcompat/tests/golden/text_fields/x11.golden"),
    );
}

/// A window with one line edit, driven by the mouse.
struct Mouse {
    ctx: egui::Context,
    text: String,
    time: f64,
    /// Where each cursor position of the text is in the window.
    xs: Vec<f32>,
    y: f32,
    field: egui::Rect,
}

const FIELD: &str = "field";

impl Mouse {
    fn new(text: &str) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        set_key_scheme(&ctx, Scheme::Windows);
        let mut m = Mouse {
            ctx,
            text: text.into(),
            time: 0.0,
            xs: vec![],
            y: 0.0,
            field: egui::Rect::NOTHING,
        };
        m.frame(vec![]);
        m
    }

    fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
        self.time += 0.05;
        let input = RawInput {
            events,
            time: Some(self.time),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 400.0),
            )),
            ..Default::default()
        };
        let text = &mut self.text;
        let mut geometry = (vec![], 0.0, egui::Rect::NOTHING);
        let mut out = self.ctx.run_ui(input, |ui| {
            let r = ui.add(
                TextField::singleline(text)
                    .id(egui::Id::NULL.with(FIELD))
                    .desired_width(400.0),
            );
            let font = egui::TextStyle::Body.resolve(ui.style());
            let galley =
                ui.fonts_mut(|f| f.layout_no_wrap(text.clone(), font, egui::Color32::WHITE));
            // TextEdit's default margin: 4 px across, 2 px down.
            let origin = r.rect.min + egui::vec2(4.0, 2.0);
            let xs = (0..=text.chars().count())
                .map(|i| origin.x + galley.pos_from_cursor(egui::text::CCursor::new(i)).min.x)
                .collect();
            geometry = (xs, r.rect.center().y, r.rect);
        });
        out.textures_delta.clear();
        (self.xs, self.y, self.field) = geometry;
        out
    }

    /// The middle of the character at `pos`.
    fn middle(&self, pos: usize) -> egui::Pos2 {
        egui::pos2((self.xs[pos] + self.xs[pos + 1]) / 2.0, self.y)
    }

    fn click(&mut self, at: egui::Pos2, button: egui::PointerButton) {
        let m = Modifiers::default();
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![Event::PointerButton {
            pos: at,
            button,
            pressed: true,
            modifiers: m,
        }]);
        self.frame(vec![Event::PointerButton {
            pos: at,
            button,
            pressed: false,
            modifiers: m,
        }]);
    }

    fn selection(&self) -> (usize, usize) {
        let s = egui::TextEdit::load_state(&self.ctx, egui::Id::NULL.with(FIELD)).unwrap();
        let r = s.cursor.char_range().unwrap();
        (r.secondary.index.0, r.primary.index.0)
    }
}

#[test]
fn a_double_click_selects_qts_word_and_a_triple_click_everything() {
    // Golden `mouse` case: Qt selects new_world whole (12..21), and on
    // foo.bar only foo (22..25); egui's own word rules differ on both.
    let mut m = Mouse::new("hello brave new_world foo.bar");
    let at = m.middle(14);
    m.click(at, egui::PointerButton::Primary);
    m.click(at, egui::PointerButton::Primary);
    assert_eq!(m.selection(), (12, 21));
    let at = m.middle(22);
    m.click(at, egui::PointerButton::Primary);
    m.frame(vec![]);
    m.frame(vec![]);
    m.frame(vec![]);
    m.frame(vec![]);
    m.frame(vec![]);
    m.frame(vec![]);
    m.click(at, egui::PointerButton::Primary);
    m.click(at, egui::PointerButton::Primary);
    assert_eq!(m.selection(), (22, 25));
    // A third click right after selects the whole line (QLineEdit::selectAll).
    m.click(at, egui::PointerButton::Primary);
    assert_eq!(m.selection(), (0, 29));
}

fn menu_entries(out: &egui::FullOutput) -> Vec<(String, egui::Rect, bool)> {
    let Some(update) = &out.platform_output.accesskit_update else {
        return vec![];
    };
    let mut entries = vec![];
    for (_, node) in &update.nodes {
        // Qt's roles: a QAction in a QMenu is a menu item named by its
        // text, its shortcut a key binding of its own.
        if node.role() == egui::accesskit::Role::MenuItem {
            if let (Some(label), Some(b)) = (node.label(), node.bounds()) {
                let label = match node.keyboard_shortcut() {
                    Some(keys) => format!("{label} {keys}"),
                    None => label.to_string(),
                };
                let rect = egui::Rect::from_min_max(
                    egui::pos2(b.x0 as f32, b.y0 as f32),
                    egui::pos2(b.x1 as f32, b.y1 as f32),
                );
                entries.push((label.to_string(), rect, node.is_disabled()));
            }
        }
    }
    entries.sort_by(|a, b| a.1.min.y.total_cmp(&b.1.min.y));
    entries
}

#[test]
fn the_right_click_menu_is_qts_and_its_entries_work() {
    let mut m = Mouse::new("hello");
    let clip = Arc::new(Mutex::new(String::new()));
    let c = clip.clone();
    set_clipboard_reader(&m.ctx, Arc::new(move || Some(c.lock().unwrap().clone())));
    let at = m.middle(1);
    m.click(at, egui::PointerButton::Secondary);
    let out = m.frame(vec![]);
    let entries = menu_entries(&out);
    let names: Vec<String> = entries
        .iter()
        .map(|(n, _, off)| {
            if *off {
                format!("{n} (off)")
            } else {
                n.clone()
            }
        })
        .collect();
    // Golden `menu_states` start: an empty clipboard, nothing selected.
    assert_eq!(
        names,
        [
            "Undo Ctrl+Z (off)",
            "Redo Ctrl+Y (off)",
            "Cut Ctrl+X (off)",
            "Copy Ctrl+C (off)",
            "Paste Ctrl+V (off)",
            "Delete (off)",
            "Select All Ctrl+A",
        ]
    );
    let select_all = entries
        .iter()
        .find(|e| e.0.starts_with("Select All"))
        .unwrap()
        .1
        .center();
    m.click(select_all, egui::PointerButton::Primary);
    m.frame(vec![]);
    assert_eq!(m.selection(), (0, 5));
    // Now Cut and Copy are on, and Delete empties the field as one undo step.
    m.click(at, egui::PointerButton::Secondary);
    let out = m.frame(vec![]);
    let entries = menu_entries(&out);
    let delete = entries.iter().find(|e| e.0 == "Delete").unwrap();
    assert!(!delete.2);
    m.click(delete.1.center(), egui::PointerButton::Primary);
    m.frame(vec![]);
    assert_eq!(m.text, "");
    let ctrl = Modifiers {
        ctrl: true,
        command: true,
        ..Default::default()
    };
    m.frame(vec![key_event(Key::Z, ctrl)]);
    assert_eq!(m.text, "hello");
}

/// The clear button is `Qt::NoFocus`: a click on it focuses its field, also
/// when the press and the release come in the same frame (a touchpad tap, a
/// slow frame), and also when the field did not have the focus before.
#[test]
fn a_click_on_the_clear_button_focuses_its_field() {
    let ctx = egui::Context::default();
    let id = egui::Id::NULL.with("field-with-clear");
    let mut text: String;
    let mut rect = egui::Rect::NOTHING;
    let frame = |events: Vec<Event>, text: &mut String, rect: &mut egui::Rect| {
        let input = RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 200.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let out = caspar_common::line_edit::line_edit_with_clear(ui, text, |f| f.id(id));
            *rect = out.response.rect;
        });
        output.textures_delta.clear();
    };
    for focused_before in [true, false] {
        text = "two".into();
        frame(Vec::new(), &mut text, &mut rect);
        ctx.memory_mut(|m| {
            if focused_before {
                m.request_focus(id)
            } else {
                m.surrender_focus(id)
            }
        });
        frame(Vec::new(), &mut text, &mut rect);
        assert_eq!(ctx.memory(|m| m.has_focus(id)), focused_before);
        let pad = ctx.global_style().spacing.button_padding.x;
        let at = egui::pos2(
            rect.right() - pad - caspar_common::line_edit::CLEAR_BUTTON_WIDTH / 2.0,
            rect.center().y,
        );
        frame(vec![Event::PointerMoved(at)], &mut text, &mut rect);
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        // Press and release in one frame.
        frame(vec![button(true), button(false)], &mut text, &mut rect);
        frame(Vec::new(), &mut text, &mut rect);
        assert_eq!(text, "", "cleared (focused before: {focused_before})");
        assert!(
            ctx.memory(|m| m.has_focus(id)),
            "the field has the focus (focused before: {focused_before})"
        );
    }
}

/// A field drawn with [`TextField::show`], recording `editingFinished`.
struct Keyed {
    ctx: egui::Context,
    text: String,
    time: f64,
    finished: usize,
}

impl Keyed {
    fn new(text: &str) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        set_key_scheme(&ctx, Scheme::X11);
        caspar_common::context_key::set_platform(&ctx, caspar_common::context_key::Platform::Linux);
        ctx.add_plugin(caspar_common::context_key::ContextMenus::new(String::new));
        let mut k = Keyed {
            ctx,
            text: text.into(),
            time: 0.0,
            finished: 0,
        };
        k.frame(vec![]);
        k.ctx
            .memory_mut(|m| m.request_focus(egui::Id::NULL.with(FIELD)));
        k.frame(vec![]);
        k.frame(vec![]);
        k
    }

    fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
        self.time += 0.05;
        let input = RawInput {
            events,
            time: Some(self.time),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 400.0),
            )),
            ..Default::default()
        };
        let text = &mut self.text;
        let mut finished = false;
        let mut out = self.ctx.run_ui(input, |ui| {
            let out = TextField::singleline(text)
                .id(egui::Id::NULL.with(FIELD))
                .desired_width(400.0)
                .show(ui);
            finished = out.editing_finished();
        });
        out.textures_delta.clear();
        self.finished += usize::from(finished);
        out
    }

    fn key(&mut self, key: Key) -> egui::FullOutput {
        let m = Modifiers::NONE;
        let press = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: m,
        };
        self.frame(vec![press(true), press(false)])
    }

    fn focused(&self) -> bool {
        self.ctx.memory(|m| m.has_focus(egui::Id::NULL.with(FIELD)))
    }

    fn selection(&self) -> (usize, usize) {
        let s = egui::TextEdit::load_state(&self.ctx, egui::Id::NULL.with(FIELD)).unwrap();
        let r = s.cursor.char_range().unwrap();
        (r.secondary.index.0, r.primary.index.0)
    }

    fn select(&mut self, from: usize, to: usize) {
        let shift = Modifiers {
            shift: true,
            ..Default::default()
        };
        self.key(Key::Home);
        for _ in 0..from {
            self.key(Key::ArrowRight);
        }
        for _ in from..to {
            self.frame(vec![key_event(Key::ArrowRight, shift)]);
        }
        assert_eq!(self.selection(), (from, to));
    }
}

/// Item 423: the Menu key opens the field's own Qt menu at the cursor. While
/// it is up the field is still being edited (Qt's popup focus-out emits no
/// `editingFinished`), Esc gives the keyboard back with the selection.
#[test]
fn the_menu_key_opens_the_fields_menu_and_esc_keeps_the_edit() {
    let mut k = Keyed::new("hello world");
    k.select(6, 11);
    let out = k.key(Key::Menu);
    let out = if menu_entries(&out).is_empty() {
        k.frame(vec![])
    } else {
        out
    };
    let names: Vec<String> = menu_entries(&out).into_iter().map(|e| e.0).collect();
    assert!(names.iter().any(|n| n.starts_with("Cut")), "{names:?}");
    assert!(!k.focused(), "the menu has the keyboard");
    k.frame(vec![]);
    assert_eq!(k.finished, 0, "no editingFinished for the field's own menu");
    k.key(Key::Escape);
    k.frame(vec![]);
    k.frame(vec![]);
    assert!(k.focused(), "the field has the keyboard again");
    assert_eq!(k.selection(), (6, 11), "and its selection");
    assert_eq!(k.finished, 0);
    assert!(menu_entries(&k.frame(vec![])).is_empty(), "the menu closed");
}

/// Return on an entry runs it and the field gets the keyboard back; `t` runs
/// Cu&t at once; Tab moves in the menu (QMenu: Tab is Down) instead of
/// leaving it, and Left keeps the menu.
#[test]
fn menu_entries_from_the_keyboard_run_and_give_the_field_back() {
    let mut k = Keyed::new("hello world");
    k.select(0, 5);
    k.key(Key::Menu);
    k.frame(vec![]);
    k.key(Key::ArrowLeft);
    assert!(!k.focused(), "Left does not give the field the keyboard");
    assert!(!menu_entries(&k.frame(vec![])).is_empty(), "the menu stays");
    k.key(Key::Tab);
    assert!(!k.focused(), "Tab stays in the menu");
    assert!(!menu_entries(&k.frame(vec![])).is_empty(), "the menu stays");
    k.frame(vec![Event::Text("t".into())]);
    k.frame(vec![]);
    k.frame(vec![]);
    assert_eq!(k.text, " world", "Cu&t cut the selection");
    assert!(k.focused());
    // Down: the first enabled entry (Undo, the cut can be undone); Return.
    k.key(Key::Menu);
    k.frame(vec![]);
    k.key(Key::ArrowDown);
    k.key(Key::Enter);
    k.frame(vec![]);
    k.frame(vec![]);
    assert_eq!(k.text, "hello world", "Undo");
    assert!(k.focused(), "the field has the keyboard after Return");
    assert_eq!(k.finished, 0);
}

// ── Deep review batch 12 ──────────────────────────────────────────

fn line_window(text: &str) -> Window {
    window(text, false)
}

fn window(text: &str, multiline: bool) -> Window {
    let mut w = Window {
        ctx: egui::Context::default(),
        text: text.to_string(),
        multiline,
        read_only: false,
        password: false,
        tab_focus: false,
        max: None,
        validator: None,
        clipboard: Arc::new(Mutex::new(String::new())),
        field_id: egui::Id::NULL.with("field"),
        after_id: egui::Id::NULL,
        before_id: egui::Id::NULL,
        ime: false,
    };
    set_key_scheme(&w.ctx, Scheme::Windows);
    w.frame(vec![], Modifiers::default());
    w
}

fn focused_line_window(text: &str) -> Window {
    let mut w = line_window(text);
    w.ctx.memory_mut(|m| m.request_focus(w.field_id));
    w.frame(vec![], Modifiers::default());
    w
}

#[test]
fn only_committed_input_method_text_goes_in() {
    let mut w = focused_line_window("");
    // A composition in progress is the input method's, not the field's.
    for preedit in ["n", "ni", "nih", "你"] {
        w.frame(
            vec![Event::Ime(egui::ImeEvent::Preedit {
                text: preedit.to_string(),
                active_range_chars: None,
            })],
            Modifiers::default(),
        );
        assert_eq!(w.text, "", "preedit {preedit}");
    }
    w.frame(
        vec![Event::Ime(egui::ImeEvent::Commit("你好".to_string()))],
        Modifiers::default(),
    );
    assert_eq!(w.text, "你好");
    // One insert: one Ctrl+Z takes it back.
    let ctrl = Modifiers {
        ctrl: true,
        command: true,
        ..Default::default()
    };
    w.frame(vec![key_event(Key::Z, ctrl)], ctrl);
    assert_eq!(w.text, "");
}

#[test]
fn tab_into_a_line_edit_selects_all_of_it() {
    let mut w = line_window("hello");
    w.ctx.memory_mut(|m| m.request_focus(w.before_id));
    w.frame(vec![], Modifiers::default());
    assert_eq!(w.focus(), "before");
    w.frame(
        vec![key_event(Key::Tab, Modifiers::default())],
        Modifiers::default(),
    );
    w.frame(vec![], Modifiers::default());
    assert_eq!(w.focus(), "field");
    let (cursor, anchor) = w.state();
    assert_eq!((anchor.min(cursor), anchor.max(cursor)), (0, 5));
    // Typing replaces it.
    w.frame(vec![Event::Text("x".into())], Modifiers::default());
    assert_eq!(w.text, "x");
}

#[test]
fn copy_reaches_egui_too_so_paste_in_another_field_gets_it() {
    let mut w = focused_line_window("hello");
    // The shell's own clipboard hook is installed, as in the window.
    let shell = Arc::new(Mutex::new(String::new()));
    let s = shell.clone();
    caspar_common::text_field::set_clipboard_writer(
        &w.ctx,
        Arc::new(move |t: &str| *s.lock().unwrap() = t.to_string()),
    );
    let ctrl = Modifiers {
        ctrl: true,
        command: true,
        ..Default::default()
    };
    w.frame(vec![key_event(Key::A, ctrl)], ctrl);
    w.frame(vec![Event::Copy], ctrl);
    assert_eq!(*shell.lock().unwrap(), "hello");
    // egui's copy (what egui-winit's clipboard and its Paste event hold).
    assert_eq!(*w.clipboard.lock().unwrap(), "hello");
    let mut other = focused_line_window("");
    let pasted = w.clipboard.lock().unwrap().clone();
    other.frame(vec![Event::Paste(pasted)], ctrl);
    assert_eq!(other.text, "hello");
}

#[test]
fn redo_after_two_pastes_keeps_the_cursor_in_the_text() {
    // Qt leaves the cursor one past the end here; a Backspace then must not
    // panic (difference qtcompat/line-control-redo-cursor-clamped).
    let mut w = focused_line_window("ab");
    let ctrl = Modifiers {
        ctrl: true,
        command: true,
        ..Default::default()
    };
    w.frame(vec![Event::Paste("x y".into())], ctrl);
    w.frame(vec![Event::Paste("x y".into())], ctrl);
    w.frame(vec![key_event(Key::Z, ctrl)], ctrl);
    w.frame(vec![key_event(Key::Z, ctrl)], ctrl);
    assert_eq!(w.text, "ab");
    w.frame(vec![key_event(Key::Y, ctrl)], ctrl);
    assert_eq!(w.text, "abx y");
    assert!(w.state().0 <= 5);
    w.frame(
        vec![key_event(Key::Backspace, Modifiers::default())],
        Modifiers::default(),
    );
    assert_eq!(w.text, "abx ");
}

#[test]
fn the_composition_is_drawn_at_the_cursor_and_replaces_the_selection() {
    let mut w = focused_line_window("ab");
    let ctrl = Modifiers {
        ctrl: true,
        command: true,
        ..Default::default()
    };
    // Select "b", then compose: Qt removes the selection first.
    w.frame(
        vec![key_event(
            Key::ArrowLeft,
            Modifiers {
                shift: true,
                ..Default::default()
            },
        )],
        Modifiers::default(),
    );
    w.frame(
        vec![Event::Ime(egui::ImeEvent::Preedit {
            text: "ni".into(),
            active_range_chars: None,
        })],
        Modifiers::default(),
    );
    assert_eq!(w.text, "a");
    // egui shows "a" + "ni", caret after the composition.
    assert_eq!(w.state(), (3, 3));
    w.frame(
        vec![Event::Ime(egui::ImeEvent::Commit("你".into()))],
        Modifiers::default(),
    );
    assert_eq!(w.text, "a你");
    assert_eq!(w.state(), (2, 2));
    // A line edit undoes the removed selection and the commit as one step
    // (Qt 6.4.2, probed with QInputMethodEvent).
    w.frame(vec![key_event(Key::Z, ctrl)], ctrl);
    assert_eq!(w.text, "ab");
}

#[test]
fn a_plain_text_edit_undoes_a_composition_over_a_selection_in_two_steps() {
    let mut w = window("ab", true);
    w.ctx.memory_mut(|m| m.request_focus(w.field_id));
    w.frame(vec![], Modifiers::default());
    let ctrl = Modifiers {
        ctrl: true,
        command: true,
        ..Default::default()
    };
    w.frame(vec![key_event(Key::A, ctrl)], ctrl);
    w.frame(
        vec![Event::Ime(egui::ImeEvent::Preedit {
            text: "ni".into(),
            active_range_chars: None,
        })],
        Modifiers::default(),
    );
    assert_eq!(w.text, "");
    w.frame(
        vec![Event::Ime(egui::ImeEvent::Commit("你".into()))],
        Modifiers::default(),
    );
    assert_eq!(w.text, "你");
    // QPlainTextEdit (Qt 6.4.2): the insert, then the removed selection.
    w.frame(vec![key_event(Key::Z, ctrl)], ctrl);
    assert_eq!(w.text, "");
    w.frame(vec![key_event(Key::Z, ctrl)], ctrl);
    assert_eq!(w.text, "ab");
}

// ── Deep review batch 14 ──────────────────────────────────────────

fn preedit(text: &str) -> Event {
    Event::Ime(egui::ImeEvent::Preedit {
        text: text.to_string(),
        active_range_chars: None,
    })
}

#[test]
fn the_input_method_stays_on_while_composing() {
    let mut w = focused_line_window("a");
    assert!(w.ime, "a focused field asks for the input method");
    // Every frame of a composition keeps asking: without it the window ends
    // the composition and no CJK text can be typed.
    for text in ["n", "ni", "nih", "niha", "nihao"] {
        w.frame(vec![preedit(text)], Modifiers::default());
        assert!(w.ime, "composing {text}");
        w.frame(vec![], Modifiers::default());
        assert!(w.ime, "after {text}");
    }
    assert_eq!(w.text, "a");
    w.frame(
        vec![Event::Ime(egui::ImeEvent::Commit("你好".into()))],
        Modifiers::default(),
    );
    assert_eq!(w.text, "a你好");
    assert!(w.ime);
}

#[test]
fn leaving_the_field_mid_composition_keeps_the_half_typed_text() {
    // Qt's focus-out commits the composition (QInputMethod::commit).
    let mut w = focused_line_window("a");
    w.frame(vec![preedit("ni")], Modifiers::default());
    assert_eq!(w.text, "a");
    w.ctx.memory_mut(|m| m.request_focus(w.after_id));
    w.frame(vec![], Modifiers::default());
    assert_ne!(w.focus(), "field");
    assert_eq!(w.text, "ani");
    // Back in the field, nothing more comes of it.
    w.ctx.memory_mut(|m| m.request_focus(w.field_id));
    w.frame(vec![], Modifiers::default());
    w.frame(vec![], Modifiers::default());
    assert_eq!(w.text, "ani");
}

#[test]
fn shift_tab_into_a_line_edit_selects_all_of_it() {
    let mut w = line_window("hello");
    w.ctx.memory_mut(|m| m.request_focus(w.after_id));
    w.frame(vec![], Modifiers::default());
    assert_eq!(w.focus(), "after");
    let shift = Modifiers {
        shift: true,
        ..Default::default()
    };
    w.frame(vec![key_event(Key::Tab, shift)], shift);
    w.frame(vec![], Modifiers::default());
    w.frame(vec![], Modifiers::default());
    assert_eq!(w.focus(), "field");
    let (cursor, anchor) = w.state();
    assert_eq!((anchor.min(cursor), anchor.max(cursor)), (0, 5));
}
