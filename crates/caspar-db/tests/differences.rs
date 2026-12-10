//! Entries of DIFFERENCES.md that no oracle or differential case pins
//! (work item 219). Each names its entry with a `// difference:` comment.

use caspar_db::Database;

fn database() -> Database {
    let db = Database::from_connection(rusqlite::Connection::open_in_memory().unwrap());
    db.initialize().unwrap();
    db
}

// difference: db/reopening-recent-rundown-logs-nothing
#[test]
fn reopening_a_recent_rundown_keeps_the_list_and_its_place() {
    let db = database();
    db.insert_open_recent("C:/Rundowns/a.xml");
    db.insert_open_recent("C:/Rundowns/b.xml");
    let before = db.get_open_recent();
    // INSERT OR IGNORE: no UNIQUE failure, and the path keeps its place.
    db.insert_open_recent("C:/Rundowns/a.xml");
    assert_eq!(db.get_open_recent(), before);
    assert_eq!(before.len(), 2);
}

// A clip without a length stores NULL like the C++ (a null QString), and reads back empty.
#[test]
fn a_clip_without_a_length_stores_a_null_timecode() {
    use caspar_db::models::{DeviceModel, LibraryModel};
    let db = database();
    db.insert_device(&DeviceModel::new(
        0, "main", "10.0.0.1", 5250, "", "", "", "", "No", 0, "", 0, 0,
    ))
    .unwrap();
    let null = LibraryModel::new(0, "AMB", "AMB", "main", "MOVIE", 0, "").with_timecode(None);
    let empty = LibraryModel::new(0, "CG", "CG", "main", "TEMPLATE", 0, "");
    db.update_library_media("10.0.0.1", &[], &[null, empty]);
    let stored = db.get_library_media_by_device_address("10.0.0.1");
    assert_eq!(stored.len(), 2);
    let amb = stored.iter().find(|m| m.name == "AMB").unwrap();
    assert_eq!(amb.timecode, "");
    assert!(amb.timecode_null);
    let cg = stored.iter().find(|m| m.name == "CG").unwrap();
    assert_eq!(cg.timecode, "");
    assert!(!cg.timecode_null);
}

// difference: db/missing-duration-unit-means-milliseconds
#[test]
fn a_new_database_counts_durations_in_milliseconds() {
    let db = database();
    assert_eq!(
        db.get_configuration_by_name("DurationUnit").value,
        "Milliseconds"
    );
}
