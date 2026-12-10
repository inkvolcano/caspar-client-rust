//! Files the operator imports: a preset file (Library > Import Preset, read
//! in text mode, then dropped on a rundown as `pasteXml` does) and a
//! `CasparCG.xml` server list (Settings > Import Servers).
//!
//! Besides "no panic": an imported preset's items copy and paste back to the
//! same items.
#![no_main]

use std::collections::HashSet;

use caspar_commands::{rundown_file, rundown_xml};
use caspar_panel_settings::device_dialog;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Some(preset) = rundown_file::import_preset(data) {
        assert!(!preset.contains('\r'), "text mode keeps no carriage return");
        assert_eq!(
            rundown_file::import_preset(&rundown_file::export_preset(&preset)).as_deref(),
            Some(preset.as_str())
        );
        let dropped = rundown_file::paste(&preset, false, &mut HashSet::new());
        if dropped.error.is_none() {
            let copied = rundown_xml::copy_items(&dropped.items);
            let again = rundown_file::paste(&copied, true, &mut HashSet::new());
            assert!(
                again.error.is_none(),
                "copied items do not paste: {:?}",
                again.error
            );
            assert_eq!(
                rundown_xml::copy_items(&again.items),
                copied,
                "copy/paste changed the items"
            );
        }
    }

    let text = String::from_utf8_lossy(data);
    for model in device_dialog::parse_import_file(&text).into_iter().flatten() {
        let _ = device_dialog::imported_model(&model);
    }
});
