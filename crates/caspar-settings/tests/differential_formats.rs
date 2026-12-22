//! Differential test of the settings formats against Qt (work item 171).
//!
//! Random `QSettings` trees (nested groups, string lists, variant lists and
//! maps, byte arrays, unicode keys, every number type Qt stores) and random,
//! messy INI files go through caspar-settings and through Qt's own
//! `QSettings` (`oracle/settings/differential/`). For each case:
//!
//! - **Trees** (`trees`): the same operations (set, remove, sync and reopen)
//!   are applied by both. The INI files they write must be byte for byte the
//!   same, and each side must read both files back as the same keys, values,
//!   groups and status.
//! - **Raw files** (`raw`): a random INI file, as a person or another tool
//!   might leave it, is read by both (same keys and values), then both edit a
//!   copy of it the same way and must write the same bytes.
//! - **Native** (`native`, opt in): the trees again, through the platform's
//!   native format (registry on Windows, a preferences plist on macOS, INI in
//!   `~/.config` elsewhere). Qt reads what caspar-settings wrote and the other
//!   way round.
//!
//! Without Qt, `trees_match_qt_golden` and `raw_files_match_qt_golden` check
//! a fixed set of cases against Qt's output saved in
//! `tests/golden/differential/` (regenerate with `SETTINGS_DIFF_BLESS=1`).
//! With Qt, run the ignored tests:
//!
//! ```text
//! cmake -S oracle/settings/differential -B oracle/build/differential
//! cmake --build oracle/build/differential --config Release
//! SETTINGS_DIFF_QT=$PWD/oracle/build/differential/settings_differential \
//!   cargo test -p caspar-settings --test differential_formats -- --ignored
//! ```
//!
//! `SETTINGS_DIFF_SEED` (default 171) and `SETTINGS_DIFF_CASES` (default 400)
//! choose the cases; `SETTINGS_DIFF_OUT` keeps the case folders. A failure
//! prints the seed, so it can be replayed.
//!
//! Not generated, because they are documented differences (DIFFERENCES.md):
//! lone surrogates, `@DateTime` values, and INI files on Windows (case
//! insensitive in Qt there; the native run covers the registry instead).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use caspar_settings::{IniSettings, Settings, Status, Value};

// ---------------------------------------------------------------------------
// Random numbers (SplitMix64: no dependency, same sequence everywhere).

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        Rng(seed)
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

// ---------------------------------------------------------------------------
// Random trees.

const STRING_PIECES: &[&str] = &[
    "a",
    "Z",
    "0",
    "9",
    "42",
    " ",
    "  ",
    ",",
    ";",
    "=",
    "\"",
    "\\",
    "/",
    "\n",
    "\r",
    "\r\n",
    "\t",
    "\0",
    "\u{1}",
    "\u{1f}",
    "\u{7f}",
    "@",
    "@@",
    "%",
    "%41",
    "#",
    "[",
    "]",
    "(",
    ")",
    "{",
    "}",
    "é",
    "ÿ",
    "€",
    "\u{feff}",
    "\u{e000}",
    "\u{fffd}",
    "\u{ffff}",
    "🎬",
    "\u{10ffff}",
    "日本",
    "x",
    "true",
    "false",
    "1.5",
    "-0",
    "1e5",
    "General",
    "@Variant(",
    "@ByteArray(",
    "@Invalid()",
    "\\x41",
    "\\n",
    "\u{a0}",
    "\u{2028}",
    "ß",
    "İ",
];

const KEY_PIECES: &[&str] = &[
    "a",
    "b",
    "A",
    "B",
    "General",
    "general",
    "GENERAL",
    "%General",
    "x y",
    " lead",
    "trail ",
    "k=v",
    "semi;colon",
    "per%cent",
    "%25",
    "back\\slash",
    "quote\"",
    "é",
    "€",
    "🎬",
    "日本",
    "dot.ted",
    "#hash",
    "[br]",
    "\t",
    "a,b",
    "@at",
    "\u{e000}",
    "\u{ffff}",
    "\u{10ffff}",
    "zz",
    "Zz",
    "1",
    "01",
    "_",
    "-",
];

fn gen_string(rng: &mut Rng) -> String {
    let mut s = String::new();
    for _ in 0..rng.below(7) {
        s.push_str(rng.pick::<&str>(STRING_PIECES));
    }
    s
}

fn gen_key(rng: &mut Rng) -> String {
    let mut parts = Vec::new();
    for _ in 0..1 + rng.below(3) {
        let mut seg = rng.pick(KEY_PIECES).to_string();
        if rng.chance(20) {
            seg.push_str(rng.pick::<&str>(KEY_PIECES));
        }
        parts.push(seg);
    }
    let mut key = parts.join(if rng.chance(10) { "//" } else { "/" });
    if rng.chance(5) {
        key.insert(0, '/');
    }
    if rng.chance(5) {
        key.push('/');
    }
    key
}

