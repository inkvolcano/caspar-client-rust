//! Shared by the golden tests: the case-file escapes and the way the oracle prints.
#![allow(dead_code)]

pub mod installer;

use std::path::Path;

pub fn golden_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

/// Case lines, skipping blanks and comments.
pub fn cases(mode: &str) -> Vec<String> {
    let text = std::fs::read_to_string(golden_dir().join(format!("{mode}.cases"))).unwrap();
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

pub fn golden(mode: &str) -> String {
    std::fs::read_to_string(golden_dir().join(format!("{mode}.golden"))).unwrap()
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

/// Compare line by line so a failure names the first case that differs.
pub fn assert_golden(mode: &str, actual: &str) {
    let expected = golden(mode);
    let mut case = String::new();
    for (n, (want, got)) in expected.lines().zip(actual.lines()).enumerate() {
        if want.starts_with("case ") {
            case = want.to_string();
        }
        assert_eq!(got, want, "{mode}.golden line {} differs, in {case}", n + 1);
    }
    assert_eq!(
        actual.lines().count(),
        expected.lines().count(),
        "{mode}.golden has a different number of lines"
    );
}
