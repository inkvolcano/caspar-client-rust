//! The Sheets panel's buttons: what each press sends, and the toggle rules
//! (one toggle on air per channel/layer; a plain play or stop there ends it).

use caspar_sheets::panel::{Fetched, SheetsActionDef, SheetsHost, SheetsPanelModel};
use caspar_sheets::project::SheetsProjectRegistry;
use caspar_sheets::resolver::SheetDataResolver;
use caspar_sheets::{Device, MemorySettings, Settings};
use std::sync::{Arc, Mutex, RwLock};

#[derive(Default)]
struct Recorder {
    sent: Mutex<Vec<String>>,
    connected: bool,
}

impl Recorder {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.sent.lock().unwrap())
    }
}

impl SheetsHost for Recorder {
    fn device_connected(&self, _device: &str) -> bool {
        self.connected
    }
    fn play_template(&self, d: &str, c: i32, l: i32, f: i32, t: &str, x: &str) {
        self.sent
            .lock()
            .unwrap()
            .push(format!("play {d} {c}-{l} {f} {t} {x}"));
    }
    fn update_template(&self, d: &str, c: i32, l: i32, f: i32, x: &str) {
        self.sent
            .lock()
            .unwrap()
            .push(format!("update {d} {c}-{l} {f} {x}"));
    }
    fn stop_template(&self, d: &str, c: i32, l: i32, f: i32) {
        self.sent
            .lock()
            .unwrap()
            .push(format!("stop {d} {c}-{l} {f}"));
    }
    fn channel_activity(&self, c: i32, l: i32, label: &str, kind: &str, on: bool) {
        self.sent
            .lock()
            .unwrap()
            .push(format!("activity {c}-{l} {label} {kind} {on}"));
    }
    fn playout_action(&self, a: &str, label: &str, d: &str, c: i32, l: i32) {
        self.sent
            .lock()
            .unwrap()
            .push(format!("asrun {a} {label} {d} {c}-{l}"));
    }
}

fn model(connected: bool) -> (SheetsPanelModel, Arc<Recorder>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("LIVE");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join("project.js"),
        "spreadsheetId = 'S'; apiKey = 'K';",
    )
    .unwrap();
    let settings = Arc::new(MemorySettings::new());
    settings.set_devices(vec![Device {
        name: "Main".into(),
        template_path: dir.path().to_string_lossy().into_owned(),
    }]);
    let settings: Arc<dyn Settings> = settings;
    let resolver = SheetDataResolver::new(
        settings.clone(),
        Arc::new(RwLock::new(SheetsProjectRegistry::new())),
    );
    let host = Arc::new(Recorder {
        connected,
        ..Default::default()
    });
    let mut model = SheetsPanelModel::new(settings, resolver, host.clone(), None);
    model.apply(Fetched::Tabs {
        result: Ok(vec!["LINEUP".into()]),
    });
    let project = model.current_project().cloned().unwrap();
    model.apply(Fetched::Values {
        project,
        tab: "LINEUP".into(),
        result: Ok((
            vec!["NAME".into()],
            vec![vec!["Ana".into()], vec!["Mia".into()]],
        )),
    });
    (model, host, dir)
}

fn toggle() -> SheetsActionDef {
    SheetsActionDef {
        label: "{NAME}".into(),
        template_name: "card".into(),
        data: "name={NAME}".into(),
        action: "toggle".into(),
        ..Default::default()
    }
}

#[test]
fn a_toggle_plays_then_stops() {
    let (mut model, host, _dir) = model(true);
    assert_eq!(
        model.status.split(" \u{b7} ").next(),
        Some("Fetched LINEUP")
    );
    model.execute_action(&toggle(), 0, "LIVE|LINEUP|row0|0");
    assert_eq!(
        host.take(),
        [
            "play Main 1-20 1 card <templateData><componentData id=\\\"name\\\"><data id=\\\"text\\\" value=\\\"Ana\\\"/></componentData></templateData>",
            "activity 1-20 Ana TEMPLATE true",
            "asrun PLAY (Sheets) Ana Main 1-20",
        ]
    );
    assert!(
        model.row_buttons(0).is_empty(),
        "no row buttons are defined"
    );
    assert!(model.lit_toggles.contains_key("LIVE|LINEUP|row0|0"));

    model.execute_action(&toggle(), 0, "LIVE|LINEUP|row0|0");
    assert_eq!(
        host.take(),
        [
            "stop Main 1-20 1",
            "activity 1-20 Ana TEMPLATE false",
            "asrun STOP (Sheets) Ana Main 1-20",
        ]
    );
    assert!(model.lit_toggles.is_empty());
}

