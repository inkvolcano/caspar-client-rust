//! Replays oracle/mnemonics (Qt 6 offscreen) against caspar_common::mnemonic:
//! how a text is read and drawn, what Alt+letter does to buttons, buddies and
//! tabs (clashes included), letters in an open menu, and the menu bar.
//! Every case runs with Qt's mnemonics on (Windows, Linux) and off (macOS).

use caspar_common::mnemonic::{
    drawn, key, menu_key, Entry, Fire, Kind, MenuKey, MenuSearch, Os, ShortcutMap,
};

const GOLDEN: &str = include_str!("golden/mnemonics.golden");
const CASES: &str = include_str!("golden/mnemonics.cases");

fn os_of(tag: &str) -> Os {
    if tag == "mac" {
        Os::Mac
    } else {
        Os::Linux
    }
}

/// Splits "Alt+Shift+O" into (alt, shift, character).
fn key_parts(k: &str) -> (bool, bool, Option<char>) {
    let parts: Vec<&str> = k.split('+').collect();
    let last = *parts.last().unwrap();
    let alt = parts.contains(&"Alt");
    let shift = parts.contains(&"Shift");
    let c = match last {
        "Space" => Some(' '),
        s if s.chars().count() == 1 => s.chars().next(),
        _ => None,
    };
    (alt, shift, c)
}

fn quote(s: Option<&str>) -> String {
    s.map_or("-".into(), |s| format!("\"{s}\""))
}

/// The dialog: edits, buttons (! NoFocus, - disabled, ~ hidden), labels with
/// buddies; reports focus, clicks and typed text as the oracle does.
fn run_win(items: &[&str], keys: &[&str], os: Os) -> String {
    #[derive(Clone)]
    enum W {
        Edit,
        Button(usize, String, bool, bool, bool),
        Label(String, usize),
        Action(char),
    }
    let mut widgets = Vec::new();
    let (mut edits, mut buttons) = (0, 0);
    for item in items {
        let item = item.trim();
        if item == "edit" {
            edits += 1;
            widgets.push(W::Edit);
        } else if let Some(t) = item.strip_prefix("button ") {
            let mut t = t.to_string();
            let (mut nofocus, mut disabled, mut hidden) = (false, false, false);
            while let Some(c) = t.chars().last().filter(|c| "!-~".contains(*c)) {
                nofocus |= c == '!';
                disabled |= c == '-';
                hidden |= c == '~';
                t.pop();
            }
            buttons += 1;
            widgets.push(W::Button(buttons, t, !nofocus, disabled, hidden));
        } else if let Some(k) = item.strip_prefix("action ") {
            let (_, _, c) = key_parts(k);
            widgets.push(W::Action(c.unwrap()));
        } else if let Some(t) = item.strip_prefix("label ") {
            let (text, buddy) = t.split_once('>').unwrap();
            widgets.push(W::Label(text.into(), buddy.parse().unwrap()));
        }
    }
    // Qt orders identical shortcuts by when they were made: buttons and
    // actions as created, buddies when setBuddy ran (after every widget).
    let mut entries = Vec::new();
    for w in &widgets {
        if let W::Action(k) = w {
            entries.push(Entry {
                target: "action".to_string(),
                key: *k,
                kind: Kind::Action,
            });
        }
        if let W::Button(n, t, focusable, disabled, hidden) = w {
            if let (Some(k), false, false) = (key(t, os), *disabled, *hidden) {
                entries.push(Entry {
                    target: format!("button{n}"),
                    key: k,
                    kind: Kind::Button {
                        focusable: *focusable,
                    },
                });
            }
        }
    }
    for w in &widgets {
        if let W::Label(t, buddy) = w {
            if let Some(k) = key(t, os) {
                entries.push(Entry {
                    target: format!("edit{buddy}"),
                    key: k,
                    kind: Kind::Buddy,
                });
            }
        }
    }
    let mut focus = if edits > 0 {
        "edit1".to_string()
    } else {
        "-".into()
    };
    let mut texts: Vec<String> = vec![String::new(); edits];
    let mut map = ShortcutMap::default();
    let mut out = Vec::new();
    for k in keys {
        let (alt, shift, c) = key_parts(k);
        let mut clicked = "-".to_string();
        if alt && !shift {
            if let Some((target, fire)) = c.and_then(|c| map.press(&entries, c)) {
                match fire {
                    Fire::Click => clicked = target,
                    Fire::Focus => focus = target,
                    Fire::Select => unreachable!(),
                }
            }
        } else if !alt {
            if let (Some(n), Some(c)) = (focus.strip_prefix("edit"), c) {
                let n: usize = n.parse().unwrap();
                let c = if shift { c } else { c.to_ascii_lowercase() };
                texts[n - 1].push(c);
            }
        }
        let typed: String = texts
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.is_empty())
            .map(|(i, t)| format!(" edit{}={t}", i + 1))
            .collect();
        out.push(format!("{k}: focus={focus} clicked={clicked}{typed}"));
    }
    out.join(" | ")
}

