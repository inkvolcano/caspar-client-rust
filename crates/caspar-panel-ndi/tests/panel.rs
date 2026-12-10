//! NdiPanelWidget and NdiViewerWidget behaviour (src/Widgets/NdiPanelWidget.cpp,
//! src/Widgets/NdiViewerWidget.cpp) against a fake NDI. The C++ client has no
//! tests for these widgets; these check what its code and comments promise.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use caspar_ndi::{
    NdiSourceInfo, ReceiverControls, ReceiverEvent, RecvBandwidth, TransformationMode, VideoFrame,
};
use caspar_panel_ndi::viewer::{CONNECTING, NO_SOURCE, SIGNAL_LOST};
use caspar_panel_ndi::{
    ConfigStore, NdiBackend, NdiPanel, Notice, ReceiverSettings, RunningReceiver,
};

#[derive(Default)]
struct World {
    initialize_result: bool,
    initialized: usize,
    sources: Vec<NdiSourceInfo>,
    changed: bool,
    started: Vec<ReceiverSettings>,
    senders: Vec<mpsc::Sender<ReceiverEvent>>,
}

#[derive(Clone, Default)]
struct Fake(Rc<RefCell<World>>);

impl Fake {
    fn available() -> Self {
        let fake = Fake::default();
        fake.0.borrow_mut().initialize_result = true;
        fake
    }

    fn discover(&self, names: &[&str]) {
        let mut w = self.0.borrow_mut();
        w.sources = names.iter().map(|n| NdiSourceInfo::new(*n)).collect();
        w.changed = true;
    }

    fn started(&self) -> Vec<String> {
        self.0
            .borrow()
            .started
            .iter()
            .map(|s| s.source.name.clone())
            .collect()
    }

    /// Send an event from the receiver started `n`th.
    fn send(&self, n: usize, event: ReceiverEvent) {
        let _ = self.0.borrow().senders[n].send(event);
    }
}

struct FakeReceiver {
    controls: ReceiverControls,
    events: mpsc::Receiver<ReceiverEvent>,
}

impl RunningReceiver for FakeReceiver {
    fn controls(&self) -> &ReceiverControls {
        &self.controls
    }

    fn poll(&mut self) -> Vec<ReceiverEvent> {
        self.events.try_iter().collect()
    }
}

impl NdiBackend for Fake {
    fn initialize(&mut self) -> bool {
        let mut w = self.0.borrow_mut();
        w.initialized += 1;
        w.initialize_result
    }

    fn sources(&self) -> Vec<NdiSourceInfo> {
        self.0.borrow().sources.clone()
    }

    fn sources_changed(&mut self) -> bool {
        std::mem::take(&mut self.0.borrow_mut().changed)
    }

    fn start_receiver(&mut self, settings: &ReceiverSettings) -> Option<Box<dyn RunningReceiver>> {
        let (tx, rx) = mpsc::channel();
        let mut w = self.0.borrow_mut();
        w.started.push(settings.clone());
        w.senders.push(tx);
        Some(Box::new(FakeReceiver {
            controls: ReceiverControls::default(),
            events: rx,
        }))
    }
}

