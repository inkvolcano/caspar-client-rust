//! Linked clones and new rows, at random, against the original (item 206).
//!
//! `oracle/clone_factory` drives the original's own rundowns (the real
//! `RundownTreeWidget`, `RundownItemFactory`, item widgets and
//! `CloneGroupRegistry`, built from the C++ client) through random scripts:
//! Library items of every type added, linked clones made with Create Linked
//! Clone and Paste as Linked Clones (within a tab and across tabs), plain
//! copies and pastes, unlinks, deletes, and edits that reach the other members
//! of a clone group on the next pass of the event loop. After each pass it
//! prints every tab's `serializeTree()`.
//!
//! This test replays the same scripts on [`Rundown<Command>`] tabs, one
//! [`CloneSync`] for all of them (pumped at each `pass`, as the window pumps
//! it once a frame) and [`caspar_rundown::file::library_item`] for new rows,
//! and must print the same bytes. The original's output, which holds the
//! steps too, is `tests/golden/clone_factory.golden.gz`, written by
//! `oracle/clone_factory/build.sh` (300 cases, seed 206); the steps are
//! explained in `oracle/clone_factory/clone_factory_oracle.cpp`.
//!
//! `CLONE_FACTORY_OUT=<file>` writes the port's whole transcript, for a diff;
//! `CLONE_FACTORY_GOLDEN=<file>` replays another transcript of the oracle's
//! (a bigger run with a fresh seed) instead of the committed one.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use caspar_commands::item_factory::{FactorySettings, LibraryItem};
use caspar_commands::ptree;
use caspar_commands::Command;
use caspar_rundown::{
    file, Clipboard, CloneSync, CommandRundown, ItemId, PasteOptions, Place, RundownCommand,
    TriggerBanks,
};

/// What the oracle's settings say (`UseFreezeOnLoad` is "true").
const SETTINGS: FactorySettings = FactorySettings {
    use_freeze_on_load: true,
};

/// `LibraryWidget::dropChannel()` / `dropVideolayer()` as they start.
const DROP: (i32, i32) = (1, 10);

