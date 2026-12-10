//! Differential test against the original (item 180): random serial byte
//! streams through `SerialPortDevice` and through the original
//! `gpio::serial_port_device` (`oracle/gpi/differential_oracle.cpp`), each
//! talking to a scripted GPI box on its own pseudo-terminal.
//!
//! A case is a script for the box and the client: noise (random bytes, level
//! frames, fast toggles on one port, count frames, keep-alive answers, bad
//! terminators, stray bytes that shift the framing), written in random chunks
//! with short pauses; GPI pulse and tally subscriptions set up, replaced and
//! stopped in between; GPO pulses set up and fired (also while the box is
//! gone, and on handles a later set-up expired); port-count questions; and
//! the box going quiet until the client gives up and coming back. The box
//! records every frame the client writes, the client records every edge,
//! tally level, unsubscribed port and connection change it reports, and the
//! calls record what `fire` and the count questions returned. All of it must
//! match.
//!
//! The script keeps the two runs in step without timing guesses: a sentinel
//! tally on port 79 (byte 0x7f, which the noise never contains) marks the end
//! of each burst; the box pads the stream back to a frame boundary first, and
//! answers keep-alives only on a frame boundary so the noise stays framed the
//! same way. GPO frames are compared after the wire has been quiet for 150 ms
//! (counted from the step at the earliest).
//!
//! Three ways to run:
//!
//! * `cargo test -p caspar-gpi --test differential`: runs the committed
//!   `tests/data/differential.cases` and compares with `differential.golden`,
//!   which the oracle wrote.
//! * `GPI_DIFFERENTIAL_WRITE=1`: rewrites `differential.cases` from the fixed
//!   seed (then run `oracle/gpi/differential.sh` to regenerate the golden).
//! * `GPI_ORACLE=oracle/build/gpi/differential_oracle`: generates fresh cases
//!   (`GPI_SEED`, `GPI_CASES`; the seed is random if unset and printed), runs
//!   the oracle on them and compares.
//!
//! `GPI_CASE=<n>` runs one case only and `GPI_TRACE=1` prints each step with
//! the wire so far, for chasing a difference; `GPI_PARALLEL` sets how many
//! cases run at once (both here and in the oracle).
//!
//! Every case of the original is deterministic only because the scripts keep
//! out of two races in it, letting the wire settle first: a set-up right after
//! a `fire` can overtake the pulse (the fire reaches the write queue in two
//! posts, the set-up in one), and a count question is written from the
//! caller's thread, straight into the queue the IO thread is using (no caller
//! in the client asks today). The port queues every write in call order.
//!
//! Left out on purpose, from PORTING.md's deliberate differences: the box
//! never goes away after a port count arrived on that connection (the
//! original terminates), I/O errors are not injected in the first half second
//! (the original never connects again), and GPO switches are not used (the
//! original reads an uninitialised state).
#![cfg(target_os = "linux")]

mod common;

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use caspar_gpi::{DeviceEvent, GpoTrigger, SerialPortDevice, Voltage};

/// The seed the committed cases come from.
const COMMITTED_SEED: u64 = 0x0180_6915;
/// How many committed cases.
const COMMITTED_CASES: usize = 40;
/// The sentinel's byte; the noise never contains it.
const SENTINEL: u8 = 0x7f;
/// `SENTINEL - '0'`.
const SENTINEL_PORT: i32 = 0x7f - 0x30;
/// How long the wire must be quiet before GPO frames are compared.
const SETTLE: Duration = Duration::from_millis(150);

// ---------------------------------------------------------------- generator

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn range(&mut self, lo: usize, hi: usize) -> usize {
        lo + self.below(hi - lo + 1)
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
    /// Any byte but the sentinel.
    fn byte(&mut self) -> u8 {
        loop {
            let b = self.next() as u8;
            if b != SENTINEL {
                return b;
            }
        }
    }
}

/// Bytes the box sends as GPI ports: `0`-`9`, and some the char arithmetic
/// turns into odd port numbers (10, 11, -1, -3, 50, -49).
const PORT_BYTES: &[u8] = b"0123456789:;/-b\xff";

fn level(rng: &mut Rng) -> &'static str {
    if rng.chance(50) {
        "H"
    } else {
        "L"
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// What the generator knows about the stream the box sends on the current
/// connection: where the frames start, and whether a port count came in
/// (the box must not go away then; see the module docs).
#[derive(Default)]
struct Stream {
    pending: Vec<u8>,
    count_known: bool,
}

impl Stream {
    fn push(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.pending.push(b);
            if self.pending.len() == 4 {
                if matches!(self.pending[0], b'i' | b'o') {
                    self.count_known = true;
                }
                self.pending.clear();
            }
        }
    }
    fn misaligned(&self) -> usize {
        self.pending.len()
    }
}

