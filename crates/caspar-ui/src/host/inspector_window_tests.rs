//! The Inspector in the window against the original's (item 161).
//!
//! Every case in `oracle/inspector_window/cases.txt` is played here the way
//! an operator plays it: a rundown holding one item of the case's type is
//! opened, its row is current, and the field is found on screen by its
//! section and row label (through the AccessKit tree egui builds) and edited
//! with pointer and key events. Then the rundown is saved, Edit > Undo is
//! taken and it is saved again. The transcript must match what
//! `oracle/inspector_window/build.sh` recorded from the C++ client's own
//! InspectorWidget, RundownTreeWidget and InspectorUndo, except for the cases
//! listed in `tests/golden/inspector_window.known` with the reason.

use super::*;
use crate::hosted::TimedLocks;
use crate::services::Services;
use crate::shell::Shell;
use caspar_panel_status::server_status::ServerInfo;
use caspar_rundown::{Effect, RundownCommand};
use chrono::TimeZone;
use egui::accesskit::{Node, NodeId, Role, TreeUpdate};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect};
use std::collections::BTreeMap;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const WIDTH: f32 = 460.0;
const HEIGHT: f32 = 6000.0;

#[derive(Clone, Debug)]
struct Edit {
    section: String,
    label: String,
    nth: usize,
    action: String,
    value: String,
}

#[derive(Clone, Debug)]
struct Case {
    item_type: String,
    edits: Vec<Edit>,
    line: String,
}

fn read_edit(parts: &[&str]) -> Edit {
    let label = parts[1].trim();
    let (label, nth) = match label.rfind('#') {
        Some(hash) if hash > 0 => (&label[..hash], label[hash + 1..].parse().unwrap_or(0)),
        _ => (label, 0),
    };
    Edit {
        section: parts[0].trim().to_string(),
        label: label.to_string(),
        nth,
        action: parts[2].trim().to_string(),
        value: parts[3].trim().replace("\\n", "\n"),
    }
}

fn read_cases() -> Vec<Case> {
    let text = std::fs::read_to_string(format!("{ROOT}/oracle/inspector_window/cases.txt"))
        .expect("cases.txt");
    let mut cases: Vec<Case> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('+') {
            let parts: Vec<&str> = rest.split('|').collect();
            let case = cases.last_mut().expect("an edit after a case");
            case.edits.push(read_edit(&parts));
            case.line.push('\n');
            case.line.push_str(line);
            continue;
        }
        let parts: Vec<&str> = line.split('|').collect();
        assert_eq!(parts.len(), 5, "bad case {line}");
        cases.push(Case {
            item_type: parts[0].trim().to_string(),
            edits: vec![read_edit(&parts[1..])],
            line: line.to_string(),
        });
    }
    cases
}

/// The golden transcript, case by case: the `== ` line(s) to the body.
fn read_golden() -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(format!(
        "{ROOT}/crates/caspar-ui/tests/golden/inspector_window.golden"
    ))
    .expect("golden");
    split_transcript(&text)
}

fn split_transcript(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for block in text.split("\n== ").skip(1) {
        // The case's own lines are the head; `+` lines belong to it.
        let mut head = Vec::new();
        let mut body = Vec::new();
        for (i, line) in block.lines().enumerate() {
            if i == 0 || (body.is_empty() && line.starts_with('+')) {
                head.push(line);
            } else {
                body.push(line);
            }
        }
        let mut key = head.join("\n");
        // Cases repeat (the same edit after another one): number them.
        let mut n = 1;
        while out.contains_key(&key) {
            n += 1;
            key = format!("{}  [{n}]", head.join("\n"));
        }
        out.insert(key, body.join("\n").trim_end().to_string());
    }
    out
}

/// Case lines the window answers differently, on purpose, with the reason.
fn read_known() -> BTreeMap<String, String> {
    let path = format!("{ROOT}/crates/caspar-ui/tests/golden/inspector_window.known");
    let Ok(text) = std::fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    let mut reason = String::new();
    for line in text.lines() {
        if let Some(r) = line.strip_prefix("# ") {
            reason = r.to_string();
        } else if !line.trim().is_empty() {
            out.insert(line.replace("\\n", "\n"), reason.clone());
        }
    }
    out
}

/// One item of each type at its defaults, as defaults.xml has it, on Studio A.
fn read_defaults() -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(format!(
        "{ROOT}/crates/caspar-commands/tests/compat/rundowns/defaults.xml"
    ))
    .expect("defaults.xml");
    let mut out = BTreeMap::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find("\n    <item>\n") {
        let end = rest[start..].find("\n    </item>").expect("item end") + start + 12;
        let item = rest[start..end].replace(
            "<devicename></devicename>",
            "<devicename>Studio A</devicename>",
        );
        let kind = item
            .split("<type>")
            .nth(1)
            .and_then(|t| t.split('<').next())
            .unwrap_or_default()
            .to_string();
        out.entry(kind).or_insert(item);
        rest = &rest[end..];
    }
    out
}

fn item_of(saved: &[u8]) -> String {
    let text = String::from_utf8_lossy(saved).to_string();
    match (text.find("    <item>"), text.rfind("</item>")) {
        (Some(start), Some(end)) => text[start..end + 7].to_string(),
        _ => text,
    }
}

/// A node of the frame's AccessKit tree, where it is and what it says.
#[derive(Clone, Debug)]
struct Seen {
    role: Role,
    text: String,
    rect: Rect,
    disabled: bool,
    /// A spin box's range, step and shown text.
    numeric: Option<(f64, f64, f64, String)>,
    /// A slider's range and value (item 399).
    slider: Option<(f64, f64, f64)>,
}

fn seen(update: &TreeUpdate) -> Vec<Seen> {
    let nodes: BTreeMap<NodeId, &Node> = update.nodes.iter().map(|(id, n)| (*id, n)).collect();
    let mut out = Vec::new();
    for node in nodes.values() {
        let Some(b) = node.bounds() else {
            continue;
        };
        let text = node
            .label()
            .map(str::to_string)
            .or_else(|| node.value().map(str::to_string))
            .unwrap_or_default();
        out.push(Seen {
            role: node.role(),
            text: text.trim().to_string(),
            rect: Rect::from_min_max(
                Pos2::new(b.x0 as f32, b.y0 as f32),
                Pos2::new(b.x1 as f32, b.y1 as f32),
            ),
            disabled: node.is_disabled(),
            numeric: match (
                node.min_numeric_value(),
                node.max_numeric_value(),
                node.numeric_value_step(),
            ) {
                (Some(min), Some(max), Some(step)) if node.role() == Role::SpinButton => {
                    Some((min, max, step, node.value().unwrap_or_default().to_string()))
                }
                _ => None,
            },
            slider: match (
                node.min_numeric_value(),
                node.max_numeric_value(),
                node.numeric_value(),
            ) {
                (Some(min), Some(max), Some(value)) if node.role() == Role::Slider => {
                    Some((min, max, value))
                }
                _ => None,
            },
        });
    }
    out
}

