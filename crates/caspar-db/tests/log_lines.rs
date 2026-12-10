//! The C++ client's DatabaseManager log lines, as the port writes them
//! (docs/log-messages.md).

use caspar_db::Database;
use caspar_log::capture;

/// A database at the current version whose Device table lost the three path
/// columns: `initialize` adds each back with the original's warning.
#[test]
fn missing_device_path_columns_are_added_with_the_original_lines() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Database.s3db");
    Database::open(&path).unwrap().initialize().unwrap();
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        for column in ["TemplatePath", "MediaPath", "ServerPath"] {
            conn.execute_batch(&format!("ALTER TABLE Device DROP COLUMN {column}"))
                .unwrap();
        }
    }

    capture::start();
    Database::open(&path).unwrap().initialize().unwrap();
    assert_eq!(
        capture::taken(),
        [
            "[W] Device.TemplatePath column missing - adding it now",
            "[W] Device.MediaPath column missing - adding it now",
            "[W] Device.ServerPath column missing - adding it now",
        ]
    );

    // Back, and nothing to say the next time.
    Database::open(&path).unwrap().initialize().unwrap();
    assert_eq!(capture::taken(), Vec::<String>::new());
}

/// Where the original calls `qFatal` (a failed query while creating or
/// upgrading the database), the port writes the same text at error level and
/// `initialize` returns the error: the window stays up and says so.
// difference: db/failed-setup-query-is-not-fatal
#[test]
fn a_failed_setup_query_is_logged_and_returned_not_fatal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Database.s3db");
    std::fs::write(&path, vec![b'x'; 4096]).unwrap();

    capture::start();
    let error = Database::open(&path).unwrap().initialize().unwrap_err();
    let logged = capture::taken();
    assert_eq!(logged.len(), 1, "{logged:?}");
    assert_eq!(logged[0], format!("[C] {error}"));
    assert!(
        logged[0].starts_with("[C] Failed to execute sql query: CREATE TABLE"),
        "{}",
        logged[0]
    );
    // Still here: the test process was not ended.
}