#[test]
fn another_toggle_on_the_same_layer_stops_the_first() {
    let (mut model, host, _dir) = model(true);
    model.execute_action(&toggle(), 0, "LIVE|LINEUP|row0|0");
    host.take();
    model.execute_action(&toggle(), 1, "LIVE|LINEUP|row1|0");
    assert_eq!(
        host.take(),
        [
            "stop Main 1-20 1",
            "activity 1-20 Mia TEMPLATE false",
            "asrun STOP (Sheets) Mia Main 1-20",
        ]
    );
    assert_eq!(model.status, "Stopped 1/20 \u{2014} press again to play");
    assert!(model.lit_toggles.is_empty());

    // Pressed again, it plays.
    model.execute_action(&toggle(), 1, "LIVE|LINEUP|row1|0");
    assert!(host.take()[0].starts_with("play Main 1-20 1 card"));
}

#[test]
fn a_plain_stop_on_the_layer_ends_the_toggle() {
    let (mut model, host, _dir) = model(true);
    model.execute_action(&toggle(), 0, "LIVE|LINEUP|row0|0");
    let stop = SheetsActionDef {
        label: "Clear".into(),
        action: "stop".into(),
        ..Default::default()
    };
    model.execute_action(&stop, -1, "LIVE|LINEUP|standalone|0");
    assert!(model.lit_toggles.is_empty());
    let sent = host.take();
    assert_eq!(sent.last().unwrap(), "asrun STOP (Sheets) Clear Main 1-20");

    // An update sends data and touches no toggle.
    model.execute_action(&toggle(), 0, "LIVE|LINEUP|row0|0");
    let update = SheetsActionDef {
        data: "name={NAME}".into(),
        action: "update".into(),
        ..Default::default()
    };
    host.take();
    model.execute_action(&update, 1, "k");
    assert_eq!(host.take()[0], "update Main 1-20 1 <templateData><componentData id=\\\"name\\\"><data id=\\\"text\\\" value=\\\"Mia\\\"/></componentData></templateData>");
    assert_eq!(model.lit_toggles.len(), 1);
}

#[test]
fn nothing_is_sent_to_a_device_that_is_not_connected() {
    let (mut model, host, _dir) = model(false);
    model.execute_action(&toggle(), 0, "x");
    assert!(host.take().is_empty());
    assert_eq!(model.status, "Device not connected: Main");
}

#[test]
fn hidden_columns_and_settings() {
    let (mut model, _host, _dir) = model(true);
    model.set_column_hidden("NAME", true);
    assert_eq!(model.column_menu(), [("NAME".to_string(), false)]);
    assert_eq!(model.settings.get("SheetsHiddenCols_LIVE|LINEUP"), "NAME");
    model.show_all_columns();
    assert!(model.hidden_columns().is_empty());
    model.set_poll_seconds(0);
    assert_eq!(model.settings.get("SheetsPollSeconds"), "0");
    assert_eq!(model.settings.get("SheetsPanelProject"), "LIVE");
    model.toggle_collapsed();
    assert_eq!(model.settings.get("PanelCollapsed_Sheets"), "true");
}

// difference: sheets/sheets-panel
#[test]
fn an_unchanged_poll_is_not_drawn_again() {
    let (mut model, _host, _dir) = model(true);
    let generation = model.generation;
    let project = model.current_project().cloned().unwrap();
    model.apply(Fetched::Values {
        project: project.clone(),
        tab: "LINEUP".into(),
        result: Ok((
            vec!["NAME".into()],
            vec![vec!["Ana".into()], vec!["Mia".into()]],
        )),
    });
    assert_eq!(model.generation, generation);
    model.apply(Fetched::Values {
        project,
        tab: "LINEUP".into(),
        result: Err("HTTP 403: nope".into()),
    });
    assert_eq!(model.status, "Fetch failed \u{2014} HTTP 403: nope");
}

// difference: sheets/fetches
#[test]
fn with_no_runtime_nothing_is_fetched() {
    let (mut model, host, _dir) = model(true);
    let generation = model.generation;
    model.refresh();
    for _ in 0..3 {
        model.pump();
    }
    assert_eq!(
        model.rows,
        vec![vec!["Ana".to_string()], vec!["Mia".to_string()]]
    );
    assert_eq!(
        model.status, "Fetching tabs...",
        "asked for, and nothing ever comes back"
    );
    assert_eq!(model.generation, generation);
    assert!(host.take().is_empty());
}