/// The fields a row's edit goes to. Sliders are left out, as the oracle
/// leaves them out: each sits beside a spin box that edits the same value.
fn is_input(role: Role) -> bool {
    matches!(
        role,
        Role::SpinButton
            | Role::TextInput
            | Role::MultilineTextInput
            | Role::ComboBox
            | Role::CheckBox
    )
}

/// The window: services on a fresh database with the two servers and the
/// Library rows the oracle has, the Inspector, and one rundown at a time.
struct Window {
    services: Services,
    shell: Shell,
    timed: TimedLocks,
    hosting: InspectorHosting,
    vm: CoreRundownVm,
    ctx: egui::Context,
    now_ms: i64,
    seen: Vec<Seen>,
}

impl Window {
    fn new() -> Self {
        let services =
            Services::start(&caspar_core::client::DatabaseSource::Memory).expect("database");
        {
            let db = &services.core.database;
            // A new database on Windows starts with the server "Localhost".
            for seeded in db.get_devices() {
                db.delete_device(seeded.id);
            }
            for (name, address, channels, formats) in [
                ("Studio A", "127.0.0.1", 2, "1080i5000,1080i5000"),
                (
                    "Studio B",
                    "127.0.0.2",
                    4,
                    "720p5000,720p5000,720p5000,720p5000",
                ),
            ] {
                db.insert_device(&caspar_db::DeviceModel {
                    name: name.into(),
                    address: address.into(),
                    port: 5250,
                    version: "2.4.0".into(),
                    shadow: "No".into(),
                    channels,
                    channel_formats: formats.into(),
                    ..Default::default()
                })
                .expect("device");
            }
            let row = |name: &str, kind: &str| caspar_db::LibraryModel {
                name: name.into(),
                label: name.into(),
                device_name: "Studio A".into(),
                r#type: kind.into(),
                id: 0,
                thumbnail_id: 0,
                timecode: String::new(),
                timecode_null: false,
                size: -1,
                timestamp: None,
            };
            db.update_library_media(
                "127.0.0.1",
                &[],
                &[
                    row("AMB", "MOVIE"),
                    row("CG1080I50", "MOVIE"),
                    row("GO1080P25", "MOVIE"),
                    row("LOGO", "STILL"),
                ],
            );
            db.update_library_template("127.0.0.1", &[], &[row("LOWER-THIRD", "TEMPLATE")]);
            services.core.devices.refresh();
        }
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Self {
            // The settings come from the database, as the window reads them.
            shell: Shell::new(crate::app::settings_from(&services), false),
            timed: TimedLocks::new(),
            services,
            hosting: InspectorHosting::new(),
            vm: CoreRundownVm::in_memory(),
            ctx,
            now_ms: 1_000_000,
            seen: Vec::new(),
        }
    }

