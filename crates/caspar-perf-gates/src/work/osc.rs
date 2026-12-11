//! `osc_50hz_dropped` and `osc_50hz_cpu_ms_per_s`: a server's OSC at 50 Hz
//! into the client's real monitor listener (`caspar_core::osc`, batching
//! every OscRefreshRate = 200 ms, the default) and subscription registry.
//!
//! The load is PERFORMANCE.md P38's 10,000 messages a second: 200 paths
//! (4 channels x 10 layers x 5 paths, as a busy server reports them) sent
//! every 20 ms, in bundles that fit the listener's 4,098-byte receive buffer,
//! from a child process (`perf-gates osc-sender`) so that the sender's CPU is
//! not counted. 60 of the paths are subscribed (P27c's 60 subscriptions).
//!
//! Every message carries the frame number, so the subscribers can tell what
//! reached them. An update counts as lost when
//!
//! * the kernel dropped a datagram for want of buffer space
//!   (`RcvbufErrors` in `/proc/net/snmp`),
//! * a subscriber's last value is not the last frame sent, or
//! * a subscriber saw a frame number go backwards.
//!
//! The CPU figure is this process's user + system time over the sending
//! period, divided by its length: receiving, batching and dispatching.

use std::io::{BufRead, BufReader};
use std::net::UdpSocket;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use caspar_core::interfaces::{OscFactory, OscMonitorListener};
use caspar_core::osc::OscListeners;
use caspar_osc::outbound::OutboundPacketStream;
use caspar_osc::{OscSubscription, OscSubscriptionRegistry, OscValue};

use crate::procstat;

/// Messages per frame.
pub const PATHS: usize = 200;
/// Frames per second.
pub const HZ: u64 = 50;
/// Subscribed paths.
pub const SUBSCRIBED: usize = 60;
/// OscRefreshRate's default, in milliseconds.
pub const BATCH_MS: i32 = 200;
/// The most a datagram may hold and still be read whole by the listener.
const DATAGRAM: usize = caspar_osc::listener::RECEIVE_BUFFER_SIZE - 98;

/// The 200 paths, as a server sends them.
pub fn paths() -> Vec<String> {
    let mut paths = Vec::with_capacity(PATHS);
    for channel in 1..=4 {
        for layer in 1..=10 {
            for leaf in ["file/time", "file/frame", "file/clip", "file/fps", "paused"] {
                paths.push(format!(
                    "/channel/{channel}/stage/layer/{}/{leaf}",
                    layer * 10
                ));
            }
        }
    }
    paths
}

/// The paths subscribed to: an even spread of 60 of them.
pub fn subscribed() -> Vec<String> {
    let all = paths();
    (0..SUBSCRIBED)
        .map(|i| all[i * PATHS / SUBSCRIBED].clone())
        .collect()
}

/// One frame's messages, in bundles small enough for the OSC listener to
/// read each one whole.
pub fn frame_datagrams(paths: &[String], frame: i32) -> Vec<Vec<u8>> {
    let mut datagrams = Vec::new();
    let mut open: Option<OutboundPacketStream> = None;
    for path in paths {
        let stream = open.get_or_insert_with(|| {
            let mut stream = OutboundPacketStream::new(DATAGRAM + 512);
            stream.begin_bundle(1).expect("room for a bundle");
            stream
        });
        stream.begin_message(path.as_bytes()).expect("room");
        stream.int32(frame).expect("room");
        stream.end_message().expect("room");
        if stream.size() > DATAGRAM - 128 {
            if let Some(mut full) = open.take() {
                full.end_bundle().expect("room");
                datagrams.push(full.data().to_vec());
            }
        }
    }
    if let Some(mut last) = open {
        last.end_bundle().expect("room");
        datagrams.push(last.data().to_vec());
    }
    datagrams
}

/// The sender (`perf-gates osc-sender`): `frames` frames to 127.0.0.1:`port`
/// at [`HZ`], on a fixed schedule. Prints `sent <frames>` when done.
pub fn send(port: u16, frames: i32) -> std::io::Result<()> {
    let socket = UdpSocket::bind("127.0.0.1:0")?;
    socket.connect(("127.0.0.1", port))?;
    let paths = paths();
    let period = Duration::from_millis(1000 / HZ);
    let start = Instant::now();
    for frame in 1..=frames {
        let due = start + period * (frame as u32 - 1);
        if let Some(wait) = due.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        for datagram in frame_datagrams(&paths, frame) {
            socket.send(&datagram)?;
        }
    }
    println!("sent {frames}");
    Ok(())
}

