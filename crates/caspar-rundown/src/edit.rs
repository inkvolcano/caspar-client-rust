//! The editing operations of `RundownTreeBaseWidget`: remove, disable, group,
//! ungroup, the four moves, and adding items.
//!
//! The original could not move a row that carried a widget: it built a copy of
//! the widget under the new parent with `cloneItem()` and deleted the old row.
//! A row here is moved, so it keeps its id and everything on its command.
//! What the original's copy lost on the way (the disabled flag, the clone
//! link, the note, the trigger bank of anything but a group) is kept; see
//! "Deliberate differences" in PORTING.md.

use crate::effect::Effect;
use crate::item::{types, Item, RundownCommand};
use crate::rundown::Rundown;
use crate::tree::{ItemId, MAX_ITEM_DEPTH};

/// Where a new or pasted item lands, relative to the current row.
///
/// `RundownTreeBaseWidget` kept this as `pasteOffset` and `dropGroup`, set for
/// the length of one drop by `aimAtDropSpot()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// After the current row: every keyboard paste and every menu insert.
    AfterCurrent,
    /// Before the current row: a drop aimed at the upper half of a row.
    BeforeCurrent,
    /// At the end of this group: a drop on an empty group.
    IntoGroup(ItemId),
}

impl Place {
    /// `DropRules::pasteOffset` for the two places that have one.
    pub(crate) fn offset(self) -> usize {
        match self {
            Place::BeforeCurrent => 0,
            Place::AfterCurrent | Place::IntoGroup(_) => 1,
        }
    }
}

impl<C: RundownCommand> Rundown<C> {
    fn deactivate_subtree(&mut self, id: ItemId) {
        for row in self.tree.subtree(id) {
            self.tree.node_mut(row).active = false;
        }
    }

    fn forget_subtree(&mut self, id: ItemId) {
        for row in self.tree.subtree(id) {
            self.forget(row);
        }
    }

    /// `removeSelectedItems`: Delete.
    pub fn remove_selected_items(&mut self) {
        self.begin_undo("Remove Items");
        // In `selectedItems()` order: each removal moves the current row.
        for id in self.selected_in_pick_order() {
            self.destroy(id);
        }
        // Tell anything holding rows (the Simple Mode grid) that they are gone.
        self.effects.push(Effect::StructureChanged);
        self.end_undo();
    }

    /// `toggleDisableSelectedItems`: Ctrl+D. If any selected item is enabled,
    /// all are disabled; otherwise all are enabled.
    pub fn toggle_disable_selected_items(&mut self) {
        self.begin_undo("Toggle Disable Items");
        let selected = self.selected.clone();
        let any_enabled = selected.iter().any(|&id| !self.tree.command(id).disabled());
        for id in selected {
            self.set_item_disabled(id, any_enabled);
        }
        self.end_undo();
    }

    /// One row's `setDisabled`, as Ctrl+D and the Inspector's Disabled box
    /// set it: the row's widget hears `disabledChanged`
    /// ([`Effect::DisabledChanged`]) and, when disabled, stops its
    /// Auto-Loop.
    pub fn set_item_disabled(&mut self, item: ItemId, disabled: bool) {
        if !self.tree.contains(item) {
            return;
        }
        self.tree.command_mut(item).set_disabled(disabled);
        self.effects
            .push(Effect::DisabledChanged { item, disabled });
    }

    /// Whether Group would do anything for the current selection: what the
    /// context menu asks before enabling the entry.
    pub fn can_group_items(&self) -> bool {
        self.group_target().is_some()
    }

    /// The parent and row a new group would take, when the selection can be
    /// grouped: one parent, one depth, and nothing that would end up deeper
    /// than the rules allow.
    fn group_target(&self) -> Option<(Option<ItemId>, usize)> {
        self.current?;
        // `selectedItems().at(0)`: the first row picked.
        let first = *self.selection_order.first()?;
        let depth = self.tree.depth(first);
        let parent = self.tree.parent(first);
        let same_place = self
            .selected
            .iter()
            .all(|&id| self.tree.depth(id) == depth && self.tree.parent(id) == parent);
        // Items at depth 2 cannot be grouped: the group would be at depth 2.
        if !same_place || depth >= MAX_ITEM_DEPTH {
            return None;
        }
        for &id in &self.selected {
            if self.tree.is_group(id) {
                // A group inside a group cannot be wrapped again, and a group
                // that holds groups cannot become an inner group.
                if depth >= 1 || self.tree.has_inner_groups(id) {
                    return None;
                }
            }
        }
        Some((parent, self.tree.row(first)?))
    }

