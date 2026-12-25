//! Copy, cut, paste and duplicate; pasting item properties; linked clones.
//!
//! The original put rundown XML on the system clipboard and parsed it back.
//! Here what is copied is a [`Clipboard`] of detached item data; turning it
//! into XML for the system clipboard, and back, is done by whoever owns the
//! rundown XML. Opening a file, inserting a preset and a drop are all pastes.

use crate::banks::RundownId;
use crate::edit::Place;
use crate::effect::Effect;
use crate::item::{ItemData, RundownCommand, Share};
use crate::rundown::Rundown;
use crate::tree::ItemId;

/// What Copy leaves behind.
#[derive(Debug, PartialEq)]
pub struct Clipboard<C> {
    /// The copied items, each with everything under it.
    pub items: Vec<ItemData<C>>,
    /// The rundown the items were copied from, and the rows: each copied item
    /// followed by the rows directly in it when it is a group, the order
    /// `s_copiedCommands` kept. Paste as Linked Clones links back to them.
    pub source: RundownId,
    /// The rows in the source rundown, in that order.
    pub source_rows: Vec<ItemId>,
    /// `s_isCutOperation`: the copy was made by Cut, so the next plain paste
    /// keeps the clone links.
    pub is_cut: bool,
}

impl<C: Share> Clone for Clipboard<C> {
    fn clone(&self) -> Self {
        Clipboard {
            items: self.items.clone(),
            source: self.source,
            source_rows: self.source_rows.clone(),
            is_cut: self.is_cut,
        }
    }
}

/// What a paste is told beyond where to land.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PasteOptions {
    /// The data is a repository (newsroom) rundown: the rundown it lands in
    /// is locked.
    pub repository_rundown: bool,
    /// Keep the clone group ids on the pasted items. Without it they are
    /// cleared, so the pasted items are independent copies.
    pub preserve_clone_links: bool,
    /// `<allowremotetriggering>` of the pasted document, when it had one.
    pub allow_remote_triggering: Option<bool>,
}

impl<C: RundownCommand> Rundown<C> {
    /// `copySelectedItems`: Ctrl+C.
    pub fn copy_selected_items(&self) -> Clipboard<C> {
        let mut source_rows = Vec::new();
        let mut items = Vec::new();
        for id in self.selected_in_pick_order() {
            items.push(self.tree.to_data(id));
            source_rows.push(id);
            if self.tree.is_group(id) {
                source_rows.extend_from_slice(self.tree.children(Some(id)));
            }
        }
        Clipboard {
            items,
            source: self.id,
            source_rows,
            is_cut: false,
        }
    }

    /// Ctrl+X: copy, mark the copy as a cut, remove.
    pub fn cut_selected_items(&mut self) -> Clipboard<C> {
        let mut clipboard = self.copy_selected_items();
        clipboard.is_cut = true;
        self.remove_selected_items();
        clipboard
    }

    /// Ctrl+V: a paste after the current row. A copy made by Cut keeps its
    /// clone links, once.
    pub fn paste_clipboard(&mut self, clipboard: &mut Clipboard<C>) -> bool {
        let options = PasteOptions {
            preserve_clone_links: clipboard.is_cut,
            ..PasteOptions::default()
        };
        clipboard.is_cut = false;
        self.paste(&clipboard.items, Place::AfterCurrent, options)
    }

    /// `lastPasteCount`: how many top level items the last paste placed. A
    /// paste that refused every item (a group into a group) returns true with
    /// nothing placed, and a drop that moves must not delete the originals of
    /// items that never landed.
    pub fn last_paste_count(&self) -> usize {
        self.last_paste_count
    }

    /// `pasteXml`: every rundown that is opened, pasted, dropped or inserted
    /// from a preset is built here, as one undo step.
    ///
    /// Each item lands at the [`Place`], one after the other. Inside a group
    /// the depth rules hold: a group is not pasted into an inner group, and a
    /// group that holds groups is not pasted into any group; those items are
    /// skipped and the rest still land. Rows more than two levels below a
    /// pasted item are dropped.
    pub fn paste(&mut self, items: &[ItemData<C>], place: Place, options: PasteOptions) -> bool {
        self.begin_undo("Paste Items");
        self.paste_inner(items, place, options, true);
        self.end_undo();
        true
    }

    /// [`paste`](Self::paste) of the rows read before reading failed:
    /// `pasteXml` returns from its `catch` before it settles trigger banks,
    /// so those rows keep the banks they arrived with.
    pub(crate) fn paste_unsettled(
        &mut self,
        items: &[ItemData<C>],
        place: Place,
        options: PasteOptions,
    ) {
        self.begin_undo("Paste Items");
        self.paste_inner(items, place, options, false);
        self.end_undo();
    }

