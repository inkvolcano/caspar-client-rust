//! `src/Tests/AutoSaveTest.cpp`, the QtTest class: auto-save's naming rules
//! and the file-reading half of `RundownWidget::autoSaveOriginalPath`.
//!
//! `tools/test-autosave.cpp` covers the same rules in more depth and is
//! ported in `src/auto_save_naming.rs`; this file keeps the QtTest class's own
//! test functions, one `#[test]` per slot, so every check of the class has a
//! Rust counterpart under its own name.

use caspar_common::auto_save_naming::{original_path_from_line, stem_for};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

/// `QDir::cleanPath` for the absolute, forward-slash paths this test builds.
fn clean_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    format!("/{}", parts.join("/"))
}

/// The file-reading half of `RundownWidget::autoSaveOriginalPath`:
/// `QFile::readLine(4096)` (at most 4095 bytes, up to and including the first
/// newline) handed to `AutoSaveNaming::originalPathFromLine`. A file that
/// cannot be opened, like a line that is not a marker, is Qt's null string,
/// which compares equal to "" as a QString does.
fn first_line_original(path: &Path) -> String {
    let Ok(file) = std::fs::File::open(path) else {
        return String::new();
    };
    let mut first_line = Vec::new();
    let _ = BufReader::new(file)
        .take(4095)
        .read_until(b'\n', &mut first_line);
    original_path_from_line(&first_line).unwrap_or_default()
}

/// Writes a file shaped like a real recovery copy: the marker line the writer
/// puts in front, then the rundown. Empty when the file could not be written.
fn write_auto_save_file(path: &Path, original_path: &str) -> String {
    let mut payload = b"<!-- casparcg-client autosave of: ".to_vec();
    payload.extend_from_slice(&qtcompat::percent::to_percent_encoding(
        original_path.as_bytes(),
    ));
    payload.extend_from_slice(b" -->\n");
    payload.extend_from_slice(b"<?xml version=\"1.0\"?><items></items>");
    match std::fs::write(path, payload) {
        Ok(()) => path.to_string_lossy().into_owned(),
        Err(_) => String::new(),
    }
}

/// `QDir::tempPath() + "/casparcg-autosave-test"`, one per test so parallel
/// tests do not remove each other's folder.
fn directory(test: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join("casparcg-autosave-test")
        .join(format!("{test}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn an_unsaved_rundown_gets_a_name_of_its_own() {
    assert_eq!(stem_for(""), "Untitled");
    // The widget maps its own "no file yet" value onto an empty string before
    // calling this; the naming rule itself only ever sees the empty case.
    // (QString() and "" are the same &str here.)
    assert_eq!(stem_for(<&str>::default()), "Untitled");
}

#[test]
fn an_ordinary_path_keeps_its_name() {
    assert_eq!(stem_for("C:/shows/Tonight.xml"), "Tonight");
    assert_eq!(stem_for("/home/op/late show.xml"), "late show");
    assert_eq!(stem_for("C:/shows/Show-2_final.xml"), "Show-2_final");
}

#[test]
fn a_stem_can_never_leave_the_recovery_folder() {
    // Whatever a rundown was opened from ends up here, so the answer has to be
    // unusable as a path: no separators, no dots, no drive letter, no colon.
    let nasty = [
        "../../evil.xml",
        "C:/Windows/System32/evil.xml",
        "..\\..\\evil.xml",
        "/etc/passwd",
        "....//....//x.xml",
        "con.xml",
        "a:b:c.xml",
    ];

    for path in nasty {
        let stem = stem_for(path);

        assert!(!stem.contains('/'), "'{path}' -> '{stem}' kept a slash");
        assert!(
            !stem.contains('\\'),
            "'{path}' -> '{stem}' kept a backslash"
        );
        assert!(!stem.contains(':'), "'{path}' -> '{stem}' kept a colon");
        assert!(!stem.contains('.'), "'{path}' -> '{stem}' kept a dot");
        assert!(!stem.is_empty(), "'{path}' produced an empty stem");

        // The proof that matters: joining it to a directory stays inside it.
        let joined = clean_path(&format!("/recovery/{stem}.xml"));
        assert!(
            joined.starts_with("/recovery/"),
            "'{path}' escaped to '{joined}'"
        );
    }
}

#[test]
fn a_stem_of_nothing_but_punctuation_still_gets_a_name() {
    // completeBaseName() of "..." is empty, and an empty filename would make
    // the write fail rather than land somewhere odd. It gets a name instead.
    assert!(!stem_for("C:/shows/....xml").is_empty());
    assert!(!stem_for("///").is_empty());
}

#[test]
fn the_original_path_survives_the_marker() {
    let directory = directory("survives");

    // A path with the things that would break a naive marker: spaces, a
    // non-ASCII character, and the "-->" the comment ends with.
    let original = "C:/shows/late \u{e9}dition/Tonight.xml";
    let path = write_auto_save_file(&directory.join("Tonight.xml"), original);
    assert!(!path.is_empty());

    assert_eq!(first_line_original(Path::new(&path)), original);

    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_rundown_that_never_had_a_file_reports_no_original() {
    let directory = directory("never");

    let path = write_auto_save_file(&directory.join("Untitled.xml"), "");
    assert!(!path.is_empty());

    // Empty, not garbage: the restore prompt uses this to decide whether to
    // name a file or say the rundown was never saved.
    assert_eq!(first_line_original(Path::new(&path)), "");

    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_file_without_the_marker_is_not_mistaken_for_one() {
    let directory = directory("plain");

    let path = directory.join("Plain.xml");
    assert!(std::fs::write(&path, b"<?xml version=\"1.0\"?><items></items>").is_ok());

    assert_eq!(first_line_original(&path), String::new());

    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn a_missing_file_is_not_a_crash() {
    assert_eq!(
        first_line_original(&std::env::temp_dir().join("no-such-autosave.xml")),
        String::new()
    );
}
