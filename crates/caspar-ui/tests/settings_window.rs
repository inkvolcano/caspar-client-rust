//! Settings, changed in the window, against the original SettingsDialog
//! (work item 162).
//!
//! `oracle/settings_window/build.sh` runs the original dialog offscreen,
//! changes every input once the way a person would and presses OK, and writes
//! what that did to `tests/golden/settings_window.golden`: the database rows
//! written (every table), the EventManager and dialog signals, the message
//! boxes, and what it set going (meter clip level, sheet cache server, keep
//! awake, the style sheet).
//!
//! Here each of those changes is made through the Rust window's own widgets
//! (egui_kittest, by the label beside them), OK is pressed, and the same
//! things are read back. Where the two differ, the line must be in
//! `tests/golden/settings_window.known` with the reason;
//! docs/parity/settings-window.md explains each one. A line listed there
//! that now matches fails too, so the list cannot go stale.
//!
//! `SETTINGS_WINDOW_REPORT=<file>` writes every line's Rust result next to
//! the original's.
#![allow(
    clippy::disallowed_methods,
    reason = "a test waits for the web server, which starts in the background"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use caspar_core::client::DatabaseSource;
use caspar_ui::services::Services;
use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};

const GOLDEN: &str = include_str!("golden/settings_window.golden");
const KNOWN: &str = include_str!("golden/settings_window.known");

/// One line of the golden file.
#[derive(Clone, Debug)]
struct Case {
    section: String,
    part: String,
    /// Only printed (`{case:?}`) when a case fails.
    #[allow(dead_code)]
    group: String,
    label: String,
    kind: String,
    #[allow(dead_code)]
    key: String,
    /// "toggle off -> on", "set 12 -> 13", ... or the reason it was skipped.
    change: String,
    writes: String,
    signals: String,
    prompts: String,
    effects: String,
    /// Which of the cases with the same part, label and kind this is.
    occurrence: usize,
}

impl Case {
    fn id(&self) -> String {
        let n = if self.occurrence > 0 {
            format!(" #{}", self.occurrence + 1)
        } else {
            String::new()
        };
        format!(
            "{} / {} / {} ({}){}",
            self.section, self.part, self.label, self.kind, n
        )
    }

    fn changed(&self) -> bool {
        self.change.contains(" -> ")
    }