fn noise(rng: &mut Rng) -> Vec<u8> {
    let mut out = Vec::new();
    for _ in 0..rng.range(1, 12) {
        match rng.below(100) {
            0..=44 => {
                let p = rng.pick(PORT_BYTES);
                out.extend([p, rng.pick(b"01"), b'\r', b'\n']);
            }
            45..=59 => {
                // Fast toggles on one port, repeated levels included.
                let p = rng.pick(PORT_BYTES);
                for _ in 0..rng.range(2, 10) {
                    out.extend([p, rng.pick(b"0011x"), b'\r', b'\n']);
                }
            }
            60..=63 => {
                let b = rng.pick(b"io");
                let n = if rng.chance(70) {
                    rng.pick(b"0123456789")
                } else {
                    rng.byte()
                };
                out.extend([b, n, b'\r', b'\n']);
            }
            64..=69 => out.extend(rng.pick::<&[u8]>(&[b"a!\r\n", b"a?\r\n", b"ax\r\n"])),
            70..=77 => {
                // A level frame with the wrong terminator.
                let p = rng.pick(PORT_BYTES);
                out.extend([p, rng.pick(b"01"), rng.byte(), rng.byte()]);
            }
            78..=89 => {
                // Stray bytes: the framing shifts from here on.
                for _ in 0..rng.range(1, 3) {
                    let b = if rng.chance(50) {
                        rng.pick(b"\r\n01")
                    } else {
                        rng.byte()
                    };
                    out.push(b);
                }
            }
            _ => {
                for _ in 0..4 {
                    out.push(rng.byte());
                }
            }
        }
    }
    out
}

/// Writes `bytes` as `send` steps in random chunks, with short pauses.
fn chunks(rng: &mut Rng, bytes: &[u8], out: &mut String) {
    let mut rest = bytes;
    while !rest.is_empty() {
        let n = rng.range(1, 12).min(rest.len());
        let _ = writeln!(out, "send {}", hex(&rest[..n]));
        rest = &rest[n..];
        if rng.chance(20) {
            let _ = writeln!(out, "pause {}", rng.range(0, 3));
        }
    }
}

/// Pads the stream back to a frame boundary and sends the sentinel.
fn sync(rng: &mut Rng, stream: &mut Stream, out: &mut String) {
    let pad = (4 - stream.misaligned()) % 4;
    if pad > 0 {
        let bytes: Vec<u8> = (0..pad).map(|_| rng.byte()).collect();
        stream.push(&bytes);
        let _ = writeln!(out, "send {}", hex(&bytes));
    }
    stream.push(&[SENTINEL, b'0', b'\r', b'\n']);
    out.push_str("sync\n");
}

const GPI_PORTS: &[i32] = &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, -1, -3, 50, -49];
const GPO_PORTS: &[i32] = &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, -1];

