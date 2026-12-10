//! `DeviceManager` following Settings' list of servers. The original has no
//! suite for this; each test states a behaviour read from
//! `src/Core/DeviceManager.cpp`.

mod common;

use std::sync::{Arc, Mutex};

use caspar_core::device_manager::DeviceManagerEvent;
use common::{server, Rig};

fn kinds(events: Vec<DeviceManagerEvent>) -> Vec<String> {
    events.iter().map(|event| format!("{event:?}")).collect()
}

#[test]
fn initialize_adds_and_connects_every_listed_server() {
    let rig = Rig::new();
    rig.database
        .set_devices(vec![server("B", "10.0.0.2"), server("A", "10.0.0.1")]);
    let mut spy = rig.devices.subscribe();

    rig.devices.initialize();

    assert_eq!(rig.devices.device_count(), 2);
    assert_eq!(
        kinds(spy.drain()),
        vec!["DeviceAdded(10.0.0.2:5250)", "DeviceAdded(10.0.0.1:5250)"]
    );
    assert_eq!(rig.device(0).take_calls(), vec!["connect"]);
    assert_eq!(rig.device(1).take_calls(), vec!["connect"]);

    // Listed by name, whatever order Settings gave them in.
    let names: Vec<String> = rig
        .devices
        .device_models()
        .into_iter()
        .map(|m| m.name)
        .collect();
    assert_eq!(names, vec!["A", "B"]);
}

#[test]
fn a_server_is_heard_of_before_it_is_told_to_connect() {
    let rig = Rig::new();
    rig.database.set_devices(vec![server("A", "10.0.0.1")]);

    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let hook_seen = Arc::clone(&seen);
    let made = Arc::clone(&rig.made);
    rig.devices.on_device_added(move |device| {
        // Not told to connect yet.
        let calls = made.lock().unwrap()[0].calls.lock().unwrap().clone();
        hook_seen
            .lock()
            .unwrap()
            .push(format!("{} calls={calls:?}", device.address()));
    });

    rig.devices.initialize();

    assert_eq!(*seen.lock().unwrap(), vec!["10.0.0.1 calls=[]"]);
    assert_eq!(rig.device(0).take_calls(), vec!["connect"]);
}

#[test]
fn lookups_by_name_and_address() {
    let rig = Rig::new();
    rig.database
        .set_devices(vec![server("A", "10.0.0.1"), server("B", "10.0.0.2")]);
    rig.devices.initialize();

    assert_eq!(
        rig.devices.device_model_by_name("B").unwrap().address,
        "10.0.0.2"
    );
    assert_eq!(
        rig.devices
            .device_model_by_address("10.0.0.1")
            .unwrap()
            .name,
        "A"
    );
    assert!(rig.devices.device_model_by_name("C").is_none());
    assert!(rig.devices.device_model_by_address("10.0.0.9").is_none());
    assert_eq!(
        rig.devices.device_by_name("A").unwrap().address(),
        "10.0.0.1"
    );
    assert!(rig.devices.device_by_name("C").is_none());
    // Names are matched exactly.
    assert!(rig.devices.device_model_by_name("a").is_none());
}

#[test]
fn two_names_at_one_address_resolve_to_the_first_by_name() {
    let rig = Rig::new();
    rig.database
        .set_devices(vec![server("Zed", "10.0.0.1"), server("Abe", "10.0.0.1")]);
    rig.devices.initialize();
    assert_eq!(
        rig.devices
            .device_model_by_address("10.0.0.1")
            .unwrap()
            .name,
        "Abe"
    );
}

#[test]
fn uninitialize_disconnects_but_keeps_the_servers() {
    let rig = Rig::new();
    rig.database.set_devices(vec![server("A", "10.0.0.1")]);
    rig.devices.initialize();
    rig.device(0).take_calls();

    rig.devices.uninitialize();
    assert_eq!(rig.device(0).take_calls(), vec!["disconnect"]);
    assert_eq!(rig.devices.device_count(), 1);
}

#[test]
fn refresh_with_nothing_changed_does_nothing() {
    let rig = Rig::new();
    rig.database.set_devices(vec![server("A", "10.0.0.1")]);
    rig.devices.initialize();
    rig.device(0).take_calls();
    let mut spy = rig.devices.subscribe();

    rig.devices.refresh();

    assert!(spy.drain().is_empty());
    assert!(rig.device(0).take_calls().is_empty());
    assert_eq!(rig.made_count(), 1);
}

#[test]
fn refresh_drops_a_server_settings_no_longer_lists() {
    let rig = Rig::new();
    rig.database
        .set_devices(vec![server("A", "10.0.0.1"), server("B", "10.0.0.2")]);
    rig.devices.initialize();
    rig.device(0).take_calls();
    let mut spy = rig.devices.subscribe();

    rig.database.set_devices(vec![server("B", "10.0.0.2")]);
    rig.devices.refresh();

    assert_eq!(kinds(spy.drain()), vec!["DeviceRemoved"]);
    assert_eq!(rig.device(0).take_calls(), vec!["disconnect"]);
    assert_eq!(rig.devices.device_count(), 1);
    assert!(rig.devices.device_by_name("A").is_none());
    assert!(rig.devices.device_model_by_name("A").is_none());
    assert!(rig.devices.device_by_name("B").is_some());
}

