//! Helpers for this crate's tests: a line-based stand-in for rundown XML on
//! `BasicCommand`, a host, and short ways to fill and read a workspace.
//!
//! The stand-in format is `items` on the first line, then optionally
//! `remote=true`, then one row per line as `TYPE label`, indented two spaces
//! per level, with `clone=<id>`, `note=<text>` and `expanded` after the
//! label. A line `!bad` is a row whose values cannot be read.

use caspar_core::Event;
use caspar_rundown::basic::make;
use caspar_rundown::item::types;
use caspar_rundown::{BasicCommand, Host, Item, ItemData, ItemId, TriggerBanks};

use crate::clipboard::MemoryClipboard;
use crate::codec::{Document, XmlCodec};
use crate::tab::TabId;
use crate::workspace::{Out, Workspace};

pub type W = Workspace<BasicCommand>;

pub struct TextCodec;

fn write_rows(items: &[ItemData<BasicCommand>], depth: usize, out: &mut String) {
    for data in items {
        out.push_str(&"  ".repeat(depth));
        out.push_str(&data.item.type_name);
        out.push(' ');
        out.push_str(&data.item.label);
        if !data.item.command.clone_group_id.is_empty() {
            out.push_str(&format!(" clone={}", data.item.command.clone_group_id));
        }
        if !data.item.command.note.is_empty() {
            out.push_str(&format!(" note={}", data.item.command.note));
        }
        if data.expanded {
            out.push_str(" expanded");
        }
        out.push('\n');
        write_rows(&data.children, depth + 1, out);
    }
}

impl XmlCodec<BasicCommand> for TextCodec {
    fn read(&self, xml: &str) -> Result<Document<BasicCommand>, String> {
        let mut lines = xml.lines();
        if lines.next() != Some("items") {
            return Err("there is no <items> element, so this is not rundown data".to_string());
        }
        let mut document = Document::default();
        // (depth, row) in reading order, folded into a tree afterwards.
        let mut rows: Vec<(usize, ItemData<BasicCommand>)> = Vec::new();
        for line in lines {
            if let Some(value) = line.strip_prefix("remote=") {
                document.allow_remote_triggering = Some(value == "true");
                continue;
            }
            if line.starts_with("hardout=") {
                continue;
            }
            if line.trim() == "!bad" {
                document.error = Some("conversion of data to type \"int\" failed".to_string());
                break;
            }
            let depth = (line.len() - line.trim_start().len()) / 2;
            let mut words = line.split_whitespace();
            let type_name = words.next().unwrap_or_default();
            let label = words.next().unwrap_or_default();
            let mut item = if type_name == types::GROUP {
                make::group(label)
            } else {
                make::item(type_name, label)
            };
            let mut expanded = false;
            for word in words {
                if let Some(id) = word.strip_prefix("clone=") {
                    item.command.clone_group_id = id.to_string();
                } else if let Some(note) = word.strip_prefix("note=") {
                    item.command.note = note.to_string();
                } else if word == "expanded" {
                    expanded = true;
                }
            }
            rows.push((
                depth,
                ItemData {
                    item: item.into(),
                    expanded,
                    children: Vec::new(),
                },
            ));
        }
        fn fold(
            rows: &mut std::iter::Peekable<std::vec::IntoIter<(usize, ItemData<BasicCommand>)>>,
            depth: usize,
        ) -> Vec<ItemData<BasicCommand>> {
            let mut out = Vec::new();
            while let Some((d, _)) = rows.peek() {
                if *d < depth {
                    break;
                }
                let (_, mut data) = rows.next().expect("peeked");
                data.children = fold(rows, depth + 1);
                out.push(data);
            }
            out
        }
        document.items = fold(&mut rows.into_iter().peekable(), 0);
        Ok(document)
    }

    fn write_items(&self, items: &[ItemData<BasicCommand>]) -> String {
        let mut out = String::from("items\n");
        write_rows(items, 0, &mut out);
        out
    }

    fn write_rundown(
        &self,
        items: &[ItemData<BasicCommand>],
        allow_remote_triggering: bool,
        hard_out: &str,
    ) -> Vec<u8> {
        let mut out = format!("items\nremote={allow_remote_triggering}\n");
        if !hard_out.is_empty() {
            out.push_str(&format!("hardout={hard_out}\n"));
        }
        write_rows(items, 0, &mut out);
        out.into_bytes()
    }
}

#[derive(Default)]
pub struct TestHost;

impl Host for TestHost {
    fn preview_channel(&self, _device: &str) -> i32 {
        0
    }
    fn is_channel_locked(&self, _device: &str, _channel: i32) -> bool {
        false
    }
    fn in_library(&self, _device: &str, _name: &str) -> bool {
        true
    }
    fn is_caspar_device(&self, _device: &str) -> bool {
        true
    }
    fn show_last_action(&self) -> bool {
        false
    }
    fn active_indicator_per_channel(&self) -> bool {
        true
    }
    fn autostep_mode(&self) -> bool {
        false
    }
    fn time_of_day_ms(&self) -> u32 {
        12 * 3600 * 1000
    }
}

/// A workspace on the text codec, with the clipboard it writes to. What the
/// constructor announced has been taken.
pub fn workspace() -> (W, MemoryClipboard) {
    let clipboard = MemoryClipboard::new();
    let mut workspace = Workspace::new(
        Box::new(TextCodec),
        Box::new(clipboard.clone()),
        TriggerBanks::new(),
    );
    workspace.take_out();
    (workspace, clipboard)
}

/// Appends top level movies with these labels to a tab and makes the first
/// one current.
pub fn fill(workspace: &mut W, tab: TabId, labels: &[&str]) -> Vec<ItemId> {
    let entry = workspace.tab_mut(tab).expect("tab");
    let ids: Vec<ItemId> = labels
        .iter()
        .map(|label| entry.rundown.tree_mut().append(None, make::movie(label)))
        .collect();
    entry.rundown.set_current(ids.first().copied());
    ids
}

pub fn append(workspace: &mut W, tab: TabId, item: Item<BasicCommand>) -> ItemId {
    workspace
        .tab_mut(tab)
        .expect("tab")
        .rundown
        .tree_mut()
        .append(None, item)
}

/// The top level labels of a tab's rundown.
pub fn labels(workspace: &W, tab: TabId) -> Vec<String> {
    let tree = workspace.tab(tab).expect("tab").rundown.tree();
    tree.top_level()
        .iter()
        .map(|&id| tree.item(id).label.clone())
        .collect()
}

pub fn label(workspace: &W, tab: TabId, item: Option<ItemId>) -> String {
    let tree = workspace.tab(tab).expect("tab").rundown.tree();
    item.map(|id| tree.item(id).label.clone())
        .unwrap_or_default()
}

/// The signal names of the events in a list of outputs.
pub fn fired(out: &[Out]) -> Vec<&'static str> {
    out.iter()
        .filter_map(|o| match o {
            Out::Fire(event) => Some(event.name()),
            _ => None,
        })
        .collect()
}

pub fn events(out: &[Out]) -> Vec<Event> {
    out.iter()
        .filter_map(|o| match o {
            Out::Fire(event) => Some(event.clone()),
            _ => None,
        })
        .collect()
}
