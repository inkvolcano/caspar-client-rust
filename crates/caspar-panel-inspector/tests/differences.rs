//! The Inspector panel drawn with egui, for DIFFERENCES.md entries no logic
//! test reaches (item 219).

use caspar_panel_inspector::host::{ItemKind, Value};
use caspar_panel_inspector::mock::MockHost;
use caspar_panel_inspector::panel::InspectorPanel;

/// Draws `frames` frames of the panel, sending `events(frame, texts)` in
/// each, and returns the texts painted by the last, with where they are.
fn draw(
    panel: &mut InspectorPanel,
    host: &mut MockHost,
    frames: usize,
    mut events: impl FnMut(usize, &[(String, egui::Pos2)]) -> Vec<egui::Event>,
) -> Vec<(String, egui::Pos2)> {
    let ctx = egui::Context::default();
    let mut texts: Vec<(String, egui::Pos2)> = Vec::new();
    for frame in 0..frames {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(500.0, 2000.0),
            )),
            events: events(frame, &texts),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| panel.ui(ui, host));
        output.textures_delta.clear();
        texts = output
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.pos + t.galley.rect.center().to_vec2(),
                )),
                _ => None,
            })
            .collect();
    }
    texts
}

fn shows(texts: &[(String, egui::Pos2)], text: &str) -> bool {
    texts.iter().any(|(t, _)| t == text)
}

// difference: panel-inspector/metadata-notes-hide-when-nothing-selected
#[test]
fn the_notes_hide_when_nothing_is_selected() {
    let mut host = MockHost::new();
    let id = host.add(
        ItemKind::Movie,
        "MOVIE",
        "clip",
        &[("note", Value::Text("Wait".into()))],
    );
    let mut panel = InspectorPanel::new();
    let selection = host.select(id);
    panel.rundown_item_selected(&mut host, Some(selection));
    let texts = draw(&mut panel, &mut host, 2, |_, _| vec![]);
    assert!(shows(&texts, "Notes"), "{texts:?}");
    assert!(shows(&texts, "Wait"), "{texts:?}");

    panel.empty_rundown(&mut host);
    let texts = draw(&mut panel, &mut host, 2, |_, _| vec![]);
    assert!(!shows(&texts, "Notes"), "{texts:?}");
    assert!(!shows(&texts, "Wait"), "{texts:?}");
}

// difference: panel-inspector/hidden-flash-layer-row-template-section
#[test]
fn the_template_section_has_no_flash_layer_row() {
    let mut host = MockHost::new();
    let id = host.add_template();
    let mut panel = InspectorPanel::new();
    let selection = host.select(id);
    panel.rundown_item_selected(&mut host, Some(selection));
    let texts = draw(&mut panel, &mut host, 2, |_, _| vec![]);
    assert!(shows(&texts, "Template"), "{texts:?}");
    assert!(
        !texts
            .iter()
            .any(|(t, _)| t.to_lowercase().contains("flash")),
        "{texts:?}"
    );
}

// difference: panel-inspector/panel-s-move-size-anchor-menu
#[test]
fn the_panel_menu_holds_collapse_alone() {
    let mut host = MockHost::new();
    let mut panel = InspectorPanel::new();
    let mut at = None;
    let texts = draw(&mut panel, &mut host, 6, |frame, texts| {
        if at.is_none() {
            // The ≡ is painted bars at the header's right end (no text), on
            // the line of the panel's title.
            at = texts.iter().find(|(t, _)| t == "Inspector").map(|(_, p)| {
                egui::pos2(
                    500.0 - caspar_widgets::tab_menu::MENU_BUTTON / 2.0 - 1.0,
                    p.y,
                )
            });
        }
        let Some(p) = at else { return vec![] };
        match frame {
            2 => vec![egui::Event::PointerMoved(p)],
            3 | 4 => vec![egui::Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Primary,
                pressed: frame == 3,
                modifiers: egui::Modifiers::NONE,
            }],
            _ => vec![],
        }
    });
    assert!(shows(&texts, "Collapse"), "{texts:?}");
    for shell_entry in ["Size Mode", "Anchor", "Move", "Span"] {
        assert!(
            !texts.iter().any(|(t, _)| t.starts_with(shell_entry)),
            "{texts:?}"
        );
    }
}
