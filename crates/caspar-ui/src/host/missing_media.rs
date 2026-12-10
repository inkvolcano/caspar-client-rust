//! The missing-media scan in the window (`MissingMediaScanner`, item 194).
//!
//! The original marks every row whose media or template is not on its server
//! with a warning (`RundownTreeWidget::checkMissingMedia`) and says on the
//! status line how many there are. It runs:
//!
//! - when a rundown file has been read (`openRundown`: File > Open, the
//!   command line, Open Recent, Reload Rundown and a recovered auto-save, all
//!   of which go through it), whether or not its XML loaded;
//! - when a watch folder's list of files that went away changes
//!   (`WatchFolders.cpp`, `rundown->checkMissingMedia()`);
//! - inside Check Before Going Live (`ReadinessDialog`), which marks the rows
//!   too but says nothing on the status line.
//!
//! As in the original the scan waits for the next turn of the event loop
//! (here: the next frame, [`CoreRundownVm::check_missing_media_later`]), is
//! skipped while Settings > Warn about missing media is off
//! (`WarnMissingMedia` = "false"; the marks already shown stay), and speaks
//! only when something is missing: "N of M items point at media that was
//! not found - hover a warning mark to see why", for the default three
//! seconds.
//!
//! A Library refresh does not scan again, as in the original: the marks are
//! the ones from the last open, reload or watch-folder change until the next
//! of those (or Check Before Going Live).
//!
//! The rules (the Library index, the device folders, the verdict and its
//! wording) are `caspar_panel_rundown::markers`; this file gives them the
//! client's database and the disk ([`ShellMediaSources`]).

use std::collections::HashMap;
use std::path::Path;

use caspar_db::Database;
use caspar_ops::host::{ItemId as OpsId, MissingMedia, Rundown as OpsRundown};
use caspar_panel_rundown::markers::{self, MediaSources, ScanResult};
use caspar_panel_rundown::model::RundownItem;
use caspar_rundown_tabs::TabId;

use crate::rundown_vm::CoreRundownVm;
use crate::services::Services;
use crate::shell::StatusMessage;

/// The scanner's view of the client: the configuration row, the three
/// Library tables and each server's folders from the database, and the disk
/// for `QFileInfo::isDir` / `exists`.
pub struct ShellMediaSources<'a>(pub &'a Database);

impl MediaSources for ShellMediaSources<'_> {
    fn enabled(&self) -> bool {
        enabled(self.0)
    }

    fn library(&self) -> Vec<(String, String)> {
        let db = self.0;
        db.get_library_media()
            .into_iter()
            .chain(db.get_library_template())
            .chain(db.get_library_data())
            .map(|m| (m.name, m.device_name))
            .collect()
    }

    fn device_paths(&self, device: &str) -> (String, String) {
        let model = self.0.get_device_by_name(device);
        (model.media_path, model.template_path)
    }

    fn is_dir(&self, path: &str) -> bool {
        Path::new(path).is_dir()
    }

    fn exists(&self, path: &str) -> bool {
        Path::new(path).exists()
    }
}

/// `MissingMediaScanner::isEnabled`: on unless `WarnMissingMedia` is "false".
pub fn enabled(db: &Database) -> bool {
    db.get_configuration_by_name("WarnMissingMedia").value != "false"
}

/// `MissingMediaScanner::scan(tree)`: every row of `tab` checked, the marks
/// put on the rows (and taken off those that are fine now).
pub fn scan_tab(vm: &mut CoreRundownVm, tab: TabId, sources: &dyn MediaSources) -> ScanResult {
    let rows = vm.tab_rows(tab);
    let result = markers::scan(&rows, sources);
    apply(vm, tab, &result);
    result
}

/// `checkMissingMedia()`'s deferred half for every tab that asked since the
/// last frame: skipped while the warning is off, and a status line only when
/// something is missing.
pub fn run_queued(vm: &mut CoreRundownVm, sources: &dyn MediaSources) -> Vec<StatusMessage> {
    let tabs = vm.take_missing_media_checks();
    if tabs.is_empty() || !sources.enabled() {
        return Vec::new();
    }
    let mut status = Vec::new();
    for tab in tabs {
        if vm.rundown_of(tab).is_none() {
            continue;
        }
        if let Some(text) = scan_tab(vm, tab, sources).status_text() {
            // `StatusbarEvent(text)`: the default three seconds.
            status.push(StatusMessage::new(text));
        }
    }
    status
}

/// What the scan reads from the database, read on the window's thread, with
/// the disk looked at wherever the scan runs.
struct Snapshot {
    enabled: bool,
    library: Vec<(String, String)>,
    devices: HashMap<String, (String, String)>,
}