fn one_case(rng: &mut Rng, name: usize, out: &mut String) {
    let _ = writeln!(out, "case {name}");
    let reply = |rng: &mut Rng| {
        if rng.chance(80) {
            rng.pick(b"0123456789")
        } else {
            rng.byte()
        }
    };
    let (ri, ro) = (reply(rng), reply(rng));
    let _ = writeln!(out, "reply {} {}", hex(&[ri]), hex(&[ro]));

    let mut slots: Vec<i32> = Vec::new();
    let mut stream = Stream::default();
    // The GPO port with pulses that may still be going since the last settle.
    let mut active: Option<i32> = None;
    let mut drops = 0;

    // Set up before the box has answered, as the client does at start.
    for _ in 0..rng.range(0, 4) {
        let port = rng.pick(GPI_PORTS);
        let kind = if rng.chance(50) {
            "gpi_pulse"
        } else {
            "gpi_tally"
        };
        let _ = writeln!(out, "{kind} {port} {}", level(rng));
    }
    for _ in 0..rng.range(0, 2) {
        let port = rng.pick(GPO_PORTS);
        let _ = writeln!(
            out,
            "gpo {} {port} {} {}",
            slots.len(),
            level(rng),
            rng.range(10, 60)
        );
        slots.push(port);
    }
    out.push_str("connect\nsettle\n");

    let gpo_setup = |rng: &mut Rng, slots: &mut Vec<i32>, out: &mut String| {
        let port = if !slots.is_empty() && rng.chance(30) {
            // Again on a port in use: the older handle expires.
            rng.pick(slots)
        } else {
            rng.pick(GPO_PORTS)
        };
        let _ = writeln!(
            out,
            "gpo {} {port} {} {}",
            slots.len(),
            level(rng),
            rng.range(10, 60)
        );
        slots.push(port);
        out.push_str("settle\n");
    };

    for _ in 0..rng.range(6, 18) {
        match rng.below(100) {
            0..=39 => {
                let bytes = noise(rng);
                stream.push(&bytes);
                chunks(rng, &bytes, out);
                sync(rng, &mut stream, out);
            }
            40..=54 => {
                let port = rng.pick(GPI_PORTS);
                match rng.below(3) {
                    0 => {
                        let _ = writeln!(out, "gpi_pulse {port} {}", level(rng));
                    }
                    1 => {
                        let _ = writeln!(out, "gpi_tally {port} {}", level(rng));
                    }
                    _ => {
                        let _ = writeln!(out, "gpi_stop {port}");
                    }
                }
            }
            55..=64 => {
                if active.take().is_some() {
                    out.push_str("settle\n");
                }
                gpo_setup(rng, &mut slots, out);
            }
            65..=82 if !slots.is_empty() => {
                let slot = rng.below(slots.len());
                if active.is_some_and(|p| p != slots[slot]) {
                    out.push_str("settle\n");
                }
                active = Some(slots[slot]);
                for _ in 0..rng.range(1, 3) {
                    let _ = writeln!(out, "fire {slot}");
                }
            }
            83..=90 => {
                // The question is a frame on the wire too: not while a
                // pulse may be going.
                if active.take().is_some() {
                    out.push_str("settle\n");
                }
                let kind = if rng.chance(50) { "gpi" } else { "gpo" };
                let _ = writeln!(out, "count {kind}");
                if stream.misaligned() != 0 {
                    unreachable!("counts are asked on a frame boundary");
                }
                stream.count_known = true;
            }
            91..=99 if drops < 2 && !stream.count_known => {
                drops += 1;
                if active.take().is_some() {
                    out.push_str("settle\n");
                }
                if rng.chance(40) {
                    // Half a frame the lost connection never finishes.
                    let bytes: Vec<u8> = (0..rng.range(1, 3))
                        .map(|_| {
                            if rng.chance(50) {
                                rng.pick(PORT_BYTES)
                            } else {
                                rng.byte()
                            }
                        })
                        .collect();
                    let _ = writeln!(out, "send {}\npause 50", hex(&bytes));
                }
                out.push_str("drop\n");
                // While the box is gone: queued pulses and set-ups. A fire
                // reaches the original's queue in two hops (post, then the
                // writer's post), so a set-up right after it can overtake
                // it; the settle gives the original time to queue it.
                let mut fired = false;
                for _ in 0..rng.range(0, 2) {
                    if !slots.is_empty() && rng.chance(70) {
                        let _ = writeln!(out, "fire {}", rng.below(slots.len()));
                        fired = true;
                    } else {
                        if std::mem::take(&mut fired) {
                            out.push_str("settle\n");
                        }
                        gpo_setup(rng, &mut slots, out);
                    }
                }
                out.push_str("restore\nsettle\n");
                stream = Stream::default();
            }
            _ => {}
        }
    }
    if active.is_some() {
        out.push_str("settle\n");
    }
    sync(rng, &mut stream, out);
    out.push_str("settle\nend\n");
}

fn generate(seed: u64, count: usize) -> String {
    let mut rng = Rng(seed);
    let mut out = format!("# caspar-gpi differential cases, seed {seed:x}\n");
    for i in 0..count {
        one_case(&mut rng, i, &mut out);
    }
    out
}

// ---------------------------------------------------------------- the box

struct Case {
    name: String,
    steps: Vec<Vec<String>>,
}

fn parse_cases(text: &str) -> Vec<Case> {
    let mut cases: Vec<Case> = Vec::new();
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let step: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        match step[0].as_str() {
            "case" => cases.push(Case {
                name: step[1].clone(),
                steps: Vec::new(),
            }),
            "end" => {}
            _ => cases.last_mut().unwrap().steps.push(step),
        }
    }
    cases
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn escape(bytes: &[u8]) -> String {
    let mut out = String::new();
    for &b in bytes {
        if (0x21..0x7f).contains(&b) && b != b'\\' {
            out.push(b as char);
        } else {
            let _ = write!(out, "\\x{b:02x}");
        }
    }
    out
}

