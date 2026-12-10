//! A damaged or locked database. The original's `DatabaseManager::initialize`
//! asks for the tables, gets none from a file it cannot read, tries to create
//! the schema in it and stops the client with `qFatal` on the first
//! statement. The port fails at the same statement with the same message (it
//! is the error `open_database` returns and the line it logs), but keeps the
//! window up and says so on the status bar instead of ending (README.md).

use std::time::{Duration, Instant};

use caspar_core::client::{open_database, DatabaseSource};
use caspar_db::models::ConfigurationModel;

use crate::{fixture, golden, logs};

/// The `[F]` line of the original's case, which is where it stopped.
fn fatal(case: &str) -> &'static str {
    assert_eq!(
        golden::original(case).last().map(String::as_str),
        Some("(the client stops here)")
    );
    golden::line(case, "[F] ")
}

/// Opens `path` as the client does at start, and checks it fails as the
/// original did, with the original's line logged.
fn opens_as_original(case: &str, path: &std::path::Path) {
    logs::start();
    let error = match open_database(&DatabaseSource::File(path.to_path_buf())) {
        Ok(_) => panic!("{case}: opened"),
        Err(error) => error,
    };
    assert_eq!(error, fatal(case), "{case}");
    assert_eq!(
        logs::taken(),
        vec![format!("[C] {}", fatal(case))],
        "{case}"
    );
}

fn copy_fixture(name: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Database.s3db");
    std::fs::copy(fixture(name), &path).unwrap();
    (dir, path)
}

#[test]
fn a_file_that_is_not_a_database_fails_as_the_original() {
    let (_dir, path) = copy_fixture("db-garbage.s3db");
    opens_as_original("db db-garbage", &path);
    // Nothing was written into it.
    assert_eq!(
        std::fs::read(&path).unwrap(),
        std::fs::read(fixture("db-garbage.s3db")).unwrap()
    );
}

#[test]
fn a_truncated_database_fails_as_the_original() {
    let (_dir, path) = copy_fixture("db-truncated.s3db");
    opens_as_original("db db-truncated", &path);
}

/// Another program in a write transaction on the file: both clients wait
/// SQLite's 5 s busy timeout (Qt's QSQLITE default and rusqlite's), then
/// give up.
fn locked(case: &str, path: &std::path::Path) {
    let other = rusqlite::Connection::open(path).unwrap();
    other.execute_batch("BEGIN EXCLUSIVE").unwrap();
    let started = Instant::now();
    opens_as_original(case, path);
    assert!(
        started.elapsed() >= Duration::from_millis(4500),
        "gave up after {:?}",
        started.elapsed()
    );
    other.execute_batch("ROLLBACK").unwrap();
}

#[test]
fn a_locked_database_fails_as_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Database.s3db");
    open_database(&DatabaseSource::File(path.clone())).unwrap();
    locked("db-locked existing", &path);
}

#[test]
fn a_new_database_locked_by_another_program_fails_as_the_original() {
    let dir = tempfile::tempdir().unwrap();
    locked("db-locked new", &dir.path().join("Database.s3db"));
}

/// Locked later, while the client runs: a settings write fails, is logged
/// (qCritical) and the client carries on with what it had.
#[test]
fn a_write_to_a_locked_database_is_logged_and_dropped_as_the_original() {
    let case = "db-locked-write existing";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Database.s3db");
    logs::start();
    let database = open_database(&DatabaseSource::File(path.clone())).unwrap();
    let theme = || database.get_configuration_by_name("Theme").value;
    assert_eq!(
        golden::line(case, "(initialized; Theme is "),
        format!("\"{}\")", theme())
    );
    logs::taken();

    let other = rusqlite::Connection::open(&path).unwrap();
    other.execute_batch("BEGIN EXCLUSIVE").unwrap();
    database.update_configuration(&ConfigurationModel::new(0, "Theme", "Light"));
    assert_eq!(
        logs::taken(),
        vec![format!("[C] {}", golden::line(case, "[C] "))]
    );
    assert_eq!(
        golden::line(case, "(updateConfiguration returned; Theme is "),
        format!("\"{}\")", theme())
    );
    other.execute_batch("ROLLBACK").unwrap();
}
