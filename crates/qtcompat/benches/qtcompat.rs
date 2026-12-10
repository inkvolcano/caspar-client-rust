//! The Qt behaviours every wire message goes through, timed so a regression in
//! one shows up before it reaches a hot path.
use std::hint::black_box;

use caspar_perf::{cls_lines, LIBRARY_CLIPS};
use criterion::{criterion_group, criterion_main, Criterion, Throughput};

fn qtcompat(c: &mut Criterion) {
    let mut group = c.benchmark_group("qtcompat");

    let values: Vec<f64> = (0..1000).map(|i| i as f64 * 0.137 - 50.0).collect();
    group.throughput(Throughput::Elements(values.len() as u64));
    group.bench_function("fmt_g_1000", |b| {
        b.iter(|| {
            black_box(&values)
                .iter()
                .map(|&v| qtcompat::fmt_g(v))
                .collect::<Vec<_>>()
        })
    });

    let data: Vec<u8> = (0..1_048_576u32).map(|i| (i * 31) as u8).collect();
    group.throughput(Throughput::Bytes(data.len() as u64));
    group.bench_function("checksum_1mib", |b| {
        b.iter(|| qtcompat::checksum(black_box(&data)))
    });

    let names = cls_lines(LIBRARY_CLIPS);
    group.throughput(Throughput::Elements(names.len() as u64 - 1));
    group.bench_function("compare_case_insensitive_10k", |b| {
        b.iter(|| {
            black_box(&names)
                .windows(2)
                .filter(|w| qtcompat::compare_case_insensitive(&w[0], &w[1]).is_lt())
                .count()
        })
    });
    group.finish();
}

criterion_group!(benches, qtcompat);
criterion_main!(benches);
