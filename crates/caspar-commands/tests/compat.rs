//! Rundown file compatibility: every file in `tests/compat` was written by
//! the original client's own code (`oracle/rundown/build.sh`), with every
//! property of every item type set. Each must open and save again to the same
//! bytes here, as it does in the original.
//!
//! `MANIFEST` lists the files, one per line, tab-separated:
//!
//! * `rundown <file>`: File > Open, then File > Save, gives the file back.
//! * `preset <file> <dropped>`: File > Import Preset gives the preset that
//!   File > Export Preset wrote; reading it and copying the rows gives it
//!   back; dropping it on an empty rundown and copying the rows gives
//!   `<dropped>` (clone links are not kept).
//! * `autosave <file> <stem>`: the recovery copy names its rundown in the
//!   marker line (whose stem is `<stem>`), and restoring and saving gives the
//!   rundown inside it back, which writing a recovery copy of it gives the
//!   file back.
//! * `edited <file> <saved>`: a file edited by hand or written by an older
//!   version; opening and saving it gives `<saved>`. When the original
//!   reports the file as unreadable, `<saved>` starts with an
//!   `<!-- error: ... -->` line and holds what the tab has after the failure.

use std::collections::HashSet;
use std::path::PathBuf;

use caspar_commands::rundown_file::{self, OpenedRundown};
use caspar_commands::rundown_xml;
use caspar_common::auto_save_naming;

fn compat_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/compat")
}

fn read(relative: &str) -> Vec<u8> {
    std::fs::read(compat_dir().join(relative)).unwrap_or_else(|e| panic!("{relative}: {e}"))
}

/// The oracle runs the original on Linux, where `QFileInfo` takes only `/` as
/// a separator. On Windows it also takes `\\` and a drive prefix, so a
/// recovery copy of a rundown saved at a Windows path is named after the file
/// alone there, as the C++ client on Windows names it.
const WINDOWS_STEMS: &[(&str, &str)] = &[("autosave/copy-2.xml", "Late show 100_")];

/// The stem the original gives `file`'s recovery copy on this platform.
fn expected_stem<'a>(file: &str, oracle: &'a str) -> &'a str {
    if cfg!(windows) {
        if let Some((_, stem)) = WINDOWS_STEMS.iter().find(|(f, _)| *f == file) {
            return stem;
        }
    }
    oracle
}

fn manifest() -> Vec<Vec<String>> {
    String::from_utf8(read("MANIFEST"))
        .unwrap()
        .lines()
        .map(|line| line.split('\t').map(str::to_string).collect())
        .collect()
}

/// The first line that differs, so a failure says where.
fn first_difference(expected: &[u8], actual: &[u8]) -> String {
    let expected = String::from_utf8_lossy(expected);
    let actual = String::from_utf8_lossy(actual);
    for (n, (e, a)) in expected.split('\n').zip(actual.split('\n')).enumerate() {
        if e != a {
            return format!("line {}:\n  original: {e:?}\n  port:     {a:?}", n + 1);
        }
    }
    format!(
        "lengths differ: original {} lines, port {}",
        expected.split('\n').count(),
        actual.split('\n').count()
    )
}

fn check(what: &str, expected: &[u8], actual: &[u8], failures: &mut Vec<String>) {
    if expected != actual {
        failures.push(format!("{what}: {}", first_difference(expected, actual)));
    }
}

/// What the oracle writes for an opened file: the save, after an error line
/// when the original refused it.
fn saved_with_error(opened: &OpenedRundown) -> Vec<u8> {
    let mut bytes = Vec::new();
    if let Some(error) = &opened.read.error {
        bytes.extend_from_slice(format!("<!-- error: {error} -->\n").as_bytes());
    }
    bytes.extend_from_slice(&opened.save());
    bytes
}

#[test]
fn every_file_in_the_corpus_round_trips_as_in_the_original() {
    let mut failures = Vec::new();
    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    for entry in manifest() {
        let kind = entry[0].as_str();
        let file = entry[1].as_str();
        *counts.entry(kind.to_string()).or_default() += 1;
        let bytes = read(file);
        match kind {
            "rundown" => {
                let opened = rundown_file::open_rundown(&bytes);
                if let Some(error) = &opened.read.error {
                    failures.push(format!("{file}: does not open: {error}"));
                }
                check(file, &bytes, &opened.save(), &mut failures);
            }
            "preset" => {
                let text = rundown_file::import_preset(&bytes).expect("not empty");
                check(
                    &format!("{file} (import)"),
                    &bytes,
                    text.as_bytes(),
                    &mut failures,
                );
                check(
                    &format!("{file} (export)"),
                    &bytes,
                    &rundown_file::export_preset(&text),
                    &mut failures,
                );
                let items = rundown_xml::read_items(&text);
                assert_eq!(items.error, None, "{file}");
                check(
                    &format!("{file} (copied again)"),
                    &bytes,
                    rundown_xml::copy_items(&items.items).as_bytes(),
                    &mut failures,
                );
                let dropped = rundown_file::paste(&text, false, &mut HashSet::new());
                check(
                    &format!("{file} (dropped)"),
                    &read(&entry[2]),
                    rundown_xml::copy_items(&dropped.items).as_bytes(),
                    &mut failures,
                );
            }
            "autosave" => {
                let first_line = bytes.split(|&b| b == b'\n').next().unwrap();
                let original = auto_save_naming::original_path_from_line(first_line)
                    .unwrap_or_else(|| panic!("{file}: no marker"));
                assert_eq!(
                    auto_save_naming::stem_for(&original),
                    expected_stem(file, &entry[2]),
                    "{file}"
                );

                let inside = rundown_file::auto_save_rundown(&bytes).expect("marker line");
                check(
                    &format!("{file} (written)"),
                    &bytes,
                    &rundown_file::auto_save_payload(&original, inside),
                    &mut failures,
                );
                let restored = rundown_file::open_auto_save(&bytes).unwrap();
                assert_eq!(restored.read.error, None, "{file}");
                check(
                    &format!("{file} (restored)"),
                    inside,
                    &restored.save(),
                    &mut failures,
                );
            }
            "edited" => {
                let opened = rundown_file::open_rundown(&bytes);
                check(
                    file,
                    &read(&entry[2]),
                    &saved_with_error(&opened),
                    &mut failures,
                );
            }
            other => panic!("MANIFEST: unknown kind {other}"),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of the corpus differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
    // The corpus is all there (a MANIFEST cut short would pass vacuously).
    assert!(counts["rundown"] >= 48, "{counts:?}");
    assert!(
        counts["preset"] >= 4 && counts["autosave"] >= 3 && counts["edited"] >= 10,
        "{counts:?}"
    );
}

/// Every item type has a file of its own, and in it every property the
/// coverage report lists.
#[test]
fn every_item_type_has_its_own_file() {
    let coverage = String::from_utf8(read("coverage.txt")).unwrap();
    let types: Vec<&str> = coverage
        .lines()
        .filter_map(|l| l.strip_prefix("== "))
        .collect();
    assert_eq!(
        types.len(),
        caspar_commands::item_types::ALL.len(),
        "45 commands and GROUP"
    );
    for item_type in types {
        let file = format!("rundowns/types/{item_type}.xml");
        let opened = rundown_file::open_rundown(&read(&file));
        assert!(
            opened.read.items.iter().all(|i| i.item_type == item_type),
            "{file}"
        );
        assert!(opened.read.items.len() >= 2, "{file}: variants A and B");
    }
}
