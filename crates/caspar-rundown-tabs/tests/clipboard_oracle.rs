//! The clipboard text of Copy and Save as Preset, and the clone links of
//! Paste as Linked Clones, against the original's own functions (work item
//! 221).
//!
//! `tests/golden/clipboard.golden` is written by
//! `oracle/rundown_tabs/clipboard_oracle` (`oracle/rundown_tabs/build.sh`):
//! `RundownTreeBaseWidget::copySelectedItems`, `writeProperties` and
//! `pasteAsLinkedClones` cut out of the C++ source unchanged, run on the
//! cases of `tests/golden/clipboard.cases` (written by
//! `oracle/rundown_tabs/gen_cases.py` from the rundown compatibility corpus)
//! with the rows selected in the order the case names them.
//!
//! - `copy`: the clipboard text must be the original's, byte for byte. Save
//!   as Preset stores exactly that text (`saveAsPreset` inserts
//!   `clipboard()->text()`), which is checked too.
//! - `linked`: the clone group id every source row ends up with, and the ids
//!   the pasted rows carry, in order. Ids are fresh UUIDs on both sides, so
//!   they are compared by order of first appearance. The original rewrites
//!   the clipboard with Boost's `write_xml` before pasting; the port does not
//!   rewrite the text (DIFFERENCES.md, "Paste as Linked Clones rewrites the
//!   clipboard in the copy format"), so only the ids are compared.

use caspar_rundown::{ItemId, TriggerBanks};
use caspar_rundown_tabs::clipboard::MemoryClipboard;
use caspar_rundown_tabs::{CommandCodec, PresetStore, SystemClipboard, Workspace};

const CASES: &str = include_str!("golden/clipboard.cases");
const GOLDEN: &str = include_str!("golden/clipboard.golden");

struct Case {
    name: String,
    op: String,
    rows: Vec<String>,
    rundown: String,
}

