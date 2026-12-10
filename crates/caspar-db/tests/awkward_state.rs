//! Writes and upgrades on databases in an awkward state: a configuration
//! write that the database refuses (another process holds the write lock)
//! leaves the cached setting as it was, so the client goes on with what is
//! really stored; Device path columns an old database lacks are added back.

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

#[test]
fn device_paths_missing_from_an_old_database_are_added_back() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("Database.s3db");
    {
        let database = Database::open(&path).unwrap();
        database.initialize().unwrap();
    }
    let columns = |connection: &rusqlite::Connection| -> Vec<String> {
        let mut statement = connection.prepare("PRAGMA table_info(Device)").unwrap();
        statement
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    {
        let old = rusqlite::Connection::open(&path).unwrap();
        old.execute_batch(
            "ALTER TABLE Device DROP COLUMN MediaPath; ALTER TABLE Device DROP COLUMN ServerPath;",
        )
        .unwrap();
        let left = columns(&old);
        assert!(left.contains(&"TemplatePath".to_string()));
        assert!(!left.contains(&"MediaPath".to_string()));
    }
    let database = Database::open(&path).unwrap();
    database.initialize().unwrap();
    drop(database);
    let now = columns(&rusqlite::Connection::open(&path).unwrap());
    for column in ["TemplatePath", "MediaPath", "ServerPath"] {
        assert_eq!(
            now.iter().filter(|c| *c == column).count(),
            1,
            "{column}: {now:?}"
        );
    }
}

#[test]
fn a_library_refresh_with_a_failed_statement_keeps_the_rows_it_had() {
    use caspar_db::{DeviceModel, LibraryModel};
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("Database.s3db");
    let database = Database::open(&path).unwrap();
    database.initialize().unwrap();
    database
        .insert_device(&DeviceModel::new(
            0, "main", "10.0.0.1", 5250, "", "", "", "", "No", 1, "PAL", 0, 0,
        ))
        .unwrap();
    let device_id = database.get_device_by_name("main").id;
    let clip = |name: &str| LibraryModel::new(0, name, name, "main", "MOVIE", 0, "");
    database.update_library_media("10.0.0.1", &[], &[clip("A"), clip("B")]);
    let a = database.get_library_by_name_and_device_id("A", device_id);
    assert_eq!(a.len(), 1);

    // The server's listing drops A and brings C and a row the database refuses.
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(
            "CREATE TRIGGER refuse BEFORE INSERT ON Library WHEN NEW.Name = 'BAD' \
             BEGIN SELECT RAISE(ABORT, 'refused'); END;",
        )
        .unwrap();
    database.update_library_media("10.0.0.1", &a, &[clip("C"), clip("BAD")]);
    let has = |name: &str| {
        !database
            .get_library_by_name_and_device_id(name, device_id)
            .is_empty()
    };
    assert!(has("A") && has("B"), "the old rows are kept");
    assert!(!has("C"), "nothing of the refused refresh is kept");

    // A delete the database refuses is a failure too.
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch(
            "CREATE TRIGGER keep BEFORE DELETE ON Library WHEN OLD.Name = 'B' \
             BEGIN SELECT RAISE(ABORT, 'kept'); END;",
        )
        .unwrap();
    let b = database.get_library_by_name_and_device_id("B", device_id);
    database.update_library_media("10.0.0.1", &b, &[clip("D")]);
    assert!(has("B") && !has("D"));
}