impl Snapshot {
    /// The Library and the folders of every server `rows` name.
    fn of(sources: &dyn MediaSources, rows: &[RundownItem]) -> Self {
        fn devices(rows: &[RundownItem], out: &mut Vec<String>) {
            for row in rows {
                if !out.contains(&row.device) {
                    out.push(row.device.clone());
                }
                devices(row.children(), out);
            }
        }
        let mut names = Vec::new();
        devices(rows, &mut names);
        Snapshot {
            enabled: sources.enabled(),
            library: sources.library(),
            devices: names
                .into_iter()
                .map(|name| {
                    let paths = sources.device_paths(&name);
                    (name, paths)
                })
                .collect(),
        }
    }
}

impl MediaSources for Snapshot {
    fn enabled(&self) -> bool {
        self.enabled
    }
    fn library(&self) -> Vec<(String, String)> {
        self.library.clone()
    }
    fn device_paths(&self, device: &str) -> (String, String) {
        self.devices.get(device).cloned().unwrap_or_default()
    }
    fn is_dir(&self, path: &str) -> bool {
        Path::new(path).is_dir()
    }
    fn exists(&self, path: &str) -> bool {
        Path::new(path).exists()
    }
}

/// The missing-media scans of the running client, the disk part of each on
/// a thread of its own.
///
/// The original scanned on the GUI thread: every row not in the Library is
/// looked for in its server's media folder, a file name and extension at a
/// time, and those folders are often a share on the playout server, so
/// opening a large rundown over a slow network held the window for as long
/// as the share took. Here the rows, the Library and the folders are read on
/// the window's thread and the folders are looked at on a `missing-media`
/// thread; the marks and the status line come in the frame after it ends.
/// A newer request for the same tab replaces one still running.
#[derive(Default)]
pub struct MissingMediaScans {
    running: Vec<(TabId, std::sync::mpsc::Receiver<ScanResult>)>,
}

impl MissingMediaScans {
    /// Starts the scans asked for since the last frame and applies those
    /// that have ended. Without a database (the demo window) the requests
    /// are dropped.
    pub fn pump(
        &mut self,
        vm: &mut CoreRundownVm,
        services: Option<&Services>,
    ) -> Vec<StatusMessage> {
        let Some(services) = services else {
            vm.take_missing_media_checks();
            return Vec::new();
        };
        self.pump_with(vm, &ShellMediaSources(&services.core.database))
    }

