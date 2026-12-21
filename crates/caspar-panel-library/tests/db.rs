//! The Library over a real caspar-db database and caspar-core's event bus.

#![allow(
    clippy::disallowed_methods,
    reason = "tests may wait for threads, servers and clocks"
)]

use std::sync::Arc;

use caspar_core::events::{MediaChangedEvent, RepositoryRundownEvent};
use caspar_core::EventManager;
use caspar_db::{Database, DeviceModel, LibraryModel, PresetModel};
use caspar_panel_library::bridge::{self, deliver, to_core};
use caspar_panel_library::{DbViewModel, LibraryEvent, LibraryPanel, LibraryViewModel, Page};
use rusqlite::Connection;

fn database() -> Arc<Database> {
    let db = Database::from_connection(Connection::open_in_memory().unwrap());
    db.initialize().unwrap();
    // A new database on Windows starts with the server "Localhost".
    for seeded in db.get_devices() {
        db.delete_device(seeded.id);
    }
    for (name, address) in [("Studio", "10.0.0.1"), ("Backup", "10.0.0.2")] {
        db.insert_device(&DeviceModel::new(
            0, name, address, 5250, "", "", "", "", "No", 1, "", 0, 0,
        ))
        .unwrap();
    }
    db.update_library_media(
        "10.0.0.1",
        &[],
        &[
            LibraryModel::new(0, "AMB", "AMB", "Studio", "MOVIE", 0, "00:00:10:00"),
            LibraryModel::new(0, "jingle", "jingle", "Studio", "AUDIO", 0, "00:00:05:00"),
            LibraryModel::new(0, "logo", "logo", "Studio", "STILL", 0, ""),
        ],
    );
    db.update_library_media(
        "10.0.0.2",
        &[],
        &[LibraryModel::new(
            0,
            "GO1080p25",
            "GO1080p25",
            "Backup",
            "MOVIE",
            0,
            "00:00:30:00",
        )],
    );
    db.update_library_template(
        "10.0.0.1",
        &[],
        &[LibraryModel::new(
            0, "lower3rd", "lower3rd", "Studio", "TEMPLATE", 0, "",
        )],
    );
    db.update_library_data(
        "10.0.0.1",
        &[],
        &[LibraryModel::new(
            0, "scores", "scores", "Studio", "DATA", 0, "",
        )],
    );
    db.insert_preset(&PresetModel::new(0, "Opening", "<items><item/></items>"));
    Arc::new(db)
}

fn names(panel: &LibraryPanel<DbViewModel>, page: Page) -> Vec<String> {
    panel
        .tree(page)
        .rows
        .iter()
        .map(|r| r.text(0).to_string())
        .collect()
}

/// A panel loaded through the real bus.
fn loaded(db: &Arc<Database>) -> (LibraryPanel<DbViewModel>, EventManager) {
    let events = EventManager::new();
    let devices = caspar_core::Bus::new();
    let mut bus = events.subscribe();
    let mut device_events = devices.subscribe();
    let mut panel = LibraryPanel::new(DbViewModel::new(Arc::clone(db)));
    panel.load_library();
    bridge::pump(&mut panel, &events, &mut bus, &mut device_events);
    (panel, events)
}

#[test]
fn the_lists_come_from_the_library_tables() {
    let db = database();
    let (panel, _) = loaded(&db);
    assert_eq!(names(&panel, Page::Movie), ["AMB", "GO1080p25"]);
    assert_eq!(names(&panel, Page::Audio), ["jingle"]);
    assert_eq!(names(&panel, Page::Still), ["logo"]);
    assert_eq!(names(&panel, Page::Template), ["lower3rd"]);
    assert_eq!(names(&panel, Page::Data), ["scores"]);
    assert_eq!(names(&panel, Page::Preset), ["Opening"]);

    let amb = &panel.tree(Page::Movie).rows[0];
    assert_eq!(amb.text(3), "Studio");
    assert_eq!(amb.text(4), "MOVIE");
    assert_eq!(amb.text(6), "00:00:10:00");
}

