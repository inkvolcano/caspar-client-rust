//! Compared against the original. `tests/golden/push.golden` is written by
//! `oracle/push/build.sh`, which compiles the C++ PushWindow.cpp and
//! AssignmentsDialog.cpp against Qt 6 and runs them over `push.cases`. This test
//! runs the same cases through the port and expects the same text.

use caspar_common::git_blob_sha::git_blob_sha_of as git_blob_sha;
use caspar_common::qt_json;
use caspar_push::job::{human_bytes, is_protected};
use caspar_push::target::PushTarget;

fn show(text: &str) -> String {
    let mut shown = String::from("[");
    for c in text.chars() {
        match c {
            '\\' => shown.push_str("\\\\"),
            '\r' => shown.push_str("\\r"),
            '\n' => shown.push_str("\\n"),
            '\t' => shown.push_str("\\t"),
            c => shown.push(c),
        }
    }
    shown.push(']');
    shown
}

fn unescape_bytes(text: &str) -> Vec<u8> {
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
                    out.push(u8::from_str_radix(&text[i + 2..i + 4], 16).unwrap_or(0));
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

fn unescape(text: &str) -> String {
    String::from_utf8_lossy(&unescape_bytes(text)).into_owned()
}

/// `QString::section('|', 2)`: everything after the second bar.
fn after_second_bar(line: &str) -> &str {
    line.splitn(3, '|').nth(2).unwrap_or("")
}

#[test]
fn the_port_says_what_the_original_says() {
    let cases = include_str!("golden/push.cases");
    let golden = include_str!("golden/push.golden");

    let mut out = String::new();
    let mut say = |line: &str, field: &str, value: &str| {
        out.push_str(&format!("{line} :: {field} => {}\n", show(value)));
    };

    for line in cases.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let a: Vec<&str> = line.split('|').collect();
        match a[0] {
            "target" => {
                let mut t = PushTarget {
                    name: a.get(2).unwrap_or(&"").to_string(),
                    token: "tok".into(),
                    ..Default::default()
                };
                t.read_address(&unescape(a[1]));
                say(line, "relay", if t.relay { "1" } else { "0" });
                say(line, "github", if t.github { "1" } else { "0" });
                say(line, "host", &t.host);
                say(line, "port", &t.port.to_string());
                say(line, "ownerRepo", &t.owner_repo);
                say(line, "branch", &t.branch);
                say(line, "api", &t.api);
                say(line, "base", &t.base());
                say(line, "label", &t.label());
                say(line, "info", &t.info_url());
                say(line, "canRemove", if t.can_remove() { "1" } else { "0" });
                let headers: Vec<String> = t
                    .auth_headers()
                    .iter()
                    .map(|(n, v)| format!("{n}: {v}"))
                    .collect();
                say(line, "headers", &headers.join("; "));
            }
            "urls" => {
                let t = PushTarget::from_address(&unescape(a[1]));
                let (pack, path) = (unescape(a[2]), unescape(a[3]));
                say(line, "manifest", &t.manifest_url(&pack));
                say(line, "upload", &t.upload_url(&pack, &path));
                say(line, "remove", &t.remove_url(&pack, &path));
            }
            "bytes" => say(line, "human", &human_bytes(a[1].parse().unwrap())),
            "protected" => say(
                line,
                "protected",
                if is_protected(&unescape(a[1])) {
                    "1"
                } else {
                    "0"
                },
            ),
            "blob" => say(line, "sha", &git_blob_sha(&unescape_bytes(a[1]))),
            "json" => {
                let value = qt_json::document(&unescape_bytes(after_second_bar(line))).unwrap();
                let text = if a[1] == "indented" {
                    qt_json::to_indented(&value)
                } else {
                    qt_json::to_compact(&value)
                };
                say(line, a[1], &text);
            }
            "ini" => {
                // As the oracle does it: a QSettings INI file, written and read back.
                let dir =
                    std::env::temp_dir().join(format!("caspar-push-golden-{}", std::process::id()));
                std::fs::create_dir_all(&dir).unwrap();
                let path = dir.join("case.ini");
                let _ = std::fs::remove_file(&path);
                {
                    let mut settings = caspar_settings::Settings::ini(&path).unwrap();
                    settings.set_value("source", unescape(a[1]));
                    settings.set_value("targets", unescape_bytes(after_second_bar(line)));
                }
                let written = std::fs::read(&path).unwrap();
                let _ = std::fs::remove_dir_all(&dir);
                // Qt ends an INI file's lines with \r\n on Windows; the golden
                // file is from Linux.
                let written = String::from_utf8_lossy(&written).replace("\r\n", "\n");
                say(line, "file", &written);
            }
            other => panic!("unknown case kind {other}"),
        }
    }

    for (number, (mine, theirs)) in out.lines().zip(golden.lines()).enumerate() {
        assert_eq!(mine, theirs, "golden line {}", number + 1);
    }
    assert_eq!(
        out.lines().count(),
        golden.lines().count(),
        "as many lines as the original"
    );
}
