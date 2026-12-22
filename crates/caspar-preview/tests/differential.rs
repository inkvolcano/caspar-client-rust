//! Differential check (work item 179): random inputs through the preview
//! rules and parsers, compared with the original C++ headers.
//!
//! Covers `StreamCommand` (custom strings, tokens, presets), the presenter
//! output rules, the reference capture rules, loudness (`Loudness::Meter` on
//! random audio buffers, sample-accurate to the last bit of every reading, and
//! `PeakEstimate`), `MeterBallistics::Meter` on random reading/clock
//! sequences, and the NDI source list parsing.
//!
//! Three ways to run it:
//!
//! - `every_case_matches_the_original` (always): replays
//!   `tests/golden/differential.golden.gz`, written by the C++ oracle from the
//!   cases the fixed seed below generates.
//! - `fresh_cases_against_the_oracle` (always, skips itself without the
//!   oracle): with `CASPAR_PREVIEW_DIFF_ORACLE` set to the oracle binary,
//!   generates new cases from `CASPAR_DIFF_SEED` (default: the clock) and
//!   `CASPAR_DIFF_CASES` (default 2000), runs them through the oracle and
//!   compares. The seed is printed so a failure can be replayed.
//! - `write_cases` (ignored): writes the fixed-seed cases for
//!   `oracle/preview/differential.sh`, which turns them into the golden file.
//!
//! The case format, and the shared audio generator, are described at the top
//! of `oracle/preview/differential.cpp`.

use caspar_common::stream_command;
use caspar_preview::services::{
    loudness_meter as loudness, meter_ballistics as ballistics, ndi_input_rules,
    presenter_output_rules as presenter, reference_capture_rules as capture,
};
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Mutex;

/// The seed of the committed golden file.
const GOLDEN_SEED: u64 = 0x0179_C0DE_A0D1_0000;
/// Cases in the committed golden file.
const GOLDEN_CASES: usize = 1600;

/// The clip level is process-wide, as in the original.
static CLIP: Mutex<()> = Mutex::new(());

// ---- Random numbers shared with the oracle ---------------------------------

#[derive(Clone)]
struct SplitMix(u64);

impl SplitMix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % ((hi - lo + 1) as u64)) as i64
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }
}