    fn frame(&mut self, events: Vec<Event>, modifiers: Modifiers) {
        let _ = modifiers;
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(WIDTH, HEIGHT))),
            events,
            time: Some(self.now_ms as f64 / 1000.0),
            ..RawInput::default()
        };
        let Self {
            services,
            shell,
            timed,
            hosting,
            vm,
            ctx,
            now_ms,
            ..
        } = self;
        let mut output = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let mut host = ShellHost {
                    shell,
                    services: Some(services),
                    writes: Vec::new(),
                    servers: vec![ServerInfo {
                        name: "Studio A".into(),
                        channels: 2,
                        connected: true,
                        version: "2.4.0".into(),
                    }],
                    timed_locks: timed,
                    now: chrono::Utc.timestamp_millis_opt(*now_ms).unwrap(),
                    help: None,
                    server_downloads: Vec::new(),
                    server_configs: Vec::new(),
                    sheets: None,
                };
                hosting.ui(ui, vm, &mut host);
            });
        });
        output.textures_delta.clear();
        if let Some(update) = output.platform_output.accesskit_update.take() {
            self.seen = seen(&update);
        }
        self.now_ms += 20;
    }

    fn idle(&mut self, frames: usize) {
        for _ in 0..frames {
            self.frame(Vec::new(), Modifiers::NONE);
        }
    }

    /// The wheel, turned by `points` with the mouse at `over`.
    fn wheel(&mut self, over: Pos2, points: f32) {
        self.frame(
            vec![
                Event::PointerMoved(over),
                Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, points),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: Modifiers::NONE,
                },
            ],
            Modifiers::NONE,
        );
        self.idle(2);
    }

    /// The entry `text` of the list open at `field`, nearest the box first: the
    /// list drops below the box on Windows and lies over it elsewhere, as Qt's
    /// styles put it (caspar_widgets::combo_keys).
    fn list_entry(&self, field: &Seen, text: &str) -> Option<Seen> {
        let distance = |s: &&Seen| (s.rect.center().y - field.rect.center().y).abs();
        self.seen
            .iter()
            .filter(|s| s.text == text && s.rect != field.rect)
            // An editable box's list still drops below it.
            .filter(|s| field.role != Role::TextInput || s.rect.min.y > field.rect.min.y)
            .filter(|s| !is_input(s.role))
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .cloned()
    }

    /// [`Self::list_entry`], wheeling through a list that does not show it: one
    /// dropped below its box holds ten entries.
    fn wheel_to_entry(&mut self, field: &Seen, text: &str) -> Option<Seen> {
        for points in [-48.0, 48.0] {
            for _ in 0..50 {
                if let Some(found) = self.list_entry(field, text) {
                    return Some(found);
                }
                let over = self
                    .seen
                    .iter()
                    .find(|s| s.role == Role::ListBoxOption)
                    .map(|s| s.rect.center())?;
                self.wheel(over, points);
            }
        }
        None
    }

    /// A list entry below the open list's scroll bar is wheeled into view first,
    /// as the operator would, so the click lands on it and not past the list.
    fn scroll_into_view(&mut self, mut option: Seen, text: &str) -> Seen {
        for _ in 0..50 {
            let bar = self
                .seen
                .iter()
                .filter(|s| s.role == Role::ScrollBar)
                .find(|s| {
                    s.rect.min.x < option.rect.max.x
                        && s.rect.max.x > option.rect.min.x
                        && s.rect.min.y <= option.rect.min.y
                })
                .map(|s| s.rect);
            let Some(bar) = bar else { return option };
            if option.rect.max.y <= bar.max.y {
                return option;
            }
            let over = egui::pos2(option.rect.center().x, bar.center().y);
            self.wheel(over, -48.0);
            match self
                .seen
                .iter()
                .filter(|s| s.text == text && s.rect.min.x == option.rect.min.x)
                .find(|s| !is_input(s.role))
            {
                Some(found) => option = found.clone(),
                None => return option,
            }
        }
        option
    }

    fn click(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at)], Modifiers::NONE);
        self.frame(
            vec![Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
            Modifiers::NONE,
        );
        self.frame(
            vec![Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
            Modifiers::NONE,
        );
        self.idle(1);
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.frame(
                vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                }],
                modifiers,
            );
        }
    }

    fn type_text(&mut self, text: &str) {
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                self.key(Key::Enter, Modifiers::NONE);
            }
            // One key per frame, as QTest::keyClicks types in the oracle.
            for c in line.chars() {
                self.frame(vec![Event::Text(c.to_string())], Modifiers::NONE);
            }
        }
    }

    fn select_all_and_type(&mut self, text: &str) {
        self.key(Key::A, Modifiers::COMMAND);
        if text.is_empty() {
            self.key(Key::Delete, Modifiers::NONE);
        } else {
            self.type_text(text);
        }
    }

    /// Opens a rundown of one item, its row current, as File > Open leaves it.
    fn open(&mut self, item: &str) -> Vec<u8> {
        let base = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<items>\n    \
             <allowremotetriggering>false</allowremotetriggering>{item}\n</items>\n"
        );
        // The last case's tab closes first (a frame with no rundown rows).
        self.vm = CoreRundownVm::in_memory();
        self.idle(1);
        self.vm = CoreRundownVm::in_memory();
        self.vm.edit(|r| {
            r.open_xml(&base).expect("opens");
            let first = r.tree().top_level()[0];
            r.select(Some(first), &[first]);
        });
        // A new tab: well past the 500 ms resend filter.
        self.now_ms += 5_000;
        self.idle(3);
        self.save()
    }

    fn save(&self) -> Vec<u8> {
        self.vm.rundown().save_xml(false, "")
    }

    /// The section's span on screen: from its header to the next header.
    fn section_span(&self, title: &str) -> Result<(f32, f32), String> {
        let titles = self.hosting.panel.visible();
        let headers: Vec<&Seen> = self
            .seen
            .iter()
            .filter(|s| s.role == Role::Button && titles.contains(&s.text.as_str()))
            .collect();
        let header = headers
            .iter()
            .find(|s| s.text == title)
            .ok_or_else(|| format!("no section \"{title}\" (shown: {})", titles.join(", ")))?;
        let next = headers
            .iter()
            .map(|s| s.rect.min.y)
            .filter(|&y| y > header.rect.max.y)
            .fold(f32::MAX, f32::min);
        Ok((header.rect.max.y, next))
    }

    /// The inputs on the row whose label (or tick box text) is `label`,
    /// left to right.
    fn row_inputs(&self, section: &str, label: &str) -> Result<Vec<Seen>, String> {
        let (top, bottom) = self.section_span(section)?;
        let inside = |s: &&Seen| s.rect.center().y > top && s.rect.center().y < bottom;
        // Rows are tried top to bottom, so a repeated label ("X") means its first row.
        let mut anchors: Vec<&Seen> = self
            .seen
            .iter()
            .filter(inside)
            .filter(|s| s.text == label)
            .collect();
        anchors.sort_by(|a, b| {
            a.rect
                .min
                .y
                .total_cmp(&b.rect.min.y)
                .then(a.rect.min.x.total_cmp(&b.rect.min.x))
        });
        for anchor in anchors {
            if !(anchor.role == Role::Label || anchor.role == Role::CheckBox) {
                continue;
            }
            let (y0, y1) = (anchor.rect.min.y - 2.0, anchor.rect.max.y + 2.0);
            let mut found: Vec<Seen> = self
                .seen
                .iter()
                .filter(inside)
                .filter(|s| is_input(s.role))
                // On the row: centred on the label, or a taller box (Notes) beside it.
                .filter(|s| {
                    (s.rect.center().y >= y0 && s.rect.center().y <= y1)
                        || (s.rect.min.y <= anchor.rect.center().y
                            && s.rect.max.y >= anchor.rect.center().y)
                })
                .filter(|s| {
                    s.rect.min.x >= anchor.rect.max.x - 1.0
                        || (anchor.role == Role::CheckBox && s.rect == anchor.rect)
                })
                .cloned()
                .collect();
            found.sort_by(|a, b| a.rect.min.x.total_cmp(&b.rect.min.x));
            found.dedup_by(|a, b| a.rect == b.rect);
            if !found.is_empty() {
                return Ok(found);
            }
        }
        if std::env::var("INSPECTOR_WINDOW_DUMP").is_ok() {
            eprintln!("-- {section} / {label}: span {top}..{bottom}");
            for s in self.seen.iter().filter(|s| s.role == Role::Button) {
                eprintln!("  button {:?} {:?}", s.text, s.rect);
            }
            for s in self.seen.iter().filter(inside) {
                eprintln!("  {:?} {:?} {:?} {}", s.role, s.text, s.rect, s.disabled);
            }
        }
        Err(format!("no field on the row \"{label}\""))
    }

    /// A collapsed section is opened the way the operator opens it: a click
    /// on its header.
    fn expand(&mut self, section: &str) -> Result<(), String> {
        let (top, bottom) = self.section_span(section)?;
        let has_body = self
            .seen
            .iter()
            .any(|s| s.rect.center().y > top && s.rect.center().y < bottom && is_input(s.role));
        if has_body {
            return Ok(());
        }
        let header = self
            .seen
            .iter()
            .find(|s| s.role == Role::Button && s.text == section)
            .map(|s| s.rect.center())
            .ok_or_else(|| format!("no header \"{section}\""))?;
        self.click(header);
        Ok(())
    }

    fn edit(&mut self, e: &Edit) -> Result<Option<String>, String> {
        self.expand(&e.section)?;
        let inputs = self.row_inputs(&e.section, &e.label)?;
        let field = inputs.get(e.nth).cloned().ok_or_else(|| {
            format!(
                "no field {} on the row \"{}\" ({} found)",
                e.nth,
                e.label,
                inputs.len()
            )
        })?;
        let note = field
            .disabled
            .then(|| format!("note: {} is disabled", e.label));
        let at = Pos2::new(field.rect.min.x + 4.0, field.rect.center().y);
        match e.action.as_str() {
            "spin" | "text" => {
                self.click(at);
                self.select_all_and_type(&e.value);
                self.key(Key::Enter, Modifiers::NONE);
                self.idle(2);
            }
            "plain" => {
                self.click(at);
                self.select_all_and_type(&e.value);
                self.idle(2);
            }
            "check" | "click" => {
                self.click(field.rect.center());
            }
            "combo" => {
                // An editable box is a text box with a list button beside it
                // here (DIFFERENCES.md); the list opens from that button.
                let opener = if field.role == Role::TextInput {
                    self.seen
                        .iter()
                        .filter(|s| s.role == Role::Button)
                        .filter(|s| (s.rect.center().y - field.rect.center().y).abs() < 4.0)
                        .filter(|s| s.rect.min.x >= field.rect.max.x - 1.0)
                        .min_by(|a, b| a.rect.min.x.total_cmp(&b.rect.min.x))
                        .map(|s| s.rect.center())
                        .ok_or("no list button beside the box")?
                } else {
                    field.rect.center()
                };
                self.click(opener);
                // Half a second, as an operator takes: Qt ignores a release
                // on the list within 400 ms of the press that opened it
                // unless the mouse moved (a row lying over the box).
                self.idle(25);
                let option = self.wheel_to_entry(&field, &e.value);
                if option.is_none() && std::env::var("INSPECTOR_WINDOW_DUMP").is_ok() {
                    eprintln!("-- combo {} / {} at {:?}", e.section, e.label, field.rect);
                    for s in self.seen.iter().filter(|s| {
                        s.rect.min.y > field.rect.min.y - 30.0
                            && s.rect.min.y < field.rect.max.y + 300.0
                    }) {
                        eprintln!("  {:?} {:?} {:?}", s.role, s.text, s.rect);
                    }
                }
                let Some(option) = option else {
                    // The operator closes the list again, as the oracle does.
                    self.key(Key::Escape, Modifiers::NONE);
                    self.idle(1);
                    return Err(format!("no entry \"{}\" in the list", e.value));
                };
                let option = self.scroll_into_view(option, &e.value);
                self.click(option.rect.center());
            }
            other => return Err(format!("unknown action {other}")),
        }
        Ok(note)
    }

    /// One case, in the oracle's transcript form.
    fn run(&mut self, case: &Case, defaults: &BTreeMap<String, String>) -> String {
        let Some(item) = defaults.get(&case.item_type) else {
            return format!("error: no item of type {} in defaults.xml", case.item_type);
        };
        let original = self.open(item);
        let mut out = Vec::new();
        // Nothing in the Inspector may grow from one frame to the next.
        let widest = |w: &Window| w.seen.iter().map(|s| s.rect.max.x).fold(0.0, f32::max);
        let before = widest(self);
        self.idle(3);
        // and every field is inside the panel, where it can be reached.
        let outside: Vec<String> = self
            .seen
            .iter()
            .filter(|s| (is_input(s.role) || s.role == Role::Button) && s.rect.max.x > WIDTH - 7.0)
            .map(|s| format!("{:?} \"{}\" to x={:.0}", s.role, s.text, s.rect.max.x))
            .collect();
        if !outside.is_empty() {
            out.push(format!("error: outside the panel: {}", outside.join(", ")));
        }
        if widest(self) > before + 0.5 {
            out.push(format!(
                "error: the Inspector grows wider every frame ({before} to {})",
                widest(self)
            ));
        }
        for e in &case.edits {
            match self.edit(e) {
                Ok(Some(note)) => out.push(note),
                Ok(None) => {}
                Err(problem) => {
                    out.push(format!("error: {problem}"));
                    return out.join("\n");
                }
            }
        }
        // The edit ends where the operator moves on.
        crate::host::undo::commit_inspector_edit(&mut self.vm);
        let edited = self.save();
        out.push(if edited == original {
            "unchanged".to_string()
        } else {
            item_of(&edited)
        });
        let undo_text = self
            .vm
            .rundown()
            .undo_stack()
            .undo_text()
            .map(str::to_string)
            .unwrap_or_default();
        crate::host::undo::undo(&mut self.vm);
        self.idle(2);
        let restored = self.save();
        out.push(if edited == original {
            if undo_text.is_empty() {
                "undo: nothing to undo".to_string()
            } else {
                format!("undo: \"{undo_text}\"")
            }
        } else if restored == original {
            format!("undo: \"{undo_text}\" gives back the original")
        } else {
            format!("undo: \"{undo_text}\" leaves\n{}", item_of(&restored))
        });
        out.join("\n")
    }
}

