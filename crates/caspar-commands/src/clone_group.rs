//! `Core/CloneGroupRegistry`: commands linked as clones, so an edit to one is
//! copied to the others.
//!
//! The original is a global registry of command pointers that
//! `AbstractCommand::setCloneGroupId` and `QObject::destroyed` keep up to date.
//! Here commands are owned by the rundown, so the registry holds keys `K` that
//! the owner chooses (a row id, say) and reaches the commands through
//! [`Commands`]. The owner calls [`CloneGroupRegistry::set_clone_group_id`]
//! where the original calls `setCloneGroupId`, [`CloneGroupRegistry::register`]
//! for each command it reads from a file (reading sets the id), and
//! [`CloneGroupRegistry::unregister`] when it drops a command.

use crate::rundown_xml;
use crate::xml_writer::XmlWriter;
use crate::{ptree, Command};

/// How the registry reaches the commands it links.
pub trait Commands<K> {
    /// The item's command.
    fn command(&self, key: K) -> Option<&Command>;
    /// The item's command: the settings it plays with, for changing.
    fn command_mut(&mut self, key: K) -> Option<&mut Command>;
}

impl<K: Copy + Eq + std::hash::Hash> Commands<K> for std::collections::HashMap<K, Command> {
    fn command(&self, key: K) -> Option<&Command> {
        self.get(&key)
    }
    fn command_mut(&mut self, key: K) -> Option<&mut Command> {
        self.get_mut(&key)
    }
}

/// The groups, by id, each a set of members in the order they joined.
#[derive(Debug, Clone)]
pub struct CloneGroupRegistry<K> {
    groups: Vec<(String, Vec<K>)>,
    syncing: bool,
}

impl<K> Default for CloneGroupRegistry<K> {
    fn default() -> Self {
        CloneGroupRegistry {
            groups: Vec::new(),
            syncing: false,
        }
    }
}

impl<K: Copy + Eq> CloneGroupRegistry<K> {
    /// Creates a `CloneGroupRegistry` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    fn position(&self, group_id: &str) -> Option<usize> {
        self.groups.iter().position(|(id, _)| id == group_id)
    }

    /// `registerCommand`: adds the command to the group; an empty id or a
    /// command already in the group changes nothing.
    pub fn register(&mut self, group_id: &str, key: K) {
        if group_id.is_empty() {
            return;
        }
        let index = match self.position(group_id) {
            Some(index) => index,
            None => {
                // QMap keeps its keys sorted.
                let at = self
                    .groups
                    .iter()
                    .position(|(id, _)| qt_less(group_id, id))
                    .unwrap_or(self.groups.len());
                self.groups.insert(at, (group_id.to_string(), Vec::new()));
                at
            }
        };
        let members = &mut self.groups[index].1;
        if !members.contains(&key) {
            members.push(key);
        }
    }

    /// `unregisterCommand`, also what the original runs when a command is
    /// destroyed. A group left with one member dissolves: that member's clone
    /// group id is cleared. A group left empty is removed.
    pub fn unregister(&mut self, commands: &mut impl Commands<K>, key: K) {
        let mut i = 0;
        while i < self.groups.len() {
            self.groups[i].1.retain(|k| *k != key);
            match self.groups[i].1.len() {
                1 => {
                    let remaining = self.groups[i].1[0];
                    // Removed first, so the nested clear finds nothing.
                    self.groups.remove(i);
                    self.set_clone_group_id(commands, remaining, "");
                }
                0 => {
                    self.groups.remove(i);
                }
                _ => i += 1,
            }
        }
    }

    /// `AbstractCommand::setCloneGroupId`: leaves the old group, sets the id,
    /// and joins the new group when the id is not empty.
    pub fn set_clone_group_id(
        &mut self,
        commands: &mut impl Commands<K>,
        key: K,
        clone_group_id: &str,
    ) {
        let old = match commands.command(key) {
            Some(command) => command.clone_group_id().to_string(),
            None => return,
        };
        if !old.is_empty() && old != clone_group_id {
            self.unregister(commands, key);
        }
        if let Some(command) = commands.command_mut(key) {
            command.set_clone_group_id(clone_group_id);
        }
        if !clone_group_id.is_empty() {
            self.register(clone_group_id, key);
        }
    }

    /// The members of a group, in the order they joined.
    pub fn members(&self, group_id: &str) -> &[K] {
        self.position(group_id)
            .map(|i| self.groups[i].1.as_slice())
            .unwrap_or(&[])
    }

    /// The group ids, sorted as `QMap` sorts them.
    pub fn group_ids(&self) -> impl Iterator<Item = &str> {
        self.groups.iter().map(|(id, _)| id.as_str())
    }

    /// `syncFromSource`: copies the source's properties to every other member
    /// of the group, by writing them to XML and reading them back as a file is
    /// read, with the members' signals blocked. A member whose reading fails
    /// keeps what was read before the failure and the members after it are
    /// not synced; the error is what the original logs as a warning.
    pub fn sync_from_source(
        &mut self,
        commands: &mut impl Commands<K>,
        group_id: &str,
        source: K,
    ) -> Result<(), String> {
        if self.syncing || group_id.is_empty() {
            return Ok(());
        }
        let Some(index) = self.position(group_id) else {
            return Ok(());
        };
        let Some(source_command) = commands.command(source) else {
            return Ok(());
        };

        self.syncing = true;
        let mut writer = XmlWriter::to_string_target();
        writer.write_start_document();
        writer.write_start_element("properties");
        source_command.write_properties(&mut writer);
        writer.write_end_element();
        writer.write_end_document();
        let xml = writer.into_string();

        let members = self.groups[index].1.clone();
        let result = (|| -> Result<(), String> {
            let full = ptree::read_xml(&xml).map_err(|e| e.to_string())?;
            let pt = full.get_child("properties").map_err(|e| e.to_string())?;
            for sibling in members {
                if sibling == source {
                    continue;
                }
                let Some(command) = commands.command_mut(sibling) else {
                    continue;
                };
                command.base_mut().signals.set_blocked(true);
                let read = command.read_properties(pt);
                command.base_mut().signals.set_blocked(false);
                read.map_err(|e| e.to_string())?;
            }
            Ok(())
        })();
        self.syncing = false;
        result.map_err(|e| format!("CloneGroupRegistry: failed to sync group '{group_id}': {e}"))
    }

    /// `isSyncing`.
    pub fn is_syncing(&self) -> bool {
        self.syncing
    }

    /// Registers every command in these rows that has a clone group id, as
    /// reading them does in the original. `key` gives each row's key.
    pub fn register_items<'a>(
        &mut self,
        items: impl IntoIterator<Item = (&'a rundown_xml::ItemData, K)>,
    ) {
        for (item, key) in items {
            let id = item.command.clone_group_id();
            if !id.is_empty() {
                self.register(id, key);
            }
        }
    }
}

/// `QString::operator<`: UTF-16 code unit order.
fn qt_less(a: &str, b: &str) -> bool {
    a.encode_utf16().lt(b.encode_utf16())
}
