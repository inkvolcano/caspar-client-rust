//! Reverse compatibility (work item 90): the C++ client reads the rundown XML
//! the Rust client writes.
//!
//! The Rust client writes rundown XML in three ways: File > Save (and rundown
//! versions), Copy (the clipboard, and a preset's value, which is what Copy
//! put on the clipboard), and undo snapshots. `rust_writes()` builds every one
//! of them for:
//!
//! - every rundown in `tests/golden/rundown.cases`, read and written again by
//!   the Rust client (what happens when a venue opens a C++ rundown in the
//!   Rust client and saves it), and
//! - new rows of every item type made the way the Rust client makes them from
//!   the library (`item_factory`), on their own and inside groups.
//!
//! `oracle/reverse/build.sh` has the C++ client read each document with its
//! own readProperties and write it again the same way; that is kept in
//! `tests/reverse/cpp-rereads.docs`. The C++ client reads the Rust output
//! correctly when it writes back exactly what it read, so the test is that
//! the two are the same, byte for byte.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use caspar_commands::item_factory::{self, FactorySettings, LibraryItem};
use caspar_commands::item_types;
use caspar_commands::rundown_xml::{self, ItemData};
use caspar_common::rundown_timing::hard_out_in;

fn dir(sub: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(sub)
}

fn esc(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

/// The unescaped documents of a `.cases` file (see commands_oracle.cpp).
fn documents(text: &str) -> Vec<(String, String)> {
    fn unescape(text: &str) -> String {
        let b = text.as_bytes();
        let mut bytes = Vec::new();
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'\\' && i + 1 < b.len() {
                let simple = match b[i + 1] {
                    b'r' => Some(b'\r'),
                    b'n' => Some(b'\n'),
                    b't' => Some(b'\t'),
                    b'\\' => Some(b'\\'),
                    _ => None,
                };
                if let Some(s) = simple {
                    bytes.push(s);
                    i += 2;
                    continue;
                }
                if b[i + 1] == b'x' && i + 3 < b.len() {
                    let hex = std::str::from_utf8(&b[i + 2..i + 4]).unwrap_or("");
                    bytes.push(u8::from_str_radix(hex, 16).unwrap_or(0));
                    i += 4;
                    continue;
                }
            }
            bytes.push(b[i]);
            i += 1;
        }
        String::from_utf8_lossy(&bytes).into_owned()
    }

    let mut docs: Vec<(String, String, bool, bool)> = Vec::new();
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    for line in lines {
        if let Some(name) = line.strip_prefix("=== ") {
            let (name, escaped) = match name.strip_suffix(" escaped") {
                Some(n) => (n, true),
                None => (name, false),
            };
            docs.push((name.to_string(), String::new(), false, escaped));
            continue;
        }
        let Some(doc) = docs.last_mut() else { continue };
        if doc.2 {
            doc.1.push('\n');
        }
        doc.1.push_str(line);
        doc.2 = true;
    }
    docs.into_iter()
        .map(|(n, t, _, e)| (n, if e { unescape(&t) } else { t }))
        .collect()
}

fn push(out: &mut String, kind: &str, name: &str, text: &str) {
    let _ = writeln!(out, "=== {kind}:{name} escaped\n{}", esc(text));
}

/// Writes a rundown the three ways the Rust client does.
fn all_three(out: &mut String, name: &str, items: &[ItemData], allow_remote: bool, hard_out: &str) {
    let saved = rundown_xml::serialise_rundown(items, allow_remote, hard_out);
    push(out, "saved", name, &String::from_utf8(saved).unwrap());
    push(out, "copy", name, &rundown_xml::copy_items(items));
    push(out, "snapshot", name, &rundown_xml::serialize_tree(items));
}

fn new_row(item_type: &str, n: usize, freeze: bool) -> Option<ItemData> {
    let label = format!("{item_type} <{n}> & 'Bühne' \"x\"");
    item_factory::create(
        &LibraryItem {
            item_type: item_type.to_string(),
            device_name: "Main 'A'".to_string(),
            label: label.clone(),
            name: format!("folder/{label}"),
            timecode: "00:01:02:03".to_string(),
        },
        FactorySettings {
            use_freeze_on_load: freeze,
        },
    )
}

/// Everything the Rust client writes for the oracle to read back.
fn rust_writes() -> String {
    let mut out = String::new();

    let cases = std::fs::read_to_string(dir("golden").join("rundown.cases")).unwrap();
    for (name, text) in documents(&cases) {
        let read = rundown_xml::read_items(&text);
        if read.error.is_some() {
            // Not a rundown the Rust client opens: nothing gets written.
            continue;
        }
        all_three(
            &mut out,
            &format!("case-{name}"),
            &read.items,
            read.allow_remote_triggering.unwrap_or(false),
            &hard_out_in(&text),
        );
    }

    // New rows of every type, as dropped from the library.
    let rows: Vec<ItemData> = item_types::ALL
        .iter()
        .enumerate()
        .filter_map(|(n, t)| new_row(t, n, n % 2 == 0))
        .collect();
    all_three(&mut out, "new-rows", &rows, false, "");
    all_three(&mut out, "new-rows-remote", &rows, true, "");

    // The same rows in groups, a group in a group, open and closed.
    let mut inner = ItemData::new("GROUP").unwrap();
    inner.label = "Inner & <group>".into();
    inner.expanded = false;
    inner.children = rows.iter().take(3).cloned().collect();
    let mut outer = ItemData::new("GROUP").unwrap();
    outer.label = "Opener".into();
    outer.expanded = true;
    outer.children = rows.iter().skip(3).take(5).cloned().collect();
    outer.children.push(inner);
    let mut empty = ItemData::new("GROUP").unwrap();
    empty.label = String::new();
    let grouped = vec![outer, empty, rows[0].clone()];
    all_three(&mut out, "groups", &grouped, true, "");

    out
}

#[test]
#[ignore = "run by oracle/reverse/build.sh"]
fn write_what_the_rust_client_writes() {
    let path = std::env::var("REVERSE_RUNDOWNS").expect("REVERSE_RUNDOWNS");
    std::fs::write(path, rust_writes()).unwrap();
}

#[test]
fn the_cpp_client_reads_and_writes_back_every_rundown_the_rust_client_writes() {
    let ours = rust_writes();
    let theirs = std::fs::read_to_string(dir("reverse").join("cpp-rereads.docs"))
        .expect("tests/reverse/cpp-rereads.docs (run oracle/reverse/build.sh)");
    let ours_docs = documents(&ours);
    let theirs_docs = documents(&theirs);
    assert!(ours_docs.len() > 50, "only {} documents", ours_docs.len());
    for ((on, ot), (tn, tt)) in ours_docs.iter().zip(&theirs_docs) {
        assert_eq!(on, tn, "document order");
        assert_eq!(ot, tt, "{on}: the C++ client wrote back something else");
    }
    assert_eq!(ours_docs.len(), theirs_docs.len());
    assert_eq!(ours, theirs);
}
