//! Shared by the golden tests: the case-file escapes and the way the oracle prints.
#![allow(dead_code)]

use std::path::Path;

pub fn golden_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

/// A file under tests/golden, or its `.gz` (the random cases, item 176).
fn read_golden_file(name: &str) -> String {
    let plain = golden_dir().join(name);
    if plain.exists() {
        return std::fs::read_to_string(plain).unwrap();
    }
    let gz = golden_dir().join(format!("{name}.gz"));
    let file = std::fs::File::open(&gz).unwrap_or_else(|e| panic!("{}: {e}", gz.display()));
    let mut text = String::new();
    std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(file), &mut text).unwrap();
    text
}

/// Case lines, skipping blanks and comments.
pub fn cases(mode: &str) -> Vec<String> {
    read_golden_file(&format!("{mode}.cases"))
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

pub fn golden(mode: &str) -> String {
    read_golden_file(&format!("{mode}.golden"))
}

/// The oracle's `show`: every byte that could hide made visible.
pub fn show(bytes: &[u8]) -> String {
    let mut shown = String::new();
    for &c in bytes {
        match c {
            b'\\' => shown.push_str("\\\\"),
            b'\r' => shown.push_str("\\r"),
            b'\n' => shown.push_str("\\n"),
            b'\t' => shown.push_str("\\t"),
            c if !(0x20..0x7f).contains(&c) => shown.push_str(&format!("\\x{c:02x}")),
            c => shown.push(c as char),
        }
    }
    shown
}

pub fn shows(text: &str) -> String {
    show(text.as_bytes())
}

/// The oracle's `unescape`: \r \n \t \\ and \xNN.
pub fn unescape(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            match bytes[i + 1] {
                b'r' => {
                    out.push(b'\r');
                    i += 2;
                    continue;
                }
                b'n' => {
                    out.push(b'\n');
                    i += 2;
                    continue;
                }
                b't' => {
                    out.push(b'\t');
                    i += 2;
                    continue;
                }
                b'\\' => {
                    out.push(b'\\');
                    i += 2;
                    continue;
                }
                b'x' if i + 3 < bytes.len() => {
                    let hex = std::str::from_utf8(&bytes[i + 2..i + 4]).unwrap();
                    out.push(u8::from_str_radix(hex, 16).unwrap_or(0));
                    i += 4;
                    continue;
                }
                _ => {}
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

/// A golden line with the entries of its `"files": [...]` listing sorted.
/// The original lists a template pack in filesystem order, which differs
/// between machines (sub/b.css before a.html on GitHub's runners), and the
/// port sorts it: difference ops/template-installer-listings. Everything
/// but the entries' order still has to match.
fn sorted_files(line: &str) -> String {
    const OPEN: &str = "\"files\": [\\n        {";
    const CLOSE: &str = "}\\n    ]";
    const BETWEEN: &str = "},\\n        {";
    let Some(start) = line.find(OPEN).map(|i| i + OPEN.len()) else {
        return line.to_string();
    };
    let Some(end) = line[start..].find(CLOSE).map(|i| start + i) else {
        return line.to_string();
    };
    let mut entries: Vec<&str> = line[start..end].split(BETWEEN).collect();
    entries.sort_unstable();
    format!(
        "{}{}{}",
        &line[..start],
        entries.join(BETWEEN),
        &line[end..]
    )
}

/// Compare line by line. A failure names every case that differs (up to
/// twenty), so one run of the random cases shows all of them.
pub fn assert_golden(mode: &str, actual: &str) {
    let expected = golden(mode);
    let mut case = String::new();
    let mut differ = Vec::new();
    let mut last_case = String::new();
    for (n, (want, got)) in expected.lines().zip(actual.lines()).enumerate() {
        if want.starts_with("case ") {
            case = want.to_string();
        }
        if got != want && sorted_files(got) != sorted_files(want) && case != last_case {
            last_case = case.clone();
            let cut = |s: &str| s.chars().take(400).collect::<String>();
            differ.push(format!(
                "line {}, in {}\n    original {}\n    port     {}",
                n + 1,
                cut(&case),
                cut(want),
                cut(got)
            ));
        }
    }
    assert!(
        differ.is_empty(),
        "{mode}.golden: {} case(s) differ:\n{}",
        differ.len(),
        differ
            .iter()
            .take(20)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert_eq!(
        actual.lines().count(),
        expected.lines().count(),
        "{mode}.golden has a different number of lines"
    );
}