    fn paste_inner(
        &mut self,
        items: &[ItemData<C>],
        place: Place,
        options: PasteOptions,
        settle_banks: bool,
    ) {
        self.last_paste_count = 0;

        if let Some(enabled) = options.allow_remote_triggering {
            self.effects.push(Effect::AllowRemoteTriggering { enabled });
        }
        // A repository rundown locks the rundown it is pasted into - this one,
        // not every rundown in the window. A normal paste says nothing about
        // the lock.
        if options.repository_rundown {
            self.locked = true;
        }
        self.effects.push(Effect::RepositoryRundown {
            repository: options.repository_rundown,
        });

        let (parent, row) = self.resolve_place(place);
        let mut next_row = row;

        for data in items {
            if data.item.is_group() {
                if let Some(parent) = parent {
                    // A group inside a group is as deep as groups go.
                    let landing_depth = self.tree.depth(parent) + 1;
                    if landing_depth >= 2 || data.has_inner_groups() {
                        continue;
                    }
                }
            }

            let index = match next_row {
                Some(index) => {
                    next_row = Some(index + 1);
                    index
                }
                None => self.tree.child_count(parent),
            };
            let id = self.tree.insert_data(parent, index, data, 2);
            self.note_read(id);
            if !options.preserve_clone_links {
                for row in self.tree.subtree(id) {
                    self.tree.command_mut(row).set_clone_group_id("");
                }
            }
            self.last_paste_count += 1;
        }

        if settle_banks {
            self.settle_banks_after_paste();
        }
        self.effects.push(Effect::ItemsChanged);
    }

    /// A bank number arrives on a pasted command. The row takes the bank if
    /// nothing holds it; if another row holds it, the pasted one is a
    /// duplicate and loses the number. Like the original, only top-level rows
    /// and their children are looked at: a row inside an inner group keeps
    /// whatever bank it arrived with (oracle/rundown,
    /// `edited/duplicate-trigger-banks` in caspar-commands' compat corpus).
    fn settle_banks_after_paste(&mut self) {
        for id in self.tree.all() {
            if self.tree.depth(id) > 1 {
                continue;
            }
            let bank = self.tree.command(id).trigger_bank();
            if bank <= 0 {
                continue;
            }
            match self.banks.holder(bank) {
                None => {
                    for changed in self.banks.assign(bank, (self.id, id)) {
                        self.effects.push(Effect::BankAssignmentChanged {
                            bank: changed,
                            assigned: changed == bank,
                        });
                    }
                }
                Some(holder) if holder != (self.id, id) => {
                    self.tree.command_mut(id).set_trigger_bank(0);
                }
                Some(_) => {}
            }
        }
    }

    /// `duplicateSelectedItems`: Ctrl+Shift+D. The copies land after the
    /// current row, independent of the originals.
    pub fn duplicate_selected_items(&mut self) {
        self.begin_undo("Duplicate Items");
        let copy = self.copy_selected_items();
        self.paste(&copy.items, Place::AfterCurrent, PasteOptions::default());
        self.end_undo();
    }

    /// `pasteItemProperties` and `pasteItemPropertiesNoData`: every selected
    /// row takes the settings of each copied item of its own type, in the
    /// order they were copied. The row keeps its label, name and device.
    pub fn paste_item_properties(&mut self, clipboard: &Clipboard<C>, keep_data: bool) {
        for source in &clipboard.items {
            for id in self.selected.clone() {
                let node = self.tree.node_mut(id);
                if node.item.type_name == source.item.type_name {
                    node.item
                        .command
                        .paste_properties_from(&source.item.command, keep_data);
                }
            }
        }
    }

    // ----- linked clones -----

    /// Whether Create Linked Clone applies to the current row: one row
    /// selected, not a group and not a gateway.
    pub fn can_create_linked_clone(&self) -> bool {
        match (self.current, self.selected.len()) {
            (Some(current), 1) => {
                let item = self.tree.item(current);
                !item.is_group() && !item.kind().is_gateway()
            }
            _ => false,
        }
    }

    /// `createLinkedClone`: a copy of the current row directly after it,
    /// linked to it. The original gets a clone group id if it has none. The
    /// copy becomes current.
    pub fn create_linked_clone(&mut self) -> Option<ItemId> {
        if !self.can_create_linked_clone() {
            return None;
        }
        let source = self.current?;
        let group_id = self.ensure_clone_group_id(source);

        let mut copy = self.tree.item(source).clone();
        copy.command = copy.command.duplicate();
        copy.command.set_clone_group_id(&group_id);

        let parent = self.tree.parent(source);
        let row = self.tree.row(source)?;
        let clone = self.tree.insert(parent, row + 1, copy);
        self.set_current(Some(clone));
        Some(clone)
    }