#[test]
fn refresh_adds_a_server_settings_now_lists() {
    let rig = Rig::new();
    rig.database.set_devices(vec![server("A", "10.0.0.1")]);
    rig.devices.initialize();
    let mut spy = rig.devices.subscribe();

    rig.database
        .set_devices(vec![server("A", "10.0.0.1"), server("B", "10.0.0.2")]);
    rig.devices.refresh();

    assert_eq!(kinds(spy.drain()), vec!["DeviceAdded(10.0.0.2:5250)"]);
    assert_eq!(rig.made_count(), 2);
    assert_eq!(rig.device(1).take_calls(), vec!["connect"]);
}

#[test]
fn a_connected_server_takes_changed_folders_without_reconnecting() {
    let rig = Rig::new();
    rig.database.set_devices(vec![server("A", "10.0.0.1")]);
    rig.devices.initialize();
    rig.device(0).take_calls();
    let mut spy = rig.devices.subscribe();

    rig.database
        .set_devices(vec![server("A", "10.0.0.1").with_paths(
            "/templates",
            "/media",
            "/server",
        )]);
    rig.devices.refresh();

    assert!(spy.drain().is_empty());
    assert!(rig.device(0).take_calls().is_empty());
    assert_eq!(rig.made_count(), 1);
    let model = rig.devices.device_model_by_name("A").unwrap();
    assert_eq!(
        (
            model.template_path.as_str(),
            model.media_path.as_str(),
            model.server_path.as_str()
        ),
        ("/templates", "/media", "/server")
    );
}

#[test]
fn a_server_moved_to_another_address_is_dropped_and_added_again() {
    let rig = Rig::new();
    rig.database.set_devices(vec![server("A", "10.0.0.1")]);
    rig.devices.initialize();
    rig.device(0).take_calls();
    let mut spy = rig.devices.subscribe();

    rig.database.set_devices(vec![server("A", "10.0.0.7")]);
    rig.devices.refresh();

    assert_eq!(
        kinds(spy.drain()),
        vec!["DeviceRemoved", "DeviceAdded(10.0.0.7:5250)"]
    );
    assert_eq!(rig.device(0).take_calls(), vec!["disconnect"]);
    assert_eq!(rig.device(1).take_calls(), vec!["connect"]);
    assert_eq!(
        rig.devices.device_by_name("A").unwrap().address(),
        "10.0.0.7"
    );
}

// The two below are how the original behaves, odd as it is: which server is
// "old" is decided by address alone, and which is "new" by name alone.

// difference: core/devicemanager-refresh-decides-which-server-old
#[test]
fn a_changed_port_alone_is_not_followed() {
    let rig = Rig::new();
    rig.database.set_devices(vec![server("A", "10.0.0.1")]);
    rig.devices.initialize();
    rig.device(0).take_calls();

    let mut moved = server("A", "10.0.0.1");
    moved.port = 5251;
    rig.database.set_devices(vec![moved]);
    rig.devices.refresh();

    // Same address, so not dropped; same name, so not added; another port, so
    // the stored settings are not replaced either.
    assert!(rig.device(0).take_calls().is_empty());
    assert_eq!(rig.made_count(), 1);
    assert_eq!(rig.devices.device_by_name("A").unwrap().port(), 5250);
    assert_eq!(rig.devices.device_model_by_name("A").unwrap().port, 5250);
}

// difference: core/devicemanager-refresh-decides-which-server-old
#[test]
fn a_renamed_server_is_connected_a_second_time_under_the_new_name() {
    let rig = Rig::new();
    rig.database.set_devices(vec![server("Old", "10.0.0.1")]);
    rig.devices.initialize();
    rig.device(0).take_calls();
    let mut spy = rig.devices.subscribe();

    rig.database.set_devices(vec![server("New", "10.0.0.1")]);
    rig.devices.refresh();

    assert_eq!(kinds(spy.drain()), vec!["DeviceAdded(10.0.0.1:5250)"]);
    assert!(rig.device(0).take_calls().is_empty());
    assert_eq!(rig.devices.device_count(), 2);
    assert!(rig.devices.device_by_name("Old").is_some());
    assert!(rig.devices.device_by_name("New").is_some());
}

#[test]
fn a_hook_may_ask_the_manager_about_the_server_it_was_given() {
    let rig = Rig::new();
    rig.database.set_devices(vec![server("A", "10.0.0.1")]);

    let names: Arc<Mutex<Vec<String>>> = Arc::default();
    let hook_names = Arc::clone(&names);
    let devices = rig.devices.clone();
    rig.devices.on_device_added(move |device| {
        let model = devices.device_model_by_address(&device.address()).unwrap();
        hook_names.lock().unwrap().push(model.name);
    });

    rig.devices.initialize();
    assert_eq!(*names.lock().unwrap(), vec!["A"]);
}
