//! The template preview scenarios of `scenarios.txt`, and how they drive a
//! real [`PreviewPanel`]. Shared by `tests/template_view.rs` (scripts only,
//! against a recording view) and `examples/template_parity.rs` (the system
//! web view, against Qt WebEngine).

#![allow(dead_code)]

use caspar_preview::media::mock::MockMedia;
use caspar_preview::preview::PreviewPanel;
use caspar_preview::services::mock::Mocks;
use caspar_preview::services::{LibraryItem, SelectedCommand, Settings, TemplateData};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The panel's web view size in the scenarios.
pub const PANEL: (f32, f32) = (640.0, 360.0);

/// One scenario.
#[derive(Clone, Debug, Default)]
pub struct Scenario {
    pub name: String,
    pub template: String,
    pub library: bool,
    pub design: (i32, i32),
    pub json: bool,
    pub uppercase: bool,
    pub stored: bool,
    pub newline: i32,
    pub fields: Vec<(String, String)>,
    pub steps: Vec<String>,
}

/// The folder with `scenarios.txt` and `templates/`.
pub fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/template_view")
}

/// `\n \r \t \\ \uXXXX` (UTF-16 units, so a surrogate pair is two escapes).
pub fn decode(text: &str) -> String {
    let mut units: Vec<u16> = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' || chars.peek().is_none() {
            let mut buf = [0u16; 2];
            units.extend_from_slice(c.encode_utf16(&mut buf));
            continue;
        }
        match chars.next().unwrap() {
            'n' => units.push(u16::from(b'\n')),
            'r' => units.push(u16::from(b'\r')),
            't' => units.push(u16::from(b'\t')),
            'u' => {
                let hex: String = chars.by_ref().take(4).collect();
                units.push(u16::from_str_radix(&hex, 16).expect("four hex digits"));
            }
            other => {
                let mut buf = [0u16; 2];
                units.extend_from_slice(other.encode_utf16(&mut buf));
            }
        }
    }
    String::from_utf16(&units).expect("no lone surrogates in scenarios")
}

/// Every scenario in `scenarios.txt`, in order.
pub fn load() -> Vec<Scenario> {
    let text = std::fs::read_to_string(folder().join("scenarios.txt")).expect("scenarios.txt");
    let mut out: Vec<Scenario> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        if word == "scenario" {
            out.push(Scenario {
                name: rest.to_string(),
                library: true,
                design: (1920, 1080),
                json: true,
                ..Scenario::default()
            });
            continue;
        }
        let s = out.last_mut().expect("a scenario line first");
        match word {
            "template" => s.template = rest.to_string(),
            "select" => s.library = rest == "library",
            "design" => {
                let (w, h) = rest.split_once('x').expect("WxH");
                s.design = (w.parse().unwrap(), h.parse().unwrap());
            }
            "json" => s.json = rest == "1",
            "uppercase" => s.uppercase = rest == "1",
            "stored" => s.stored = rest == "1",
            "newline" => s.newline = rest.parse().unwrap(),
            "field" => {
                let (key, value) = rest.split_once(' ').unwrap_or((rest, ""));
                s.fields.push((key.to_string(), decode(value)));
            }
            "step" => s.steps.push(rest.to_string()),
            other => panic!("unknown scenario line {other}"),
        }
    }
    out
}

struct Command(TemplateData);

impl SelectedCommand for Command {
    fn channel(&self) -> i32 {
        1
    }
    fn template(&self) -> Option<TemplateData> {
        Some(self.0.clone())
    }
}

/// A panel set up for a scenario: one server whose template path is
/// `templates/`, channel 1 in the scenario's design size.
pub struct Rig {
    pub panel: PreviewPanel,
    pub mocks: Mocks,
    /// The panel holds the command weakly, as the rundown owns it.
    command: Option<Arc<dyn SelectedCommand>>,
    scenario: Scenario,
}

impl Rig {
    pub fn new(scenario: &Scenario) -> Self {
        let mocks = Mocks::default();
        let templates = folder().join("templates").to_string_lossy().into_owned();
        mocks.devices.add("Main", 1, true);
        mocks.devices.update("Main", |d| {
            d.model.template_path = templates.clone();
            d.model.media_path = templates.clone();
            d.model.channel_formats = "design".to_string();
        });
        mocks
            .library
            .formats
            .lock()
            .unwrap()
            .insert("design".to_string(), scenario.design);
        mocks.settings.set("PreviewLegacyMode", "false");
        mocks.settings.set("PreviewTemplates", "true");
        let panel = PreviewPanel::new(mocks.services(), Arc::new(MockMedia::new()));
        Self {
            panel,
            mocks,
            command: None,
            scenario: scenario.clone(),
        }
    }

    fn item(kind: &str, name: &str) -> Option<LibraryItem> {
        Some(LibraryItem {
            name: name.to_string(),
            kind: kind.to_string(),
            device_name: "Main".to_string(),
        })
    }

    /// Select the scenario's template, as the Library or the rundown does.
    pub fn open(&mut self) {
        let s = &self.scenario;
        if s.library {
            self.panel
                .library_item_selected(Self::item("TEMPLATE", &s.template));
        } else {
            let command: Arc<dyn SelectedCommand> = Arc::new(Command(TemplateData {
                template_name: s.template.clone(),
                fields: s.fields.clone(),
                use_stored_data: s.stored,
                send_as_json: s.json,
                use_uppercase_data: s.uppercase,
                newline_behavior: s.newline,
            }));
            self.panel
                .rundown_item_selected(Self::item("TEMPLATE", &s.template), Some(&command));
            self.command = Some(command);
        }
        self.panel.show();
        self.panel
            .template_view_resized(egui::Vec2::new(PANEL.0, PANEL.1));
    }

    /// A step that is a button or a selection. False for the steps the
    /// harness handles (loaded, wait, shot).
    pub fn press(&mut self, step: &str) -> bool {
        let (cmd, arg) = step.split_once(' ').unwrap_or((step, ""));
        match cmd {
            "play" => self.panel.template_play(),
            "next" => self.panel.template_next(),
            "update" => self.panel.template_update(),
            "stop" => self.panel.template_stop(),
            // A still from the Library: the panel blanks the web view.
            "clear" => {
                self.command = None;
                self.panel
                    .library_item_selected(Self::item("STILL", "none"));
                self.panel.show();
            }
            "open" => {
                self.command = None;
                self.panel
                    .library_item_selected(Self::item("TEMPLATE", arg));
                self.panel.show();
            }
            _ => return false,
        }
        true
    }
}