fn run_menu(items: &[&str], keys: &[&str], os: Os) -> String {
    let items: Vec<&str> = items.iter().map(|s| s.trim()).collect();
    let mut current: Option<usize> = None;
    let mut open = true;
    let mut search = MenuSearch::default();
    let mut out = Vec::new();
    for k in keys {
        let mut triggered = None;
        let (alt, shift, c) = key_parts(k);
        if open {
            if *k == "Down" {
                current = Some(current.map_or(0, |i| (i + 1) % items.len()));
            } else if alt && os != Os::Mac {
                // The Alt key itself closes the menu (SH_MenuBar_AltKeyNavigation)
                // on Windows and Linux.
                open = false;
                current = None;
            } else if alt && c != Some(' ') {
                // macOS: Alt+letter does nothing; Alt+Space is Space.
            } else if let Some(c) = c {
                match menu_key(os, c, shift, &items, current, &mut search, 0.0) {
                    MenuKey::None => {}
                    MenuKey::Highlight(i) => current = Some(i),
                    MenuKey::Trigger(i) => {
                        triggered = Some(items[i]);
                        open = false;
                        current = None;
                    }
                }
            }
        }
        out.push(format!(
            "{k}: current={} triggered={} open={}",
            quote(current.map(|i| items[i])),
            quote(triggered),
            u8::from(open)
        ));
    }
    out.join(" | ")
}

/// The menu bar: Alt+letter opens the title with that mnemonic; Alt alone
/// highlights the first title, then a letter opens the title with that
/// mnemonic (`QMenuBar::keyPressEvent`), Right moves on.
fn run_bar(titles: &[&str], keys: &[&str], os: Os) -> String {
    let titles: Vec<&str> = titles.iter().map(|s| s.trim()).collect();
    let mut highlighted: Option<usize> = None;
    let mut open: Option<usize> = None;
    let mut text = String::new();
    let mut out = Vec::new();
    for k in keys {
        let (alt, _, c) = key_parts(k);
        if os == Os::Mac {
            // The native menu bar: Alt does nothing in the window, letters
            // go to the field.
            if let (false, Some(c)) = (alt, c.filter(|_| k.len() == 1)) {
                text.push(c.to_ascii_lowercase());
            }
            let t = if text.is_empty() { "-" } else { text.as_str() };
            out.push(format!("{k}: highlighted=- open=- focus=edit1 text={t}"));
            continue;
        }
        let by_key = |c: char| {
            titles
                .iter()
                .position(|t| key(t, Os::Linux) == Some(c.to_ascii_uppercase()))
        };
        if *k == "Alt" {
            highlighted = Some(0);
        } else if *k == "Right" {
            highlighted = highlighted.map(|i| (i + 1) % titles.len());
        } else if alt {
            if os.mnemonics_on() {
                if let Some(i) = c.and_then(by_key) {
                    highlighted = Some(i);
                    open = Some(i);
                }
            }
        } else if highlighted.is_some() {
            // In the bar's keyboard mode QMenuBar reads the & itself, even
            // with mnemonics off.
            if let Some(i) = c.and_then(by_key) {
                highlighted = Some(i);
                open = Some(i);
            }
        }
        let focus = if highlighted.is_some() {
            "QMenuBar"
        } else {
            "edit1"
        };
        out.push(format!(
            "{k}: highlighted={} open={} focus={focus} text=-",
            quote(highlighted.map(|i| titles[i])),
            quote(open.map(|i| titles[i]))
        ));
    }
    out.join(" | ")
}

