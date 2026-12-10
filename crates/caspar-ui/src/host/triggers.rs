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

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Instant;

use caspar_common::watch_folder_rules::Media;
use caspar_core::interfaces::{DeviceEvent, SharedDevice};
use caspar_core::Subscription;
use caspar_ops::host::{ConfigStore, Devices, OpsEvent, Rundown as OpsRundown};
use caspar_ops::watch_folders::{interval_seconds, WatchFolders};

use caspar_rundown_tabs::TabId;

use super::ops::{ShellDevices, ShellRundown};
use crate::rundown_vm::CoreRundownVm;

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
    /// Per tab for [`Self::frame_tabs`]: each tab numbers its rows itself.
    tabs: HashMap<TabId, WatchFolders>,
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
            tabs: HashMap::new(),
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
        for (server, media) in self.take_ready(servers) {
            self.folders.apply(&media, &server, rundowns, events);
        }
        if self.due(now_ms, config, poll_now) {
            let names = WatchFolders::servers_to_poll(rundowns, servers);
            self.poll(names, servers);
        }
    }

    /// [`Self::frame`] over every open rundown tab, as the original walks
    /// every `RundownTreeWidget` in the rundown area. The watch settings and
    /// what each group has had live in the groups' own commands.
    #[allow(clippy::too_many_arguments)]
    pub fn frame_tabs(
        &mut self,
        now_ms: i64,
        config: &dyn ConfigStore,
        poll_now: bool,
        vm: &mut CoreRundownVm,
        servers: &dyn WatchServers,
        events: &mut Vec<OpsEvent>,
    ) {
        let ready = self.take_ready(servers);
        let poll = self.due(now_ms, config, poll_now);
        if ready.is_empty() && !poll {
            return;
        }
        let tabs = vm.tab_ids();
        self.tabs.retain(|tab, _| tabs.contains(tab));
        let mut names = BTreeSet::new();
        for tab in tabs {
            // Adding rows fires nothing.
            let mut playout = Vec::new();
            let mut view = ShellRundown::for_tab(vm, tab, &mut playout);
            let folders = self.tabs.entry(tab).or_default();
            for (server, media) in &ready {
                folders.apply(media, server, &mut [&mut view], events);
            }
            if poll {
                names.extend(WatchFolders::servers_to_poll(&[&mut view], servers));
            }
        }
        if poll {
            self.poll(names, servers);
        }
    }

    /// Listings heard last frame (`singleShot(0)`: the Library has had them
    /// by now); this frame's are kept for the next.
    fn take_ready(&mut self, servers: &dyn WatchServers) -> Vec<(String, Vec<Media>)> {
        let ready = std::mem::take(&mut self.arrived);
        self.hear(servers);
        ready
    }

    /// Whether to poll now: the timer fired (`WatchFolders::setArea` starts
    /// it with the window, a changed interval takes over at the next
    /// timeout), or the Inspector asked.
    fn due(&mut self, now_ms: i64, config: &dyn ConfigStore, poll_now: bool) -> bool {
        let fired = match self.next_poll_ms {
            None => {
                self.next_poll_ms = Some(now_ms + interval_ms(config));
                false
            }
            Some(due) if now_ms >= due => {
                self.next_poll_ms = Some(now_ms + interval_ms(config));
                true
            }
            Some(_) => false,
        };
        fired || poll_now
    }

    /// `WatchFolders::poll`: `CLS` to every connected server a watch names,
    /// listening to its listings from then on.
    fn poll(&mut self, names: impl IntoIterator<Item = String>, servers: &dyn WatchServers) {
        for server in names {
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
    use caspar_core::interfaces::{CasparDevice, CasparMedia};
    use caspar_core::Bus;
    use caspar_ops::host::{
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

    // difference: ui/poll-timer-one-turn-delay-before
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

    fn watched_xml(server: &str, folder: &str, seen: &str) -> String {
        format!(
            "<items><item><type>GROUP</type><label>Incoming</label>\
             <watchenabled>true</watchenabled><watchserver>{server}</watchserver>\
             <watchfolder>{folder}</watchfolder><watchchannel>2</watchchannel>\
             <watchlayer>20</watchlayer><watchseen>{seen}</watchseen><items/></item></items>"
        )
    }

    /// A group's rows (name, server, channel, layer) and its seen list.
    type Group = (u64, Vec<(String, String, i32, i32)>, Vec<String>);

    fn group_of(vm: &CoreRundownVm, tab: TabId) -> Group {
        let rundown = vm.rundown_of(tab).unwrap();
        let group = rundown.tree().top_level()[0];
        let rows = rundown
            .tree()
            .children(Some(group))
            .iter()
            .map(|c| {
                let item = &rundown.tree().node(*c).item;
                (
                    item.name.clone(),
                    item.device_name.clone(),
                    item.command.base().base_channel(),
                    item.command.base().videolayer(),
                )
            })
            .collect();
        let seen = match &rundown.tree().node(group).item.command {
            caspar_commands::Command::Group(g) => g.watch_seen().to_vec(),
            _ => panic!("a group"),
        };
        (group.raw(), rows, seen)
    }

    // difference: ui/every-open-tab-watched-each-group
    #[test]
    fn every_tab_s_groups_fill_from_their_own_commands_without_an_undo_step() {
        let mut vm = CoreRundownVm::in_memory();
        let first = vm.active_tab().unwrap();
        vm.load_xml(first, &watched_xml("Main", "incoming", "INCOMING/OLD"))
            .unwrap();
        vm.workspace_mut().create_new_rundown();
        vm.settle();
        let second = *vm.tab_ids().iter().find(|t| **t != first).unwrap();
        vm.load_xml(second, &watched_xml("Main", "other", ""))
            .unwrap();
        let steps = vm.rundown_of(first).unwrap().undo_stack().count();

        let s = servers(true);
        let config = MemoryConfig::default();
        let mut p = WatchFolderPoller::new();
        let mut ev = Vec::new();
        p.frame_tabs(0, &config, true, &mut vm, &s, &mut ev);
        assert_eq!(s.main.cls(), 1, "one CLS for a server two tabs watch");
        s.main
            .list(&["INCOMING/OLD", "INCOMING/NEWS", "OTHER/WEATHER"]);
        p.frame_tabs(10, &config, false, &mut vm, &s, &mut ev);
        p.frame_tabs(20, &config, false, &mut vm, &s, &mut ev);

        let (_, rows, seen) = group_of(&vm, first);
        assert_eq!(rows, [("INCOMING/NEWS".into(), "Main".into(), 2, 20)]);
        // Built as a Library drop builds it (`appendToGroup` ->
        // `createWidget`): the clip is on the command, so the row plays it.
        let (group, ..) = group_of(&vm, first);
        let rundown = vm.rundown_of(first).unwrap();
        let group = rundown
            .tree()
            .all()
            .into_iter()
            .find(|id| id.raw() == group)
            .unwrap();
        let added = rundown.tree().children(Some(group))[0];
        match &rundown.tree().node(added).item.command {
            caspar_commands::Command::Movie(m) => assert_eq!(m.video_name(), "INCOMING/NEWS"),
            other => panic!("a movie row: {other:?}"),
        }
        // And the length the server listed, as the C++ row shows and saves.
        assert_eq!(rundown.tree().node(added).item.timecode, "00:00:10:00");
        assert_eq!(
            seen,
            ["INCOMING/OLD", "INCOMING/NEWS"],
            "kept in the command"
        );
        let (_, rows, seen) = group_of(&vm, second);
        assert_eq!(rows, [("OTHER/WEATHER".into(), "Main".into(), 2, 20)]);
        assert_eq!(seen, ["OTHER/WEATHER"]);
        assert_eq!(vm.rundown_of(first).unwrap().undo_stack().count(), steps);
        assert_eq!(ev.len(), 2, "one status line per group");

        // The same listing again adds nothing anywhere.
        s.main
            .list(&["INCOMING/OLD", "INCOMING/NEWS", "OTHER/WEATHER"]);
        p.frame_tabs(30, &config, false, &mut vm, &s, &mut ev);
        p.frame_tabs(40, &config, false, &mut vm, &s, &mut ev);
        assert_eq!(group_of(&vm, first).1.len(), 1);
        assert_eq!(group_of(&vm, second).1.len(), 1);
    }
}
