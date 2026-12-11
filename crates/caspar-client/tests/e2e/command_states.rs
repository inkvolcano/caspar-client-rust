//! Every main-menu command and every hotkey without a menu entry, run in
//! each state the window can be in (nothing selected, one row, many rows, a
//! row on air, the rundown locked, no servers), checked against what the
//! original client does in the same cell (item 387).
//!
//! `oracle/command_states/build.sh` runs the cells in the C++ client and
//! writes `tests/fixtures/command_states.transcript`; this test builds the
//! same blocks from the window (format: `oracle/command_states/transcript.py`)
//! and compares them. Deliberate differences are listed with their reason in
//! `tests/fixtures/command_states.differences`; any other difference fails.
//!
//! The matrix takes a few minutes, so it runs on its own:
//!
//! ```sh
//! cargo test -p caspar-client --release --test e2e command_states -- --ignored
//! ```
//!
//! `COMMAND_STATES=one` (a state) or `one:14` (a state and the 14th entry
//! of commands.txt), comma separated, runs only those cells;
//! `COMMAND_STATES_OUT=<file>` adds the Rust transcript to that file, which
//! `oracle/command_states/report.py` turns into the table of
//! `docs/parity/commands.md`.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use eframe::egui::{accesskit::Role, Event, Key, Modifiers, Pos2};
use egui_kittest::kittest::{NodeT, Queryable};

use crate::common::{ctrl, Clip, Operator, Setup};

const COMMANDS: &str = include_str!("../../../../oracle/command_states/commands.txt");
const GOLDEN: &str = include_str!("../fixtures/command_states.transcript");
const DIFFERENCES: &str = include_str!("../fixtures/command_states.differences");
const RUNDOWN: &str = include_str!("../../../caspar-e2e/tests/fixtures/smoke.xml");

/// The server's name in the database: the one smoke.xml's rows name.
const SERVER: &str = "Server";

/// A rundown XML change longer than this is written as counts (as
/// transcript.py's BIG_DIFF).
const BIG_DIFF: usize = 24;

/// How long a command has to show what it does (the harness's settle).
const SETTLE: Duration = Duration::from_millis(1500);

fn commands() -> Vec<&'static str> {
    COMMANDS
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .collect()
}

/// The golden blocks by their `== state | command` line.
fn golden() -> HashMap<String, String> {
    let mut blocks = HashMap::new();
    for block in GOLDEN.split("\n\n") {
        let block = block.trim_start_matches('\n');
        let block: String = block
            .lines()
            .filter(|l| !l.starts_with('#'))
            .collect::<Vec<_>>()
            .join("\n");
        if let Some(head) = block.lines().next() {
            if head.starts_with("== ") {
                blocks.insert(head.to_string(), block.clone());
            }
        }
    }
    blocks
}

/// The cells allowed to differ: `state | command` (or `*` for any state or
/// command), and `state | command | field` for one kind of line only (say
/// `focus`), with the reason after ` -- `.
fn allowed() -> Vec<(String, String, Option<String>)> {
    DIFFERENCES
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| {
            let (cell, _why) = l.split_once(" -- ").unwrap_or((l, ""));
            let mut parts = cell.split(" | ").map(str::trim);
            let state = parts.next().unwrap_or_default().to_string();
            let command = parts.next().unwrap_or_default().to_string();
            (state, command, parts.next().map(str::to_string))
        })
        .collect()
}