    /// The value after the change, as the golden file writes it.
    fn target(&self) -> &str {
        self.change.split(" -> ").nth(1).unwrap_or("")
    }
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('p') => out.push('|'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

fn cases() -> (String, Vec<Case>) {
    let mut ok_alone = String::new();
    let mut out: Vec<Case> = Vec::new();
    let mut seen: BTreeMap<(String, String, String), usize> = BTreeMap::new();
    for line in GOLDEN.lines() {
        if let Some(rest) = line.strip_prefix("# OK alone writes: ") {
            ok_alone = rest.to_string();
            continue;
        }
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let f: Vec<String> = line.split(" | ").map(unescape).collect();
        let get = |i: usize| f.get(i).cloned().unwrap_or_default().trim().to_string();
        let slot = (get(1), get(3), get(4));
        let occurrence = *seen
            .entry(slot.clone())
            .and_modify(|n| *n += 1)
            .or_insert(0);
        out.push(Case {
            section: get(0),
            part: get(1),
            group: get(2),
            label: get(3),
            kind: get(4),
            key: get(5),
            change: get(6),
            writes: get(7),
            signals: get(8),
            prompts: get(9),
            effects: get(10),
            occurrence,
        });
    }
    (ok_alone, out)
}

// ── The database, as the oracle prints it ───────────────────────────────────

type Dump = BTreeMap<String, Vec<String>>;

/// Every row of every table, as the oracle's `dumpDatabase`.
fn dump(services: &Services) -> Dump {
    services.core.database.with_connection(|c| {
        let tables: Vec<String> = c
            .prepare(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
            )
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let mut out = Dump::new();
        for table in tables {
            let mut statement = c.prepare(&format!("SELECT * FROM {table}")).unwrap();
            let names: Vec<String> = statement.column_names().map(|s| s.to_string()).collect();
            let mut rows: Vec<String> = statement
                .query_map([], |r| {
                    let mut fields = Vec::new();
                    for (i, name) in names.iter().enumerate() {
                        if name == "Id" && table == "Configuration" {
                            continue;
                        }
                        let value: rusqlite_value::Value = r.get(i)?;
                        fields.push(format!("{name}={}", value.text()));
                    }
                    Ok(fields.join(","))
                })
                .unwrap()
                .map(Result::unwrap)
                .collect();
            rows.sort();
            out.insert(table, rows);
        }
        out
    })
}

/// The oracle's `diff`: Configuration by name, other tables row by row.
fn diff(before: &Dump, after: &Dump) -> String {
    let mut out = Vec::new();
    let by_name = |rows: Option<&Vec<String>>| -> BTreeMap<String, String> {
        rows.into_iter()
            .flatten()
            .map(|row| {
                let comma = row.find(",Value=");
                let name = row[5..comma.unwrap_or(row.len())].to_string();
                let value = comma.map(|c| row[c + 7..].to_string()).unwrap_or_default();
                (name, value)
            })
            .collect()
    };
    let a = by_name(before.get("Configuration"));
    let b = by_name(after.get("Configuration"));
    let names: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    for name in names {
        match (a.get(name), b.get(name)) {
            (_, None) => out.push(format!("-{name}")),
            (old, Some(new)) if old != Some(new) => out.push(format!("{name}={new}")),
            _ => {}
        }
    }
    let tables: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    for table in tables {
        if table == "Configuration" {
            continue;
        }
        let empty = Vec::new();
        let x = before.get(table).unwrap_or(&empty);
        let y = after.get(table).unwrap_or(&empty);
        for row in x {
            if !y.contains(row) {
                out.push(format!("{table}-{{{row}}}"));
            }
        }
        for row in y {
            if !x.contains(row) {
                out.push(format!("{table}+{{{row}}}"));
            }
        }
    }
    out.join(" ")
}

/// rusqlite's dynamic value, printed as Qt's `QVariant::toString` does for
/// what SQLite hands back.
mod rusqlite_value {
    pub use rusqlite::types::Value;

    pub trait Text {
        fn text(&self) -> String;
    }

    impl Text for Value {
        fn text(&self) -> String {
            match self {
                Value::Null => String::new(),
                Value::Integer(i) => i.to_string(),
                Value::Real(f) => qtcompat::fmt_g(*f),
                Value::Text(s) => s.clone(),
                Value::Blob(b) => String::from_utf8_lossy(b).into_owned(),
            }
        }
    }
}
use rusqlite_value::Text as _;

// ── The window ──────────────────────────────────────────────────────────────

struct Window {
    harness: Harness<'static, Services>,
}

fn normalized(text: &str) -> String {
    let mut t = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.ends_with(" *") {
        t.truncate(t.len() - 2);
    }
    if t.ends_with(':') {
        t.pop();
    }
    t
}

fn text_of(node: &Node<'_>) -> String {
    let n = node.accesskit_node();
    n.label()
        .or_else(|| n.value())
        .map(|s| s.to_string())
        .unwrap_or_default()
}

fn rect_of(node: &Node<'_>) -> Option<egui::Rect> {
    node.accesskit_node().bounding_box().map(|r| {
        egui::Rect::from_min_max(
            egui::pos2(r.x0 as f32, r.y0 as f32),
            egui::pos2(r.x1 as f32, r.y1 as f32),
        )
    })
}

impl Window {
    fn open() -> Self {
        let services = Services::start(&DatabaseSource::Memory).expect("database");
        let harness = Harness::builder()
            .with_size(egui::vec2(1400.0, 1000.0))
            .with_accessibility_check(false)
            .with_max_steps(8)
            .build_ui_state(
                |ui, s: &mut Services| {
                    if s.settings_open() {
                        s.settings_ui(ui.ctx());
                    }
                },
                services,
            );
        // The window's own fonts: the dialog draws symbols egui's lack.
        harness.ctx.set_fonts(caspar_ui::theme::fonts());
        let mut window = Window { harness };
        window.frames(1);
        window
    }

    fn services(&mut self) -> &mut Services {
        self.harness.state_mut()
    }

    fn frames(&mut self, n: usize) {
        self.harness.run_steps(n);
    }

    /// Presses OK and waits for the dialog to close.
    fn ok(&mut self) -> bool {
        let Some(button) = self.button("OK", 0.0) else {
            return false;
        };
        button.click();
        self.frames(3);
        !self.harness.state().settings_open()
    }

    /// The button with this text whose left edge is right of `min_x`.
    fn button<'a>(&'a self, text: &'a str, min_x: f32) -> Option<Node<'a>> {
        self.harness
            .query_all_by_label(text)
            .filter(|n| rect_of(n).is_some_and(|r| r.min.x >= min_x))
            .min_by(|a, b| {
                let (a, b) = (rect_of(a).unwrap(), rect_of(b).unwrap());
                a.min
                    .y
                    .total_cmp(&b.min.y)
                    .then(b.min.x.total_cmp(&a.min.x))
            })
    }

    /// Section on the left, then the part's tab.
    fn go_to(&mut self, case: &Case) -> Result<(), String> {
        let section = self
            .harness
            .query_all_by_label(&case.section)
            .find(|n| rect_of(n).is_some_and(|r| r.min.x < 200.0))
            .ok_or("section not found")?;
        section.click();
        self.frames(2);
        if case.part != case.section || self.part_tabs(&case.part) {
            let tab = self
                .harness
                .query_all_by_label(&case.part)
                .filter(|n| rect_of(n).is_some_and(|r| r.min.x >= 200.0))
                .min_by(|a, b| {
                    rect_of(a)
                        .unwrap()
                        .min
                        .y
                        .total_cmp(&rect_of(b).unwrap().min.y)
                })
                .ok_or("part not found")?;
            tab.click();
            self.frames(2);
        }
        Ok(())
    }

    fn part_tabs(&self, part: &str) -> bool {
        self.harness
            .query_all_by_label(part)
            .filter(|n| rect_of(n).is_some_and(|r| r.min.x >= 200.0))
            .count()
            > 0
    }

    /// The editor for the case: a check box by its text, anything else by
    /// the label on its left. Its rect, for clicking after scrolling.
    fn editor(&self, case: &Case) -> Result<Node<'_>, String> {
        let wanted = normalized(&case.label);
        let role_matches = |n: &Node<'_>| {
            use egui::accesskit::Role;
            let role = n.accesskit_node().role();
            match case.kind.as_str() {
                "check" => role == Role::CheckBox,
                "radio" => role == Role::RadioButton,
                "int" | "double" => role == Role::SpinButton,
                "combo" => role == Role::ComboBox,
                "text" => role == Role::TextInput,
                "slider" => role == Role::Slider,
                "hotkey" => role == Role::Button || role == Role::TextInput,
                _ => false,
            }
        };
        let root = self.harness.root();
        let all: Vec<Node<'_>> = root.query_all(egui_kittest::kittest::by()).collect();
        let mut found: Vec<Node<'_>> = Vec::new();
        if case.kind == "check" || case.kind == "radio" {
            for n in &all {
                if role_matches(n) && normalized(&text_of(n)) == wanted {
                    found.push(*n);
                }
            }
            // A row whose text says what this build lacks ("... (needs Qt
            // WebEngine)") is the same row with or without the remark.
            if found.is_empty() {
                let stem = wanted.split(" (").next().unwrap_or(&wanted).to_string();
                for n in &all {
                    if role_matches(n)
                        && normalized(&text_of(n)).split(" (").next() == Some(stem.as_str())
                    {
                        found.push(*n);
                    }
                }
            }
        } else {
            let labels: Vec<egui::Rect> = all
                .iter()
                .filter(|n| {
                    n.accesskit_node().role() == egui::accesskit::Role::Label
                        && normalized(&text_of(n)) == wanted
                })
                .filter_map(rect_of)
                .collect();
            for label in labels {
                let mut row: Vec<Node<'_>> = all
                    .iter()
                    .filter(|n| role_matches(n))
                    .filter(|n| {
                        rect_of(n).is_some_and(|r| {
                            r.min.x >= label.max.x - 1.0
                                && (r.center().y - label.center().y).abs() < 8.0
                        })
                    })
                    .cloned()
                    .collect();
                row.sort_by(|a, b| {
                    rect_of(a)
                        .unwrap()
                        .min
                        .x
                        .total_cmp(&rect_of(b).unwrap().min.x)
                });
                found.extend(row);
            }
        }
        found.sort_by(|a, b| {
            let (a, b) = (rect_of(a).unwrap(), rect_of(b).unwrap());
            a.min
                .y
                .total_cmp(&b.min.y)
                .then(a.min.x.total_cmp(&b.min.x))
        });
        let count = found.len();
        found
            .into_iter()
            .nth(case.occurrence)
            .ok_or_else(|| format!("no {} named \"{}\" ({count} found)", case.kind, case.label))
    }

