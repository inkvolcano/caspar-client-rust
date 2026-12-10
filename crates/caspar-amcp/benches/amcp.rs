//! PERFORMANCE.md P20: a big reply from bytes to the Library's media list.
//!
//! The C++ client measured AMCP/RRUP line parsing at 41 ms for 40,000 lines
//! (20 ms with offset-based framing) and left it, since Qt 6 trims a string's
//! front cheaply. The same reply is timed here, and the same loop in the
//! original by `oracle/perf`, on the same machine; `docs/performance.md`
//! compares them.
use std::hint::black_box;

use caspar_amcp::{notify, LineDecoder, ReplyParser};
use caspar_perf::{cls_reply, AMCP_LINES, LIBRARY_CLIPS, SOCKET_READ};
use criterion::{criterion_group, criterion_main, BatchSize, Criterion, Throughput};

/// `readMessage` + `parseLine`: every read framed into lines and fed to the
/// reply state machine. Returns the replies so nothing is optimised away.
fn frame_and_parse(bytes: &[u8], read: usize) -> Vec<caspar_amcp::Reply> {
    let mut decoder = LineDecoder::new();
    let mut parser = ReplyParser::new();
    let mut replies = Vec::new();
    for chunk in bytes.chunks(read) {
        for line in decoder.push(chunk) {
            if let Some(reply) = parser.feed_line(&line) {
                replies.push(reply);
            }
        }
    }
    replies
}

fn amcp(c: &mut Criterion) {
    let mut group = c.benchmark_group("amcp");
    group.sample_size(20);

    let big = cls_reply(AMCP_LINES);
    group.throughput(Throughput::Elements(AMCP_LINES as u64));
    group.bench_function("cls_40k_lines_parse_64k_reads", |b| {
        b.iter(|| frame_and_parse(black_box(&big), SOCKET_READ))
    });
    group.bench_function("cls_40k_lines_parse_one_read", |b| {
        b.iter(|| frame_and_parse(black_box(&big), big.len()))
    });

    // CasparDevice::sendNotification on top: every line parsed into an entry
    // and given its timecode, as a Library refresh does.
    let library = cls_reply(LIBRARY_CLIPS);
    group.throughput(Throughput::Elements(LIBRARY_CLIPS as u64));
    group.bench_function("cls_10k_clips_to_media_list", |b| {
        b.iter(|| {
            let replies = frame_and_parse(black_box(&library), SOCKET_READ);
            replies.iter().map(notify::interpret).collect::<Vec<_>>()
        })
    });
    let reply = frame_and_parse(&library, SOCKET_READ).remove(0);
    group.bench_function("cls_10k_clips_interpret_only", |b| {
        b.iter_batched(
            || reply.clone(),
            |r| notify::interpret(&r),
            BatchSize::LargeInput,
        )
    });
    group.finish();
}

criterion_group!(benches, amcp);
criterion_main!(benches);
