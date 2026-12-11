//! tools/test-settingscache.cpp: settings answered from memory must be the
//! settings in the database.
//!
//! `get_configuration_by_name` answers from a cache that `update_configuration`
//! keeps in step, and the device and format lookups by name remember what they
//! read. A cache that drifts from the table would be a client quietly running on
//! settings it no longer has, so every answer here is checked against the table
//! itself, read with plain SQL on the same connection.
//!
//! As in the original, the tables are made by hand on an in-memory database
//! and `initialize` is never called.

use caspar_db::*;
use rusqlite::{Connection, OptionalExtension};

/// What the table says, first row by id, the way the old query answered.
fn table_value(db: &Database, name: &str) -> Option<String> {
    db.with_connection(|conn| {
        conn.query_row(
            "SELECT Value FROM Configuration WHERE Name = ?1 ORDER BY Id",
            [name],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()
        .unwrap()
        .map(Option::unwrap_or_default)
    })
}

fn exec(db: &Database, statement: &str) {
    db.with_connection(|conn| conn.execute_batch(statement))
        .unwrap_or_else(|e| panic!("set-up failed: {statement}: {e}"));
}

fn device(
    id: i32,
    name: &str,
    address: &str,
    version: &str,
    channels: i32,
    formats: &str,
) -> DeviceModel {
    DeviceModel::new(
        id, name, address, 5250, "", "", "", version, "No", channels, formats, 0, 0,
    )
}

fn setup() -> Database {
    let db = Database::from_connection(Connection::open_in_memory().unwrap());
    exec(
        &db,
        "CREATE TABLE Configuration (Id INTEGER PRIMARY KEY, Name TEXT, Value TEXT)",
    );
    exec(
        &db,
        "INSERT INTO Configuration (Name, Value) VALUES ('StoreThumbnailsInDatabase', 'true')",
    );
    exec(
        &db,
        "INSERT INTO Configuration (Name, Value) VALUES ('ShowLastAction', 'false')",
    );
    exec(
        &db,
        "INSERT INTO Configuration (Name, Value) VALUES ('Twice', 'first')",
    );
    exec(
        &db,
        "INSERT INTO Configuration (Name, Value) VALUES ('Twice', 'second')",
    );
    exec(
        &db,
        "INSERT INTO Configuration (Name, Value) VALUES ('Empty', '')",
    );
    db
}

#[test]
fn reading() {
    let db = setup();

    let thumbnails = db.get_configuration_by_name("StoreThumbnailsInDatabase");
    assert_eq!(thumbnails.value, "true", "a stored setting reads back");
    assert_eq!(
        thumbnails.name, "StoreThumbnailsInDatabase",
        "with its own name"
    );
    assert_eq!(thumbnails.id, 1, "and its own row id");

    let missing = db.get_configuration_by_name("NeverStored");
    assert!(
        missing.id == 0 && missing.name.is_empty() && missing.value.is_empty(),
        "a setting never stored answers exactly as the query did: id 0, no name, no value"
    );

    assert_eq!(
        db.get_configuration_by_name("Twice").value,
        "first",
        "a name stored twice answers with its first row, as the query did"
    );
    let empty = db.get_configuration_by_name("Empty");
    assert!(
        empty.value.is_empty() && empty.id == 5,
        "an empty value is a stored value, not a missing one"
    );
    assert!(
        db.get_configuration_by_name("storethumbnailsindatabase")
            .value
            .is_empty(),
        "names are case-sensitive, as SQLite compared them"
    );
}

#[test]
fn writing_and_agreement() {
    let db = setup();
    // Read once first, so the writes below go through a loaded cache.
    db.get_configuration_by_name("StoreThumbnailsInDatabase");

    // Writing
    db.update_configuration(&ConfigurationModel::new(0, "ShowLastAction", "true"));
    assert_eq!(
        db.get_configuration_by_name("ShowLastAction").value,
        "true",
        "a changed setting reads back changed"
    );
    assert_eq!(
        table_value(&db, "ShowLastAction").as_deref(),
        Some("true"),
        "and the table has it"
    );

    db.update_configuration(&ConfigurationModel::new(0, "BrandNew", "42"));
    assert_eq!(
        table_value(&db, "BrandNew").as_deref(),
        Some("42"),
        "a new setting is inserted into the table"
    );
    assert_eq!(
        db.get_configuration_by_name("BrandNew").value,
        "42",
        "and reads back without a restart"
    );
    assert_eq!(
        db.get_configuration_by_name("BrandNew").id,
        6,
        "with the id the table gave it"
    );

    db.update_configuration(&ConfigurationModel::new(0, "Twice", "both"));
    assert_eq!(
        db.get_configuration_by_name("Twice").value,
        "both",
        "updating a doubled name changes what reads back"
    );
    assert_eq!(
        table_value(&db, "Twice").as_deref(),
        Some("both"),
        "which is what the table's first row now says"
    );

    db.update_configuration(&ConfigurationModel::new(0, "Empty", "filled"));
    db.update_configuration(&ConfigurationModel::new(0, "Empty", ""));
    assert!(
        db.get_configuration_by_name("Empty").value.is_empty()
            && table_value(&db, "Empty").unwrap_or_default().is_empty(),
        "a setting can be emptied again"
    );

    // Agreement: every name the table holds, and a few it does not.
    let mut names: Vec<String> = db.with_connection(|conn| {
        let mut sql = conn
            .prepare("SELECT DISTINCT Name FROM Configuration")
            .unwrap();
        sql.query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    });
    names.extend(["NeverStored", "", "Show Last Action"].map(String::from));

    let mut disagreements = Vec::new();
    for name in &names {
        let wanted = table_value(&db, name);
        let got = db.get_configuration_by_name(name);
        let agrees = got.value == wanted.clone().unwrap_or_default()
            && if wanted.is_some() {
                got.name == *name
            } else {
                got.name.is_empty()
            };
        if !agrees {
            disagreements.push(format!(
                "disagrees on '{name}': table '{}', cache '{}'",
                wanted.unwrap_or_default(),
                got.value
            ));
        }
    }
    assert!(
        disagreements.is_empty(),
        "the cache agrees with the table on all {} names: {disagreements:?}",
        names.len()
    );
}

#[test]
fn devices_and_formats() {
    let db = setup();
    exec(&db, "CREATE TABLE Device (Id INTEGER PRIMARY KEY, Name TEXT, Address TEXT, Port INTEGER, Username TEXT, Password TEXT, Description TEXT, Version TEXT, Shadow TEXT, Channels INTEGER, ChannelFormats TEXT, PreviewChannel INTEGER, LockedChannel INTEGER, TemplatePath TEXT, MediaPath TEXT, ServerPath TEXT)");
    exec(&db, "CREATE TABLE Format (Id INTEGER PRIMARY KEY, Name TEXT, Width INTEGER, Height INTEGER, FramesPerSecond TEXT)");
    exec(&db, "INSERT INTO Format (Name, Width, Height, FramesPerSecond) VALUES ('1080i5000', 1920, 1080, '25'), ('1080p5000', 1920, 1080, '50')");
    exec(&db, "INSERT INTO Device (Name, Address, Port, Username, Password, Description, Version, Shadow, Channels, ChannelFormats, PreviewChannel, LockedChannel, TemplatePath, MediaPath, ServerPath) VALUES ('Server A', '10.0.0.1', 5250, '', '', '', '2.3', 'No', 2, '1080i5000,1080p5000', 0, 0, '', '', '')");

    let table_formats = |name: &str| -> String {
        db.with_connection(|conn| {
            conn.query_row(
                "SELECT ChannelFormats FROM Device WHERE Name = ?1",
                [name],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .unwrap()
            .unwrap_or_default()
        })
    };

    assert_eq!(
        db.get_device_by_name("Server A").channel_formats,
        "1080i5000,1080p5000",
        "a device reads back"
    );
    assert_eq!(
        db.get_device_by_name("Server A").channel_formats,
        "1080i5000,1080p5000",
        "and again from memory, the same"
    );
    assert_eq!(
        db.get_format("1080p5000").frames_per_second,
        "50",
        "a format reads back"
    );
    assert_eq!(
        db.get_format("1080p5000").frames_per_second,
        "50",
        "and again from memory, the same"
    );
    assert!(
        db.get_format("nonsense").frames_per_second.is_empty(),
        "an unknown format is empty, as the query returned"
    );

    db.update_device_channel_formats(&device(
        0,
        "Server A",
        "10.0.0.1",
        "2.3",
        2,
        "1080p5000,1080p5000",
    ));
    assert_eq!(
        table_formats("Server A"),
        "1080p5000,1080p5000",
        "the channel formats changed in the table"
    );
    assert_eq!(
        db.get_device_by_name("Server A").channel_formats,
        "1080p5000,1080p5000",
        "and the device read after it has them - the cached copy was let go"
    );

    let id_a = db.get_device_by_name("Server A").id;
    db.update_device(&device(
        id_a,
        "Server B",
        "10.0.0.1",
        "2.3",
        2,
        "1080p5000,1080p5000",
    ));
    assert_eq!(
        db.get_device_by_name("Server A").id,
        0,
        "a renamed device is no longer found by its old name"
    );
    assert_eq!(
        db.get_device_by_name("Server B").id,
        id_a,
        "and is found by its new one"
    );

    assert_eq!(
        db.get_device_by_name("Server C").id,
        0,
        "a device not yet added is empty"
    );
    db.insert_device(&device(0, "Server C", "10.0.0.2", "", 1, "1080i5000"))
        .unwrap();
    assert!(
        db.get_device_by_name("Server C").id > 0,
        "and found as soon as it is added, though its absence was remembered"
    );

    db.update_device_version(&device(0, "", "10.0.0.2", "2.4", 0, ""));
    assert_eq!(
        db.get_device_by_name("Server C").version,
        "2.4",
        "a version written by address is seen by name"
    );

    db.update_device_channels(&device(0, "", "10.0.0.2", "", 4, ""));
    assert_eq!(
        db.get_device_by_name("Server C").channels,
        4,
        "a channel count written by address is seen by name"
    );

    exec(
        &db,
        "CREATE TABLE Thumbnail (Id INTEGER PRIMARY KEY, Data TEXT, Timestamp TEXT, Size TEXT)",
    );
    exec(&db, "CREATE TABLE Library (Id INTEGER PRIMARY KEY, Name TEXT, DeviceId INTEGER, TypeId INTEGER, ThumbnailId INTEGER, Timecode TEXT, Size INTEGER DEFAULT -1, Timestamp TEXT)");
    db.delete_device(db.get_device_by_name("Server C").id);
    assert_eq!(
        db.get_device_by_name("Server C").id,
        0,
        "a deleted device is gone"
    );
}

/// The window reads the channel frame rates again only when this moves, so
/// it must move with every device write: a server's INFO reply stores its
/// channel formats long after Settings closed.
#[test]
fn every_device_write_moves_the_devices_revision() {
    let path = std::env::temp_dir().join(format!("devices-revision-{}.s3db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let db = Database::open(&path).unwrap();
    db.initialize().unwrap();
    let mut seen = db.devices_revision();
    let mut moved = |db: &Database, what: &str| {
        let now = db.devices_revision();
        assert_ne!(now, seen, "{what} did not move the revision");
        seen = now;
    };
    db.insert_device(&device(0, "A", "127.0.0.2", "", 2, "1080i5000,720p5000"))
        .unwrap();
    moved(&db, "insert_device");
    let stored = db.get_device_by_name("A");
    db.update_device_channel_formats(&device(0, "A", "127.0.0.2", "", 2, "1080p5000,720p5000"));
    moved(&db, "update_device_channel_formats");
    db.update_device_channels(&device(0, "A", "127.0.0.2", "", 3, ""));
    moved(&db, "update_device_channels");
    db.update_device_version(&device(0, "A", "127.0.0.2", "2.4.3", 3, ""));
    moved(&db, "update_device_version");
    db.update_device(&device(stored.id, "A", "127.0.0.3", "2.4.3", 3, ""));
    moved(&db, "update_device");
    let reads = db.devices_revision();
    let _ = db.get_devices();
    let _ = db.get_device_by_name("A");
    assert_eq!(db.devices_revision(), reads, "a read moved the revision");
    db.delete_device(stored.id);
    moved(&db, "delete_device");
    drop(db);
    let _ = std::fs::remove_file(&path);
}
