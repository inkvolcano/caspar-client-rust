//! Every submenu waits Qt's `SH_Menu_SubMenuPopupDelay` (work item 388):
//! menus are built with `caspar_common::menu::menu_button`, never egui's
//! `Ui::menu_button`, which opens a submenu on the first hovered frame.

use std::path::Path;

fn sources(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("readable").flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_menu_uses_egui_s_own_menu_button() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&crates).expect("crates/").flatten() {
        let src = entry.path().join("src");
        if src.is_dir() {
            sources(&src, &mut files);
        }
    }
    let allowed = Path::new("caspar-common").join("src").join("menu.rs");
    let mut found = Vec::new();
    for file in files {
        if file.ends_with(&allowed) {
            continue;
        }
        let text = std::fs::read_to_string(&file).expect("utf-8");
        for (n, line) in text.lines().enumerate() {
            if line.contains("ui.menu_button(") && !line.trim_start().starts_with("//") {
                found.push(format!("{}:{}", file.display(), n + 1));
            }
        }
    }
    assert!(
        found.is_empty(),
        "use caspar_common::menu::menu_button (Qt's submenu delay):\n{}",
        found.join("\n")
    );
}
