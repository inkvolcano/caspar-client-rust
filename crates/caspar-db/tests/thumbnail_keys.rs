//! `get_thumbnail_keys_by_device_address` (work item 303): the stored
//! thumbnails of a server without their pictures, for the library's "which
//! thumbnails are new" check. Every row and field of
//! `get_thumbnail_by_device_address` (the ported `getThumbnailByDeviceAddress`,
//! checked by the oracle) except `data`, in the same order.

use caspar_db::{Database, DeviceModel, LibraryModel, ThumbnailModel};

fn server(name: &str, address: &str) -> DeviceModel {
    DeviceModel::new(
        0,
        name,
        address,
        5250,
        "",
        "",
        "",
        "",
        "No",
        1,
        "1080i5000",
        0,
        0,
    )
}

fn clip(name: &str) -> LibraryModel {
    LibraryModel::new(0, name, name, "", "MOVIE", 0, "00:00:01:00")
}

#[test]
fn the_keys_are_the_stored_thumbnails_without_their_pictures() {
    let folder = tempfile::tempdir().unwrap();
    let db = Database::open(folder.path().join("Database.s3db")).unwrap();
    db.initialize().unwrap();
    db.insert_device(&server("A", "10.0.0.1")).unwrap();
    db.insert_device(&server("B", "10.0.0.2")).unwrap();
    db.update_library_media(
        "10.0.0.1",
        &[],
        &[clip("AMB"), clip("CG1080i50"), clip("GO1080p25")],
    );
    db.update_library_media("10.0.0.2", &[], &[clip("AMB")]);
    let picture = "iVBORw0KGgo".repeat(4000);
    for (name, address) in [
        ("AMB", "10.0.0.1"),
        ("GO1080p25", "10.0.0.1"),
        ("AMB", "10.0.0.2"),
    ] {
        db.update_thumbnail(&ThumbnailModel::new(
            0, &picture, "20261210", "256x144", name, address,
        ));
    }

    let full = db.get_thumbnail_by_device_address("10.0.0.1");
    let keys = db.get_thumbnail_keys_by_device_address("10.0.0.1");
    assert_eq!(full.len(), 2);
    assert!(full.iter().all(|t| t.data == picture));
    let without: Vec<ThumbnailModel> = full
        .into_iter()
        .map(|t| ThumbnailModel {
            data: String::new(),
            ..t
        })
        .collect();
    assert_eq!(keys, without);
    assert!(db
        .get_thumbnail_keys_by_device_address("10.0.0.9")
        .is_empty());
}