/// The block without the lines the differences file lets differ; `None`
/// when the whole cell may differ.
fn comparable(
    allowed: &[(String, String, Option<String>)],
    state: &str,
    command: &str,
    block: &str,
) -> Option<String> {
    let mut fields = Vec::new();
    for (s, c, field) in allowed {
        if (s == "*" || s == state) && (c == "*" || c == command) {
            fields.push(format!("{}:", field.as_ref()?));
        }
    }
    Some(
        block
            .trim_end()
            .lines()
            .filter(|l| !fields.iter().any(|f| l.starts_with(f.as_str())))
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

fn write_rundown(home: &Path) -> String {
    let path = home.join("Show.xml");
    std::fs::write(&path, RUNDOWN).unwrap();
    path.to_string_lossy().into_owned()
}

/// What one side of the command looked like.
#[derive(Default, Clone)]
struct Snapshot {
    tabs: Vec<String>,
    xml: Vec<String>,
    selected: Option<String>,
    used: Vec<String>,
    compact: Vec<String>,
    db: Vec<String>,
    windows: Vec<String>,
    focus: String,
    title: String,
}

/// The common start and end left out: (removed, added).
fn changed<'a>(before: &'a [String], after: &'a [String]) -> (&'a [String], &'a [String]) {
    let mut start = 0;
    while start < before.len() && start < after.len() && before[start] == after[start] {
        start += 1;
    }
    let mut end = 0;
    while end < before.len() - start
        && end < after.len() - start
        && before[before.len() - 1 - end] == after[after.len() - 1 - end]
    {
        end += 1;
    }
    (
        &before[start..before.len() - end],
        &after[start..after.len() - end],
    )
}

const VOLATILE_CONFIG: [&str; 9] = [
    "WindowGeometry",
    "WindowState",
    "Splitter",
    "LastStart",
    "PanelLayout",
    "OscControlPort",
    "OscMonitorPort",
    "OscWebSocketPort",
    "SheetCachePort",
];

fn db_rows(path: &Path) -> Vec<String> {
    let db =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    let mut tables: Vec<String> = db
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    tables.retain(|t| t != "sqlite_sequence" || true);
    let mut rows = Vec::new();
    for table in tables {
        let mut stmt = db
            .prepare(&format!("SELECT * FROM {table} ORDER BY 1"))
            .unwrap();
        let names: Vec<String> = stmt.column_names().map(|s| s.to_string()).collect();
        let mut q = stmt.query([]).unwrap();
        while let Some(r) = q.next().unwrap() {
            let mut values = Vec::new();
            for (i, name) in names.iter().enumerate() {
                let v: rusqlite::types::Value = r.get(i).unwrap();
                let text = match v {
                    rusqlite::types::Value::Null => String::new(),
                    rusqlite::types::Value::Integer(n) => n.to_string(),
                    rusqlite::types::Value::Real(f) => f.to_string(),
                    rusqlite::types::Value::Text(t) => t,
                    rusqlite::types::Value::Blob(b) => String::from_utf8_lossy(&b).into_owned(),
                };
                values.push(format!("{name}={text}"));
            }
            // Without its Id: each client numbers new rows from where its
            // own first start left the table.
            if values.first().is_some_and(|v| v.starts_with("Id=")) {
                values.remove(0);
            }
            let row = format!("{table}: {}", values.join(" "));
            let volatile = row.starts_with("Configuration: ")
                && VOLATILE_CONFIG
                    .iter()
                    .any(|v| format!("{row} ").contains(&format!(" Name={v} ")));
            if !volatile {
                rows.push(row);
            }
        }
    }
    rows
}

/// The rundown's state as the harness writes it: tabs pane by pane, each
/// tab's saved XML, the selection, used rows and compact rows.
fn rundown_state(op: &mut Operator, snap: &mut Snapshot) {
    use caspar_rundown_tabs::PaneId;
    let app = op.harness.state_mut();
    let vm = &app.hosted().rundown.model;
    let workspace = vm.workspace();
    let front = workspace.current_tab(PaneId::Primary);
    let mut panes = vec![PaneId::Primary];
    if workspace.is_split() {
        panes.push(PaneId::Secondary);
    }
    for pane in panes {
        for &id in workspace.pane_tabs(pane) {
            let tab = workspace.tab(id).unwrap();
            let current = pane == PaneId::Primary && Some(id) == front;
            snap.tabs
                .push(format!("{}{}", tab.text(), if current { " *" } else { "" }));
            let rundown = &tab.rundown;
            snap.xml.push(
                String::from_utf8(
                    rundown.save_xml(rundown.allow_remote_triggering(), &tab.hard_out),
                )
                .unwrap(),
            );
            let tree = rundown.tree();
            let mut index = HashMap::new();
            for (t, &top) in tree.top_level().iter().enumerate() {
                index.insert(top.raw(), t.to_string());
                for (c, &child) in tree.children(Some(top)).iter().enumerate() {
                    index.insert(child.raw(), format!("{t}.{c}"));
                }
            }
            let mut selected: Vec<&String> = rundown
                .selected()
                .iter()
                .filter_map(|id| index.get(&id.raw()))
                .collect();
            selected.sort_by_key(|s| order_key(s));
            if current {
                snap.selected = Some(
                    selected
                        .iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(","),
                );
            }
            // Rows drawn as used, the collapsed group's rows too.
            let mut used: Vec<&String> = index
                .iter()
                .filter(|(raw, _)| {
                    tree.all()
                        .into_iter()
                        .find(|i| i.raw() == **raw)
                        .is_some_and(|i| tree.node(i).used)
                })
                .map(|(_, s)| s)
                .collect();
            used.sort_by_key(|s| order_key(s));
            snap.used.push(
                used.iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(","),
            );
            snap.compact.push(
                // The tab's own look, as the harness measures each tree's
                // row height.
                if tab.compact_view() && !tree.top_level().is_empty() {
                    "yes"
                } else {
                    "no"
                }
                .into(),
            );
        }
    }
}

fn order_key(index: &str) -> (usize, usize) {
    let (t, c) = index.split_once('.').unwrap_or((index, ""));
    (
        t.parse().unwrap_or(0),
        c.parse::<usize>().map(|c| c + 1).unwrap_or(0),
    )
}

/// Windows other than the main one, by title.
fn windows(op: &Operator) -> Vec<String> {
    let mut list: Vec<String> = op
        .harness
        .query_all_by_role(Role::Window)
        .filter_map(|w| w.accesskit_node().label())
        .filter(|l| !l.is_empty())
        .collect();
    list.sort();
    list
}

/// Titles of the windows the original opens modally (the golden's
/// `modal:` lines).
fn modal_titles() -> Vec<String> {
    GOLDEN
        .lines()
        .filter_map(|l| l.strip_prefix("modal: "))
        .map(|m| m.split(" | ").next().unwrap_or(m).to_string())
        .collect()
}

/// Open message boxes (`Role::AlertDialog`, or a `Role::Dialog` of its own:
/// title, then text) as `title | text`. A dialog drawn inside a titled
/// window (Settings) is that window's, found by its title.
fn message_boxes(op: &Operator) -> Vec<String> {
    let main = op
        .harness
        .state()
        .window_title()
        .unwrap_or_default()
        .to_string();
    op.harness
        .query_all(egui_kittest::kittest::By::new().predicate(|n| {
            let mut parent = n.parent();
            while let Some(p) = parent {
                let label = p.label().unwrap_or_default();
                if p.role() == Role::Window && !label.is_empty() && label != main {
                    return false;
                }
                parent = p.parent();
            }
            matches!(n.role(), Role::AlertDialog | Role::Dialog)
        }))
        .map(|d| {
            // A dialog (Settings, Check for Updates) is a window: its title
            // only, its own name or its first label. Message boxes are alert
            // dialogs: title and text.
            let dialog = d.accesskit_node().role() == Role::Dialog;
            if dialog {
                if let Some(title) = d.accesskit_node().label().filter(|l| !l.is_empty()) {
                    return title.to_string();
                }
            }
            fn labels(n: egui_kittest::kittest::AccessKitNode<'_>, out: &mut Vec<String>) {
                for c in n.children() {
                    if c.role() == Role::Label {
                        out.extend(c.value());
                    } else {
                        labels(c, out);
                    }
                }
            }
            let mut found = Vec::new();
            labels(d.accesskit_node(), &mut found);
            let labels = found;
            match labels.as_slice() {
                [] => String::new(),
                [title, ..] if dialog => title.clone(),
                [title] => title.clone(),
                // The text's paragraphs, as QMessageBox::text() holds them
                // (the harness writes its line breaks as \n).
                [title, text @ ..] => {
                    format!("{title} | {}", text.join("\n\n").replace('\n', "\\n"))
                }
            }
        })
        .collect()
}

/// Where the keyboard focus is, named as transcript.py names the C++ one.
fn focus(op: &Operator) -> String {
    let focused = op
        .harness
        .query_all(egui_kittest::kittest::By::new().predicate(|n| n.is_focused()))
        .next();
    let Some(node) = focused else {
        return "none".into();
    };
    // Inside a window: the window's title (not the main window's own).
    let main = op.harness.state().window_title().unwrap_or_default();
    let mut parent = node.accesskit_node().parent();
    while let Some(p) = parent {
        let label = p.label().unwrap_or_default();
        if p.role() == Role::Window && !label.is_empty() && label != main {
            return format!("window {}", p.label().unwrap_or_default());
        }
        parent = p.parent();
    }
    let n = node.accesskit_node();
    let label = n.label().unwrap_or_default();
    match n.role() {
        Role::TreeItem | Role::Tree if label == "Rundown" || n.role() == Role::TreeItem => {
            "rundown".into()
        }
        Role::TextInput | Role::SearchInput if label == "Find in all rundowns" => {
            "rundown search".into()
        }
        role => format!("other {role:?} {label}"),
    }
}

fn snapshot(op: &mut Operator) -> Snapshot {
    let mut snap = Snapshot::default();
    rundown_state(op, &mut snap);
    snap.db = db_rows(&op.home().join("Database.s3db"));
    snap.windows = windows(op);
    snap.focus = focus(op);
    // The title bar's " - RUST" is nick's (2026-12-10): approved.
    snap.title = op
        .harness
        .state()
        .window_title()
        .unwrap_or_default()
        .replace(" - RUST", "");
    // The build number is the release's own: Rust builds continue from 322.
    if let Some(at) = snap.title.find(" build ") {
        let digits = snap.title[at + 7..]
            .chars()
            .take_while(char::is_ascii_digit)
            .count();
        if digits > 0 {
            snap.title.replace_range(at + 7..at + 7 + digits, "N");
        }
    }
    snap
}

/// How many messages the status bar had taken so far.
fn status_count(op: &mut Operator) -> u64 {
    op.harness.state_mut().hosted().status_bar.model.received()
}

/// The status bar messages after the first `since`, oldest first.
fn status_since(op: &mut Operator, since: u64) -> Vec<String> {
    let model = &op.harness.state_mut().hosted().status_bar.model;
    let new = (model.received() - since) as usize;
    let mut out: Vec<String> = model
        .history()
        .take(new)
        .map(|e| e.message.clone())
        .collect();
    out.reverse();
    out
}

/// The entry of an open menu whose label is `want` (or starts with it, for
/// `Undo*`), its shortcut text after it.
fn find_entry(op: &Operator, want: &str) -> Option<(Pos2, bool, Option<bool>)> {
    let prefix = want.strip_suffix('*');
    let in_menu = |n: &egui_kittest::kittest::AccessKitNode<'_>| {
        let mut parent = n.parent();
        while let Some(p) = parent {
            if p.role() == Role::Menu {
                return true;
            }
            parent = p.parent();
        }
        false
    };
    op.harness
        .query_all(egui_kittest::kittest::By::new().predicate(|n| {
            matches!(
                n.role(),
                Role::Button | Role::MenuItem | Role::CheckBox | Role::MenuItemCheckBox
            )
        }))
        .filter(|n| in_menu(&n.accesskit_node()))
        .find(|n| {
            let label = n.accesskit_node().label().unwrap_or_default();
            let label = label.trim();
            match prefix {
                Some(p) => label.starts_with(p),
                None => {
                    label == want
                        || label.strip_prefix(want).is_some_and(|rest| {
                            // " Ctrl+S": a shortcut, one word; " As... Ctrl+Shift+S"
                            // is another entry.
                            let rest = rest.strip_prefix(' ').unwrap_or("");
                            !rest.is_empty()
                                && !rest.contains(' ')
                                && rest.starts_with(|c: char| !c.is_lowercase())
                        })
                }
            }
        })
        .map(|n| {
            let node = n.accesskit_node();
            let toggled = node
                .toggled()
                .map(|t| t == eframe::egui::accesskit::Toggled::True);
            (n.rect().center(), node.is_disabled(), toggled)
        })
}