    /// Frames until the editor stops moving (scrolling animates).
    fn settle(&mut self, case: &Case) {
        let mut last = None;
        for _ in 0..40 {
            self.frames(1);
            let now = self.editor(case).ok().and_then(|n| rect_of(&n));
            if now.is_some() && now == last {
                return;
            }
            last = now;
        }
    }

    /// Makes the case's change through its widget.
    fn change(&mut self, case: &Case) -> Result<(), String> {
        let target = case.target().to_string();
        {
            let editor = self.editor(case)?;
            editor.scroll_to_me();
        }
        self.settle(case);
        let editor = self.editor(case)?;
        if std::env::var("SETTINGS_WINDOW_DEBUG").is_ok() {
            eprintln!(
                "{}: editor at {:?} toggled {:?} value {:?}",
                case.id(),
                rect_of(&editor),
                editor.accesskit_node().toggled(),
                editor.accesskit_node().value()
            );
        }
        match case.kind.as_str() {
            "check" | "radio" => editor.click_accesskit(),
            "int" | "double" | "slider" => {
                let value: f64 = target
                    .trim_end_matches(|c: char| !c.is_ascii_digit())
                    .parse()
                    .map_err(|_| format!("not a number: {target}"))?;
                editor.set_value_accesskit(value);
            }
            "text" => {
                editor.focus();
                let _ = editor;
                self.frames(1);
                let editor = self.editor(case)?;
                editor.set_text_value_accesskit(&target);
                let _ = editor;
                self.frames(1);
                self.harness.key_press(egui::Key::Enter);
            }
            "combo" => {
                let combo_rect = rect_of(&editor).unwrap();
                editor.click_accesskit();
                let _ = editor;
                self.frames(2);
                // The list's entries: selectable labels in the popup, nearest
                // the combo first.
                let item = self
                    .harness
                    .query_all_by_label(&target)
                    .filter(|n| {
                        rect_of(n).is_some_and(|r| {
                            r != combo_rect && (r.min.x - combo_rect.min.x).abs() < 40.0
                        }) && n.accesskit_node().role() != egui::accesskit::Role::ComboBox
                    })
                    .min_by(|a, b| {
                        let d = |n: &Node<'_>| {
                            (rect_of(n).unwrap().center().y - combo_rect.center().y).abs()
                        };
                        d(a).total_cmp(&d(b))
                    })
                    .ok_or_else(|| format!("no item \"{target}\" in the list"))?;
                item.scroll_to_me();
                let id = item.accesskit_node().id();
                let _ = item;
                self.frames(3);
                let item = self
                    .harness
                    .root()
                    .query_all(egui_kittest::kittest::by())
                    .find(|n| n.accesskit_node().id() == id)
                    .ok_or("the list closed")?;
                item.click_accesskit();
            }
            "hotkey" => {
                editor.click_accesskit();
                let _ = editor;
                self.frames(2);
                // Qt's Ctrl as egui-winit reports it: ctrl and command both
                // set, and on macOS the Command key.
                let ctrl = if cfg!(target_os = "macos") {
                    egui::Modifiers::MAC_CMD
                } else {
                    egui::Modifiers::CTRL
                };
                let mods = ctrl | egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
                self.harness.key_press_modifiers(mods, egui::Key::F12);
            }
            other => return Err(format!("no way to change a {other}")),
        }
        self.frames(3);
        if std::env::var("SETTINGS_WINDOW_DEBUG").is_ok() {
            if let Ok(editor) = self.editor(case) {
                eprintln!(
                    "  after: at {:?} toggled {:?} value {:?}",
                    rect_of(&editor),
                    editor.accesskit_node().toggled(),
                    editor.accesskit_node().value()
                );
            }
        }
        Ok(())
    }
}