#[test]
fn a_refresh_in_the_database_shows_after_media_changed() {
    let db = database();
    let (mut panel, events) = loaded(&db);
    let mut bus = events.subscribe();

    db.update_library_media(
        "10.0.0.2",
        &[],
        &[LibraryModel::new(
            0,
            "CG1080i50",
            "CG1080i50",
            "Backup",
            "MOVIE",
            0,
            "00:00:20:00",
        )],
    );
    assert_eq!(names(&panel, Page::Movie), ["AMB", "GO1080p25"]);

    // What LibraryManager fires once a CLS reply is written.
    events.fire(MediaChangedEvent::default());
    for event in bus.drain() {
        deliver(&mut panel, &event);
    }
    assert_eq!(
        names(&panel, Page::Movie),
        ["AMB", "CG1080i50", "GO1080p25"]
    );
}

#[test]
fn the_device_filter_and_presets_use_the_database() {
    let db = database();
    let vm = DbViewModel::new(Arc::clone(&db));
    let names: Vec<String> = vm.device_models().into_iter().map(|d| d.name).collect();
    assert_eq!(names, ["Backup", "Studio"]);
    assert_eq!(vm.device_by_address("10.0.0.1").unwrap().name, "Studio");
    assert_eq!(vm.presets_by_filter("open").len(), 1);

    let vm = vm.with_devices(Vec::new);
    assert!(vm.device_models().is_empty());
}

#[test]
fn collapsing_is_remembered_in_the_configuration() {
    let db = database();
    let mut panel = LibraryPanel::new(DbViewModel::new(Arc::clone(&db)));
    assert!(!panel.is_collapsed());
    panel.toggle_collapsed();
    assert_eq!(
        db.get_configuration_by_name("PanelCollapsed_Library").value,
        "true"
    );
    let panel = LibraryPanel::new(DbViewModel::new(Arc::clone(&db)));
    assert!(panel.is_collapsed());
}

#[test]
fn panel_events_become_the_original_core_events() {
    let model = LibraryModel::new(3, "AMB", "AMB", "Studio", "MOVIE", 0, "00:00:10:00");
    assert_eq!(
        to_core(LibraryEvent::AddRundownItem(model.clone())).name(),
        "addRudnownItem"
    );
    assert_eq!(
        to_core(LibraryEvent::LibraryItemSelected(model)).name(),
        "libraryItemSelected"
    );
    assert_eq!(to_core(LibraryEvent::MediaChanged).name(), "mediaChanged");
    assert_eq!(to_core(LibraryEvent::PresetChanged).name(), "presetChanged");
    assert_eq!(
        to_core(LibraryEvent::LibraryFilterChanged("a".into())).name(),
        "libraryFilterChanged"
    );
}

#[test]
fn a_repository_rundown_locks_the_panel() {
    let db = database();
    let (mut panel, _) = loaded(&db);
    deliver(&mut panel, &RepositoryRundownEvent::new(true).into());
    assert!(panel.is_locked());
}

// difference: panel-library/big-library-read-on-another-thread
#[test]
fn a_big_library_is_read_on_another_thread_with_the_same_rows() {
    // Over BACKGROUND_FROM rows, in a file (a second connection reads it).
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open(dir.path().join("Database.s3db")).unwrap());
    db.initialize().unwrap();
    db.insert_device(&DeviceModel::new(
        0, "Studio", "10.0.0.1", 5250, "", "", "", "", "No", 1, "", 0, 0,
    ))
    .unwrap();
    let clips: Vec<LibraryModel> = (0..6_000)
        .map(|n| {
            let name = format!("CLIP {n:05}");
            LibraryModel::new(0, &name, &name, "Studio", "MOVIE", 0, "00:00:10:00")
        })
        .collect();
    db.update_library_media("10.0.0.1", &[], &clips);

    let woken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let wake = Arc::clone(&woken);
    let vm = DbViewModel::new(Arc::clone(&db)).with_background_reads(move || {
        wake.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });
    let mut panel = LibraryPanel::new(vm);
    panel.set_filter_text("CLIP 0599");
    panel.filter_library();
    let events = EventManager::new();
    let devices = caspar_core::Bus::new();
    let mut bus = events.subscribe();
    let mut device_events = devices.subscribe();
    bridge::pump(&mut panel, &events, &mut bus, &mut device_events);
    let started = std::time::Instant::now();
    while panel.media_pending() {
        assert!(started.elapsed().as_secs() < 30, "the read never finished");
        std::thread::sleep(std::time::Duration::from_millis(1));
        panel.poll_media();
    }
    assert!(
        woken.load(std::sync::atomic::Ordering::SeqCst) >= 1,
        "the window was not woken"
    );
    let listed = names(&panel, Page::Movie);
    assert_eq!(listed.len(), 10);
    assert_eq!(listed[0], "CLIP 05990");
    assert_eq!(listed[9], "CLIP 05999");
}