// difference: panel-inspector/embedded-transform-defaults-on-each-item
#[test]
fn every_inspector_edit_saves_what_the_original_saves() {
    let cases = read_cases();
    let golden = read_golden();
    let known = read_known();
    let defaults = read_defaults();
    let mut window = Window::new();
    let mut transcript = String::from("# The Rust window, same cases.\n");
    for case in &cases {
        transcript.push_str(&format!(
            "\n== {}\n{}\n",
            case.line,
            window.run(case, &defaults)
        ));
    }
    let ours = split_transcript(&transcript);
    if let Ok(dir) = std::env::var("INSPECTOR_WINDOW_OUT") {
        std::fs::write(format!("{dir}/inspector_window.rust.txt"), &transcript).ok();
    }

    let mut differ = Vec::new();
    let mut stale = Vec::new();
    for (key, expected) in &golden {
        let got = ours.get(key).map(String::as_str).unwrap_or("(not run)");
        let case_line = key.split("  [").next().unwrap_or(key);
        let listed = known.contains_key(key) || known.contains_key(case_line);
        if got != expected && !listed {
            differ.push(format!(
                "== {key}\n--- original\n{expected}\n--- window\n{got}"
            ));
        } else if got == expected && listed {
            stale.push(key.clone());
        }
    }
    assert_eq!(ours.len(), golden.len(), "every case of the golden is run");
    assert!(
        differ.is_empty(),
        "{} of {} cases differ from the original:\n\n{}",
        differ.len(),
        golden.len(),
        differ.join("\n\n")
    );
    assert!(
        stale.is_empty(),
        "listed as known differences but now the same: {stale:?}"
    );
}

