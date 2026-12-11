//! Rust side of the template preview parity check (item 222): one scenario of
//! `tests/template_view/scenarios.txt` in the real Preview panel with the
//! system web view (wry), the counterpart of `oracle/template_view` in Qt
//! WebEngine.
//!
//! ```text
//! cargo run -p caspar-preview --features webview --example template_parity -- SCENARIO OUT_DIR
//! ```
//!
//! Writes `OUT_DIR/SCENARIO.json` (the scripts the panel ran, the calls the
//! template saw, the page's text) and `OUT_DIR/SCENARIO-SHOT.png` for each
//! shot, taken from the X screen with ImageMagick's `import`. Run it under
//! Xvfb with no window manager, through `oracle/template_view/compare.sh`.

#[path = "../tests/template_view/scenario.rs"]
mod scenario;

use caspar_preview::preview::template_view::{TemplateView, WryTemplateView};
use scenario::{Rig, Scenario, PANEL};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Run first on each template page that loads, as the Qt harness does.
const INSTRUMENT: &str = include_str!("../tests/template_view/instrument.js");

const READ_BACK: &str = "JSON.stringify({ calls: window.__casparCalls || null, html: (function () { if (!document.body) return ''; var b = document.body.cloneNode(true); Array.prototype.slice.call(b.querySelectorAll('script')).forEach(function (s) { s.remove(); }); return b.innerHTML; })() })";

#[derive(Default)]
struct Seen {
    scripts: Vec<String>,
    loads: usize,
}

/// The panel's view: the wry view, with every script the panel runs kept, and
/// the instrumentation run first on each page that finishes loading.
struct Recording {
    view: Rc<RefCell<WryTemplateView>>,
    seen: Rc<RefCell<Seen>>,
}

impl TemplateView for Recording {
    fn load_file(&mut self, path: &Path) {
        self.view.borrow_mut().load_file(path);
    }
    fn clear(&mut self) {
        self.view.borrow_mut().clear();
    }
    fn run_script(&mut self, script: &str) {
        self.seen.borrow_mut().scripts.push(script.to_string());
        self.view.borrow_mut().run_script(script);
    }
    fn set_visible(&mut self, visible: bool) {
        self.view.borrow_mut().set_visible(visible);
    }
    fn set_bounds(&mut self, _rect: egui::Rect) {}
    fn poll_load_finished(&mut self) -> Vec<bool> {
        let finished = self.view.borrow_mut().poll_load_finished();
        for ok in &finished {
            if *ok {
                self.view.borrow_mut().run_script(INSTRUMENT);
                self.seen.borrow_mut().loads += 1;
            }
        }
        finished
    }
}

struct Harness {
    scenario: Scenario,
    out: PathBuf,
    rig: Rig,
    view: Option<Rc<RefCell<WryTemplateView>>>,
    seen: Rc<RefCell<Seen>>,
    step: usize,
    loads_before: usize,
    wait_until: Option<Instant>,
    shots: Vec<String>,
    result: Arc<Mutex<Option<String>>>,
    asked: bool,
    started: Instant,
}

impl Harness {
    fn shot(&self, name: &str) {
        let path = self.out.join(format!("{}-{name}.png", self.scenario.name));
        let status = std::process::Command::new("import")
            .args(["-window", "root", "-crop"])
            .arg(format!("{}x{}+0+0", PANEL.0, PANEL.1))
            .arg("+repage")
            .arg(&path)
            .status();
        if !matches!(status, Ok(s) if s.success()) {
            eprintln!("import failed for {}", path.display());
        }
    }

