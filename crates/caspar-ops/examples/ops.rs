//! The show-operation panels in one window, over mock data:
//!
//! ```text
//! cargo run -p caspar-ops --example ops
//! ```
//!
//! Simple Mode in the middle, the Shotbox and Trigger Banks on the right, and
//! the Rundown menu opens Find and Replace, Check Before Going Live and Rundown
//! Versions. Fired actions are shown at the bottom instead of being sent.

use std::collections::HashMap;

use caspar_ops::host::*;
use caspar_ops::mock::{MockDevices, MockRundown};
use caspar_ops::rundown_versions::RundownVersions;
use caspar_ops::shotbox::{PlainFactory, ShotItem, ShotPlayout, Shotbox};
use caspar_ops::trigger_banks::TriggerBanks;
use caspar_ops::ui::dialogs::{FindReplaceWindow, ReadinessWindow, RundownVersionsWindow};
use caspar_ops::ui::shotbox::{ShotboxContext, ShotboxPanel};
use caspar_ops::ui::simple_mode::{SimpleModeContext, SimpleModePanel};
use caspar_ops::ui::trigger_banks::TriggerBanksPanel;

struct Log(Vec<String>);
impl ShotPlayout for Log {
    fn execute(&mut self, item: &mut ShotItem, kind: PlayoutType) {
        self.0.push(format!(
            "{kind:?} {} on {}-{}",
            item.data.name, item.data.channel, item.data.videolayer
        ));
    }
}

struct Banks(HashMap<i32, ItemData>);
impl TriggerBankSource for Banks {
    fn item_for_bank(&self, bank: i32) -> Option<ItemData> {
        self.0.get(&bank).cloned()
    }
}

struct NoMissing;
impl MissingMedia for NoMissing {
    fn is_enabled(&self) -> bool {
        true
    }
    fn scan(&self, r: &dyn Rundown) -> Vec<(ItemId, String)> {
        r.depth_first()
            .into_iter()
            .filter(|i| r.item(*i).is_some_and(|d| d.name == "MISSING_CLIP"))
            .map(|i| (i, "MISSING_CLIP is not on Main".into()))
            .collect()
    }
}

struct NoSheets;
impl Sheets for NoSheets {
    fn connection_for(&self, _: &str, _: &str) -> SheetConnection {
        SheetConnection::default()
    }
    fn project_for_template(&mut self, _: &str) -> Option<SheetsProject> {
        None
    }
    fn discover(&mut self) {}
    fn fetch_rows(&mut self, _: &SheetsProject, _: &str, _: &str) {}
}