fn press_keys(op: &mut Operator, keys: &str) {
    for combo in keys.split(' ') {
        let mut modifiers = Modifiers::NONE;
        let mut key = None;
        for part in combo.split('+') {
            match part {
                "Ctrl" => modifiers |= ctrl(),
                "Shift" => modifiers |= Modifiers::SHIFT,
                "Alt" => modifiers |= Modifiers::ALT,
                "" => {}
                other => key = Some(other),
            }
        }
        // "Ctrl+]" splits into ["Ctrl", "]"]; "Ctrl++" would need more.
        let name = key.unwrap_or("");
        let key = match name {
            "Esc" => Key::Escape,
            "]" => Key::CloseBracket,
            "[" => Key::OpenBracket,
            other => Key::from_name(other).unwrap_or_else(|| panic!("no key {other}")),
        };
        op.press(modifiers, key);
        op.frames(3);
    }
}

/// One cell: the window started fresh, put in `state`, `command` run.
fn cell(state: &str, command: &str) -> String {
    let clips = vec![Clip::movie("AMB", 268), Clip::still("CG1080I50")];
    let mut op = Operator::start_setup(Setup {
        clips,
        settings: &[],
        server: (state != "noservers").then_some(SERVER),
        rundown: Some(write_rundown),
    });
    // The harness waits three seconds after the window shows.
    op.frames_for(Duration::from_millis(1500));
    match state {
        "none" => {
            let at = op.rundown_end();
            op.click_at(at, Modifiers::NONE);
        }
        "one" | "noservers" => op.click_row(1, Modifiers::NONE),
        "many" => {
            op.click_row(1, Modifiers::NONE);
            op.click_row(3, Modifiers::SHIFT);
        }
        "onair" => {
            op.click_row(0, Modifiers::NONE);
            press_keys(&mut op, "F2");
            op.frames_for(Duration::from_millis(800));
        }
        "locked" => {
            run_menu(&mut op, &["Rundown", "Lock Rundown"]);
            op.click_row(1, Modifiers::NONE);
        }
        other => panic!("no state {other}"),
    }
    op.frames_for(Duration::from_millis(500));

    let mut out = vec![format!("== {state} | {command}")];
    let path: Vec<&str> = command.split('>').collect();
    let before = snapshot(&mut op);
    let fullscreen_before = op.fullscreen;
    let status_before = status_count(&mut op);
    let mark = op.server.mark();
    op.cancel_file_dialogs();
    let mut modals = Vec::new();
    // The menu entry as the menu shows it when opened: (greyed, ticked).
    let mut entry = None;
    if let Some(keys) = command.strip_prefix("keys:") {
        press_keys(&mut op, keys);
    } else {
        match open_path(&mut op, &path) {
            None => {
                out.push("error: no such menu entry".into());
                close_menus(&mut op);
            }
            Some((_, true, toggled)) => {
                out.push("enabled: no".into());
                entry = Some((true, toggled));
                close_menus(&mut op);
            }
            Some((at, false, toggled)) => {
                entry = Some((false, toggled));
                op.click_at(at, Modifiers::NONE);
                op.frames(2);
            }
        }
    }
    // Let it settle, closing what opens on the way as the harness does: a
    // message box, or a window the original opens modally, gets Esc.
    let deadline = Instant::now() + SETTLE;
    let modal_titles = modal_titles();
    let mut handled: Vec<String> = Vec::new();
    while Instant::now() < deadline {
        op.frames(1);
        for title in op.take_file_dialogs() {
            modals.push(title);
        }
        // A dialog window (Settings) first: its own panes read as a dialog
        // too, so they count only when no such window is up.
        let mut opened: Vec<String> = windows(&op)
            .into_iter()
            .filter(|w| !before.windows.contains(w) && modal_titles.contains(w))
            .collect();
        if opened.iter().all(|w| handled.contains(w)) {
            opened.extend(message_boxes(&op));
        }
        if let Some(new) = opened.into_iter().find(|m| !handled.contains(m)) {
            handled.push(new.clone());
            modals.push(new);
            op.press(Modifiers::NONE, Key::Escape);
        }
    }
    for m in &modals {
        out.push(format!("modal: {m}"));
    }
    let after = snapshot(&mut op);
    // The tick after, read from the menu again once everything else is
    // written down (opening a menu moves the focus).
    if let Some((_, Some(b))) = entry {
        let a = menu_entry_state(&mut op, &path).and_then(|(_, c)| c);
        let at = if out.get(1).is_some_and(|l| l.starts_with("enabled")) {
            2
        } else {
            1
        };
        out.insert(
            at,
            format!("checked: {} -> {}", yes(b), a.map(yes).unwrap_or("?")),
        );
    }
    let mut gone = before.windows.clone();
    for w in &after.windows {
        if let Some(i) = gone.iter().position(|g| g == w) {
            gone.remove(i);
        } else {
            out.push(format!("window: {w}"));
        }
    }
    for s in status_since(&mut op, status_before) {
        out.push(format!("status: {s}"));
    }
    for line in op.server.since(mark) {
        out.push(format!("amcp: {line}"));
    }
    if before.tabs != after.tabs {
        out.push(format!("tabs: {}", after.tabs.join(" / ")));
    }
    for n in 0..before.xml.len().max(after.xml.len()) {
        let lines = |xml: Option<&String>| -> Vec<String> {
            xml.map(|x| x.split('\n').map(String::from).collect())
                .unwrap_or_default()
        };
        let (b, a) = (lines(before.xml.get(n)), lines(after.xml.get(n)));
        let (removed, added) = changed(&b, &a);
        if removed.len() + added.len() > BIG_DIFF {
            out.push(format!(
                "xml {}: -{} +{} lines, {} items",
                n + 1,
                removed.len(),
                added.len(),
                a.iter().filter(|l| l.trim() == "<item>").count()
            ));
            continue;
        }
        for l in removed {
            out.push(format!("xml {}: - {}", n + 1, l.trim()));
        }
        for l in added {
            out.push(format!("xml {}: + {}", n + 1, l.trim()));
        }
    }
    for (key, b, a) in [
        ("used", &before.used, &after.used),
        ("compact", &before.compact, &after.compact),
    ] {
        for n in 0..a.len() {
            // A new tab: only when it has something to say.
            let new_tab = n >= b.len();
            if (!new_tab && b[n] != a[n]) || (new_tab && !matches!(a[n].as_str(), "" | "no")) {
                out.push(format!(
                    "{key} {}: {}",
                    n + 1,
                    if a[n].is_empty() { "-" } else { &a[n] }
                ));
            }
        }
    }
    if before.selected != after.selected {
        let show = |s: &Option<String>| match s.as_deref() {
            None | Some("") => "-".to_string(),
            Some(s) => s.to_string(),
        };
        out.push(format!(
            "selected: {} -> {}",
            show(&before.selected),
            show(&after.selected)
        ));
    }
    let (removed, added) = changed(&before.db, &after.db);
    for r in removed {
        out.push(format!("db: - {r}"));
    }
    for r in added {
        out.push(format!("db: + {r}"));
    }
    let home = op.home().to_string_lossy().into_owned();
    if op.quit {
        out.push("quit: yes".into());
    } else {
        out.push(format!("focus: {}", after.focus));
        if before.title != after.title {
            out.push(format!("title: {}", after.title));
        }
        if fullscreen_before != op.fullscreen {
            out.push(format!("fullscreen: {}", yes(op.fullscreen)));
        }
    }
    out.join("\n").replace(&home, "@HOME@")
}