// ── What the change did ─────────────────────────────────────────────────────

fn config_of(services: &Services) -> caspar_ui::config::Config {
    services
        .core
        .database
        .get_all_configurations()
        .into_iter()
        .collect()
}

struct Outcome {
    writes: String,
    signals: String,
    effects: String,
}

struct Probes {
    awake: bool,
    channel_color: String,
    headers: bool,
    clip: f64,
    cache: bool,
}

fn probe(services: &Services) -> Probes {
    use caspar_common::global::{channel_color, color_cache};
    let g = |v: f64| qtcompat::fmt_g(v);
    Probes {
        // `KeepAwake::isEnabled`: on unless the setting is "false".
        awake: services
            .core
            .database
            .get_configuration_by_name("KeepAwake")
            .value
            != "false",
        channel_color: format!(
            "{},{},{},{}",
            g(channel_color::angle()),
            g(channel_color::offset()),
            g(channel_color::saturation()),
            g(channel_color::lightness())
        ),
        headers: color_cache::color_cache().read().unwrap().customize_headers,
        clip: caspar_common::meter_ballistics::clip_db(),
        cache: services.sheets().listening_port() != 0,
    }
}

fn run(case: &Case) -> Result<Outcome, String> {
    let mut window = Window::open();
    if case.effects.contains("cache-server") {
        // Port 3000 can be another test's; the case is about the server
        // starting, not where.
        let port = std::net::TcpListener::bind("0.0.0.0:0")
            .and_then(|l| l.local_addr())
            .map_err(|e| e.to_string())?
            .port();
        window
            .services()
            .core
            .database
            .update_configuration(&caspar_db::ConfigurationModel::new(
                0,
                "SheetsHostCachePort",
                port.to_string(),
            ));
    }
    // OK alone first, as the oracle's baseline.
    window.services().open_settings("");
    window.frames(2);
    if !window.ok() {
        return Err("OK did not close the dialog".into());
    }
    // The process-wide colours and clip level from this database, as the
    // window's startup puts them (the cases share one process).
    caspar_ui::settings_services::appearance::load_globals(&config_of(window.harness.state()));
    caspar_common::meter_ballistics::set_clip_db(-0.1);
    let mut events = window.services().core.events.subscribe();
    let before = dump(window.harness.state());
    let was = probe(window.harness.state());
    let bindings_before = window.services().gpi().map(|g| g.binding_changes());
    window.services().take_hotkeys_changed();
    let _ = window.services().take_appearance_changes();

    window.services().open_settings(&case.section);
    window.frames(2);
    window.go_to(case)?;
    window.change(case)?;
    if !window.ok() {
        return Err("OK did not close the dialog (a prompt?)".into());
    }
    window.services().pump();
    // What the window does with the dialog's appearance changes on its next
    // frame (`CasparApp::dialogs`): the shell's config read again, then
    // `appearance::apply` on the shell and the hosted panels.
    let changes = window.services().take_appearance_changes();
    if !changes.is_empty() {
        let config = config_of(window.harness.state());
        let mut shell = caspar_ui::shell::Shell::new(config.clone(), false);
        let mut hosted =
            caspar_ui::hosted::HostedPanels::new(&config, Some(window.harness.state()), false);
        caspar_ui::settings_services::appearance::apply(&changes, &mut shell, &mut hosted);
    }

    let after = dump(window.harness.state());
    let mut signals: Vec<String> = events
        .drain()
        .into_iter()
        .map(|e| format!("event:{}", e.name()))
        .collect();
    if window.services().take_hotkeys_changed() {
        signals.push("dialog:hotkeyChanged".into());
    }
    let bindings_after = window.services().gpi().map(|g| g.binding_changes());
    if bindings_after != bindings_before {
        signals.push("dialog:gpiBindingChanged".into());
    }
    // The web server starts on the runtime, a moment after OK.
    if case.effects.contains("cache-server=running") {
        let until = Instant::now() + Duration::from_secs(5);
        while !probe(window.harness.state()).cache && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    let now = probe(window.harness.state());
    let mut effects = Vec::new();
    if now.channel_color != was.channel_color {
        effects.push(format!("channel-color={}", now.channel_color));
    }
    if now.headers != was.headers {
        effects.push(format!(
            "headers={}",
            if now.headers { "on" } else { "off" }
        ));
    }
    if now.awake != was.awake {
        effects.push(format!(
            "keep-awake={}",
            if now.awake { "on" } else { "off" }
        ));
    }
    if now.clip != was.clip {
        effects.push(format!("clip={}", qtcompat::fmt_g(now.clip)));
    }
    if now.cache != was.cache {
        effects.push(format!(
            "cache-server={}",
            if now.cache { "running" } else { "stopped" }
        ));
    }
    // The original's style sheet changes with the font size only; the
    // colours live in ColorCache and ChannelColor (probed above).
    if changes.font_px.is_some() {
        effects.push("restyled".into());
    }
    Ok(Outcome {
        writes: diff(&before, &after),
        signals: signals.join(" "),
        effects: effects.join(" "),
    })
}

fn same_set(a: &str, b: &str) -> bool {
    let set = |s: &str| {
        s.split(' ')
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect::<BTreeSet<_>>()
    };
    set(a) == set(b)
}

/// The lines of settings_window.known: id -> reason. A reason starting
/// "pending" names an open pull request that closes the difference; such a
/// line may match or differ, so that request can merge before or after
/// this test. Remove the line once it has merged.
fn known() -> BTreeMap<String, String> {
    KNOWN
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| l.split_once(" :: "))
        .map(|(id, why)| (id.trim().to_string(), why.trim().to_string()))
        .collect()
}

