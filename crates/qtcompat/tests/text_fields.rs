//! `qtcompat::line_control`, `text_control` and `edit_menu` against real Qt
//! text fields: `oracle/text_fields` runs `golden/text_fields/cases.txt` on
//! QLineEdit, QPlainTextEdit and QTextEdit under the Windows key scheme
//! (`windows.golden`) and X11's (`x11.golden`); this runs the same cases on
//! the port and must print the same lines.

use qtcompat::edit_menu::{
    line_edit_menu, line_edit_trigger, text_edit_menu, text_edit_trigger, EditAction, MenuItem,
};
use qtcompat::key_bindings::{Key, Mods, Scheme};
use qtcompat::line_control::{EchoMode, KeyPress, LineControl, Validity};
use qtcompat::text_control::TextControl;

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
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c => out.push(c),
        }
    }
    out
}

/// A key sequence as QKeySequence spells it, e.g. `Ctrl+Shift+Left`.
fn parse_key(seq: &str) -> (Key, Mods) {
    let mut mods = Mods::default();
    let parts: Vec<&str> = seq.split('+').collect();
    for m in &parts[..parts.len() - 1] {
        match *m {
            "Ctrl" => mods.ctrl = true,
            "Shift" => mods.shift = true,
            "Alt" => mods.alt = true,
            "Meta" => mods.meta = true,
            other => panic!("modifier {other}"),
        }
    }
    let key = match parts[parts.len() - 1] {
        "Backspace" => Key::Backspace,
        "Delete" | "Del" => Key::Delete,
        "Insert" | "Ins" => Key::Insert,
        "Home" => Key::Home,
        "End" => Key::End,
        "Left" => Key::Left,
        "Right" => Key::Right,
        "Up" => Key::Up,
        "Down" => Key::Down,
        "PgUp" => Key::PageUp,
        "PgDown" => Key::PageDown,
        "Return" => Key::Return,
        "Enter" => Key::Enter,
        "Tab" => Key::Tab,
        k if k.len() == 1 && k.chars().all(|c| c.is_ascii_alphabetic()) => {
            Key::Letter(k.chars().next().unwrap().to_ascii_uppercase())
        }
        other => panic!("key {other}"),
    };
    (key, mods)
}

enum Field {
    Line(LineControl),
    Text {
        control: TextControl,
        selectable: bool,
    },
}

impl Field {
    fn state(&self) -> String {
        let (text, cursor, anchor, undo, redo) = match self {
            Field::Line(c) => (
                c.text(),
                c.cursor(),
                c.anchor(),
                c.is_undo_available(),
                c.is_redo_available(),
            ),
            Field::Text { control: c, .. } => (
                c.text(),
                c.position(),
                c.anchor(),
                c.is_undo_available(),
                c.is_redo_available(),
            ),
        };
        format!(
            "text=\"{}\" cursor={} anchor={} undo={} redo={}",
            escape(&text),
            cursor,
            anchor,
            undo as u8,
            redo as u8
        )
    }

    fn key(
        &mut self,
        scheme: Scheme,
        key: Key,
        mods: Mods,
        text: &str,
        clipboard: &mut String,
    ) -> bool {
        let press = KeyPress { key, mods, text };
        let clip = clipboard.clone();
        let out = match self {
            Field::Line(c) => c.process_key(scheme, &press, Some(&clip)),
            Field::Text { control, .. } => control.process_key(scheme, &press, Some(&clip)),
        };
        if let Some(t) = out.copied {
            *clipboard = t;
        }
        out.accepted
    }

    fn menu(&self, scheme: Scheme, clipboard: &str) -> Option<Vec<MenuItem>> {
        match self {
            Field::Line(c) => Some(line_edit_menu(c, scheme, !clipboard.is_empty())),
            Field::Text {
                control,
                selectable,
            } => text_edit_menu(control, scheme, !clipboard.is_empty(), *selectable),
        }
    }
}