fn yes(b: bool) -> &'static str {
    if b {
        "yes"
    } else {
        "no"
    }
}

/// Opens the menus along `path` and reads the entry: (disabled, ticked).
/// Closes the menu again with Esc.
fn menu_entry_state(op: &mut Operator, path: &[&str]) -> Option<(bool, Option<bool>)> {
    let found = open_path(op, path).map(|(_, disabled, toggled)| (disabled, toggled));
    close_menus(op);
    found
}

/// Closes the open menus: Esc for a submenu, Esc for the menu.
fn close_menus(op: &mut Operator) {
    op.press(Modifiers::NONE, Key::Escape);
    op.press(Modifiers::NONE, Key::Escape);
    op.frames(3);
}

/// Opens the menus along `path` up to its last entry, which it returns.
fn open_path(op: &mut Operator, path: &[&str]) -> Option<(Pos2, bool, Option<bool>)> {
    // The menu bar's titles: QMenuBar items (a11y::menu_role) or buttons.
    let top = op
        .harness
        .query_all(egui_kittest::kittest::By::new().predicate(|n| {
            matches!(n.role(), Role::MenuItem | Role::Button)
                && n.label().as_deref() == Some(path[0])
        }))
        .next()
        .unwrap_or_else(|| panic!("no menu {}", path[0]))
        .rect()
        .center();
    op.click_at(top, Modifiers::NONE);
    op.frames(2);
    for (i, step) in path[1..].iter().enumerate() {
        let mut found = None;
        for _ in 0..20 {
            found = find_entry(op, step);
            if found.is_some() {
                break;
            }
            op.frames(1);
        }
        let (at, disabled, toggled) = found?;
        if i + 2 == path.len() {
            return Some((at, disabled, toggled));
        }
        // A submenu opens when the pointer rests on it.
        op.harness.event(Event::PointerMoved(at));
        op.frames(5);
    }
    None
}

