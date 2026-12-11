//! The rundown file and clipboard format: the `<items>` document and the
//! `<item>` wrapper around each command.
//!
//! In the original the wrapper is written and read by the row widgets
//! (`RundownTreeBaseWidget::readProperties`/`writeProperties`, `pasteXml`,
//! `serializeTree`, `copySelectedItems`, and `RundownTreeWidget::
//! serialiseRundown`); the commands write only what is inside. Here the rows
//! are [`ItemData`], so the format lives with the commands and has no widgets.
//!
//! What a row saves, in order: for a group `type`, `label`, `expanded`, the
//! command, `color` and its `items`; for anything else `type`, `devicename`,
//! `label`, `name`, the command, `color`, and for a movie `timecode`.
//!
//! Reading keeps the original's depth: top-level rows, the rows of a
//! top-level group, and the rows of a group inside that. A group nested
//! deeper is read without its rows. A top-level group must have an `<items>`
//! element; without one reading stops with `No such node (items)` after the
//! group itself was added, as the original's paste does.

use crate::item_types::{self, GROUP};
use crate::ptree::{self, Ptree, PtreeError};
use crate::xml_writer::XmlWriter;
use crate::Command;
use caspar_common::global::{color, rundown, xml_formatting};

/// One row of a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemData {
    /// The `Rundown::` type name, or `GROUP`.
    pub item_type: String,
    /// The library model's device name (not saved for groups).
    pub device_name: String,
    /// Label shown in the rundown.
    pub label: String,
    /// The library model's name (not saved for groups).
    pub name: String,
    /// The row's colour, as a stylesheet colour.
    pub color: String,
    /// A movie's timecode, kept by the movie widget; empty for other types.
    pub timecode: String,
    /// Whether a group is open in the tree.
    pub expanded: bool,
    /// The item's command: the settings it plays with.
    pub command: Command,
    /// A group's rows.
    pub children: Vec<ItemData>,
}

impl ItemData {
    /// A new row of a type, with the command's defaults and the colour the
    /// type's widget starts with. `None` for a type the client does not know.
    pub fn new(item_type: &str) -> Option<ItemData> {
        Some(ItemData {
            item_type: item_type.to_string(),
            device_name: String::new(),
            label: String::new(),
            name: String::new(),
            color: item_types::default_color(item_type).to_string(),
            timecode: String::new(),
            expanded: false,
            command: Command::for_item_type(item_type)?,
            children: Vec::new(),
        })
    }

    /// Whether it is group.
    pub fn is_group(&self) -> bool {
        self.item_type == GROUP
    }

    /// One `<item>` as `RundownTreeBaseWidget::readProperties` reads it,
    /// without its children. `Ok(None)` for an unknown type: the original
    /// crashes on one; the port skips it (see DIFFERENCES.md).
    pub fn read(pt: &Ptree) -> Result<Option<ItemData>, PtreeError> {
        let item_type = pt.get_str("type", "");
        let Some(mut item) = ItemData::new(&item_type) else {
            return Ok(None);
        };
        if item.is_group() {
            item.label = pt.get_str("label", "");
        } else {
            item.device_name = pt.get_str("devicename", "");
            item.label = pt.get_str("label", "");
            item.name = pt.get_str("name", "");
            // The widget is built from the library model before anything is
            // read, and its constructor names the command after the model.
            item.command.set_media_name(&item.name);
        }
        item.command.read_properties(pt)?;
        // Reading is not an edit: nobody has listened yet.
        item.command.take_signals();

        if item.item_type == rundown::MOVIE {
            item.color = pt.get_str("color", color::DEFAULT_TRANSPARENT_COLOR);
            item.timecode = pt.get_str("timecode", "");
        } else if pt.count("color") > 0 {
            item.color = pt.try_str("color")?;
        }
        Ok(Some(item))
    }

    /// `writeProperties` for this row and, for a group, its rows.
    pub fn write(&self, writer: &mut XmlWriter) {
        writer.write_start_element("item");
        writer.write_text_element("type", &self.item_type);
        if self.is_group() {
            writer.write_text_element("label", &self.label);
            writer.write_text_element("expanded", if self.expanded { "true" } else { "false" });
            self.command.write_properties(writer);
            writer.write_text_element("color", &self.color);
            writer.write_start_element("items");
            for child in &self.children {
                child.write(writer);
            }
            writer.write_end_element();
        } else {
            writer.write_text_element("devicename", &self.device_name);
            writer.write_text_element("label", &self.label);
            writer.write_text_element("name", &self.name);
            self.command.write_properties(writer);
            writer.write_text_element("color", &self.color);
            if self.item_type == rundown::MOVIE {
                writer.write_text_element("timecode", &self.timecode);
            }
        }
        writer.write_end_element();
    }
}

/// What reading a rundown or a paste gives.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReadItems {
    /// The rows read before any error, in order.
    pub items: Vec<ItemData>,
    /// `<allowremotetriggering>` of the `<items>` element, when it has one.
    pub allow_remote_triggering: Option<bool>,
    /// Why reading stopped early: the message the original shows.
    pub error: Option<String>,
}

/// The message for XML that has no `<items>` element.
pub const NOT_RUNDOWN_DATA: &str = "there is no <items> element, so this is not rundown data";

