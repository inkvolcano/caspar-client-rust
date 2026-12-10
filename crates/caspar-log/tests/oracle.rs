//! Replays oracle/log: the original `messageHandler` (src/Shell/Main.cpp),
//! run against Qt 6 with the same messages, in a folder holding the same old
//! files. Time stamps and thread ids are masked in the golden files; their
//! shape is checked here.

use std::fs;
use std::path::Path;

use caspar_log::file::file_name;
use caspar_log::{Level, Logger};
use chrono::{Duration, Local, NaiveDate};
use regex::Regex;

const OFFSETS: [i64; 6] = [-40, -31, -30, -29, -1, 1];

fn messages() -> Vec<(Level, &'static str)> {
    vec![
        (Level::Debug, "plain debug"),
        (Level::Info, "info line"),
        (Level::Warning, "a warning"),
        (Level::Critical, "critical: 400 ERROR"),
        (Level::Debug, ""),
        (Level::Debug, "unicode üï ⏱ 🎬"),
        (Level::Debug, "two\nlines"),
        (Level::Debug, "trailing newline\n"),
        (Level::Debug, "carriage\r\nreturn"),
        (Level::Debug, "tab\there %1 %s"),
        (Level::Warning, "  leading spaces"),
    ]
}

fn setup(folder: &Path, today: NaiveDate) {
    fs::create_dir_all(folder).unwrap();
    for offset in OFFSETS {
        fs::write(
            folder.join(file_name(today + Duration::days(offset))),
            "old\n",
        )
        .unwrap();
    }
    for name in [
        "Client_bad.log",
        "other.txt",
        "client_2000-01-01.log",
        "Client_2000-01-01.log.bak",
    ] {
        fs::write(folder.join(name), "").unwrap();
    }
    fs::write(folder.join(file_name(today)), "before\n").unwrap();
}

fn files_left(folder: &Path, today: NaiveDate) -> String {
    let mut shown: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .map(|name| {
            if name == file_name(today) {
                return "today".to_string();
            }
            for offset in OFFSETS {
                if name == file_name(today + Duration::days(offset)) {
                    return format!("day{}{}", if offset < 0 { "" } else { "+" }, offset);
                }
            }
            name
        })
        .collect();
    // QStringList::sort: UTF-16 order, which is byte order for ASCII.
    shown.sort();
    shown.join(" ")
}

fn mask(text: &str) -> String {
    let head = Regex::new(
        r"(?m)^\[[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}:[0-9]{2}\.[0-9]{3}\] \[[0-9a-f]+\] ",
    )
    .unwrap();
    head.replace_all(text, "[TIME] [THREAD] ").into_owned()
}

/// The golden file's sections.
fn golden(name: &str) -> (String, String, String) {
    let text = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden")
            .join(name),
    )
    .unwrap();
    let (head, rest) = text.split_once("--- file\n").unwrap();
    let (file, _stderr) = rest.split_once("--- stderr\n").unwrap();
    let files = head
        .lines()
        .find_map(|l| l.strip_prefix("files: "))
        .unwrap_or("")
        .to_string();
    let exit = head.lines().next().unwrap().to_string();
    (exit, files, file.to_string())
}

fn run(keep: i32, fatal: bool) -> (String, String) {
    let home = tempfile::tempdir().unwrap();
    let folder = caspar_log::log_folder(home.path());
    let today = Local::now().date_naive();
    setup(&folder, today);

    let logger = Logger::new(folder.clone(), false);
    if keep > 0 {
        // logKeepDays set before the first line, as the oracle does.
        logger.set_keep_days(keep);
        // ... which with the original only took effect at the first line;
        // set_keep_days prunes at once, so the result is the same.
    }
    for (level, message) in messages() {
        logger.write(level, message);
    }
    if fatal {
        logger.write(Level::Fatal, "fatal: the end");
    }
    let written = fs::read_to_string(folder.join(file_name(today))).unwrap();
    (files_left(&folder, today), written)
}

fn check(name: &str, keep: i32, fatal: bool) {
    let (exit, files, file) = golden(name);
    let (left, written) = run(keep, fatal);
    if !fatal {
        assert_eq!(exit, "exit: 0");
        assert_eq!(left, files, "{name}: files left");
    } else {
        // qFatal aborts (SIGABRT, 134); caspar_log::fatal calls abort() too.
        assert_eq!(exit, "exit: 134");
    }
    assert_eq!(mask(&written), file, "{name}: log file");
    // Every line that starts an entry has a real time and thread id.
    let shape =
        Regex::new(r"^\[\d{4}-\d\d-\d\d \d\d:\d\d:\d\d\.\d{3}\] \[[0-9a-f]+\] \[[DIWCF]\] ")
            .unwrap();
    let entries = written.lines().filter(|l| l.starts_with('[')).count();
    assert_eq!(
        entries,
        written.lines().filter(|l| shape.is_match(l)).count()
    );
}

// difference: log/retention-nothing-pruned-until-logdays-setting
#[test]
fn keep_days_unknown_prunes_nothing() {
    check("keep0.txt", 0, false);
}

// difference: log/line-format-yyyy-mm-dd-hh
// difference: log/retention-nothing-pruned-until-logdays-setting
#[test]
fn keep_thirty_days() {
    check("keep30.txt", 30, false);
}

// difference: log/qfatal-caspar-log-fatal-writes-f
#[test]
fn fatal_line() {
    check("fatal.txt", 0, true);
}

#[test]
fn stderr_matches_the_file() {
    // The oracle's stderr is the file's lines, without the line already in
    // the file.
    for name in ["keep0.txt", "keep30.txt", "fatal.txt"] {
        let text = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/golden")
                .join(name),
        )
        .unwrap();
        let (_, rest) = text.split_once("--- file\n").unwrap();
        let (file, stderr) = rest.split_once("--- stderr\n").unwrap();
        assert_eq!(file.strip_prefix("before\n").unwrap(), stderr, "{name}");
    }
}
