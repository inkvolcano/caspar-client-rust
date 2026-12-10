//! Server import vs the original (item 332): every case in
//! `tests/golden/import_devices.txt`, written by `oracle/import_devices`
//! from the original's `ImportDeviceDialog::setImportFile` reading through
//! boost::property_tree, reads the same here: the same servers, or the same
//! exception text for a broken file.

use caspar_panel_settings::device_dialog::{parse_import_file, read_import_file};

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn port_answer(bytes: &[u8]) -> String {
    match parse_import_file(&read_import_file(bytes)) {
        Err(e) => format!("ERR {e}"),
        Ok(models) => models
            .iter()
            .map(|m| {
                [
                    m.name.clone(),
                    m.address.clone(),
                    m.port.to_string(),
                    m.username.clone(),
                    m.password.clone(),
                    m.description.clone(),
                    m.shadow.clone(),
                    m.preview_channel.to_string(),
                    m.locked_channel.to_string(),
                ]
                .join("|")
            })
            .collect::<Vec<_>>()
            .join(" ;; "),
    }
}

// difference: panel-settings/broken-server-export-shows-error
// difference: panel-settings/importing-servers-keeps-boost-property-tree
#[test]
fn broken_and_whole_exports_read_as_the_original_reads_them() {
    let golden = include_str!("golden/import_devices.txt");
    let mut checked = 0;
    let mut errors = 0;
    let mut wrong = Vec::new();
    for line in golden.lines() {
        let (input, answer) = line.split_once('\t').unwrap();
        let bytes = unhex(input);
        let original = String::from_utf8(unhex(answer)).unwrap();
        let port = port_answer(&bytes);
        if original.starts_with("ERR") {
            errors += 1;
        }
        if port != original {
            wrong.push(format!(
                "{:?}\n  original: {original}\n  port:     {port}",
                String::from_utf8_lossy(&bytes)
            ));
        }
        checked += 1;
    }
    assert!(
        checked > 400 && errors > 200,
        "{checked} cases, {errors} broken"
    );
    assert!(
        wrong.is_empty(),
        "{} of {checked} differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