fn run_tabs(titles: &[&str], keys: &[&str], os: Os) -> String {
    // Tabs and the window action in the order they were made; the action
    // is no tab, so it takes no index.
    let mut entries: Vec<Entry<Option<usize>>> = Vec::new();
    let mut index = 0;
    for t in titles {
        let t = t.trim();
        if let Some(k) = t.strip_prefix("action ") {
            let (_, _, c) = key_parts(k);
            entries.push(Entry {
                target: None,
                key: c.unwrap(),
                kind: Kind::Action,
            });
            continue;
        }
        if let Some(k) = key(t, os) {
            entries.push(Entry {
                target: Some(index),
                key: k,
                kind: Kind::Tab,
            });
        }
        index += 1;
    }
    let mut map = ShortcutMap::default();
    let mut current = 0;
    let mut out = Vec::new();
    for k in keys {
        let (alt, _, c) = key_parts(k);
        let mut fired = "";
        if alt {
            match c.and_then(|c| map.press(&entries, c)) {
                Some((Some(i), Fire::Select)) => current = i,
                Some((None, Fire::Click)) => fired = " fired=action",
                _ => {}
            }
        }
        out.push(format!("{k}: current={current}{fired}"));
    }
    out.join(" | ")
}

#[test]
fn every_case_matches_qt() {
    let golden: Vec<&str> = GOLDEN.lines().collect();
    let cases: Vec<&str> = CASES
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    assert_eq!(golden.len(), cases.len() * 2, "golden is out of date");
    let mut failures = Vec::new();
    for line in golden {
        let (kind, rest) = line.split_once(' ').unwrap();
        let (tag, rest) = rest.split_once(' ').unwrap();
        let os = os_of(tag);
        let ours = if kind == "parse" {
            let text = rest.split(" key=").next().unwrap().trim_matches('"');
            let k = key(text, os).map_or("-".to_string(), |c| match c {
                ' ' => "Alt+Space".into(),
                c => format!("Alt+{c}"),
            });
            let d = drawn(text);
            let under = if d.underlined.is_empty() {
                "-".to_string()
            } else {
                d.underlined
                    .iter()
                    .map(|u| u.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            };
            format!(
                "parse {tag} \"{text}\" key={k} drawn=\"{}\" under={under}",
                d.text
            )
        } else {
            let (name, _) = rest.split_once(' ').unwrap();
            let case = cases
                .iter()
                .find(|c| c.split(' ').nth(1) == Some(name) && c.starts_with(kind))
                .unwrap_or_else(|| panic!("no case {name}"));
            let body = case.splitn(3, ' ').nth(2).unwrap();
            let (items, keys) = body.split_once(" | ").unwrap();
            let items: Vec<&str> = items.split(" ; ").collect();
            let keys: Vec<&str> = keys.split_whitespace().collect();
            let result = match kind {
                "win" => run_win(&items, &keys, os),
                "menu" => run_menu(&items, &keys, os),
                "bar" => run_bar(&items, &keys, os),
                "tabs" => run_tabs(&items, &keys, os),
                _ => unreachable!(),
            };
            format!("{kind} {tag} {name} {result}")
        };
        if ours != line {
            failures.push(format!("qt:   {line}\nrust: {ours}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