fn key(label: &str, channel: i32) -> ItemData {
    ItemData {
        label: label.into(),
        name: label.to_uppercase().replace(' ', "_"),
        device_name: "Main".into(),
        channel,
        base_channel: channel,
        simple: SimpleModeProps {
            show: true,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn rundown() -> MockRundown {
    let mut r = MockRundown::new("/shows/Evening News.xml");
    let mut opener = key("Opener", 1);
    opener.simple.next_button = true;
    opener.simple.icon = "\u{2605}".into();
    r.add(None, opener);
    r.add(None, key("Bumper", 1));
    let mut strap = key("Name strap", 2);
    strap.kind = CommandKind::Template;
    strap.template = Some(TemplateData {
        template_name: "STRAP".into(),
        fields: vec![KeyValue {
            key: "f0".into(),
            value: "Anna Smith".into(),
            ..Default::default()
        }],
        invokes: vec!["highlight()".into(), "out()".into()],
        invoke_labels: vec!["Highlight".into(), "Out".into()],
    });
    r.add(None, strap);
    let mut heading = key("Stings", 1);
    heading.kind = CommandKind::Separator;
    heading.simple.width = 2;
    r.add(None, heading);
    let mut rack = key("Rack", 3);
    rack.kind = CommandKind::Group;
    rack.group = Some(GroupData {
        treat_as_shotbox: true,
        ..Default::default()
    });
    let rack = r.add(None, rack);
    for name in ["Applause", "Drum roll", "Whoosh"] {
        r.add(Some(rack), key(name, 3));
    }
    let mut wide = key("Missing clip on a double-width key", 2);
    wide.name = "MISSING_CLIP".into();
    wide.simple.width = 2;
    r.add(None, wide);
    r
}

struct App {
    rundown: MockRundown,
    config: MemoryConfig,
    devices: MockDevices,
    simple: SimpleModePanel,
    shotbox: ShotboxPanel,
    banks: TriggerBanksPanel,
    bank_source: Banks,
    find: Option<FindReplaceWindow>,
    ready: Option<ReadinessWindow>,
    versions: Option<RundownVersionsWindow>,
    log: Log,
    events: Vec<OpsEvent>,
}

impl App {
    fn new() -> Self {
        let rundown = rundown();
        let mut config = MemoryConfig::default();
        let mut devices = MockDevices::default();
        devices.devices.push(DeviceInfo {
            id: 1,
            name: "Main".into(),
            address: "127.0.0.1".into(),
            channels: 3,
            preview_channel: 3,
            ..Default::default()
        });
        devices.connected.insert("Main".into());
        let mut shotbox = Shotbox::new();
        let mut events = Vec::new();
        shotbox.drop_items(
            None,
            Some("<treeWidgetVideo>,,AMB,,1,,Ambience,,Main,,MOVIE,,0,,00:01:00:00;x,,GO1080P25,,2,,Countdown,,Main,,MOVIE,,0,,t"),
            &PlainFactory,
            1,
            20,
            &mut config,
            &mut events,
        );
        let mut bank_source = Banks(HashMap::new());
        bank_source
            .0
            .insert(1, rundown.items.values().next().unwrap().clone());
        bank_source
            .0
            .insert(4, rundown.items.values().nth(2).unwrap().clone());
        let mut banks = TriggerBanks::new(&config);
        banks.rebuild_all(&bank_source);
        Self {
            rundown,
            config,
            devices,
            simple: SimpleModePanel::new(),
            shotbox: ShotboxPanel::new(shotbox, false),
            banks: TriggerBanksPanel::new(banks),
            bank_source,
            find: None,
            ready: None,
            versions: None,
            log: Log(Vec::new()),
            events,
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui::Panel::top("menu").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.menu_button("Rundown", |ui| {
                    if ui.button("Find and Replace...").clicked() {
                        self.find = Some(FindReplaceWindow::default());
                        ui.close();
                    }
                    if ui.button("Check Before Going Live").clicked() {
                        let mut w = ReadinessWindow::default();
                        w.run(
                            Some(&self.rundown),
                            &self.devices,
                            &NoMissing,
                            &mut NoSheets,
                            0,
                        );
                        self.ready = Some(w);
                        ui.close();
                    }
                    if ui.button("Rundown Versions...").clicked() {
                        self.versions = RundownVersions::open_for(&self.rundown, &self.config)
                            .map(RundownVersionsWindow::new);
                        ui.close();
                    }
                });
            });
        });
        egui::Panel::bottom("events").show(ui, |ui| {
            let last: Vec<String> = self
                .events
                .iter()
                .rev()
                .take(3)
                .map(|e| format!("{e:?}"))
                .collect();
            for line in last {
                ui.monospace(line);
            }
        });
        egui::Panel::right("side")
            .default_size(340.0)
            .show(ui, |ui| {
                let mut cx = ShotboxContext {
                    config: &mut self.config,
                    factory: &PlainFactory,
                    playout: &mut self.log,
                    devices: &self.devices,
                    preview: false,
                    events: &mut self.events,
                };
                self.shotbox.ui(ui, &mut cx);
                ui.separator();
                self.banks.ui(ui, &mut self.config);
                let _ = &self.bank_source;
            });
        egui::CentralPanel::default().show(ui, |ui| {
            let mut cx = SimpleModeContext {
                rundown: Some(&mut self.rundown),
                config: &mut self.config,
                events: &mut self.events,
            };
            self.simple.ui(ui, &mut cx);
        });

        if let Some(w) = self.find.as_mut() {
            w.show(&ctx, &mut [&mut self.rundown], Some(0), &mut self.events);
            if !w.open {
                self.find = None;
                self.simple.dirty = true;
            }
        }
        if let Some(w) = self.ready.as_mut() {
            let mut again = false;
            if let Some(item) = w.show(&ctx, Some(&self.rundown), &mut again) {
                self.rundown.set_current(Some(item));
                self.simple.grid.item_selected(Some(item));
            }
            if again {
                w.run(
                    Some(&self.rundown),
                    &self.devices,
                    &NoMissing,
                    &mut NoSheets,
                    0,
                );
            }
            if !w.open {
                self.ready = None;
            }
        }
        if let Some(w) = self.versions.as_mut() {
            w.show(
                &ctx,
                &mut self.rundown,
                &self.config,
                chrono::Local::now().naive_local(),
                &mut self.events,
            );
            if !w.open {
                self.versions = None;
            }
        }
    }
}

fn main() -> eframe::Result {
    eframe::run_native(
        "caspar-ops",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 760.0]),
            // glow, as the visual parity pictures expect: with wgpu also
            // enabled, eframe would default to wgpu (docs/software-rendering.md).
            renderer: eframe::Renderer::Glow,
            ..Default::default()
        },
        Box::new(|_| Ok(Box::new(App::new()))),
    )
}