fn gen_i32(rng: &mut Rng) -> i32 {
    match rng.below(4) {
        0 => *rng.pick(&[0, 1, -1, i32::MAX, i32::MIN, 1920, -42]),
        1 => rng.below(2000) as i32 - 1000,
        _ => rng.next() as i32,
    }
}

fn gen_double(rng: &mut Rng) -> f64 {
    const SPECIAL: &[f64] = &[
        0.0,
        -0.0,
        0.1,
        1.0 / 3.0,
        1.5,
        3.0,
        1e16,
        1e15,
        123456789012345.0,
        1e21,
        1e-5,
        1e-7,
        5e-324,
        f64::MAX,
        f64::MIN_POSITIVE,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        123456789.125,
        9007199254740992.0,
        -9007199254740994.0,
        0.000001,
        1e-6,
        2.5e-308,
    ];
    match rng.below(4) {
        0 => *rng.pick(SPECIAL),
        1 => (rng.below(2_000_000) as f64 - 1_000_000.0) / 1000.0,
        2 => {
            let v = f64::from_bits(rng.next());
            if v.is_nan() {
                f64::NAN
            } else {
                v
            }
        }
        _ => (rng.next() as i64) as f64 * 10f64.powi(rng.below(40) as i32 - 20),
    }
}

fn gen_float(rng: &mut Rng) -> f32 {
    match rng.below(3) {
        0 => *rng.pick(&[
            0.0f32,
            -0.0,
            0.1,
            1.5,
            f32::MAX,
            f32::MIN_POSITIVE,
            1e-45,
            16777217.0,
        ]),
        1 => (rng.below(20000) as f32 - 10000.0) / 100.0,
        _ => {
            let v = f32::from_bits(rng.next() as u32);
            if v.is_nan() {
                f32::NAN
            } else {
                v
            }
        }
    }
}

fn gen_bytes(rng: &mut Rng) -> Vec<u8> {
    if rng.chance(40) {
        return gen_string(rng).into_bytes();
    }
    (0..rng.below(12)).map(|_| rng.next() as u8).collect()
}

fn gen_value(rng: &mut Rng, depth: usize) -> Value {
    let kinds = if depth == 0 { 15 } else { 17 };
    match rng.below(kinds) {
        0 | 1 => Value::String(gen_string(rng)),
        2 => Value::StringList((0..rng.below(4)).map(|_| gen_string(rng)).collect()),
        3 => Value::ByteArray(gen_bytes(rng)),
        4 => Value::Bool(rng.chance(50)),
        5 => Value::Int(gen_i32(rng)),
        6 => Value::UInt(rng.next() as u32),
        7 => Value::LongLong(rng.next() as i64 >> rng.below(64)),
        8 => Value::ULongLong(rng.next() >> rng.below(64)),
        9 | 10 => Value::Double(gen_double(rng)),
        11 => Value::Float(gen_float(rng)),
        12 => Value::Rect {
            x: gen_i32(rng),
            y: gen_i32(rng),
            width: gen_i32(rng),
            height: gen_i32(rng),
        },
        13 => {
            if rng.chance(50) {
                Value::Size {
                    width: gen_i32(rng),
                    height: gen_i32(rng),
                }
            } else {
                Value::Point {
                    x: gen_i32(rng),
                    y: gen_i32(rng),
                }
            }
        }
        14 => Value::Invalid,
        15 => Value::List(
            (0..rng.below(4))
                .map(|_| gen_value(rng, depth - 1))
                .collect(),
        ),
        _ => {
            let mut map = BTreeMap::new();
            for _ in 0..rng.below(4) {
                let k = if rng.chance(50) {
                    rng.pick(KEY_PIECES).to_string()
                } else {
                    gen_string(rng)
                };
                map.insert(k, gen_value(rng, depth - 1));
            }
            Value::Map(map)
        }
    }
}

enum Op {
    Set(String, Value),
    Remove(String),
    Reopen,
}

fn gen_ops(rng: &mut Rng) -> Vec<Op> {
    gen_ops_with(rng, true)
}

fn gen_ops_with(rng: &mut Rng, phases: bool) -> Vec<Op> {
    // A small pool of keys per case, so later operations overwrite and
    // remove what earlier ones set.
    let pool: Vec<String> = (0..2 + rng.below(6)).map(|_| gen_key(rng)).collect();
    let mut ops = Vec::new();
    for _ in 0..1 + rng.below(12) {
        match rng.below(20) {
            0 | 1 => {
                let key = rng.pick(&pool).clone();
                // Remove a key, or the group above it.
                let key = match key.trim_matches('/').rsplit_once('/') {
                    Some((group, _)) if rng.chance(50) => group.to_string(),
                    _ => key,
                };
                ops.push(Op::Remove(key));
            }
            2 if phases => ops.push(Op::Reopen),
            2 => {}
            _ => {
                let key = rng.pick(&pool).clone();
                ops.push(Op::Set(key, gen_value(rng, 2)));
            }
        }
    }
    ops
}

// ---------------------------------------------------------------------------
// Random raw INI files.

