//! Which rows are selected and which is current after every rundown
//! operation, against the original (work item 425).
//!
//! `oracle/selection` drives the original's own rundown (the real
//! `RundownTreeWidget`, built from the C++ client) through scripts: Library
//! rows added, selections made, the rundown's keys pressed with their
//! modifiers held as an operator holds them (Delete, Ctrl+X/C/V,
//! Ctrl+Shift+D, Ctrl+arrows, Ctrl+G/U, Ctrl+Z/Y, Ctrl+L), rows dragged
//! inside the rundown, Find and Replace's Show, and groups opened and
//! closed. After each step it prints the rows, the selected rows and the
//! current row. `tests/golden/selection.golden.gz` is its transcript, written
//! by `oracle/selection/build.sh` (the hand-written cases in
//! `oracle/selection/cases.txt`, then 400 random ones from seed 425); the
//! steps are explained in `oracle/selection/selection_oracle.cpp`.
//!
//! This test replays the same steps on the window's rundown model
//! ([`CoreRundownVm`], through the actions the rundown panel sends and the
//! window's undo and file hosts) and must print the same.
//! `docs/parity/selection.md` is the table the hand-written cases make.
//!
//! `SELECTION_OUT=<file>` writes the port's whole transcript, for a diff;
//! `SELECTION_GOLDEN=<file>` replays another transcript of the oracle's
//! (a bigger run with a fresh seed) instead of the committed one.

use std::fmt::Write as _;
use std::io::Read;
use std::path::{Path, PathBuf};

use caspar_common::drop_rules::Place as DropPlace;
use caspar_panel_library::LibraryModel;
use caspar_panel_rundown::keys::KeyCommand;
use caspar_panel_rundown::model::{DragPayload, ItemId as ViewId, TabId as ViewTab};
use caspar_panel_rundown::{RundownAction, RundownViewModel};
use caspar_rundown::{Held, ItemId, Rundown};
use caspar_rundown_io::FileDialog;
use caspar_ui::host::rundown_file::{FileDialogs, NoStore, RundownFiles};
use caspar_ui::host::workspace_files::{TabFiles, WorkspaceTabs};
use caspar_ui::rundown_vm::CoreRundownVm;

type Cmd = caspar_commands::Command;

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

/// Save answers its one path; Open is never asked.
struct SaveTo(String);

impl FileDialogs for SaveTo {
    fn open(&mut self, _: &FileDialog) -> std::task::Poll<String> {
        std::task::Poll::Ready(String::new())
    }
    fn save(&mut self, _: &FileDialog) -> std::task::Poll<String> {
        std::task::Poll::Ready(self.0.clone())
    }
}

struct Script {
    vm: CoreRundownVm,
    files: TabFiles,
    host: RundownFiles<caspar_rundown_tabs::TabId>,
    path: String,
    out: String,
}

impl Script {
    fn new(home: &Path) -> Self {
        let home = home.to_string_lossy().replace('\\', "/");
        let path = format!("{home}/rundown.xml");
        let _ = std::fs::remove_file(&path);
        Script {
            vm: CoreRundownVm::in_memory(),
            files: TabFiles::new(),
            host: RundownFiles::new(home, false, false, std::time::Instant::now()),
            path,
            out: String::new(),
        }
    }

    fn tab(&self) -> ViewTab {
        ViewTab(self.vm.active_tab().unwrap().0)
    }

    /// The selected rows dragged in pick order and dropped at `place`.
    fn drop_selected(&mut self, anchor: Option<ItemId>, place: DropPlace) {
        // The payload the panel builds on a drag: the view's selected rows
        // (panel.rs, `tab.selected`), which must be in pick order.
        let tab = self.tab();
        self.vm.settle();
        let items: Vec<ViewId> = self
            .vm
            .view()
            .panes
            .iter()
            .flat_map(|pane| &pane.tabs)
            .find(|t| t.id == tab)
            .expect("the active tab is in the view")
            .selected
            .clone();
        assert_eq!(
            items,
            self.rundown()
                .selected_in_pick_order()
                .into_iter()
                .map(|id| ViewId(id.raw()))
                .collect::<Vec<_>>(),
            "the view lists the selection in pick order"
        );
        self.vm.apply(RundownAction::Drop {
            tab,
            payload: DragPayload::RundownItems {
                source: tab,
                items,
                linked_clone: false,
            },
            anchor: anchor.map(|id| ViewId(id.raw())),
            place,
        });
        self.vm.settle();
    }

