//! The panel against the mock host: which sections show, and what the
//! template section writes.

use caspar_panel_inspector::host::{InspectorEvent, ItemKind, KeyValue, Value};
use caspar_panel_inspector::mock::MockHost;
use caspar_panel_inspector::panel::InspectorPanel;
use caspar_panel_inspector::section::{Ctx, Section};
use caspar_panel_inspector::template::TemplateSection;

#[test]
fn a_template_shows_its_sections_in_order() {
    let mut host = MockHost::new();
    let id = host.add_template();
    let mut panel = InspectorPanel::new();
    let selection = host.select(id);
    panel.rundown_item_selected(&mut host, Some(selection));
    assert_eq!(
        panel.visible(),
        vec![
            "Simple Mode",
            "Metadata",
            "Output",
            "Invoke",
            "Template",
            "Template Settings",
            "Embedded Transform"
        ]
    );
}

#[test]
fn a_library_selection_shows_the_defaults() {
    let mut host = MockHost::new();
    let id = host.add(ItemKind::Brightness, "BRIGHTNESS", "b", &[]);
    let mut panel = InspectorPanel::new();
    let selection = host.select(id);
    panel.rundown_item_selected(&mut host, Some(selection));
    assert_eq!(
        panel.visible(),
        vec!["Simple Mode", "Metadata", "Output", "Brightness"]
    );
    let library = host.library[&id].clone();
    panel.library_item_selected(&mut host, &library);
    assert_eq!(panel.visible(), vec!["Metadata", "Output"]);
}

#[test]
fn shell_and_ndi_come_after_embedded_transform() {
    let mut host = MockHost::new();
    let shell = host.add(ItemKind::Shell, "SHELL", "s", &[]);
    let mut panel = InspectorPanel::new();
    let selection = host.select(shell);
    panel.rundown_item_selected(&mut host, Some(selection));
    assert_eq!(panel.visible().last(), Some(&"Shell Command"));
}

#[test]
fn the_invoke_rows_load_with_their_labels() {
    let mut host = MockHost::new();
    let id = host.add_template();
    let mut panel = InspectorPanel::new();
    let selection = host.select(id);
    panel.rundown_item_selected(&mut host, Some(selection));
    let rows = &panel.invoke().rows().rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].function.as_str(), rows[0].label.as_str()),
        ("show", "Show")
    );
    assert_eq!(panel.invoke().rows().hotkey, Some(0));
}

fn with_template(f: impl FnOnce(&mut TemplateSection, &mut Ctx)) -> MockHost {
    with_template_in(MockHost::new(), f)
}

fn with_template_in(
    mut host: MockHost,
    f: impl FnOnce(&mut TemplateSection, &mut Ctx),
) -> MockHost {
    let id = host.add_template();
    let selection = host.select(id);
    let mut section = TemplateSection::new();
    let mut out = Vec::new();
    {
        let mut cx = Ctx {
            host: &mut host,
            selection: Some(&selection),
            out: &mut out,
        };
        section.rundown_item_selected(&mut cx);
        f(&mut section, &mut cx);
    }
    host.events.extend(out);
    host
}

#[test]
fn import_fields_merges_and_keeps_values() {
    let host = with_template(|section, cx| {
        section.load_debug_data(cx);
        assert_eq!(section.field_counter(), 2);
    });
    let id = 1;
    // Both keys were there already: nothing is added and f0 keeps its value.
    let rows = host.get_rows(id);
    assert_eq!(rows[0], KeyValue::new("f0", "Jane Doe"));
    assert_eq!(rows[1], KeyValue::with_mode("f1", "3", 1, ""));
    assert_eq!(
        host.events,
        vec![InspectorEvent::Statusbar(
            "Imported 2 fields (0 new) from: /templates/lower3rd.html".into(),
            3000
        )]
    );
}

#[test]
fn a_dropped_value_replaces_the_table() {
    let host = with_template(|section, cx| {
        section.add_template_data(cx, "Breaking", true);
        assert_eq!(section.field_counter(), 1);
    });
    assert_eq!(host.get_rows(1), vec![KeyValue::new("f0", "Breaking")]);
    assert_eq!(
        host.items[&1].1.get("useStoredData"),
        Some(&Value::Bool(true))
    );
}

trait Rows {
    fn get_rows(&self, id: u64) -> Vec<KeyValue>;
}

impl Rows for MockHost {
    fn get_rows(&self, id: u64) -> Vec<KeyValue> {
        use caspar_panel_inspector::host::InspectorHost;
        self.get(id, "templateDataModels").as_key_values()
    }
}

// difference: panel-inspector/template-section-s-import-fields-reports
#[test]
fn import_fields_counts_every_parsed_pair_duplicates_too() {
    let mut host = MockHost::new();
    host.templates.insert(
        "/templates/lower3rd.html".into(),
        "<script>window.debugData = { \"f0\": \"A\", \"f2\": \"B\", \"f2\": \"C\" };</script>"
            .into(),
    );
    let host = with_template_in(host, |section, cx| section.load_debug_data(cx));
    let status: Vec<_> = host
        .events
        .iter()
        .filter_map(|e| match e {
            InspectorEvent::Statusbar(text, _) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        status,
        ["Imported 3 fields (1 new) from: /templates/lower3rd.html"]
    );
}
