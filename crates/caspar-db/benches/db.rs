//! PERFORMANCE.md P2, P8, P37 and startup: the database on a real file.
//!
//! * a new database built (schema and change scripts), the first thing a
//!   first start does;
//! * settings answered from memory (P8: 210 call sites read them);
//! * the Library refreshed with 10,000 clips and read back (P2 measured the
//!   read at 26-29 ms for 10,000 files);
//! * an unchanged setting written (P37: 0.18 ms per commit).
//!
//! `oracle/perf` times the original DatabaseManager on the same workloads.
use std::hint::black_box;

use caspar_common::{media_listing, timecode};
use caspar_db::{ConfigurationModel, Database, DeviceModel, LibraryModel};
use caspar_perf::{cls_lines, LIBRARY_CLIPS};
use criterion::{criterion_group, criterion_main, BatchSize, Criterion};
use tempfile::TempDir;

const ADDRESS: &str = "10.0.0.1";

fn fresh() -> (TempDir, Database) {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(dir.path().join("database.s3db")).unwrap();
    db.initialize().unwrap();
    (dir, db)
}

fn with_server() -> (TempDir, Database) {
    let (dir, db) = fresh();
    db.insert_device(&DeviceModel::new(
        0,
        "Server A",
        ADDRESS,
        5250,
        "",
        "",
        "Main",
        "2.4.0",
        "No",
        2,
        "1080i5000,1080i5000",
        1,
        0,
    ))
    .unwrap();
    (dir, db)
}

/// The Library rows a 10,000-clip CLS becomes, as LibraryManager builds them.
pub fn library_models() -> Vec<LibraryModel> {
    cls_lines(LIBRARY_CLIPS)
        .iter()
        .map(|l| media_listing::parse_line(l))
        .filter(|e| e.is_valid())
        .map(|e| {
            let tc = if e.has_duration() && e.fps > 0.0 {
                timecode::from_seconds(e.duration_ms as f64 / 1000.0, e.fps, false)
            } else {
                String::new()
            };
            let mut m = LibraryModel::new(0, e.name.clone(), e.name, "Server A", e.kind, 0, tc);
            m.size = e.size_bytes;
            m.timestamp = Some(e.timestamp);
            m
        })
        .collect()
}

fn db(c: &mut Criterion) {
    let mut group = c.benchmark_group("db");
    group.sample_size(10);

    group.bench_function("create_database", |b| {
        b.iter_batched(
            || tempfile::tempdir().unwrap(),
            |dir| {
                let db = Database::open(dir.path().join("database.s3db")).unwrap();
                db.initialize().unwrap();
                (dir, db)
            },
            BatchSize::PerIteration,
        )
    });

    let models = library_models();
    group.bench_function("update_library_media_10k", |b| {
        b.iter_batched(
            with_server,
            |(dir, db)| {
                db.update_library_media(ADDRESS, &[], black_box(&models));
                (dir, db)
            },
            BatchSize::PerIteration,
        )
    });

    let (_dir, db) = with_server();
    db.update_library_media(ADDRESS, &[], &models);
    assert_eq!(db.get_library_media().len(), models.len());
    group.bench_function("get_library_media_10k", |b| {
        b.iter(|| db.get_library_media())
    });

    let names = [
        "AutoPlay",
        "DelayType",
        "ShowThumbnails",
        "LibrarySortBy",
        "OscRefreshRate",
        "Theme",
        "FontSize",
        "StartFullscreen",
        "MarkUsedItems",
        "DisableInAndOutPoints",
    ];
    db.get_configuration_by_name("Theme");
    group.bench_function("get_configuration_by_name_1000", |b| {
        b.iter(|| {
            (0..1000)
                .map(|i| {
                    db.get_configuration_by_name(names[i % names.len()])
                        .value
                        .len()
                })
                .sum::<usize>()
        })
    });

    let current = db.get_configuration_by_name("AutoPlay").value;
    let unchanged = ConfigurationModel::new(0, "AutoPlay", current);
    group.bench_function("update_configuration_unchanged", |b| {
        b.iter(|| db.update_configuration(black_box(&unchanged)))
    });
    group.finish();
}

criterion_group!(benches, db);
criterion_main!(benches);
