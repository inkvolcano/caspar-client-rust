//! Linked clones against the compiled original.
//!
//! `oracle/clone_sync` runs the original commands, `CloneGroupRegistry` and
//! `RundownWidgetHelper::setupCloneSupport`, unmodified, on the scripts in
//! `tests/golden/clone_sync.cases` and writes `clone_sync.golden`. This test
//! runs the same scripts on [`CloneSync`] with real rundowns, one per tab, and
//! must write the same bytes. A `read` is a paste that keeps clone links (what
//! opening a file does), `pass` is one [`CloneSync::pump`] over every tab.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use caspar_commands::key_value::KeyValueModel;
use caspar_commands::rundown_xml::{self, ItemData as XmlItem};
use caspar_commands::xml_writer::XmlWriter;
use caspar_commands::Command;
use caspar_rundown::item::ItemData;
use caspar_rundown::{
    CloneCommand, CloneSync, Item, ItemId, PasteOptions, Place, Rundown, RundownCommand,
};

#[derive(Clone, Debug, PartialEq)]
struct Row(Command);

impl caspar_rundown::Share for Row {
    fn copy_differs(&self) -> bool {
        self.0.copy_differs()
    }
}

impl RundownCommand for Row {
    fn channel(&self) -> i32 {
        self.0.base().channel()
    }
    fn set_channel_override(&mut self, channel: i32) {
        self.0.base_mut().set_channel_override(channel);
    }
    fn clear_channel_override(&mut self) {
        self.0.base_mut().clear_channel_override();
    }
    fn videolayer(&self) -> i32 {
        self.0.base().videolayer()
    }
    fn duration(&self) -> i32 {
        self.0.base().duration()
    }
    fn allow_gpi(&self) -> bool {
        self.0.base().allow_gpi()
    }
    fn disabled(&self) -> bool {
        self.0.base().disabled()
    }
    fn set_disabled(&mut self, disabled: bool) {
        self.0.base_mut().set_disabled(disabled);
    }
    fn clone_group_id(&self) -> &str {
        self.0.base().clone_group_id()
    }
    fn set_clone_group_id(&mut self, id: &str) {
        self.0.base_mut().set_clone_group_id(id);
    }
    fn trigger_bank(&self) -> i32 {
        self.0.base().trigger_bank()
    }
    fn set_trigger_bank(&mut self, bank: i32) {
        self.0.base_mut().set_trigger_bank(bank);
    }
    fn story_id(&self) -> &str {
        self.0.base().story_id()
    }
}

impl CloneCommand for Row {
    fn command(&self) -> &Command {
        &self.0
    }
    fn command_mut(&mut self) -> &mut Command {
        &mut self.0
    }
}

fn to_row(x: &XmlItem) -> ItemData<Row> {
    ItemData {
        item: Item::new(
            &x.item_type,
            &x.label,
            &x.name,
            &x.device_name,
            Row(x.command.clone()),
        )
        .into(),
        expanded: x.expanded,
        children: x.children.iter().map(to_row).collect(),
    }
}

struct Script {
    tabs: BTreeMap<u32, Rundown<Row>>,
    rows: Vec<Option<(u32, ItemId, String)>>,
    sync: CloneSync,
    out: String,
}

impl Script {
    fn new() -> Self {
        Script {
            tabs: BTreeMap::new(),
            rows: Vec::new(),
            sync: CloneSync::new(),
            out: String::new(),
        }
    }

    fn command(&mut self, index: usize) -> Option<&mut Command> {
        let (tab, id, _) = self.rows.get(index)?.as_ref()?;
        let rundown = self.tabs.get_mut(tab)?;
        Some(&mut rundown.tree_mut().command_mut(*id).0)
    }

    fn pass(&mut self) {
        let mut rundowns: Vec<&mut Rundown<Row>> = self.tabs.values_mut().collect();
        self.sync.pump(&mut rundowns);
        assert!(self.sync.take_warnings().is_empty());
        self.out.push_str("pass\n");
        for (index, row) in self.rows.iter().enumerate() {
            let Some((tab, id, item_type)) = row else {
                continue;
            };
            let command = &self.tabs[tab].tree().command(*id).0;
            let mut writer = XmlWriter::to_string_target();
            writer.write_start_element("item");
            command.write_properties(&mut writer);
            writer.write_end_element();
            let _ = writeln!(self.out, "  {index} {item_type} {}", writer.into_string());
        }
    }

