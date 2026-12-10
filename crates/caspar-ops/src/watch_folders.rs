//! `src/Widgets/WatchFolders` (build 317): a group set to watch a folder inside
//! a server's media gets an item at its end for every new file there, on the
//! channel and layer set for the watch.
//!
//! The server's own media list is the source, so a server on another machine
//! works the same as a local one: every watched server is asked for it on an
//! interval ([`interval_seconds`]), and any listing that arrives - a manual
//! Library refresh too - is looked at ([`WatchFolders::apply`]). What the group
//! has had is saved with it, so an item the operator deletes is not put back.
//! Additions are not undo steps and never move the selection. A file that
//! leaves the folder leaves its item where it is, marked missing. A locked
//! rundown is left alone.
//!
//! The shell runs [`WatchFolders::servers_to_poll`] on the timer and asks each
//! of those servers for its media; the listing is handed to `apply` after the
//! Library has taken the same listing in (the original defers it a turn of the
//! event loop for that).

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::host::{status, ConfigStore, Devices, ItemId, LibraryEntry, OpsEvent, Rundown};
use caspar_common::watch_folder_rules::{self as rules, Media};
use qtcompat::to_int_or_zero as to_int;

/// Settings > Rundown > Watch folders check every, 2..=3600 seconds, else 15.
pub fn interval_seconds(config: &dyn ConfigStore) -> u32 {
    let seconds = to_int(&config.get("WatchFolderSeconds"));
    if (2..=3600).contains(&seconds) {
        seconds as u32
    } else {
        15
    }
}

/// The media names a server's Library holds, for the Inspector.
pub fn library_names(devices: &dyn Devices, server: &str) -> Vec<String> {
    match devices.model(server) {
        Some(model) => devices.library_names(&model.address),
        None => Vec::new(),
    }
}

/// A group with a usable watch: which rundown (its index in the list passed
/// in) and which row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Watch {
    /// The rundown's index.
    pub rundown: usize,
    /// The group.
    pub item: ItemId,
}

/// Every group with a usable watch in `rundowns`.
pub fn watches(rundowns: &[&mut dyn Rundown]) -> Vec<Watch> {
    let mut found = Vec::new();
    for (index, rundown) in rundowns.iter().enumerate() {
        for item in rundown.depth_first() {
            let Some(group) = rundown.item(item).and_then(|d| d.group.as_ref()) else {
                continue;
            };
            let w = &group.watch;
            if w.enabled && !w.server.is_empty() && !rules::normalise_folder(&w.folder).is_empty() {
                found.push(Watch {
                    rundown: index,
                    item,
                });
            }
        }
    }
    found
}

#[derive(Debug, Default)]
/// Watch folders: adds new media in a watched folder to its group.
pub struct WatchFolders {
    /// The items each watch last found gone, so the rundown is swept only when
    /// that changes.
    gone_before: HashMap<(usize, ItemId), Vec<String>>,
}

impl WatchFolders {
    /// Nothing seen yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The watched servers that are connected now, to be asked for their media.
    pub fn servers_to_poll(rundowns: &[&mut dyn Rundown], devices: &dyn Devices) -> Vec<String> {
        let mut servers = BTreeSet::new();
        for watch in watches(rundowns) {
            if let Some(g) = rundowns[watch.rundown]
                .item(watch.item)
                .and_then(|d| d.group.as_ref())
            {
                servers.insert(g.watch.server.clone());
            }
        }
        servers
            .into_iter()
            .filter(|s| devices.model(s).is_some() && devices.is_connected(s))
            .collect()
    }