    /// The oracle's `deletesTwice`: deleting the selected rows one by one in
    /// pick order (or the reverse) meets a row that a group picked before it
    /// already deleted, which crashes the original (known issue 96).
    fn deletes_twice(&self, reverse: bool) -> bool {
        let tree = self.rundown().tree();
        let mut picked = self.rundown().selected_in_pick_order();
        if reverse {
            picked.reverse();
        }
        picked.iter().enumerate().any(|(i, &row)| {
            std::iter::successors(tree.parent(row), |&up| tree.parent(up))
                .any(|up| picked[..i].contains(&up))
        })
    }

    fn rundown(&self) -> &Rundown<Cmd> {
        self.vm.rundown()
    }

    /// "2" is the third top level row, "2.0" the first row in it.
    fn at(&self, path: &str) -> Option<ItemId> {
        let tree = self.rundown().tree();
        let mut parent = None;
        let mut found = None;
        for part in path.split('.') {
            let row: usize = part.parse().ok()?;
            let id = *tree.children(parent).get(row)?;
            parent = Some(id);
            found = Some(id);
        }
        found
    }

    fn path_of(&self, id: Option<ItemId>) -> String {
        let Some(mut id) = id else {
            return "-".to_string();
        };
        let tree = self.rundown().tree();
        if !tree.contains(id) {
            return "?".to_string();
        }
        let mut parts = Vec::new();
        loop {
            let parent = tree.parent(id);
            let row = tree.children(parent).iter().position(|&c| c == id);
            let Some(row) = row else {
                return "?".to_string();
            };
            parts.insert(0, row.to_string());
            match parent {
                Some(p) => id = p,
                None => break,
            }
        }
        parts.join(".")
    }

    fn rows(&self, parent: Option<ItemId>) -> String {
        let tree = self.rundown().tree();
        let mut list = Vec::new();
        for &id in tree.children(parent) {
            let mut text = tree.item(id).label.clone();
            if tree.is_group(id) {
                let open = if tree.node(id).expanded { "+" } else { "-" };
                let _ = write!(text, "{open}[{}]", self.rows(Some(id)));
            }
            list.push(text);
        }
        list.join(",")
    }

    fn print(&mut self) {
        let r = self.rundown();
        let sel: Vec<String> = r
            .tree()
            .all()
            .into_iter()
            .filter(|id| r.selected().contains(id))
            .map(|id| self.path_of(Some(id)))
            .collect();
        let pick: Vec<String> = r
            .selected_in_pick_order()
            .into_iter()
            .map(|id| self.path_of(Some(id)))
            .collect();
        let line = format!(
            "  rows {} sel={} pick={} cur={}\n",
            self.rows(None),
            if sel.is_empty() {
                "-".to_string()
            } else {
                sel.join(",")
            },
            if pick.is_empty() {
                "-".to_string()
            } else {
                pick.join(",")
            },
            self.path_of(r.current()),
        );
        self.out.push_str(&line);
    }

    fn key(&mut self, command: KeyCommand) {
        let tab = self.tab();
        self.vm.apply(RundownAction::Key {
            tab,
            command,
            held: None,
        });
    }

