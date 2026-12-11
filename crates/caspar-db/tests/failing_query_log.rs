//! The log line of a library filter query that fails, as Qt 6.4 wrote it:
//! `QSqlQuery::prepare` on the statement the C++ built (addresses pasted
//! between quotes), then `exec()`. A statement without placeholders that does
//! not prepare reads "No query Unable to fetch row"; one with the filter's
//! placeholder reads "Parameter count mismatch". Checked against Qt 6.4.2's
//! QSQLITE driver.

use std::sync::Mutex;

static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }
    fn log(&self, record: &log::Record<'_>) {
        if record.level() == log::Level::Error {
            LINES.lock().unwrap().push(record.args().to_string());
        }
    }
    fn flush(&self) {}
}

const COLUMNS: &str = "SELECT l.Id, l.Name, d.Name, t.Value, l.ThumbnailId, l.Timecode, l.Size, l.Timestamp FROM Library l, Device d, Type t ";

#[test]
fn a_failing_filter_query_logs_what_qt_logged() {
    log::set_logger(&Capture).unwrap();
    log::set_max_level(log::LevelFilter::Error);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("database.s3db");
    let db = caspar_db::Database::open(&path).unwrap();
    db.initialize().unwrap();
    // Every library query now fails to prepare.
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch("DROP TABLE Library")
        .unwrap();
    let devices = vec!["10.0.0.1".to_string(), "10.0.0.2".to_string()];
    // The first statement after the change still prepares against the old
    // schema and fails as it runs (in Qt too: "no such table: Library Unable
    // to fetch row"); from then on statements fail to prepare.
    db.get_library_media_by_filter("", &devices);
    assert!(LINES.lock().unwrap()[0].ends_with("Error: no such table: Library Unable to fetch row"));

    LINES.lock().unwrap().clear();
    assert!(db.get_library_media_by_filter("", &devices).is_empty());
    assert!(db
        .get_library_template_by_filter("amb", &devices)
        .is_empty());
    assert!(db.get_library_data_by_filter("", &[]).is_empty());
    let lines = LINES.lock().unwrap().clone();
    assert_eq!(
        lines,
        [
            format!(
                "Failed to execute sql query: {COLUMNS}WHERE l.DeviceId = d.Id AND l.TypeId = t.Id AND (l.TypeId = 1 OR l.TypeId = 3 OR l.TypeId = 4) AND d.Address IN ('10.0.0.1', '10.0.0.2') ORDER BY l.Name, l.DeviceId, Error: No query Unable to fetch row"
            ),
            format!(
                "Failed to execute sql query: {COLUMNS}WHERE l.DeviceId = d.Id AND l.TypeId = t.Id AND l.TypeId = 5 AND l.Name LIKE :Name AND d.Address IN ('10.0.0.1', '10.0.0.2') ORDER BY l.Name, l.DeviceId, Error: Parameter count mismatch"
            ),
            "Failed to execute sql query: , Error: No query Unable to fetch row".to_string(),
        ]
    );
}
