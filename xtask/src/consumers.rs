//! The half of `tools/check-panels.py` a compiled test cannot reach: the files
//! that once kept their own list of panels must still read the registry.
//!
//! The other half (every registered id maps to a widget, and back) is a
//! test in `caspar-ui` (`panels::tests`), where the compiler sees both lists.

use std::fs;
use std::path::Path;

/// File (from the workspace root) -> the text proving it reads the registry.
/// Mirrors `CONSUMERS` in check-panels.py, mapped to where each consumer
/// lives in the port. caspar-panel-settings reads the registry through its
/// `PanelCatalog` trait (deps.rs); the shell has to implement it over
/// `caspar_common::panel_registry` when it hosts the dialog.
pub const CONSUMERS: &[(&str, &str)] = &[
    // LayoutPreset.h: PanelRegistry::ids()
    (
        "crates/caspar-common/src/layout_preset.rs",
        "panel_registry::ids()",
    ),
    // LayoutEditorWidget.cpp: PanelRegistry::offeredIds(
    (
        "crates/caspar-panel-settings/src/layout_editor.rs",
        ".offered_ids(",
    ),
    // SettingsDialog.cpp: PanelRegistry::all()
    (
        "crates/caspar-panel-settings/src/settings_dialog.rs",
        "PanelCatalog",
    ),
    // MainWindow.cpp: PanelRegistry::defaultHeight
    (
        "crates/caspar-ui/src/dock.rs",
        "panel_registry::default_height",
    ),
    (
        "crates/caspar-ui/src/layout.rs",
        "panel_registry::default_height",
    ),
    // MainWindow::widgetById, and the tab titles
    (
        "crates/caspar-ui/src/app.rs",
        "panel_registry::display_name",
    ),
];

/// One line per consumer that stopped reading the registry.
pub fn check(root: &Path) -> Vec<String> {
    check_list(root, CONSUMERS)
}

fn check_list(root: &Path, list: &[(&str, &str)]) -> Vec<String> {
    let mut problems = Vec::new();
    for (file, marker) in list {
        match fs::read_to_string(root.join(file)) {
            Ok(text) if text.contains(marker) => {}
            Ok(_) => problems.push(format!(
                "{file} no longer reads the registry (looked for {marker})"
            )),
            Err(_) => problems.push(format!("{file} is gone: update xtask/src/consumers.rs")),
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
    }

    #[test]
    fn every_consumer_reads_the_registry() {
        let problems = check(root());
        assert!(problems.is_empty(), "{problems:#?}");
    }

    #[test]
    fn a_consumer_with_its_own_list_is_caught() {
        let dir = std::env::temp_dir().join(format!("xtask-consumers-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.rs"), "let ids = [\"Preview\", \"Live\"];").unwrap();
        let problems = check_list(&dir, &[("a.rs", "panel_registry::ids()"), ("b.rs", "x")]);
        assert_eq!(problems.len(), 2);
        assert!(problems[0].contains("no longer reads the registry"));
        assert!(problems[1].contains("is gone"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
