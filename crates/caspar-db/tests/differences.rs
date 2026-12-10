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

// difference: db/kept-timecode-clip-without-length-c
#[test]
fn a_clip_without_a_length_reads_back_an_empty_timecode() {
    use caspar_db::models::{DeviceModel, LibraryModel};
    let db = database();
    db.insert_device(&DeviceModel::new(
        0, "main", "10.0.0.1", 5250, "", "", "", "", "No", 0, "", 0, 0,
    ))
    .unwrap();
    let clip = LibraryModel::new(0, "AMB", "AMB", "main", "MOVIE", 0, "");
    db.update_library_media("10.0.0.1", &[], &[clip]);
    let stored = db.get_library_media_by_device_address("10.0.0.1");
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].timecode, "");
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
