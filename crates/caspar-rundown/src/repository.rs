//! Repository (newsroom) rundowns: changes pushed by the repository wait in a
//! list and are applied when the operator asks (Insert).

use crate::effect::Effect;
use crate::item::{ItemData, RundownCommand, Share};
use crate::rundown::Rundown;

/// What a repository change does to the rundown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepositoryChangeKind {
    /// "ADD": the story's items are added.
    Add,
    /// "REMOVE": every top level row of the story is removed.
    Remove,
}

/// `RepositoryChangeModel`, with its item XML already read.
/// One change the repository server sent, for one story.
#[derive(Debug, PartialEq)]
pub struct RepositoryChange<C> {
    /// Kind.
    pub kind: RepositoryChangeKind,
    /// Story id.
    pub story_id: String,
    /// The story's items, for `Add`.
    pub items: Vec<ItemData<C>>,
}

impl<C: Share> Clone for RepositoryChange<C> {
    fn clone(&self) -> Self {
        RepositoryChange {
            kind: self.kind,
            story_id: self.story_id.clone(),
            items: self.items.clone(),
        }
    }
}

impl<C: RundownCommand> Rundown<C> {
    /// `addRepositoryChange`.
    pub fn add_repository_change(&mut self, change: RepositoryChange<C>) {
        self.repository_changes.push(change);
    }

    /// Whether changes are waiting: the orange border.
    pub fn has_repository_changes(&self) -> bool {
        !self.repository_changes.is_empty()
    }

    /// `currentItemStoryId`: the story the selection is in. For a row inside
    /// a group it is the group's.
    fn current_story_id(&self) -> String {
        match self.current {
            None => String::new(),
            Some(current) => {
                let owner = self.tree.parent(current).unwrap_or(current);
                self.tree.command(owner).story_id().to_string()
            }
        }
    }

    /// `applyRepositoryChanges`: every waiting change is applied, except
    /// those that would remove or replace the story the selection is in;
    /// those stay waiting.
    pub fn apply_repository_changes(&mut self) {
        log::debug!("Apply repository changes");
        self.effects.push(Effect::status("Updating rundown..."));
        let current_story = self.current_story_id();

        let waiting = std::mem::take(&mut self.repository_changes);
        for change in waiting {
            let touches_selection = match change.kind {
                RepositoryChangeKind::Remove => change.story_id == current_story,
                RepositoryChangeKind::Add => change
                    .items
                    .iter()
                    .any(|data| data.item.command.story_id() == current_story),
            };
            if touches_selection {
                self.repository_changes.push(change);
                continue;
            }
            match change.kind {
                RepositoryChangeKind::Add => {
                    self.add_repository_items(&change.story_id, &change.items)
                }
                RepositoryChangeKind::Remove => self.remove_repository_items(&change.story_id),
            }
        }

        // The Simple Mode grid may be holding rows that were just removed.
        self.effects.push(Effect::StructureChanged);
        self.effects.push(Effect::status(""));
    }

    /// `addRepositoryItem`: the items go after the last top level row of the
    /// story, or to the top of the rundown when the story has no row yet.
    /// One level of children is taken.
    fn add_repository_items(&mut self, story_id: &str, items: &[ItemData<C>]) {
        let last = self
            .tree
            .top_level()
            .iter()
            .rposition(|&id| self.tree.command(id).story_id() == story_id);
        let first = last.map_or(0, |row| row + 1);
        for (offset, data) in items.iter().enumerate() {
            let id = self.tree.insert_data(None, first + offset, data, 1);
            self.note_read(id);
            self.tree.node_mut(id).expanded = false;
        }
    }

    /// `removeRepositoryItem`.
    fn remove_repository_items(&mut self, story_id: &str) {
        for id in self.tree.top_level().to_vec().into_iter().rev() {
            if self.tree.command(id).story_id() == story_id {
                self.destroy(id);
            }
        }
    }
}
