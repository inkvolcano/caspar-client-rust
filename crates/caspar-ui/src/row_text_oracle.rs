//! What every row shows, against the original (work item 411).
//!
//! The autoplay oracle (oracle/autoplay, see oracle/row_text/README.md)
//! opens each case's rundown in the original `RundownTreeWidget`, plays one
//! row of it through every state (loaded, playing, paused, resumed,
//! stopped, played again, next, cleared) on a server that reports its clip
//! over OSC, and at each `texts` step writes the text of every visible
//! label and button of every row on screen
//! (`tests/golden/row_text.transcript`). The cases
//! (`tests/golden/row_text.cases`, from oracle/row_text/make_cases.py) cover
//! every item type, with the timed types again under each setting that
//! changes a row's text.
//!
//! Here the same rundown is opened in the window's rundown
//! ([`HostedPanels`], one [`OnAirHost`] per tab as the window keeps them),
//! the same steps are taken at the same moments, the OSC the oracle's
//! server sent is handed over at the moment it was sent, and at each
//! `texts` step the rundown panel is drawn and the texts painted on each
//! row are read back. Each row's texts must be the original's.

use std::collections::BTreeMap;
use std::sync::Arc;

use caspar_onair::{Env, Settings};
use caspar_osc::{OscSubscriptionRegistry, OscValue};
use caspar_playout::{DeviceTarget, Targets};
use caspar_rundown::{ActionSource, Host, ItemId, PlayoutType};
use caspar_rundown_tabs::TabId;

use crate::config::Config;
use crate::hosted::HostedPanels;
use crate::onair_host::OnAirHost;
use crate::rundown_vm::{Connections, CoreRundownVm};

const CASES: &str = include_str!("../tests/golden/row_text.cases");
const TRANSCRIPT: &str = include_str!("../tests/golden/row_text.transcript");
/// Rows whose texts differ from the original on purpose, with the reason
/// (`case path ms` then a tab and the reason).
const KNOWN: &str = include_str!("../tests/golden/row_text.known");

const MAIN: &str = "Studio A";

// ---------------------------------------------------------------------------
// The cases and the transcript
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Clone)]
struct Case {
    name: String,
    units: (String, String),
    config: Vec<(String, String)>,
    xml: String,
}

fn parse_cases(text: &str) -> BTreeMap<String, Case> {
    let mut cases = BTreeMap::new();
    let mut current = Case::default();
    for line in text.lines() {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "case" => {
                current = Case {
                    name: rest.trim().to_string(),
                    ..Case::default()
                }
            }
            "units" => {
                let mut words = rest.split(' ');
                current.units = (
                    words.next().unwrap_or_default().to_string(),
                    words.next().unwrap_or_default().to_string(),
                );
            }
            "config" => {
                let (name, value) = rest.split_once(' ').unwrap_or((rest, ""));
                current.config.push((name.to_string(), value.to_string()));
            }
            "xml" => current.xml = rest.to_string(),
            "end" => {
                cases.insert(current.name.clone(), current.clone());
            }
            _ => {}
        }
    }
    cases
}

/// One shown text: its kind (label or button) and text.
type Shown = (String, String);

