//! The rundown's own triggers that run without the operator: watch folders
//! here; time triggers and GPI already reach the playout through the Ops
//! host's queue and `ShellGpi::deliver`.
//!
//! [`WatchFolderPoller`] is the shell side of `WatchFolders` (build 317):
//!
//! - a timer started with the window asks every connected server a watch
//!   names for its media (`CLS`) each `WatchFolderSeconds` (2..=3600, else
//!   15), the interval read again after every poll as `QTimer::setInterval`
//!   does in the original;
//! - the first poll of a server subscribes to its listings for good
//!   (`Qt::UniqueConnection`), so any listing from it, also a Library refresh,
//!   is looked at;
//! - a listing is applied a frame after it arrived (the original's
//!   `QTimer::singleShot(0)`), after the Library has taken it in;
//! - the Inspector switching a group's watch on polls at once, without
//!   restarting the timer.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use caspar_common::watch_folder_rules::Media;
use caspar_core::deps::{DeviceEvent, SharedDevice};
use caspar_core::Subscription;
use caspar_ops::deps::{ConfigStore, Devices, OpsEvent, Rundown as OpsRundown};
use caspar_ops::watch_folders::{interval_seconds, WatchFolders};

use super::ops::ShellDevices;

/// The servers as the poller asks them: caspar-ops' view, plus the
/// connection itself to ask for media and hear listings from.
pub trait WatchServers: Devices {
    /// `DeviceManager::getDeviceByName`.
    fn device(&self, server: &str) -> Option<SharedDevice>;
}

impl WatchServers for ShellDevices<'_> {
    fn device(&self, server: &str) -> Option<SharedDevice> {
        self.0?.core.devices.device_by_name(server)
    }
}

/// A server the poller listens to.
struct Listening {
    device: SharedDevice,
    listings: Subscription<DeviceEvent>,
}

/// Watch folders, polled from the window. See the module notes.
pub struct WatchFolderPoller {
    folders: WatchFolders,
    /// What [`Self::now_ms`] counts from.
    epoch: Instant,
    /// When the timer fires next; `None` until the first frame starts it.
    next_poll_ms: Option<i64>,
    listening: BTreeMap<String, Listening>,
    /// Listings heard this frame, applied on the next one.
    arrived: Vec<(String, Vec<Media>)>,
}

impl Default for WatchFolderPoller {
    fn default() -> Self {
        Self::new()
    }
}

impl WatchFolderPoller {
    /// A poller whose timer starts on its first frame.
    pub fn new() -> Self {
        WatchFolderPoller {
            folders: WatchFolders::new(),
            epoch: Instant::now(),
            next_poll_ms: None,
            listening: BTreeMap::new(),
            arrived: Vec::new(),
        }
    }

    /// Milliseconds on the poller's own monotonic clock.
    pub fn now_ms(&self) -> i64 {
        i64::try_from(self.epoch.elapsed().as_millis()).unwrap_or(i64::MAX)
    }

    /// When the poller wants the next frame, on [`Self::now_ms`]'s clock:
    /// at once while a listing waits to be applied, else at the next poll.
    pub fn next_due(&self, now_ms: i64) -> Option<i64> {
        if !self.arrived.is_empty() {
            return Some(now_ms);
        }
        self.next_poll_ms
    }

    /// One frame. `poll_now` is the Inspector's request (a watch was
    /// switched on). New items, status lines and missing-media sweeps go
    /// through `rundowns` and `events`.
    pub fn frame(
        &mut self,
        now_ms: i64,
        config: &dyn ConfigStore,
        poll_now: bool,
        rundowns: &mut [&mut dyn OpsRundown],
        servers: &dyn WatchServers,
        events: &mut Vec<OpsEvent>,
    ) {
        // `singleShot(0)`: what arrived last frame, now that the Library has
        // had it.
        for (server, media) in std::mem::take(&mut self.arrived) {
            self.folders.apply(&media, &server, rundowns, events);
        }
        self.hear(servers);

        match self.next_poll_ms {
            // `WatchFolders::setArea`: the timer starts with the window.
            None => {
                self.next_poll_ms = Some(now_ms + interval_ms(config));
            }
            Some(due) if now_ms >= due => {
                self.poll(rundowns, servers);
                self.next_poll_ms = Some(now_ms + interval_ms(config));
            }
            Some(_) => {}
        }
        if poll_now {
            self.poll(rundowns, servers);
        }
    }

