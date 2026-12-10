//! The disk filling up during File > Save and during an auto-save.
//!
//! The original writes both through `QFile`, which buffers: a rundown under
//! 16 KB is "written" in full (`write()` returns its size) and the failure
//! only comes at `close()`, which nobody checks (golden: `qfile-full 200`).
//! So on a full disk the original
//! - saves: says nothing, marks the rundown saved and leaves an empty or cut
//!   file where the rundown was (the previous file was removed first);
//! - auto-saves: renames the empty `.part` over the last good recovery copy.
//!
//! The port writes unbuffered and checks every write: the save says so and
//! the tab stays unsaved (caspar-rundown-io DIFFERENCES.md), and an auto-save
//! that cannot be written leaves the last good copy and no `.part`.
//!
//! A full disk is made with a file size limit (RLIMIT_FSIZE) in a process of
//! its own: the write fails part-way as it does on a full disk (EFBIG rather
//! than ENOSPC, the same path through the code).

#![cfg(unix)]

use std::collections::HashSet;

use caspar_commands::rundown_file;
use caspar_commands::rundown_xml::{serialise_rundown, ItemData};
use caspar_rundown_io::{Env, Events, RundownFile, SaveOutcome, Tab};

use crate::{child, golden};

const LIMIT: u64 = 100;

struct Rows(Vec<ItemData>);

impl Rows {
    fn some(labels: &[&str]) -> Rows {
        Rows(
            labels
                .iter()
                .map(|label| {
                    let mut item = ItemData::new("COMMIT").unwrap();
                    item.label = label.to_string();
                    item
                })
                .collect(),
        )
    }
}

impl Tab for Rows {
    fn top_level_count(&self) -> usize {
        self.0.len()
    }
    fn serialise(&self) -> Vec<u8> {
        serialise_rundown(&self.0, false, "")
    }
    fn paste(&mut self, xml: &str) -> Result<(), String> {
        let read = rundown_file::paste(xml, true, &mut HashSet::new());
        self.0.extend(read.items);
        read.error.map_or(Ok(()), Err)
    }
}

#[derive(Default)]
struct Seen(Vec<String>);

impl Events for Seen {
    fn status(&mut self, message: &str) {
        self.0.push(format!("status: {message}"));
    }
    fn active_rundown_changed(&mut self, path: &str) {
        self.0.push(format!("active: {path}"));
    }
    fn warning(&mut self, title: &str, text: &str) {
        self.0
            .push(format!("box: {title} | {}", text.replace('\n', "\\n")));
    }
}

/// From here on no file of this process may grow past [`LIMIT`] bytes.
fn fill_the_disk() {
    // SAFETY: plain libc calls on this process's own limits and signals.
    unsafe {
        libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
        let limit = libc::rlimit {
            rlim_cur: LIMIT as libc::rlim_t,
            rlim_max: libc::RLIM_INFINITY,
        };
        assert_eq!(libc::setrlimit(libc::RLIMIT_FSIZE, &limit), 0);
    }
}

fn now() -> chrono::NaiveDateTime {
    chrono::NaiveDate::from_ymd_opt(2026, 12, 10)
        .unwrap()
        .and_hms_opt(8, 0, 0)
        .unwrap()
}

#[test]
fn the_original_finds_out_about_a_full_disk_only_when_closing() {
    // What QFile does on a full disk, measured on /dev/full: a small write is
    // taken in full and the error is left on the closed file.
    assert_eq!(
        golden::original("qfile-full 200"),
        [
            "open: true; write(200 bytes) returned 200",
            "after close: error 4 \"No space left on device\""
        ]
    );
    // Over QFile's buffer, write() itself fails, and the auto-save gives up.
    assert_eq!(
        golden::original("qfile-full 40000")[0],
        "open: true; write(40000 bytes) returned -1"
    );
}

// difference: rundown-io/save-cannot-written-says-so
#[test]
fn a_save_on_a_full_disk_says_so_and_stays_unsaved() {
    const NAME: &str = "disk_full::a_save_on_a_full_disk_says_so_and_stays_unsaved";
    if child::is_child(NAME) {
        let dir = tempfile::tempdir().unwrap();
        let database = caspar_db::Database::open(dir.path().join("Database.s3db")).unwrap();
        database.initialize().unwrap();
        let home = dir.path().to_string_lossy().replace('\\', "/");
        let path = format!("{home}/Show.xml");
        let rows = Rows::some(&["Opening", "Headlines", "Weather"]);
        assert!(rows.serialise().len() as u64 > LIMIT);
        let mut file = RundownFile::new();
        let mut seen = Seen::default();

        fill_the_disk();
        let outcome = {
            let mut env = Env {
                store: &database,
                events: &mut seen,
                home: &home,
                now: now(),
            };
            file.save_to(&path, &rows, &mut env)
        };
        assert_eq!(outcome, SaveOutcome::Failed(path.clone()));
        assert!(file.check_for_save(&rows), "still unsaved");
        assert!(file.is_untitled(), "the tab keeps the file it had");
        for line in &seen.0 {
            println!("SEEN {}", line.replace(&home, "<home>"));
        }
        return;
    }
    let out = child::run(NAME, &[]);
    assert_eq!(
        child::said(&out, "SEEN "),
        [
            "status: Saving rundown...",
            "status: Could not save Show.xml",
            "box: Could not save rundown | <home>/Show.xml could not be written.",
        ]
    );
}

// difference: rundown-io/auto-save-full-disk-keeps-last
#[test]
fn an_auto_save_on_a_full_disk_keeps_the_last_good_copy() {
    const NAME: &str = "disk_full::an_auto_save_on_a_full_disk_keeps_the_last_good_copy";
    if child::is_child(NAME) {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().to_string_lossy().replace('\\', "/");
        let mut rows = Rows::some(&["Opening", "Headlines"]);
        let mut file = RundownFile::new();
        assert!(file.write_auto_save_copy(&folder, &rows));
        let copy = format!("{folder}/Untitled.xml");
        let good = std::fs::read(&copy).unwrap();
        assert!(good.len() as u64 > LIMIT);

        rows.0.push(ItemData::new("COMMIT").unwrap());
        fill_the_disk();
        let written = file.write_auto_save_copy(&folder, &rows);

        println!("WRITTEN {written}");
        println!("KEPT {}", std::fs::read(&copy).unwrap() == good);
        println!(
            "PART {}",
            std::path::Path::new(&format!("{copy}.part")).exists()
        );
        return;
    }
    let out = child::run(NAME, &[]);
    assert_eq!(child::said(&out, "WRITTEN "), ["false"]);
    assert_eq!(child::said(&out, "KEPT "), ["true"]);
    assert_eq!(child::said(&out, "PART "), ["false"]);
}