    /// Run steps until one has to wait. True when all have run.
    fn advance(&mut self) -> bool {
        if let Some(until) = self.wait_until {
            if Instant::now() < until {
                return false;
            }
            self.wait_until = None;
        }
        while self.step < self.scenario.steps.len() {
            let step = self.scenario.steps[self.step].clone();
            let (cmd, arg) = step.split_once(' ').unwrap_or((&step, ""));
            if cmd == "open" {
                self.loads_before = self.seen.borrow().loads;
            }
            if !self.rig.press(&step) {
                match cmd {
                    "loaded" => {
                        if self.seen.borrow().loads == self.loads_before {
                            return false;
                        }
                        self.loads_before = self.seen.borrow().loads;
                    }
                    "wait" => {
                        self.step += 1;
                        self.wait_until =
                            Some(Instant::now() + Duration::from_millis(arg.parse().unwrap()));
                        return false;
                    }
                    "shot" => {
                        self.shot(arg);
                        self.shots.push(arg.to_string());
                    }
                    other => panic!("unknown step {other}"),
                }
            }
            self.step += 1;
        }
        true
    }

    fn write(&self, page: &str) {
        let page: serde_json::Value = serde_json::from_str(page).unwrap_or(serde_json::Value::Null);
        let out = serde_json::json!({
            "scenario": self.scenario.name,
            "scripts": self.seen.borrow().scripts,
            "page": page,
            "shots": self.shots,
        });
        std::fs::write(
            self.out.join(format!("{}.json", self.scenario.name)),
            serde_json::to_string_pretty(&out).unwrap(),
        )
        .expect("write the result");
    }
}

impl eframe::App for Harness {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(egui::Color32::BLACK))
            .show(ui, |_| {});
        ui.ctx().request_repaint_after(Duration::from_millis(10));

        if self.started.elapsed() > Duration::from_secs(30) {
            eprintln!("{}: timed out at step {}", self.scenario.name, self.step);
            std::process::exit(1);
        }

        if self.view.is_none() {
            let view = WryTemplateView::new(frame, None).expect("a web view");
            let view = Rc::new(RefCell::new(view));
            let mut recording = Recording {
                view: view.clone(),
                seen: self.seen.clone(),
            };
            recording.set_visible(false);
            self.rig.panel.set_template_view(Box::new(recording));
            self.view = Some(view);
            self.loads_before = 0;
            self.rig.open();
        }

        // Where the panel lays its web view out, every frame as the panel
        // does: the whole window here.
        if let Some(view) = &self.view {
            view.borrow_mut().set_bounds(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(PANEL.0, PANEL.1),
            ));
        }
        let started = self.started;
        self.rig.panel.tick(started.elapsed().as_millis() as i64);
        if !self.advance() {
            return;
        }
        let view = self.view.as_ref().unwrap();
        if !self.asked {
            self.asked = true;
            let result = self.result.clone();
            view.borrow()
                .run_script_with_result(READ_BACK, move |json| {
                    *result.lock().unwrap() = Some(json)
                });
        }
        view.borrow().pump();
        let result = self.result.lock().unwrap().take();
        if let Some(json) = result {
            // The callback gets the JSON of the script's value: a string here.
            let page: String = serde_json::from_str(&json).unwrap_or(json);
            self.write(&page);
            std::process::exit(0);
        }
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [name, out] = args.as_slice() else {
        eprintln!("usage: template_parity SCENARIO OUT_DIR");
        std::process::exit(2);
    };
    let scenario = scenario::load()
        .into_iter()
        .find(|s| &s.name == name)
        .unwrap_or_else(|| {
            eprintln!("no scenario {name}");
            std::process::exit(2);
        });
    let harness = Harness {
        rig: Rig::new(&scenario),
        scenario,
        out: PathBuf::from(out),
        view: None,
        seen: Rc::default(),
        step: 0,
        loads_before: 0,
        wait_until: None,
        shots: Vec::new(),
        result: Arc::default(),
        asked: false,
        started: Instant::now(),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([PANEL.0, PANEL.1])
            .with_position([0.0, 0.0])
            .with_decorations(false)
            .with_title("template parity"),
        // glow, as the visual parity pictures expect: with wgpu also
        // enabled, eframe would default to wgpu (docs/software-rendering.md).
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "template_parity",
        options,
        Box::new(|_| Ok(Box::new(harness))),
    )
}