/// An embedded transform with every part the Inspector has fields for.
const EVERY_TRANSFORM: &str = "<transform><fill/><clip/><crop/><anchor/>\
    <opacity>1</opacity><rotation>0</rotation><brightness>1</brightness>\
    <contrast>1</contrast><saturation>1</saturation><volume>1</volume>\
    <entrance><property>opacity</property><duration>25</duration></entrance>\
    </transform>";

// difference: panel-inspector/embedded-transform-layout
/// Every spin box in every section of every item type has the original's
/// range, step and text (item 278). The original's fields come from
/// `oracle/inspector_window/build.sh` (SPIN_FIELDS); several have no label of
/// their own (the icon rows of Embedded Transform), so each section's fields
/// are compared as a set. Embedded Transform shows the numbers of the parts
/// that are ticked, so there the item has every part, and the ranges and steps
/// are compared without the text.
#[test]
fn every_inspector_spin_box_has_the_original_range_step_and_text() {
    let golden = include_str!("../../tests/golden/number_fields/inspector.txt");
    let mut want: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for line in golden
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let f: Vec<&str> = line.split(" | ").map(str::trim).collect();
        let (kind, section) = f[0]
            .trim_start_matches("Inspector ")
            .split_once(" > ")
            .expect("context");
        let config: Vec<&str> = f[2].split(' ').collect();
        let shown = f
            .last()
            .expect("shown")
            .replace("\\u0020", " ")
            .replace("\\u007c", "|");
        want.entry((kind.to_string(), section.to_string()))
            .or_default()
            .push(format!(
                "{} {} {} | {shown}",
                config[1], config[2], config[3]
            ));
    }
    let defaults = read_defaults();
    let mut window = Window::new();
    let mut problems = Vec::new();
    let mut checked = 0;
    let types: std::collections::BTreeSet<&String> = want.keys().map(|(k, _)| k).collect();
    for kind in types {
        let Some(item) = defaults.get(kind) else {
            problems.push(format!("{kind}: not in defaults.xml"));
            continue;
        };
        let mut item = item.clone();
        if want.contains_key(&(kind.clone(), "Embedded Transform".to_string())) {
            let end = item.rfind("</item>").expect("an item");
            item.insert_str(end, EVERY_TRANSFORM);
        }
        window.open(&item);
        let titles: Vec<&'static str> = window.hosting.panel.visible();
        for title in titles {
            if let Err(why) = window.expand(title) {
                problems.push(format!("{kind} > {title}: {why}"));
                continue;
            }
            window.idle(2);
            let Ok((top, bottom)) = window.section_span(title) else {
                continue;
            };
            let num = |v: f64| {
                if v.fract() == 0.0 && v.abs() < 1e15 {
                    format!("{}", v as i64)
                } else {
                    qtcompat::fmt_g(v)
                }
            };
            let mut got: Vec<String> = window
                .seen
                .iter()
                .filter(|s| s.rect.center().y > top && s.rect.center().y < bottom)
                .filter_map(|s| s.numeric.clone())
                .map(|(min, max, step, text)| {
                    format!("{} {} {} | {text}", num(min), num(max), num(step))
                })
                .collect();
            let mut expected = want
                .get(&(kind.to_string(), title.to_string()))
                .cloned()
                .unwrap_or_default();
            if title == "Embedded Transform" {
                for line in got.iter_mut().chain(&mut expected) {
                    line.truncate(line.find(" | ").expect("a text"));
                }
            }
            got.sort();
            expected.sort();
            checked += expected.len();
            if got != expected {
                problems.push(format!(
                    "{kind} > {title}:\n  window   {got:?}\n  original {expected:?}"
                ));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "{} Inspector sections differ from the original:\n{}",
        problems.len(),
        problems.join("\n")
    );
    assert!(checked >= 350, "only {checked} spin boxes checked");
}

/// Under a comma-decimal locale the fields show and take `12,5`, as Qt's
/// spin boxes do under `LC_ALL=nl_NL`, and the rundown still saves `12.5`
/// (item 277).
#[test]
fn a_comma_locale_shows_commas_and_saves_points() {
    let defaults = read_defaults();
    let mut window = Window::new();
    caspar_widgets::set_number_locale(&window.ctx, qtcompat::locale::NumberLocale::named("nl_NL"));
    window.open(&defaults["ROTATION"]);
    window.idle(2);
    let shown = |w: &Window| {
        w.row_inputs("Rotation", "Rotation").expect("row")[0]
            .numeric
            .clone()
            .expect("a spin box")
            .3
    };
    assert_eq!(shown(&window), "0,00");
    window
        .edit(&read_edit(&["Rotation", "Rotation", "spin", "12,5"]))
        .expect("edit");
    crate::host::undo::commit_inspector_edit(&mut window.vm);
    let saved = String::from_utf8(window.save()).expect("utf-8");
    assert!(saved.contains("<rotation>12.5</rotation>"), "{saved}");
    assert_eq!(shown(&window), "12,50");
}

/// Random Inspector edit sequences against the original's (item 349).
///
/// `oracle/inspector_window/sequences.txt` (gen_sequences.py) opens rundowns
/// of a few rows and takes random steps on them: another row made current,
/// edits of the current row's fields (with random values), target changes,
/// Edit > Undo and Edit > Redo. After every step the rundown is saved and
/// each row that changed is written out with the undo and redo texts; the
/// transcript must match what `inspector_sequence_oracle` recorded from the
/// C++ window, except for the sequences listed in
/// `tests/golden/inspector_sequences.known` with the reason.
mod sequences {
    use super::*;
    use std::io::Read as _;

    #[derive(Debug)]
    enum Step {
        Select(usize),
        Edit(Vec<Edit>),
        Undo,
        Redo,
    }

    #[derive(Debug)]
    struct Sequence {
        head: String,
        types: Vec<String>,
        steps: Vec<(String, Step)>,
    }

    fn read_sequences() -> Vec<Sequence> {
        let text = std::fs::read_to_string(format!("{ROOT}/oracle/inspector_window/sequences.txt"))
            .expect("sequences.txt");
        let mut out: Vec<Sequence> = Vec::new();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(head) = line.strip_prefix("== ") {
                let types = head
                    .split_once(':')
                    .map(|(_, t)| t.split_whitespace().map(str::to_string).collect())
                    .unwrap_or_default();
                out.push(Sequence {
                    head: head.to_string(),
                    types,
                    steps: Vec::new(),
                });
                continue;
            }
            let steps = &mut out.last_mut().expect("a step after a sequence").steps;
            if let Some(rest) = line.strip_prefix('+') {
                let parts: Vec<&str> = rest.split('|').collect();
                assert_eq!(parts.len(), 4, "bad edit {line}");
                let Some((text, Step::Edit(edits))) = steps.last_mut() else {
                    panic!("+ after a step that is not an edit: {line}");
                };
                edits.push(read_edit(&parts));
                text.push('\n');
                text.push_str(line);
                continue;
            }
            let step = if let Some(row) = line.strip_prefix("select ") {
                Step::Select(row.parse().expect("row"))
            } else if let Some(rest) = line.strip_prefix("edit ") {
                let parts: Vec<&str> = rest.split('|').collect();
                assert_eq!(parts.len(), 4, "bad edit {line}");
                Step::Edit(vec![read_edit(&parts)])
            } else if line == "undo" {
                Step::Undo
            } else if line == "redo" {
                Step::Redo
            } else {
                panic!("bad step {line}");
            };
            steps.push((line.to_string(), step));
        }
        out
    }

    /// The transcript by sequence head.
    fn split(text: &str) -> BTreeMap<String, String> {
        text.split("\n== ")
            .skip(1)
            .map(|block| {
                let (head, body) = block.split_once('\n').unwrap_or((block, ""));
                (head.to_string(), body.trim_end().to_string())
            })
            .collect()
    }

    fn read_golden() -> BTreeMap<String, String> {
        let path = format!("{ROOT}/crates/caspar-ui/tests/golden/inspector_sequences.golden.gz");
        let file = std::fs::File::open(path).expect("inspector_sequences.golden.gz");
        let mut text = String::new();
        flate2::read::GzDecoder::new(file)
            .read_to_string(&mut text)
            .expect("gzip");
        split(&text)
    }

    /// Sequence heads the window answers differently, on purpose, with the reason.
    fn read_known() -> BTreeMap<String, String> {
        let path = format!("{ROOT}/crates/caspar-ui/tests/golden/inspector_sequences.known");
        let Ok(text) = std::fs::read_to_string(path) else {
            return BTreeMap::new();
        };
        let mut out = BTreeMap::new();
        let mut reason = String::new();
        for line in text.lines() {
            if let Some(r) = line.strip_prefix("# ") {
                reason = r.to_string();
            } else if !line.trim().is_empty() {
                out.insert(line.trim().to_string(), reason.clone());
            }
        }
        out
    }

    /// The saved rundown's top-level rows, as File > Save writes each.
    fn rows_of(saved: &[u8]) -> Vec<String> {
        let text = String::from_utf8_lossy(saved);
        let mut rows = Vec::new();
        let mut rest = &text[..];
        while let Some(at) = rest.find("\n    <item>\n") {
            let Some(end) = rest[at..].find("\n    </item>") else {
                break;
            };
            let end = at + end + 12;
            rows.push(rest[at + 1..end].to_string());
            rest = &rest[end..];
        }
        rows
    }

    fn texts(w: &Window) -> String {
        let stack = w.vm.rundown().undo_stack();
        format!(
            "undo: \"{}\" redo: \"{}\"",
            stack.undo_text().unwrap_or_default(),
            stack.redo_text().unwrap_or_default()
        )
    }

    impl Window {
        fn play(&mut self, s: &Sequence, defaults: &BTreeMap<String, String>) -> String {
            let mut out = Vec::new();
            let mut items = String::new();
            for kind in &s.types {
                let Some(item) = defaults.get(kind) else {
                    return format!("error: no item of type {kind} in defaults.xml");
                };
                items.push_str(item);
            }
            let mut rows = rows_of(&self.open(&items));
            out.push(format!("start: {} rows", rows.len()));
            for (i, row) in rows.iter().enumerate() {
                out.push(format!("row {i}:\n{row}"));
            }
            let mut current = 0;
            for (line, step) in &s.steps {
                out.push(format!("-- {line}"));
                match step {
                    Step::Select(row) => {
                        let id = self.vm.rundown().tree().top_level().get(*row).copied();
                        let Some(id) = id else {
                            out.push(format!("error: no row {row}"));
                            continue;
                        };
                        self.vm.edit(|r| r.select(Some(id), &[id]));
                        current = *row;
                    }
                    Step::Undo
                        if self.vm.rundown().undo_stack().undo_text() == Some("Paste Items") =>
                    {
                        // As the oracle: the open is never undone.
                        out.push("skipped: the open (Paste Items) is not undone".to_string());
                    }
                    Step::Undo | Step::Redo => {
                        if matches!(step, Step::Undo) {
                            crate::host::undo::undo(&mut self.vm);
                        } else {
                            crate::host::undo::redo(&mut self.vm);
                        }
                        self.idle(3);
                        // The oracle clicks the row again: the original's
                        // Inspector is left on the deleted row after an undo
                        // (known issue 104).
                        let id = self.vm.rundown().tree().top_level().get(current).copied();
                        if let Some(id) = id {
                            self.vm.edit(|r| r.select(Some(id), &[id]));
                        }
                    }
                    Step::Edit(edits) => {
                        for e in edits {
                            match self.edit(e) {
                                Ok(Some(note)) => out.push(note),
                                Ok(None) => {}
                                Err(problem) => {
                                    self.idle(2);
                                    out.push(format!("skipped: {problem}"));
                                    break;
                                }
                            }
                        }
                    }
                }
                self.idle(3);
                let now = rows_of(&self.save());
                if now.len() != rows.len() {
                    out.push(format!("rows: {}", now.len()));
                }
                for (i, row) in now.iter().enumerate() {
                    if rows.get(i) != Some(row) {
                        out.push(format!("row {i}:\n{row}"));
                    }
                }
                rows = now;
                out.push(texts(self));
            }
            out.join("\n")
        }
    }

    /// The first step where the two transcripts part, with a few lines
    /// around it, so a failure reads without the whole sequence.
    fn first_difference(expected: &str, got: &str) -> String {
        let a: Vec<&str> = expected.lines().collect();
        let b: Vec<&str> = got.lines().collect();
        let at = a
            .iter()
            .zip(&b)
            .position(|(x, y)| x != y)
            .unwrap_or(a.len().min(b.len()));
        // Back to the step's own line.
        let step = (0..=at.min(a.len().saturating_sub(1)))
            .rev()
            .find(|&i| a.get(i).is_some_and(|l| l.starts_with("-- ")))
            .unwrap_or(0);
        let window = |lines: &[&str]| {
            lines
                .iter()
                .skip(step)
                .take(at - step + 12)
                .copied()
                .collect::<Vec<_>>()
                .join("\n")
        };
        format!("--- original\n{}\n--- window\n{}", window(&a), window(&b))
    }

    // The C++ oracle's transcripts hold these quirks; the test fails if the
    // window loses one of them.
    // difference: panel-inspector/spin-box-two-undo-fields
    // difference: panel-inspector/press-on-disabled-field-ends-gesture
    // difference: panel-inspector/target-label-previous-text-drop-down-press
    #[test]
    fn random_inspector_sequences_save_what_the_original_saves() {
        let sequences = read_sequences();
        let golden = read_golden();
        let known = read_known();
        let defaults = read_defaults();
        // INSPECTOR_SEQUENCES=<n> plays only the first n (while fixing).
        let limit = std::env::var("INSPECTOR_SEQUENCES")
            .ok()
            .and_then(|n| n.parse().ok())
            .unwrap_or(usize::MAX);
        let mut window = Window::new();
        let mut transcript = String::from("# The Rust window, same sequences.\n");
        for s in sequences.iter().take(limit) {
            transcript.push_str(&format!("\n== {}\n{}\n", s.head, window.play(s, &defaults)));
        }
        if let Ok(dir) = std::env::var("INSPECTOR_WINDOW_OUT") {
            std::fs::write(format!("{dir}/inspector_sequences.rust.txt"), &transcript).ok();
        }
        let ours = split(&transcript);

        let mut differ = Vec::new();
        let mut stale = Vec::new();
        for s in sequences.iter().take(limit) {
            let expected = golden
                .get(&s.head)
                .map(String::as_str)
                .unwrap_or("(not in the golden)");
            let got = ours.get(&s.head).map(String::as_str).unwrap_or("(not run)");
            let listed = known.contains_key(&s.head);
            if got != expected && !listed {
                differ.push(format!(
                    "== {}\n{}",
                    s.head,
                    first_difference(expected, got)
                ));
            } else if got == expected && listed {
                stale.push(s.head.clone());
            }
        }
        if limit == usize::MAX {
            assert_eq!(
                golden.len(),
                sequences.len(),
                "the golden has every sequence"
            );
        }
        assert!(
            differ.is_empty(),
            "{} of {} sequences differ from the original:\n\n{}",
            differ.len(),
            sequences.len().min(limit),
            differ.join("\n\n")
        );
        assert!(
            stale.is_empty(),
            "listed as known differences but now the same: {stale:?}"
        );
    }

    fn edit(section: &str, label: &str, action: &str, value: &str) -> Edit {
        Edit {
            section: section.into(),
            label: label.into(),
            nth: 0,
            action: action.into(),
            value: value.into(),
        }
    }

    /// The same spin box edited twice is two undo steps, as in the original
    /// (the press is the line edit's, the keys the box's).
    #[test]
    fn the_same_spin_box_edited_twice_is_two_undo_steps() {
        let defaults = read_defaults();
        let mut window = Window::new();
        window.open(&defaults["ROTATION"]);
        for value in ["111", "50"] {
            window
                .edit(&edit("Rotation", "Rotation", "spin", value))
                .expect("edit");
        }
        crate::host::undo::undo(&mut window.vm);
        window.idle(2);
        let saved = String::from_utf8(window.save()).expect("utf-8");
        assert!(saved.contains("<rotation>111</rotation>"), "{saved}");
    }

    /// The Group's watch Folder is an editable list: typing in it twice is two
    /// undo steps, as with a spin box (deep review of #352).
    #[test]
    fn the_watch_folder_typed_twice_is_two_undo_steps() {
        let defaults = read_defaults();
        let mut window = Window::new();
        window.open(&defaults["GROUP"]);
        window
            .edit(&edit("Group", "Watch Folder", "check", "flip"))
            .expect("watch on");
        for value in ["INCOMING", "INCOMING/NEWS"] {
            window
                .edit(&edit("Group", "Folder", "text", value))
                .expect("folder");
        }
        crate::host::undo::undo(&mut window.vm);
        window.idle(2);
        let saved = String::from_utf8(window.save()).expect("utf-8");
        assert!(saved.contains(">INCOMING<"), "{saved}");
        assert!(!saved.contains("INCOMING/NEWS"), "{saved}");
    }

    /// A Crop row's Left survives being selected again (C++ known issue 105:
    /// the original truncates it to whole pixels and writes it back).
    // difference: panel-inspector/crop-selection-never-writes-left
    #[test]
    fn crop_left_is_kept_when_the_row_is_selected_again() {
        let defaults = read_defaults();
        let crop = defaults["CROP"].replace("<left>0</left>", "<left>0.0505208</left>");
        assert!(crop.contains("0.0505208"));
        let mut window = Window::new();
        window.open(&format!("{crop}{}", defaults["MOVIE"]));
        // The Left spin box shows another value first.
        window
            .edit(&edit("Crop", "Left", "spin", "200"))
            .expect("edit");
        crate::host::undo::undo(&mut window.vm);
        window.idle(2);
        for row in [1, 0] {
            let id = window.vm.rundown().tree().top_level()[row];
            window.vm.edit(|r| r.select(Some(id), &[id]));
            window.idle(3);
        }
        let saved = String::from_utf8(window.save()).expect("utf-8");
        assert!(saved.contains("<left>0.0505208</left>"), "{saved}");
    }
}

