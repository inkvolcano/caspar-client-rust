//! Differential test of the OSC codec against oscpack (work item 167).
//!
//! Random OSC messages and bundles (every type tag, nested bundles and arrays,
//! padding edge cases, truncated and corrupted input), random
//! `OutboundPacketStream` op sequences (including misuse and tiny buffers) and
//! random `OscSender::send` calls go through caspar-osc and through
//! `oracle/osc/differential.cpp`, which runs oscpack at the commit the client
//! pins and the original `src/Osc/OscSender.cpp`. For every case the decoded
//! values, the encoded bytes and the rejections (with oscpack's reason) must
//! be the same.
//!
//! Three ways to run it:
//!
//! - `corpus_matches_the_oracle` (every `cargo test`): the committed corpus,
//!   `tests/data/differential.txt`, against the oracle's answers in
//!   `differential.golden`. No C++ needed.
//! - `live` (ignored): `oracle/osc/differential.sh <client>` builds the oracle
//!   and runs fresh random cases through both sides. `CASPAR_OSC_DIFF_CASES`
//!   sets how many (default 20,000), `CASPAR_OSC_DIFF_SEED` replays a run.
//! - `bless` (ignored): `BLESS=1 oracle/osc/differential.sh <client>` rewrites
//!   the corpus from the fixed seed.
//!
//! Case and answer formats are described at the top of the oracle source.
//! The one deliberate difference (oscpack hangs on a bundle element size of
//! 0xFFFFFFFC, see DIFFERENCES.md) is accepted where the oracle says HANG.

use std::io::{BufRead, BufReader, Write};
use std::net::Ipv4Addr;
use std::process::{Command, Stdio};

use caspar_osc::listener::listen_packet;
use caspar_osc::outbound::{OutboundPacketStream, StreamError};
use caspar_osc::packet::{process_packet, Argument};
use caspar_osc::sender::encode;
use caspar_osc::OscValue;

/// The committed corpus is generated from this seed.
const CORPUS_SEED: u64 = 0x0C5C_167D_1FF0_0001;
const CORPUS_DECODE: usize = 1200;
const CORPUS_ENCODE: usize = 400;
const CORPUS_SEND: usize = 250;

/// Cases the random corpus may miss, kept at its end.
const PINNED: &[&str] = &[
    // oscpack spins for ever: bundle element size 0xFFFFFFFC.
    "D 2362756e646c65000000000000000001fffffffc00000000",
    // The same after a good element (the port checks the whole bundle first).
    "D 2362756e646c650000000000000000010000000c2f6100002c69000000000001fffffffc00000000",
    // A blob past the end and then another blob: oscpack reads the second
    // size about 2.5 GB past the datagram and the client crashes (found by
    // `live`, seed 1).
    "D 5b343648e282ac67412e5522257a00002c46736262726d62000000b73e520121a0de22c20000000000000012970f6b10fedee0475714b594ce8c3076b1190000",
    // The smallest form of it.
    "D 2f6100002c626200800000000000000000000000",
];

fn corpus() -> Vec<String> {
    let mut cases = generate(CORPUS_SEED, CORPUS_DECODE, CORPUS_ENCODE, CORPUS_SEND);
    cases.extend(PINNED.iter().map(|c| (*c).to_owned()));
    cases
}

// ------------------------------------------------------------------ random

/// splitmix64: small, deterministic, and the same on every platform.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
    fn u32(&mut self) -> u32 {
        self.next() as u32
    }
}

const EDGE_U32: &[u32] = &[
    0,
    1,
    2,
    3,
    4,
    5,
    7,
    8,
    12,
    16,
    0x7F,
    0x80,
    0xFF,
    0x100,
    0x7FFF_FFFF,
    0x8000_0000,
    0xFFFF_FFF8,
    0xFFFF_FFFF,
];

fn edge_i64(rng: &mut Rng) -> i64 {
    match rng.below(4) {
        0 => rng.pick(&[0, 1, -1, i64::MIN, i64::MAX, i64::from(i32::MIN), 1 << 40]),
        1 => i64::from(rng.u32() as i32),
        _ => rng.next() as i64,
    }
}

fn edge_i32(rng: &mut Rng) -> i32 {
    match rng.below(3) {
        0 => rng.pick(&[0, 1, -1, i32::MIN, i32::MAX, 255, -128]),
        _ => rng.u32() as i32,
    }
}

fn edge_f64_bits(rng: &mut Rng) -> u64 {
    match rng.below(4) {
        0 => rng.pick(&[
            0.0f64.to_bits(),
            (-0.0f64).to_bits(),
            f64::INFINITY.to_bits(),
            f64::NEG_INFINITY.to_bits(),
            f64::NAN.to_bits(),
            0x7FF4_0000_0000_0001, // signalling NaN
            1,                     // smallest subnormal
            f64::MAX.to_bits(),
            0.1f64.to_bits(),
            1e300f64.to_bits(),
        ]),
        1 => (rng.below(2_000_000) as f64 / 1000.0 - 1000.0).to_bits(),
        _ => rng.next(),
    }
}

