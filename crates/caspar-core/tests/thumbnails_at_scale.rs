//! Library thumbnails at scale (work item 303).
//!
//! A server with many clips, half of them with a stored thumbnail, on the
//! real database. What the library reads to find the missing ones, and how
//! it asks for them when the server's list comes twice (a connection that
//! came back between refreshes): never two requests out at once to one
//! server, never one clip asked for twice.
//!
//! The default run uses 2,000 clips. The 50,000-clip show of
//! `caspar_perf::stress` is
//! `cargo test --release -p caspar-core --test thumbnails_at_scale -- --ignored --nocapture`;
//! docs/performance-thumbnails.md has its numbers.

mod common;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use caspar_core::interfaces::{CasparThumbnail, DeviceEvent, SharedDevice, Store};
use caspar_core::library_manager::LibraryManager;
use caspar_db::{Database, DeviceModel, LibraryModel, ThumbnailModel};
use common::{server, Rig};

/// A base64 256x144 PNG of a picture, about the size CasparCG Server's
/// default thumbnails are.
const PICTURE_BYTES: usize = 40_000;

fn clip_name(n: usize) -> String {
    format!("CLIPS/SHOW/CLIP_{n:05}")
}

fn database(folder: &std::path::Path, clips: usize) -> Arc<Database> {
    let db = Database::open(folder.join("Database.s3db")).unwrap();
    db.initialize().unwrap();
    db.insert_device(&DeviceModel::new(
        0,
        "A",
        "10.0.0.1",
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
    ))
    .unwrap();
    let rows: Vec<LibraryModel> = (0..clips)
        .map(|n| LibraryModel::new(0, clip_name(n), clip_name(n), "", "MOVIE", 0, "00:00:10:00"))
        .collect();
    db.update_library_media("10.0.0.1", &[], &rows);
    let picture = "A".repeat(PICTURE_BYTES);
    for n in (0..clips).step_by(2) {
        db.update_thumbnail(&ThumbnailModel::new(
            0,
            &picture,
            "20261210",
            "256x144",
            &clip_name(n),
            "10.0.0.1",
        ));
    }
    Arc::new(db)
}

fn listing(clips: usize) -> Vec<CasparThumbnail> {
    (0..clips)
        .map(|n| CasparThumbnail {
            name: clip_name(n),
            timestamp: "20261210".to_string(),
            size: "256x144".to_string(),
        })
        .collect()
}

fn scale(clips: usize) {
    let folder = tempfile::tempdir().unwrap();
    let started = Instant::now();
    let db = database(folder.path(), clips);
    println!(
        "{clips} clips, {} stored thumbnails of {PICTURE_BYTES} bytes: database made in {:?}",
        clips.div_ceil(2),
        started.elapsed()
    );

    // What the original reads to compare a list, and what the port reads.
    let started = Instant::now();
    let full = db.get_thumbnail_by_device_address("10.0.0.1");
    let full_time = started.elapsed();
    let full_bytes: usize = full.iter().map(|t| t.data.len()).sum();
    drop(full);
    let started = Instant::now();
    let keys = db.get_thumbnail_keys_by_device_address("10.0.0.1");
    let keys_time = started.elapsed();
    println!(
        "with pictures: {full_time:?}, {} MB of pictures; without: {keys_time:?}",
        full_bytes / 1_000_000
    );
    assert_eq!(keys.len(), clips.div_ceil(2));
    assert!(keys.iter().all(|k| k.data.is_empty()));
    assert_eq!(full_bytes, clips.div_ceil(2) * PICTURE_BYTES);

    // The library on the real database, one connected server.
    let rig = Rig::new();
    rig.database.set_devices(vec![server("A", "10.0.0.1")]);
    let mut services = rig.services();
    services.database = Arc::clone(&db) as Arc<dyn Store>;
    let mut library = LibraryManager::new(services);
    rig.devices.initialize();
    library.pump();
    let device = rig.device(0);
    device.come_up();
    library.pump();
    device.take_calls();
    let shared = Arc::clone(&device) as SharedDevice;

    let list = listing(clips);
    let started = Instant::now();
    library.thumbnail_changed(&list, &shared);
    println!("list compared in {:?}", started.elapsed());
    assert_eq!(library.thumbnail_workers().len(), 1);
    assert_eq!(library.thumbnail_workers()[0].remaining(), clips / 2);

    // Fetch a few, then the same list again, as after a reconnect.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut asked: Vec<String> = Vec::new();
        let mut step = |library: &mut LibraryManager, answer: bool| {
            let calls = device.take_calls();
            assert!(calls.len() <= 1, "two requests out at once: {calls:?}");
            asked.extend(calls);
            if answer {
                device.say(DeviceEvent::ThumbnailRetrieveChanged("PNG".to_string()));
            }
            library.pump();
        };
        for _ in 0..10 {
            tokio::time::advance(Duration::from_millis(2000)).await;
            library.pump();
            step(&mut library, true);
        }
        library.thumbnail_changed(&list, &shared);
        assert_eq!(library.thumbnail_workers().len(), 1);
        for _ in 0..10 {
            tokio::time::advance(Duration::from_millis(2000)).await;
            library.pump();
            step(&mut library, false);
        }
        let unique: HashSet<&String> = asked.iter().collect();
        assert_eq!(unique.len(), asked.len(), "asked twice: {asked:?}");
        assert_eq!(asked.len(), 20);
    });
}

#[test]
fn two_thousand_clips() {
    scale(2_000);
}

#[test]
#[ignore = "the 50,000-clip show: about three minutes and 1 GB of database"]
fn fifty_thousand_clips() {
    scale(50_000);
}