    /// `groupItems`: Ctrl+G. Wraps the selected rows in a new group, placed
    /// where the first of them was. `group_command` is a new group's command.
    /// Returns the group, or `None` when the selection cannot be grouped.
    pub fn group_items(&mut self, group_command: C) -> Option<ItemId> {
        self.begin_undo("Group Items");
        let group = self.group_items_inner(group_command);
        self.end_undo();
        group
    }

    fn group_items_inner(&mut self, group_command: C) -> Option<ItemId> {
        let (parent, row) = self.group_target()?;
        // The rows go into the group in the order they were picked, and
        // leave the selection as the original's removeSelectedItems takes
        // them out.
        let selected = self.selected_in_pick_order();

        let group = self.tree.insert(
            parent,
            row,
            Item::new(types::GROUP, "Group", "", "", group_command),
        );
        let node = self.tree.node_mut(group);
        node.expanded = true;
        node.active = true;

        for &id in &selected {
            self.forget_subtree(id);
            let end = self.tree.child_count(Some(group));
            self.tree.move_to(id, Some(group), end);
            self.deactivate_subtree(id);
        }
        for &id in &selected {
            self.deselect_before_removal(id);
        }

        self.set_current(Some(group));
        Some(group)
    }

    /// `ungroupItems`: Ctrl+U. On a group, the group is dissolved and what was
    /// in it takes its place. On an item inside a group, the selected items
    /// move out to after the group.
    pub fn ungroup_items(&mut self) {
        self.begin_undo("Ungroup Items");
        self.ungroup_items_inner();
        // A group dissolved or left empty is destroyed: on-air drops its slot.
        self.effects.push(Effect::StructureChanged);
        self.end_undo();
    }

    fn ungroup_items_inner(&mut self) {
        let Some(current) = self.current else { return };

        if self.tree.is_group(current) {
            let above = self.tree.item_above(current);
            let mut anchor = current;
            for child in self.tree.children(Some(current)).to_vec() {
                // Each child comes back as a new, unselected row.
                self.unselect_rebuilt(child);
                self.forget_subtree(child);
                self.tree.move_after(child, anchor);
                self.deactivate_subtree(child);
                anchor = child;
            }
            self.set_current(above);
            self.destroy(current);
        } else if let Some(parent) = self.tree.parent(current) {
            let lands_in_group = self.tree.parent(parent).is_some();
            let mut anchor = parent;
            let mut last = None;
            for id in self.selected_in_pick_order() {
                // A group caught in the selection only moves where the depth
                // rules let a group be.
                if self.tree.is_group(id) && lands_in_group && self.tree.has_inner_groups(id) {
                    continue;
                }
                // Rebuilt after the group as a new, unselected row.
                self.deselect_before_removal(id);
                self.forget_subtree(id);
                if self.tree.move_after(id, anchor) {
                    self.deactivate_subtree(id);
                    anchor = id;
                    last = Some(id);
                }
            }
            self.set_current(last);
            if self.tree.child_count(Some(parent)) == 0 {
                self.destroy(parent);
            }
        }
    }

    /// `moveItemUp`: Ctrl+Up.
    pub fn move_item_up(&mut self) {
        self.begin_undo("Move Up");
        self.move_item(false);
        self.end_undo();
    }

    /// `moveItemDown`: Ctrl+Down.
    pub fn move_item_down(&mut self) {
        self.begin_undo("Move Down");
        self.move_item(true);
        self.end_undo();
    }

    /// One row up or down among its siblings.
    ///
    /// The original moved an inner group by its row number in the outer group
    /// but inserted it at that row of the top level, and never moved one down;
    /// an inner group here moves within its outer group both ways (see
    /// PORTING.md).
    fn move_item(&mut self, down: bool) {
        let Some(current) = self.current else { return };
        let Some(row) = self.tree.row(current) else {
            return;
        };
        let parent = self.tree.parent(current);
        let target = if down {
            if row + 1 >= self.tree.child_count(parent) {
                return;
            }
            row + 1
        } else {
            match row.checked_sub(1) {
                Some(target) => target,
                None => return,
            }
        };
        if self.tree.is_group(current) {
            // The original rebuilt a moved group, which took it and what was
            // in it out of any autoplay queue.
            self.forget_subtree(current);
        }
        // Taken out and put back (a group is rebuilt): it leaves the
        // selection, and setCurrentItem selects it again as the keys held
        // say.
        self.deselect_before_removal(current);
        self.tree.move_to(current, parent, target);
        self.set_current(Some(current));
    }

    /// `moveItemOutOfGroup`: Ctrl+Left. The current row moves one level up,
    /// to directly after the group it was in. A group left empty is removed.
    pub fn move_item_out_of_group(&mut self) {
        self.begin_undo("Move Out of Group");
        self.move_item_out_of_group_inner();
        // A group dissolved or left empty is destroyed: on-air drops its slot.
        self.effects.push(Effect::StructureChanged);
        self.end_undo();
    }