fn gen_raw_value(rng: &mut Rng, out: &mut Vec<u8>) {
    const PIECES: &[&[u8]] = &[
        b"plain",
        b"\"quoted\"",
        b"\"un closed",
        b" spaced ",
        b"a, b, c",
        b"a,",
        b",",
        b"\"a\",\"b\"",
        b"\\n",
        b"\\t",
        b"\\x41",
        b"\\x",
        b"\\101",
        b"\\0",
        b"\\\"",
        b"\\\\",
        b"\\a\\b\\f\\v\\r",
        b"\\u",
        b"@ByteArray(abc)",
        b"@ByteArray()",
        b"@Invalid()",
        b"@Rect(1 2 3 4)",
        b"@Size(5 6)",
        b"@Point(-1 7)",
        b"@Rect(1 2)",
        b"@@lit",
        b"@Unknown(x)",
        b"@",
        b"@Variant(\\0\\0\\0\\x2\\0\\0\\0*)",
        b"@Variant(\\0\\0\\0\\n\\0\\0\\0\\x2\\0h)",
        b"@Variant(\\0\\0\\0\\x6\\x3\\xf0)",
        b"@Variant(garbage)",
        b"@Variant()",
        b"@Variant(\\0\\0\\0\\t\\0\\0\\0\\x1\\0\\0\\0\\n\\0\\0\\0\\x2\\0z)",
        b"caf\xc3\xa9",
        b"\xff\xfe",
        b"\xe2\x82",
        b"\t",
        b";not a comment",
        b" ; comment",
        b"\\",
        b"=",
        b"%41",
        b"true",
        b"1e3",
        b"\"x\" y",
        b"\"\"",
        b"\"a\\\nb\"",
    ];
    for _ in 0..rng.below(4) {
        out.extend_from_slice(rng.pick::<&[u8]>(PIECES));
    }
}

fn gen_raw_key(rng: &mut Rng, out: &mut Vec<u8>) {
    const PIECES: &[&[u8]] = &[
        b"a",
        b"b",
        b"key",
        b"Key",
        b"x y",
        b"%41",
        b"%U00E9",
        b"%U0001F3AC",
        b"%u20ac",
        b"%",
        b"%4",
        b"%ZZ",
        b"\\",
        b"/",
        b"//",
        b"group/k",
        b"caf\xc3\xa9",
        b"\xff",
        b" ",
        b"\t",
        b"General",
        b"%General",
        b"\"q\"",
        b";",
        b"[x]",
    ];
    for _ in 0..1 + rng.below(3) {
        out.extend_from_slice(rng.pick::<&[u8]>(PIECES));
    }
}

fn gen_raw_ini(rng: &mut Rng) -> Vec<u8> {
    let mut out = Vec::new();
    if rng.chance(10) {
        out.extend_from_slice(b"\xef\xbb\xbf");
    }
    let eol: &[u8] = rng.pick::<&[u8]>(&[&b"\n"[..], b"\r\n", b"\r", b"\n"]);
    for _ in 0..rng.below(14) {
        match rng.below(12) {
            0 | 1 => {
                const SECTIONS: &[&[u8]] = &[
                    b"[General]",
                    b"[general]",
                    b"[%General]",
                    b"[group]",
                    b"[a/b]",
                    b"[a%2Fb]",
                    b"[ spaced ]",
                    b"[]",
                    b"[unclosed",
                    b"[x]y",
                    b"[\\]",
                    b"[caf\xc3\xa9]",
                    b"[%U00E9]",
                    b"[[double]]",
                    b"[;]",
                ];
                out.extend_from_slice(rng.pick::<&[u8]>(SECTIONS));
            }
            2 => out.extend_from_slice(rng.pick::<&[u8]>(&[
                &b"; comment"[..],
                b"# hash",
                b"",
                b"   ",
                b"\t",
            ])),
            3 => {
                // A line without '='.
                gen_raw_key(rng, &mut out);
            }
            _ => {
                if rng.chance(10) {
                    out.push(b' ');
                }
                gen_raw_key(rng, &mut out);
                out.extend_from_slice(rng.pick::<&[u8]>(&[
                    &b"="[..],
                    b" = ",
                    b"=",
                    b"\t=\t",
                    b"==",
                ]));
                gen_raw_value(rng, &mut out);
                if rng.chance(8) {
                    // A continuation line.
                    out.push(b'\\');
                    out.extend_from_slice(eol);
                    gen_raw_value(rng, &mut out);
                }
            }
        }
        out.extend_from_slice(eol);
    }
    if rng.chance(15) {
        out.truncate(out.len().saturating_sub(eol.len()));
    }
    out
}

// ---------------------------------------------------------------------------
// The spec Qt reads (see differential.cpp).

fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".into();
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// UTF-16BE, as differential.cpp's `text` reads it.
fn hex16(s: &str) -> String {
    let bytes: Vec<u8> = s.encode_utf16().flat_map(u16::to_be_bytes).collect();
    hex(&bytes)
}

