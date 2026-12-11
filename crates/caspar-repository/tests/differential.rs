//! Differential test against the original (item 177): random RRUP streams
//! through `RrupParser` and `notification`, compared with what the original
//! `RrupDevice`/`RepositoryDevice` made of the same streams read by read
//! (`oracle/repository/differential_oracle.cpp`).
//!
//! The streams split UTF-8 sequences and the "\r\n\r\n" separator across
//! reads, cut messages off, carry unknown and malformed commands, invalid
//! UTF-8, Unicode white space around the fields, huge payloads, and drop the
//! connection in between. Every change, its order, every ignored and
//! malformed message and every subscribe line must match.
//!
//! Three ways to run:
//!
//! * `cargo test -p caspar-repository --test differential`: replays the
//!   committed `tests/data/differential.cases` and compares with
//!   `differential.golden`, which the oracle wrote.
//! * `RRUP_DIFFERENTIAL_WRITE=1`: rewrites `differential.cases` from the fixed
//!   seed (then run `oracle/repository/build.sh` to regenerate the golden).
//! * `RRUP_ORACLE=oracle/build/repository/differential_oracle`: generates
//!   fresh cases (`RRUP_SEED`, `RRUP_CASES`; the seed is random if unset and
//!   printed), runs the oracle on them and compares.
//!
//! Known differences, from DIFFERENCES.md, kept out of the comparison:
//! a malformed ADD/REMOVE (the original's behaviour is undefined, so the
//! oracle reports it instead), what follows a connection lost in the middle
//! of a message (the port drops the partial message), a byte order mark at
//! the start of a later connection, and `%` in subscribe names.

use std::fmt::Write as _;
use std::path::PathBuf;

use caspar_repository::protocol::{
    encode_message, notification, subscribe_message, Notification, RrupParser,
};
use caspar_repository::ChangeKind;

/// The seed the committed cases come from.
const COMMITTED_SEED: u64 = 0x1770_5eed;
/// How many committed cases.
const COMMITTED_CASES: usize = 600;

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
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

/// White space `QString::trimmed` removes, and some it does not.
const SPACES: &[&str] = &[
    " ", "\t", "\u{b}", "\u{c}", "\u{a0}", "\u{85}", "\u{1680}", "\u{2000}", "\u{2028}",
    "\u{2029}", "\u{3000}", "\u{feff}", "\u{200b}", "\u{180e}", "\u{202f}", "\u{205f}", "\r", "\n",
];

/// Bytes that are not valid UTF-8 in several ways.
const BROKEN: &[&[u8]] = &[
    b"\xff",
    b"\xfe",
    b"\x80",
    b"\xbf",
    b"\xc0\x80",
    b"\xc1\xbf",
    b"\xe0\x80\x80",
    b"\xed\xa0\x80",
    b"\xed\xbf\xbf",
    b"\xf4\x90\x80\x80",
    b"\xf5\x80\x80\x80",
    b"\xf8\x88\x80\x80\x80",
    b"\xe2\x82",
    b"\xe2\x82A",
    b"\xf0\x9f\x8e",
    b"\xc3",
    b"\xf0\x9f",
];

const TEXT: &[&str] = &[
    "a",
    "Z",
    "0",
    "42",
    "story-1",
    "<",
    ">",
    "&amp;",
    "\"",
    "'",
    "%1",
    "é",
    "ü",
    "ß",
    "中",
    "文",
    "😀",
    "🎬",
    "\u{fffd}",
    "\u{10ffff}",
    "\u{e000}",
    "\0",
    "\\",
    "\r\n",
    "ADD",
    "REMOVE",
    "\r",
];

fn text(rng: &mut Rng, max: usize, out: &mut Vec<u8>) {
    for _ in 0..rng.below(max + 1) {
        match rng.below(20) {
            0 => out.extend_from_slice(rng.pick::<&[u8]>(BROKEN)),
            1 | 2 => out.extend_from_slice(rng.pick(SPACES).as_bytes()),
            _ => out.extend_from_slice(rng.pick(TEXT).as_bytes()),
        }
    }
}

fn padding(rng: &mut Rng, out: &mut Vec<u8>) {
    if rng.chance(30) {
        for _ in 0..1 + rng.below(3) {
            out.extend_from_slice(rng.pick(SPACES).as_bytes());
        }
    }
}

fn line_end(rng: &mut Rng, out: &mut Vec<u8>) {
    out.extend_from_slice(match rng.below(40) {
        0 => b"\n",
        1 => b"\r\r\n",
        2 => b"\r\n\n",
        _ => b"\r\n",
    });
}