fn edge_f32_bits(rng: &mut Rng) -> u32 {
    match rng.below(4) {
        0 => rng.pick(&[
            0.0f32.to_bits(),
            (-0.0f32).to_bits(),
            f32::INFINITY.to_bits(),
            f32::NEG_INFINITY.to_bits(),
            f32::NAN.to_bits(),
            0x7FA0_0001, // signalling NaN
            1,
            f32::MAX.to_bits(),
            0.1f32.to_bits(),
        ]),
        1 => (rng.below(200_000) as f32 / 100.0 - 1000.0).to_bits(),
        _ => rng.u32(),
    }
}

/// A length that is often next to a four byte boundary.
fn edge_len(rng: &mut Rng, max: usize) -> usize {
    if rng.chance(60) {
        let base = 4 * rng.below(max / 4 + 1);
        (base + rng.pick(&[0usize, 1, 2, 3]))
            .min(max)
            .saturating_sub(rng.below(2))
    } else {
        rng.below(max + 1)
    }
}

/// Bytes without NUL: path-like text, UTF-8 of any plane, or raw bytes.
fn text_bytes(rng: &mut Rng, max: usize) -> Vec<u8> {
    let len = edge_len(rng, max);
    let mut out = Vec::with_capacity(len);
    match rng.below(4) {
        0 => {
            const PATH: &[u8] = b"/channel/1/stage/layer/10/file/time/control/abc";
            while out.len() < len {
                out.push(rng.pick(PATH));
            }
        }
        1 => {
            while out.len() < len {
                let c = match rng.below(4) {
                    0 => rng.pick(&['é', 'ß', '€', '日', '😀', '\u{FEFF}', '\u{10FFFF}', 'Ω']),
                    _ => char::from(rng.below(0x5F) as u8 + 0x20),
                };
                let mut buf = [0; 4];
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
            out.truncate(len); // may cut a sequence: invalid UTF-8 on purpose
        }
        _ => {
            while out.len() < len {
                out.push(rng.below(255) as u8 + 1);
            }
        }
    }
    out
}

fn any_bytes(rng: &mut Rng, max: usize) -> Vec<u8> {
    let len = edge_len(rng, max);
    (0..len).map(|_| rng.next() as u8).collect()
}

// ------------------------------------------------------------- stream ops

/// One `OutboundPacketStream` operation, as the oracle spells it.
#[derive(Clone, Debug)]
enum Op {
    BeginBundle(u64),
    EndBundle,
    BeginMessage(Vec<u8>),
    EndMessage,
    Bool(bool),
    Nil,
    Infinitum,
    ArrayBegin,
    ArrayEnd,
    Int32(i32),
    Float(u32),
    Char(i8),
    Rgba(u32),
    Midi(u32),
    Int64(i64),
    TimeTag(u64),
    Double(u64),
    Str(Vec<u8>),
    Symbol(Vec<u8>),
    Blob(Vec<u8>),
}

fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        "-".to_owned()
    } else {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }
}