fn spec_value(v: &Value, out: &mut String) {
    match v {
        Value::Invalid => out.push('n'),
        Value::String(s) => write!(out, "s {}", hex16(s)).unwrap(),
        Value::StringList(l) => {
            write!(out, "L {}", l.len()).unwrap();
            for s in l {
                write!(out, " {}", hex16(s)).unwrap();
            }
        }
        Value::List(l) => {
            write!(out, "V {}", l.len()).unwrap();
            for item in l {
                out.push(' ');
                spec_value(item, out);
            }
        }
        Value::Map(m) => {
            write!(out, "M {}", m.len()).unwrap();
            for (k, item) in m {
                write!(out, " {} ", hex16(k)).unwrap();
                spec_value(item, out);
            }
        }
        Value::ByteArray(b) => write!(out, "b {}", hex(b)).unwrap(),
        Value::Bool(b) => write!(out, "B {}", *b as u8).unwrap(),
        Value::Int(i) => write!(out, "i {i}").unwrap(),
        Value::UInt(i) => write!(out, "u {i}").unwrap(),
        Value::LongLong(i) => write!(out, "x {i}").unwrap(),
        Value::ULongLong(i) => write!(out, "X {i}").unwrap(),
        Value::Double(d) => write!(out, "d {:016x}", d.to_bits()).unwrap(),
        Value::Float(f) => write!(out, "f {:08x}", f.to_bits()).unwrap(),
        Value::Rect {
            x,
            y,
            width,
            height,
        } => write!(out, "R {x} {y} {width} {height}").unwrap(),
        Value::Size { width, height } => write!(out, "Z {width} {height}").unwrap(),
        Value::Point { x, y } => write!(out, "P {x} {y}").unwrap(),
        Value::Opaque(_) | Value::DateTime(_) => unreachable!("not generated"),
    }
}

fn spec_ops(ops: &[Op]) -> String {
    let mut out = String::new();
    for op in ops {
        match op {
            Op::Set(k, v) => {
                write!(out, "set {} ", hex16(k)).unwrap();
                spec_value(v, &mut out);
            }
            Op::Remove(k) => write!(out, "rm {}", hex16(k)).unwrap(),
            Op::Reopen => out.push_str("---"),
        }
        out.push('\n');
    }
    out
}

/// The phases of a case: the operations between reopens. Each phase is a
/// separate process opening the file (see differential.cpp's `phase`).
fn phases(ops: &[Op]) -> Vec<&[Op]> {
    ops.split(|op| matches!(op, Op::Reopen)).collect()
}

fn apply(ops: &[Op], mut s: Settings) {
    for op in ops {
        match op {
            Op::Set(k, v) => s.set_value(k, v.clone()),
            Op::Remove(k) => s.remove(k),
            Op::Reopen => unreachable!("split into phases first"),
        }
    }
}

/// An INI file with `\n` line ends on every platform, as the Linux Qt writes.
fn open_ini(path: &Path) -> Settings {
    let mut ini = IniSettings::open(path).expect("open ini");
    ini.set_line_ending("\n");
    Settings::with_backend(Box::new(ini))
}

// ---------------------------------------------------------------------------
// Dumps, as differential.cpp writes them.

fn esc(s: &str) -> String {
    let mut out = String::new();
    for u in s.encode_utf16() {
        if !(0x20..0x7f).contains(&u) || matches!(u, 0x5c | 0x7c | 0x3b | 0x28 | 0x29 | 0x3d) {
            write!(out, "\\u{{{u:x}}}").unwrap();
        } else {
            out.push(u as u8 as char);
        }
    }
    out
}

fn describe(v: &Value) -> String {
    match v {
        Value::Invalid => "invalid".into(),
        Value::String(s) => format!("string:{}", esc(s)),
        Value::StringList(l) => format!(
            "stringlist[{}]:{}",
            l.len(),
            l.iter().map(|s| esc(s)).collect::<Vec<_>>().join("|")
        ),
        Value::List(l) => format!(
            "list[{}]:({})",
            l.len(),
            l.iter().map(describe).collect::<Vec<_>>().join(";")
        ),
        Value::Map(m) => {
            // QVariantMap's order: UTF-16 code units.
            let mut entries: Vec<_> = m.iter().collect();
            entries.sort_by(|a, b| qtcompat::compare_utf16(a.0, b.0));
            format!(
                "map[{}]:({})",
                entries.len(),
                entries
                    .iter()
                    .map(|(k, v)| format!("{}={}", esc(k), describe(v)))
                    .collect::<Vec<_>>()
                    .join(";")
            )
        }
        Value::ByteArray(b) => format!(
            "bytes:{}",
            b.iter().map(|x| format!("{x:02x}")).collect::<String>()
        ),
        Value::Rect {
            x,
            y,
            width,
            height,
        } => format!("rect:{x},{y},{width},{height}"),
        Value::Size { width, height } => format!("size:{width},{height}"),
        Value::Point { x, y } => format!("point:{x},{y}"),
        Value::Int(i) => format!("int:{i}"),
        Value::UInt(i) => format!("uint:{i}"),
        Value::Bool(b) => format!("bool:{b}"),
        Value::Double(_) => format!("double:{}", v.to_qstring()),
        Value::Float(_) => format!("float:{}", v.to_qstring()),
        Value::LongLong(i) => format!("longlong:{i}"),
        Value::ULongLong(i) => format!("ulonglong:{i}"),
        Value::DateTime(_) => "other:QDateTime".into(),
        Value::Opaque(_) => "other:opaque".into(),
    }
}