fn field(rng: &mut Rng, max: usize, out: &mut Vec<u8>) {
    padding(rng, out);
    text(rng, max, out);
    padding(rng, out);
}

fn xml(rng: &mut Rng, out: &mut Vec<u8>) {
    padding(rng, out);
    out.extend_from_slice(b"<item><title>");
    text(rng, 12, out);
    out.extend_from_slice(b"</title></item>");
    padding(rng, out);
}

const UNKNOWN: &[&str] = &[
    "add",
    "Add",
    "ADD ",
    " ADD",
    "ADD\t",
    "REMOVED",
    "REMOV",
    "remove",
    "SUBSCRIBE news web",
    "",
    "\u{feff}ADD",
    "ÄDD",
    "ADD\0",
    "UPDATE",
    "201 OK",
    "ADD\u{a0}",
];

/// One message with its terminating empty line.
fn message(rng: &mut Rng, out: &mut Vec<u8>) {
    match rng.below(12) {
        0..=4 => {
            out.extend_from_slice(b"ADD");
            line_end(rng, out);
            field(rng, 4, out);
            line_end(rng, out);
            if rng.chance(85) {
                xml(rng, out);
            } else {
                field(rng, 6, out);
            }
            while rng.chance(15) {
                line_end(rng, out);
                field(rng, 4, out);
            }
        }
        5..=7 => {
            out.extend_from_slice(b"REMOVE");
            line_end(rng, out);
            field(rng, 4, out);
            while rng.chance(15) {
                line_end(rng, out);
                field(rng, 4, out);
            }
        }
        8 => {
            // malformed: too few lines
            match rng.below(4) {
                0 => out.extend_from_slice(b"ADD"),
                1 => out.extend_from_slice(b"REMOVE"),
                2 => {
                    out.extend_from_slice(b"ADD\r\n");
                    field(rng, 4, out);
                }
                _ => out.extend_from_slice(b"ADD\nid\nxml"),
            }
        }
        9 | 10 => {
            out.extend_from_slice(rng.pick(UNKNOWN).as_bytes());
            while rng.chance(50) {
                line_end(rng, out);
                field(rng, 4, out);
            }
        }
        _ => text(rng, 10, out),
    }
    out.extend_from_slice(b"\r\n\r\n");
    if rng.chance(5) {
        out.extend_from_slice(b"\r\n");
    }
}

/// Splits `bytes` into reads at random places.
fn reads(rng: &mut Rng, bytes: &[u8]) -> Vec<Vec<u8>> {
    if bytes.is_empty() {
        return Vec::new();
    }
    let style = rng.below(4);
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let n = match style {
            0 => bytes.len(),
            1 => 1,
            2 => 1 + rng.below(4),
            _ => 1 + rng.below(40),
        };
        let end = (i + n).min(bytes.len());
        out.push(bytes[i..end].to_vec());
        i = end;
    }
    out
}