fn pending(why: &str) -> bool {
    why.starts_with("pending")
}

#[test]
fn every_setting_changed_in_the_window_matches_the_original() {
    let (_, cases) = cases();
    let known = known();
    let mut report = String::new();
    let mut unexpected = Vec::new();
    let mut stale = Vec::new();
    let mut matched = 0;
    let only = std::env::var("SETTINGS_WINDOW_ONLY").ok();
    for case in &cases {
        let id = case.id();
        if only.as_ref().is_some_and(|o| !id.contains(o.as_str())) {
            continue;
        }
        let verdict = if !case.changed() {
            // Hidden, disabled or a list with one entry in the original.
            report.push_str(&format!("{id}\n  original: {}\n\n", case.change));
            continue;
        } else {
            match run(case) {
                Err(why) => Err(why),
                Ok(rust) => {
                    let mut problems = Vec::new();
                    if !same_set(&rust.writes, &case.writes) {
                        problems.push(format!(
                            "writes {:?}, original {:?}",
                            rust.writes, case.writes
                        ));
                    }
                    if !same_set(&rust.signals, &case.signals) {
                        problems.push(format!(
                            "signals {:?}, original {:?}",
                            rust.signals, case.signals
                        ));
                    }
                    if !same_set(&rust.effects, &case.effects) {
                        problems.push(format!(
                            "effects {:?}, original {:?}",
                            rust.effects, case.effects
                        ));
                    }
                    if problems.is_empty() {
                        Ok(())
                    } else {
                        Err(problems.join("; "))
                    }
                }
            }
        };
        match (&verdict, known.get(&id)) {
            (Ok(()), None) => matched += 1,
            (Ok(()), Some(why)) if pending(why) => matched += 1,
            (Ok(()), Some(_)) => stale.push(id.clone()),
            (Err(why), None) => unexpected.push(format!("{id} :: {why}")),
            (Err(_), Some(_)) => {}
        }
        report.push_str(&format!(
            "{id}\n  change: {}\n  original: writes [{}] signals [{}] prompts [{}] effects [{}]\n  rust: {}\n\n",
            case.change,
            case.writes,
            case.signals,
            case.prompts,
            case.effects,
            match &verdict {
                Ok(()) => "same".to_string(),
                Err(why) => why.clone(),
            }
        ));
    }
    if let Ok(path) = std::env::var("SETTINGS_WINDOW_REPORT") {
        std::fs::write(path, &report).unwrap();
    }
    assert!(
        unexpected.is_empty() && stale.is_empty(),
        "{matched} of {} settings match the original.\n\nDiffer and not in settings_window.known:\n{}\n\nIn settings_window.known but match now:\n{}",
        cases.len(),
        unexpected.join("\n"),
        stale.join("\n")
    );
}