struct Log {
    wire: Vec<String>,
    events: Vec<String>,
    calls: Vec<String>,
    last_wire: Instant,
    answering: bool,
    owe_ack: bool,
    stopping: bool,
    /// Bytes the box sent on this connection.
    sent: usize,
    reply_i: u8,
    reply_o: u8,
}

struct Shared {
    name: String,
    log: Mutex<Log>,
    cv: Condvar,
    master: Arc<File>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Log> {
        self.log.lock().unwrap()
    }
    fn wait(&self, what: &str, pred: impl Fn(&Log) -> bool) {
        let log = self.lock();
        let (log, timeout) = self
            .cv
            .wait_timeout_while(log, Duration::from_secs(20), |l| !pred(l))
            .unwrap();
        assert!(
            !timeout.timed_out(),
            "case {}: timed out waiting for {what}; wire {:?}, events {:?}",
            self.name,
            log.wire,
            log.events
        );
    }
    fn event(&self, line: String) {
        self.lock().events.push(line);
        self.cv.notify_all();
    }
    /// Under the lock: the box writes, and pays a keep-alive answer it owes
    /// once the stream is back on a frame boundary.
    fn raw_write(&self, log: &mut Log, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let mut master: &File = &self.master;
        assert_eq!(master.write(bytes).ok(), Some(bytes.len()), "box write");
        log.sent += bytes.len();
        if log.sent.is_multiple_of(4) && log.owe_ack {
            log.owe_ack = false;
            assert_eq!(master.write(b"a!\r\n").ok(), Some(4), "box write");
            log.sent += 4;
        }
    }
}

fn count(events: &[String], text: &str) -> usize {
    events.iter().filter(|e| *e == text).count()
}

fn box_thread(shared: Arc<Shared>) {
    let mut reader: &File = &shared.master;
    let mut buf = [0u8; 4];
    let mut have = 0usize;
    loop {
        if shared.lock().stopping {
            return;
        }
        let n = match reader.read(&mut buf[have..]) {
            Ok(n) if n > 0 => n,
            // EIO while the client has the port closed; EAGAIN when idle.
            _ => {
                have = 0;
                std::thread::sleep(Duration::from_millis(1));
                continue;
            }
        };
        have += n;
        if have < 4 {
            continue;
        }
        have = 0;
        let mut log = shared.lock();
        let ends = buf[2..] == *b"\r\n";
        let two = escape(if ends { &buf[..2] } else { &buf[..] });
        if two == "a?" {
            if log.answering {
                // Answer only between frames, so the noise stays framed.
                if log.sent.is_multiple_of(4) {
                    shared.raw_write(&mut log, b"a!\r\n");
                } else {
                    log.owe_ack = true;
                }
            }
            continue;
        }
        log.wire.push(two.clone());
        log.last_wire = Instant::now();
        shared.cv.notify_all();
        if two == "i?" || two == "o?" {
            let n = if two == "i?" {
                log.reply_i
            } else {
                log.reply_o
            };
            assert_eq!(
                log.sent % 4,
                0,
                "case {}: count asked off a frame boundary",
                shared.name
            );
            shared.raw_write(&mut log, &[buf[0], n, b'\r', b'\n']);
        }
    }
}

fn voltage(s: &str) -> Voltage {
    if s == "H" {
        Voltage::High
    } else {
        Voltage::Low
    }
}

