//! Template preview parity without a web view (item 222).
//!
//! Every scenario of `tests/template_view/scenarios.txt` is pressed through
//! the real Preview panel against a view that only records, and the scripts
//! the panel runs must be the scripts the C++ client ran in Qt WebEngine:
//! `tests/golden/template_view/*.json`, written by
//! `oracle/template_view/compare.sh`, which also compares what the templates
//! saw and drew in both web views.

#[path = "template_view/scenario.rs"]
mod scenario;

use caspar_preview::preview::template_view::TemplateView;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Log {
    scripts: Vec<String>,
    finished: Vec<bool>,
}

struct Recording(Arc<Mutex<Log>>);

impl TemplateView for Recording {
    fn load_file(&mut self, _path: &Path) {}
    fn clear(&mut self) {}
    fn run_script(&mut self, script: &str) {
        self.0.lock().unwrap().scripts.push(script.to_string());
    }
    fn set_visible(&mut self, _visible: bool) {}
    fn set_bounds(&mut self, _rect: egui::Rect) {}
    fn poll_load_finished(&mut self) -> Vec<bool> {
        std::mem::take(&mut self.0.lock().unwrap().finished)
    }
}

fn golden(name: &str) -> serde_json::Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/template_view")
        .join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "{} is missing: run oracle/template_view/compare.sh",
            path.display()
        )
    });
    serde_json::from_str(&text).unwrap()
}

#[test]
// difference: preview/web-view-system-s-wry-not
fn the_panel_runs_the_scripts_the_cpp_client_ran() {
    let scenarios = scenario::load();
    assert!(
        scenarios.len() >= 15,
        "scenarios.txt has {}",
        scenarios.len()
    );
    for s in &scenarios {
        let log = Arc::new(Mutex::new(Log::default()));
        let mut rig = scenario::Rig::new(s);
        rig.panel
            .set_template_view(Box::new(Recording(log.clone())));
        rig.open();
        for step in &s.steps {
            if rig.press(step) {
                continue;
            }
            if step == "loaded" {
                // The page (or the page again, once it reloads itself) is there.
                log.lock().unwrap().finished.push(true);
                rig.panel.tick(0);
            }
        }

        let expected: Vec<String> = golden(&s.name)["scripts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let got = log.lock().unwrap().scripts.clone();
        assert_eq!(got, expected, "scenario {}", s.name);
    }
}

#[test]
fn every_scenario_has_its_golden_file_and_nothing_else_does() {
    let names: Vec<String> = scenario::load().into_iter().map(|s| s.name).collect();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/template_view");
    let mut files: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| {
            let name = e.unwrap().file_name().to_string_lossy().into_owned();
            name.strip_suffix(".json").map(str::to_string)
        })
        .collect();
    files.sort();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(files, sorted);
}

#[test]
fn scenario_values_decode_escapes_as_the_qt_harness_does() {
    assert_eq!(scenario::decode(r#"a\nb\r\tc\\d\"e"#), "a\nb\r\tc\\d\"e");
    assert_eq!(scenario::decode(r"é😀 "), "é😀\u{2028}");
    assert_eq!(scenario::decode(r"\u0000x"), "\0x");
}
