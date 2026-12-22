//! What the Server Status panel hears from the running client
//! (`ServerStatusPanelWidget`'s connections in the original):
//!
//! - each server's signals: `connectionStateChanged` (the media light goes out
//!   with the connection), the four listings (`mediaChanged`, `templateChanged`,
//!   `dataChanged`, `thumbnailChanged`, each clearing a standing refusal of the
//!   same command) and `commandFailed` (a refusal that stands until then);
//! - `DeviceManager::deviceRemoved` (a removed server takes its refusals with it).
//!
//! It also does `recheckStandingFailures`' asking ([`refresh_listing`]). The
//! release check and process control behind the server menu are the Help and
//! Tools menus' (`ShellHost`'s other Server Status methods).
//!
//! The feed is pumped once a frame on the window's thread, after
//! [`Services::pump`](crate::services::Services::pump) and before the panel is
//! drawn.

// Item 321: a new variant of an event or effect enum must be handled or
// named as ignored here, never fall into a `_` arm.
#![deny(clippy::wildcard_enum_match_arm)]

use std::sync::{Arc, Mutex};

use caspar_core::interfaces::{DeviceEvent, SharedDevice};
use caspar_core::{DeviceManager, DeviceManagerEvent, Subscription};
use caspar_panel_status::server_status::ServerStatusModel;

/// A server's signals, subscribed to as the server was added.
struct Heard {
    device: SharedDevice,
    signals: Subscription<DeviceEvent>,
}

/// Servers added since the last pump, not yet matched to their names.
type Added = Arc<Mutex<Vec<Heard>>>;

/// The panel's side of the core: see the module docs.
pub struct ServerStatusFeed {
    added: Added,
    /// (server name, its signals), in the order the servers were added.
    heard: Vec<(String, Heard)>,
    manager: Subscription<DeviceManagerEvent>,
}

impl ServerStatusFeed {
    /// Listens from now on: call it before the device manager is initialized,
    /// as the original builds the panel before any server connects, so no
    /// server's first signals are missed.
    pub fn new(devices: &DeviceManager) -> Self {
        let added: Added = Arc::default();
        let hook = added.clone();
        devices.on_device_added(move |device| {
            let heard = Heard {
                device: device.clone(),
                signals: device.subscribe(),
            };
            hook.lock().unwrap_or_else(|e| e.into_inner()).push(heard);
        });
        Self {
            added,
            heard: Vec::new(),
            manager: devices.subscribe(),
        }
    }

    /// Hands what the servers said since the last frame to the panel.
    pub fn pump(&mut self, devices: &DeviceManager, model: &mut ServerStatusModel, now: i64) {
        let mut removed = false;
        for event in self.manager.drain() {
            if matches!(event, DeviceManagerEvent::DeviceRemoved) {
                removed = true;
            }
        }

        let names: Vec<String> = devices
            .device_models()
            .into_iter()
            .map(|m| m.name)
            .collect();
        let current = |name: &str| devices.device_by_name(name);

        // `serverNameOf`: the configured server whose device this is.
        let added: Vec<Heard> =
            std::mem::take(&mut *self.added.lock().unwrap_or_else(|e| e.into_inner()));
        for heard in added {
            let name = names
                .iter()
                .find(|n| current(n).is_some_and(|d| Arc::ptr_eq(&d, &heard.device)));
            if let Some(name) = name {
                self.heard.retain(|(n, _)| n != name);
                self.heard.push((name.clone(), heard));
            }
        }
        // A server Settings dropped or replaced: its signals go too.
        self.heard
            .retain(|(name, heard)| current(name).is_some_and(|d| Arc::ptr_eq(&d, &heard.device)));

        if removed {
            model.servers_changed(&names, now);
        }

        for (name, heard) in &mut self.heard {
            for event in heard.signals.drain() {
                apply(model, name, &event, now);
            }
        }
    }
}