    fn step(&mut self, line: &str) -> bool {
        let mut parts = line.splitn(4, ' ');
        let op = parts.next().unwrap_or("");
        if op == "pass" {
            self.pass();
            return true;
        }
        if op == "read" {
            let tab: u32 = parts.next().unwrap().parse().unwrap();
            let item_type = parts.next().unwrap().to_string();
            let inner = parts.next().unwrap_or("");
            let xml = format!("<items><item><type>{item_type}</type>{inner}</item></items>");
            let read = rundown_xml::read_items(&xml);
            assert!(read.error.is_none(), "{xml}: {:?}", read.error);
            let rundown = self.tabs.entry(tab).or_default();
            rundown.set_current(None);
            let before: Vec<ItemId> = rundown.tree().all();
            let options = PasteOptions {
                preserve_clone_links: true,
                ..PasteOptions::default()
            };
            rundown.paste(&[to_row(&read.items[0])], Place::AfterCurrent, options);
            let id = *rundown
                .tree()
                .all()
                .iter()
                .find(|id| !before.contains(id))
                .unwrap();
            self.rows.push(Some((tab, id, item_type)));
            return true;
        }

        let index: usize = parts.next().unwrap_or("").parse().unwrap_or(usize::MAX);
        let arg = parts.collect::<Vec<_>>().join(" ");
        if op == "destroy" {
            let Some(Some((tab, id, _))) = self.rows.get(index).cloned() else {
                return false;
            };
            let rundown = self.tabs.get_mut(&tab).unwrap();
            rundown.select(Some(id), &[id]);
            rundown.remove_selected_items();
            self.rows[index] = None;
            return true;
        }
        let Some(command) = self.command(index) else {
            return false;
        };
        match (op, command) {
            ("channel", c) => c.base_mut().set_channel(arg.parse().unwrap()),
            ("templatename", Command::Template(c)) => c.set_template_name(&arg),
            ("templatedata", Command::Template(c)) => c.set_template_data_models(
                arg.split(';')
                    .map(|pair| {
                        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                        KeyValueModel::new(k, v)
                    })
                    .collect(),
            ),
            ("volume", Command::Volume(c)) => c.set_volume(arg.parse().unwrap()),
            ("link", c) => c.base_mut().set_clone_group_id(&arg),
            ("unlink", c) => c.base_mut().set_clone_group_id(""),
            _ => return false,
        }
        true
    }
}

fn run(cases: &str) -> String {
    let mut out = String::new();
    let mut script = Script::new();
    for line in cases.split('\n') {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with("=== ") {
            out.push_str(&script.out);
            script = Script::new();
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let _ = writeln!(script.out, "> {line}");
        if !script.step(line) {
            script.out.push_str("bad step\n");
        }
    }
    out.push_str(&script.out);
    out
}

#[test]
fn clone_sync_matches_the_original() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let cases = std::fs::read_to_string(dir.join("clone_sync.cases")).unwrap();
    let golden = std::fs::read_to_string(dir.join("clone_sync.golden")).unwrap();
    let port = run(&cases);
    if port != golden {
        let at = port
            .lines()
            .zip(golden.lines())
            .position(|(a, b)| a != b)
            .unwrap_or(port.lines().count().min(golden.lines().count()));
        panic!(
            "line {}:\n port:     {:?}\n original: {:?}",
            at + 1,
            port.lines().nth(at),
            golden.lines().nth(at)
        );
    }
}

// ------------------------------------------------- the rundown's own paths

fn read(rundown: &mut Rundown<Row>, rows: &[&str]) {
    let xml: String = rows
        .iter()
        .map(|r| format!("<item><type>TEMPLATE</type>{r}</item>"))
        .collect();
    let read = rundown_xml::read_items(&format!("<items>{xml}</items>"));
    let items: Vec<_> = read.items.iter().map(to_row).collect();
    let options = PasteOptions {
        preserve_clone_links: true,
        ..PasteOptions::default()
    };
    rundown.set_current(None);
    rundown.paste(&items, Place::AfterCurrent, options);
}

fn template(rundown: &Rundown<Row>, id: ItemId) -> &caspar_commands::commands::TemplateCommand {
    match &rundown.tree().command(id).0 {
        Command::Template(c) => c,
        _ => panic!("not a template"),
    }
}

fn pump(
    sync: &mut CloneSync,
    rundown: &mut Rundown<Row>,
) -> Vec<caspar_rundown::clone_sync::RowSignals> {
    sync.pump(&mut [rundown])
}

const DATA: &str =
    "<templatedata><componentdata><id>f0</id><value>x</value></componentdata></templatedata>";

// difference: commands/reading-template-http-rows-replaces-rows-there
#[test]
fn create_linked_clone_links_without_a_sync_and_edits_then_reach_the_copy() {
    let mut sync = CloneSync::new();
    let mut rundown: Rundown<Row> = Rundown::default();
    rundown.set_uuid_source(|| "g".to_string());
    read(&mut rundown, &[DATA]);
    pump(&mut sync, &mut rundown);
    let source = rundown.tree().all()[0];

    rundown.select(Some(source), &[source]);
    let copy = rundown.create_linked_clone().unwrap();
    pump(&mut sync, &mut rundown);
    assert_eq!(
        sync.members("g"),
        &[(rundown.id(), source), (rundown.id(), copy)]
    );
    assert_eq!(template(&rundown, copy).template_data_models().len(), 1);

    rundown
        .tree_mut()
        .command_mut(source)
        .0
        .base_mut()
        .set_channel(3);
    let signals = pump(&mut sync, &mut rundown);
    assert!(signals
        .iter()
        .any(|((_, id), names)| *id == source && names.contains(&"propertyChanged")));
    assert_eq!(template(&rundown, copy).channel(), 3);
    // The sync replaces the copy's data rows (nick's decision Q2a; the
    // original appended them, known issue 29).
    assert_eq!(template(&rundown, copy).template_data_models().len(), 1);
    assert_eq!(template(&rundown, source).template_data_models().len(), 1);
}