/// A plist `<date>` reads as its ISO 8601 text here and as a `QDateTime` in Qt
/// (DIFFERENCES.md, "Dates"). The preferences macOS shares between all
/// applications hold some.
fn is_plist_date(text: &str) -> bool {
    cfg!(target_os = "macos")
        && text.len() >= "2026-12-14T04:06:57Z".len()
        && text.ends_with('Z')
        && text.char_indices().all(|(i, c)| match i {
            4 | 7 => c == '-',
            10 => c == 'T',
            13 | 16 => c == ':',
            19 => c == '.' || c == 'Z',
            _ => c.is_ascii_digit() || i + 1 == text.len(),
        })
}

fn dump(s: &Settings) -> String {
    let mut lines: Vec<String> = s
        .all_keys()
        .iter()
        .map(|k| {
            let v = s.value(k).unwrap_or(Value::Invalid);
            let v = match &v {
                Value::String(text) if is_plist_date(text) => "other:QDateTime".into(),
                v => describe(v),
            };
            format!("{}={v}", esc(k))
        })
        .collect();
    let join = |l: Vec<String>| l.iter().map(|x| esc(x)).collect::<Vec<_>>().join("|");
    lines.push(format!("groups:{}", join(s.child_groups())));
    lines.push(format!("keys:{}", join(s.child_keys())));
    lines.push(format!(
        "status:{}",
        match s.status() {
            Status::NoError => "ok",
            Status::AccessError => "access",
            Status::FormatError => "format",
        }
    ));
    lines.join("\n") + "\n"
}

// ---------------------------------------------------------------------------
// Running and comparing.

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(default)
}

fn qt_helper() -> PathBuf {
    let path = std::env::var_os("SETTINGS_DIFF_QT").expect(
        "SETTINGS_DIFF_QT must name the settings_differential binary \
         (oracle/settings/differential); see the top of this file",
    );
    PathBuf::from(path)
}

fn run_qt(args: &[&std::ffi::OsStr]) {
    let status = Command::new(qt_helper())
        .args(args)
        .status()
        .expect("run settings_differential");
    assert!(status.success(), "settings_differential failed: {status}");
}

/// Qt writes, then reads in a second process (see differential.cpp).
fn run_qt_ini(dir: &Path) {
    run_qt(&["ini-write".as_ref(), dir.as_os_str(), "0".as_ref()]);
    run_qt(&["ini-read".as_ref(), dir.as_os_str()]);
}

struct Workdir {
    path: PathBuf,
    _temp: Option<tempfile::TempDir>,
}

fn workdir(name: &str) -> Workdir {
    match std::env::var_os("SETTINGS_DIFF_OUT") {
        Some(out) => {
            let path = PathBuf::from(out).join(name);
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Workdir { path, _temp: None }
        }
        None => {
            let temp = tempfile::tempdir().unwrap();
            Workdir {
                path: temp.path().to_path_buf(),
                _temp: Some(temp),
            }
        }
    }
}

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The first line that differs, for the report.
fn first_difference(what: &str, ours: &[u8], qt: &[u8]) -> String {
    let ours = String::from_utf8_lossy(ours);
    let qt = String::from_utf8_lossy(qt);
    let (mut a, mut b) = (ours.split('\n'), qt.split('\n'));
    for line in 1.. {
        match (a.next(), b.next()) {
            (None, None) => break,
            (x, y) if x == y => continue,
            (x, y) => {
                return format!(
                    "{what}, line {line}:\n    rust: {:?}\n    qt:   {:?}",
                    x.unwrap_or("<end>"),
                    y.unwrap_or("<end>")
                )
            }
        }
    }
    format!("{what}: same lines, different bytes (line ends?)")
}

#[derive(Default)]
struct Report {
    failures: Vec<String>,
    checked: usize,
}

impl Report {
    fn compare(&mut self, case: &str, what: &str, ours: &[u8], qt: &[u8]) {
        self.checked += 1;
        if ours != qt {
            self.failures
                .push(format!("{case}: {}", first_difference(what, ours, qt)));
        }
    }