fn config(rows: &[(&str, &str)]) -> BTreeMap<String, String> {
    rows.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn frame() -> ReceiverEvent {
    ReceiverEvent::VideoFrame(VideoFrame {
        width: 2,
        height: 2,
        data: vec![0; 16],
    })
}

fn names(panel: &NdiPanel) -> Vec<&str> {
    panel.viewers().iter().map(|v| v.source_name()).collect()
}

#[test]
fn ndi_is_not_touched_until_the_panel_is_shown() {
    let fake = Fake::available();
    let cfg = config(&[]);
    let panel = NdiPanel::new(Box::new(fake.clone()), false, &cfg);
    assert!(!panel.is_started());
    assert_eq!(fake.0.borrow().initialized, 0);
}

#[test]
fn a_safe_start_leaves_ndi_off() {
    let fake = Fake::available();
    let mut cfg = config(&[]);
    let mut panel = NdiPanel::new(Box::new(fake.clone()), true, &cfg);
    panel.start(&mut cfg, Instant::now());
    assert_eq!(panel.notice(), Some(Notice::SafeStart));
    assert_eq!(fake.0.borrow().initialized, 0);
    assert!(panel.viewers().is_empty());
}

#[test]
fn a_missing_runtime_says_where_to_get_it() {
    let fake = Fake::default();
    let mut cfg = config(&[("NdiOutputCount", "4")]);
    let mut panel = NdiPanel::new(Box::new(fake.clone()), false, &cfg);
    let now = Instant::now();
    panel.start(&mut cfg, now);
    panel.start(&mut cfg, now);
    assert_eq!(fake.0.borrow().initialized, 1, "started once only");
    assert_eq!(panel.notice(), Some(Notice::RuntimeMissing));
    assert!(panel.viewers().is_empty());
    // Nothing written: the grid is never built.
    assert_eq!(cfg.len(), 1);
}

// difference: panel-ndi/notice-markup
#[test]
fn notices_are_the_originals_word_for_word() {
    // The label texts as NdiPanelWidget::startNdi sets them.
    assert_eq!(
        Notice::RuntimeMissing.rich_text(),
        concat!(
            "<div style='color: #ccc; text-align: center; padding: 20px;'>",
            "<b>NDI Runtime not installed</b><br><br>",
            "Download the free NDI Runtime from:<br>",
            "<a href='https://ndi.video/for-developers/ndi-sdk/' style='color: #6af;'>",
            "ndi.video/for-developers/ndi-sdk/</a></div>"
        )
    );
    assert_eq!(
        Notice::SafeStart.rich_text(),
        concat!(
            "<div style='color: #ccc; text-align: center; padding: 20px;'>",
            "<b>NDI is off for this safe start.</b><br><br>Start the client normally to have it back.</div>"
        )
    );
}

#[test]
fn the_drawn_parts_are_the_notice_texts_pieces() {
    // The panel draws title, body and link as egui labels; each must be the
    // HTML's own text, in the HTML's order.
    for notice in [Notice::SafeStart, Notice::RuntimeMissing] {
        let html = notice.rich_text();
        let title = html
            .find(&format!("<b>{}</b>", notice.title()))
            .expect("title");
        let body = html
            .find(&format!("<br><br>{}", notice.body()))
            .expect("body");
        assert!(title < body, "{notice:?}");
        if let Some((text, href)) = notice.link() {
            let link = html
                .find(&format!("<a href='{href}' style='color: #6af;'>{text}</a>"))
                .expect("link");
            assert!(body < link);
        }
    }
}

#[test]
fn the_real_manager_without_a_runtime_shows_the_runtime_notice() {
    // This container has no NDI Runtime; where one is installed the panel
    // starts instead, which is also right.
    let mut backend = caspar_panel_ndi::ManagerBackend::new();
    let has_runtime = backend.initialize();
    let mut cfg = config(&[]);
    let mut panel = NdiPanel::new(
        Box::new(caspar_panel_ndi::ManagerBackend::new()),
        false,
        &cfg,
    );
    panel.start(&mut cfg, Instant::now());
    if has_runtime {
        assert_eq!(panel.notice(), None);
        assert_eq!(panel.viewers().len(), 1);
    } else {
        assert_eq!(panel.notice(), Some(Notice::RuntimeMissing));
    }
}

#[test]
fn saved_tiles_are_filled_as_their_sources_are_discovered() {
    let fake = Fake::available();
    fake.discover(&["A (1)"]);
    let json = r#"[{"muted":true,"source":"A (1)"},{"muted":true,"source":"B (2)"},{"muted":false,"source":"C (3)"}]"#;
    let mut cfg = config(&[("NdiOutputCount", "3"), ("NdiOutputConfig", json)]);
    let mut panel = NdiPanel::new(Box::new(fake.clone()), false, &cfg);
    let now = Instant::now();
    panel.start(&mut cfg, now);
    assert_eq!(panel.grid(), (3, 1));
    assert_eq!(names(&panel), ["A (1)", "", ""]);
    assert!(panel.viewers()[0].is_muted());
    // The rebuild's restore applies the saved mute to every tile, found or not.
    assert!(panel.viewers()[1].is_muted());
    assert_eq!(fake.started(), ["A (1)"]);

    // The operator fills tile 3 by hand before C appears.
    panel.connect_viewer(2, NdiSourceInfo::new("D (4)"), &mut cfg, now);
    fake.discover(&["A (1)", "B (2)", "C (3)", "D (4)"]);
    panel.update(&mut cfg, now, &[]);
    assert_eq!(names(&panel), ["A (1)", "B (2)", "D (4)"]);
    assert!(panel.pending().is_empty());
    assert_eq!(
        cfg["NdiOutputConfig"],
        r#"[{"muted":true,"source":"A (1)"},{"muted":true,"source":"B (2)"},{"muted":false,"source":"D (4)"}]"#
    );
}

#[test]
fn a_tile_still_missing_keeps_waiting() {
    let fake = Fake::available();
    let json = r#"[{"muted":false,"source":"A"},{"muted":false,"source":"B"}]"#;
    let mut cfg = config(&[("NdiOutputCount", "2"), ("NdiOutputConfig", json)]);
    let mut panel = NdiPanel::new(Box::new(fake.clone()), false, &cfg);
    let now = Instant::now();
    panel.start(&mut cfg, now);
    fake.discover(&["B"]);
    panel.update(&mut cfg, now, &[]);
    assert_eq!(names(&panel), ["", "B"]);
    assert_eq!(panel.pending().len(), 2);
    fake.discover(&["A", "B"]);
    panel.update(&mut cfg, now, &[]);
    assert_eq!(names(&panel), ["A", "B"]);
    assert!(panel.pending().is_empty());
}

#[test]
fn restoring_can_be_switched_off() {
    let fake = Fake::available();
    fake.discover(&["A"]);
    let mut cfg = config(&[
        ("NdiOutputConfig", r#"[{"muted":false,"source":"A"}]"#),
        ("NdiRestoreOutputs", "false"),
    ]);
    let mut panel = NdiPanel::new(Box::new(fake.clone()), false, &cfg);
    panel.start(&mut cfg, Instant::now());
    assert_eq!(names(&panel), [""]);
    assert!(fake.started().is_empty());
}

#[test]
fn changing_the_output_count_keeps_tiles_and_picks_the_default_layout() {
    let fake = Fake::available();
    fake.discover(&["A", "B"]);
    let mut cfg = config(&[]);
    let mut panel = NdiPanel::new(Box::new(fake.clone()), false, &cfg);
    let now = Instant::now();
    panel.start(&mut cfg, now);
    panel.connect_viewer(0, NdiSourceInfo::new("B"), &mut cfg, now);
    panel.set_viewer_muted(0, true);

    panel.set_output_count(4, &mut cfg, now);
    assert_eq!(panel.grid(), (2, 2));
    assert_eq!(names(&panel), ["B", "", "", ""]);
    assert!(panel.viewers()[0].is_muted());
    assert_eq!(cfg["NdiOutputCount"], "4");
    assert_eq!(cfg["NdiLayout"], "2x2");

    // Same count: nothing happens. Out of range: bounded.
    let before = fake.started().len();
    panel.set_output_count(4, &mut cfg, now);
    assert_eq!(fake.started().len(), before);
    panel.set_output_count(20, &mut cfg, now);
    assert_eq!((panel.output_count(), panel.grid()), (9, (3, 3)));

    // Shrinking drops the tiles past the new count.
    panel.set_output_count(1, &mut cfg, now);
    assert_eq!(names(&panel), ["B"]);
    assert_eq!(cfg["NdiOutputConfig"], r#"[{"muted":true,"source":"B"}]"#);
}

#[test]
fn layout_menu_lists_the_shapes_for_the_count() {
    let fake = Fake::available();
    let mut cfg = config(&[("NdiOutputCount", "6")]);
    let mut panel = NdiPanel::new(Box::new(fake.clone()), false, &cfg);
    panel.start(&mut cfg, Instant::now());
    assert_eq!(
        panel.layout_menu(),
        [(1, 6, false), (2, 3, false), (3, 2, true), (6, 1, false)]
    );
    panel.select_layout(2, 3, &mut cfg);
    assert_eq!(cfg["NdiLayout"], "2x3");
    assert_eq!(panel.placements()[..3], [(0, 0, 0), (1, 0, 1), (2, 1, 0)]);
}

#[test]
fn a_shape_smaller_than_the_count_places_only_what_fits() {
    let fake = Fake::available();
    let mut cfg = config(&[("NdiOutputCount", "4"), ("NdiLayout", "1x1")]);
    let mut panel = NdiPanel::new(Box::new(fake.clone()), false, &cfg);
    panel.start(&mut cfg, Instant::now());
    assert_eq!(panel.viewers().len(), 4);
    assert_eq!(panel.placements(), [(0, 0, 0)]);
}

#[test]
fn mute_all_and_unmute_all_save() {
    let fake = Fake::available();
    let mut cfg = config(&[("NdiOutputCount", "2")]);
    let mut panel = NdiPanel::new(Box::new(fake.clone()), false, &cfg);
    panel.start(&mut cfg, Instant::now());
    panel.mute_all(&mut cfg);
    assert!(panel.viewers().iter().all(|v| v.is_muted()));
    assert_eq!(
        cfg["NdiOutputConfig"],
        r#"[{"muted":true,"source":""},{"muted":true,"source":""}]"#
    );
    panel.unmute_all(&mut cfg);
    assert!(panel.viewers().iter().all(|v| !v.is_muted()));
}

#[test]
fn quality_settings_reach_the_receivers() {
    let fake = Fake::available();
    fake.discover(&["A"]);
    let mut cfg = config(&[("NdiOutputConfig", r#"[{"muted":true,"source":"A"}]"#)]);
    let mut panel = NdiPanel::new(Box::new(fake.clone()), false, &cfg);
    let now = Instant::now();
    panel.start(&mut cfg, now);
    let first = fake.0.borrow().started[0].clone();
    assert_eq!(first.bandwidth, RecvBandwidth::Highest);

    // Bandwidth is fixed per receiver: changing it reconnects.
    panel.set_quality("NdiBandwidth", "low", &mut cfg, now);
    let second = fake.0.borrow().started[1].clone();
    assert_eq!(second.bandwidth, RecvBandwidth::Lowest);
    assert!(second.muted);
    assert_eq!(panel.viewers()[0].overlay().text, CONNECTING);

    panel.set_quality("NdiFpsLimit", "10", &mut cfg, now);
    panel.set_quality("NdiScalingQuality", "fast", &mut cfg, now);
    assert_eq!(
        fake.0.borrow().started.len(),
        2,
        "fps and scaling don't reconnect"
    );
    assert_eq!(panel.viewers()[0].fps_limit(), 10);
    assert_eq!(panel.viewers()[0].scaling(), TransformationMode::Fast);
    assert_eq!(cfg["NdiFpsLimit"], "10");

    // A low-bandwidth database reconnects the restored tile once at start.
    let fake = Fake::available();
    fake.discover(&["A"]);
    let mut cfg = config(&[
        ("NdiOutputConfig", r#"[{"muted":false,"source":"A"}]"#),
        ("NdiBandwidth", "low"),
    ]);
    let mut panel = NdiPanel::new(Box::new(fake.clone()), false, &cfg);
    panel.start(&mut cfg, now);
    let started = &fake.0.borrow().started;
    assert_eq!(started.len(), 2);
    assert_eq!(started[1].bandwidth, RecvBandwidth::Lowest);
}

#[test]
fn the_overlay_follows_the_connection() {
    let fake = Fake::available();
    fake.discover(&["CAM (1)"]);
    let mut cfg = config(&[]);
    let mut panel = NdiPanel::new(Box::new(fake.clone()), false, &cfg);
    let t0 = Instant::now();
    panel.start(&mut cfg, t0);
    let overlay = |p: &NdiPanel| p.viewers()[0].overlay().clone();
    assert_eq!(overlay(&panel).text, NO_SOURCE);
    assert!(overlay(&panel).visible);

    panel.connect_viewer(0, NdiSourceInfo::new("CAM (1)"), &mut cfg, t0);
    assert_eq!(overlay(&panel).text, CONNECTING);

    // First frame: the name, then hidden 5 s later (grid viewers auto-hide).
    fake.send(0, frame());
    panel.update(&mut cfg, t0, &[(320, 180)]);
    assert_eq!(overlay(&panel).text, "CAM (1)");
    assert!(panel.viewers()[0].is_connected());
    panel.update(&mut cfg, t0 + Duration::from_millis(4999), &[]);
    assert!(overlay(&panel).visible);
    panel.update(&mut cfg, t0 + Duration::from_secs(5), &[]);
    assert!(!overlay(&panel).visible);

    // Loss: red, and it stays.
    fake.send(0, ReceiverEvent::ConnectionStateChanged(false));
    panel.update(&mut cfg, t0 + Duration::from_secs(6), &[]);
    let lost = overlay(&panel);
    assert_eq!(
        (lost.text.as_str(), lost.signal_lost, lost.visible),
        (SIGNAL_LOST, true, true)
    );
    panel.update(&mut cfg, t0 + Duration::from_secs(60), &[]);
    assert!(overlay(&panel).visible);

    // A "connected" report alone changes nothing; the next frame does.
    fake.send(0, ReceiverEvent::ConnectionStateChanged(true));
    panel.update(&mut cfg, t0 + Duration::from_secs(61), &[]);
    assert_eq!(overlay(&panel).text, SIGNAL_LOST);
    fake.send(0, frame());
    panel.update(&mut cfg, t0 + Duration::from_secs(62), &[]);
    assert_eq!(overlay(&panel).text, "CAM (1)");
    assert!(!overlay(&panel).signal_lost);

    // A manual disconnect drops anything the old receiver still had queued.
    fake.send(0, ReceiverEvent::ConnectionStateChanged(false));
    panel.disconnect_viewer(0, &mut cfg, t0 + Duration::from_secs(63));
    panel.update(&mut cfg, t0 + Duration::from_secs(63), &[]);
    let gone = overlay(&panel);
    assert_eq!((gone.text.as_str(), gone.signal_lost), (NO_SOURCE, false));
    assert!(panel.viewers()[0].frame().is_none());
    assert_eq!(cfg["NdiOutputConfig"], r#"[{"muted":false,"source":""}]"#);
}

#[test]
fn the_source_menu_checks_the_current_source() {
    let fake = Fake::available();
    fake.discover(&["A", "B"]);
    let mut cfg = config(&[]);
    let mut panel = NdiPanel::new(Box::new(fake.clone()), false, &cfg);
    let now = Instant::now();
    panel.start(&mut cfg, now);
    let sources = fake.sources();
    assert!(panel.viewers()[0].source_menu(&[]).is_empty());
    panel.connect_viewer(0, NdiSourceInfo::new("B"), &mut cfg, now);
    let menu = panel.viewers()[0].source_menu(&sources);
    let checked: Vec<_> = menu
        .iter()
        .map(|e| (e.source.name.as_str(), e.checked))
        .collect();
    assert_eq!(checked, [("A", false), ("B", true)]);
}

// difference: panel-ndi/heights
#[test]
fn collapsing_is_saved_and_rebuilds_a_spanned_panel() {
    let fake = Fake::available();
    let mut cfg = config(&[]);
    let mut panel = NdiPanel::new(Box::new(fake.clone()), false, &cfg);
    assert_eq!(panel.collapse_label(), "Collapse");
    let r = panel.toggle_collapsed(&mut cfg);
    assert!(panel.is_collapsed());
    assert_eq!(cfg["PanelCollapsed_NDI"], "true");
    assert!(!r.rebuild_layout);
    assert_eq!(panel.collapse_label(), "Expand");

    cfg.set("PanelSpan_NDI", "right:1");
    let r = panel.toggle_collapsed(&mut cfg);
    assert_eq!(cfg["PanelCollapsed_NDI"], "");
    assert!(r.rebuild_layout);

    let cfg = config(&[("PanelCollapsed_NDI", "true")]);
    assert!(NdiPanel::new(Box::new(fake), false, &cfg).is_collapsed());
}

// difference: panel-ndi/layout-entries-menu
#[test]
fn the_shells_layout_entries_open_the_menu() {
    let fake = Fake::available();
    let mut cfg = config(&[]);
    let mut view = caspar_panel_ndi::NdiPanelView::new(Box::new(fake), false, &cfg);
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0));
    // The ≡ button sits flush right in the 22 px tab bar.
    let button = egui::pos2(400.0 - 11.0, 11.0);
    let inputs = [
        vec![],
        vec![egui::Event::PointerMoved(button)],
        vec![egui::Event::PointerButton {
            pos: button,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        }],
        vec![egui::Event::PointerButton {
            pos: button,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
        vec![],
        vec![],
    ];
    let mut calls = Vec::new();
    for (frame, events) in inputs.into_iter().enumerate() {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let mut drawn = false;
        let mut output = ctx.run_ui(input, |ui| {
            let mut entries = |ui: &mut egui::Ui| {
                drawn = true;
                ui.label("Size Mode");
            };
            view.ui(ui, &mut cfg, Some(&mut entries));
        });
        output.textures_delta.clear();
        calls.push((frame, drawn));
    }
    // Closed: the entries are not drawn. Open: drawn at the top of the menu.
    assert!(!calls[0].1, "{calls:?}");
    assert!(calls.last().unwrap().1, "{calls:?}");
}
