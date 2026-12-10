//! PERFORMANCE.md P15 on a 2,000-item rundown: every structural edit packs
//! the whole rundown before and after (UndoSnapshot), and undo unpacks one.
//! The original measured 2.35 ms to pack and 1.04 ms to restore its largest
//! real rundown (520 KB on disk); `oracle/perf` times its UndoSnapshot.h on
//! this same rundown. RundownTiming's hard-out read runs on every open.
use std::hint::black_box;

use caspar_common::{rundown_timing, undo_snapshot};
use caspar_perf::{rundown_xml, RUNDOWN_ITEMS, RUNDOWN_PICTURES};
use criterion::{criterion_group, criterion_main, Criterion, Throughput};

fn rundown(c: &mut Criterion) {
    let xml = rundown_xml(RUNDOWN_ITEMS, RUNDOWN_PICTURES);
    let mut group = c.benchmark_group("rundown");
    group.sample_size(20);
    group.throughput(Throughput::Bytes(xml.len() as u64));

    group.bench_function("undo_pack_2000_items", |b| {
        b.iter(|| undo_snapshot::pack(black_box(&xml)))
    });
    let packed = undo_snapshot::pack(&xml);
    assert_eq!(undo_snapshot::unpack(&packed), xml);
    group.bench_function("undo_unpack_2000_items", |b| {
        b.iter(|| undo_snapshot::unpack(black_box(&packed)))
    });
    group.bench_function("hard_out_in_2000_items", |b| {
        b.iter(|| rundown_timing::hard_out_in(black_box(&xml)))
    });
    group.finish();
}

criterion_group!(benches, rundown);
criterion_main!(benches);