    fn move_item_out_of_group_inner(&mut self) {
        let Some(current) = self.current else { return };
        let Some(parent) = self.tree.parent(current) else {
            return;
        };
        let parent_above = self.tree.item_above(parent);

        self.deselect_before_removal(current);
        self.forget_subtree(current);
        self.tree.move_after(current, parent);
        self.set_current(Some(current));

        if self.tree.child_count(Some(parent)) == 0 {
            self.set_current(parent_above);
            self.destroy(parent);
        }
    }

    /// `moveCurrentItemInto`: the current row to the end of a named group
    /// (the Simple Mode shotbox). Only plain items go in. Returns false when
    /// the move is refused.
    pub fn move_current_item_into(&mut self, target_group: ItemId) -> bool {
        let Some(current) = self.current else {
            return false;
        };
        if current == target_group
            || !self.tree.is_group(target_group)
            || self.tree.is_group(current)
            || self.tree.parent(current) == Some(target_group)
        {
            return false;
        }

        self.begin_undo("Move Into Shotbox");
        self.forget(current);
        self.unselect_rebuilt(current);
        let end = self.tree.child_count(Some(target_group));
        self.tree.move_to(current, Some(target_group), end);
        self.set_current(Some(current));
        self.effects.push(Effect::StructureChanged);
        self.end_undo();
        true
    }

    /// `moveItemIntoGroup`: Ctrl+Right. The current row moves to the end of
    /// the group directly above it among its siblings.
    pub fn move_item_into_group(&mut self) {
        self.begin_undo("Move Into Group");
        self.move_item_into_group_inner();
        self.end_undo();
    }

    fn move_item_into_group_inner(&mut self) {
        let Some(current) = self.current else { return };
        let depth = self.tree.depth(current);
        // Already as deep as items go.
        if depth >= MAX_ITEM_DEPTH {
            return;
        }
        if self.tree.is_group(current) {
            // A group at depth 1 would become a group at depth 2, and a group
            // holding groups would push them to depth 2.
            if depth >= 1 || self.tree.has_inner_groups(current) {
                return;
            }
        }

        let container = self.tree.parent(current);
        let Some(row) = self.tree.row(current) else {
            return;
        };
        let Some(target) = row
            .checked_sub(1)
            .and_then(|above| self.tree.child(container, above))
        else {
            return;
        };
        if !self.tree.is_group(target) {
            return;
        }

        self.forget_subtree(current);
        // The row is rebuilt in the group: the copy is made current, then
        // the original row leaves the tree and the selection.
        self.unselect_rebuilt(current);
        let end = self.tree.child_count(Some(target));
        self.tree.move_to(current, Some(target), end);
        if self.tree.is_group(current) {
            for child in self.tree.children(Some(current)).to_vec() {
                self.tree.node_mut(child).active = false;
            }
        }
        self.set_current(Some(current));
    }

    /// `QTreeWidgetItem::setExpanded` on a group: the arrow, Left and Right.
    pub fn set_expanded(&mut self, id: ItemId, expanded: bool) {
        if self.tree.is_group(id) {
            self.tree.node_mut(id).expanded = expanded;
        }
    }

    /// Where a new row goes for a [`Place`]: the parent and the row, and the
    /// row is `None` to append.
    pub(crate) fn resolve_place(&self, place: Place) -> (Option<ItemId>, Option<usize>) {
        if let Place::IntoGroup(group) = place {
            return (Some(group), None);
        }
        match self.current {
            None => (None, None),
            Some(current) => {
                let row = self.tree.row(current).unwrap_or(0);
                (self.tree.parent(current), Some(row + place.offset()))
            }
        }
    }

    fn place_item(&mut self, item: Item<C>, place: Place) -> ItemId {
        let (parent, row) = self.resolve_place(place);
        let row = row.unwrap_or_else(|| self.tree.child_count(parent));
        self.tree.insert(parent, row, item)
    }

    /// `insertRundownItem` for everything but a gateway: an item from the
    /// Library or the Add menu, as one undo step. The new row becomes current.
    pub fn insert_item(&mut self, item: Item<C>, place: Place) -> ItemId {
        self.begin_undo("Add Item");
        let id = self.place_item(item, place);
        self.set_current(Some(id));
        self.end_undo();
        id
    }

    /// `appendToGroup`: an item at the end of a group, made by a watch folder,
    /// without moving the selection or making an undo step.
    pub fn append_to_group(&mut self, group: ItemId, item: Item<C>) -> Option<ItemId> {
        if !self.tree.is_group(group) {
            return None;
        }
        Some(self.tree.append(Some(group), item))
    }
}

#[cfg(test)]
#[path = "edit_tests.rs"]
mod tests;