#[test]
fn ok_alone_writes_what_the_original_writes() {
    let (ok_alone, _) = cases();
    let mut window = Window::open();
    let before = dump(window.harness.state());
    window.services().open_settings("");
    window.frames(2);
    assert!(window.ok());
    let rust = diff(&before, &dump(window.harness.state()));
    let known = known();
    let id = "OK alone";
    match known.get(id) {
        None => assert!(
            same_set(&rust, &ok_alone),
            "OK alone wrote {rust:?}\noriginal: {ok_alone:?}"
        ),
        Some(why) if pending(why) => {}
        Some(_) => assert!(
            !same_set(&rust, &ok_alone),
            "OK alone now matches: remove it from settings_window.known"
        ),
    }
}

// ── Item 278: every spin box against the original's ─────────────────────────

/// `golden/number_fields/settings.txt` (written by
/// `oracle/settings_window/build.sh`): every `QSpinBox`/`QDoubleSpinBox` of
/// the original's Settings dialog with its range, step, decimals, prefix,
/// suffix, special value text and the text it shows. Each must be the same
/// in the window: range and step as its AccessKit node gives them, the rest
/// by the text it shows (in the C locale here).
#[test]
fn every_spin_box_has_the_original_range_step_and_text() {
    let golden = include_str!("golden/number_fields/settings.txt");
    let mut w = Window::open();
    w.services().open_settings("");
    w.frames(2);
    let mut seen: BTreeMap<(String, String, String), usize> = BTreeMap::new();
    let mut problems = Vec::new();
    let mut checked = 0;
    for line in golden
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let f: Vec<String> = line.split(" | ").map(|s| s.trim().to_string()).collect();
        let context: Vec<&str> = f[0]
            .trim_start_matches("Settings ")
            .split('>')
            .map(str::trim)
            .collect();
        let config: Vec<&str> = f[2].split(' ').collect();
        let kind = config[0].to_string();
        let slot = (context[1].to_string(), f[1].clone(), kind.clone());
        let occurrence = *seen.entry(slot).and_modify(|n| *n += 1).or_insert(0);
        let case = Case {
            section: context[0].to_string(),
            part: context[1].to_string(),
            group: context.get(2).unwrap_or(&"").to_string(),
            label: f[1].clone(),
            kind,
            key: String::new(),
            change: String::new(),
            writes: String::new(),
            signals: String::new(),
            prompts: String::new(),
            effects: String::new(),
            occurrence,
        };
        if let Err(why) = w.go_to(&case) {
            problems.push(format!("{}: {why}", case.id()));
            continue;
        }
        w.settle(&case);
        let node = match w.editor(&case) {
            Ok(n) => n,
            Err(why) => {
                problems.push(format!("{}: {why}", case.id()));
                continue;
            }
        };
        let n = node.accesskit_node();
        let num = |s: &str| s.parse::<f64>().expect("number");
        let (min, max, step) = (num(config[1]), num(config[2]), num(config[3]));
        let shown = unescape_spin(f.last().expect("shown"));
        let got = (
            n.min_numeric_value(),
            n.max_numeric_value(),
            n.numeric_value_step(),
            n.value(),
        );
        let want = (Some(min), Some(max), Some(step), Some(shown));
        checked += 1;
        if got != want {
            problems.push(format!("{}: window {got:?}, original {want:?}", case.id()));
        }
    }
    assert!(
        problems.is_empty(),
        "{} of the original's spin boxes differ:\n{}",
        problems.len(),
        problems.join("\n")
    );
    assert!(checked >= 30, "only {checked} spin boxes checked");
}

