//! The Library's text handling against `oracle/library/library_oracle.cpp`, which runs
//! the original's headers and verbatim copies of its widget expressions under
//! Qt 6. `library.golden` is that program's output; regenerate it with
//! `oracle/library/build.sh /path/to/casparcg-client`.
//!
//! Lines in `library.divergent` replace the golden line for the same case:
//! those are deliberate differences.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use caspar_common::media_listing::SortBy;
use caspar_panel_library::drag;
use caspar_panel_library::ograf::rules;
use caspar_panel_library::presets;
use caspar_panel_library::rows::{apply_sort, drop_frame_timecode, to_int, Row};
use caspar_panel_library::view_model::LibraryModel;
use qtcompat::string::contains_case_insensitive;

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn show(text: &str) -> String {
    let mut shown = String::from("[");
    for c in text.chars() {
        match c {
            '\\' => shown.push_str("\\\\"),
            '\r' => shown.push_str("\\r"),
            '\n' => shown.push_str("\\n"),
            '\t' => shown.push_str("\\t"),
            '|' => shown.push_str("\\p"),
            c if (c as u32) < 0x20 || c == '\u{feff}' || c == '\u{fffd}' => {
                shown.push_str(&format!("\\u{:04x}", c as u32))
            }
            c => shown.push(c),
        }
    }
    shown.push(']');
    shown
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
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
                b'p' => {
                    out.push(b'|');
                    i += 2;
                    continue;
                }
                b'\\' => {
                    out.push(b'\\');
                    i += 2;
                    continue;
                }
                b'x' if i + 3 < bytes.len() => {
                    let digits = std::str::from_utf8(&bytes[i + 2..i + 4]).unwrap();
                    out.push(u8::from_str_radix(digits, 16).unwrap());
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

fn yes(b: bool) -> String {
    if b { "yes" } else { "no" }.to_string()
}

fn row(cols: Vec<String>) -> Row {
    Row {
        cols,
        icon: "",
        tooltip: None,
    }
}

fn run(line: &str, dir: &std::path::Path) -> String {
    let a: Vec<&str> = line.split('|').collect();
    let s = |n: usize| unescape(a[n]);
    match a[0] {
        "itemName" => show(&rules::item_name_for(&s(1))),
        "displayName" => show(&rules::display_name_for(&s(1), &s(2))),
        "ignored" => yes(rules::is_ignored_directory(&s(1))),
        "manifest" => yes(rules::is_manifest_file_name(&s(1))),
        "enabled" => yes(rules::is_enabled_in(&s(1))),
        "dropFrame" => show(&drop_frame_timecode(&s(1))),
        "toInt" => to_int(&s(1)).to_string(),
        "contains" => yes(contains_case_insensitive(&s(1), &s(2))),
        "sort" => {
            let mut models: Vec<LibraryModel> = a[2..]
                .iter()
                .map(|r| {
                    let f: Vec<&str> = r.split(';').collect();
                    LibraryModel {
                        size: qtcompat::to_long_long(f[1]).unwrap_or(0),
                        timestamp: Some(f[2].to_string()),
                        ..LibraryModel::new(0, f[0], f[0], "", "MOVIE", 0, f[3])
                    }
                })
                .collect();
            apply_sort(&mut models, SortBy::from_key(&s(1)));
            models
                .iter()
                .map(|m| m.name.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        }
        "dragItems" => {
            let rows: Vec<Row> = a[2..]
                .chunks(7)
                .filter(|c| c.len() == 7)
                .map(|c| row(c.iter().map(|t| unescape(t)).collect()))
                .collect();
            let refs: Vec<&Row> = rows.iter().collect();
            show(&drag::library_items(&s(1), &refs).data)
        }
        "dragPreset" => show(&drag::preset_item(&row(vec![s(1), s(2), s(3)])).data),
        "dragData" => show(&drag::data_item(&row(vec![s(1), s(2), s(3)])).data),
        "import" => {
            let path = dir.join(s(1));
            fs::write(&path, unescape_bytes(a[2])).unwrap();
            match presets::read_preset_file(&path).unwrap() {
                None => "nothing stored".to_string(),
                Some((name, data)) => format!("{} {}", show(&name), hex(data.as_bytes())),
            }
        }
        "export" => {
            let path = dir.join("export.xml");
            presets::write_preset_file(&path, &s(1)).unwrap();
            hex(&fs::read(&path).unwrap())
        }
        other => panic!("unknown case {other}"),
    }
}

#[test]
fn the_library_matches_the_oracle() {
    let cases = fs::read_to_string(golden_dir().join("library.cases")).unwrap();
    let golden = fs::read_to_string(golden_dir().join("library.golden")).unwrap();
    let divergent = fs::read_to_string(golden_dir().join("library.divergent")).unwrap();

    let split = |line: &str| -> (String, String) {
        let (case, result) = line.split_once(" => ").unwrap();
        (case.to_string(), result.to_string())
    };

    let overrides: HashMap<String, String> = divergent
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(split)
        .collect();

    let wanted: Vec<(String, String)> = golden.lines().map(split).collect();
    let case_lines: Vec<&str> = cases
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    assert_eq!(
        case_lines.len(),
        wanted.len(),
        "library.golden is out of date; rerun oracle/library/build.sh"
    );

    let dir = std::env::temp_dir().join(format!("caspar-library-golden-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();

    let mut failures = Vec::new();
    for (line, (case, oracle)) in case_lines.iter().zip(&wanted) {
        assert_eq!(*line, case, "library.golden is out of date");
        let expected = overrides.get(case.as_str()).unwrap_or(oracle);
        let got = run(line, &dir);
        if &got != expected {
            failures.push(format!("{case}\n   wanted {expected}\n   got    {got}"));
        }
    }

    fs::remove_dir_all(&dir).ok();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

// difference: panel-library/drag-payloads-keep-n-names
#[test]
fn every_divergent_case_really_diverges() {
    let golden = fs::read_to_string(golden_dir().join("library.golden")).unwrap();
    let divergent = fs::read_to_string(golden_dir().join("library.divergent")).unwrap();
    for line in divergent
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let (case, _) = line.split_once(" => ").unwrap();
        let original = golden
            .lines()
            .find(|g| g.starts_with(&format!("{case} => ")))
            .unwrap_or_else(|| panic!("{case} is not in library.golden"));
        assert_ne!(original, line, "{case} no longer differs from the original");
    }
}