/// `RundownTreeBaseWidget::pasteXml`: the rows of a rundown or a paste.
pub fn read_items(xml: &str) -> ReadItems {
    let mut result = ReadItems::default();
    let pt = match ptree::read_xml(xml) {
        Ok(pt) => pt,
        Err(e) => {
            result.error = Some(e.to_string());
            return result;
        }
    };
    let Some(items) = pt.child("items") else {
        result.error = Some(NOT_RUNDOWN_DATA.to_string());
        return result;
    };
    if items.count("allowremotetriggering") > 0 {
        result.allow_remote_triggering = Some(items.get_bool("allowremotetriggering", false));
    }
    if let Err(e) = read_level(items, &mut result.items) {
        result.error = Some(e.to_string());
    }
    result
}

fn read_level(items: &Ptree, out: &mut Vec<ItemData>) -> Result<(), PtreeError> {
    for (key, value) in &items.children {
        if key != "item" {
            continue;
        }
        let Some(mut parent) = ItemData::read(value)? else {
            continue;
        };
        if !parent.is_group() {
            out.push(parent);
            continue;
        }
        parent.expanded = value.get_bool("expanded", false);
        // Added before its rows are read, so a failure below leaves it.
        out.push(parent);
        let parent = out.last_mut().expect("just pushed");
        for (key, child_value) in &value.get_child("items")?.children {
            if key != "item" {
                continue;
            }
            let Some(mut child) = ItemData::read(child_value)? else {
                continue;
            };
            if child.is_group() {
                child.expanded = child_value.get_bool("expanded", false);
                parent.children.push(child);
                let child = parent.children.last_mut().expect("just pushed");
                if let Some(grandchildren) = child_value.child("items") {
                    for (key, gc_value) in &grandchildren.children {
                        if key != "item" {
                            continue;
                        }
                        if let Some(gc) = ItemData::read(gc_value)? {
                            child.children.push(gc);
                        }
                    }
                }
            } else {
                parent.children.push(child);
            }
        }
    }
    Ok(())
}

fn write_document(
    mut writer: XmlWriter,
    head: impl FnOnce(&mut XmlWriter),
    items: &[ItemData],
) -> String {
    writer.write_start_document();
    writer.write_start_element("items");
    head(&mut writer);
    for item in items {
        item.write(&mut writer);
    }
    writer.write_end_element();
    writer.write_end_document();
    writer.into_string()
}

/// `RundownTreeWidget::serialiseRundown`: the bytes File > Save writes.
/// `hard_out` is written when it is not empty.
pub fn serialise_rundown(
    items: &[ItemData],
    allow_remote_triggering: bool,
    hard_out: &str,
) -> Vec<u8> {
    let writer = XmlWriter::to_bytes_target()
        .with_auto_formatting(xml_formatting::NUMBER_OF_SPACES as usize);
    write_document(
        writer,
        |w| {
            w.write_text_element(
                "allowremotetriggering",
                if allow_remote_triggering {
                    "true"
                } else {
                    "false"
                },
            );
            if !hard_out.is_empty() {
                w.write_text_element("hardout", hard_out);
            }
        },
        items,
    )
    .into_bytes()
}

/// `RundownTreeBaseWidget::serializeTree`: the undo snapshot, unformatted.
pub fn serialize_tree(items: &[ItemData]) -> String {
    write_document(XmlWriter::to_string_target(), |_| {}, items)
}

/// `pasteItemsAsLinkedClones` writing the clipboard back: `text` read with
/// `read_xml`, each top-level `<item>` under the first `<items>` and each
/// `<item>` directly inside one numbered in that order, `id(n)` put into its
/// `<clonegroupid>` where it gives one, and the whole written with Boost's
/// `write_xml` (no indentation; whitespace the text held between elements is
/// kept as Boost keeps it). `Err` where the original's `try` caught: the
/// text is not XML or has no `<items>`.
pub fn relink_clipboard(
    text: &str,
    mut id: impl FnMut(usize) -> Option<String>,
) -> Result<String, PtreeError> {
    let mut pt = ptree::read_xml(text)?;
    let Some((_, items)) = pt.children.iter_mut().find(|(k, _)| k == "items") else {
        return Err(PtreeError::NoSuchNode("items".to_string()));
    };
    let mut index = 0;
    for (key, item) in items.children.iter_mut() {
        if key != "item" {
            continue;
        }
        if let Some(id) = id(index) {
            item.put("clonegroupid", &id);
        }
        index += 1;
        if let Some((_, children)) = item.children.iter_mut().find(|(k, _)| k == "items") {
            for (key, child) in children.children.iter_mut() {
                if key != "item" {
                    continue;
                }
                if let Some(id) = id(index) {
                    child.put("clonegroupid", &id);
                }
                index += 1;
            }
        }
    }
    Ok(ptree::write_xml(&pt))
}

/// `copySelectedItems`: what goes on the clipboard for these rows.
pub fn copy_items(items: &[ItemData]) -> String {
    let writer = XmlWriter::to_string_target()
        .with_auto_formatting(xml_formatting::NUMBER_OF_SPACES as usize);
    write_document(writer, |_| {}, items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rundown_wide_remote_triggering_flag_is_read_only_when_written() {
        let read =
            |head: &str| read_items(&format!("<items>{head}</items>")).allow_remote_triggering;
        assert_eq!(read(""), None);
        assert_eq!(
            read("<allowremotetriggering>true</allowremotetriggering>"),
            Some(true)
        );
        assert_eq!(
            read("<allowremotetriggering>false</allowremotetriggering>"),
            Some(false)
        );
    }
}
