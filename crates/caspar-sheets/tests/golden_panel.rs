//! `panel.golden`: the Sheets panel's componentData XML and extensions.json
//! round trip, against the original.

mod support;

use caspar_sheets::panel;
use support::*;

#[test]
fn panel_data_and_extensions_match_the_original() {
    replay_panel("panel");
}

/// Random cases from `oracle/sheets/gen_cases.py` (item 176).
#[test]
fn panel_data_and_extensions_match_the_original_on_random_cases() {
    replay_panel("random/panel");
}

fn replay_panel(mode: &str) {
    let mut out = String::new();
    for line in cases(mode) {
        let (kind, rest) = line.split_once('|').unwrap_or((&line, ""));
        let rest = String::from_utf8(unescape(rest)).unwrap();
        out += &format!("case {}\n", shows(&line));
        match kind {
            "xml" => out += &format!("  {}\n", shows(&panel::build_template_data_xml(&rest))),
            "ext" => {
                let extensions = panel::extensions_from_json(rest.as_bytes());
                out += &format!("  {}\n", shows(&panel::extensions_to_json(&extensions)));
            }
            _ => {}
        }
    }
    assert_golden(mode, &out);
}

#[test]
fn extensions_file_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().to_str().unwrap();
    assert!(panel::load_extensions(folder).is_empty());
    let mut extensions = panel::Extensions::new();
    extensions.insert(
        "LINEUP".into(),
        panel::SheetsTabActions {
            row_buttons: vec![panel::SheetsActionDef {
                label: "{NAME}".into(),
                action: "toggle".into(),
                ..Default::default()
            }],
            standalone: Vec::new(),
        },
    );
    panel::save_extensions(folder, &extensions).unwrap();
    assert_eq!(panel::load_extensions(folder), extensions);
}