fn unhex(text: &str) -> Vec<u8> {
    if text == "-" {
        return Vec::new();
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

impl Op {
    fn spell(&self) -> String {
        match self {
            Op::BeginBundle(t) => format!("{{:{t:x}"),
            Op::EndBundle => "}".into(),
            Op::BeginMessage(a) => format!("M:{}", hex(a)),
            Op::EndMessage => ".".into(),
            Op::Bool(true) => "T".into(),
            Op::Bool(false) => "F".into(),
            Op::Nil => "N".into(),
            Op::Infinitum => "I".into(),
            Op::ArrayBegin => "[".into(),
            Op::ArrayEnd => "]".into(),
            Op::Int32(v) => format!("i:{v}"),
            Op::Float(b) => format!("f:{b:x}"),
            Op::Char(c) => format!("c:{c}"),
            Op::Rgba(v) => format!("r:{v:x}"),
            Op::Midi(v) => format!("m:{v:x}"),
            Op::Int64(v) => format!("h:{v}"),
            Op::TimeTag(v) => format!("t:{v:x}"),
            Op::Double(b) => format!("d:{b:x}"),
            Op::Str(s) => format!("s:{}", hex(s)),
            Op::Symbol(s) => format!("S:{}", hex(s)),
            Op::Blob(b) => format!("b:{}", hex(b)),
        }
    }

    fn parse(token: &str) -> Op {
        let arg = token.get(2..).unwrap_or("");
        match token {
            "}" => Op::EndBundle,
            "." => Op::EndMessage,
            "T" => Op::Bool(true),
            "F" => Op::Bool(false),
            "N" => Op::Nil,
            "I" => Op::Infinitum,
            "[" => Op::ArrayBegin,
            "]" => Op::ArrayEnd,
            _ => match &token[..2] {
                "{:" => Op::BeginBundle(u64::from_str_radix(arg, 16).unwrap()),
                "M:" => Op::BeginMessage(unhex(arg)),
                "i:" => Op::Int32(arg.parse().unwrap()),
                "f:" => Op::Float(u32::from_str_radix(arg, 16).unwrap()),
                "c:" => Op::Char(arg.parse().unwrap()),
                "r:" => Op::Rgba(u32::from_str_radix(arg, 16).unwrap()),
                "m:" => Op::Midi(u32::from_str_radix(arg, 16).unwrap()),
                "h:" => Op::Int64(arg.parse().unwrap()),
                "t:" => Op::TimeTag(u64::from_str_radix(arg, 16).unwrap()),
                "d:" => Op::Double(u64::from_str_radix(arg, 16).unwrap()),
                "s:" => Op::Str(unhex(arg)),
                "S:" => Op::Symbol(unhex(arg)),
                "b:" => Op::Blob(unhex(arg)),
                _ => panic!("unknown op {token}"),
            },
        }
    }

    fn apply(&self, s: &mut OutboundPacketStream) -> Result<(), StreamError> {
        match self {
            Op::BeginBundle(t) => s.begin_bundle(*t),
            Op::EndBundle => s.end_bundle(),
            Op::BeginMessage(a) => s.begin_message(a),
            Op::EndMessage => s.end_message(),
            Op::Bool(b) => s.bool(*b),
            Op::Nil => s.nil(),
            Op::Infinitum => s.infinitum(),
            Op::ArrayBegin => s.array_begin(),
            Op::ArrayEnd => s.array_end(),
            Op::Int32(v) => s.int32(*v),
            Op::Float(b) => s.float(f32::from_bits(*b)),
            Op::Char(c) => s.char(*c),
            Op::Rgba(v) => s.rgba_color(*v),
            Op::Midi(v) => s.midi_message(*v),
            Op::Int64(v) => s.int64(*v),
            Op::TimeTag(v) => s.time_tag(*v),
            Op::Double(b) => s.double(f64::from_bits(*b)),
            Op::Str(v) => s.string(v),
            Op::Symbol(v) => s.symbol(v),
            Op::Blob(v) => s.blob(v),
        }
    }
}

fn random_argument(rng: &mut Rng) -> Op {
    match rng.below(17) {
        0 => Op::Bool(true),
        1 => Op::Bool(false),
        2 => Op::Nil,
        3 => Op::Infinitum,
        4 => Op::Int32(edge_i32(rng)),
        5 => Op::Float(edge_f32_bits(rng)),
        6 => Op::Char(rng.next() as i8),
        7 => Op::Rgba(rng.u32()),
        8 => Op::Midi(rng.u32()),
        9 => Op::Int64(edge_i64(rng)),
        10 => Op::TimeTag(if rng.chance(30) { 1 } else { rng.next() }),
        11 => Op::Double(edge_f64_bits(rng)),
        12 | 13 => Op::Str(text_bytes(rng, 40)),
        14 => Op::Symbol(text_bytes(rng, 20)),
        _ => Op::Blob(any_bytes(rng, 24)),
    }
}

fn random_address(rng: &mut Rng) -> Vec<u8> {
    if rng.chance(5) {
        Vec::new()
    } else if rng.chance(70) {
        let mut a = b"/".to_vec();
        a.extend(text_bytes(rng, 40));
        a
    } else {
        text_bytes(rng, 24)
    }
}

/// A well-formed message: arguments of every kind, arrays balanced.
fn message_ops(rng: &mut Rng, ops: &mut Vec<Op>) {
    ops.push(Op::BeginMessage(random_address(rng)));
    let mut open_arrays = 0;
    for _ in 0..rng.below(9) {
        if rng.chance(10) {
            ops.push(Op::ArrayBegin);
            open_arrays += 1;
        } else if open_arrays > 0 && rng.chance(20) {
            ops.push(Op::ArrayEnd);
            open_arrays -= 1;
        }
        ops.push(random_argument(rng));
    }
    for _ in 0..open_arrays {
        ops.push(Op::ArrayEnd);
    }
    ops.push(Op::EndMessage);
}

fn bundle_ops(rng: &mut Rng, depth: usize, ops: &mut Vec<Op>) {
    let tag = if rng.chance(40) { 1 } else { rng.next() };
    ops.push(Op::BeginBundle(tag));
    for _ in 0..rng.below(4) {
        if depth < 3 && rng.chance(25) {
            bundle_ops(rng, depth + 1, ops);
        } else {
            message_ops(rng, ops);
        }
    }
    ops.push(Op::EndBundle);
}

fn packet_ops(rng: &mut Rng) -> Vec<Op> {
    let mut ops = Vec::new();
    if rng.chance(45) {
        message_ops(rng, &mut ops);
    } else {
        bundle_ops(rng, 0, &mut ops);
    }
    ops
}

fn build(ops: &[Op]) -> Vec<u8> {
    let mut s = OutboundPacketStream::new(1 << 16);
    for op in ops {
        op.apply(&mut s).unwrap();
    }
    assert!(s.is_ready());
    s.data().to_vec()
}

// ------------------------------------------------------------- generators

fn mutate(rng: &mut Rng, mut p: Vec<u8>) -> Vec<u8> {
    for _ in 0..1 + rng.below(3) {
        let len = p.len();
        match rng.below(9) {
            0 => p.truncate(rng.below(len + 1)),
            1 => p.truncate(4 * rng.below(len / 4 + 1)),
            2 if len > 0 => {
                let at = rng.below(len);
                let random = rng.next() as u8;
                p[at] = rng.pick(&[0, b',', b'#', b'[', b']', random]);
            }
            3 if len >= 4 => {
                // A size field, a count or an int: an edge value at a word.
                let at = 4 * rng.below(len / 4);
                let v = if rng.chance(3) {
                    0xFFFF_FFFC
                } else if rng.chance(30) {
                    ((len - at) as u32)
                        .wrapping_add(rng.pick(&[0u32, 4, 8]))
                        .wrapping_sub(8)
                } else {
                    rng.pick(EDGE_U32)
                };
                p[at..at + 4].copy_from_slice(&v.to_be_bytes());
            }
            4 => {
                // Swap a type tag for another, known or not.
                if let Some(comma) = p.iter().position(|&b| b == b',') {
                    let tags = p[comma + 1..].iter().take_while(|&&b| b != 0).count();
                    if tags > 0 {
                        let at = comma + 1 + rng.below(tags);
                        p[at] = rng.pick(b"TFNIifcrmhtdsSb[]xZ?\0");
                    }
                }
            }
            5 => p.extend_from_slice(&[0; 4]),
            6 => {
                let at = 4 * rng.below(len / 4 + 1);
                let word = if rng.chance(50) {
                    [0; 4]
                } else {
                    rng.u32().to_be_bytes()
                };
                p.splice(at..at, word);
            }
            7 if len > 0 => {
                p.remove(rng.below(len));
            }
            _ => p.push(rng.next() as u8),
        }
    }
    p
}

/// A message assembled by hand: odd padding, type tags of any kind, short or
/// missing argument data.
fn hand_message(rng: &mut Rng) -> Vec<u8> {
    let mut p = Vec::new();
    match rng.below(6) {
        0 => p.extend_from_slice(&[0, 0, 0, rng.below(256) as u8]), // integer address
        1 => p.extend_from_slice(b"a\0bc\0\0\0\0"), // NUL not in the last byte of its word
        _ => {
            p.extend(random_address(rng));
            let pad = rng.pick(&[0usize, 1, 2, 3, 4, 5]);
            p.extend(std::iter::repeat_n(0, pad));
        }
    }
    if rng.chance(85) {
        if rng.chance(90) {
            p.push(b',');
        }
        for _ in 0..rng.below(10) {
            p.push(rng.pick(b"TFNIifcrmhtdsSb[[]]xZ"));
        }
        p.extend(std::iter::repeat_n(0, rng.pick(&[0usize, 1, 2, 3, 4])));
    }
    for _ in 0..rng.below(6) {
        match rng.below(4) {
            0 => p.extend_from_slice(&rng.pick(EDGE_U32).to_be_bytes()),
            1 => {
                p.extend(text_bytes(rng, 12));
                p.extend(std::iter::repeat_n(0, rng.below(5)));
            }
            _ => p.extend_from_slice(&rng.u32().to_be_bytes()),
        }
    }
    if rng.chance(70) {
        while p.len() % 4 != 0 {
            p.push(0);
        }
    }
    p
}

/// A bundle assembled by hand: wrong headers, odd element sizes.
fn hand_bundle(rng: &mut Rng) -> Vec<u8> {
    let mut p = if rng.chance(85) {
        b"#bundle\0".to_vec()
    } else {
        rng.pick(&[b"#bundlX\0", b"#bundle1", b"#\0\0\0\0\0\0\0"])
            .to_vec()
    };
    p.extend_from_slice(&rng.next().to_be_bytes());
    for _ in 0..rng.below(4) {
        let element = if rng.chance(60) {
            build(&packet_ops(rng))
        } else {
            hand_message(rng)
        };
        let size = if rng.chance(70) {
            element.len() as u32
        } else if rng.chance(5) {
            0xFFFF_FFFC
        } else {
            rng.pick(EDGE_U32)
        };
        p.extend_from_slice(&size.to_be_bytes());
        p.extend(element);
    }
    if rng.chance(20) {
        p.truncate(rng.below(p.len() + 1));
    }
    p
}

fn decode_case(rng: &mut Rng) -> String {
    let packet = match rng.below(10) {
        0..=3 => build(&packet_ops(rng)),
        4..=6 => {
            let p = build(&packet_ops(rng));
            mutate(rng, p)
        }
        7 => hand_message(rng),
        8 => hand_bundle(rng),
        _ => any_bytes(rng, 48),
    };
    format!("D {}", hex(&packet))
}

fn encode_case(rng: &mut Rng) -> String {
    let capacity = if rng.chance(50) {
        rng.pick(&[
            0usize, 4, 8, 12, 16, 20, 24, 28, 32, 48, 64, 100, 128, 256, 1024,
        ])
    } else {
        rng.below(300)
    };
    let mut ops = Vec::new();
    for _ in 0..1 + rng.below(3) {
        if rng.chance(30) {
            bundle_ops(rng, 1, &mut ops);
        } else {
            message_ops(rng, &mut ops);
        }
    }
    // Misuse: ops dropped, repeated or out of place.
    if rng.chance(50) {
        for _ in 0..1 + rng.below(3) {
            let at = rng.below(ops.len() + 1);
            match rng.below(4) {
                0 if at < ops.len() => {
                    ops.remove(at);
                }
                1 => ops.insert(
                    at,
                    if rng.chance(50) {
                        Op::EndBundle
                    } else {
                        Op::EndMessage
                    },
                ),
                2 => ops.insert(at, Op::BeginMessage(random_address(rng))),
                _ => ops.insert(at, random_argument(rng)),
            }
        }
    }
    let spelled: Vec<String> = ops.iter().map(Op::spell).collect();
    format!("E {capacity} {}", spelled.join(" "))
}

fn send_case(rng: &mut Rng) -> String {
    let bundle = u8::from(rng.chance(50));
    // Paths are QStrings, so valid UTF-8; lengths around the 256 byte buffer.
    let mut path = String::from("/");
    let target = if rng.chance(40) {
        200 + rng.below(60)
    } else {
        rng.below(64)
    };
    while path.len() < target {
        path.push(match rng.below(8) {
            0 => rng.pick(&['é', '€', '日', '😀']),
            1 if rng.chance(5) => '\0',
            _ => char::from(b'a' + rng.below(26) as u8),
        });
    }
    let (kind, value) = match rng.below(6) {
        0 => ("b", u8::from(rng.chance(50)).to_string()),
        1 => ("d", format!("{:x}", edge_f64_bits(rng))),
        2 => ("f", format!("{:x}", edge_f32_bits(rng))),
        3 => ("i", edge_i32(rng).to_string()),
        4 => {
            let s = String::from_utf8_lossy(&text_bytes(rng, 120)).into_owned();
            ("s", hex(s.as_bytes()))
        }
        _ => ("l", edge_i64(rng).to_string()),
    };
    format!("S {bundle} {kind} {} {value}", hex(path.as_bytes()))
}

fn generate(seed: u64, decode: usize, encode: usize, send: usize) -> Vec<String> {
    let mut rng = Rng(seed);
    let mut cases = Vec::with_capacity(decode + encode + send);
    cases.extend((0..decode).map(|_| decode_case(&mut rng)));
    cases.extend((0..encode).map(|_| encode_case(&mut rng)));
    cases.extend((0..send).map(|_| send_case(&mut rng)));
    cases
}

// ------------------------------------------------------------ the Rust side

fn describe_argument(a: &Argument<'_>) -> String {
    match a {
        Argument::True => "T".into(),
        Argument::False => "F".into(),
        Argument::Nil => "N".into(),
        Argument::Infinitum => "I".into(),
        Argument::ArrayBegin => "[".into(),
        Argument::ArrayEnd => "]".into(),
        Argument::Int32(v) => format!("i:{v}"),
        Argument::Float(f) => format!("f:{:08x}", f.to_bits()),
        Argument::Char(c) => format!("c:{c}"),
        Argument::RgbaColor(v) => format!("r:{v:08x}"),
        Argument::MidiMessage(v) => format!("m:{v:08x}"),
        Argument::Int64(v) => format!("h:{v}"),
        Argument::TimeTag(v) => format!("t:{v:016x}"),
        Argument::Double(d) => format!("d:{:016x}", d.to_bits()),
        Argument::String(s) => format!("s:{}", hex(s)),
        Argument::Symbol(s) => format!("S:{}", hex(s)),
        Argument::Blob(Some(b)) => format!("b:{}", hex(b)),
        Argument::Blob(None) => "b:?".into(),
    }
}

fn describe_value(value: &OscValue) -> String {
    match value {
        OscValue::Bool(b) => format!("b:{}", u8::from(*b)),
        OscValue::Int(i) => format!("i:{i}"),
        OscValue::LongLong(l) => format!("l:{l}"),
        OscValue::Float(f) => format!("f:{:08x}", f.to_bits()),
        OscValue::Double(d) => format!("d:{:016x}", d.to_bits()),
        OscValue::String(s) => format!("s:{}", hex(s.as_bytes())),
    }
}

fn joined_or_dash(parts: Vec<String>) -> String {
    if parts.is_empty() {
        "-".into()
    } else {
        parts.join(",")
    }
}

fn rust_decode(packet: &[u8]) -> String {
    let mut raw = Vec::new();
    let result = process_packet(packet, &mut |m| {
        raw.push(format!(
            "A {} {}",
            hex(m.address_pattern),
            joined_or_dash(m.arguments.iter().map(describe_argument).collect())
        ))
    });
    let end = match result {
        Ok(()) => "OK".to_owned(),
        Err(e) => format!("E {e}"),
    };
    raw.push(end.clone());

    let (messages, listened_result) = listen_packet(packet, Ipv4Addr::new(10, 0, 0, 7));
    let mut listened: Vec<String> = messages
        .iter()
        .map(|m| {
            format!(
                "M {} {} {}",
                hex(m.message.as_bytes()),
                hex(m.event.path.as_bytes()),
                joined_or_dash(m.event.arguments.iter().map(describe_value).collect())
            )
        })
        .collect();
    listened.push(match listened_result {
        Ok(()) => "OK".to_owned(),
        Err(e) => format!("E {e}"),
    });
    assert_eq!(
        listened.last().unwrap(),
        &end,
        "the listener and the parser disagree on {}",
        hex(packet)
    );
    format!("{} || {}", raw.join(" ; "), listened.join(" ; "))
}

fn rust_encode(capacity: usize, ops: &[&str]) -> String {
    let mut stream = OutboundPacketStream::new(capacity);
    let results: Vec<String> = ops
        .iter()
        .map(|token| match Op::parse(token).apply(&mut stream) {
            Ok(()) => ".".to_owned(),
            Err(e) => format!("X {e}"),
        })
        .collect();
    let mut state = format!("{} {}", stream.size(), u8::from(stream.is_ready()));
    if stream.is_ready() {
        state += &format!(" {}", hex(stream.data()));
    }
    format!("{} => {state}", results.join("|"))
}

fn rust_send(fields: &[&str]) -> String {
    let use_bundle = fields[1] == "1";
    let path = String::from_utf8(unhex(fields[3])).unwrap();
    let text = fields.get(4).copied().unwrap_or("");
    let value = match fields[2] {
        "b" => OscValue::Bool(text == "1"),
        "d" => OscValue::Double(f64::from_bits(u64::from_str_radix(text, 16).unwrap())),
        "f" => OscValue::Float(f32::from_bits(u32::from_str_radix(text, 16).unwrap())),
        "i" => OscValue::Int(text.parse().unwrap()),
        "s" => OscValue::String(String::from_utf8(unhex(text)).unwrap()),
        "l" => OscValue::LongLong(text.parse().unwrap()),
        other => panic!("unknown type {other}"),
    };
    match encode(&path, &value, use_bundle) {
        Ok(bytes) => format!("SENT {}", hex(&bytes)),
        // Deliberate difference: the original's uncaught exception is an
        // error here, at the same sizes (DIFFERENCES.md).
        Err(e) => format!("THROW {e}"),
    }
}

fn rust_case(case: &str) -> String {
    let fields: Vec<&str> = case.split(' ').filter(|f| !f.is_empty()).collect();
    match fields[0] {
        "D" => rust_decode(&unhex(fields.get(1).copied().unwrap_or("-"))),
        "E" => rust_encode(fields[1].parse().unwrap(), &fields[2..]),
        "S" => rust_send(&fields),
        other => panic!("unknown case kind {other}"),
    }
}

/// Whether the Rust answer agrees with the oracle's, allowing for the
/// deliberate differences.
fn agrees(case: &str, rust: &str, oracle: &str) -> bool {
    if rust == oracle {
        return true;
    }
    if oracle == "HANG" {
        // oscpack spins for ever on a bundle element size of 0xFFFFFFFC; the
        // port drops the datagram instead (messages before it still count).
        return case.starts_with("D ")
            && rust.ends_with("E packet too short for bundle element")
            && case.contains("fffffffc");
    }
    if oracle.starts_with("CRASH") && case.starts_with("D ") {
        // oscpack reads a blob size at wherever the previous blob's declared
        // size points, up to 4 GB past the datagram, and the client dies
        // (C++ issue in docs/known-issues-in-cpp-client.md). The port has
        // nothing to read there and treats the argument as past the end.
        return reads_a_blob_size_past_the_end(&unhex(&case[2..]));
    }
    false
}

/// Whether oscpack's `ReceivedMessage::Init` would read a blob size beyond
/// the end of some message in the datagram: a `b` tag reached after an
/// earlier blob already ran past the end.
fn reads_a_blob_size_past_the_end(packet: &[u8]) -> bool {
    let word = |d: &[u8], at: usize| u32::from_be_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]]);
    fn str_end(d: &[u8], p: usize) -> Option<usize> {
        // oscpack's FindStr4End: only the last byte of each word counts.
        if p >= d.len() {
            return None;
        }
        if d[p] == 0 {
            return Some(p + 4);
        }
        let mut q = p + 3;
        while q < d.len() - 1 && d[q] != 0 {
            q += 4;
        }
        (q < d.len() && d[q] == 0).then_some(q + 1)
    }
    fn message(d: &[u8], word: &dyn Fn(&[u8], usize) -> u32) -> bool {
        if d.is_empty() || !d.len().is_multiple_of(4) {
            return false;
        }
        let Some(tags) = str_end(d, 0) else {
            return false;
        };
        if tags >= d.len() || d[tags] != b',' {
            return false;
        }
        let Some(mut at) = str_end(d, tags).map(|a| a as u64) else {
            return false;
        };
        let end = d.len() as u64;
        for &tag in d[tags + 1..].iter().take_while(|&&t| t != 0) {
            match tag {
                b'i' | b'f' | b'c' | b'r' | b'm' if at + 4 <= end => at += 4,
                b'h' | b't' | b'd' if at + 8 <= end => at += 8,
                b's' | b'S' if at < end => match str_end(d, at as usize) {
                    Some(next) => at = next as u64,
                    None => return false,
                },
                b'T' | b'F' | b'N' | b'I' | b'[' | b']' => {}
                b'b' if at + 4 <= end => {
                    at += 4 + u64::from(word(d, at as usize).wrapping_add(3) & !3);
                }
                b'b' => return true,
                _ => return false,
            }
        }
        false
    }
    fn walk(d: &[u8], word: &dyn Fn(&[u8], usize) -> u32) -> bool {
        if !d.starts_with(b"#bundle\0") {
            return message(d, word);
        }
        let mut p = 16;
        while p + 4 <= d.len() {
            let size = word(d, p) as usize;
            let Some(element) = d.get(p + 4..p + 4 + size) else {
                return false;
            };
            if walk(element, word) {
                return true;
            }
            p += 4 + size;
        }
        false
    }
    walk(packet, &word)
}