#[test]
fn unlinking_one_of_two_dissolves_the_group() {
    let mut sync = CloneSync::new();
    let mut rundown: Rundown<Row> = Rundown::default();
    read(
        &mut rundown,
        &[
            "<clonegroupid>g</clonegroupid>",
            "<clonegroupid>g</clonegroupid>",
        ],
    );
    pump(&mut sync, &mut rundown);
    let rows = rundown.tree().all();
    rundown.select(Some(rows[0]), &[rows[0]]);
    assert!(rundown.unlink_clone());
    pump(&mut sync, &mut rundown);
    assert_eq!(sync.group_ids().count(), 0);
    assert_eq!(rundown.tree().command(rows[1]).clone_group_id(), "");
}

#[test]
fn a_plain_paste_of_a_clone_does_not_join_its_group() {
    let mut sync = CloneSync::new();
    let mut rundown: Rundown<Row> = Rundown::default();
    read(
        &mut rundown,
        &[
            "<clonegroupid>g</clonegroupid>",
            "<clonegroupid>g</clonegroupid>",
        ],
    );
    pump(&mut sync, &mut rundown);
    let rows = rundown.tree().all();
    rundown.select(Some(rows[0]), &[rows[0]]);
    let copied = rundown.copy_selected_items();
    rundown.paste(&copied.items, Place::AfterCurrent, PasteOptions::default());
    pump(&mut sync, &mut rundown);
    assert_eq!(sync.members("g").len(), 2);
    assert_eq!(rundown.tree().all().len(), 3);
}

#[test]
fn undo_rebuilds_the_group_from_the_new_rows() {
    let mut sync = CloneSync::new();
    let mut rundown: Rundown<Row> = Rundown::default();
    read(
        &mut rundown,
        &[
            "<clonegroupid>g</clonegroupid>",
            "<clonegroupid>g</clonegroupid>",
        ],
    );
    pump(&mut sync, &mut rundown);
    read(&mut rundown, &["<clonegroupid>g</clonegroupid>"]);
    pump(&mut sync, &mut rundown);
    assert_eq!(sync.members("g").len(), 3);

    assert!(rundown.undo());
    pump(&mut sync, &mut rundown);
    let rows: Vec<_> = rundown
        .tree()
        .all()
        .into_iter()
        .map(|id| (rundown.id(), id))
        .collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(sync.members("g"), rows.as_slice());
    for (_, id) in rows {
        assert_eq!(rundown.tree().command(id).clone_group_id(), "g");
    }
}

#[test]
fn clones_in_two_rundowns_stay_linked_and_a_closed_rundown_leaves() {
    let mut sync = CloneSync::new();
    let mut one: Rundown<Row> = Rundown::default();
    let mut two: Rundown<Row> = Rundown::default();
    read(&mut one, &["<clonegroupid>g</clonegroupid>"]);
    read(&mut two, &["<clonegroupid>g</clonegroupid>"]);
    sync.pump(&mut [&mut one, &mut two]);
    let a = one.tree().all()[0];
    let b = two.tree().all()[0];
    one.tree_mut().command_mut(a).0.base_mut().set_channel(4);
    sync.pump(&mut [&mut one, &mut two]);
    assert_eq!(two.tree().command(b).0.base().channel(), 4);

    // Closing the first rundown leaves the second's row alone in the group.
    sync.pump(&mut [&mut two]);
    assert_eq!(two.tree().command(b).clone_group_id(), "");
}

#[test]
fn a_pump_tells_whether_it_synced_a_group() {
    // A sync of rows read from XML hands on no signals; `synced` is what
    // tells the window the siblings in other tabs changed.
    let mut sync = CloneSync::new();
    let mut one: Rundown<Row> = Rundown::default();
    let mut two: Rundown<Row> = Rundown::default();
    read(&mut one, &["<clonegroupid>g</clonegroupid>"]);
    read(&mut two, &["<clonegroupid>g</clonegroupid>"]);
    sync.pump(&mut [&mut one, &mut two]);
    sync.pump(&mut [&mut one, &mut two]);
    assert!(!sync.synced(), "nothing changed");
    let a = one.tree().all()[0];
    one.tree_mut().command_mut(a).0.base_mut().set_channel(4);
    sync.pump(&mut [&mut one, &mut two]);
    assert!(sync.synced());
    sync.pump(&mut [&mut one, &mut two]);
    assert!(!sync.synced());
}
