//! Absorb and Extract Transforms against the compiled original.
//!
//! `oracle/rundown_transforms` runs the original `absorbTransforms` and
//! `extractTransforms`, unmodified, on every rundown in
//! `tests/golden/transforms.cases` and writes `transforms.golden`. This test
//! runs the port on the same cases with `caspar-commands`' `Command` and must
//! write the same bytes.
//!
//! Cases named `differs-*` are where the port departs from the original on
//! purpose (DIFFERENCES.md). The original's output is still recorded in
//! `transforms.golden`; the port's, checked by hand, is in
//! `transforms.port.golden`.

use caspar_commands::item_types;
use caspar_commands::rundown_xml::{self, ItemData as XmlItem};
use caspar_commands::Command;
use caspar_rundown::item::ItemData;
use caspar_rundown::{Effect, Item, Rundown, RundownCommand, Transform, TransformCommand};
use std::fmt::Write as _;
use std::path::PathBuf;

/// A rundown row as the C++ widget holds it: the command, and the colour and
/// timecode the widget keeps beside it.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    command: Command,
    color: String,
    timecode: String,
}

impl caspar_rundown::Share for Row {
    fn copy_differs(&self) -> bool {
        self.command.copy_differs()
    }
}

impl RundownCommand for Row {
    fn channel(&self) -> i32 {
        self.command.base().channel()
    }
    fn set_channel_override(&mut self, channel: i32) {
        self.command.base_mut().set_channel_override(channel);
    }
    fn clear_channel_override(&mut self) {
        self.command.base_mut().clear_channel_override();
    }
    fn videolayer(&self) -> i32 {
        self.command.base().videolayer()
    }
    fn duration(&self) -> i32 {
        self.command.base().duration()
    }
    fn allow_gpi(&self) -> bool {
        self.command.base().allow_gpi()
    }
    fn disabled(&self) -> bool {
        self.command.base().disabled()
    }
    fn set_disabled(&mut self, disabled: bool) {
        self.command.base_mut().set_disabled(disabled);
    }
    fn clone_group_id(&self) -> &str {
        self.command.base().clone_group_id()
    }
    fn set_clone_group_id(&mut self, id: &str) {
        self.command.base_mut().set_clone_group_id(id);
    }
    fn trigger_bank(&self) -> i32 {
        self.command.base().trigger_bank()
    }
    fn set_trigger_bank(&mut self, bank: i32) {
        self.command.base_mut().set_trigger_bank(bank);
    }
    fn story_id(&self) -> &str {
        self.command.base().story_id()
    }
}

impl TransformCommand for Row {
    fn transform_value(&self, item_type: &str) -> Option<Transform> {
        self.command.transform_value(item_type)
    }
    fn has_embedded_transforms(&self, item_type: &str) -> bool {
        self.command.has_embedded_transforms(item_type)
    }
    fn has_any_transform(&self) -> bool {
        self.command.has_any_transform()
    }
    fn absorb_transform(&mut self, value: &Transform) {
        self.command.absorb_transform(value);
    }
    fn take_extractable_transforms(&mut self) -> Vec<Transform> {
        self.command.take_extractable_transforms()
    }
    fn transform_row(
        item_type: &str,
        value: Option<&Transform>,
        channel: i32,
        videolayer: i32,
    ) -> Option<Self> {
        Some(Row {
            command: Command::transform_row(item_type, value, channel, videolayer)?,
            color: item_types::default_color(item_type).to_string(),
            timecode: String::new(),
        })
    }
}

fn to_row(x: &XmlItem) -> ItemData<Row> {
    let item = Item::new(
        &x.item_type,
        &x.label,
        &x.name,
        &x.device_name,
        Row {
            command: x.command.clone(),
            color: x.color.clone(),
            timecode: x.timecode.clone(),
        },
    );
    ItemData {
        item: item.into(),
        expanded: x.expanded,
        children: x.children.iter().map(to_row).collect(),
    }
}

fn to_xml(d: &ItemData<Row>) -> XmlItem {
    XmlItem {
        item_type: d.item.type_name.clone(),
        device_name: d.item.device_name.clone(),
        label: d.item.label.clone(),
        name: d.item.name.clone(),
        color: d.item.command.color.clone(),
        timecode: d.item.command.timecode.clone(),
        expanded: d.expanded,
        command: d.item.command.command.clone(),
        children: d.children.iter().map(to_xml).collect(),
    }
}