/// `sampleFor` in the oracle, step for step in f32.
fn sample_for(rng: &mut SplitMix, kind: i64, index: i64, period: i64, amp: f32) -> f32 {
    let x = rng.next();
    match kind {
        0 => {
            let u = (x >> 40) as f32 / 16_777_216.0f32;
            (u * 2.0f32 - 1.0f32) * amp
        }
        1 => 0.0,
        2 => {
            if (index / period) % 2 == 0 {
                amp
            } else {
                -amp
            }
        }
        3 => {
            if x.is_multiple_of(997) {
                amp
            } else {
                0.0
            }
        }
        4 => amp,
        5 => {
            const SPECIALS: [f32; 10] = [0.0, -0.0, 1.0, -1.0, 1e-40, -1e-38, 2.0, -8.0, 1e18, 0.5];
            SPECIALS[(x % 10) as usize]
        }
        _ => {
            const SPECIALS: [f32; 8] = [0.25, -0.25, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
            match x % 64 {
                0 => f32::INFINITY,
                1 => f32::NAN,
                pick => SPECIALS[(pick % 8) as usize],
            }
        }
    }
}

// ---- Case generation -------------------------------------------------------

/// Pieces random strings are built from: the tokens and separators each rule
/// looks for, Qt-unlike-Rust whitespace, case-folding traps and `%n` markers.
const COMMON: &[&str] = &[
    "", " ", "  ", "\t", "\n", "\r\n", "\r", "\u{a0}", "\u{85}", "\u{2028}", "\u{3000}", "\u{1c}",
    "\u{1f}", "\u{180e}", "\u{feff}", "\u{200b}", "é", "ß", "İ", "ı", "ﬁ", "Σ", "ς", "😀", "%1",
    "%2", "%L1", "%%", "%", "\"", "\\", "'", "a", "Z", "0", "7", "-", "_", "~", ".", "/", "?", "&",
    "=", "+", "#",
];
const STREAM: &[&str] = &[
    "{quality}",
    "{width}",
    "{height}",
    "{key}",
    "{Quality}",
    "{ width}",
    "{",
    "}",
    "{{",
    "}}",
    "-format mpegts ",
    "-codec:v libx264 ",
    "-crf:v ",
    "-filter:v ",
    "scale=",
    ":",
    "fps=25,",
    "-filter:a \"pan=stereo|c0=FL|c1=FR\"",
    "-g:v 25",
];
const ADDRESS: &[&str] = &[
    "::ffff:",
    "::FFFF:",
    "::fFfF:",
    "192.168.0.10",
    "10.0.0.5",
    "127.0.0.1",
    "0.0.0.0",
    "::",
    "::1",
    "fe80::1",
    "%eth0",
    "%3",
    "%",
    ":",
    ".",
    "[",
    "]",
    "1.2.3",
    "1.2.3.4.5",
    "localhost",
    "host",
    "ä.example",
    " ",
];
const SOURCE: &[&str] = &[
    "MACHINE (",
    "PLAYOUT-1 (",
    "(",
    ")",
    "()",
    "Channel 2",
    "channel 2",
    "CHANNEL 2",
    "CasparCG",
    "casparcg",
    "CasparCG 2",
    "CasparCG  2",
    "CasparCG 12",
    "CasparCG ٣",
    "CasparCG ２",
    "Output",
    "ÉCRAN",
    "écran",
    "straße",
    "STRASSE",
    " ",
    "  ",
    ")) ",
];
const NDI_LINE: &[&str] = &[
    "200 NDI LIST OK",
    "501 NDI LIST FAILED",
    "400 ERROR",
    "404 NDI LIST ERROR",
    "1 ",
    "2 ",
    " 3 ",
    "+4 ",
    "-1 ",
    "0 ",
    "01 ",
    "１ ",
    "99999999999 ",
    "2147483647 ",
    "2147483648 ",
    "x ",
    "1.5 ",
    "0x10 ",
    "\"",
    "\"MACHINE (Source)\"",
    "\"\"",
    "\" \"",
    "\"A \"B\" C\"",
    " 10.0.0.5:5961",
    "MACHINE (Source)",
    "\u{a0}",
    "\t",
    "é",
];
const VERBS: &[&str] = &["PLAY", "LOADBG", "LOAD", "", "play"];
const TRANSITIONS: &[&str] = &["", "MIX", "CUT", "PUSH", "WIPE", " "];
const TWEENS: &[&str] = &["Linear", "easeInSine", "", "%1"];
const DIRECTIONS: &[&str] = &["RIGHT", "LEFT", "", " "];
const SETTINGS: &[&str] = &[
    "ndi",
    "server",
    "auto",
    "NDI",
    "Server",
    " ndi",
    "ndi ",
    "",
    "automatic",
    "nDi",
    "ｎｄｉ",
];

fn text(rng: &mut SplitMix, extra: &[&str], max_pieces: i64) -> String {
    let pieces = rng.range(0, max_pieces);
    let mut s = String::new();
    for _ in 0..pieces {
        if !extra.is_empty() && rng.chance(60) {
            s.push_str(rng.pick::<&str>(extra));
        } else {
            s.push_str(rng.pick::<&str>(COMMON));
        }
    }
    s
}

fn int(rng: &mut SplitMix) -> i64 {
    match rng.below(8) {
        0 => *rng.pick(&[
            i32::MIN as i64,
            i32::MAX as i64,
            -1,
            0,
            1,
            65535,
            65536,
            9999,
            10000,
        ]),
        1 => rng.range(-100_000, 100_000),
        2 => rng.range(i32::MIN as i64, i32::MAX as i64),
        _ => rng.range(-3, 70),
    }
}

/// A double as the oracle reads it: thousandths, or a non-finite word.
fn milli(rng: &mut SplitMix, lo: i64, hi: i64) -> Value {
    match rng.below(40) {
        0 => json!("nan"),
        1 => json!("inf"),
        2 => json!("-inf"),
        _ => json!(rng.range(lo, hi)),
    }
}

fn number(value: &Value) -> f64 {
    match value {
        Value::String(s) => match s.as_str() {
            "nan" => f64::NAN,
            "inf" => f64::INFINITY,
            "-inf" => f64::NEG_INFINITY,
            other => other.parse::<i64>().unwrap() as f64 / 1000.0,
        },
        other => other.as_i64().unwrap() as f64 / 1000.0,
    }
}

/// A time stamp that sometimes jumps back, stalls or leaps.
fn next_time(rng: &mut SplitMix, now: &mut i64) -> Value {
    *now += match rng.below(20) {
        0 => -rng.range(1, 5000),
        1 => 0,
        2 => rng.range(1000, 40_000),
        3 => rng.range(-50, 50),
        _ => rng.range(1, 400),
    };
    json!(now.to_string())
}

fn loudness_case(rng: &mut SplitMix) -> Value {
    const RATES: &[i64] = &[
        48000, 48000, 44100, 32000, 96000, 8000, 22050, 11025, 1, 7, 10, 0, -48000,
    ];
    let seed = rng.next();
    let mut ops = Vec::new();
    let mut rate = *rng.pick(RATES);
    let mut channels = *rng.pick(&[1, 2, 2, 6, 6, 8, 3, 0, -1]);
    ops.push(json!(["cfg", rate, channels]));
    // Keep the work bounded: about 4 s of audio a case at 48 kHz stereo.
    let mut budget: i64 = 400_000;
    for _ in 0..rng.range(1, 28) {
        match rng.below(20) {
            0 => {
                if rng.chance(50) {
                    rate = *rng.pick(RATES);
                }
                if rng.chance(50) {
                    channels = *rng.pick(&[1, 2, 6, 8, 0]);
                }
                ops.push(json!(["cfg", rate, channels]));
            }
            1 => ops.push(json!(["reset"])),
            _ => {
                let per_channel = budget / channels.max(1);
                if per_channel <= 0 {
                    break;
                }
                let block = (rate.max(10) / 10).max(1);
                let samples = match rng.below(6) {
                    0 => rng.range(0, 3),
                    1 => block * rng.range(1, 6),
                    2 => block - 1 + rng.range(0, 2),
                    _ => rng.range(1, block * 8),
                }
                .min(per_channel);
                budget -= samples * channels.max(1);
                let kind = match rng.below(30) {
                    0 => 6,
                    1 | 2 => 5,
                    n => (n % 5) as i64,
                };
                let amp = *rng.pick(&[1000, 1000, 500, 100, 10, 1, 1200, 0, -700, 3162]);
                let period = rng.range(1, 400);
                if rng.chance(50) {
                    ops.push(json!([
                        "planar",
                        samples,
                        kind,
                        amp,
                        period,
                        rng.range(0, 3)
                    ]));
                } else {
                    ops.push(json!(["inter", samples, kind, amp, period]));
                }
            }
        }
    }
    json!([(seed as i64).to_string(), ops])
}

fn peak_case(rng: &mut SplitMix) -> Value {
    let mut ops = Vec::new();
    let mut now = rng.range(-2000, 100_000);
    let channels = *rng.pick(&[1, 2, 2, 6, 8, 0]);
    // Peaks in thousandths of full scale: mostly under 1.0, now and then over.
    let loud = rng.range(1, 1500);
    for _ in 0..rng.range(1, 120) {
        match rng.below(25) {
            0 => ops.push(json!(["reset"])),
            1..=4 => {
                let t = next_time(rng, &mut now);
                ops.push(json!(["st", t]));
            }
            _ => {
                let peaks: Vec<Value> = (0..channels)
                    .map(|_| match rng.below(30) {
                        0 => milli(rng, -2000, 2000),
                        1 => json!(0),
                        _ => json!(rng.range(0, loud)),
                    })
                    .collect();
                let t = next_time(rng, &mut now);
                ops.push(json!(["add", peaks, t]));
            }
        }
    }
    json!([ops])
}

fn ballistics_case(rng: &mut SplitMix) -> Value {
    let mut ops = Vec::new();
    let mut now = rng.range(-5000, 1_000_000);
    let clip = milli(rng, -25_000, 3000);
    for _ in 0..rng.range(1, 80) {
        match rng.below(30) {
            0 => ops.push(json!(["clear"])),
            1 => ops.push(json!(["reset"])),
            2 => ops.push(json!(["clip", milli(rng, -25_000, 3000)])),
            3..=10 => {
                let t = next_time(rng, &mut now);
                ops.push(json!(["adv", t]));
            }
            _ => {
                let db = match rng.below(6) {
                    0 => milli(rng, -80_000, 5000),
                    1 => json!(rng.range(-200, 0)),
                    _ => json!(rng.range(-61_000, 0)),
                };
                let t = next_time(rng, &mut now);
                ops.push(json!(["read", db, t]));
            }
        }
    }
    json!([clip, ops])
}

fn case(rng: &mut SplitMix) -> (&'static str, Value) {
    match rng.below(100) {
        0..=14 => {
            let custom = if rng.chance(15) {
                stream_command::presets()[rng.below(4) as usize]
                    .parameters
                    .to_string()
            } else {
                text(rng, STREAM, 8)
            };
            (
                "stream",
                json!([
                    custom,
                    int(rng),
                    rng.chance(50),
                    int(rng),
                    int(rng),
                    int(rng),
                    int(rng)
                ]),
            )
        }
        15 => (
            "presets",
            json!([int(rng), rng.chance(50), int(rng), int(rng)]),
        ),
        16..=27 => (
            "presenter",
            json!([
                text(rng, ADDRESS, 5),
                int(rng),
                text(rng, &[], 4),
                int(rng),
                int(rng),
                int(rng)
            ]),
        ),
        28..=30 => {
            let s = if rng.chance(60) {
                rng.pick(SETTINGS).to_string()
            } else {
                text(rng, SETTINGS, 2)
            };
            ("setting", json!([s]))
        }
        31..=38 => (
            "plan",
            json!([
                rng.below(3),
                int(rng),
                text(rng, &["Main", "Backup", "%1", "%2"], 3),
                rng.chance(70),
                rng.chance(70),
                text(rng, SOURCE, 3),
                rng.chance(70),
                text(rng, SOURCE, 3),
                rng.chance(50)
            ]),
        ),
        39..=48 => {
            let sources: Vec<String> = (0..rng.range(0, 6)).map(|_| text(rng, SOURCE, 5)).collect();
            ("findSource", json!([sources, text(rng, SOURCE, 3)]))
        }
        49..=51 => {
            let stamp = match rng.below(4) {
                0 => *rng.pick(&[i64::MIN, i64::MAX, 0, -1]),
                _ => rng.next() as i64 >> rng.below(64),
            };
            ("still", json!([int(rng), stamp.to_string()]))
        }
        52..=63 => {
            let mut reply = String::new();
            for _ in 0..rng.range(0, 8) {
                let line = text(rng, NDI_LINE, 5);
                reply.push_str(&line);
                reply.push_str(rng.pick::<&str>(&["\r\n", "\n", "\r\n", "", "\r"]));
            }
            ("ndiList", json!([reply]))
        }
        64..=68 => (
            "ndiCommand",
            json!([
                rng.pick(VERBS),
                int(rng),
                int(rng),
                text(rng, SOURCE, 4),
                rng.pick(TRANSITIONS),
                int(rng),
                rng.pick(TWEENS),
                rng.pick(DIRECTIONS),
                rng.chance(50)
            ]),
        ),
        69..=71 => (
            "lufsText",
            json!([milli(rng, -200_000, 20_000), milli(rng, -100, 100_000)]),
        ),
        72..=83 => ("loudness", loudness_case(rng)),
        84..=90 => ("peakEstimate", peak_case(rng)),
        _ => ("ballistics", ballistics_case(rng)),
    }
}

/// JSON with every non-ASCII character escaped. Qt's reader drops a byte
/// order mark that opens an unescaped string, so a raw U+FEFF would not reach
/// the original's code; escaped, it does.
fn ascii_json(value: &Value) -> String {
    let mut out = String::new();
    for ch in value.to_string().chars() {
        if ch.is_ascii() {
            out.push(ch);
        } else {
            let mut units = [0u16; 2];
            for unit in ch.encode_utf16(&mut units) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    out
}

fn cases(seed: u64, count: usize) -> Vec<String> {
    let mut rng = SplitMix(seed);
    (0..count)
        .map(|_| {
            let (function, arguments) = case(&mut rng);
            format!("{function}\t{}", ascii_json(&arguments))
        })
        .collect()
}

// ---- The port's answers ----------------------------------------------------

fn bits(value: f64) -> String {
    if value.is_nan() {
        "nan".to_string()
    } else {
        format!("{:x}", value.to_bits())
    }
}

fn s(value: &Value) -> &str {
    value.as_str().expect("a string argument")
}

fn i(value: &Value) -> i32 {
    value.as_i64().expect("an integer argument") as i32
}

fn b(value: &Value) -> bool {
    value.as_bool().expect("a boolean argument")
}

fn big(value: &Value) -> i64 {
    match value {
        Value::String(text) => text.parse().expect("a 64-bit integer"),
        other => other.as_i64().expect("an integer"),
    }
}

fn flag(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}

fn run_loudness(a: &[Value]) -> String {
    let mut rng = SplitMix(big(&a[0]) as u64);
    let mut meter = loudness::Meter::new();
    let mut channels = 0i64;
    let mut states = Vec::new();
    for op in a[1].as_array().unwrap() {
        let op = op.as_array().unwrap();
        match s(&op[0]) {
            "cfg" => {
                meter.configure(i(&op[1]), i(&op[2]));
                channels = op[2].as_i64().unwrap();
            }
            "reset" => meter.reset(),
            name => {
                let samples = op[1].as_i64().unwrap();
                let kind = op[2].as_i64().unwrap();
                let amp = op[3].as_i64().unwrap() as f32 / 1000.0f32;
                let period = op[4].as_i64().unwrap();
                let ch = channels.max(0);
                if name == "planar" {
                    let stride = samples + op[5].as_i64().unwrap();
                    let mut data = vec![7.0f32; (ch * stride) as usize];
                    for n in 0..samples {
                        for c in 0..ch {
                            data[(c * stride + n) as usize] =
                                sample_for(&mut rng, kind, n, period, amp);
                        }
                    }
                    meter.add_planar(&data, stride as usize, samples as usize);
                } else {
                    let mut data = vec![0.0f32; (ch * samples) as usize];
                    for n in 0..samples {
                        for c in 0..ch {
                            data[(n * ch + c) as usize] =
                                sample_for(&mut rng, kind, n, period, amp);
                        }
                    }
                    meter.add_interleaved(&data, samples as usize);
                }
            }
        }
        states.push(format!(
            "{},{},{},{},{}",
            bits(meter.momentary()),
            bits(meter.short_term()),
            bits(meter.integrated()),
            bits(meter.seconds()),
            loudness::text(meter.short_term())
        ));
    }
    states.join(";")
}

fn run_peak_estimate(a: &[Value]) -> String {
    let mut estimate = loudness::PeakEstimate::new();
    let mut states = Vec::new();
    for op in a[0].as_array().unwrap() {
        let op = op.as_array().unwrap();
        match s(&op[0]) {
            "add" => {
                let peaks: Vec<f64> = op[1].as_array().unwrap().iter().map(number).collect();
                estimate.add(&peaks, big(&op[2]));
                states.push(bits(estimate.integrated()));
            }
            "st" => {
                let st = estimate.short_term(big(&op[1]));
                states.push(format!("{},{}", bits(st), loudness::text(st)));
            }
            _ => {
                estimate.reset();
                states.push(bits(estimate.integrated()));
            }
        }
    }
    states.join(";")
}

fn run_ballistics(a: &[Value]) -> String {
    ballistics::set_clip_db(number(&a[0]));
    let mut meter = ballistics::Meter::new();
    let mut states = Vec::new();
    for op in a[1].as_array().unwrap() {
        let op = op.as_array().unwrap();
        match s(&op[0]) {
            "read" => meter.add_reading(number(&op[1]), big(&op[2])),
            "adv" => meter.advance_to(big(&op[1])),
            "clear" => meter.clear_clip(),
            "reset" => meter.reset(),
            "clip" => ballistics::set_clip_db(number(&op[1])),
            other => panic!("unknown ballistics op {other}"),
        }
        states.push(format!(
            "{},{},{},{},{}",
            bits(meter.level()),
            bits(meter.peak()),
            flag(meter.has_peak()),
            flag(meter.clipped()),
            bits(ballistics::clip_db())
        ));
    }
    states.join(";")
}

fn run(function: &str, a: &[Value]) -> String {
    match function {
        "stream" => {
            let (custom, quality, key, width, height) =
                (s(&a[0]), i(&a[1]), b(&a[2]), i(&a[3]), i(&a[4]));
            let parameters = stream_command::parameters_for(custom, quality, key, width, height);
            [
                stream_command::build_add(i(&a[5]), i(&a[6]), &parameters),
                stream_command::build_remove(i(&a[5]), i(&a[6])),
                stream_command::expand(custom, quality, key, width, height),
                stream_command::original_parameters(quality, key, width, height),
                stream_command::default_parameters(quality, key, width, height),
            ]
            .join("\n")
        }
        "presets" => stream_command::presets()
            .iter()
            .flat_map(|p| {
                [
                    p.name.to_string(),
                    p.note.to_string(),
                    stream_command::parameters_for(
                        p.parameters,
                        i(&a[0]),
                        b(&a[1]),
                        i(&a[2]),
                        i(&a[3]),
                    ),
                ]
            })
            .collect::<Vec<_>>()
            .join("\n"),
        "presenter" => {
            let url = presenter::page_url(s(&a[0]), i(&a[1]), s(&a[2]));
            [
                presenter::host_for_url(s(&a[0])),
                url.clone(),
                flag(presenter::valid_place(i(&a[3]), i(&a[4]), i(&a[5]))).to_string(),
                presenter::play_command(i(&a[3]), i(&a[4]), &url),
                presenter::play_command(i(&a[3]), i(&a[4]), s(&a[0])),
                presenter::clear_command(i(&a[3]), i(&a[4])),
            ]
            .join("\n")
        }
        "setting" => capture::setting_text(capture::setting_from(s(&a[0]))).to_string(),
        "plan" => {
            let situation = capture::Situation {
                channel: i(&a[1]),
                server: s(&a[2]).to_string(),
                config_read: b(&a[3]),
                ndi_declared: b(&a[4]),
                ndi_name: s(&a[5]).to_string(),
                ndi_available: b(&a[6]),
                ndi_source: s(&a[7]).to_string(),
                media_folder_set: b(&a[8]),
            };
            let setting = [
                capture::Setting::Automatic,
                capture::Setting::Ndi,
                capture::Setting::Server,
            ][i(&a[0]) as usize];
            let plan = capture::plan(setting, &situation);
            let route = match plan.route {
                capture::Route::None => 0,
                capture::Route::Ndi => 1,
                capture::Route::Server => 2,
            };
            format!(
                "{route}|{}\n{}\n{}",
                plan.why,
                capture::ndi_problem(&situation),
                capture::server_problem(&situation)
            )
        }
        "findSource" => {
            let sources: Vec<String> = a[0]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| s(v).to_string())
                .collect();
            capture::find_source(&sources, s(&a[1]))
        }
        "still" => {
            let name = capture::still_name(big(&a[1]));
            format!("{name}\n{}", capture::still_command(i(&a[0]), &name))
        }
        "ndiList" => format!(
            "{}\n{}",
            ndi_input_rules::parse_list(s(&a[0])).join("|"),
            flag(ndi_input_rules::reply_complete(s(&a[0])))
        ),
        "ndiCommand" => format!(
            "{}\n{}",
            ndi_input_rules::command(
                s(&a[0]),
                i(&a[1]),
                i(&a[2]),
                s(&a[3]),
                s(&a[4]),
                i(&a[5]),
                s(&a[6]),
                s(&a[7]),
                b(&a[8])
            ),
            ndi_input_rules::quoted(s(&a[3]))
        ),
        "loudness" => run_loudness(a),
        "peakEstimate" => run_peak_estimate(a),
        "ballistics" => run_ballistics(a),
        "lufsText" => format!(
            "{}\n{}\n{}",
            loudness::text(number(&a[0])),
            bits(loudness::to_lufs(number(&a[1]))),
            bits(loudness::to_energy(number(&a[0])))
        ),
        other => panic!("a case this test does not know: {other}"),
    }
}

/// Whether `text` holds a `QString::arg` place marker (`%1`-`%99`, `%L1`).
fn has_marker(text: &str) -> bool {
    let bytes = text.as_bytes();
    (0..bytes.len()).any(|n| {
        bytes[n] == b'%' && {
            let rest = &bytes[n + 1..];
            let rest = rest.strip_prefix(b"L").unwrap_or(rest);
            rest.first().is_some_and(u8::is_ascii_digit)
        }
    })
}

/// Cases where the port answers differently on purpose. Each kind is listed
/// in DIFFERENCES.md with its reason.
fn deliberate(function: &str, a: &[Value]) -> bool {
    // `%N` inside a name is not re-substituted (caspar-common DIFFERENCES.md):
    // the original formats these with chained `QString::arg`, so a `%1` in the
    // server name, or in a transition, tween or direction word, is replaced by
    // a later field.
    match function {
        "plan" => has_marker(s(&a[2])),
        "ndiCommand" => [&a[4], &a[6], &a[7]].iter().any(|v| has_marker(s(v))),
        _ => false,
    }
}

/// Whether two answers are the same text but for the last digits of doubles
/// (written as their 16 hex digits). The original ran on glibc; the `log10`
/// and `pow` of macOS and Windows end in other bits. On Linux nothing may
/// differ.
fn same_up_to_libm(expected: &str, actual: &str) -> bool {
    if cfg!(target_os = "linux") {
        return expected == actual;
    }
    let parts =
        |t: &str| -> Vec<String> { t.split([',', ';', '\n', ' ']).map(str::to_string).collect() };
    let double = |t: &str| -> Option<f64> {
        (t.len() == 16)
            .then(|| u64::from_str_radix(t, 16).ok())
            .flatten()
            .map(f64::from_bits)
    };
    let (e, a) = (parts(expected), parts(actual));
    e.len() == a.len()
        && e.iter().zip(&a).all(|(e, a)| {
            e == a
                || matches!((double(e), double(a)), (Some(e), Some(a))
                    if (e - a).abs() <= 1e-12 * e.abs().max(1.0))
        })
}

/// Compares oracle output lines with the port; returns (cases read, cases
/// compared, failures).
fn compare(lines: &str) -> (usize, usize, Vec<String>) {
    let _clip = CLIP.lock().unwrap_or_else(|e| e.into_inner());
    let mut read = 0;
    let mut checked = 0;
    let mut failures = Vec::new();
    for line in lines.lines().filter(|l| !l.is_empty()) {
        read += 1;
        let mut parts = line.splitn(3, '\t');
        let function = parts.next().unwrap();
        let arguments: Vec<Value> =
            serde_json::from_str(parts.next().expect("arguments")).expect("arguments are JSON");
        let expected: String = serde_json::from_str(parts.next().expect("a result"))
            .expect("the result is a JSON string");
        if deliberate(function, &arguments) {
            continue;
        }
        let actual = run(function, &arguments);
        checked += 1;
        if actual != expected && !same_up_to_libm(&expected, &actual) {
            failures.push(first_difference(function, &arguments, &expected, &actual));
        }
    }
    ballistics::set_clip_db(-0.1);
    (read, checked, failures)
}

/// A short report: the case and the first piece that differs.
fn first_difference(function: &str, arguments: &[Value], expected: &str, actual: &str) -> String {
    let mut args = Value::Array(arguments.to_vec()).to_string();
    if args.len() > 600 {
        args.truncate(600);
        args.push_str("...");
    }
    let split = |t: &str| -> Vec<String> { t.split(['\n', ';']).map(str::to_string).collect() };
    let (e, a) = (split(expected), split(actual));
    let at = e
        .iter()
        .zip(&a)
        .position(|(x, y)| x != y)
        .unwrap_or(e.len().min(a.len()));
    format!(
        "{function} {args}\n   at part {at}\n   original: {:?}\n       port: {:?}",
        e.get(at),
        a.get(at)
    )
}

/// The committed oracle output, gzipped (about 1.4 MB as text).
fn golden() -> String {
    use std::io::Read;
    let mut text = String::new();
    flate2::read::GzDecoder::new(&include_bytes!("golden/differential.golden.gz")[..])
        .read_to_string(&mut text)
        .expect("the golden file is gzipped UTF-8");
    text
}

// difference: preview/n-server-name-or-transition-word
// difference: preview/fixed-caspar-common-when-added-meterballistics
#[test]
fn every_case_matches_the_original() {
    let golden = golden();
    let (read, checked, failures) = compare(&golden);
    assert_eq!(read, GOLDEN_CASES, "the golden file is all there");
    assert!(
        checked * 10 >= read * 9,
        "most cases are compared ({checked} of {read})"
    );
    assert!(
        failures.is_empty(),
        "{} of {checked} cases differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn the_golden_file_holds_the_seeded_cases() {
    // A changed generator without a regenerated golden file would quietly
    // test stale cases; this catches that.
    let golden = golden();
    let expected = cases(GOLDEN_SEED, GOLDEN_CASES);
    let actual: Vec<String> = golden
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| l.rsplit_once('\t').unwrap().0.to_string())
        .collect();
    assert_eq!(
        actual.len(),
        expected.len(),
        "regenerate with oracle/preview/differential.sh"
    );
    for (n, (a, e)) in actual.iter().zip(&expected).enumerate() {
        assert_eq!(
            a, e,
            "case {n} differs from the generator; regenerate with oracle/preview/differential.sh"
        );
    }
}

#[test]
fn fresh_cases_against_the_oracle() {
    let Ok(oracle) = std::env::var("CASPAR_PREVIEW_DIFF_ORACLE") else {
        eprintln!("CASPAR_PREVIEW_DIFF_ORACLE not set: no fresh cases (oracle/preview/differential.sh builds it)");
        return;
    };
    let seed = std::env::var("CASPAR_DIFF_SEED")
        .ok()
        .map(|s| s.parse::<u64>().expect("CASPAR_DIFF_SEED is a number"))
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos() as u64
        });
    let count = std::env::var("CASPAR_DIFF_CASES")
        .ok()
        .map(|s| s.parse::<usize>().expect("CASPAR_DIFF_CASES is a number"))
        .unwrap_or(2000);
    eprintln!("fresh differential cases: CASPAR_DIFF_SEED={seed} CASPAR_DIFF_CASES={count}");

    let input = cases(seed, count).join("\n") + "\n";
    let mut child = Command::new(&oracle)
        .env("QT_QPA_PLATFORM", "offscreen")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the oracle starts");
    let mut stdin = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let output = child.wait_with_output().expect("the oracle runs");
    writer.join().unwrap().expect("cases written to the oracle");
    assert!(output.status.success(), "the oracle failed");
    let (read, checked, failures) =
        compare(&String::from_utf8(output.stdout).expect("UTF-8 from the oracle"));
    assert_eq!(read, count, "every case came back");
    assert!(
        checked * 10 >= read * 9,
        "most cases are compared ({checked} of {read})"
    );
    assert!(
        failures.is_empty(),
        "seed {seed}: {} of {checked} cases differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
#[ignore = "writes the cases for oracle/preview/differential.sh"]
fn write_cases() {
    let path =
        std::env::var("CASPAR_DIFF_CASES_OUT").expect("CASPAR_DIFF_CASES_OUT names the file");
    std::fs::write(&path, cases(GOLDEN_SEED, GOLDEN_CASES).join("\n") + "\n").unwrap();
}
