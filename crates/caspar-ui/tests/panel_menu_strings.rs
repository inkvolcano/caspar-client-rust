//! Texts of the panels' shared ≡ menu entries and of the NDI panel's notices,
//! read back from the drawn window (egui_kittest), work items 260 and 261.
//!
//! - `PanelHelper::addMoveActions`: Size Mode (with the disabled "Also in
//!   Settings > Panels > Layout" line), Anchor, Move, then Span Left / Span
//!   Right / Unspan / Span Less / Span More as the panel's place allows.
//! - `NdiPanelWidget::startNdi`: "NDI is off for this safe start." and
//!   "NDI Runtime not installed" with the download hint.

use caspar_common::panel_layout_menu::{self, Action};
use caspar_ui::config::Config;
use caspar_ui::panel_menu::LayoutMenuRows;
use eframe::egui;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

/// A ≡ menu holding only the shared entries of `panel`, as the panels draw them.
fn menu_harness(config: Config, panel: &'static str) -> Harness<'static, Config> {
    let mut rows = LayoutMenuRows::default();
    let harness = Harness::builder()
        .with_size(egui::vec2(600.0, 500.0))
        .with_accessibility_check(false)
        .build_ui_state(
            move |ui, config: &mut Config| {
                rows.provide(ui.ctx(), config);
                ui.menu_button("Panel menu", |ui| {
                    panel_layout_menu::ui::entries(ui, panel);
                    let _ = ui.button("Collapse");
                });
            },
            config,
        );
    harness.ctx.set_fonts(caspar_ui::theme::fonts());
    harness
}

fn config(rows: &[(&str, &str)]) -> Config {
    let mut config = Config::new();
    for (name, value) in rows {
        config.set(*name, *value);
    }
    config
}

fn shown(harness: &Harness<'_, Config>, text: &str) -> bool {
    harness.query_by_label(text).is_some()
}

const LAYOUT: &[(&str, &str)] = &[
    ("LayoutColumnOrder", "panel1,panel3,mainwindow,panel2"),
    ("LayoutPanel1", "Library"),
    ("LayoutPanel3", "Inspector"),
    ("LayoutPanel2", "Clock"),
];

#[test]
fn the_shared_entries_and_their_texts() {
    let mut harness = menu_harness(config(LAYOUT), "Library");
    harness.run();
    harness.get_by_label("Panel menu").click();
    harness.run();
    for text in ["Size Mode", "Anchor", "Move", "Span Right", "Collapse"] {
        assert!(shown(&harness, text), "{text}");
    }
    for text in ["Span Left", "Unspan", "Span Less", "Span More"] {
        assert!(
            !shown(&harness, text),
            "{text} is hidden for an unspanned panel1"
        );
    }

    harness.get_by_label("Size Mode").hover();
    harness.run();
    for text in [
        "Fixed",
        "Resizable",
        "Expanding",
        "Also in Settings > Panels > Layout",
    ] {
        assert!(shown(&harness, text), "{text}");
    }
}

#[test]
fn span_right_is_written_and_unspan_takes_its_place() {
    let mut harness = menu_harness(config(LAYOUT), "Library");
    harness.run();
    harness.get_by_label("Panel menu").click();
    harness.run();
    harness.get_by_label("Span Right").click();
    harness.run();
    let ctx = harness.ctx.clone();
    let mut writes = Vec::new();
    // The click was taken by the frame that drew it; read it back the way
    // the window does after the panels ran.
    let taken = caspar_ui::panel_menu::apply_requests(&ctx, harness.state_mut(), &mut writes);
    assert!(taken, "a layout rebuild follows");
    assert_eq!(harness.state().get("PanelSpan_Library"), "1");
    assert_eq!(harness.state().get("PanelSpanDir_Library"), "right");

    harness.get_by_label("Panel menu").click();
    harness.run();
    assert!(shown(&harness, "Unspan"));
    assert!(!shown(&harness, "Span Right"));
    assert!(
        !shown(&harness, "Span More"),
        "no second column on that side"
    );
}

#[test]
fn span_less_and_span_more_while_spanning_two() {
    let rows = [
        (
            "LayoutColumnOrder",
            "panel1,panel3,panel4,mainwindow,panel2",
        ),
        ("LayoutPanel1", "Library"),
        ("PanelSpan_Library", "1"),
    ];
    let mut harness = menu_harness(config(&rows), "Library");
    harness.run();
    harness.get_by_label("Panel menu").click();
    harness.run();
    assert!(shown(&harness, "Unspan") && shown(&harness, "Span More"));

    let rows = [
        (
            "LayoutColumnOrder",
            "panel1,panel3,panel4,mainwindow,panel2",
        ),
        ("LayoutPanel1", "Library"),
        ("PanelSpan_Library", "2"),
    ];
    let mut harness = menu_harness(config(&rows), "Library");
    harness.run();
    harness.get_by_label("Panel menu").click();
    harness.run();
    assert!(shown(&harness, "Span Less"));
    assert!(!shown(&harness, "Unspan") && !shown(&harness, "Span More"));
}

#[test]
fn without_the_window_the_entries_are_not_drawn() {
    // A panel's own example has no configuration to read.
    let mut harness = Harness::builder()
        .with_accessibility_check(false)
        .build_ui(|ui| {
            ui.menu_button("Panel menu", |ui| {
                panel_layout_menu::ui::entries(ui, "Library");
                let _ = ui.button("Collapse");
            });
        });
    harness.run();
    harness.get_by_label("Panel menu").click();
    harness.run();
    assert!(harness.query_by_label("Collapse").is_some());
    assert!(harness.query_by_label("Size Mode").is_none());
    assert_eq!(
        panel_layout_menu::ui::take_requests(&harness.ctx),
        Vec::<(String, Action)>::new()
    );
}

/// The NDI panel as the window builds it, drawn on its own.
fn ndi_harness(safe_start: bool) -> Harness<'static, (caspar_panel_ndi::NdiPanelView, Config)> {
    let config = Config::schema_defaults();
    let view = caspar_ui::ndi::panel(&config, safe_start);
    let harness = Harness::builder()
        .with_size(egui::vec2(500.0, 400.0))
        .with_accessibility_check(false)
        .build_ui_state(
            |ui, (view, config): &mut (caspar_panel_ndi::NdiPanelView, Config)| {
                let mut writes = caspar_ui::ndi::ConfigWrites::new(config);
                view.ui(ui, &mut writes);
            },
            (view, config),
        );
    harness.ctx.set_fonts(caspar_ui::theme::fonts());
    harness
}

#[test]
fn a_safe_start_shows_the_ndi_safe_start_notice() {
    let mut harness = ndi_harness(true);
    harness.run();
    assert!(shown_any(&harness, "NDI is off for this safe start."));
    assert!(shown_any(
        &harness,
        "Start the client normally to have it back."
    ));
}

#[test]
fn without_the_runtime_the_ndi_panel_says_where_to_get_it() {
    let mut harness = ndi_harness(false);
    harness.run();
    if harness.state().0.panel().notice() != Some(caspar_panel_ndi::Notice::RuntimeMissing) {
        eprintln!("skipped: this machine has an NDI runtime");
        return;
    }
    assert!(shown_any(&harness, "NDI Runtime not installed"));
    assert!(shown_any(&harness, "Download the free NDI Runtime from:"));
    assert!(shown_any(&harness, "ndi.video/for-developers/ndi-sdk/"));
}

fn shown_any<S>(harness: &Harness<'_, S>, text: &str) -> bool {
    harness.query_by_label(text).is_some()
}
