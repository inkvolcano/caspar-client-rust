//! Rundown files that cannot be read (truncated, not XML, not a rundown,
//! empty) and rundowns that hold item types this build does not know.
//!
//! The original (`RundownTreeWidget::openRundown`, `parseRundownXml`) logs
//! "Could not read rundown <path>: <reason>", puts "Could not read <file>" on
//! the status bar and shows a "Could not open rundown" box; the reason is
//! Boost's own message. A `<type>` it does not know is skipped without a word
//! and the rest of the rundown opens (`pasteXml`: `readProperties` answers
//! null). The port goes through the same `caspar_rundown_io::RundownFile::open`
//! and `caspar_commands` reader the shell uses.

use std::collections::HashSet;

use caspar_commands::rundown_file;
use caspar_commands::rundown_xml::{serialise_rundown, ItemData};
use caspar_rundown_io::{Env, Events, Opened, RundownFile, Tab};

use crate::{fixture, golden, logs};

/// A rundown tab: what `pasteXml` put in it.
#[derive(Default)]
struct Rows(Vec<ItemData>);

impl Tab for Rows {
    fn top_level_count(&self) -> usize {
        self.0.len()
    }
    fn serialise(&self) -> Vec<u8> {
        serialise_rundown(&self.0, false, "")
    }
    fn paste(&mut self, xml: &str) -> Result<(), String> {
        // Rows read before an error stay, as in the original's tree.
        let read = rundown_file::paste(xml, true, &mut HashSet::new());
        self.0.extend(read.items);
        match read.error {
            Some(reason) => Err(reason),
            None => Ok(()),
        }
    }
}

#[derive(Default)]
struct Seen {
    status: Vec<String>,
    boxes: Vec<(String, String)>,
}

impl Events for Seen {
    fn status(&mut self, message: &str) {
        self.status.push(message.to_string());
    }
    fn active_rundown_changed(&mut self, _: &str) {}
    fn warning(&mut self, title: &str, text: &str) {
        self.boxes.push((title.to_string(), text.to_string()));
    }
}

struct Opening {
    opened: Opened,
    rows: Rows,
    seen: Seen,
    /// Logged lines, with the fixture folder taken out as the golden file has it.
    logged: Vec<String>,
}

fn open(name: &str) -> Opening {
    logs::start();
    let dir = tempfile::tempdir().unwrap();
    let database = caspar_db::Database::open(dir.path().join("Database.s3db")).unwrap();
    database.initialize().unwrap();
    let home = dir.path().to_string_lossy().replace('\\', "/");
    let path = fixture(name).to_string_lossy().replace('\\', "/");
    let folder = format!("{}/", path.rsplit_once('/').unwrap().0);

    let mut rows = Rows::default();
    let mut seen = Seen::default();
    let mut file = RundownFile::new();
    let opened = {
        let mut env = Env {
            store: &database,
            events: &mut seen,
            home: &home,
            now: chrono::NaiveDate::from_ymd_opt(2026, 12, 10)
                .unwrap()
                .and_hms_opt(8, 0, 0)
                .unwrap(),
        };
        file.open(&path, &mut rows, &mut env)
    };
    let logged = logs::taken()
        .into_iter()
        .map(|l| l.replace(&folder, ""))
        .collect();
    Opening {
        opened,
        rows,
        seen,
        logged,
    }
}

fn refused_as_original(name: &str) {
    let case = format!("rundown {name}");
    let opening = open(name);

    assert_eq!(opening.opened, Opened::Read { loaded: false }, "{case}");
    assert_eq!(
        opening.logged,
        vec![format!("[W] {}", golden::line(&case, "[W] "))],
        "{case}"
    );
    // openRundown's status lines in order: before, the failure, then cleared.
    assert_eq!(
        opening.seen.status,
        vec![
            "Opening rundown...".to_string(),
            golden::line(&case, "status: ").to_string(),
            String::new()
        ],
        "{case}"
    );
    let (title, text) = golden::line(&case, "box: ").split_once(" | ").unwrap();
    assert_eq!(
        opening.seen.boxes,
        vec![(title.to_string(), golden::unescape(text))],
        "{case}"
    );
}

#[test]
fn a_truncated_rundown_is_refused_as_the_original() {
    refused_as_original("rundown-truncated.xml");
}

#[test]
fn a_file_that_is_not_xml_is_refused_as_the_original() {
    refused_as_original("rundown-garbage.xml");
}

#[test]
fn xml_that_is_not_a_rundown_is_refused_as_the_original() {
    refused_as_original("rundown-not-rundown.xml");
}

#[test]
fn an_empty_rundown_file_is_refused_as_the_original() {
    refused_as_original("rundown-empty.xml");
}

#[test]
fn item_types_this_build_does_not_know_are_skipped_without_a_word() {
    let case = "rundown rundown-unknown-type.xml";
    // The original parsed it: four top-level <item>s, one of a type it does
    // not know (and a second inside the group).
    assert_eq!(
        golden::original(case),
        ["(parsed: 4 top-level items: COMMIT,HOLOGRAM,GROUP,COMMIT)"]
    );

    let opening = open("rundown-unknown-type.xml");
    assert_eq!(opening.opened, Opened::Read { loaded: true });
    assert!(opening.logged.is_empty(), "{:?}", opening.logged);
    assert!(opening.seen.boxes.is_empty());
    assert_eq!(opening.seen.status, vec!["Opening rundown...", ""]);

    let labels = |items: &[ItemData]| -> Vec<String> {
        items
            .iter()
            .map(|i| format!("{} {}", i.item_type, i.label))
            .collect()
    };
    assert_eq!(
        labels(&opening.rows.0),
        ["COMMIT Before", "GROUP Block", "COMMIT After"]
    );
    assert_eq!(labels(&opening.rows.0[1].children), ["COMMIT Inside"]);
}
