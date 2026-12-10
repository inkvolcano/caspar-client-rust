//! PERFORMANCE.md P11b: a 1080p NDI frame scaled to a 480x270 viewer tile on
//! the receiver's thread. The original measured `QImage::scaled` there at
//! 4.2 ms; `oracle/perf` times `QImage::scaled` on this same frame.
use std::hint::black_box;

use caspar_ndi::scale::{scale_pixels, scaled_size, TransformationMode};
use caspar_perf::frame_1080p;
use criterion::{criterion_group, criterion_main, Criterion};

fn scale(c: &mut Criterion) {
    let frame = frame_1080p();
    let (w, h) = scaled_size(1920, 1080, 480, 270).unwrap();
    let mut group = c.benchmark_group("ndi");
    group.sample_size(20);
    for (id, mode) in [
        ("scale_1080p_to_480x270_smooth", TransformationMode::Smooth),
        ("scale_1080p_to_480x270_fast", TransformationMode::Fast),
    ] {
        group.bench_function(id, |b| {
            b.iter(|| scale_pixels(black_box(&frame), 1920, 1080, w as usize, h as usize, mode))
        });
    }
    group.finish();
}

criterion_group!(benches, scale);
criterion_main!(benches);