/// Runs one case against the port and prints it the way the oracle does.
fn run_case(case: &Case) -> String {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let _guard = rt.enter();
    let (master, path) = common::open_pty();
    let shared = Arc::new(Shared {
        name: case.name.clone(),
        log: Mutex::new(Log {
            wire: Vec::new(),
            events: Vec::new(),
            calls: Vec::new(),
            last_wire: Instant::now(),
            answering: true,
            owe_ack: false,
            stopping: false,
            sent: 0,
            reply_i: b'0',
            reply_o: b'0',
        }),
        cv: Condvar::new(),
        master,
    });
    let boxed = {
        let shared = shared.clone();
        std::thread::spawn(move || box_thread(shared))
    };

    let (device, mut events) = SerialPortDevice::create(&path, 115200);
    {
        let shared = shared.clone();
        rt.spawn(async move {
            while let Some(event) = events.recv().await {
                shared.event(match event {
                    DeviceEvent::Connection(on) => format!("connection {}", u8::from(on)),
                    DeviceEvent::GpiPulse { port } => format!("gpi {port}"),
                    DeviceEvent::GpiTally { port, on } => format!("tally {port} {}", u8::from(on)),
                    DeviceEvent::UnsubscribedGpi { port } => format!("unsubscribed {port}"),
                });
            }
        });
    }
    device.setup_gpi_tally(SENTINEL_PORT, Voltage::Low);

    let mut slots: Vec<GpoTrigger> = Vec::new();
    let (mut connected, mut disconnected, mut sentinels) = (0, 1, 0);
    let mut sentinel_level = false;
    // GPI_TRACE=1: print each step with the wire so far.
    let trace = std::env::var_os("GPI_TRACE").is_some();
    for step in &case.steps {
        if trace {
            eprintln!(
                "{} {} (wire {:?})",
                case.name,
                step.join(" "),
                shared.lock().wire
            );
        }
        let arg = |i: usize| step[i].as_str();
        let int = |i: usize| step[i].parse::<i32>().unwrap();
        match arg(0) {
            "reply" => {
                let mut log = shared.lock();
                log.reply_i = unhex(arg(1))[0];
                log.reply_o = unhex(arg(2))[0];
            }
            "gpi_pulse" => device.setup_gpi_pulse(int(1), voltage(arg(2))),
            "gpi_tally" => device.setup_gpi_tally(int(1), voltage(arg(2))),
            "gpi_stop" => device.stop_gpi(int(1)),
            "gpo" => {
                assert_eq!(int(1) as usize, slots.len(), "slots in order");
                slots.push(device.setup_gpo_pulse(int(2), voltage(arg(3)), int(4) as u64));
            }
            "fire" => {
                let result = match slots[int(1) as usize].fire() {
                    Ok(()) => "ok",
                    Err(_) => "expired",
                };
                shared
                    .lock()
                    .calls
                    .push(format!("fire {} {result}", arg(1)));
            }
            "connect" => {
                connected += 1;
                shared.wait("connection", |l| {
                    count(&l.events, "connection 1") >= connected
                });
            }
            "send" => {
                let bytes = unhex(arg(1));
                let mut log = shared.lock();
                shared.raw_write(&mut log, &bytes);
            }
            "pause" => std::thread::sleep(Duration::from_millis(int(1) as u64)),
            "sync" => {
                sentinel_level = !sentinel_level;
                {
                    let mut log = shared.lock();
                    assert_eq!(
                        log.sent % 4,
                        0,
                        "case {}: sync off a frame boundary",
                        case.name
                    );
                    shared.raw_write(
                        &mut log,
                        &[SENTINEL, b'0' + u8::from(sentinel_level), b'\r', b'\n'],
                    );
                }
                sentinels += 1;
                let prefix = format!("tally {SENTINEL_PORT} ");
                shared.wait("sentinel", |l| {
                    l.events.iter().filter(|e| e.starts_with(&prefix)).count() >= sentinels
                });
            }
            "settle" => {
                // Quiet for SETTLE, counted from now at the earliest: a
                // frame asked for just now may not have been written yet.
                let start = Instant::now();
                while shared.lock().last_wire.max(start).elapsed() < SETTLE {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            "count" => {
                let n = if arg(1) == "gpi" {
                    rt.block_on(device.num_gpi_ports())
                } else {
                    rt.block_on(device.num_gpo_ports())
                };
                shared.lock().calls.push(format!("count {} {n}", arg(1)));
            }
            "drop" => {
                {
                    let mut log = shared.lock();
                    log.answering = false;
                    log.owe_ack = false;
                }
                disconnected += 1;
                shared.wait("disconnect", |l| {
                    count(&l.events, "connection 0") >= disconnected
                });
            }
            "restore" => {
                {
                    let mut log = shared.lock();
                    log.answering = true;
                    log.sent = 0;
                }
                connected += 1;
                shared.wait("reconnect", |l| {
                    count(&l.events, "connection 1") >= connected
                });
            }
            other => panic!("unknown step {other}"),
        }
    }
    rt.block_on(device.shutdown());
    shared.lock().stopping = true;
    boxed.join().unwrap();
    drop(slots);

    let log = shared.lock();
    let mut out = format!("case {}\n[wire]\n", case.name);
    for (title, lines) in [
        ("", &log.wire),
        ("[events]\n", &log.events),
        ("[calls]\n", &log.calls),
    ] {
        out += title;
        for line in lines {
            out += line;
            out.push('\n');
        }
    }
    out
}

/// Runs the cases a few at a time; each has its own pty, device and box.
///
/// `GPI_CASE=<name>` runs only that case (for chasing a difference).
fn run_all(cases: &[Case]) -> Vec<Option<String>> {
    let only = std::env::var("GPI_CASE").ok();
    let parallel = std::env::var("GPI_PARALLEL")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get().max(4)));
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<String>>> = Mutex::new(vec![None; cases.len()]);
    std::thread::scope(|s| {
        for _ in 0..parallel {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                if i >= cases.len() {
                    return;
                }
                if only.as_ref().is_some_and(|o| *o != cases[i].name) {
                    continue;
                }
                let out = run_case(&cases[i]);
                results.lock().unwrap()[i] = Some(out);
            });
        }
    });
    results.into_inner().unwrap()
}

