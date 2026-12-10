//! Behaviour DIFFERENCES.md lists as deliberate, where no other test covers it.

use caspar_sheets::rows::rows_from_cache_json;
use caspar_sheets::Settings;

// difference: sheets/reading-json
#[test]
fn qt_habits_not_copied_when_reading_rows() {
    // A key that opens with a byte order mark is still found under its text,
    // and a lone surrogate reads as U+FFFD.
    let (rows, _) = rows_from_cache_json(b"[{\"\xef\xbb\xbfName\":\"a\",\"Line\":\"\\ud800\"}]");
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].get("Name").map(String::as_str),
        Some("a"),
        "{rows:?}"
    );
    assert_eq!(rows[0].get("Line").map(String::as_str), Some("\u{fffd}"));
    // What serde_json refused: a raw control character in a string.
    let (rows, _) = rows_from_cache_json(b"[{\"A\":\"x\x01y\"}]");
    assert_eq!(rows[0].get("A").map(String::as_str), Some("x\u{1}y"));
}

// difference: sheets/settings-src-settings-rs-implemented-caspar
#[test]
fn the_clients_database_is_the_settings() {
    let dir = tempfile::tempdir().unwrap();
    let db = caspar_db::Database::open(dir.path().join("Database.s3db")).unwrap();
    db.initialize().unwrap();
    db.insert_device(&caspar_db::DeviceModel {
        name: "Main".into(),
        address: "127.0.0.1".into(),
        template_path: "/srv/templates".into(),
        ..Default::default()
    })
    .unwrap();
    db.set("SheetsHostCachePort", "8090");
    assert_eq!(db.get("SheetsHostCachePort"), "8090");
    let devices = db.devices();
    assert_eq!(devices.len(), 1);
    assert_eq!(db.device_by_name("Main").template_path, "/srv/templates");
    assert_eq!(db.device_by_name("Gone").name, "");
}
