//! A database upgrade next to another client (work item 291, review of PR
//! #292). Its own test binary: the scenario tests in two_clients.rs capture
//! the process's log lines, and this test's would land in their transcripts.

use std::time::Duration;

use caspar_db::Database;

/// An upgrade whose change script cannot be committed (another client is
/// reading the file for longer than the busy timeout) stops there and says
/// so, with the version stamp left where it was: carrying on would stamp the
/// next script's version over the one that was undone, and it would never run.
/// The next start runs it again.
// difference: db/failed-commit-rolled-back-shown
#[test]
fn an_upgrade_that_cannot_commit_stops_at_that_script() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Database.s3db");
    Database::open(&path).unwrap().initialize().unwrap();
    let stamp = |conn: &rusqlite::Connection| -> String {
        conn.query_row(
            "SELECT Value FROM Configuration WHERE Name = 'DatabaseVersion'",
            [],
            |row| row.get(0),
        )
        .unwrap()
    };
    let older = (caspar_db::DATABASE_VERSION - 2).to_string();
    let reader = rusqlite::Connection::open(&path).unwrap();
    reader
        .execute(
            "UPDATE Configuration SET Value = ?1 WHERE Name = 'DatabaseVersion'",
            [&older],
        )
        .unwrap();

    // The other client, part way through a read.
    reader.execute_batch("BEGIN").unwrap();
    assert_eq!(stamp(&reader), older);

    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.busy_timeout(Duration::from_millis(50)).unwrap();
    let database = Database::from_connection(conn);
    let error = database.initialize().unwrap_err();
    assert_eq!(error.query, "COMMIT");
    assert!(error.message.contains("locked"), "{error}");
    assert_eq!(database.take_write_failures().len(), 1);

    reader.execute_batch("COMMIT").unwrap();
    assert_eq!(stamp(&reader), older, "no script was stamped as applied");

    // Once the file is free, the upgrade runs to the end.
    database.initialize().unwrap();
    assert_eq!(stamp(&reader), caspar_db::DATABASE_VERSION.to_string());
}