    /// The key itself, with [`Self::held_for`] held.
    fn press(&mut self, key: &str) -> Option<&'static str> {
        match key {
            "delete" => self.key(KeyCommand::Remove),
            "cut" => self.key(KeyCommand::Cut),
            "copy" => self.key(KeyCommand::Copy),
            "paste" => self.key(KeyCommand::Paste),
            "duplicate" => self.key(KeyCommand::Duplicate),
            "up" => self.key(KeyCommand::MoveUp),
            "down" => self.key(KeyCommand::MoveDown),
            "out" => self.key(KeyCommand::MoveOutOfGroup),
            "into" => self.key(KeyCommand::MoveIntoGroup),
            "group" => self.key(KeyCommand::Group),
            "ungroup" => self.key(KeyCommand::Ungroup),
            // Edit > Undo / Redo's shortcuts.
            "undo" => {
                caspar_ui::host::undo::undo(&mut self.vm);
            }
            "redo" => {
                caspar_ui::host::undo::redo(&mut self.vm);
            }
            // Rundown > Reload Rundown's shortcut.
            "reload" => {
                let mut tabs = WorkspaceTabs::new(&mut self.files, &mut self.vm);
                self.host.reload(&mut tabs, &NoStore);
            }
            _ => return Some("bad key"),
        }
        None
    }

    /// The keys the oracle holds for a key step, as the window reads them
    /// from the keyboard.
    fn held_for(key: &str) -> Held {
        match key {
            "delete" => Held::NONE,
            "duplicate" => Held::CTRL_SHIFT,
            _ => Held::CTRL,
        }
    }

    /// One step; the problem the oracle prints for it, if any.
    fn step(&mut self, line: &str) -> Option<&'static str> {
        let f: Vec<&str> = line.split(' ').filter(|s| !s.is_empty()).collect();
        match (f.first().copied(), f.len()) {
            (Some("new"), 3) => {
                // A Library double click: LibraryModel(id, label, name,
                // deviceName, type, thumbnailId, timecode).
                let model = LibraryModel::new(0, f[2], f[2], "Studio A", f[1], 0, "");
                self.vm.add_library_item(&model);
            }
            (Some("select"), n) if n >= 2 => {
                let mut rows = Vec::new();
                for p in &f[2..] {
                    match self.at(p) {
                        Some(id) => rows.push(id),
                        None => return Some("no row"),
                    }
                }
                let current = match f[1] {
                    "-" => None,
                    p => match self.at(p) {
                        Some(id) => Some(id),
                        None => return Some("no row"),
                    },
                };
                self.vm.edit(|r| r.select(current, &rows));
            }
            (Some("key"), 2) => {
                let current = self.rundown().current();
                let tree = self.rundown().tree();
                if f[1] == "out"
                    && current.is_some_and(|c| {
                        tree.parent(c).is_some()
                            && tree.is_group(c)
                            && !tree.children(Some(c)).is_empty()
                    })
                {
                    return Some("skipped (crash)");
                }
                // Known issue 97: the original empties a group inside the
                // group it moves.
                if matches!(f[1], "up" | "down")
                    && current.is_some_and(|c| {
                        tree.is_group(c)
                            && tree
                                .children(Some(c))
                                .iter()
                                .any(|&child| !tree.children(Some(child)).is_empty())
                    })
                {
                    return Some("skipped (#97)");
                }
                // Known issue 96: a row deleted twice.
                if matches!(f[1], "delete" | "cut") && self.deletes_twice(false) {
                    return Some("skipped (crash)");
                }
                self.vm.set_held(Self::held_for(f[1]));
                let problem = self.press(f[1]);
                // Then a plain key: nothing is held for the next step.
                self.vm.set_held(Held::NONE);
                if problem.is_some() {
                    return problem;
                }
            }
            (Some("save"), 1) => {
                // File > Save As to the case's file, which Reload reads.
                let mut tabs = WorkspaceTabs::new(&mut self.files, &mut self.vm);
                let mut dialogs = SaveTo(self.path.clone());
                self.host.save(&mut tabs, &NoStore, &mut dialogs, true);
            }
            (Some("drag"), 3) => {
                let place = match f[2] {
                    "before" => DropPlace::Before,
                    "after" => DropPlace::After,
                    "into" => DropPlace::Into,
                    "intoempty" => DropPlace::IntoEmpty,
                    "end" => DropPlace::End,
                    _ => return Some("bad place"),
                };
                let anchor = match f[1] {
                    "-" => None,
                    p => match self.at(p) {
                        Some(id) => Some(id),
                        None => return Some("no row"),
                    },
                };
                // Only the spots `place_for` aims at (as the oracle checks).
                let tree = self.rundown().tree();
                let group = anchor.is_some_and(|id| tree.is_group(id));
                let valid = match place {
                    DropPlace::End => anchor.is_none(),
                    DropPlace::Before | DropPlace::After => anchor.is_some(),
                    // The spot is an open group's first row.
                    DropPlace::Into => anchor.is_some_and(|id| {
                        tree.parent(id).is_some_and(|group| {
                            tree.node(group).expanded
                                && tree.children(Some(group)).first() == Some(&id)
                        })
                    }),
                    DropPlace::IntoEmpty => {
                        anchor.is_some_and(|id| group && tree.children(Some(id)).is_empty())
                    }
                };
                if !valid {
                    return Some("no spot");
                }
                let items: Vec<ViewId> = self
                    .rundown()
                    .selected_in_pick_order()
                    .into_iter()
                    .map(|id| ViewId(id.raw()))
                    .collect();
                // Known issue 96: a row deleted twice.
                if self.deletes_twice(true) {
                    return Some("skipped (crash)");
                }
                // A drag starts on a row, which the press selects.
                if items.is_empty() {
                    return Some("nothing dragged");
                }
                // Deliberate difference ui/several-rows-dropped-upper-half:
                // the original split these around the row they were dropped
                // on. The oracle does not run them.
                if matches!(place, DropPlace::Before | DropPlace::Into) && items.len() > 1 {
                    return Some("skipped (difference)");
                }
                self.drop_selected(anchor, place);
            }
            (Some("show"), 2) => {
                let Some(id) = self.at(f[1]) else {
                    return Some("no row");
                };
                let item = ViewId(id.raw());
                let tab = self.tab();
                self.vm.apply(RundownAction::Reveal {
                    pane: 0,
                    tab,
                    item,
                    select: caspar_panel_rundown::model::RevealSelect::Only,
                });
            }
            (Some(op @ ("expand" | "collapse")), 2) => {
                let id = self
                    .at(f[1])
                    .filter(|&id| self.rundown().tree().is_group(id));
                let Some(id) = id else {
                    return Some("no group");
                };
                let tab = self.tab();
                self.vm.apply(RundownAction::SetExpanded {
                    tab,
                    item: ViewId(id.raw()),
                    expanded: op == "expand",
                });
            }
            _ => return Some("bad step"),
        }
        self.vm.settle();
        None
    }
}