/// The Auto-Loop row (item 271): opening a rundown selects its first row and
/// loads it into the Inspector, which must not tell the on-air layer that an
/// Auto-Loop row's switch changed (that started its loop with no Play). The
/// delay box writes only the delay, as the C++ widget's two slots do, so a
/// new delay never restarts a running countdown; the box writes the switch.
#[test]
fn the_auto_loop_row_reports_only_what_the_operator_changed() {
    let defaults = read_defaults();
    let mut window = Window::new();
    for kind in ["MOVIE", "STILL"] {
        let item =
            defaults[kind].replace("<autoloop>false</autoloop>", "<autoloop>true</autoloop>");
        window.open(&item);
        window.idle(3);
        let auto_loop = |effects: Vec<(_, Effect)>| -> Vec<Effect> {
            effects
                .into_iter()
                .map(|(_, e)| e)
                .filter(|e| {
                    matches!(
                        e,
                        Effect::AutoLoopChanged { .. } | Effect::AutoLoopDelayChanged { .. }
                    )
                })
                .collect()
        };
        assert_eq!(
            auto_loop(window.vm.take_effects()),
            [],
            "{kind}: selecting the row reports nothing"
        );
        let section = if kind == "MOVIE" { "Video" } else { "Image" };
        let edit = |nth, action: &str, value: &str| Edit {
            section: section.into(),
            label: "Auto-Loop".into(),
            nth,
            action: action.into(),
            value: value.into(),
        };
        window.edit(&edit(1, "spin", "9")).expect("delay");
        let item_id = window.vm.rundown().current().expect("current row");
        assert_eq!(
            auto_loop(window.vm.take_effects()),
            [Effect::AutoLoopDelayChanged {
                item: item_id,
                seconds: 9
            }],
            "{kind}: the delay box writes the delay only"
        );
        window.edit(&edit(0, "check", "flip")).expect("switch");
        window.idle(2);
        assert_eq!(
            auto_loop(window.vm.take_effects()),
            [Effect::AutoLoopChanged {
                item: item_id,
                auto_loop: false
            }],
            "{kind}: the box writes the switch only"
        );
        assert_eq!(
            window.vm.rundown().tree().command(item_id).auto_loop(),
            Some((false, 9))
        );
    }
}