    /// [`MissingMediaScans::pump`] over any sources (the disk is always the
    /// real one).
    pub fn pump_with(
        &mut self,
        vm: &mut CoreRundownVm,
        sources: &dyn MediaSources,
    ) -> Vec<StatusMessage> {
        let tabs = vm.take_missing_media_checks();
        if !tabs.is_empty() && sources.enabled() {
            for tab in tabs {
                if vm.rundown_of(tab).is_none() {
                    continue;
                }
                let rows = vm.tab_rows(tab);
                let snapshot = Snapshot::of(sources, &rows);
                let (answer, result) = std::sync::mpsc::channel();
                let spawned = std::thread::Builder::new()
                    .name("missing-media".into())
                    .spawn(move || {
                        let _ = answer.send(markers::scan(&rows, &snapshot));
                        // The frame that applies it.
                        caspar_core::wake::wake();
                    });
                if spawned.is_ok() {
                    self.running.retain(|(t, _)| *t != tab);
                    self.running.push((tab, result));
                }
            }
        }
        let mut status = Vec::new();
        let mut still = Vec::new();
        for (tab, result) in std::mem::take(&mut self.running) {
            match result.try_recv() {
                Ok(result) => {
                    // A tab closed while its scan ran says nothing.
                    if vm.rundown_of(tab).is_none() {
                        continue;
                    }
                    apply(vm, tab, &result);
                    if let Some(text) = result.status_text() {
                        status.push(StatusMessage::new(text));
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => still.push((tab, result)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }
        self.running = still;
        status
    }

    /// Whether a scan is still running (tests).
    pub fn busy(&self) -> bool {
        !self.running.is_empty()
    }
}

/// A scan's marks put on `tab`'s rows (nothing when the tab has closed).
fn apply(vm: &mut CoreRundownVm, tab: TabId, result: &ScanResult) {
    let marks: HashMap<u64, String> = result
        .marks
        .iter()
        .map(|(id, why)| (id.0, why.clone()))
        .collect();
    vm.set_missing_media(tab, marks);
}

/// What Check Before Going Live hears from the scanner: the active tab
/// scanned (and marked) as the dialog opens or runs again.
pub struct ReadinessScan {
    enabled: bool,
    rows: Vec<(OpsId, String)>,
}

impl ReadinessScan {
    /// Nothing scanned: the warning is off or there is no database.
    pub fn off() -> Self {
        ReadinessScan {
            enabled: false,
            rows: Vec::new(),
        }
    }

    /// `if (MissingMediaScanner::isEnabled()) { scanner.scan(this->tree) }`
    /// over the active tab.
    pub fn run(vm: &mut CoreRundownVm, sources: &dyn MediaSources) -> Self {
        if !sources.enabled() {
            return Self::off();
        }
        let Some(tab) = vm.active_tab() else {
            return Self::off();
        };
        let result = scan_tab(vm, tab, sources);
        ReadinessScan {
            enabled: true,
            rows: result
                .missing_rows
                .into_iter()
                .map(|(id, why)| (id.0, why))
                .collect(),
        }
    }

    /// [`ReadinessScan::run`] over the running client's database.
    pub fn of(vm: &mut CoreRundownVm, services: Option<&Services>) -> Self {
        match services {
            Some(services) => Self::run(vm, &ShellMediaSources(&services.core.database)),
            None => Self::off(),
        }
    }
}

impl MissingMedia for ReadinessScan {
    fn is_enabled(&self) -> bool {
        self.enabled
    }

    fn scan(&self, _: &dyn OpsRundown) -> Vec<(OpsId, String)> {
        self.rows.clone()
    }
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    reason = "tests wait for the scan thread; no window runs here"
)]
mod tests {
    use super::*;
    use crate::rundown_vm::new_item;

    /// A Library holding `AMB` on `server`, whose folders are not reachable.
    struct Sources {
        enabled: bool,
        library: Vec<(String, String)>,
    }

    impl MediaSources for Sources {
        fn enabled(&self) -> bool {
            self.enabled
        }
        fn library(&self) -> Vec<(String, String)> {
            self.library.clone()
        }
        fn device_paths(&self, _: &str) -> (String, String) {
            (String::new(), String::new())
        }
        fn is_dir(&self, _: &str) -> bool {
            false
        }
        fn exists(&self, _: &str) -> bool {
            false
        }
    }

    fn sources(enabled: bool) -> Sources {
        Sources {
            enabled,
            library: vec![
                ("AMB".to_string(), "server".to_string()),
                ("GONE_SOON".to_string(), "server".to_string()),
            ],
        }
    }

    /// A rundown with a movie that is there, one that is not, and a still
    /// that is not there inside a group.
    fn vm() -> (CoreRundownVm, TabId) {
        let mut vm = CoreRundownVm::in_memory();
        let tab = vm.active_tab().unwrap();
        vm.edit(|r| {
            let tree = r.tree_mut();
            tree.insert(
                None,
                0,
                new_item("MOVIE", "Opener", "amb", "server").unwrap(),
            );
            tree.insert(
                None,
                1,
                new_item("MOVIE", "Clip", "NOT_THERE", "server").unwrap(),
            );
            let group = tree.insert(None, 2, new_item("GROUP", "Block", "", "").unwrap());
            tree.insert(
                Some(group),
                0,
                new_item("STILL", "Logo", "LOGO", "server").unwrap(),
            );
        });
        (vm, tab)
    }

    fn marks(vm: &CoreRundownVm, tab: TabId) -> Vec<(String, bool)> {
        fn walk(rows: &[RundownItem], out: &mut Vec<(String, bool)>) {
            for row in rows {
                if let Some(group) = &row.group {
                    walk(&group.children, out);
                }
                out.push((row.label.clone(), row.missing_media.is_some()));
            }
        }
        let mut out = Vec::new();
        walk(&vm.tab_rows(tab), &mut out);
        out
    }

    #[test]
    fn a_read_rundown_is_scanned_on_the_next_frame_and_says_how_many() {
        let (mut vm, tab) = vm();
        // Nothing asked: nothing scanned.
        assert!(run_queued(&mut vm, &sources(true)).is_empty());
        assert!(marks(&vm, tab).iter().all(|(_, marked)| !marked));

        vm.check_missing_media_later(tab);
        vm.check_missing_media_later(tab);
        let status = run_queued(&mut vm, &sources(true));
        assert_eq!(status.len(), 1, "one scan for two requests");
        assert_eq!(
            status[0].text,
            "2 of 3 items point at media that was not found - hover a warning mark to see why"
        );
        assert_eq!(status[0], StatusMessage::new(status[0].text.clone()));
        assert_eq!(
            marks(&vm, tab),
            [
                ("Opener".to_string(), false),
                ("Clip".to_string(), true),
                ("Logo".to_string(), true),
                ("Block".to_string(), false),
            ]
        );
        // Asked once, scanned once.
        assert!(run_queued(&mut vm, &sources(true)).is_empty());
    }

    // difference: ui/missing-media-scan-off-window-thread
    #[test]
    fn the_window_scans_off_its_thread_and_applies_the_marks_when_done() {
        let (mut vm, tab) = vm();
        let mut scans = MissingMediaScans::default();
        vm.check_missing_media_later(tab);
        let mut status = scans.pump_with(&mut vm, &sources(true));
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while scans.busy() && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(2));
            status.extend(scans.pump_with(&mut vm, &sources(true)));
        }
        assert!(!scans.busy());
        assert_eq!(
            status.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(),
            ["2 of 3 items point at media that was not found - hover a warning mark to see why"]
        );
        assert_eq!(
            marks(&vm, tab),
            [
                ("Opener".to_string(), false),
                ("Clip".to_string(), true),
                ("Logo".to_string(), true),
                ("Block".to_string(), false),
            ]
        );
        // Off: nothing starts.
        vm.check_missing_media_later(tab);
        assert!(scans.pump_with(&mut vm, &sources(false)).is_empty());
        assert!(!scans.busy());
    }

    #[test]
    fn nothing_missing_says_nothing_and_takes_the_marks_off() {
        let (mut vm, tab) = vm();
        vm.check_missing_media_later(tab);
        run_queued(&mut vm, &sources(true));
        let mut all_there = sources(true);
        all_there.library.extend([
            ("not_there".into(), "SERVER".into()),
            ("logo".into(), "server".into()),
        ]);
        vm.check_missing_media_later(tab);
        assert!(run_queued(&mut vm, &all_there).is_empty());
        assert!(marks(&vm, tab).iter().all(|(_, marked)| !marked));
    }

    #[test]
    fn the_warning_turned_off_skips_the_scan_and_keeps_the_marks() {
        let (mut vm, tab) = vm();
        vm.check_missing_media_later(tab);
        run_queued(&mut vm, &sources(true));
        vm.check_missing_media_later(tab);
        assert!(run_queued(&mut vm, &sources(false)).is_empty());
        assert_eq!(marks(&vm, tab).iter().filter(|(_, m)| *m).count(), 2);
        // The request was used up.
        assert!(vm.take_missing_media_checks().is_empty());
    }

    #[test]
    fn one_item_checked_is_said_without_a_plural() {
        let mut vm = CoreRundownVm::in_memory();
        let tab = vm.active_tab().unwrap();
        vm.edit(|r| {
            let missing = new_item("MOVIE", "Clip", "NOT_THERE", "server").unwrap();
            r.tree_mut().insert(None, 0, missing);
        });
        vm.check_missing_media_later(tab);
        let status = run_queued(&mut vm, &sources(true));
        assert_eq!(
            status[0].text,
            "1 of 1 item point at media that was not found - hover a warning mark to see why"
        );
    }

    #[test]
    fn check_before_going_live_scans_and_marks_the_active_tab() {
        let (mut vm, tab) = vm();
        let scan = ReadinessScan::run(&mut vm, &sources(true));
        assert!(scan.is_enabled());
        assert_eq!(scan.rows.len(), 2);
        assert_eq!(marks(&vm, tab).iter().filter(|(_, m)| *m).count(), 2);
        let ids: Vec<u64> = vm
            .rundown()
            .tree()
            .all()
            .into_iter()
            .map(|id| id.raw())
            .collect();
        assert!(scan.rows.iter().all(|(id, _)| ids.contains(id)));

        let off = ReadinessScan::run(&mut vm, &sources(false));
        assert!(!off.is_enabled());
    }

    #[test]
    fn the_database_turns_the_warning_off_with_false_only_and_gives_the_folders() {
        use caspar_db::models::{ConfigurationModel, DeviceModel};
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(dir.path().join("Database.s3db")).unwrap();
        db.initialize().unwrap();
        let sources = ShellMediaSources(&db);
        assert!(sources.enabled());
        for (value, on) in [("true", true), ("FALSE", true), ("false", false)] {
            db.update_configuration(&ConfigurationModel::new(0, "WarnMissingMedia", value));
            assert_eq!(sources.enabled(), on, "{value}");
        }

        let media = dir.path().join("media");
        std::fs::create_dir(&media).unwrap();
        std::fs::write(media.join("AMB.mp4"), b"").unwrap();
        let media = media.to_string_lossy().to_string();
        db.insert_device(&DeviceModel {
            name: "server".into(),
            address: "127.0.0.1".into(),
            media_path: media.clone(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            sources.device_paths("server"),
            (media.clone(), String::new())
        );
        assert!(sources.is_dir(&media));
        assert!(sources.exists(&format!("{media}/AMB.mp4")));
        assert!(!sources.exists(&format!("{media}/GONE.mp4")));
    }
}