/// `=== <name> <op> <row>...` followed by the text up to the next header.
fn sections(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.split('\n') {
        if let Some(header) = line.strip_prefix("=== ") {
            out.push((header.to_string(), String::new()));
        } else if let Some((_, body)) = out.last_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    out
}

fn cases() -> Vec<Case> {
    sections(CASES)
        .into_iter()
        .map(|(header, body)| {
            let mut words = header.split(' ').filter(|w| !w.is_empty());
            Case {
                name: words.next().unwrap().to_string(),
                op: words.next().unwrap().to_string(),
                rows: words.map(str::to_string).collect(),
                rundown: body.trim_end_matches('\n').to_string(),
            }
        })
        .collect()
}

fn golden(name: &str) -> String {
    sections(GOLDEN)
        .into_iter()
        .find(|(header, _)| header.split(' ').next() == Some(name))
        .unwrap_or_else(|| panic!("{name} is not in golden/clipboard.golden"))
        .1
}

/// Ids by order of first appearance; empty stays empty.
#[derive(Default)]
struct Masks(Vec<String>);

impl Masks {
    fn mask(&mut self, id: &str) -> String {
        // Not a UUID, or already masked by the oracle.
        if !is_uuid(id) {
            return id.to_string();
        }
        let at = match self.0.iter().position(|seen| seen == id) {
            Some(at) => at,
            None => {
                self.0.push(id.to_string());
                self.0.len() - 1
            }
        };
        format!("uuid-{}", at + 1)
    }
}

/// `QUuid::toString(WithoutBraces)`.
fn is_uuid(id: &str) -> bool {
    let parts: Vec<&str> = id.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(part, len)| part.len() == len && part.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn workspace() -> (Workspace<caspar_commands::Command>, MemoryClipboard) {
    let clipboard = MemoryClipboard::new();
    let workspace = Workspace::new(
        Box::new(CommandCodec),
        Box::new(clipboard.clone()),
        TriggerBanks::default(),
    );
    (workspace, clipboard)
}

#[derive(Default)]
struct Presets(Vec<(String, String)>);

impl PresetStore for Presets {
    fn insert_preset(&mut self, name: &str, value: &str) {
        self.0.push((name.to_string(), value.to_string()));
    }
}

/// Rows by position: "1" the second top level row, "1.0" the first row in it.
fn row_at(rundown: &caspar_rundown::Rundown<caspar_commands::Command>, path: &str) -> ItemId {
    let mut parent = None;
    let mut row = None;
    for index in path.split('.') {
        let index: usize = index.parse().unwrap();
        let id = rundown.tree().children(parent)[index];
        row = Some(id);
        parent = Some(id);
    }
    row.unwrap()
}

/// Every row in document order, with its position.
fn positions(
    rundown: &caspar_rundown::Rundown<caspar_commands::Command>,
    parent: Option<ItemId>,
    prefix: &str,
    out: &mut Vec<(String, ItemId)>,
) {
    for (i, &id) in rundown.tree().children(parent).iter().enumerate() {
        let path = if prefix.is_empty() {
            i.to_string()
        } else {
            format!("{prefix}.{i}")
        };
        out.push((path.clone(), id));
        positions(rundown, Some(id), &path, out);
    }
}

/// The clone group id of every row the original's rewritten clipboard
/// pastes (rows, then the rows inside a group), read as `pasteXml` reads it.
/// `uuid-N` stands where the golden file masked a UUID.
fn clone_ids_in(text: &str) -> Vec<String> {
    use caspar_rundown::RundownCommand;
    use caspar_rundown_tabs::XmlCodec;
    fn walk(items: &[caspar_rundown::ItemData<caspar_commands::Command>], out: &mut Vec<String>) {
        for data in items {
            out.push(data.item.command.clone_group_id().to_string());
            walk(&data.children, out);
        }
    }
    let document = CommandCodec
        .read(text)
        .expect("the original's rewritten clipboard reads");
    let mut ids = Vec::new();
    walk(&document.items, &mut ids);
    ids
}

#[test]
fn copy_and_save_as_preset_write_the_originals_text() {
    let mut failures = Vec::new();
    for case in cases().into_iter().filter(|case| case.op == "copy") {
        let (mut ws, clipboard) = workspace();
        let tab = ws.active_tab().unwrap();
        let rundown = &mut ws.tab_mut(tab).unwrap().rundown;
        rundown.open_xml(&case.rundown).unwrap();
        let rows: Vec<ItemId> = case.rows.iter().map(|path| row_at(rundown, path)).collect();
        rundown.select(rows.first().copied(), &rows);

        // Save as Preset: the copy, then the name dialog's answer.
        ws.save_as_preset(tab);
        let mut presets = Presets::default();
        ws.finish_save_as_preset("p", &mut presets);
        let text = clipboard.text();

        let golden = golden(&case.name);
        let expected = golden
            .strip_prefix("--- clipboard\n")
            .unwrap()
            .strip_suffix('\n')
            .unwrap();
        if text != expected {
            let path = std::env::temp_dir().join(format!("clipboard.{}.rust.xml", case.name));
            std::fs::write(&path, &text).unwrap();
            failures.push(format!("{}: differs, see {}", case.name, path.display()));
        }
        assert_eq!(presets.0, vec![("p".to_string(), text)], "{}", case.name);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn paste_as_linked_clones_links_as_the_original() {
    for case in cases().into_iter().filter(|case| case.op == "linked") {
        let (mut ws, _clipboard) = workspace();
        let tab = ws.active_tab().unwrap();
        let rundown = &mut ws.tab_mut(tab).unwrap().rundown;
        rundown.open_xml(&case.rundown).unwrap();
        let mut before = Vec::new();
        positions(rundown, None, "", &mut before);
        let rows: Vec<ItemId> = case.rows.iter().map(|path| row_at(rundown, path)).collect();
        // No current row: the paste goes to the end, outside any group.
        rundown.select(None, &rows);

        assert!(ws.copy_selected_items(tab), "{}", case.name);
        let pasted = ws.paste_as_linked_clones(tab);

        let golden = golden(&case.name);
        let mut lines = golden.lines();
        assert_eq!(
            lines.next(),
            Some(format!("pasted {pasted}").as_str()),
            "{}",
            case.name
        );

        let rundown = &ws.tab(tab).unwrap().rundown;
        let mut masks = Masks::default();
        let mut got = Vec::new();
        for (path, id) in &before {
            let clone = rundown
                .tree()
                .item(*id)
                .command
                .clone_group_id()
                .to_string();
            got.push(format!("source {path} {}", masks.mask(&clone)));
        }
        let expected: Vec<&str> = golden
            .lines()
            .skip(1)
            .take_while(|line| line.starts_with("source "))
            .collect();
        let got_lines: Vec<String> = got.iter().map(|l| l.trim_end().to_string()).collect();
        let expected: Vec<String> = expected.iter().map(|l| l.trim_end().to_string()).collect();
        assert_eq!(got_lines, expected, "{}: source rows", case.name);

        // The rows the paste added, in document order.
        let mut after = Vec::new();
        positions(rundown, None, "", &mut after);
        let known: Vec<ItemId> = before.iter().map(|(_, id)| *id).collect();
        let pasted_ids: Vec<String> = after
            .iter()
            .filter(|(_, id)| !known.contains(id))
            .map(|(_, id)| {
                let clone = rundown
                    .tree()
                    .item(*id)
                    .command
                    .clone_group_id()
                    .to_string();
                masks.mask(&clone)
            })
            .collect();
        let linked = golden.split_once("--- linked\n").unwrap().1;
        // The golden file already shows uuid-N for UUIDs.
        let expected_ids = clone_ids_in(linked);
        assert_eq!(pasted_ids, expected_ids, "{}: pasted rows", case.name);
    }
}