    fn finish(self, kind: &str, seed: u64) {
        if self.failures.is_empty() {
            eprintln!(
                "{kind}: {} comparisons match Qt (seed {seed})",
                self.checked
            );
            return;
        }
        if let Some(out) = std::env::var_os("SETTINGS_DIFF_OUT") {
            let path = PathBuf::from(out).join(format!("{}.report", kind.replace(' ', "-")));
            let _ = std::fs::write(&path, self.failures.join("\n") + "\n");
            eprintln!("every difference: {}", path.display());
        }
        let shown: Vec<_> = self.failures.iter().take(15).cloned().collect();
        panic!(
            "{kind}: {} of {} comparisons differ from Qt (SETTINGS_DIFF_SEED={seed}).\n{}{}",
            self.failures.len(),
            self.checked,
            shown.join("\n"),
            if self.failures.len() > shown.len() {
                "\n..."
            } else {
                ""
            }
        );
    }
}

fn case_name(i: usize) -> String {
    format!("case-{i:04}")
}

/// Generates the tree cases and runs them, phase by phase: caspar-settings
/// writes `rust.ini`, and with Qt (`qt`), Qt writes `qt.ini` while the two
/// take turns on `mixed-q.ini` (Qt first) and `mixed-r.ini` (Rust first).
fn run_trees(dir: &Path, seed: u64, cases: usize, qt: bool) {
    let mut rng = Rng::new(seed);
    let mut all = Vec::new();
    for i in 0..cases {
        let ops = gen_ops(&mut rng);
        let case = dir.join(case_name(i));
        std::fs::create_dir_all(&case).unwrap();
        std::fs::write(case.join("ops.txt"), spec_ops(&ops)).unwrap();
        all.push(ops);
    }
    let most = all.iter().map(|ops| phases(ops).len()).max().unwrap_or(0);
    for n in 0..most {
        if qt {
            let n = n.to_string();
            run_qt(&["ini-write".as_ref(), dir.as_os_str(), n.as_ref()]);
        }
        for (i, ops) in all.iter().enumerate() {
            let Some(phase) = phases(ops).get(n).copied() else {
                continue;
            };
            let case = dir.join(case_name(i));
            apply(phase, open_ini(&case.join("rust.ini")));
            if qt {
                let mixed = if n % 2 == 0 {
                    "mixed-r.ini"
                } else {
                    "mixed-q.ini"
                };
                apply(phase, open_ini(&case.join(mixed)));
            }
        }
    }
    if qt {
        run_qt(&["ini-read".as_ref(), dir.as_os_str()]);
    }
}

/// Generates the raw cases (a file plus edits) and lets caspar-settings
/// write `raw-rust.ini`.
fn prepare_raw(dir: &Path, seed: u64, cases: usize) {
    // A different stream from the trees, so both can grow independently.
    let mut rng = Rng::new(seed ^ 0x5241_5721_0000_0171);
    for i in 0..cases {
        let raw = gen_raw_ini(&mut rng);
        // One process edits the file: no phases.
        let edits = gen_ops_with(&mut rng, false);
        let case = dir.join(case_name(i));
        std::fs::create_dir_all(&case).unwrap();
        std::fs::write(case.join("raw.ini"), &raw).unwrap();
        std::fs::write(case.join("edit.txt"), spec_ops(&edits)).unwrap();
        // QSettings only takes keys from the trees part of ops.txt; leave it empty.
        std::fs::write(case.join("ops.txt"), "").unwrap();
        let copy = case.join("raw-rust.ini");
        std::fs::write(&copy, &raw).unwrap();
        apply(&edits, open_ini(&copy));
    }
}

fn check_trees(dir: &Path, cases: usize, report: &mut Report) {
    for i in 0..cases {
        let name = case_name(i);
        let case = dir.join(&name);
        // A case that only removes keys leaves no file behind.
        let rust_ini =
            std::fs::read(case.join("rust.ini")).unwrap_or_else(|_| b"<no file>".to_vec());
        let qt_ini = std::fs::read(case.join("qt.ini")).unwrap_or_else(|_| b"<no file>".to_vec());
        report.compare(&name, "file written", &rust_ini, &qt_ini);
        // Qt and caspar-settings taking turns write the same file too.
        for mixed in ["mixed-q.ini", "mixed-r.ini"] {
            if let Ok(bytes) = std::fs::read(case.join(mixed)) {
                report.compare(
                    &name,
                    &format!("file written in turns ({mixed})"),
                    &bytes,
                    &qt_ini,
                );
            }
        }
        // Each side reads Qt's file.
        let ours = dump(&open_ini(&case.join("qt.ini")));
        report.compare(
            &name,
            "reading Qt's file",
            ours.as_bytes(),
            &read(&case.join("qt.dump")),
        );
        // Each side reads the Rust file (only differs from the above when the
        // files differ).
        if rust_ini != qt_ini {
            let ours = dump(&open_ini(&case.join("rust.ini")));
            if let Ok(qt) = std::fs::read(case.join("rust.dump")) {
                report.compare(&name, "reading the Rust file", ours.as_bytes(), &qt);
            }
        }
    }
}