/// The oracle writes spaces and bars in spin box texts as   and |.
fn unescape_spin(s: &str) -> String {
    s.replace("\\u0020", " ")
        .replace("\\u007c", "|")
        .replace("\\\\", "\\")
}

// ── Tooltips (work item 402) ────────────────────────────────────────────────
//
// `oracle/tooltips/build.sh` opens the original dialog on a new database and
// prints, for every input, the label beside it and every button, the tooltip
// a hover there shows (its own or its nearest parent's) and whether it is
// enabled. Here the same widgets are found in the Rust window and their
// tooltip read from the AccessKit description `qt_tooltip` sets. Lines in
// `settings_tooltips.known` may differ (with the reason); any other
// difference, or a known line that now matches, fails.

const TOOLTIPS: &str = include_str!("golden/settings_tooltips.golden");
const TOOLTIPS_KNOWN: &str = include_str!("golden/settings_tooltips.known");

struct TipCase {
    case: Case,
    enabled: bool,
    tip: String,
    label_tip: Option<String>,
}

fn tip_cases() -> Vec<TipCase> {
    let mut out = Vec::new();
    let mut seen: BTreeMap<(String, String, String), usize> = BTreeMap::new();
    for line in TOOLTIPS.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let f: Vec<String> = line.split(" | ").map(unescape).collect();
        let get = |i: usize| f.get(i).cloned().unwrap_or_default().trim().to_string();
        let slot = (get(1), get(3), get(4));
        let occurrence = *seen.entry(slot).and_modify(|n| *n += 1).or_insert(0);
        let raw = |i: usize| f.get(i).cloned().unwrap_or_default();
        out.push(TipCase {
            case: Case {
                section: get(0),
                part: get(1),
                group: get(2),
                label: get(3),
                kind: get(4),
                key: String::new(),
                change: String::new(),
                writes: String::new(),
                signals: String::new(),
                prompts: String::new(),
                effects: String::new(),
                occurrence,
            },
            enabled: get(5) == "enabled",
            tip: raw(6).trim_start().to_string(),
            label_tip: (get(7) != "-").then(|| raw(7).trim_start().to_string()),
        });
    }
    out
}

fn description(node: &Node<'_>) -> String {
    node.accesskit_node()
        .description()
        .unwrap_or_default()
        .to_string()
}

impl Window {
    /// The button with this text on the page (right of the section list).
    fn page_button(&self, case: &Case) -> Result<Node<'_>, String> {
        let wanted = normalized(&case.label);
        let mut found: Vec<Node<'_>> = self
            .harness
            .root()
            .query_all(egui_kittest::kittest::by())
            .filter(|n| {
                n.accesskit_node().role() == egui::accesskit::Role::Button
                    && normalized(&text_of(n)) == wanted
                    && rect_of(n).is_some_and(|r| r.min.x >= 200.0)
            })
            .collect();
        found.sort_by(|a, b| {
            let (a, b) = (rect_of(a).unwrap(), rect_of(b).unwrap());
            a.min
                .y
                .total_cmp(&b.min.y)
                .then(a.min.x.total_cmp(&b.min.x))
        });
        let count = found.len();
        found
            .into_iter()
            .nth(case.occurrence)
            .ok_or_else(|| format!("no button \"{}\" ({count} found)", case.label))
    }

    /// An editor the original names only by its group ("[Saved Layouts]"):
    /// the first of its kind below the group's title.
    fn first_in_group(&self, case: &Case) -> Result<Node<'_>, String> {
        let title = normalized(case.label.trim_start_matches('[').trim_end_matches(']'));
        let all: Vec<Node<'_>> = self
            .harness
            .root()
            .query_all(egui_kittest::kittest::by())
            .collect();
        let top = all
            .iter()
            .filter(|n| normalized(&text_of(n)) == title)
            .filter_map(rect_of)
            .filter(|r| r.min.x >= 200.0)
            .map(|r| r.max.y)
            .next()
            .ok_or_else(|| format!("no group \"{title}\""))?;
        let role = match case.kind.as_str() {
            "combo" => egui::accesskit::Role::ComboBox,
            "text" => egui::accesskit::Role::TextInput,
            _ => return Err(format!("no way to find a {} by its group", case.kind)),
        };
        all.into_iter()
            .filter(|n| n.accesskit_node().role() == role)
            .filter(|n| rect_of(n).is_some_and(|r| r.min.y >= top))
            .min_by(|a, b| {
                rect_of(a)
                    .unwrap()
                    .min
                    .y
                    .total_cmp(&rect_of(b).unwrap().min.y)
            })
            .ok_or_else(|| format!("no {} below \"{title}\"", case.kind))
    }

    /// The label left of the editor on its line.
    fn label_left_of(&self, case: &Case, editor: egui::Rect) -> Option<Node<'_>> {
        let wanted = normalized(&case.label);
        self.harness
            .root()
            .query_all(egui_kittest::kittest::by())
            .filter(|n| {
                n.accesskit_node().role() == egui::accesskit::Role::Label
                    && normalized(&text_of(n)) == wanted
                    && rect_of(n).is_some_and(|r| {
                        r.max.x <= editor.min.x + 1.0
                            && (r.center().y - editor.center().y).abs() < 8.0
                    })
            })
            .max_by(|a, b| {
                rect_of(a)
                    .unwrap()
                    .max
                    .x
                    .total_cmp(&rect_of(b).unwrap().max.x)
            })
    }
}