    /// `WatchFolders::poll`: `CLS` to every connected server a watch names,
    /// listening to its listings from then on.
    fn poll(&mut self, rundowns: &[&mut dyn OpsRundown], servers: &dyn WatchServers) {
        for server in WatchFolders::servers_to_poll(rundowns, servers) {
            let Some(device) = servers.device(&server) else {
                continue;
            };
            let same = self
                .listening
                .get(&server)
                .is_some_and(|l| Arc::ptr_eq(&l.device, &device));
            if !same {
                let listings = device.subscribe();
                self.listening
                    .insert(server.clone(), Listening { device, listings });
            }
            if let Some(l) = self.listening.get(&server) {
                l.device.refresh_media();
            }
        }
    }

    /// `WatchFolders::mediaArrived`: listings from the servers listened to.
    /// A server whose connection was replaced since (edited in Settings) is
    /// heard again on its next poll.
    fn hear(&mut self, servers: &dyn WatchServers) {
        let mut replaced = Vec::new();
        for (server, l) in &mut self.listening {
            for event in l.listings.drain() {
                if let DeviceEvent::MediaChanged(items) = event {
                    let media = items
                        .into_iter()
                        .map(|m| Media {
                            name: m.name,
                            kind: m.kind,
                            timecode: m.timecode,
                        })
                        .collect();
                    self.arrived.push((server.clone(), media));
                }
            }
            let current = servers.device(server);
            if !current.is_some_and(|d| Arc::ptr_eq(&d, &l.device)) {
                replaced.push(server.clone());
            }
        }
        for server in replaced {
            self.listening.remove(&server);
        }
    }
}

fn interval_ms(config: &dyn ConfigStore) -> i64 {
    i64::from(interval_seconds(config)) * 1000
}

#[cfg(test)]
mod tests {
    use super::*;
    use caspar_core::deps::{CasparDevice, CasparMedia};
    use caspar_core::Bus;
    use caspar_ops::deps::{
        status, CommandKind, DeviceInfo, GroupData, ItemData, ItemId, MemoryConfig, WatchSettings,
    };
    use caspar_ops::mock::{MockDevices, MockRundown};
    use std::sync::Mutex;

    #[derive(Default)]
    struct Fake {
        signals: Bus<DeviceEvent>,
        cls: Mutex<u32>,
    }

    impl CasparDevice for Fake {
        fn address(&self) -> String {
            "10.0.0.5".into()
        }
        fn port(&self) -> i32 {
            5250
        }
        fn is_connected(&self) -> bool {
            true
        }
        fn connect_device(&self) {}
        fn disconnect_device(&self) {}
        fn refresh_server_version(&self) {}
        fn refresh_channels(&self) {}
        fn refresh_media(&self) {
            *self.cls.lock().unwrap() += 1;
        }
        fn refresh_template(&self) {}
        fn refresh_data(&self) {}
        fn refresh_thumbnail(&self) {}
        fn retrieve_thumbnail(&self, _: &str) {}
        fn set_disable_commands(&self, _: bool) {}
        fn write(&self, _: &str) {}
        fn subscribe(&self) -> Subscription<DeviceEvent> {
            self.signals.subscribe()
        }
    }

    impl Fake {
        fn cls(&self) -> u32 {
            *self.cls.lock().unwrap()
        }
        fn list(&self, names: &[&str]) {
            self.signals.publish(DeviceEvent::MediaChanged(
                names
                    .iter()
                    .map(|n| CasparMedia {
                        name: n.to_string(),
                        kind: "MOVIE".into(),
                        timecode: "00:00:10:00".into(),
                        size: -1,
                        timestamp: String::new(),
                    })
                    .collect(),
            ));
        }
    }

