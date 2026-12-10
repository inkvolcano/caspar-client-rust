//! No NDI runtime. The original's `NdiManager::initialize` logs why
//! ("NDI: ...") and the NDI panel shows "NDI Runtime not installed" with a
//! link to the download, in place of its grid. The port does the same through
//! the process-wide `NdiManager` the shell uses; it looks in an empty folder
//! named by NDI_RUNTIME_DIR_V6, in a process of its own.
//!
//! On Linux and macOS the original never tries ("NDI: Only supported on
//! Windows"); the port loads the runtime there too (caspar-ndi DIFFERENCES.md),
//! so its log line names the library it could not load.

use caspar_panel_ndi::backend::ManagerBackend;
use caspar_panel_ndi::panel::{NdiPanel, Notice};

use crate::{child, logs};

/// NdiPanelWidget.cpp's label, word for word.
const ORIGINAL_LABEL: &str = "<div style='color: #ccc; text-align: center; padding: 20px;'>\
    <b>NDI Runtime not installed</b><br><br>\
    Download the free NDI Runtime from:<br>\
    <a href='https://ndi.video/for-developers/ndi-sdk/' style='color: #6af;'>\
    ndi.video/for-developers/ndi-sdk/</a></div>";

#[test]
fn without_the_runtime_the_panel_says_so_as_the_original() {
    const NAME: &str = "ndi::without_the_runtime_the_panel_says_so_as_the_original";
    if child::is_child(NAME) {
        logs::start();
        let mut config = std::collections::BTreeMap::<String, String>::new();
        let mut panel = NdiPanel::new(Box::new(ManagerBackend::new()), false, &config);
        panel.start(&mut config, std::time::Instant::now());
        println!("NOTICE {:?}", panel.notice());
        println!(
            "LABEL {}",
            panel.notice().map(Notice::rich_text).unwrap_or_default()
        );
        for line in logs::taken() {
            println!("LOG {line}");
        }
        return;
    }
    let empty = tempfile::tempdir().unwrap();
    let out = child::run(
        NAME,
        &[("NDI_RUNTIME_DIR_V6", &empty.path().to_string_lossy())],
    );
    assert_eq!(child::said(&out, "NOTICE "), ["Some(RuntimeMissing)"]);
    assert_eq!(child::said(&out, "LABEL "), [ORIGINAL_LABEL]);
    let logged = child::said(&out, "LOG ");
    assert_eq!(logged.len(), 1, "{logged:?}");
    // NdiManager.cpp: qWarning("NDI: Failed to load %s (error %lu)", ...).
    let folder = empty.path().to_string_lossy().into_owned();
    assert!(
        logged[0].starts_with(&format!("[W] NDI: Failed to load {folder}")),
        "{}",
        logged[0]
    );
}