#[derive(Default)]
struct Seen {
    last: AtomicI64,
    updates: AtomicU64,
    backwards: AtomicU64,
}

/// What one run measured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outcome {
    /// Updates lost (see the module documentation).
    pub dropped: u64,
    /// CPU milliseconds per second of sending.
    pub cpu_ms_per_s: f64,
    /// Batches the busiest subscriber received.
    pub batches: u64,
}

/// One run of `seconds`, the sender being `program osc-sender`.
pub fn once(program: &Path, seconds: u64) -> Result<Outcome, String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("caspar-core")
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let registry = Arc::new(OscSubscriptionRegistry::new());
    let (listeners, dispatcher) = OscListeners::new(Arc::clone(&registry));
    let monitor = listeners.monitor_listener();
    let dispatcher_task = {
        let _guard = runtime.enter();
        monitor.start(0, BATCH_MS);
        runtime.spawn(dispatcher.run())
    };
    let port = monitor
        .local_addr()
        .ok_or("the OSC monitor listener did not start")?
        .port();

    let seen: Vec<Arc<Seen>> = (0..SUBSCRIBED).map(|_| Arc::default()).collect();
    let _subscriptions: Vec<OscSubscription> = subscribed()
        .iter()
        .zip(&seen)
        .map(|(path, seen)| {
            let seen = Arc::clone(seen);
            OscSubscription::new(&registry, path, move |_, arguments| {
                if let Some(OscValue::Int(frame)) = arguments.first() {
                    let frame = i64::from(*frame);
                    let before = seen.last.swap(frame, Ordering::Relaxed);
                    if frame < before {
                        seen.backwards.fetch_add(1, Ordering::Relaxed);
                    }
                    seen.updates.fetch_add(1, Ordering::Relaxed);
                }
            })
        })
        .collect();

    let frames = (seconds * HZ) as i32;
    let kernel_before = procstat::udp_receive_buffer_errors();
    let cpu_before = procstat::read(None).ok_or("no /proc/self")?;
    let started = Instant::now();
    let mut child = Command::new(program)
        .args(["osc-sender", "--port", &port.to_string()])
        .args(["--frames", &frames.to_string()])
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{}: {e}", program.display()))?;
    let mut said = String::new();
    if let Some(out) = child.stdout.take() {
        let _ = BufReader::new(out).read_line(&mut said);
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let sending = started.elapsed();
    let cpu_after = procstat::read(None).ok_or("no /proc/self")?;
    if !status.success() || said.trim() != format!("sent {frames}") {
        return Err(format!("the OSC sender failed ({status}): {said:?}"));
    }
    // The last batch: one interval, and as long again for the dispatch.
    std::thread::sleep(Duration::from_millis(3 * BATCH_MS as u64));
    let kernel_after = procstat::udp_receive_buffer_errors();

    let mut dropped = match (kernel_before, kernel_after) {
        (Some(a), Some(b)) => b.saturating_sub(a),
        _ => 0,
    };
    let mut batches = 0;
    for s in &seen {
        if s.last.load(Ordering::Relaxed) != i64::from(frames) {
            dropped += 1;
        }
        dropped += s.backwards.load(Ordering::Relaxed);
        batches = batches.max(s.updates.load(Ordering::Relaxed));
    }
    dispatcher_task.abort();
    drop(monitor);
    runtime.shutdown_timeout(Duration::from_secs(1));
    Ok(Outcome {
        dropped,
        cpu_ms_per_s: (cpu_after.cpu_ms - cpu_before.cpu_ms) / sending.as_secs_f64(),
        batches,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_hundred_paths_sixty_subscribed() {
        let all = paths();
        assert_eq!(all.len(), PATHS);
        let mut unique = all.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), PATHS);
        let subs = subscribed();
        assert_eq!(subs.len(), SUBSCRIBED);
        assert!(subs.iter().all(|s| all.contains(s)));
    }

    #[test]
    fn frames_fit_the_receive_buffer_and_carry_every_path() {
        let datagrams = frame_datagrams(&paths(), 1234);
        assert!(datagrams.len() > 1);
        let mut seen = 0;
        for d in &datagrams {
            assert!(
                d.len() <= caspar_osc::listener::RECEIVE_BUFFER_SIZE,
                "{}",
                d.len()
            );
            let (messages, result) =
                caspar_osc::listener::listen_packet(d, std::net::Ipv4Addr::LOCALHOST);
            result.unwrap();
            for m in messages {
                assert_eq!(m.event.arguments, vec![OscValue::Int(1234)]);
                seen += 1;
            }
        }
        assert_eq!(seen, PATHS);
    }
}