fn run(cases: &str, scheme: Scheme) -> String {
    let mut out = String::new();
    let mut field: Option<Field> = None;
    let mut clipboard = String::new();
    for raw in cases.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (verb, arg) = match raw.find(' ') {
            Some(i) => (&raw[..i], &raw[i + 1..]),
            None => (line, ""),
        };
        let verb = verb.trim();
        if verb == "case" {
            let words: Vec<&str> = line.split(' ').collect();
            let kind = words[2];
            let mut initial = String::new();
            let (mut read_only, mut max, mut password, mut tab_focus, mut selectable) =
                (false, None, false, false, true);
            let mut validator = None;
            for w in &words[3..] {
                if *w == "readonly" {
                    read_only = true;
                } else if let Some(n) = w.strip_prefix("maxlen=") {
                    max = Some(n.parse::<usize>().unwrap());
                } else if *w == "password" {
                    password = true;
                } else if *w == "tabfocus" {
                    tab_focus = true;
                } else if *w == "selectable=0" {
                    selectable = false;
                } else if let Some(v) = w.strip_prefix("validator=") {
                    validator = Some(unescape(v));
                } else if w.starts_with("text=") {
                    initial = unescape(&raw[raw.find("text=").unwrap() + 5..]);
                    break;
                }
            }
            let f = if kind == "line" {
                let mut c = LineControl::new(&initial);
                if let Some(m) = max {
                    c.set_max_length(m);
                }
                if password {
                    c.set_echo_mode(EchoMode::Password);
                }
                if let Some(v) = validator {
                    // The one validator the client uses: every prefix of an
                    // acceptable text is intermediate, so a full match test
                    // gives Qt's partial-match answer.
                    let re = regex::Regex::new(&v).unwrap();
                    c.set_validator(Some(Box::new(move |t: &str| {
                        if re.is_match(t) {
                            Validity::Acceptable
                        } else {
                            Validity::Invalid
                        }
                    })));
                }
                c.set_read_only(read_only);
                Field::Line(c)
            } else {
                let mut c = TextControl::new(&initial);
                c.set_read_only(read_only);
                c.set_tab_changes_focus(tab_focus);
                Field::Text {
                    control: c,
                    selectable,
                }
            };
            out.push_str(&format!("case {} {}\n", words[1], kind));
            out.push_str(&format!("  start => {}\n", f.state()));
            field = Some(f);
            continue;
        }
        if verb == "end" {
            field = None;
            out.push('\n');
            continue;
        }
        let f = field.as_mut().expect("a case");
        let mut extra = String::new();
        match verb {
            "type" => {
                for ch in unescape(arg).chars() {
                    let key = if ch == ' ' { Key::Other } else { Key::Other };
                    let mods = Mods {
                        shift: ch.is_uppercase(),
                        ..Mods::default()
                    };
                    f.key(scheme, key, mods, &ch.to_string(), &mut clipboard);
                }
            }
            "key" => {
                let (key, mods) = parse_key(arg.trim());
                // What QTest::keySequence sends as the event's text.
                let text = match key {
                    Key::Letter(c) if !mods.ctrl && !mods.alt && !mods.meta => {
                        if mods.shift {
                            c.to_string()
                        } else {
                            c.to_ascii_lowercase().to_string()
                        }
                    }
                    Key::Tab => "\t".to_string(),
                    _ => String::new(),
                };
                let taken = f.key(scheme, key, mods, &text, &mut clipboard);
                // Home and End are the view's to do; on these unwrapped lines
                // they are the paragraph's ends.
                if let (false, Field::Text { control, .. }) = (taken, &mut *f) {
                    if matches!(key, Key::Home | Key::End) && !mods.ctrl && !control.is_read_only()
                    {
                        control.move_to_block_edge(key == Key::End, mods.shift);
                    }
                }
            }
            "click" | "shiftclick" => {
                let pos: usize = arg.trim().parse().unwrap();
                let mark = verb == "shiftclick";
                match f {
                    Field::Line(c) => c.move_cursor(pos, mark),
                    Field::Text { control, .. } => control.set_cursor(pos, mark),
                }
            }
            "dclick" | "tclick" => {
                let pos: usize = arg.trim().parse().unwrap();
                match f {
                    Field::Line(c) => {
                        c.move_cursor(pos, false);
                        c.double_click(pos);
                        if verb == "tclick" {
                            c.select_all();
                        }
                    }
                    Field::Text { control, .. } => {
                        control.set_cursor(pos, false);
                        control.double_click(pos);
                        if verb == "tclick" {
                            control.triple_click(pos);
                        }
                    }
                }
            }
            "clip" => clipboard = unescape(arg),
            "menu" => {
                let items = f.menu(scheme, &clipboard).unwrap_or_default();
                let parts: Vec<String> = items.iter().map(MenuItem::describe).collect();
                extra = format!(" menu=[{}]", parts.join(", "));
            }
            "do" => {
                let name = arg.trim();
                let items = f.menu(scheme, &clipboard).unwrap_or_default();
                let found = items.iter().find_map(|i| match i {
                    MenuItem::Action {
                        action, enabled, ..
                    } if action.label().replace('&', "") == name => Some((*action, *enabled)),
                    _ => None,
                });
                match found {
                    None => extra = " (no such action)".into(),
                    Some((_, false)) => extra = " (action off)".into(),
                    Some((action, true)) => {
                        let clip = clipboard.clone();
                        let t = match f {
                            Field::Line(c) => line_edit_trigger(c, action, Some(&clip)),
                            Field::Text { control, .. } => {
                                text_edit_trigger(control, action, Some(&clip))
                            }
                        };
                        if let Some(t) = t.copied {
                            clipboard = t;
                        }
                        let _ = EditAction::Copy;
                    }
                }
            }
            "tab" | "backtab" => {
                let mods = Mods {
                    shift: verb == "backtab",
                    ..Mods::default()
                };
                let taken = match f {
                    Field::Line(_) => false,
                    Field::Text { .. } => f.key(scheme, Key::Tab, mods, "\t", &mut clipboard),
                };
                let to = if taken {
                    "field"
                } else if verb == "tab" {
                    "after"
                } else {
                    "before"
                };
                extra = format!(" focus={to}");
            }
            other => panic!("verb {other}"),
        }
        out.push_str(&format!("  {} => {}{}\n", line, f.state(), extra));
    }
    out
}

fn check(scheme: Scheme, golden: &str) {
    let cases = include_str!("golden/text_fields/cases.txt");
    let got = run(cases, scheme);
    if got != golden {
        let path = std::env::temp_dir().join(format!("text_fields_{scheme:?}.txt"));
        std::fs::write(&path, &got).unwrap();
        let first = got
            .lines()
            .zip(golden.lines())
            .find(|(a, b)| a != b)
            .map(|(a, b)| format!("port: {a}\n  qt: {b}"))
            .unwrap_or_else(|| "lengths differ".into());
        panic!(
            "text fields differ from Qt ({scheme:?}); full output in {}\n{first}",
            path.display()
        );
    }
}

#[test]
fn line_and_text_edits_match_qt_windows_keys() {
    check(
        Scheme::Windows,
        include_str!("golden/text_fields/windows.golden"),
    );
}

#[test]
fn line_and_text_edits_match_qt_x11_keys() {
    check(Scheme::X11, include_str!("golden/text_fields/x11.golden"));
}
