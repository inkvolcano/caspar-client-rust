//! The Sheets panel with mock data: `cargo run -p caspar-sheets --example sheets`.
//!
//! A project folder with a project.js and an extensions.json is made in a
//! temporary folder; the tab list and the values are handed to the panel as if
//! Google had sent them, and button presses print the commands they would send.

use caspar_sheets::panel::{Fetched, SheetsHost, SheetsPanelModel};
use caspar_sheets::panel_ui::SheetsPanel;
use caspar_sheets::project::SheetsProjectRegistry;
use caspar_sheets::resolver::SheetDataResolver;
use caspar_sheets::{Device, MemorySettings, Settings};
use std::sync::{Arc, RwLock};

struct PrintingHost;

impl SheetsHost for PrintingHost {
    fn device_connected(&self, _device: &str) -> bool {
        true
    }
    fn play_template(
        &self,
        device: &str,
        ch: i32,
        layer: i32,
        flash: i32,
        template: &str,
        data: &str,
    ) {
        println!("{device}: CG {ch}-{layer} ADD {flash} \"{template}\" 1 \"{data}\"");
    }
    fn update_template(&self, device: &str, ch: i32, layer: i32, flash: i32, data: &str) {
        println!("{device}: CG {ch}-{layer} UPDATE {flash} \"{data}\"");
    }
    fn stop_template(&self, device: &str, ch: i32, layer: i32, flash: i32) {
        println!("{device}: CG {ch}-{layer} STOP {flash}");
    }
    fn channel_activity(&self, ch: i32, layer: i32, label: &str, kind: &str, on_air: bool) {
        println!("activity {ch}-{layer} {kind} {label} on air: {on_air}");
    }
    fn playout_action(&self, action: &str, label: &str, device: &str, ch: i32, layer: i32) {
        println!("as run: {action} {label} on {device} {ch}-{layer}");
    }
    fn template_names(&self) -> Vec<String> {
        vec![
            "SEVILLE/card".into(),
            "SEVILLE/lowerthird".into(),
            "clock".into(),
        ]
    }
}

fn main() -> eframe::Result {
    let dir = tempfile::tempdir().expect("a temporary folder");
    let project = dir.path().join("LIVE");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join("project.js"),
        "var spreadsheetId = 'demo-sheet';\nvar apiKey = 'demo-key';\n",
    )
    .unwrap();
    std::fs::write(
        project.join("extensions.json"),
        r##"{"version":1,"tabs":{"LINEUP":{
            "rowButtons":[{"label":"{NAME}","color":"#2d6cdf","template":"SEVILLE/card","channel":1,"layer":20,"data":"name={NAME},number={NUMBER}","action":"toggle"},
                          {"label":"Update","template":"SEVILLE/card","channel":1,"layer":20,"data":"name={NAME}","action":"update"}],
            "standalone":[{"label":"Clear cards","color":"#b03030","channel":1,"layer":20,"action":"stop"}]}}}"##,
    )
    .unwrap();

    let settings = Arc::new(MemorySettings::new());
    settings.set_devices(vec![Device {
        name: "Main".into(),
        template_path: dir.path().to_string_lossy().into_owned(),
    }]);
    let settings: Arc<dyn Settings> = settings;
    let registry = Arc::new(RwLock::new(SheetsProjectRegistry::new()));
    let resolver = SheetDataResolver::new(settings.clone(), registry);
    let mut model = SheetsPanelModel::new(settings, resolver, Arc::new(PrintingHost), None);
    model.apply(Fetched::Tabs {
        result: Ok(vec!["LINEUP".into(), "RESULTS".into()]),
    });
    let project = model.current_project().cloned().unwrap();
    let strings = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    model.apply(Fetched::Values {
        project,
        tab: "LINEUP".into(),
        result: Ok((
            strings(&["NUMBER", "NAME", "POSITION", "CLUB"]),
            vec![
                strings(&["", "", "Starting eleven"]),
                strings(&["1", "Ana Costa", "Goalkeeper", "Lisbon"]),
                strings(&["4", "Mia Berg", "Defender", "Oslo"]),
                strings(&["9", "Lea Novak", "Forward", "Zagreb"]),
                strings(&["10", "Sara Lind", "Midfielder", "Malmö"]),
            ],
        )),
    });

    let panel = SheetsPanel::new(model);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([900.0, 360.0]),
        // glow, as the visual parity pictures expect: with wgpu also
        // enabled, eframe would default to wgpu (docs/software-rendering.md).
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Sheets",
        options,
        Box::new(move |_cc| Ok(Box::new(App { panel, _dir: dir }))),
    )
}

struct App {
    panel: SheetsPanel,
    _dir: tempfile::TempDir,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| self.panel.ui(ui));
    }
}