    /// A media listing from `server` arrived.
    pub fn apply(
        &mut self,
        media: &[Media],
        server: &str,
        rundowns: &mut [&mut dyn Rundown],
        events: &mut Vec<OpsEvent>,
    ) {
        let mut touched = HashSet::new();
        let mut missing_changed = HashSet::new();

        for watch in watches(rundowns) {
            let rundown = &mut rundowns[watch.rundown];
            let Some(settings) = rundown
                .item(watch.item)
                .and_then(|d| d.group.as_ref())
                .map(|g| g.watch.clone())
            else {
                continue;
            };
            if settings.server != server || rundown.is_locked() {
                continue;
            }
            let folder = settings.folder.clone();
            let mut seen = settings.seen.clone();
            let fresh = rules::fresh(media, &folder, &seen);
            let mut added = 0;
            for m in &fresh {
                let entry = LibraryEntry {
                    id: 0,
                    label: m.name.clone(),
                    name: m.name.clone(),
                    device_name: server.to_string(),
                    item_type: m.kind.clone(),
                    thumbnail_id: 0,
                    timecode: m.timecode.clone(),
                };
                if rundown.append_to_group(watch.item, &entry, settings.channel, settings.layer) {
                    added += 1;
                }
                seen.push(m.name.to_uppercase());
            }
            if !fresh.is_empty() {
                let label = rundown
                    .item(watch.item)
                    .map(|d| d.label.clone())
                    .unwrap_or_else(|| "a group".into());
                if let Some(g) = rundown.item_mut(watch.item).and_then(|d| d.group.as_mut()) {
                    g.watch.seen = seen;
                }
                touched.insert(watch.rundown);
                let shown = rules::normalise_folder(&folder);
                log::info!("Watch folder {shown} on {server}: {added} new item(s) in {label}");
                events.push(status(
                    format!(
                        "Watch folder {shown}: {added} new item{} in {label}",
                        if added == 1 { "" } else { "s" }
                    ),
                    5000,
                ));
            }

            // A file that left the folder: its item stays, and is marked missing.
            let item_names: Vec<String> = rundown
                .children(Some(watch.item))
                .into_iter()
                .filter_map(|c| rundown.item(c).map(|d| d.name.clone()))
                .collect();
            let gone_now = rules::gone(media, &folder, &item_names);
            let key = (watch.rundown, watch.item);
            if self.gone_before.get(&key).cloned().unwrap_or_default() != gone_now {
                self.gone_before.insert(key, gone_now);
                missing_changed.insert(watch.rundown);
            }
        }

        for index in touched {
            rundowns[index].finish_appending();
        }
        for index in missing_changed {
            rundowns[index].check_missing_media();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::{CommandKind, DeviceInfo, GroupData, ItemData, MemoryConfig, WatchSettings};
    use crate::mock::{MockDevices, MockRundown};

    fn media(name: &str, kind: &str) -> Media {
        Media {
            name: name.into(),
            kind: kind.into(),
            timecode: "00:00:10:00".into(),
        }
    }

    fn watched(seen: &[&str]) -> (MockRundown, ItemId) {
        let mut r = MockRundown::new("/s.xml");
        let g = r.add(
            None,
            ItemData {
                kind: CommandKind::Group,
                item_type: "GROUP".into(),
                label: "Incoming".into(),
                group: Some(GroupData {
                    watch: WatchSettings {
                        enabled: true,
                        server: "Main".into(),
                        folder: "/incoming\\".into(),
                        channel: 2,
                        layer: 20,
                        seen: seen.iter().map(|s| s.to_string()).collect(),
                    },
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        (r, g)
    }

    #[test]
    fn new_files_are_added_once_in_name_order() {
        let (mut r, g) = watched(&["INCOMING/OLD"]);
        let mut w = WatchFolders::new();
        let mut ev = Vec::new();
        let listing = vec![
            media("INCOMING/b_clip", "MOVIE"),
            media("INCOMING/A_still", "STILL"),
            media("INCOMING/OLD", "MOVIE"),
            media("INCOMING/data", "DATA"),
            media("ELSEWHERE/X", "MOVIE"),
        ];
        w.apply(&listing, "Main", &mut [&mut r], &mut ev);
        let names: Vec<_> = r
            .children(Some(g))
            .iter()
            .map(|c| r.item(*c).unwrap().name.clone())
            .collect();
        assert_eq!(names, ["INCOMING/A_still", "INCOMING/b_clip"]);
        let first = r.item(r.children(Some(g))[0]).unwrap();
        assert_eq!(
            (first.channel, first.videolayer, first.device_name.as_str()),
            (2, 20, "Main")
        );
        assert_eq!(
            r.item(g).unwrap().group.as_ref().unwrap().watch.seen,
            ["INCOMING/OLD", "INCOMING/A_STILL", "INCOMING/B_CLIP"]
        );
        assert_eq!(
            ev,
            vec![status(
                "Watch folder INCOMING: 2 new items in Incoming",
                5000
            )]
        );
        assert_eq!(r.finished_appending, 1);
        assert_eq!(r.undo_steps.len(), 0, "additions are not undo steps");

        // The same listing again adds nothing; a deleted item does not come back.
        let first_child = r.children(Some(g))[0];
        r.remove(first_child);
        ev.clear();
        w.apply(&listing, "Main", &mut [&mut r], &mut ev);
        assert!(ev.is_empty());
        assert_eq!(r.children(Some(g)).len(), 1);
    }

    // difference: ops/time-trigger-badges-watch-folder-gone
    #[test]
    fn a_gone_file_sweeps_once_and_locked_or_other_servers_are_left_alone() {
        let (mut r, _) = watched(&[]);
        let mut w = WatchFolders::new();
        let mut ev = Vec::new();
        w.apply(
            &[media("INCOMING/ONE", "MOVIE")],
            "Main",
            &mut [&mut r],
            &mut ev,
        );
        assert_eq!(r.missing_checks, 0);
        w.apply(&[], "Main", &mut [&mut r], &mut ev);
        assert_eq!(r.missing_checks, 1);
        w.apply(&[], "Main", &mut [&mut r], &mut ev);
        assert_eq!(
            r.missing_checks, 1,
            "staying gone is not a reason to sweep again"
        );
        w.apply(
            &[media("INCOMING/ONE", "MOVIE")],
            "Main",
            &mut [&mut r],
            &mut ev,
        );
        assert_eq!(r.missing_checks, 2, "coming back is");

        let (mut other, g) = watched(&[]);
        w.apply(
            &[media("INCOMING/NEW", "MOVIE")],
            "Backup",
            &mut [&mut other],
            &mut ev,
        );
        assert!(other.children(Some(g)).is_empty());
        other.locked = true;
        w.apply(
            &[media("INCOMING/NEW", "MOVIE")],
            "Main",
            &mut [&mut other],
            &mut ev,
        );
        assert!(other.children(Some(g)).is_empty());
    }

    #[test]
    fn polls_connected_watched_servers_and_reads_its_interval() {
        let (mut r, _) = watched(&[]);
        let mut devices = MockDevices::default();
        devices.devices.push(DeviceInfo {
            name: "Main".into(),
            address: "10.0.0.5".into(),
            ..Default::default()
        });
        assert!(WatchFolders::servers_to_poll(&[&mut r], &devices).is_empty());
        devices.connected.insert("Main".into());
        assert_eq!(WatchFolders::servers_to_poll(&[&mut r], &devices), ["Main"]);
        devices.library.insert("10.0.0.5".into(), vec!["A".into()]);
        assert_eq!(library_names(&devices, "Main"), ["A"]);
        assert!(library_names(&devices, "Nope").is_empty());

        let mut config = MemoryConfig::default();
        assert_eq!(interval_seconds(&config), 15);
        config.set("WatchFolderSeconds", "2");
        assert_eq!(interval_seconds(&config), 2);
        config.set("WatchFolderSeconds", "1");
        assert_eq!(interval_seconds(&config), 15);
        config.set("WatchFolderSeconds", "3601");
        assert_eq!(interval_seconds(&config), 15);
    }
}