fn replay(golden: &str, home: &Path) -> String {
    let mut out = String::new();
    let mut script: Option<Script> = None;
    for line in golden.split('\n') {
        if line.starts_with("=== ") {
            if let Some(s) = script.take() {
                out.push_str(&s.out);
            }
            out.push_str(line);
            out.push('\n');
            script = Some(Script::new(home));
            continue;
        }
        let Some(step) = line.strip_prefix("> ") else {
            continue;
        };
        let Some(s) = script.as_mut() else { continue };
        let _ = writeln!(s.out, "> {step}");
        // A "select" naming a row that is not there is "no row", as is any
        // path that names none.
        match s.step(step) {
            Some(problem) => {
                s.out.push_str(problem);
                s.out.push('\n');
            }
            None => s.print(),
        }
    }
    if let Some(s) = script {
        out.push_str(&s.out);
    }
    out
}

#[test]
fn selection_after_every_operation_matches_the_original() {
    let golden = match std::env::var("SELECTION_GOLDEN") {
        Ok(path) => std::fs::read_to_string(path).unwrap(),
        Err(_) => read_gz("selection.golden.gz"),
    };
    let home = tempfile::tempdir().unwrap();
    let port = replay(&golden, home.path());
    if let Ok(path) = std::env::var("SELECTION_OUT") {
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

/// Steps run as the replay runs them; the last row printed.
fn run(script: &mut Script, steps: &[&str]) -> String {
    for step in steps {
        if let Some(problem) = script.step(step) {
            panic!("{step}: {problem}");
        }
    }
    script.out.clear();
    script.print();
    script.out.trim().to_string()
}

const FIVE_ROWS: [&str; 5] = [
    "new MOVIE A",
    "new STILL B",
    "new TEMPLATE C",
    "new MOVIE D",
    "new AUDIO E",
];

// difference: ui/several-rows-dropped-upper-half
#[test]
fn several_rows_dropped_on_a_rows_upper_half_keep_their_order() {
    let home = tempfile::tempdir().unwrap();
    let mut s = Script::new(home.path());
    run(&mut s, &FIVE_ROWS);
    run(&mut s, &["select 0 0 1"]);
    // The original landed them A,C,B,D: each row was put at the anchor's
    // row again, and the anchor had moved down under the one before it.
    let anchor = s.at("3");
    s.drop_selected(anchor, DropPlace::Before);
    assert_eq!(run(&mut s, &[]), "rows C,A,B,D,E sel=4 pick=4 cur=4");
}

// difference: ui/drag-leaves-clipboard-alone
#[test]
fn a_drag_leaves_the_clipboard_alone() {
    let home = tempfile::tempdir().unwrap();
    let mut s = Script::new(home.path());
    run(&mut s, &FIVE_ROWS);
    run(
        &mut s,
        &["select 0 0", "key copy", "select 1 1", "drag - end"],
    );
    // The original's drag copied B to the clipboard, so Paste gave B.
    assert_eq!(
        run(&mut s, &["select 4 4", "key paste"]),
        "rows A,C,D,E,B,A sel=4 pick=4 cur=4"
    );
}

/// Known issue 96: the original deleted a row picked after its group a second
/// time and crashed. The port deletes the group and its rows once.
#[test]
fn deleting_a_group_and_a_row_in_it_deletes_them_once() {
    let home = tempfile::tempdir().unwrap();
    let mut s = Script::new(home.path());
    run(&mut s, &FIVE_ROWS);
    run(&mut s, &["select 1 1 2", "key group"]);
    assert_eq!(
        run(&mut s, &["select 1 1 1.0"]),
        "rows A,Group+[B,C],D,E sel=1,1.0 pick=1,1.0 cur=1"
    );
    s.vm.set_held(Held::NONE);
    assert!(s.press("delete").is_none());
    s.vm.settle();
    assert_eq!(run(&mut s, &[]), "rows A,D,E sel=- pick=- cur=0");
    // And dragged the other way round (the drag walks the rows backwards):
    // a row, then its group, dropped at the end. Both land; the originals
    // are deleted once.
    run(&mut s, &["select 1 1 2", "key group", "select 1.0 1.0 1"]);
    s.drop_selected(None, DropPlace::End);
    assert_eq!(run(&mut s, &[]), "rows A,D,Group+[D,E] sel=2 pick=2 cur=2");
}

/// Known issue 95: the original crashed on Ctrl+Left with a group inside a
/// group current. The port moves the inner group out with its rows.
#[test]
fn moving_an_inner_group_out_keeps_its_rows() {
    let home = tempfile::tempdir().unwrap();
    let mut s = Script::new(home.path());
    run(&mut s, &FIVE_ROWS);
    run(
        &mut s,
        &[
            "select 1 1 2 3",
            "key group",
            "select 1.0 1.0 1.1",
            "key group",
        ],
    );
    assert_eq!(
        run(&mut s, &["select 1.0 1.0"]),
        "rows A,Group+[Group+[B,C],D],E sel=1.0 pick=1.0 cur=1.0"
    );
    s.vm.set_held(Held::CTRL);
    assert!(s.press("out").is_none());
    s.vm.set_held(Held::NONE);
    s.vm.settle();
    let after = run(&mut s, &[]);
    assert!(
        after.starts_with("rows A,Group+[D],Group+[B,C],E"),
        "{after}"
    );
}

/// Known issue 97: Ctrl+Up/Down on a group in the original cloned its rows
/// one level deep, so a group inside it came back empty. The port moves the
/// group with everything in it.
#[test]
fn moving_a_group_keeps_the_rows_of_a_group_inside_it() {
    let home = tempfile::tempdir().unwrap();
    let mut s = Script::new(home.path());
    run(&mut s, &FIVE_ROWS);
    run(
        &mut s,
        &["select 2 2 3", "key group", "select 2.0 2.0", "key group"],
    );
    assert_eq!(
        run(&mut s, &["select 2 2"]),
        "rows A,B,Group+[Group+[C],D],E sel=2 pick=2 cur=2"
    );
    s.vm.set_held(Held::CTRL);
    assert!(s.press("up").is_none());
    s.vm.settle();
    assert_eq!(
        run(&mut s, &[]),
        "rows A,Group+[Group+[C],D],B,E sel=1 pick=1 cur=1"
    );
    assert!(s.press("down").is_none());
    s.vm.set_held(Held::NONE);
    s.vm.settle();
    assert_eq!(
        run(&mut s, &[]),
        "rows A,B,Group+[Group+[C],D],E sel=2 pick=2 cur=2"
    );
}