/// Splits the oracle's output into its cases.
fn split_golden(golden: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in golden.lines() {
        if line.starts_with("case ") {
            out.push(String::new());
        }
        let last = out.last_mut().expect("golden starts with a case");
        last.push_str(line);
        last.push('\n');
    }
    out
}

/// Compares case by case; returns how many lines matched.
fn compare(cases: &[Case], got: &[Option<String>], golden: &str) -> usize {
    let want = split_golden(golden);
    assert_eq!(
        want.len(),
        cases.len(),
        "the golden has another number of cases"
    );
    let mut lines = 0;
    let mut kinds = BTreeSet::new();
    for ((case, got), want) in cases.iter().zip(got).zip(&want) {
        let Some(got) = got else { continue };
        if got != want {
            let script: Vec<String> = case.steps.iter().map(|s| s.join(" ")).collect();
            panic!(
                "case {} differs\nscript:\n{}\noriginal:\n{want}\nport:\n{got}",
                case.name,
                script.join("\n"),
            );
        }
        lines += want.lines().count();
        for line in want.lines() {
            kinds.insert(line.split(' ').next().unwrap_or_default().to_owned());
        }
    }
    // Each kind of report must have come up somewhere.
    if got.iter().any(Option::is_none) {
        return lines;
    }
    for kind in [
        "gpi",
        "tally",
        "unsubscribed",
        "connection",
        "fire",
        "count",
    ] {
        assert!(kinds.contains(kind), "no {kind} line in any case");
    }
    lines
}

fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

#[test]
fn committed_cases_match_the_original() {
    let generated = generate(COMMITTED_SEED, COMMITTED_CASES);
    if std::env::var_os("GPI_DIFFERENTIAL_WRITE").is_some() {
        std::fs::write(data("differential.cases"), &generated).unwrap();
    }
    let committed = std::fs::read_to_string(data("differential.cases")).unwrap();
    assert!(
        committed == generated,
        "differential.cases is not what the generator writes: run with GPI_DIFFERENTIAL_WRITE=1, \
         then oracle/gpi/differential.sh"
    );
    let golden = std::fs::read_to_string(data("differential.golden")).unwrap();
    let cases = parse_cases(&committed);
    let got = run_all(&cases);
    let lines = compare(&cases, &got, &golden);
    assert!(
        lines > 1_000 || std::env::var_os("GPI_CASE").is_some(),
        "only {lines} lines compared"
    );
}

/// Fresh random cases against the built oracle; skipped unless `GPI_ORACLE`
/// names it.
#[test]
fn fresh_cases_match_the_original() {
    let Some(oracle) = std::env::var_os("GPI_ORACLE") else {
        eprintln!("GPI_ORACLE not set; skipped");
        return;
    };
    if !std::path::Path::new(&oracle).exists() {
        eprintln!("GPI_ORACLE {oracle:?} was not built; skipped");
        return;
    }
    let seed = std::env::var("GPI_SEED")
        .ok()
        .map(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16).unwrap())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos() as u64
        });
    let count = std::env::var("GPI_CASES")
        .ok()
        .map(|s| s.parse().unwrap())
        .unwrap_or(100);
    eprintln!("GPI_SEED={seed:x} GPI_CASES={count}");
    let text = generate(seed, count);
    let path = std::env::temp_dir().join(format!("gpi-differential-{seed:x}.cases"));
    std::fs::write(&path, &text).unwrap();
    let output = std::process::Command::new(oracle)
        .arg(&path)
        .output()
        .unwrap();
    assert!(output.status.success(), "oracle failed: {output:?}");
    let cases = parse_cases(&text);
    let got = run_all(&cases);
    compare(&cases, &got, &String::from_utf8(output.stdout).unwrap());
    std::fs::remove_file(path).ok();
}
