//! PERFORMANCE.md P4: the Library at 10,000 clips.
//!
//! The C++ client measured sorting 10,000 clips by length at 407 ms with keys
//! rebuilt per comparison and 26 ms with keys built once
//! (`LibraryWidget::applySort`). The keyed sort is timed here for every order,
//! with the `MediaListing` parse and the `Timecode` formatting a refresh does;
//! `oracle/perf` times the same in the original.
use std::hint::black_box;

use caspar_common::media_listing::{self, Entry, SortBy};
use caspar_common::timecode;
use caspar_perf::{cls_lines, library_timecodes, LIBRARY_CLIPS};
use criterion::{criterion_group, criterion_main, Criterion, Throughput};

/// `LibraryWidget::applySort`: one key per row, a stable sort over the keys,
/// then the rows in the new order (here, their indices).
fn apply_sort(rows: &[(Entry, String)], sort: SortBy) -> Vec<usize> {
    let mut keyed: Vec<(Entry, usize)> = rows
        .iter()
        .enumerate()
        .map(|(i, (entry, timecode))| {
            let key = Entry {
                name: entry.name.clone(),
                size_bytes: entry.size_bytes,
                timestamp: entry.timestamp.clone(),
                duration_ms: media_listing::ms_from_timecode(timecode),
                ..Entry::default()
            };
            (key, i)
        })
        .collect();
    keyed.sort_by(|l, r| media_listing::ordering(&l.0, &r.0, sort));
    keyed.into_iter().map(|(_, i)| i).collect()
}

fn library(c: &mut Criterion) {
    let lines = cls_lines(LIBRARY_CLIPS);
    let timecodes = library_timecodes(LIBRARY_CLIPS);

    let mut group = c.benchmark_group("library");
    group.sample_size(20);
    group.throughput(Throughput::Elements(LIBRARY_CLIPS as u64));

    group.bench_function("parse_10k_cls_lines", |b| {
        b.iter(|| {
            black_box(&lines)
                .iter()
                .map(|l| media_listing::parse_line(l))
                .collect::<Vec<_>>()
        })
    });

    let entries: Vec<Entry> = lines.iter().map(|l| media_listing::parse_line(l)).collect();
    group.bench_function("timecode_10k_from_seconds", |b| {
        b.iter(|| {
            black_box(&entries)
                .iter()
                .filter(|e| e.has_duration() && e.fps > 0.0)
                .map(|e| timecode::from_seconds(e.duration_ms as f64 / 1000.0, e.fps, false))
                .collect::<Vec<_>>()
        })
    });

    let rows: Vec<(Entry, String)> = entries.into_iter().zip(timecodes).collect();
    for sort in [
        SortBy::Name,
        SortBy::Newest,
        SortBy::Largest,
        SortBy::Longest,
    ] {
        group.bench_function(format!("sort_10k_by_{}", sort.to_key()), |b| {
            b.iter(|| apply_sort(black_box(&rows), sort))
        });
    }
    group.finish();
}

criterion_group!(benches, library);
criterion_main!(benches);