fn read_gz(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    let file = std::fs::File::open(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut text = String::new();
    flate2::read::GzDecoder::new(file)
        .read_to_string(&mut text)
        .unwrap();
    text
}

/// "uuid-N" for every UUID, numbered by first appearance in the case.
#[derive(Default)]
struct Uuids(Vec<String>);

impl Uuids {
    fn normalised(&mut self, text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = String::new();
        let mut at = 0;
        let mut i = 0;
        while i + 36 <= bytes.len() {
            if is_uuid(&bytes[i..i + 36]) {
                out.push_str(&text[at..i]);
                let found = &text[i..i + 36];
                let n = match self.0.iter().position(|u| u == found) {
                    Some(n) => n + 1,
                    None => {
                        self.0.push(found.to_string());
                        self.0.len()
                    }
                };
                let _ = write!(out, "uuid-{n}");
                i += 36;
                at = i;
            } else {
                i += 1;
            }
        }
        out.push_str(&text[at..]);
        out
    }
}

fn is_uuid(b: &[u8]) -> bool {
    b.iter().enumerate().all(|(i, &c)| match i {
        8 | 13 | 18 | 23 => c == b'-',
        _ => c.is_ascii_digit() || (b'a'..=b'f').contains(&c),
    })
}

struct Script {
    tabs: BTreeMap<u32, CommandRundown>,
    active: Option<u32>,
    sync: CloneSync,
    clipboard: Option<Clipboard<Command>>,
    /// One table for every tab, as `TriggerBankRegistry` is one for the
    /// window (and as the workspace shares it).
    banks: TriggerBanks,
    uuid: Arc<AtomicU64>,
    uuids: Uuids,
    /// The original skipped this step (known issue #39).
    skip_39: bool,
    out: String,
}

impl Script {
    fn new() -> Self {
        Script {
            tabs: BTreeMap::new(),
            active: None,
            sync: CloneSync::new(),
            clipboard: None,
            banks: TriggerBanks::default(),
            uuid: Arc::new(AtomicU64::new(0)),
            uuids: Uuids::default(),
            skip_39: false,
            out: String::new(),
        }
    }

    fn tab(&mut self) -> Option<&mut CommandRundown> {
        let active = self.active?;
        self.tabs.get_mut(&active)
    }

    fn row(&mut self, row: &str) -> Option<ItemId> {
        let index: usize = row.parse().ok()?;
        self.tab()?.tree().top_level().get(index).copied()
    }

    fn pass(&mut self) {
        let mut rundowns: Vec<&mut CommandRundown> = self.tabs.values_mut().collect();
        self.sync.pump(&mut rundowns);
        self.sync.take_warnings();
        self.out.push_str("pass\n");
        for (n, rundown) in &self.tabs {
            let xml = rundown.snapshot_xml();
            let line = self.uuids.normalised(&xml);
            let _ = writeln!(self.out, "  tab {n} {line}");
        }
    }

    /// One step; the problem the oracle prints for it, if any.
    fn step(&mut self, line: &str) -> Option<&'static str> {
        let (op, rest) = line.split_once(' ').unwrap_or((line, ""));
        match op {
            "pass" => {
                self.pass();
                return None;
            }
            "tab" => {
                let n: u32 = rest.parse().unwrap();
                let uuid = self.uuid.clone();
                let banks = self.banks.clone();
                self.tabs.entry(n).or_insert_with(|| {
                    let mut rundown = CommandRundown::new(banks);
                    rundown.set_uuid_source(move || {
                        let n = uuid.fetch_add(1, Ordering::Relaxed) + 1;
                        format!("00000000-0000-4000-8000-{n:012x}")
                    });
                    rundown
                });
                self.active = Some(n);
                return None;
            }
            _ => {}
        }
        if self.tab().is_none() {
            return Some("no tab");
        }
        match op {
            "new" => {
                let f: Vec<&str> = rest.split('\t').collect();
                if f.len() != 5 {
                    return Some("bad new");
                }
                let library = LibraryItem {
                    item_type: f[0].to_string(),
                    device_name: f[1].to_string(),
                    label: f[2].to_string(),
                    name: f[3].to_string(),
                    timecode: f[4].to_string(),
                };
                // A type the factory does not make adds nothing.
                let item = file::library_item(&library, SETTINGS, DROP.0, DROP.1)?;
                let tab = self.tab().unwrap();
                if item.kind().is_gateway() {
                    tab.insert_gateway_pair(item, Place::AfterCurrent);
                } else {
                    tab.insert_item(item, Place::AfterCurrent);
                }
            }
            "select" => {
                let mut rows = Vec::new();
                for r in rest.split(' ').filter(|r| !r.is_empty()) {
                    match self.row(r) {
                        Some(id) => rows.push(id),
                        None => return Some("no row"),
                    }
                }
                let tab = self.tab().unwrap();
                tab.select(rows.first().copied(), &rows);
            }
            "clone" => {
                self.tab().unwrap().create_linked_clone();
            }
            "copy" => {
                let clipboard = self.tab().unwrap().copy_selected_items();
                self.clipboard = Some(clipboard);
            }
            "pastelinked" => {
                // Nothing copied: nothing to paste.
                let mut clipboard = self.clipboard.take()?;
                let active = self.active.unwrap();
                if let Some(source) = self.tabs.values_mut().find(|t| t.id() == clipboard.source) {
                    source.link_clipboard_to_sources(&mut clipboard);
                }
                if !clipboard.items.is_empty() {
                    let options = PasteOptions {
                        preserve_clone_links: true,
                        ..PasteOptions::default()
                    };
                    self.tabs.get_mut(&active).unwrap().paste(
                        &clipboard.items,
                        Place::AfterCurrent,
                        options,
                    );
                }
                self.clipboard = Some(clipboard);
            }
            "unlink" | "delete" | "paste" => {
                if self.skip_39 {
                    return Some("skipped (#39)");
                }
                let active = self.active.unwrap();
                let tab = self.tabs.get_mut(&active).unwrap();
                match op {
                    "unlink" => {
                        tab.unlink_clone();
                    }
                    "delete" => tab.remove_selected_items(),
                    _ => {
                        if let Some(clipboard) = self.clipboard.as_mut() {
                            tab.paste_clipboard(clipboard);
                        }
                    }
                }
            }
            "edit" => {
                let (row, xml) = rest.split_once(' ').unwrap_or((rest, ""));
                let Some(id) = self.row(row) else {
                    return Some("no row");
                };
                let command = self.tab().unwrap().tree_mut().command_mut(id);
                let group = RundownCommand::clone_group_id(&*command)
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;");
                // The row's own id goes in first, so the edit never links or
                // unlinks (the oracle puts it into the tree it read).
                let text = format!("<item><clonegroupid>{group}</clonegroupid>{xml}</item>");
                let Ok(full) = ptree::read_xml(&text) else {
                    return Some("edit failed");
                };
                let Ok(item) = full.get_child("item") else {
                    return Some("edit failed");
                };
                if command.read_properties(item).is_err() {
                    return Some("edit failed");
                }
            }
            _ => return Some("bad step"),
        }
        None
    }
}