fn check_raw(dir: &Path, cases: usize, report: &mut Report) {
    for i in 0..cases {
        let name = case_name(i);
        let case = dir.join(&name);
        // Read a copy, so a stray write could not change what Qt was given.
        let copy = case.join("raw-read.ini");
        std::fs::copy(case.join("raw.ini"), &copy).unwrap();
        let ours = dump(&open_ini(&copy));
        report.compare(
            &name,
            "reading the raw file",
            ours.as_bytes(),
            &read(&case.join("raw.dump")),
        );
        report.compare(
            &name,
            "editing the raw file",
            &read(&case.join("raw-rust.ini")),
            &read(&case.join("raw-qt.ini")),
        );
    }
}

/// Cases where only Qt writes: drop the Rust inputs Qt would also dump.
fn without(dir: &Path, cases: usize, file: &str) {
    for i in 0..cases {
        let _ = std::fs::remove_file(dir.join(case_name(i)).join(file));
    }
}

// ---------------------------------------------------------------------------
// With Qt.

#[test]
#[ignore = "needs Qt: set SETTINGS_DIFF_QT (see the top of this file)"]
fn random_trees_match_qt() {
    let seed = env_u64("SETTINGS_DIFF_SEED", 171);
    let cases = env_u64("SETTINGS_DIFF_CASES", 400) as usize;
    let work = workdir("trees");
    run_trees(&work.path, seed, cases, true);
    let mut report = Report::default();
    check_trees(&work.path, cases, &mut report);
    report.finish("trees", seed);
}

#[test]
#[ignore = "needs Qt: set SETTINGS_DIFF_QT (see the top of this file)"]
fn random_raw_files_match_qt() {
    let seed = env_u64("SETTINGS_DIFF_SEED", 171);
    let cases = env_u64("SETTINGS_DIFF_CASES", 400) as usize;
    let work = workdir("raw");
    prepare_raw(&work.path, seed, cases);
    without(&work.path, cases, "rust.ini");
    run_qt_ini(&work.path);
    let mut report = Report::default();
    check_raw(&work.path, cases, &mut report);
    report.finish("raw", seed);
}

/// Set for [`read_native_in_a_process_of_its_own`]: the native cases' folder.
const READ_NATIVE: &str = "SETTINGS_DIFF_READ_NATIVE";

const NATIVE_ORG: &str = "CasparCG";

/// Not a check of its own: `random_trees_match_qt_native` runs it as a second
/// process. A process that wrote preferences on macOS reads them back from its
/// own cache; only another one sees what the system stored (which has lost a
/// text that is nothing but a byte order mark). Qt reads in a second process
/// too.
#[test]
#[ignore = "run by random_trees_match_qt_native"]
fn read_native_in_a_process_of_its_own() {
    let Some(work) = std::env::var_os(READ_NATIVE).map(PathBuf::from) else {
        return;
    };
    for i in 0.. {
        let case = work.join(case_name(i));
        let Ok(apps) = std::fs::read_to_string(case.join("app.txt")) else {
            break;
        };
        let (qt_app, rust_app) = apps.trim_end().split_once('\n').unwrap();
        for (app, file) in [(rust_app, "rust-own.dump"), (qt_app, "rust-reads-qt.dump")] {
            let read = dump(&Settings::native(NATIVE_ORG, app).unwrap());
            std::fs::write(case.join(file), read).unwrap();
        }
    }
}

/// The trees through the native format. Writes real settings under
/// `CasparCG/DiffTest-*` (registry, ~/Library/Preferences or ~/.config)
/// and removes them again.
#[test]
#[ignore = "needs Qt and writes native settings: set SETTINGS_DIFF_QT"]
fn random_trees_match_qt_native() {
    const ORG: &str = NATIVE_ORG;
    let seed = env_u64("SETTINGS_DIFF_SEED", 171);
    let cases = env_u64("SETTINGS_DIFF_NATIVE_CASES", 60) as usize;
    let tag = std::env::var("SETTINGS_DIFF_TAG").unwrap_or_else(|_| std::process::id().to_string());
    let work = workdir("native");
    let mut rng = Rng::new(seed);
    let mut apps = Vec::new();
    let mut all = Vec::new();
    for i in 0..cases {
        let ops = gen_ops(&mut rng);
        let case = work.path.join(case_name(i));
        std::fs::create_dir_all(&case).unwrap();
        let qt_app = format!("DiffTest-{tag}-q{i}");
        let rust_app = format!("DiffTest-{tag}-r{i}");
        std::fs::write(case.join("ops.txt"), spec_ops(&ops)).unwrap();
        std::fs::write(case.join("app.txt"), format!("{qt_app}\n{rust_app}\n")).unwrap();
        clear_native(ORG, &rust_app);
        apps.push((qt_app, rust_app));
        all.push(ops);
    }
    let most = all.iter().map(|ops| phases(ops).len()).max().unwrap_or(0);
    for n in 0..most {
        let arg = n.to_string();
        run_qt(&[
            "native-write".as_ref(),
            work.path.as_os_str(),
            ORG.as_ref(),
            arg.as_ref(),
        ]);
        for (ops, (_, rust_app)) in all.iter().zip(&apps) {
            if let Some(phase) = phases(ops).get(n) {
                apply(phase, Settings::native(ORG, rust_app).unwrap());
            }
        }
    }
    run_qt(&["native-read".as_ref(), work.path.as_os_str(), ORG.as_ref()]);
    let status = Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "read_native_in_a_process_of_its_own",
        ])
        .env(READ_NATIVE, &work.path)
        .stdout(std::process::Stdio::null())
        .status()
        .expect("run this test again to read");
    assert!(status.success(), "reading in a second process: {status}");

    let mut report = Report::default();
    for i in 0..apps.len() {
        let name = case_name(i);
        let case = work.path.join(&name);
        let qt_own = read(&case.join("qt.dump"));
        let qt_reads_rust = read(&case.join("rust.dump"));
        let rust_own = read(&case.join("rust-own.dump"));
        let rust_reads_qt = read(&case.join("rust-reads-qt.dump"));
        report.compare(&name, "Qt reads what Rust wrote", &qt_reads_rust, &qt_own);
        report.compare(&name, "Rust reads what Qt wrote", &rust_reads_qt, &qt_own);
        report.compare(&name, "Rust reads its own", &rust_own, &qt_own);
    }

    let mut args: Vec<std::ffi::OsString> = vec!["native-clear".into(), ORG.into()];
    for (q, r) in &apps {
        args.push(q.into());
        args.push(r.into());
    }
    let refs: Vec<&std::ffi::OsStr> = args.iter().map(|a| a.as_os_str()).collect();
    run_qt(&refs);
    report.finish("native", seed);
}

