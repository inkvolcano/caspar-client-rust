//! The Inspector and the Simple Mode inspector in a window, with mock items.
//!
//!     cargo run -p caspar-panel-inspector --example inspector

use caspar_panel_inspector::host::{ItemId, ItemKind, Value};
use caspar_panel_inspector::mock::MockHost;
use caspar_panel_inspector::panel::InspectorPanel;
use caspar_panel_inspector::section::{Ctx, Section};
use caspar_panel_inspector::simple_inspector::SimpleInspector;
use caspar_panel_inspector::undo::{InspectorUndo, TreeId, UndoTarget};

/// The rundown, for undo: a snapshot is the items' Debug text.
struct Rundown<'a> {
    host: &'a MockHost,
    steps: &'a mut Vec<String>,
    captured: &'a mut Option<String>,
    label: String,
}

impl Rundown<'_> {
    fn serialize_tree(&self) -> String {
        let mut items: Vec<_> = self
            .host
            .items
            .iter()
            .map(|(id, (_, map))| format!("{id}:{map:?}"))
            .collect();
        items.sort();
        items.join("\n")
    }
}

impl UndoTarget for Rundown<'_> {
    fn active_tree(&self) -> Option<TreeId> {
        Some(1)
    }
    fn is_undo_restoring(&self, _tree: TreeId) -> bool {
        false
    }
    fn begin_capture(&mut self, _tree: TreeId) {
        *self.captured = Some(self.serialize_tree());
    }
    fn current_item_label(&self, _tree: TreeId) -> Option<(String, String)> {
        Some((self.label.clone(), String::new()))
    }
    fn commit_capture(&mut self, _tree: TreeId, description: &str) {
        if let Some(before) = self.captured.take() {
            if self.serialize_tree() != before {
                self.steps.push(description.to_string());
            }
        }
    }
}

struct App {
    host: MockHost,
    items: Vec<(ItemId, String)>,
    selected: Option<ItemId>,
    panel: InspectorPanel,
    simple: SimpleInspector,
    undo: InspectorUndo,
    steps: Vec<String>,
    captured: Option<String>,
}

impl App {
    fn new() -> Self {
        let mut host = MockHost::new();
        let mut items = Vec::new();
        let template = host.add_template();
        items.push((template, "lower3rd (template)".to_string()));
        let movie = host.add(
            ItemKind::Movie,
            "MOVIE",
            "AMB",
            &[
                ("transition", Value::Text("MIX".into())),
                ("transitionDuration", Value::Int(12)),
            ],
        );
        items.push((movie, "AMB (movie)".to_string()));
        let brightness = host.add(
            ItemKind::Brightness,
            "BRIGHTNESS",
            "Brightness",
            &[("brightness", Value::Float(1.0))],
        );
        items.push((brightness, "Brightness".to_string()));
        let http = host.add(
            ItemKind::HttpGet,
            "HTTPGET",
            "Http GET",
            &[("url", Value::Text("http://example.invalid/".into()))],
        );
        items.push((http, "Http GET".to_string()));
        let group = host.add(ItemKind::Group, "GROUP", "Group", &[]);
        items.push((group, "Group".to_string()));
        Self {
            host,
            items,
            selected: None,
            panel: InspectorPanel::new(),
            simple: SimpleInspector::new(),
            undo: InspectorUndo::new(),
            steps: Vec::new(),
            captured: None,
        }
    }

    fn rundown(&mut self) -> (InspectorUndo, Rundown<'_>) {
        let label = self
            .selected
            .and_then(|id| self.host.library.get(&id))
            .map(|l| l.label.clone())
            .unwrap_or_default();
        (
            std::mem::take(&mut self.undo),
            Rundown {
                host: &self.host,
                steps: &mut self.steps,
                captured: &mut self.captured,
                label,
            },
        )
    }

    fn select(&mut self, id: ItemId) {
        let (mut undo, mut rundown) = self.rundown();
        undo.commit(&mut rundown);
        self.undo = undo;
        self.selected = Some(id);
        let selection = self.host.select(id);
        self.panel
            .rundown_item_selected(&mut self.host, Some(selection.clone()));
        let mut out = Vec::new();
        let mut cx = Ctx {
            host: &mut self.host,
            selection: Some(&selection),
            out: &mut out,
        };
        self.simple.rundown_item_selected(&mut cx);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::left("items").min_size(200.0).show(ui, |ui| {
            ui.heading("Rundown");
            let mut picked = None;
            for (id, name) in &self.items {
                if ui
                    .selectable_label(self.selected == Some(*id), name)
                    .clicked()
                {
                    picked = Some(*id);
                }
            }
            if let Some(id) = picked {
                self.select(id);
            }
            ui.separator();
            ui.heading("Undo steps");
            for step in &self.steps {
                ui.label(step);
            }
            ui.separator();
            ui.heading("Events");
            for event in self.host.events.iter().rev().take(12) {
                ui.label(format!("{event:?}"));
            }
        });
        egui::Panel::bottom("simple")
            .min_size(220.0)
            .show(ui, |ui| {
                let selection = self.selected.map(|id| self.host.select(id));
                let mut out = Vec::new();
                let mut cx = Ctx {
                    host: &mut self.host,
                    selection: selection.as_ref(),
                    out: &mut out,
                };
                self.simple.ui(ui, &mut cx);
                self.host.events.extend(out);
            });
        egui::CentralPanel::default().show(ui, |ui| {
            self.panel.ui(ui, &mut self.host);
        });
        let events = self.panel.take_field_events();
        let (mut undo, mut rundown) = self.rundown();
        for event in events {
            undo.field_event(event, &mut rundown);
        }
        self.undo = undo;
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1100.0, 800.0]),
        // glow, as the visual parity pictures expect: with wgpu also
        // enabled, eframe would default to wgpu (docs/software-rendering.md).
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    // INSPECTOR_SELECT=n selects the nth item at start (for screenshots).
    let first: Option<usize> = std::env::var("INSPECTOR_SELECT")
        .ok()
        .and_then(|v| v.parse().ok());
    eframe::run_native(
        "Inspector",
        options,
        Box::new(move |_| {
            let mut app = App::new();
            if let Some(id) = first.and_then(|n| app.items.get(n).map(|(id, _)| *id)) {
                app.select(id);
            }
            Ok(Box::new(app))
        }),
    )
}