fn hex(b: &[u8]) -> String {
    b.iter().fold(String::new(), |mut s, x| {
        let _ = write!(s, "{x:02x}");
        s
    })
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// A name for SUBSCRIBE: no `%`, which the original substitutes (see
/// DIFFERENCES.md).
fn name(rng: &mut Rng) -> Vec<u8> {
    let mut out = Vec::new();
    field(rng, 6, &mut out);
    let s = String::from_utf8_lossy(&out).replace('%', "");
    s.into_bytes()
}

fn huge_case(rng: &mut Rng, out: &mut String) {
    match rng.below(3) {
        0 => {
            // one ADD with a payload of up to 2 MB
            let total = 100_000 + rng.below(1_900_000);
            let chunk = 1 + rng.below(65_536);
            let mut pattern = Vec::new();
            text(rng, 30, &mut pattern);
            pattern.retain(|&b| b != b'\r');
            if pattern.is_empty() {
                pattern.push(b'x');
            }
            let _ = writeln!(out, "D {}", hex(b"ADD\r\nbig\r\n<xml>"));
            let _ = writeln!(out, "B {total} {chunk} {}", hex(&pattern));
            let _ = writeln!(out, "D {}", hex(b"</xml>\r\n\r\n"));
        }
        1 => {
            // thousands of small messages in large reads
            let mut pattern = Vec::new();
            message(rng, &mut pattern);
            let total = pattern.len() * (100 + rng.below(1000));
            let chunk = 1 + rng.below(8192);
            let _ = writeln!(out, "B {total} {chunk} {}", hex(&pattern));
        }
        _ => {
            // a huge line that never ends, then the connection drops
            let mut pattern = Vec::new();
            text(rng, 20, &mut pattern);
            pattern.retain(|&b| b != b'\r' && b != b'\n');
            if pattern.is_empty() {
                pattern.push(b'y');
            }
            let total = 50_000 + rng.below(500_000);
            let chunk = 1 + rng.below(32_768);
            let _ = writeln!(out, "D {}", hex(b"ADD\r\n"));
            let _ = writeln!(out, "B {total} {chunk} {}", hex(&pattern));
            out.push_str("R\n");
            let mut tail = Vec::new();
            message(rng, &mut tail);
            for r in reads(rng, &tail) {
                let _ = writeln!(out, "D {}", hex(&r));
            }
        }
    }
}

/// Writes `count` cases from `seed` in the format the oracle reads.
fn generate(seed: u64, count: usize) -> String {
    let mut rng = Rng(seed);
    let mut out = String::new();
    for i in 0..count {
        let _ = writeln!(out, "case {seed:x}-{i}");
        if rng.chance(30) {
            let _ = writeln!(out, "S {} {}", hex(&name(&mut rng)), hex(&name(&mut rng)));
        }
        if i % 40 == 39 {
            huge_case(&mut rng, &mut out);
            out.push_str("end\n");
            continue;
        }
        let connections = if rng.chance(25) { 2 + rng.below(2) } else { 1 };
        for c in 0..connections {
            let mut stream = Vec::new();
            if rng.chance(10) {
                stream.extend_from_slice(b"\xef\xbb\xbf");
            }
            for _ in 0..rng.below(6) {
                message(&mut rng, &mut stream);
            }
            if rng.chance(15) {
                // an unfinished message, or just part of a UTF-8 sequence
                if rng.chance(50) {
                    let mut part = Vec::new();
                    message(&mut rng, &mut part);
                    part.truncate(rng.below(part.len()));
                    stream.extend_from_slice(&part);
                } else {
                    stream.extend_from_slice(&rng.pick(BROKEN)[..1]);
                }
            }
            for r in reads(&mut rng, &stream) {
                let _ = writeln!(out, "D {}", hex(&r));
                if rng.chance(3) {
                    let _ = writeln!(out, "S {} {}", hex(&name(&mut rng)), hex(&name(&mut rng)));
                }
            }
            if c + 1 < connections {
                out.push_str("R\n");
            }
        }
        out.push_str("end\n");
    }
    out
}

// ------------------------------------------------------------------ runner

/// `show()` in the oracle: hex, or length and FNV-1a 64 above 200 bytes.
fn show(b: &[u8]) -> String {
    if b.len() <= 200 {
        return hex(b);
    }
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &c in b {
        h ^= u64::from(c);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("#{}:{h:016x}", b.len())
}

struct Case {
    name: String,
    script: Vec<String>,
}

fn parse_cases(text: &str) -> Vec<Case> {
    let mut cases = Vec::new();
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("case ") {
            cases.push(Case {
                name: name.to_string(),
                script: Vec::new(),
            });
        } else if line != "end" && !line.is_empty() && !line.starts_with('#') {
            cases.last_mut().unwrap().script.push(line.to_string());
        }
    }
    cases
}

/// What the port does with one case, in the oracle's output format.
fn run(case: &Case) -> Vec<String> {
    let mut out = vec![format!("case {}", case.name)];
    let mut parser = RrupParser::new();
    let deliver = |parser: &mut RrupParser, bytes: &[u8], out: &mut Vec<String>| {
        for response in parser.feed(bytes) {
            out.push(match notification(&response) {
                Notification::Changed(c) => match c.kind() {
                    ChangeKind::Add => format!(
                        "change ADD {} {}",
                        show(c.story_id().as_bytes()),
                        show(c.data().as_bytes())
                    ),
                    ChangeKind::Remove => {
                        format!("change REMOVE {}", show(c.story_id().as_bytes()))
                    }
                },
                Notification::Ignored => "ignored".to_string(),
                Notification::Malformed => "malformed".to_string(),
            });
        }
    };
    for line in &case.script {
        let f: Vec<&str> = line.split(' ').collect();
        match f[0] {
            "S" => {
                let rundown = qtcompat::utf8::from_utf8(&unhex(f[1]));
                let profile = qtcompat::utf8::from_utf8(&unhex(f[2]));
                let sent = encode_message(&subscribe_message(&rundown, &profile));
                out.push(format!("sent {}", show(&sent)));
            }
            "D" => deliver(&mut parser, &unhex(f[1]), &mut out),
            "B" => {
                let total: usize = f[1].parse().unwrap();
                let chunk: usize = f[2].parse().unwrap();
                let pattern = unhex(f[3]);
                let all: Vec<u8> = pattern.iter().copied().cycle().take(total).collect();
                for piece in all.chunks(chunk) {
                    deliver(&mut parser, piece, &mut out);
                }
            }
            "R" => {
                let pending = parser.holds_partial();
                out.push(format!(
                    "reconnect {}",
                    if pending { "pending" } else { "clean" }
                ));
                parser.clear();
            }
            other => panic!("unknown script line {other}"),
        }
    }
    out
}

/// Splits oracle output into its cases.
fn split_output(text: &str) -> Vec<Vec<String>> {
    let mut cases: Vec<Vec<String>> = Vec::new();
    for line in text.lines() {
        if line.starts_with("case ") {
            cases.push(Vec::new());
        }
        cases
            .last_mut()
            .expect("output starts with a case")
            .push(line.to_string());
    }
    cases
}

/// Whether the rest of a case after a clean reconnect starts with a byte
/// order mark, which the port drops and the original keeps (DIFFERENCES.md).
fn bom_after(case: &Case, reconnect: usize) -> bool {
    let mut seen = 0;
    let mut next = Vec::new();
    for line in &case.script {
        if line == "R" {
            seen += 1;
            continue;
        }
        if seen == reconnect && line.starts_with("D ") {
            next.extend(unhex(&line[2..]));
            if next.len() >= 3 {
                break;
            }
        }
    }
    next.starts_with(b"\xef\xbb\xbf")
}

/// Compares the port with the oracle's output case by case; returns the
/// number of lines compared.
fn compare(cases: &[Case], oracle: &str) -> usize {
    let expected = split_output(oracle);
    assert_eq!(
        expected.len(),
        cases.len(),
        "oracle ran a different number of cases"
    );
    let mut compared = 0;
    for (case, want) in cases.iter().zip(&expected) {
        let got = run(case);
        let mut reconnects = 0;
        for (i, w) in want.iter().enumerate() {
            let g = got.get(i).map(String::as_str);
            assert_eq!(
                g,
                Some(w.as_str()),
                "case {} differs at line {i}\nscript:\n{}\noriginal:\n{}\nport:\n{}",
                case.name,
                case.script.join("\n"),
                want.join("\n"),
                got.join("\n"),
            );
            compared += 1;
            if w.starts_with("reconnect ") {
                reconnects += 1;
                // Deliberate: the port drops what the lost connection left
                // half done, and decodes the new connection from its start.
                if w == "reconnect pending" || bom_after(case, reconnects) {
                    break;
                }
            }
            if i + 1 == want.len() {
                assert_eq!(got.len(), want.len(), "case {}: port says more", case.name);
            }
        }
    }
    compared
}

fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

#[test]
fn committed_cases_match_the_original() {
    let generated = generate(COMMITTED_SEED, COMMITTED_CASES);
    if std::env::var_os("RRUP_DIFFERENTIAL_WRITE").is_some() {
        std::fs::write(data("differential.cases"), &generated).unwrap();
    }
    let committed = std::fs::read_to_string(data("differential.cases")).unwrap();
    assert!(
        committed == generated,
        "differential.cases is not what the generator writes: run with RRUP_DIFFERENTIAL_WRITE=1, \
         then oracle/repository/build.sh"
    );
    let golden = std::fs::read_to_string(data("differential.golden")).unwrap();
    let cases = parse_cases(&committed);
    let compared = compare(&cases, &golden);
    assert!(compared > 5_000, "only {compared} lines compared");
}

/// Fresh random cases against the built oracle; skipped unless `RRUP_ORACLE`
/// names it.
#[test]
fn fresh_cases_match_the_original() {
    let Some(oracle) = std::env::var_os("RRUP_ORACLE") else {
        eprintln!("RRUP_ORACLE not set; skipped");
        return;
    };
    if !std::path::Path::new(&oracle).exists() {
        eprintln!("RRUP_ORACLE {oracle:?} was not built; skipped");
        return;
    }
    let seed = std::env::var("RRUP_SEED")
        .ok()
        .map(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16).unwrap())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos() as u64
        });
    let count = std::env::var("RRUP_CASES")
        .ok()
        .map(|s| s.parse().unwrap())
        .unwrap_or(2_000);
    eprintln!("RRUP_SEED={seed:x} RRUP_CASES={count}");
    let text = generate(seed, count);
    let path = std::env::temp_dir().join(format!("rrup-differential-{seed:x}.cases"));
    std::fs::write(&path, &text).unwrap();
    let output = std::process::Command::new(oracle)
        .arg(&path)
        .env("QT_LOGGING_RULES", "*.debug=false")
        .output()
        .unwrap();
    assert!(output.status.success(), "oracle failed: {output:?}");
    compare(
        &parse_cases(&text),
        &String::from_utf8(output.stdout).unwrap(),
    );
    std::fs::remove_file(path).ok();
}