/// The oracle's `show`.
fn show(text: &str) -> String {
    let mut shown = String::from("[");
    for c in text.chars() {
        match c {
            '\\' => shown.push_str("\\\\"),
            '\r' => shown.push_str("\\r"),
            '\n' => shown.push_str("\\n"),
            '\t' => shown.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(shown, "\\x{:02x}", c as u32);
            }
            c => shown.push(c),
        }
    }
    shown.push(']');
    shown
}

/// The oracle's `documents` (no escaped documents in these cases).
fn documents(text: &str) -> Vec<(String, String)> {
    let mut docs: Vec<(String, String, bool)> = Vec::new();
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    for line in lines {
        if let Some(name) = line.strip_prefix("=== ") {
            docs.push((name.to_string(), String::new(), false));
            continue;
        }
        let Some(doc) = docs.last_mut() else { continue };
        if doc.2 {
            doc.1.push('\n');
        }
        doc.1.push_str(line);
        doc.2 = true;
    }
    docs.into_iter().map(|(n, t, _)| (n, t)).collect()
}

/// One case, written the way transforms_oracle writes it.
fn run_case(name: &str, text: &str) -> String {
    let mut out = format!("=== {name}\n");
    let header: Vec<&str> = name.split(' ').collect();
    let (op, path) = (header[1], header[2]);

    let read = rundown_xml::read_items(text);
    if let Some(error) = read.error {
        let _ = writeln!(out, "error {}", show(&error));
        return out;
    }
    let mut rundown: Rundown<Row> = Rundown::default();
    for row in &read.items {
        let end = rundown.tree().child_count(None);
        rundown.tree_mut().insert_data(None, end, &to_row(row), 2);
    }
    if path != "-" {
        let mut parent = None;
        let mut at = None;
        for index in path.split('.') {
            let id = rundown.tree().children(parent)[index.parse::<usize>().unwrap()];
            parent = Some(id);
            at = Some(id);
        }
        rundown.set_current(at);
    }
    rundown.take_effects();

    match op {
        "absorb" => {
            rundown.absorb_transforms();
        }
        "extract" => {
            rundown.extract_transforms();
        }
        other => panic!("unknown operation {other}"),
    }
    for effect in rundown.take_effects() {
        if let Effect::Statusbar { message, .. } = effect {
            let _ = writeln!(out, "status {}", show(&message));
        }
    }

    let items: Vec<XmlItem> = rundown.tree().snapshot().iter().map(to_xml).collect();
    let saved =
        rundown_xml::serialise_rundown(&items, read.allow_remote_triggering.unwrap_or(false), "");
    let _ = write!(out, "--- saved\n{}\n", String::from_utf8(saved).unwrap());
    out
}

fn golden(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Splits a golden file into its cases, by header line.
fn cases_of(text: &str) -> Vec<(String, String)> {
    let mut cases: Vec<(String, String)> = Vec::new();
    for chunk in text.split_inclusive('\n') {
        if let Some(name) = chunk.strip_prefix("=== ") {
            cases.push((name.trim_end().to_string(), String::new()));
        }
        if let Some(case) = cases.last_mut() {
            case.1.push_str(chunk);
        }
    }
    cases
}

// difference: rundown/extract-transforms-keeps-what-cannot-make
// difference: rundown/extracted-fill-keeps-mipmap
// difference: rundown/extract-transforms-status-line-counts-commit
// difference: rundown/rows-extract-makes-read-volume-saturation
#[test]
fn transforms_match_the_original() {
    let original = cases_of(&golden("transforms.golden"));
    let port = cases_of(&golden("transforms.port.golden"));
    let docs = documents(&golden("transforms.cases"));
    assert_eq!(docs.len(), original.len(), "cases and golden disagree");

    let mut failures = Vec::new();
    let mut port_out = String::new();
    for ((name, text), (golden_name, expected)) in docs.iter().zip(&original) {
        assert_eq!(name, golden_name);
        let actual = run_case(name, text);
        if name.starts_with("differs-") {
            // The original's own result must still be what the oracle says
            // and differ from the port's; the port's is checked below.
            assert_ne!(&actual, expected, "{name} no longer differs");
            port_out.push_str(&actual);
            let want = port
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, t)| t.as_str())
                .unwrap_or("(missing from transforms.port.golden)\n");
            if actual != want {
                failures.push(format!("{name} (port)\n--- want\n{want}--- got\n{actual}"));
            }
        } else if &actual != expected {
            failures.push(format!("{name}\n--- want\n{expected}--- got\n{actual}"));
        }
    }
    if std::env::var_os("BLESS_PORT").is_some() {
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/transforms.port.golden");
        std::fs::write(path, &port_out).unwrap();
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