    /// `unlinkClone`: the current row leaves its clone group. Dissolving a
    /// group that is left with one member is the clone registry's part.
    pub fn unlink_clone(&mut self) -> bool {
        if self.selected.len() != 1 {
            return false;
        }
        let Some(current) = self.current else {
            return false;
        };
        if self.tree.command(current).clone_group_id().is_empty() {
            return false;
        }
        self.tree.command_mut(current).set_clone_group_id("");
        true
    }

    fn ensure_clone_group_id(&mut self, id: ItemId) -> String {
        if self.tree.command(id).clone_group_id().is_empty() {
            let fresh = (self.new_uuid)();
            self.tree.command_mut(id).set_clone_group_id(&fresh);
        }
        self.tree.command(id).clone_group_id().to_string()
    }

    /// The first half of `pasteAsLinkedClones`, run on the rundown the copy
    /// was made in: every copied row that still exists gets a clone group id
    /// if it has none, and the copy takes those ids. A copied row that has
    /// since been removed leaves its copy with the id it was copied with.
    pub fn link_clipboard_to_sources(&mut self, clipboard: &mut Clipboard<C>) {
        if clipboard.source != self.id {
            return;
        }
        let mut rows = clipboard.source_rows.clone().into_iter();
        for item in &mut clipboard.items {
            if let Some(row) = rows.next() {
                if self.tree.contains(row) {
                    let id = self.ensure_clone_group_id(row);
                    item.item.command.set_clone_group_id(&id);
                }
            }
            // The rows directly in a copied group follow it. Rows deeper than
            // that were never tracked, so they keep the id they were copied
            // with.
            if item.item.is_group() {
                for child in &mut item.children {
                    if let Some(row) = rows.next() {
                        if self.tree.contains(row) {
                            let id = self.ensure_clone_group_id(row);
                            child.item.command.set_clone_group_id(&id);
                        }
                    }
                }
            }
        }
    }

    /// `pasteAsLinkedClones`: Ctrl+Shift+V, for a copy made in this rundown.
    /// For a copy made in another rundown, call
    /// [`Rundown::link_clipboard_to_sources`] on that rundown first and then
    /// [`Rundown::paste`] here with `preserve_clone_links`.
    pub fn paste_as_linked_clones(&mut self, clipboard: &mut Clipboard<C>) -> bool {
        if clipboard.items.is_empty() {
            return false;
        }
        self.link_clipboard_to_sources(clipboard);
        let options = PasteOptions {
            preserve_clone_links: true,
            ..PasteOptions::default()
        };
        self.paste(&clipboard.items, Place::AfterCurrent, options)
    }

    /// Ctrl+drag within or between rundowns: linked clones of the dragged
    /// rows at the drop, the originals kept. Groups are not cloned. `sources`
    /// are the dragged items with the clone group id each original now has
    /// (see [`Rundown::clone_sources`]).
    pub fn drop_linked_clones(
        &mut self,
        sources: &[crate::item::Item<C>],
        place: Place,
    ) -> Vec<ItemId> {
        let (parent, row) = self.resolve_place(place);
        let mut next_row = row;
        let mut placed = Vec::new();
        for source in sources {
            if source.is_group() {
                continue;
            }
            let mut copy = source.clone();
            copy.command = source.command.duplicate();
            copy.command
                .set_clone_group_id(source.command.clone_group_id());
            let index = match next_row {
                Some(index) => {
                    next_row = Some(index + 1);
                    index
                }
                None => self.tree.child_count(parent),
            };
            placed.push(self.tree.insert(parent, index, copy));
        }
        self.effects.push(Effect::ItemsChanged);
        placed
    }

    /// The selected rows that are not groups, each given a clone group id if
    /// it had none: what a Ctrl+drag carries to [`Rundown::drop_linked_clones`].
    pub fn clone_sources(&mut self) -> Vec<crate::item::Item<C>> {
        let mut sources = Vec::new();
        // `selectedItems()`, in the order the rows were picked: the clones
        // go in in that order (dropMimeData's Ctrl branch).
        for id in self.selection_order.clone() {
            if !self.tree.contains(id) || self.tree.is_group(id) {
                continue;
            }
            self.ensure_clone_group_id(id);
            sources.push(self.tree.item(id).clone());
        }
        sources
    }

    /// The rest of a drop that moves rows (`dropMimeData` without Ctrl):
    /// after the paste at the drop, the dragged rows are removed from the
    /// rundown they came from. `rows` are that rundown's selected rows as
    /// they were when the drag began. Nothing is removed when nothing landed.
    /// `StructureChanged` goes out so on-air drops the moved rows' timers and
    /// auto-loops (the pasted copies are new rows).
    pub fn remove_dragged_rows(&mut self, rows: &[ItemId]) {
        if rows.is_empty() {
            return;
        }
        for &id in rows.iter().rev() {
            self.destroy(id);
        }
        self.effects.push(Effect::StructureChanged);
    }
}

#[cfg(test)]
#[path = "clipboard_tests.rs"]
mod tests;