/// A library that starts small and grows past BACKGROUND_FROM (a server
/// connected, a big media folder copied in) moves its reads off the window's
/// thread: the size is what the last full read found, not the first count
/// kept for good (deep review of PR #402).
#[test]
fn a_library_that_grows_big_is_then_read_on_another_thread() {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open(dir.path().join("Database.s3db")).unwrap());
    db.initialize().unwrap();
    db.insert_device(&DeviceModel::new(
        0, "Studio", "10.0.0.1", 5250, "", "", "", "", "No", 1, "", 0, 0,
    ))
    .unwrap();
    let clip = |n: usize| {
        let name = format!("CLIP {n:05}");
        LibraryModel::new(0, &name, &name, "Studio", "MOVIE", 0, "00:00:10:00")
    };
    let small: Vec<LibraryModel> = (0..10).map(clip).collect();
    db.update_library_media("10.0.0.1", &[], &small);

    let vm = DbViewModel::new(Arc::clone(&db)).with_background_reads(|| {});
    let mut panel = LibraryPanel::new(vm);
    panel.media_changed();
    assert!(
        !panel.media_pending(),
        "10 clips are read on the window's thread"
    );
    assert_eq!(names(&panel, Page::Movie).len(), 10);

    let more: Vec<LibraryModel> = (10..6_000).map(clip).collect();
    db.update_library_media("10.0.0.1", &[], &more);
    // The size is what the last read found (the window's thread never asks
    // the reader's connection, which a running read holds): the refresh
    // that first sees 6,000 clips still reads them here, and from then on
    // they are read on another thread.
    panel.media_changed();
    assert!(!panel.media_pending());
    assert_eq!(names(&panel, Page::Movie).len(), 6_000);
    panel.media_changed();
    assert!(
        panel.media_pending(),
        "6,000 clips leave the window's thread"
    );
    let started = std::time::Instant::now();
    while panel.media_pending() {
        assert!(started.elapsed().as_secs() < 30, "the read never finished");
        std::thread::sleep(std::time::Duration::from_millis(1));
        panel.poll_media();
    }
    assert_eq!(names(&panel, Page::Movie).len(), 6_000);
}

/// The same under a server pick: after a server is removed every remaining
/// server is checked (as the original's `deviceRemoved`), so every read is a
/// by-device read. Those count the library too, so growth past
/// BACKGROUND_FROM still moves the reads off the window's thread (deep
/// review of #433).
#[test]
fn a_library_that_grows_under_a_server_pick_is_then_read_on_another_thread() {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Database::open(dir.path().join("Database.s3db")).unwrap());
    db.initialize().unwrap();
    db.insert_device(&DeviceModel::new(
        0, "Studio", "10.0.0.1", 5250, "", "", "", "", "No", 1, "", 0, 0,
    ))
    .unwrap();
    let clip = |n: usize| {
        let name = format!("CLIP {n:05}");
        LibraryModel::new(0, &name, &name, "Studio", "MOVIE", 0, "00:00:10:00")
    };
    let small: Vec<LibraryModel> = (0..10).map(clip).collect();
    db.update_library_media("10.0.0.1", &[], &small);

    let devices_db = Arc::clone(&db);
    let vm = DbViewModel::new(Arc::clone(&db))
        .with_devices(move || devices_db.get_devices())
        .with_background_reads(|| {});
    let mut panel = LibraryPanel::new(vm);
    panel.on_devices_at_start(&db.get_devices());
    panel.on_device_removed();
    panel.media_changed();
    assert!(!panel.media_pending());
    assert_eq!(names(&panel, Page::Movie).len(), 10);

    let more: Vec<LibraryModel> = (10..6_000).map(clip).collect();
    db.update_library_media("10.0.0.1", &[], &more);
    panel.media_changed();
    assert!(!panel.media_pending(), "the refresh that first sees them");
    assert_eq!(names(&panel, Page::Movie).len(), 6_000);
    panel.media_changed();
    assert!(
        panel.media_pending(),
        "6,000 clips leave the window's thread"
    );
    let started = std::time::Instant::now();
    while panel.media_pending() {
        assert!(started.elapsed().as_secs() < 30, "the read never finished");
        std::thread::sleep(std::time::Duration::from_millis(1));
        panel.poll_media();
    }
    assert_eq!(names(&panel, Page::Movie).len(), 6_000);
}