/// Item 272: selecting a group reads the server's media names for its watch
/// folders (`WatchFolders::libraryNames`). With 50,000 clips the C++ reads
/// them all from the database on every selection; here they are read once
/// and kept until the Library changes (`MediaChangedEvent`), and the folders
/// offered are the same as a fresh read gives.
#[test]
fn selecting_groups_reads_the_library_once_until_it_changes() {
    const CLIPS: usize = 50_000;
    let defaults = read_defaults();
    let mut window = Window::new();
    let rows: Vec<caspar_db::LibraryModel> = (0..CLIPS)
        .map(|i| caspar_db::LibraryModel {
            name: format!("FOLDER{}/SUB{}/CLIP{i:05}", i % 40, i % 7),
            label: format!("CLIP{i:05}"),
            device_name: "Studio A".into(),
            r#type: if i % 10 == 0 { "STILL" } else { "MOVIE" }.into(),
            id: 0,
            thumbnail_id: 0,
            timecode: String::new(),
            timecode_null: false,
            size: -1,
            timestamp: None,
        })
        .collect();
    let db = window.services.core.database.clone();
    db.update_library_media("127.0.0.1", &[], &rows);
    // A template folder is no media folder (`getLibraryMediaByDeviceAddress`).
    db.update_library_template(
        "127.0.0.1",
        &[],
        &[caspar_db::LibraryModel {
            name: "GRAPHICS/LOWER".into(),
            label: "LOWER".into(),
            device_name: "Studio A".into(),
            r#type: "TEMPLATE".into(),
            id: 0,
            thumbnail_id: 0,
            timecode: String::new(),
            timecode_null: false,
            size: -1,
            timestamp: None,
        }],
    );
    let group = defaults["GROUP"].clone();
    window.open(&format!("{group}{group}"));
    let groups = window.vm.rundown().tree().top_level().to_vec();
    assert_eq!(groups.len(), 2);
    let reads = |w: &Window| w.hosting.kept.library_names.borrow().reads;
    assert_eq!(reads(&window), 1, "the first selection reads the names");

    // The old path, for the record: every selection read the whole Library.
    let device = window
        .services
        .core
        .devices
        .device_model_by_name("Studio A")
        .expect("Studio A");
    let started = std::time::Instant::now();
    let fresh: Vec<String> = db
        .get_library_media_by_device_address(&device.address)
        .into_iter()
        .map(|m| m.name)
        .collect();
    let read_ms = started.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(fresh.len(), CLIPS + 4, "with the four clips every case has");

    const CLICKS: usize = 20;
    let started = std::time::Instant::now();
    for i in 0..CLICKS {
        let id = groups[(i + 1) % 2];
        window.vm.edit(|r| r.select(Some(id), &[id]));
        window.idle(1);
    }
    let per_click_ms = started.elapsed().as_secs_f64() * 1000.0 / CLICKS as f64;
    eprintln!(
        "group selection with {CLIPS} clips: {per_click_ms:.1} ms a frame \
         (a database read of the names alone: {read_ms:.1} ms)"
    );
    assert_eq!(reads(&window), 1, "{CLICKS} selections, no new read");

    // The folders the group offers are a fresh read's.
    let kept = window
        .hosting
        .kept
        .library_names
        .borrow_mut()
        .names(&window.services.core, &device.address);
    assert_eq!(kept, fresh);
    assert!(!kept.iter().any(|n| n.starts_with("GRAPHICS/")));
    let folders = window
        .hosting
        .kept
        .library_names
        .borrow_mut()
        .folders(&window.services.core, &device.address);
    assert_eq!(folders, watch_folder_rules::folders_of(&fresh));
    assert!(folders.contains(&"FOLDER3/SUB2".to_string()));

    // The Library changes: the next selection reads it again.
    let mut more = rows.clone();
    more.push(caspar_db::LibraryModel {
        name: "NEWFOLDER/CLIP".into(),
        ..rows[1].clone()
    });
    db.update_library_media("127.0.0.1", &[], &more[CLIPS..]);
    window
        .services
        .core
        .events
        .fire(caspar_core::events::MediaChangedEvent::default());
    window.vm.edit(|r| r.select(Some(groups[1]), &[groups[1]]));
    window.idle(1);
    assert_eq!(reads(&window), 2);
    let kept = window
        .hosting
        .kept
        .library_names
        .borrow_mut()
        .names(&window.services.core, &device.address);
    assert!(kept.contains(&"NEWFOLDER/CLIP".to_string()));
}

/// When each edit takes effect, a key or click at a time (item 399).
#[path = "inspector_timing_tests.rs"]
mod timing;