/// Removes every key of a native settings application.
fn clear_native(org: &str, app: &str) {
    let mut s = Settings::native(org, app).unwrap();
    for key in s.all_keys() {
        s.remove(&key);
    }
    let _ = s.sync();
}

// ---------------------------------------------------------------------------
// Without Qt: the golden cases.

const GOLDEN_SEED: u64 = 171;
const GOLDEN_CASES: usize = 40;

fn golden_dir(kind: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/differential")
        .join(kind)
}

fn bless() -> bool {
    std::env::var_os("SETTINGS_DIFF_BLESS").is_some()
}

/// Saves what Qt produced for the golden cases (Qt's files only).
fn save_golden(work: &Path, kind: &str, files: &[&str]) {
    let golden = golden_dir(kind);
    let _ = std::fs::remove_dir_all(&golden);
    for i in 0..GOLDEN_CASES {
        let name = case_name(i);
        std::fs::create_dir_all(golden.join(&name)).unwrap();
        for file in files {
            let from = work.join(&name).join(file);
            if from.exists() {
                std::fs::copy(&from, golden.join(&name).join(file)).unwrap();
            }
        }
    }
}

/// Copies Qt's saved output for the golden cases into the work folder.
fn load_golden(work: &Path, kind: &str, files: &[&str]) {
    let golden = golden_dir(kind);
    assert!(
        golden.exists(),
        "{} is missing; regenerate with SETTINGS_DIFF_BLESS=1 SETTINGS_DIFF_QT=...",
        golden.display()
    );
    for i in 0..GOLDEN_CASES {
        let name = case_name(i);
        for file in files {
            let from = golden.join(&name).join(file);
            if from.exists() {
                std::fs::copy(&from, work.join(&name).join(file)).unwrap();
            }
        }
    }
}

#[test]
fn trees_match_qt_golden() {
    let work = workdir("golden-trees");
    run_trees(&work.path, GOLDEN_SEED, GOLDEN_CASES, bless());
    let files = ["qt.ini", "qt.dump", "rust.dump"];
    if bless() {
        save_golden(&work.path, "trees", &files);
    } else {
        load_golden(&work.path, "trees", &files);
    }
    let mut report = Report::default();
    check_trees(&work.path, GOLDEN_CASES, &mut report);
    report.finish("golden trees", GOLDEN_SEED);
}

#[test]
fn raw_files_match_qt_golden() {
    let work = workdir("golden-raw");
    prepare_raw(&work.path, GOLDEN_SEED, GOLDEN_CASES);
    without(&work.path, GOLDEN_CASES, "rust.ini");
    let files = ["raw.dump", "raw-qt.ini"];
    if bless() {
        run_qt_ini(&work.path);
        save_golden(&work.path, "raw", &files);
    } else {
        load_golden(&work.path, "raw", &files);
    }
    let mut report = Report::default();
    check_raw(&work.path, GOLDEN_CASES, &mut report);
    report.finish("golden raw", GOLDEN_SEED);
}

#[test]
fn generator_is_stable() {
    // The golden files depend on the exact sequence: if this changes,
    // regenerate them (SETTINGS_DIFF_BLESS=1).
    let mut rng = Rng::new(GOLDEN_SEED);
    let ops = gen_ops(&mut rng);
    let spec = spec_ops(&ops);
    assert!(!spec.is_empty());
    let mut rng = Rng::new(0);
    assert_eq!(rng.next(), 0xe220_a839_7b1d_cdaf);
}
