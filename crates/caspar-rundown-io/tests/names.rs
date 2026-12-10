//! The names auto-save and the recent-rundowns list depend on, per operating
//! system, against the original (work item 221).
//!
//! `tests/names.txt` is run through the original's `Common/AutoSaveNaming.h`
//! and `QDir::homePath()` by `oracle/rundown_io/names_oracle.cpp`
//! (`oracle/rundown_io/build.sh`), into `tests/golden/names.txt`. Each case
//! there has a Unix and a Windows answer for the recovery copy's name; this
//! test checks the one of the system it runs on, so the Windows CI job holds
//! the port to the Windows column.
//!
//! - `stem`: [`auto_save_stem_for`], the recovery copy's file name. Names
//!   over 200 bytes are cut there on purpose (DIFFERENCES.md, "A rundown with
//!   a very long name gets a recovery copy"); the test checks the cut.
//! - `marker` / `line`: the copy's first line, and reading it back.
//! - `home` (Unix only): `QDir::homePath()` for `$HOME` values, which places
//!   the auto-save folder and the database whose `OpenRecent` table is the
//!   recent-rundowns list.

use caspar_common::auto_save_naming::{marker_line_for, original_path_from_line};
use caspar_rundown_io::auto_save_stem_for;

const GOLDEN: &str = include_str!("golden/names.txt");

/// The longest stem the port writes (`file.rs`, `STEM_MAX_BYTES`).
const STEM_MAX_BYTES: usize = 200;

/// The oracle's C escapes, back to bytes.
fn unescape(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c != b'\\' || i + 1 >= bytes.len() {
            out.push(c);
            i += 1;
            continue;
        }
        let e = bytes[i + 1];
        i += 2;
        match e {
            b'n' => out.push(b'\n'),
            b't' => out.push(b'\t'),
            b'r' => out.push(b'\r'),
            b's' => out.push(b' '),
            b'x' if i + 2 <= bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i..i + 2]).unwrap();
                out.push(u8::from_str_radix(hex, 16).unwrap());
                i += 2;
            }
            other => out.push(other),
        }
    }
    out
}

fn text(escaped: &str) -> String {
    String::from_utf8(unescape(escaped)).expect("golden values are UTF-8")
}

/// `null`, or a quoted value.
fn optional(escaped: &str) -> Option<String> {
    if escaped == "null" {
        None
    } else {
        Some(text(
            escaped
                .strip_prefix('"')
                .unwrap()
                .strip_suffix('"')
                .unwrap(),
        ))
    }
}

struct Case<'a> {
    verb: &'a str,
    argument: &'a str,
    answers: Vec<(&'a str, &'a str)>,
}

impl Case<'_> {
    fn answer(&self, key: &str) -> &str {
        self.answers
            .iter()
            .find(|(k, _)| *k == key)
            .unwrap_or_else(|| panic!("{} {}: no {key}", self.verb, self.argument))
            .1
    }
}

fn cases(verb: &str) -> Vec<Case<'static>> {
    let mut cases: Vec<Case> = Vec::new();
    for line in GOLDEN.lines() {
        if let Some(answer) = line.strip_prefix("  ") {
            let (key, value) = answer
                .split_once(": ")
                .unwrap_or((answer.trim_end_matches(':'), ""));
            cases.last_mut().unwrap().answers.push((key, value));
        } else if !line.is_empty() && !line.starts_with('#') {
            let (v, argument) = line.split_once(' ').unwrap_or((line, ""));
            cases.push(Case {
                verb: v,
                argument,
                answers: Vec::new(),
            });
        }
    }
    let cases: Vec<Case> = cases.into_iter().filter(|case| case.verb == verb).collect();
    assert!(!cases.is_empty(), "no {verb} cases in golden/names.txt");
    cases
}

fn cap(stem: &str) -> String {
    if stem.len() <= STEM_MAX_BYTES {
        return stem.to_string();
    }
    let mut end = STEM_MAX_BYTES;
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    stem[..end].trim_end().to_string()
}

#[test]
fn recovery_copy_names_are_the_originals_on_this_system() {
    let column = if cfg!(windows) { "windows" } else { "unix" };
    let mut failures = Vec::new();
    for case in cases("stem") {
        let path = text(case.argument);
        let original = text(case.answer(column));
        let expected = cap(&original);
        let got = auto_save_stem_for(&path);
        if got != expected {
            failures.push(format!("{path:?}: original {original:?}, port {got:?}"));
        }
    }
    assert!(failures.is_empty(), "{column}:\n{}", failures.join("\n"));
}

#[test]
fn the_long_names_are_the_ones_cut() {
    // The cut is a deliberate difference; make sure the golden file still has
    // names that need it, so the check above is not empty.
    let long = cases("stem")
        .iter()
        .filter(|case| text(case.answer("unix")).len() > STEM_MAX_BYTES)
        .count();
    assert!(long >= 2, "golden/names.txt lost its over-long names");
}

#[test]
fn marker_lines_are_the_originals() {
    for case in cases("marker") {
        let path = text(case.argument);
        let line = marker_line_for(&path);
        assert_eq!(
            line,
            unescape(case.answer("line")),
            "marker line for {path:?}"
        );
        assert_eq!(
            original_path_from_line(&line),
            optional(case.answer("back")),
            "read back from the marker for {path:?}"
        );
    }
}

#[test]
fn first_lines_found_on_disk_read_as_in_the_original() {
    for case in cases("line") {
        let line = unescape(case.argument);
        assert_eq!(
            original_path_from_line(&line),
            optional(case.answer("back")),
            "first line {:?}",
            String::from_utf8_lossy(&line)
        );
    }
}

/// `$HOME` is process-wide: every case runs in this one test, and no other
/// test in this file reads it.
#[cfg(unix)]
#[test]
fn files_live_under_qt_home_path() {
    use qtcompat::file_info::clean_path;

    let saved = std::env::var_os("HOME");
    let mut failures = Vec::new();
    for case in cases("home") {
        let value = text(case.argument);
        if value == "unset" {
            std::env::remove_var("HOME");
        } else {
            std::env::set_var("HOME", &value);
        }

        let home = caspar_settings::paths::home_path();
        let expected = text(case.answer("homePath"));
        if home != expected {
            failures.push(format!(
                "HOME={value:?}: homePath {expected:?}, port {home:?}"
            ));
        }
        let autosave = caspar_rundown_io::autosave::directory(&home);
        if autosave != text(case.answer("autosave")) {
            failures.push(format!("HOME={value:?}: auto-save folder {autosave:?}"));
        }
        // The database, and with it the OpenRecent table, as the client
        // binary finds it. Qt writes "//.CasparCG" under a home of "/", which
        // is the same folder: compare the cleaned paths.
        let database =
            caspar_core::client::database_location(&caspar_core::client::home_dir(), None);
        let database = database.to_string_lossy();
        let expected = clean_path(&text(case.answer("database")));
        if clean_path(&database) != expected {
            failures.push(format!(
                "HOME={value:?}: database {expected:?}, port {database:?}"
            ));
        }
    }
    match saved {
        Some(home) => std::env::set_var("HOME", home),
        None => std::env::remove_var("HOME"),
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
