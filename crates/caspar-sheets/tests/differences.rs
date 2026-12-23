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
    // A new database on Windows starts with the server "Localhost".
    for seeded in db.get_devices() {
        db.delete_device(seeded.id);
    }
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

/// Anything on the network can report reads of any spreadsheet id to the
/// sheet cache (`/strain?tick=1&count=1000`). The counts stay bounded:
/// ids read longest ago are forgotten, and one id keeps at most
/// `MAXIMUM_READS_PER_MINUTE` stamps.
// difference: sheets/strain-counts-bounded
#[test]
fn strain_counts_from_the_network_are_bounded() {
    use caspar_sheets::resolver::{
        ResolverState, MAXIMUM_COUNTED_SPREADSHEETS, MAXIMUM_READS_PER_MINUTE,
    };
    let mut state = ResolverState::default();
    state.note_template_read("real", 1_000);
    for i in 0..MAXIMUM_COUNTED_SPREADSHEETS * 2 {
        state.note_template_read(&format!("junk{i}"), 70_000 + i as i64);
    }
    assert!(state.template_read_stamps.len() <= MAXIMUM_COUNTED_SPREADSHEETS);
    // The newest ids are the ones kept.
    let last = format!("junk{}", MAXIMUM_COUNTED_SPREADSHEETS * 2 - 1);
    assert!(state.template_read_stamps.contains_key(&last));
    assert!(!state.template_read_stamps.contains_key("real"));

    for _ in 0..MAXIMUM_READS_PER_MINUTE + 10 {
        state.note_template_read("busy", 200_000);
    }
    assert_eq!(
        state.template_read_stamps["busy"].len(),
        MAXIMUM_READS_PER_MINUTE
    );
}