#[derive(Debug, Clone)]
enum Line {
    Do {
        at: u64,
        action: String,
        row: String,
    },
    Osc {
        at: u64,
        path: String,
        args: Vec<OscValue>,
    },
    /// A `texts` step's rows, top to bottom: the path and what it shows.
    Rows {
        at: u64,
        rows: Vec<(String, Vec<Shown>, Vec<String>)>,
    },
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// A rich-text table's rows as they read: each row's cells run together,
/// tags dropped and entities read.
fn table_lines(html: &str) -> Vec<String> {
    html.split("<tr>")
        .skip(1)
        .map(|row| {
            let mut text = String::new();
            let mut in_tag = false;
            for c in row.chars() {
                match c {
                    '<' => in_tag = true,
                    '>' => in_tag = false,
                    c if !in_tag => text.push(c),
                    _ => {}
                }
            }
            text.replace("&nbsp;", " ")
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&amp;", "&")
        })
        .collect()
}

fn parse_transcript(text: &str) -> BTreeMap<String, Vec<Line>> {
    let mut cases = BTreeMap::new();
    let mut name = String::new();
    let mut lines: Vec<Line> = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.splitn(7, ' ').collect();
        match words[0] {
            "case" => {
                name = line[5..].trim().to_string();
                lines = Vec::new();
            }
            "end" => {
                cases.insert(name.clone(), std::mem::take(&mut lines));
            }
            "do" => {
                let at = words[1].parse().unwrap();
                let action = words[2].to_string();
                let row = words.get(3).copied().unwrap_or_default().to_string();
                if action == "texts" {
                    lines.push(Line::Rows {
                        at,
                        rows: Vec::new(),
                    });
                } else {
                    lines.push(Line::Do { at, action, row });
                }
            }
            "osc" => {
                let parts: Vec<&str> = line.split(' ').collect();
                let args = parts[3..]
                    .iter()
                    .map(|a| match a.split_once(':') {
                        Some(("f", f)) => OscValue::Float(f.parse().unwrap()),
                        Some((_, s)) => OscValue::String(s.to_string()),
                        None => OscValue::String(a.to_string()),
                    })
                    .collect();
                lines.push(Line::Osc {
                    at: parts[1].parse().unwrap(),
                    path: parts[2].to_string(),
                    args,
                });
            }
            "row" => {
                if let Some(Line::Rows { rows, .. }) = lines.last_mut() {
                    rows.push((words[2].to_string(), Vec::new(), Vec::new()));
                }
            }
            "text" => {
                // text <path> <x> <y> <kind> <name> <text>
                let kind = words[4].to_string();
                let shown = unescape(words.get(6).copied().unwrap_or_default());
                if let Some(Line::Rows { rows, .. }) = lines.last_mut() {
                    if let Some((_, texts, tips)) = rows.last_mut() {
                        if kind == "tip" {
                            tips.push(shown);
                        } else if shown.starts_with("<table") {
                            // The group's type list: a rich-text table, one
                            // line a row, as it reads on screen.
                            texts
                                .extend(table_lines(&shown).into_iter().map(|l| (kind.clone(), l)));
                        } else {
                            texts.push((kind, shown));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    cases
}

// ---------------------------------------------------------------------------
// The window side
// ---------------------------------------------------------------------------

/// Studio A, PAL, connected; what is written to it is dropped (the AMCP is
/// item 205's).
#[derive(Clone)]
struct Studio(Settings);

impl Env for Studio {
    fn targets(&self, device: &str) -> Targets {
        Targets {
            primary: (device == MAIN).then(|| DeviceTarget::new(MAIN, true, 0)),
            shadows: Vec::new(),
        }
    }
    fn channel_fps(&self, device: &str) -> Option<Vec<f64>> {
        (!device.is_empty()).then(|| {
            if device == MAIN {
                vec![25.0]
            } else {
                vec![0.0]
            }
        })
    }
    fn settings(&self) -> Settings {
        self.0.clone()
    }
}

impl crate::onair_host::Servers for Studio {
    fn send(&self, _device: &str, _command: &str) {}
    fn address_of(&self, name: &str) -> Option<String> {
        (name == MAIN).then(|| "127.0.0.1".to_string())
    }
}

struct Desk;

impl Host for Desk {
    fn preview_channel(&self, _: &str) -> i32 {
        0
    }
    fn is_channel_locked(&self, _: &str, _: i32) -> bool {
        false
    }
    fn in_library(&self, _: &str, _: &str) -> bool {
        true
    }
    fn is_caspar_device(&self, device: &str) -> bool {
        device == MAIN
    }
    fn show_last_action(&self) -> bool {
        false
    }
    fn active_indicator_per_channel(&self) -> bool {
        true
    }
    fn autostep_mode(&self) -> bool {
        false
    }
    fn time_of_day_ms(&self) -> u32 {
        12 * 3600 * 1000
    }
}

fn playout_type(action: &str) -> PlayoutType {
    match action {
        "stop" => PlayoutType::Stop,
        "playnow" => PlayoutType::PlayNow,
        "next" => PlayoutType::Next,
        "load" => PlayoutType::Load,
        "pause" => PlayoutType::PauseResume,
        "clear" => PlayoutType::Clear,
        "clearvideolayer" => PlayoutType::ClearVideoLayer,
        "clearchannel" => PlayoutType::ClearChannel,
        "update" => PlayoutType::Update,
        _ => PlayoutType::Play,
    }
}

fn find_row(vm: &CoreRundownVm, tab: TabId, path: &str) -> Option<ItemId> {
    let tree = vm.rundown_of(tab)?.tree();
    let mut parent = None;
    let mut found = None;
    for index in path.split('.') {
        let index: usize = index.parse().ok()?;
        let children = tree.children(parent);
        found = Some(*children.get(index)?);
        parent = found;
    }
    found
}

struct Window {
    hosted: HostedPanels,
    tab: TabId,
    registry: Arc<OscSubscriptionRegistry>,
    /// The tab's on-air clock at the case's start.
    base: u64,
    ctx: eframe::egui::Context,
    /// The case's clock as the window last saw it.
    at: u64,
}

/// The wall clock the window's panels read at case millisecond `at`.
fn wall(at: u64) -> chrono::DateTime<chrono::Local> {
    use chrono::TimeZone;
    chrono::Local
        .with_ymd_and_hms(2026, 12, 10, 12, 0, 0)
        .unwrap()
        + chrono::Duration::milliseconds(at as i64)
}

impl Window {
    fn open(case: &Case) -> Window {
        let mut config = Config::schema_defaults();
        config.set("DelayType", case.units.0.clone());
        config.set("DurationUnit", case.units.1.clone());
        for (name, value) in &case.config {
            config.set(name.clone(), value.clone());
        }
        let mut vm = CoreRundownVm::in_memory();
        let tab = vm.active_tab().expect("a tab");
        vm.set_settings(crate::settings_services::appearance::display_settings(
            &config,
        ));
        vm.set_channel_fps([(MAIN.to_string(), vec![25.0])].into_iter().collect());
        vm.load_xml(tab, &case.xml)
            .expect("the case's rundown reads");
        vm.set_connections(Connections {
            servers: [MAIN.to_string()].into_iter().collect(),
            gpi: false,
        });
        vm.settle();
        let mut hosted = HostedPanels::new(&config, None, false);
        hosted.rundown.model = vm;
        let studio = Studio(Settings {
            delay_type: case.units.0.clone(),
            duration_unit: case.units.1.clone(),
            ..Settings::default()
        });
        hosted.outside_override = Some(Arc::new(move || crate::onair_host::Outside {
            servers: Box::new(studio.clone()),
            host: Box::new(Desk),
            gpo: None,
            preview_redirect: false,
            runtime: None,
        }));
        let registry = Arc::new(OscSubscriptionRegistry::new());
        let onair = OnAirHost::with_registry(registry.clone());
        let base = onair.now_ms();
        hosted.onair.insert(tab, onair);
        let mut window = Window {
            hosted,
            tab,
            registry,
            base,
            ctx: eframe::egui::Context::default(),
            at: 0,
        };
        window.frame();
        window
    }

    /// Moves the clocks on to case millisecond `at` and runs what is due.
    fn run_until(&mut self, at: u64) {
        while self.at < at {
            // The window's frames: the original's timers fire in between,
            // so the clock moves in small steps.
            let next = (self.at + 10).min(at);
            self.at = next;
            if let Some(onair) = self.hosted.onair.get_mut(&self.tab) {
                let target = self.base + next;
                let now = onair.now_ms();
                if target > now {
                    onair.advance(target - now);
                }
            }
            self.frame();
        }
    }

    /// One frame of the window's work, without drawing.
    fn frame(&mut self) {
        self.hosted.play(None);
        for _ in 0..16 {
            if self.hosted.next_due() != Some(std::time::Duration::ZERO) {
                break;
            }
            self.hosted.play(None);
        }
        self.hosted.pump(wall(self.at), None);
        self.hosted.rundown.model.pump(&Desk);
    }

    fn act(&mut self, action: &str, row: &str) {
        let Some(item) = find_row(&self.hosted.rundown.model, self.tab, row) else {
            return;
        };
        self.hosted.execute_playout(
            None,
            playout_type(action),
            ActionSource::KeyPress,
            Some(item),
            false,
        );
        self.frame();
    }

    fn osc(&mut self, path: &str, args: &[OscValue]) {
        self.registry.dispatch(path, args);
    }

    /// The rundown drawn; each row's painted texts, top to bottom.
    fn texts(&mut self) -> Vec<Vec<String>> {
        let input = || eframe::egui::RawInput {
            screen_rect: Some(eframe::egui::Rect::from_min_size(
                eframe::egui::Pos2::ZERO,
                eframe::egui::vec2(1800.0, 4000.0),
            )),
            ..Default::default()
        };
        self.ctx.enable_accesskit();
        let mut output = None;
        for _ in 0..2 {
            let hosted = &mut self.hosted;
            let mut out = self.ctx.run_ui(input(), |ui| hosted.rundown.ui(ui));
            out.textures_delta.clear();
            output = Some(out);
        }
        let output = output.unwrap();
        // The rows: the tree's items, as a screen reader sees them.
        let mut rows: Vec<eframe::egui::Rect> = output
            .platform_output
            .accesskit_update
            .as_ref()
            .map(|update| {
                update
                    .nodes
                    .iter()
                    .filter(|(_, node)| node.role() == eframe::egui::accesskit::Role::TreeItem)
                    .filter_map(|(_, node)| node.bounds())
                    .map(|b| {
                        eframe::egui::Rect::from_min_max(
                            eframe::egui::pos2(b.x0 as f32, b.y0 as f32),
                            eframe::egui::pos2(b.x1 as f32, b.y1 as f32),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        rows.sort_by(|a, b| a.top().total_cmp(&b.top()));
        let mut texts = vec![Vec::new(); rows.len()];
        let mut found = Vec::new();
        for clipped in &output.shapes {
            collect_texts(&clipped.shape, &mut found);
        }
        for (pos, text) in found {
            if let Some(row) = rows
                .iter()
                .position(|r| r.contains(pos + eframe::egui::vec2(1.0, 1.0)))
            {
                texts[row].push(text);
            }
        }
        texts
    }
}

fn collect_texts(shape: &eframe::egui::Shape, found: &mut Vec<(eframe::egui::Pos2, String)>) {
    match shape {
        eframe::egui::Shape::Text(text) => {
            let shown = text.galley.text().to_string();
            if !shown.trim().is_empty() {
                found.push((text.pos, shown));
            }
        }
        eframe::egui::Shape::Vec(shapes) => {
            for shape in shapes {
                collect_texts(shape, found);
            }
        }
        _ => {}
    }
}

/// The texts of one row as a sorted list, so the order in which the two
/// clients lay them out does not count.
fn sorted(texts: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut texts: Vec<String> = texts.into_iter().collect();
    texts.sort();
    texts
}

/// A row's texts that only one side shows.
fn only_in(a: &[String], b: &[String]) -> Vec<String> {
    let mut rest = b.to_vec();
    let mut only = Vec::new();
    for text in a {
        match rest.iter().position(|t| t == text) {
            Some(i) => {
                rest.remove(i);
            }
            None => only.push(text.clone()),
        }
    }
    only
}

/// One line of `row_text.known`: rows that differ from the original on
/// purpose, and exactly how.
struct Known {
    line: String,
    /// Case names: `*` stands for any run of characters.
    case: String,
    /// The row's path, or `*`.
    row: String,
    /// What only the original shows (`-`) and only the port (`+`): a text,
    /// or `~` and a pattern that any number of texts may match.
    original: Vec<Pattern>,
    port: Vec<Pattern>,
}

enum Pattern {
    Text(String),
    Any(regex::Regex),
}

fn glob(pattern: &str, text: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == text,
        Some((head, tail)) => {
            text.starts_with(head)
                && (0..=text.len() - head.len())
                    .filter(|&i| text.is_char_boundary(head.len() + i))
                    .any(|i| glob(tail, &text[head.len() + i..]))
        }
    }
}

/// Whether `patterns` say exactly `texts`: every text named once, the rest
/// matched by a pattern.
fn covers(patterns: &[Pattern], texts: &[String]) -> bool {
    let mut rest = texts.to_vec();
    for p in patterns {
        if let Pattern::Text(t) = p {
            match rest.iter().position(|r| r == t) {
                Some(i) => {
                    rest.remove(i);
                }
                None => return false,
            }
        }
    }
    rest.iter().all(|t| {
        patterns
            .iter()
            .any(|p| matches!(p, Pattern::Any(re) if re.is_match(t)))
    })
}

impl Known {
    fn excuses(&self, case: &str, row: &str, original: &[String], port: &[String]) -> bool {
        glob(&self.case, case)
            && (self.row == "*" || self.row == row)
            && covers(&self.original, original)
            && covers(&self.port, port)
    }
}

/// Plays a case and returns every difference, one line each. Marks the
/// known differences it met in `used`.
fn compare_case(case: &Case, lines: &[Line], known: &[Known], used: &mut [bool]) -> Vec<String> {
    let mut window = Window::open(case);
    let mut differences = Vec::new();
    for line in lines {
        let at = match line {
            Line::Do { at, .. } | Line::Osc { at, .. } | Line::Rows { at, .. } => *at,
        };
        window.run_until(at);
        match line {
            Line::Do { action, row, .. } => window.act(action, row),
            Line::Osc { path, args, .. } => window.osc(path, args),
            Line::Rows { at, rows } => {
                window.frame();
                let shown = window.texts();
                if shown.len() != rows.len() {
                    differences.push(format!(
                        "{} {at}: {} rows on screen, the original shows {}",
                        case.name,
                        shown.len(),
                        rows.len()
                    ));
                    continue;
                }
                for ((path, original, _tips), port) in rows.iter().zip(shown) {
                    let original = sorted(original.iter().map(|(_, t)| t.clone()));
                    let port = sorted(port);
                    if original == port {
                        continue;
                    }
                    let original_only = only_in(&original, &port);
                    let port_only = only_in(&port, &original);
                    let excused = known
                        .iter()
                        .position(|k| k.excuses(&case.name, path, &original_only, &port_only));
                    match excused {
                        Some(i) => used[i] = true,
                        None => differences.push(format!(
                            "{} {path} {at}: original {original:?}, port {port:?}",
                            case.name
                        )),
                    }
                }
            }
        }
    }
    differences
}

fn known() -> Vec<Known> {
    KNOWN
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let (case, row) = fields[0].split_once(' ').expect("<case> <row>");
            let mut known = Known {
                line: line.to_string(),
                case: case.to_string(),
                row: row.to_string(),
                original: Vec::new(),
                port: Vec::new(),
            };
            for field in &fields[1..] {
                let (side, text) = field.split_at(1);
                let pattern = match text.strip_prefix('~') {
                    Some(re) => {
                        Pattern::Any(regex::Regex::new(&format!("^(?:{re})$")).expect("a pattern"))
                    }
                    None => Pattern::Text(text.to_string()),
                };
                match side {
                    "-" => known.original.push(pattern),
                    "+" => known.port.push(pattern),
                    // The reason.
                    _ => {}
                }
            }
            known
        })
        .collect()
}

/// Every case: the rows show what the original's show, step by step.
// difference: panel-rundown/movie-time-display-shown
// difference: panel-rundown/badge-channel-from-start
// difference: panel-rundown/linked-clone-rows-show-synced
#[test]
fn every_row_shows_the_original_s_texts() {
    let cases = parse_cases(CASES);
    let transcripts = parse_transcript(TRANSCRIPT);
    assert_eq!(
        cases.keys().collect::<Vec<_>>(),
        transcripts.keys().collect::<Vec<_>>(),
        "the transcript is of these cases (oracle/row_text/build.sh)"
    );
    let known = known();
    let mut used = vec![false; known.len()];
    let only = std::env::var("ROW_TEXT_CASE").ok();
    let mut differences = Vec::new();
    for (name, case) in &cases {
        if only.as_deref().is_some_and(|o| !name.contains(o)) {
            continue;
        }
        differences.extend(compare_case(case, &transcripts[name], &known, &mut used));
    }
    if only.is_none() {
        for (k, used) in known.iter().zip(used) {
            if !used {
                differences.push(format!("row_text.known excuses nothing: {}", k.line));
            }
        }
    }
    assert!(
        differences.is_empty(),
        "{} rows differ from the original:\n{}",
        differences.len(),
        differences.join("\n")
    );
}