/// The cases are the original's transcript itself: its "> step" lines, and
/// whether it skipped a step for known issue #39.
fn replay(golden: &str) -> String {
    let lines: Vec<&str> = golden.split('\n').collect();
    let mut out = String::new();
    let mut script = Script::new();
    for (i, line) in lines.iter().enumerate() {
        if line.starts_with("=== ") {
            out.push_str(&script.out);
            script = Script::new();
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let Some(step) = line.strip_prefix("> ") else {
            continue;
        };
        let _ = writeln!(script.out, "> {step}");
        script.skip_39 = lines.get(i + 1) == Some(&"skipped (#39)");
        if let Some(problem) = script.step(step) {
            script.out.push_str(problem);
            script.out.push('\n');
        }
        // The original's registry changes inside each edit.
        if step != "pass" {
            let mut rundowns: Vec<&mut CommandRundown> = script.tabs.values_mut().collect();
            script.sync.follow(&mut rundowns);
        }
    }
    out.push_str(&script.out);
    out
}

#[test]
fn linked_clones_and_new_rows_match_the_original() {
    // CLONE_FACTORY_GOLDEN=<file>: another transcript of the oracle's, such
    // as a bigger run with a fresh seed (uncompressed).
    let golden = match std::env::var("CLONE_FACTORY_GOLDEN") {
        Ok(path) => std::fs::read_to_string(path).unwrap(),
        Err(_) => read_gz("clone_factory.golden.gz"),
    };
    let port = replay(&golden);
    if let Ok(path) = std::env::var("CLONE_FACTORY_OUT") {
        std::fs::write(path, &port).unwrap();
    }
    if port == golden {
        return;
    }
    // The first case that differs, and its first differing line.
    let cases = |text: &str| -> Vec<String> { text.split("\n=== ").map(str::to_string).collect() };
    let (ours, theirs) = (cases(&port), cases(&golden));
    let differing = ours.iter().zip(&theirs).filter(|(a, b)| a != b).count();
    for (a, b) in ours.iter().zip(&theirs) {
        if a == b {
            continue;
        }
        let at = a
            .lines()
            .zip(b.lines())
            .position(|(x, y)| x != y)
            .unwrap_or(a.lines().count().min(b.lines().count()));
        let context: Vec<&str> = b.lines().take(at).collect();
        panic!(
            "{differing} of {} cases differ; first: {}\n\nsteps before:\n{}\n\n port:     {:?}\n original: {:?}",
            theirs.len(),
            b.lines().next().unwrap_or(""),
            context.join("\n"),
            a.lines().nth(at),
            b.lines().nth(at)
        );
    }
    panic!("the transcripts differ in length");
}