    struct Servers {
        devices: MockDevices,
        main: Arc<Fake>,
    }

    impl Devices for Servers {
        fn models(&self) -> Vec<DeviceInfo> {
            self.devices.models()
        }
        fn model(&self, name: &str) -> Option<DeviceInfo> {
            self.devices.model(name)
        }
        fn is_connected(&self, name: &str) -> bool {
            self.devices.is_connected(name)
        }
        fn is_channel_locked(&self, name: &str, channel: i32) -> bool {
            self.devices.is_channel_locked(name, channel)
        }
        fn library_names(&self, address: &str) -> Vec<String> {
            self.devices.library_names(address)
        }
    }

    impl WatchServers for Servers {
        fn device(&self, server: &str) -> Option<SharedDevice> {
            (server == "Main").then(|| self.main.clone() as SharedDevice)
        }
    }

    fn servers(connected: bool) -> Servers {
        let mut devices = MockDevices::default();
        devices.devices.push(DeviceInfo {
            name: "Main".into(),
            address: "10.0.0.5".into(),
            ..Default::default()
        });
        if connected {
            devices.connected.insert("Main".into());
        }
        Servers {
            devices,
            main: Arc::new(Fake::default()),
        }
    }

    fn watched(enabled: bool) -> (MockRundown, ItemId) {
        let mut r = MockRundown::new("/s.xml");
        let g = r.add(
            None,
            ItemData {
                kind: CommandKind::Group,
                item_type: "GROUP".into(),
                label: "Incoming".into(),
                group: Some(GroupData {
                    watch: WatchSettings {
                        enabled,
                        server: "Main".into(),
                        folder: "incoming".into(),
                        channel: 1,
                        layer: 10,
                        seen: Vec::new(),
                    },
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        (r, g)
    }

    fn names(r: &MockRundown, g: ItemId) -> Vec<String> {
        r.children(Some(g))
            .iter()
            .map(|c| r.item(*c).unwrap().name.clone())
            .collect()
    }

    #[test]
    fn polls_on_the_interval_and_applies_a_listing_a_frame_later() {
        let (mut r, g) = watched(true);
        let s = servers(true);
        let mut config = MemoryConfig::default();
        config.set("WatchFolderSeconds", "2");
        let mut p = WatchFolderPoller::new();
        let mut ev = Vec::new();

        // The first frame starts the timer; nothing is asked yet.
        p.frame(0, &config, false, &mut [&mut r], &s, &mut ev);
        assert_eq!(s.main.cls(), 0);
        assert_eq!(p.next_due(0), Some(2000));
        p.frame(1999, &config, false, &mut [&mut r], &s, &mut ev);
        assert_eq!(s.main.cls(), 0);
        p.frame(2000, &config, false, &mut [&mut r], &s, &mut ev);
        assert_eq!(s.main.cls(), 1, "CLS on the interval");

        // The listing is heard on the next frame and applied on the one after.
        s.main.list(&["INCOMING/CLIP", "OTHER/X"]);
        p.frame(2010, &config, false, &mut [&mut r], &s, &mut ev);
        assert!(names(&r, g).is_empty(), "deferred a turn");
        assert_eq!(p.next_due(2010), Some(2010));
        p.frame(2020, &config, false, &mut [&mut r], &s, &mut ev);
        assert_eq!(names(&r, g), ["INCOMING/CLIP"]);
        assert_eq!(
            ev,
            [status(
                "Watch folder INCOMING: 1 new item in Incoming",
                5000
            )]
        );

        // A changed interval takes over after the next poll.
        config.set("WatchFolderSeconds", "60");
        p.frame(4000, &config, false, &mut [&mut r], &s, &mut ev);
        assert_eq!(s.main.cls(), 2);
        p.frame(6000, &config, false, &mut [&mut r], &s, &mut ev);
        assert_eq!(s.main.cls(), 2);
        assert_eq!(p.next_due(6000), Some(64000));
    }

    #[test]
    fn any_listing_is_looked_at_once_subscribed_and_the_inspector_polls_at_once() {
        let (mut r, g) = watched(true);
        let s = servers(true);
        let config = MemoryConfig::default();
        let mut p = WatchFolderPoller::new();
        let mut ev = Vec::new();

        // Before the first poll, a Library refresh's listing is not heard.
        p.frame(0, &config, false, &mut [&mut r], &s, &mut ev);
        s.main.list(&["INCOMING/EARLY"]);
        p.frame(10, &config, false, &mut [&mut r], &s, &mut ev);
        p.frame(20, &config, false, &mut [&mut r], &s, &mut ev);
        assert!(names(&r, g).is_empty());

        // The Inspector's request polls now and leaves the timer alone.
        p.frame(30, &config, true, &mut [&mut r], &s, &mut ev);
        assert_eq!(s.main.cls(), 1);
        assert_eq!(p.next_due(30), Some(15000));

        // From then on any listing from the server counts.
        s.main.list(&["INCOMING/LATE"]);
        p.frame(40, &config, false, &mut [&mut r], &s, &mut ev);
        p.frame(50, &config, false, &mut [&mut r], &s, &mut ev);
        assert_eq!(names(&r, g), ["INCOMING/LATE"]);
    }

    #[test]
    fn servers_not_connected_or_not_watched_are_not_asked() {
        let (mut off, _) = watched(false);
        let s = servers(true);
        let config = MemoryConfig::default();
        let mut p = WatchFolderPoller::new();
        let mut ev = Vec::new();
        p.frame(0, &config, true, &mut [&mut off], &s, &mut ev);
        assert_eq!(s.main.cls(), 0, "no watch switched on");

        let (mut on, _) = watched(true);
        let down = servers(false);
        p.frame(10, &config, true, &mut [&mut on], &down, &mut ev);
        assert_eq!(down.main.cls(), 0, "not connected");
    }

    #[test]
    fn new_files_land_in_the_window_rundown_without_an_undo_step() {
        use crate::host::ops::{item_data, Extras, ShellRundown};
        use crate::rundown_vm::CoreRundownVm;

        let mut vm = CoreRundownVm::demo();
        let group = vm.rundown().tree().top_level()[1];
        let before = vm.rundown().tree().children(Some(group)).len();
        let steps = vm.rundown().undo_stack().count();
        let mut extras = Extras::new();
        let mut data = item_data(&vm, &extras, group);
        data.group.as_mut().unwrap().watch = WatchSettings {
            enabled: true,
            server: "Main".into(),
            folder: "incoming".into(),
            channel: 2,
            layer: 20,
            seen: Vec::new(),
        };
        extras.insert(group.raw(), data);

        let s = servers(true);
        let config = MemoryConfig::default();
        let mut p = WatchFolderPoller::new();
        let mut playout = Vec::new();
        let mut ev = Vec::new();
        let mut frame = |p: &mut WatchFolderPoller, now: i64, poll: bool, extras: &mut Extras| {
            let mut r = ShellRundown::new(&mut vm, extras, &mut playout);
            p.frame(now, &config, poll, &mut [&mut r], &s, &mut ev);
        };
        frame(&mut p, 0, true, &mut extras);
        assert_eq!(s.main.cls(), 1);
        s.main.list(&["INCOMING/NEWS"]);
        frame(&mut p, 10, false, &mut extras);
        frame(&mut p, 20, false, &mut extras);

        let children = vm.rundown().tree().children(Some(group)).to_vec();
        assert_eq!(children.len(), before + 1);
        let added = &vm.rundown().tree().node(*children.last().unwrap()).item;
        assert_eq!(
            (
                added.name.as_str(),
                added.device_name.as_str(),
                added.type_name.as_str()
            ),
            ("INCOMING/NEWS", "Main", "MOVIE")
        );
        assert_eq!((added.command.channel, added.command.videolayer), (2, 20));
        assert_eq!(vm.rundown().undo_stack().count(), steps);
        assert_eq!(
            extras[&group.raw()].group.as_ref().unwrap().watch.seen,
            ["INCOMING/NEWS"],
            "what the group has had is kept with it"
        );
    }
}
