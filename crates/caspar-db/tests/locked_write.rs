//! A configuration write that the database refuses (another process holds
//! the write lock) leaves the cached setting as it was, so the client goes
//! on with what is really stored.

use caspar_db::{ConfigurationModel, Database};

#[test]
fn a_refused_configuration_write_does_not_reach_the_cache() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("Database.s3db");
    let database = Database::open(&path).unwrap();
    database.initialize().unwrap();
    database.update_configuration(&ConfigurationModel::new(0, "DelayType", "Frames"));
    assert_eq!(
        database.get_configuration_by_name("DelayType").value,
        "Frames"
    );

    let other = rusqlite::Connection::open(&path).unwrap();
    other.execute_batch("BEGIN EXCLUSIVE;").unwrap();
    database.update_configuration(&ConfigurationModel::new(0, "DelayType", "Milliseconds"));
    assert_eq!(
        database.get_configuration_by_name("DelayType").value,
        "Frames"
    );
    other.execute_batch("ROLLBACK;").unwrap();

    database.update_configuration(&ConfigurationModel::new(0, "DelayType", "Milliseconds"));
    assert_eq!(
        database.get_configuration_by_name("DelayType").value,
        "Milliseconds"
    );
}