/// One server signal, as the panel's slots take it.
pub fn apply(model: &mut ServerStatusModel, server: &str, event: &DeviceEvent, now: i64) {
    match event {
        DeviceEvent::ConnectionStateChanged { connected } => {
            model.connection_changed(server, *connected)
        }
        DeviceEvent::MediaChanged(_) => model.listing_succeeded(server, "CLS", now),
        DeviceEvent::TemplateChanged(_) => model.listing_succeeded(server, "TLS", now),
        DeviceEvent::DataChanged(_) => model.listing_succeeded(server, "DATA LIST", now),
        DeviceEvent::ThumbnailChanged(_) => model.listing_succeeded(server, "THUMBNAIL LIST", now),
        DeviceEvent::CommandFailed { code, line } => model.command_failed(server, *code, line, now),
        // Ignored: Server Status shows connection, listings and failures.
        DeviceEvent::InfoChanged(_)
        | DeviceEvent::InfoSystemChanged(_)
        | DeviceEvent::VersionChanged(_)
        | DeviceEvent::ResponseChanged(_)
        | DeviceEvent::ThumbnailRetrieveChanged(_)
        | DeviceEvent::Received(_) => {}
    }
}

/// `recheckStandingFailures`: ask a connected server for a listing again.
pub fn refresh_listing(devices: &DeviceManager, server: &str, command: &str) {
    let Some(device) = devices.device_by_name(server) else {
        return;
    };
    if !device.is_connected() {
        return;
    }
    match command {
        "CLS" => device.refresh_media(),
        "TLS" => device.refresh_template(),
        "DATA LIST" => device.refresh_data(),
        "THUMBNAIL LIST" => device.refresh_thumbnail(),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use caspar_core::interfaces::{CasparDevice, Store};
    use caspar_core::Bus;
    use caspar_db::DeviceModel;
    use caspar_panel_status::server_status::ServerStatusSettings;

    struct Fake {
        signals: Bus<DeviceEvent>,
        connected: bool,
        asked: Arc<Mutex<Vec<&'static str>>>,
    }

    impl CasparDevice for Fake {
        fn address(&self) -> String {
            "127.0.0.1".into()
        }
        fn port(&self) -> i32 {
            5250
        }
        fn is_connected(&self) -> bool {
            self.connected
        }
        fn connect_device(&self) {}
        fn disconnect_device(&self) {}
        fn refresh_server_version(&self) {}
        fn refresh_channels(&self) {}
        fn refresh_media(&self) {
            self.asked.lock().unwrap().push("CLS");
        }
        fn refresh_template(&self) {
            self.asked.lock().unwrap().push("TLS");
        }
        fn refresh_data(&self) {
            self.asked.lock().unwrap().push("DATA LIST");
        }
        fn refresh_thumbnail(&self) {
            self.asked.lock().unwrap().push("THUMBNAIL LIST");
        }
        fn retrieve_thumbnail(&self, _: &str) {}
        fn set_disable_commands(&self, _: bool) {}
        fn write(&self, _: &str) {}
        fn subscribe(&self) -> Subscription<DeviceEvent> {
            self.signals.subscribe()
        }
    }

    struct Rig {
        database: Arc<caspar_db::Database>,
        devices: DeviceManager,
        made: Arc<Mutex<Vec<Arc<Fake>>>>,
        asked: Arc<Mutex<Vec<&'static str>>>,
    }

    fn device(name: &str) -> DeviceModel {
        // The device manager tells servers apart by address.
        let address = format!("10.0.0.{}", name.bytes().next().unwrap_or(0));
        DeviceModel::new(0, name, address, 5250, "", "", "", "", "No", 2, "", 0, 0)
    }

    fn rig(servers: &[&str]) -> Rig {
        let database = Arc::new(
            caspar_core::client::open_database(&caspar_core::client::DatabaseSource::Memory)
                .unwrap(),
        );
        // A new database on Windows starts with the server "Localhost".
        for seeded in database.get_devices() {
            database.delete_device(seeded.id);
        }
        for name in servers {
            database.insert_device(&device(name)).unwrap();
        }
        let made: Arc<Mutex<Vec<Arc<Fake>>>> = Arc::default();
        let asked: Arc<Mutex<Vec<&'static str>>> = Arc::default();
        let (m, a) = (made.clone(), asked.clone());
        let devices = DeviceManager::new(
            database.clone() as Arc<dyn Store>,
            move |_: &str, _: i32| {
                let fake = Arc::new(Fake {
                    signals: Bus::new(),
                    connected: true,
                    asked: a.clone(),
                });
                m.lock().unwrap().push(fake.clone());
                fake as SharedDevice
            },
        );
        Rig {
            database,
            devices,
            made,
            asked,
        }
    }

    fn model() -> ServerStatusModel {
        ServerStatusModel::new(ServerStatusSettings::default())
    }

    fn fake(rig: &Rig, i: usize) -> Arc<Fake> {
        rig.made.lock().unwrap()[i].clone()
    }

    #[test]
    fn listings_light_media_and_clear_refusals() {
        let rig = rig(&["A", "B"]);
        let mut feed = ServerStatusFeed::new(&rig.devices);
        rig.devices.initialize();
        let mut m = model();

        fake(&rig, 0).signals.publish(DeviceEvent::CommandFailed {
            code: 501,
            line: "501 CLS FAILED".into(),
        });
        fake(&rig, 1)
            .signals
            .publish(DeviceEvent::MediaChanged(Vec::new()));
        feed.pump(&rig.devices, &mut m, 1_000);
        assert!(m.failure_banner(true).is_some(), "A's refusal stands");
        assert!(!m.media_received("A"));
        assert!(m.media_received("B"), "B answered CLS");

        // 30 s later the panel asks A again; A answers this time.
        assert_eq!(
            m.due_rechecks(31_000),
            vec![("A".to_string(), "CLS".to_string())]
        );
        refresh_listing(&rig.devices, "A", "CLS");
        assert_eq!(*rig.asked.lock().unwrap(), vec!["CLS"]);
        fake(&rig, 0)
            .signals
            .publish(DeviceEvent::MediaChanged(Vec::new()));
        feed.pump(&rig.devices, &mut m, 31_500);
        assert!(m.failure_banner(true).is_none());
        assert!(m.media_received("A"));

        // A lost connection loses the media light.
        fake(&rig, 0)
            .signals
            .publish(DeviceEvent::ConnectionStateChanged { connected: false });
        feed.pump(&rig.devices, &mut m, 32_000);
        assert!(!m.media_received("A"));
        assert!(m.media_received("B"));
    }

    #[test]
    fn other_listings_clear_their_own_refusal() {
        let mut m = model();
        apply(
            &mut m,
            "A",
            &DeviceEvent::CommandFailed {
                code: 501,
                line: "501 TLS FAILED".into(),
            },
            0,
        );
        apply(&mut m, "A", &DeviceEvent::DataChanged(Vec::new()), 1);
        assert!(
            m.failure_banner(false).is_some(),
            "DATA LIST does not clear TLS"
        );
        apply(&mut m, "A", &DeviceEvent::TemplateChanged(Vec::new()), 2);
        assert!(m.failure_banner(false).is_none());
        // Below 400 is not a refusal.
        apply(
            &mut m,
            "A",
            &DeviceEvent::CommandFailed {
                code: 202,
                line: "202 PLAY OK".into(),
            },
            3,
        );
        assert!(m.failure_banner(false).is_none());
    }

    #[test]
    fn a_removed_server_takes_its_refusals_and_signals() {
        let rig = rig(&["A", "B"]);
        let mut feed = ServerStatusFeed::new(&rig.devices);
        rig.devices.initialize();
        let mut m = model();
        fake(&rig, 0).signals.publish(DeviceEvent::CommandFailed {
            code: 501,
            line: "501 CLS FAILED".into(),
        });
        feed.pump(&rig.devices, &mut m, 0);
        assert!(m.failure_banner(true).is_some());

        let a = rig.database.get_device_by_name("A");
        rig.database.delete_device(a.id);
        rig.devices.refresh();
        feed.pump(&rig.devices, &mut m, 10);
        assert!(m.failure_banner(true).is_none(), "A went with its refusal");
        assert_eq!(feed.heard.len(), 1);
        assert_eq!(feed.heard[0].0, "B");
    }
}