fn compare(cases: &[String], answers: &[String]) -> Vec<String> {
    assert_eq!(cases.len(), answers.len(), "one answer per case");
    let mut failures = Vec::new();
    for (n, (case, oracle)) in cases.iter().zip(answers).enumerate() {
        let rust = rust_case(case);
        if !agrees(case, &rust, oracle) {
            failures.push(format!(
                "case {n}: {case}\n  oscpack: {oracle}\n  rust:    {rust}"
            ));
        }
    }
    failures
}

fn report(failures: &[String], total: usize, what: &str) {
    if !failures.is_empty() {
        let shown: Vec<&str> = failures.iter().take(15).map(String::as_str).collect();
        panic!(
            "{} of {total} cases differ from oscpack ({what}):\n{}",
            failures.len(),
            shown.join("\n")
        );
    }
}

// --------------------------------------------------------------- the oracle

fn run_oracle(cases: &[String]) -> Vec<String> {
    let path = std::env::var("CASPAR_OSC_ORACLE")
        .expect("set CASPAR_OSC_ORACLE, or run oracle/osc/differential.sh");
    let mut child = Command::new(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("start the oracle");
    let mut stdin = child.stdin.take().unwrap();
    let input = cases.join("\n") + "\n";
    let writer = std::thread::spawn(move || {
        stdin.write_all(input.as_bytes()).unwrap();
    });
    let answers: Vec<String> = BufReader::new(child.stdout.take().unwrap())
        .lines()
        .map(Result::unwrap)
        .collect();
    writer.join().unwrap();
    assert!(child.wait().unwrap().success());
    answers
}

fn data_path(name: &str) -> String {
    format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn read_lines(name: &str) -> Vec<String> {
    std::fs::read_to_string(data_path(name))
        .unwrap_or_else(|e| panic!("{name}: {e}"))
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

// -------------------------------------------------------------------- tests

// difference: osc/two-blobs-first-running-past-end
#[test]
fn corpus_matches_the_oracle() {
    let cases = read_lines("differential.txt");
    let answers = read_lines("differential.golden");
    assert_eq!(
        cases,
        corpus(),
        "the generator changed: rerun BLESS=1 oracle/osc/differential.sh <client>"
    );
    let failures = compare(&cases, &answers);
    report(&failures, cases.len(), "committed corpus");

    // The corpus reaches what the item asks for.
    let count = |prefix: &str| answers.iter().filter(|a| a.contains(prefix)).count();
    assert!(count("HANG") >= 2, "covers the oscpack hang");
    assert!(count("CRASH") >= 2, "covers the oscpack crash");
    assert!(count("|| ") > 0 && count(" ; OK") > 100, "accepts plenty");
    for reason in [
        "E element size must be multiple of four",
        "E unknown type tag",
        "E arguments exceed message size",
        "E unterminated string argument",
        "E packet too short for bundle element",
        "E bad bundle address pattern",
        "E array was not terminated",
        "X out of buffer memory",
        "X call to EndBundle when bundle is not in progress",
        "X call to EndMessage when message is not in progress",
        "THROW out of buffer memory",
        "b:?",
    ] {
        assert!(count(reason) > 0, "the corpus never hits {reason:?}");
    }
    for tag in [
        "T", "F", "N", "I", "[", "]", "i:", "f:", "c:", "r:", "m:", "h:", "t:", "d:", "s:", "S:",
        "b:",
    ] {
        assert!(
            answers.iter().any(|a| a
                .split([' ', ','])
                .any(|w| w == tag || (tag.len() == 2 && w.starts_with(tag)))),
            "the corpus never decodes a {tag} argument"
        );
    }
}

/// Encoding then decoding gives back every argument, on the Rust side alone.
#[test]
fn random_messages_round_trip() {
    let mut rng = Rng(0x0C5C_0167_0000_0002);
    for _ in 0..2_000 {
        let ops = packet_ops(&mut rng);
        if ops
            .iter()
            .any(|op| matches!(op, Op::BeginMessage(a) if a.first() == Some(&b'#')))
        {
            // An element starting with '#' is a bundle to oscpack and here.
            continue;
        }
        let packet = build(&ops);
        let mut decoded = Vec::new();
        process_packet(&packet, &mut |m| {
            decoded.push(Op::BeginMessage(m.address_pattern.to_vec()).spell());
            for a in &m.arguments {
                decoded.push(describe_argument(a));
            }
        })
        .unwrap_or_else(|e| panic!("{e}: {}", hex(&packet)));
        let expected: Vec<String> = ops
            .iter()
            .filter(|op| !matches!(op, Op::BeginBundle(_) | Op::EndBundle | Op::EndMessage))
            .map(|op| match op {
                Op::BeginMessage(_) => op.spell(),
                Op::Char(c) => format!("c:{}", *c as u8),
                Op::Str(s) => describe_argument(&Argument::String(s)),
                Op::Symbol(s) => describe_argument(&Argument::Symbol(s)),
                Op::Blob(b) => describe_argument(&Argument::Blob(Some(b))),
                Op::Float(b) => format!("f:{b:08x}"),
                Op::Double(b) => format!("d:{b:016x}"),
                Op::Rgba(v) => format!("r:{v:08x}"),
                Op::Midi(v) => format!("m:{v:08x}"),
                Op::TimeTag(v) => format!("t:{v:016x}"),
                other => other.spell(),
            })
            .collect();
        assert_eq!(decoded, expected, "{}", hex(&packet));
    }
}

/// Fresh random cases through both sides. Run by oracle/osc/differential.sh.
#[test]
#[ignore = "needs the C++ oracle: oracle/osc/differential.sh <client>"]
fn live() {
    let total: usize = std::env::var("CASPAR_OSC_DIFF_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(20_000);
    let seed: u64 = std::env::var("CASPAR_OSC_DIFF_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos() as u64
        });
    println!("CASPAR_OSC_DIFF_SEED={seed}, {total} cases");
    let cases = generate(seed, total * 6 / 10, total * 25 / 100, total * 15 / 100);
    let answers = run_oracle(&cases);
    let failures = compare(&cases, &answers);
    report(
        &failures,
        cases.len(),
        &format!("replay with CASPAR_OSC_DIFF_SEED={seed}"),
    );
}

/// Rewrites the committed corpus. Run by `BLESS=1 oracle/osc/differential.sh`.
#[test]
#[ignore = "needs the C++ oracle: BLESS=1 oracle/osc/differential.sh <client>"]
fn bless() {
    assert_eq!(std::env::var("CASPAR_OSC_DIFF_BLESS").as_deref(), Ok("1"));
    let cases = corpus();
    let answers = run_oracle(&cases);
    let header = "# Written by BLESS=1 oracle/osc/differential.sh; see tests/differential.rs.\n";
    std::fs::write(
        data_path("differential.txt"),
        format!("{header}{}\n", cases.join("\n")),
    )
    .unwrap();
    std::fs::write(
        data_path("differential.golden"),
        format!("{header}{}\n", answers.join("\n")),
    )
    .unwrap();
}
