//! Ported from `src/Tests/DeviceModelTest.cpp`.
//!
//! `DeviceModel` is caspar-db's, which this crate re-exports; the suite is
//! listed with the core work item, so it is ported here.

use caspar_core::interfaces::DeviceModel;

#[test]
fn construction_with_defaults() {
    let model = DeviceModel::new(
        1,
        "Server1",
        "192.168.1.1",
        5250,
        "user",
        "pass",
        "desc",
        "2.3",
        "shadow",
        4,
        "PAL,PAL",
        0,
        0,
    );
    assert_eq!(model.id, 1);
    assert_eq!(model.name, "Server1");
    assert_eq!(model.address, "192.168.1.1");
    assert_eq!(model.port, 5250);
    assert_eq!(model.channels, 4);
    assert_eq!(model.template_path, "");
    assert_eq!(model.media_path, "");
}

#[test]
fn construction_with_new_fields() {
    let model = DeviceModel::new(
        2, "Server2", "10.0.0.1", 5250, "", "", "", "", "", 2, "HD", 1, 0,
    )
    .with_paths("/templates", "/media", "");
    assert_eq!(model.template_path, "/templates");
    assert_eq!(model.media_path, "/media");
}

#[test]
fn all_getters() {
    let model = DeviceModel::new(
        3, "name", "addr", 1234, "usr", "pwd", "desc", "ver", "shd", 8, "fmts", 2, 1,
    )
    .with_paths("tpl", "med", "");
    assert_eq!(model.username, "usr");
    assert_eq!(model.password, "pwd");
    assert_eq!(model.description, "desc");
    assert_eq!(model.version, "ver");
    assert_eq!(model.shadow, "shd");
    assert_eq!(model.channel_formats, "fmts");
    assert_eq!(model.preview_channel, 2);
    assert_eq!(model.locked_channel, 1);
}

// Not in the original suite: the third defaulted folder.
#[test]
fn server_path_defaults_to_empty_and_can_be_set() {
    let model = DeviceModel::new(4, "n", "a", 1, "", "", "", "", "", 0, "", 0, 0);
    assert_eq!(model.server_path, "");
    assert_eq!(
        model.with_paths("t", "m", "C:/casparcg").server_path,
        "C:/casparcg"
    );
}
