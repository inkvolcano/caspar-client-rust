//! `CoreEnv` and `CoreHost`: what the on-air engine reads from the device
//! manager, the database and the event manager, one answer each. The servers
//! are not running; only their models and connection objects matter here.

use std::sync::Arc;

use caspar_core::interfaces::Store;
use caspar_core::{AmcpDevice, DeviceManager, EventManager};
use caspar_db::{ConfigurationModel, DeviceModel, LibraryModel, OscOutputModel};
use caspar_onair::env::Env;
use caspar_onair::{CoreEnv, CoreHost};
use caspar_playout::DeviceTarget;
use caspar_rundown::Host;

fn server(name: &str, address: &str, shadow: &str, preview: i32) -> DeviceModel {
    DeviceModel::new(
        0, name, address, 1, "", "", "", "", shadow, 2, "PAL,NTSC", preview, 0,
    )
}

struct Rig {
    _folder: tempfile::TempDir,
    database: Arc<caspar_db::Database>,
    devices: DeviceManager,
    env: CoreEnv,
    host: CoreHost,
}

fn rig() -> Rig {
    let folder = tempfile::tempdir().unwrap();
    let database =
        Arc::new(caspar_db::Database::open(folder.path().join("Database.s3db")).unwrap());
    database.initialize().unwrap();
    // A new database on Windows starts with the server "Localhost".
    for seeded in database.get_devices() {
        database.delete_device(seeded.id);
    }
    database
        .insert_device(&server("main", "127.0.0.1", "No", 3))
        .unwrap();
    database
        .insert_device(&server("backup", "127.0.0.2", "Yes", 4))
        .unwrap();
    let devices = DeviceManager::new(
        Arc::clone(&database) as Arc<dyn Store>,
        AmcpDevice::factory(),
    );
    devices.initialize();
    let env = CoreEnv::new(Arc::clone(&database), devices.clone());
    let host = CoreHost::new(env.clone(), Arc::new(EventManager::new()));
    Rig {
        _folder: folder,
        database,
        devices,
        env,
        host,
    }
}

fn set(database: &caspar_db::Database, name: &str, value: &str) {
    database.update_configuration(&ConfigurationModel::new(0, name, value));
}

#[tokio::test]
async fn targets_take_the_named_server_and_every_shadow_with_their_preview_channels() {
    let r = rig();
    let targets = r.env.targets("main");
    assert_eq!(targets.primary, Some(DeviceTarget::new("main", false, 3)));
    assert_eq!(targets.shadows, vec![DeviceTarget::new("backup", false, 4)]);
    let targets = r.env.targets("backup");
    assert_eq!(targets.primary, Some(DeviceTarget::new("backup", false, 4)));
    assert_eq!(r.env.targets("nobody").primary, None);
}

#[tokio::test]
async fn gpi_and_osc_outputs_are_read_as_set() {
    let mut r = rig();
    assert!(!r.env.gpi_connected());
    r.env.gpi_connected = Arc::new(|| true);
    assert!(r.env.gpi_connected());

    r.database
        .insert_osc_output(&OscOutputModel::new(0, "lights", "10.0.0.7", 9000, ""));
    let target = r.env.osc_output("lights");
    assert_eq!((target.address.as_str(), target.port), ("10.0.0.7", 9000));
}

#[tokio::test]
async fn host_answers_from_models_locks_library_and_settings() {
    let r = rig();
    let host = &r.host;

    assert_eq!(host.preview_channel("main"), 3);
    assert_eq!(host.preview_channel("backup"), 4);
    assert_eq!(host.preview_channel("nobody"), 0);

    assert!(host.is_caspar_device("main"));
    assert!(!host.is_caspar_device("nobody"));

    assert!(!host.is_channel_locked("main", 2));
    r.devices.toggle_channel_lock("main", 2);
    assert!(host.is_channel_locked("main", 2));
    assert!(!host.is_channel_locked("backup", 2));

    r.database.update_library_media(
        "127.0.0.1",
        &[],
        &[LibraryModel::new(0, "AMB", "AMB", "main", "MOVIE", 0, "")],
    );
    assert!(host.in_library("main", "AMB"));
    assert!(!host.in_library("main", "CG1080I50"));
    assert!(!host.in_library("backup", "AMB"));
    assert!(!host.in_library("nobody", "AMB"));

    set(&r.database, "ShowLastAction", "true");
    assert!(host.show_last_action());
    set(&r.database, "ShowLastAction", "false");
    assert!(!host.show_last_action());

    set(&r.database, "ActiveIndicatorPerChannel", "false");
    assert!(!host.active_indicator_per_channel());
    set(&r.database, "ActiveIndicatorPerChannel", "true");
    assert!(host.active_indicator_per_channel());

    assert!(!host.autostep_mode());
    host.events.set_autostep_mode(true);
    assert!(host.autostep_mode());
}

#[tokio::test]
async fn time_of_day_is_milliseconds_since_local_midnight() {
    use chrono::Timelike;
    let r = rig();
    let before = chrono::Local::now().num_seconds_from_midnight() as i64 * 1000;
    let got = r.host.time_of_day_ms() as i64;
    let after = chrono::Local::now().num_seconds_from_midnight() as i64 * 1000 + 999;
    // Across midnight the second reading wraps; skip that one-second window.
    if after >= before {
        assert!(
            (before..=after).contains(&got),
            "{before} <= {got} <= {after}"
        );
    }
}

/// Seek counts frames of the channel's format. The Format table has the
/// frame rate for most formats but the field rate, 59.94, for 1080i5994;
/// `seek_fps` reads 30000/1001 there and leaves the delays' `channel_fps`
/// as the C++ has it.
#[tokio::test]
async fn seek_fps_is_the_frame_rate_of_each_channel_format() {
    let r = rig();
    r.database
        .insert_device(&DeviceModel::new(
            0,
            "ntsc",
            "127.0.0.3",
            1,
            "",
            "",
            "",
            "",
            "No",
            3,
            "1080i5994,1080i5000,720p5994",
            0,
            0,
        ))
        .unwrap();
    assert_eq!(r.env.channel_fps("ntsc"), Some(vec![59.94, 25.0, 59.94]));
    assert_eq!(
        r.env.seek_fps("ntsc"),
        Some(vec![30_000.0 / 1_001.0, 25.0, 59.94])
    );
    assert_eq!(r.env.seek_fps(""), None);
}