/// One line per widget: "<id>: <what> <Rust> != <C++>".
fn tooltip_differences(window: &mut Window, tc: &TipCase) -> Vec<String> {
    let case = &tc.case;
    let id = case.id();
    if let Err(e) = window.go_to(case) {
        return vec![format!("{id}: {e}")];
    }
    // The golden comes from a C++ build without Qt WebEngine. When this build
    // can render templates the row is the WebEngine one (no remark, the
    // ordinary tooltip), which that golden does not have.
    if case.label.contains("needs Qt WebEngine)") {
        let shown = window
            .harness
            .root()
            .query_all(egui_kittest::kittest::by())
            .any(|n| normalized(&text_of(&n)) == normalized(&case.label));
        if !shown {
            return Vec::new();
        }
    }
    let found = if case.kind == "button" {
        window.page_button(case)
    } else if case.label.starts_with('[') {
        window.first_in_group(case)
    } else {
        window.editor(case)
    };
    let node = match found {
        Ok(node) => node,
        Err(e) => return vec![format!("{id}: {e}")],
    };
    let mut out = Vec::new();
    let tip = description(&node);
    if machine_neutral(&tip) != machine_neutral(&tc.tip) {
        out.push(format!("{id}: tooltip {tip:?} != {:?}", tc.tip));
    }
    let enabled = !node.accesskit_node().is_disabled();
    if enabled != tc.enabled {
        out.push(format!("{id}: enabled {enabled} != {}", tc.enabled));
    }
    if let (Some(want), Some(rect)) = (&tc.label_tip, rect_of(&node)) {
        match window.label_left_of(case, rect) {
            Some(label) => {
                let got = description(&label);
                if &got != want {
                    out.push(format!("{id}: label tooltip {got:?} != {want:?}"));
                }
            }
            None => out.push(format!("{id}: no label left of it")),
        }
    }
    out
}

/// `tip` with the run sheet's "Open it at" addresses (this machine's IPv4
/// addresses, one line each, which differ between the machine the golden
/// file came from and this one) as one `http://<address>:<port>/runsheet`.
fn machine_neutral(tip: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for line in tip.split('\n') {
        let address = line
            .strip_prefix("http://")
            .and_then(|rest| rest.strip_suffix("/runsheet"))
            .and_then(|host_port| host_port.rsplit_once(':'));
        match address {
            Some((_, port)) => {
                let line = format!("http://<address>:{port}/runsheet");
                if out.last() != Some(&line) {
                    out.push(line);
                }
            }
            None => out.push(line.to_string()),
        }
    }
    out.join("\n")
}

#[test]
fn settings_tooltips_match_the_original() {
    let known: BTreeSet<String> = TOOLTIPS_KNOWN
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| l.split(" -- ").next().unwrap_or(l).trim().to_string())
        .collect();
    let only = std::env::var("SETTINGS_TOOLTIPS_ONLY").ok();
    let mut window = Window::open();
    window.services().open_settings("");
    window.frames(3);
    let mut differences = BTreeSet::new();
    let mut checked = 0;
    for tc in tip_cases() {
        if only.as_deref().is_some_and(|o| !tc.case.id().contains(o)) {
            continue;
        }
        checked += 1;
        differences.extend(tooltip_differences(&mut window, &tc));
    }
    if let Ok(path) = std::env::var("SETTINGS_TOOLTIPS_REPORT") {
        let text: Vec<String> = differences.iter().cloned().collect();
        std::fs::write(path, text.join("\n") + "\n").expect("report");
    }
    let unexpected: Vec<&String> = differences.iter().filter(|d| !known.contains(*d)).collect();
    let stale: Vec<&String> = if only.is_some() {
        Vec::new()
    } else {
        known.iter().filter(|k| !differences.contains(*k)).collect()
    };
    assert!(checked > 100, "only {checked} widgets in the golden file");
    assert!(
        unexpected.is_empty() && stale.is_empty(),
        "{} unexpected tooltip differences:\n{}\n\n{} known lines that no longer differ:\n{}",
        unexpected.len(),
        unexpected
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        stale.len(),
        stale
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
    );
}