fn run_menu(op: &mut Operator, path: &[&str]) {
    if let Some((at, _, _)) = open_path(op, path) {
        op.click_at(at, Modifiers::NONE);
        op.frames(2);
    }
}

fn wanted(state: &str, line: usize) -> bool {
    match std::env::var("COMMAND_STATES") {
        Ok(filter) if !filter.is_empty() => filter
            .split(',')
            .any(|f| f == state || f == format!("{state}:{line}")),
        _ => true,
    }
}

fn run_state(state: &str) {
    let golden = golden();
    let allowed = allowed();
    let mut transcript = String::new();
    let mut failures = Vec::new();
    for (n, command) in commands().into_iter().enumerate() {
        if !wanted(state, n + 1) {
            continue;
        }
        let block = cell(state, command);
        transcript.push_str(&block);
        transcript.push_str("\n\n");
        let head = block.lines().next().unwrap().to_string();
        let want = golden.get(&head).cloned().unwrap_or_default();
        let differs = comparable(&allowed, state, command, &want)
            != comparable(&allowed, state, command, &block);
        if differs {
            failures.push(format!(
                "--- C++\n{}\n--- Rust\n{}\n",
                want.trim_end(),
                block
            ));
        }
    }
    if let Ok(path) = std::env::var("COMMAND_STATES_OUT") {
        // One appending write: the states run on parallel threads.
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        file.write_all(transcript.as_bytes()).unwrap();
    }
    assert!(
        failures.is_empty(),
        "{} cells differ from the C++ client:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
#[ignore = "the command matrix takes minutes: cargo test --release --test e2e command_states -- --ignored"]
fn command_states_nothing_selected() {
    run_state("none");
}

#[test]
#[ignore = "the command matrix takes minutes: cargo test --release --test e2e command_states -- --ignored"]
fn command_states_one_row() {
    run_state("one");
}

#[test]
#[ignore = "the command matrix takes minutes: cargo test --release --test e2e command_states -- --ignored"]
fn command_states_many_rows() {
    run_state("many");
}

#[test]
#[ignore = "the command matrix takes minutes: cargo test --release --test e2e command_states -- --ignored"]
fn command_states_on_air() {
    run_state("onair");
}

#[test]
#[ignore = "the command matrix takes minutes: cargo test --release --test e2e command_states -- --ignored"]
fn command_states_locked() {
    run_state("locked");
}

#[test]
#[ignore = "the command matrix takes minutes: cargo test --release --test e2e command_states -- --ignored"]
fn command_states_no_servers() {
    run_state("noservers");
}
