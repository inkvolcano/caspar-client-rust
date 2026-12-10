//! One rundown: the tree, the selection, the lock, the undo history and the
//! playout state. `RundownTreeBaseWidget` and `RundownTreeWidget` without the
//! widgets.
//!
//! The editing operations are in [`crate::edit`], copy and paste in
//! [`crate::clipboard`], playout in [`crate::playout_engine`] and gateways in
//! [`crate::gateway`]; they are all methods of [`Rundown`].

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::banks::{RundownId, TriggerBanks};
use crate::effect::{Effect, ScrollHint};
use crate::item::{ItemData, RundownCommand};
use crate::playout_engine::AutoPlayQueue;
use crate::repository::RepositoryChange;
use crate::selection::{Command as SelectCommand, Held, QtSelection};
use crate::tree::{ItemId, Tree};
use crate::undo::{UndoStack, UndoStep};

/// A whole rundown as detached data.
pub type Snapshot<C> = Vec<ItemData<C>>;

static NEXT_RUNDOWN: AtomicU64 = AtomicU64::new(1);

/// One rundown: the tree, the selection, the lock, the undo history and the
/// playout state.
pub struct Rundown<C> {
    pub(crate) id: RundownId,
    pub(crate) tree: Tree<C>,
    pub(crate) current: Option<ItemId>,
    /// The selected rows in document order, as [`Self::qt`] has them.
    pub(crate) selected: Vec<ItemId>,
    /// The selected rows in `selectedItems()` order (the order the operator
    /// picked them in, as Qt's selection model keeps it). Only Copy reads it.
    pub(crate) selection_order: Vec<ItemId>,
    /// The selection as `QItemSelectionModel` keeps it ([`crate::selection`]).
    qt: QtSelection,
    /// The tree's [`Tree::structure_changes`] when [`Self::qt`] last
    /// finalized: rows put in, taken out or moved since then finalize it
    /// before its next command, as `rowsAboutToBeInserted`/`Removed` would
    /// have.
    qt_changes: u64,
    /// The keyboard modifiers held while the rundown is changed.
    held: Held,
    shown: bool,
    pub(crate) locked: bool,
    pub(crate) banks: TriggerBanks,
    pub(crate) effects: Vec<Effect>,
    pub(crate) new_uuid: Box<dyn FnMut() -> String + Send>,
    pub(crate) last_paste_count: usize,

    undo: UndoStack<Snapshot<C>>,
    pending_before: Option<(Snapshot<C>, Vec<u64>)>,
    pending_description: String,
    undo_depth: u32,
    restoring: bool,
    edit_capture: Option<(String, Snapshot<C>, Vec<u64>)>,
    /// Each row's identity across Undo/Redo (see [`UndoStep::before_keys`]),
    /// given out when a snapshot is taken.
    row_keys: std::collections::HashMap<ItemId, u64>,
    /// The last row each key was given to, removed rows included, so an
    /// undo that brings a removed row back names the row it was.
    key_rows: std::collections::HashMap<u64, ItemId>,
    next_row_key: u64,

    // Playout state: `RundownTreeWidget`'s members.
    pub(crate) queues: Vec<AutoPlayQueue>,
    pub(crate) current_auto_play: Option<ItemId>,
    pub(crate) auto_play_highlight: Option<ItemId>,
    pub(crate) current_playing: BTreeMap<i32, ItemId>,
    pub(crate) previewed_layers: BTreeSet<String>,
    pub(crate) autostep_highlight: Option<ItemId>,
    pub(crate) allow_remote_triggering: bool,

    pub(crate) repository_changes: Vec<RepositoryChange<C>>,

    /// Rows read from XML since [`Rundown::take_read_rows`]: the order they
    /// were read in (a number from `caspar_commands::signals::next_sequence`),
    /// and the clone group id they were read with.
    pub(crate) read_rows: Vec<(u64, ItemId, String)>,

    /// Command gateway entrances being followed by the `execute_command` on
    /// the stack, outermost first. An entrance that leads back to itself,
    /// directly or through other gateways, stops there instead of recursing
    /// until the stack overflows.
    pub(crate) following_gateways: Vec<ItemId>,
}

impl<C: RundownCommand> Default for Rundown<C> {
    fn default() -> Self {
        Self::new(TriggerBanks::new())
    }
}

impl<C: RundownCommand> Rundown<C> {
    /// A new, empty rundown. `banks` is the window's bank table, shared with
    /// every other open rundown.
    pub fn new(banks: TriggerBanks) -> Self {
        Rundown {
            id: RundownId(NEXT_RUNDOWN.fetch_add(1, Ordering::Relaxed)),
            tree: Tree::new(),
            current: None,
            selected: Vec::new(),
            selection_order: Vec::new(),
            qt: QtSelection::default(),
            qt_changes: 0,
            held: Held::NONE,
            shown: false,
            locked: false,
            banks,
            effects: Vec::new(),
            // QUuid::createUuid().toString(QUuid::WithoutBraces).
            new_uuid: Box::new(|| uuid::Uuid::new_v4().hyphenated().to_string()),
            last_paste_count: 0,
            undo: UndoStack::new(),
            pending_before: None,
            pending_description: String::new(),
            undo_depth: 0,
            restoring: false,
            edit_capture: None,
            row_keys: std::collections::HashMap::new(),
            key_rows: std::collections::HashMap::new(),
            next_row_key: 1,
            queues: Vec::new(),
            current_auto_play: None,
            auto_play_highlight: None,
            current_playing: BTreeMap::new(),
            previewed_layers: BTreeSet::new(),
            autostep_highlight: None,
            allow_remote_triggering: false,
            repository_changes: Vec::new(),
            read_rows: Vec::new(),
            following_gateways: Vec::new(),
        }
    }

    /// Replaces the source of clone group ids, so a test can name them.
    pub fn set_uuid_source(&mut self, source: impl FnMut() -> String + Send + 'static) {
        self.new_uuid = Box::new(source);
    }

    /// The id.
    pub fn id(&self) -> RundownId {
        self.id
    }

    /// The rows read from rundown XML (open, paste, undo and redo, repository
    /// stories) since the last call, in the order they were read, each with
    /// the clone group id it was read with. In the original reading a row
    /// with a clone group id queues a sync of its group; see
    /// [`crate::clone_sync`], which is what calls this.
    pub fn take_read_rows(&mut self) -> Vec<(u64, ItemId, String)> {
        std::mem::take(&mut self.read_rows)
    }

    /// `id` and the rows under it have just been read from XML.
    pub(crate) fn note_read(&mut self, id: ItemId) {
        for row in self.tree.subtree(id) {
            let group_id = self.tree.command(row).clone_group_id().to_string();
            self.read_rows
                .push((caspar_commands::signals::next_sequence(), row, group_id));
        }
    }

    /// The tree.
    pub fn tree(&self) -> &Tree<C> {
        &self.tree
    }

    /// The tree, for building a rundown and for edits the Inspector makes to
    /// one command. Structural changes belong to the operations, which keep
    /// the selection, the queues and the banks in step.
    pub fn tree_mut(&mut self) -> &mut Tree<C> {
        &mut self.tree
    }

    /// The banks.
    pub fn banks(&self) -> &TriggerBanks {
        &self.banks
    }

    /// Everything asked of the rest of the client since the last call.
    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    /// What [`Rundown::take_effects`] would hand out, left in place.
    pub fn pending_effects(&self) -> &[Effect] {
        &self.effects
    }

    // ----- lock -----

    /// Whether it is locked.
    pub fn is_locked(&self) -> bool {
        self.locked
    }

    /// A rundown's lock is its own: set by Lock Rundown, or by the repository
    /// paste that fills it.
    pub fn set_locked(&mut self, locked: bool) {
        self.locked = locked;
    }

    // ----- selection -----

    /// The current value.
    pub fn current(&self) -> Option<ItemId> {
        self.current
    }

    /// The selected rows in document order.
    pub fn selected(&self) -> &[ItemId] {
        &self.selected
    }

    /// The keyboard modifiers held while the rundown is changed: what
    /// `QGuiApplication::keyboardModifiers()` reads in the original. The
    /// window sets them every frame from the keyboard; a test sets the keys
    /// it presses.
    pub fn set_held(&mut self, held: Held) {
        self.held = held;
    }

    /// The keyboard modifiers [`Self::set_held`] last set.
    pub fn held(&self) -> Held {
        self.held
    }

    /// Whether the rundown's tree is on screen (the current tab of a pane).
    /// While it is, a new current row expands the collapsed groups above it,
    /// as `QAbstractItemView::currentChanged` calls `scrollTo` only for a
    /// visible view and `QTreeView::scrollTo` expands the parents.
    pub fn set_shown(&mut self, shown: bool) {
        self.shown = shown;
    }

    /// What [`Self::set_shown`] last set.
    pub fn shown(&self) -> bool {
        self.shown
    }

    /// `currentChanged` on a visible view: `scrollTo(current)` expands every
    /// collapsed group above the new current row.
    fn current_changed(&mut self, before: Option<ItemId>) {
        if self.shown && self.current != before {
            if let Some(current) = self.current {
                self.expand_parents(current);
            }
        }
    }

    /// `QTreeWidget::setCurrentItem`: the row becomes current and is selected
    /// as Qt's `selectionCommand` selects it for the modifiers held
    /// ([`crate::selection`]): with nothing held the row alone; with Ctrl
    /// held it is toggled in or out of the selection; with Shift it replaces
    /// the current selection. `None` leaves nothing current, and with
    /// nothing held nothing selected.
    pub fn set_current(&mut self, item: Option<ItemId>) {
        let item = item.filter(|&id| self.tree.contains(id));
        self.finalize_after_structure_change();
        self.qt.select_current(item, self.held);
        let before = self.current;
        self.current = item;
        self.sync_selection();
        self.current_changed(before);
    }

    /// `QTreeWidget::scrollToItem`: the row is scrolled into view, and every
    /// collapsed group above it is expanded first (`QTreeView::scrollTo`
    /// expands the parents of the row it shows). A gateway's focus jump into
    /// a collapsed group therefore opens it, and an open inner group plays as
    /// part of its parent's autoplay chain from then on.
    pub fn scroll_to(&mut self, item: ItemId) {
        if !self.tree.contains(item) {
            return;
        }
        self.scroll_to_with(item, ScrollHint::EnsureVisible);
    }

    /// `QTreeWidget::scrollToItem(item, hint)`: as [`Self::scroll_to`], with
    /// the hint the tree places the row by.
    pub fn scroll_to_with(&mut self, item: ItemId, hint: ScrollHint) {
        if !self.tree.contains(item) {
            return;
        }
        self.expand_parents(item);
        self.effects.push(Effect::ScrollTo { item, hint });
    }

    /// The part of `QTreeView::scrollTo` that changes the rundown: every
    /// collapsed group above `item` is expanded. For hosts that send their
    /// own [`Effect::ScrollTo`].
    pub fn expand_parents(&mut self, item: ItemId) {
        if !self.tree.contains(item) {
            return;
        }
        let mut parent = self.tree.parent(item);
        while let Some(group) = parent {
            self.tree.node_mut(group).expanded = true;
            parent = self.tree.parent(group);
        }
    }

    /// The operator's selection: `current` with any number of rows selected.
    /// Rows that are not in the rundown are dropped. `selected` is in the
    /// order the operator picked them (Ctrl+click order; a Shift range
    /// top down), which is the order Copy writes them in: each is selected in
    /// turn as `QTreeWidgetItem::setSelected` selects it, then `current` is
    /// made current without changing the selection.
    pub fn select(&mut self, current: Option<ItemId>, selected: &[ItemId]) {
        let before = self.current;
        self.current = current.filter(|&id| self.tree.contains(id));
        self.clear_qt();
        for &id in selected {
            if self.tree.contains(id) {
                self.qt
                    .select(&[id], false, false, Some(SelectCommand::Select));
            }
        }
        self.sync_selection();
        self.current_changed(before);
    }

    /// [`Self::sync_selection`] while `gone` is still in the tree.
    fn sync_selection_without(&mut self, gone: &[ItemId]) {
        self.selected.retain(|row| !gone.contains(row));
        self.selection_order.retain(|row| !gone.contains(row));
    }

    /// Qt's selection model finalizes its current selection when rows are
    /// put in or taken out (`rowsAboutToBeInserted`/`rowsAboutToBeRemoved`).
    /// Done here, before the model's next command, when the tree changed
    /// since: the same as at the change, as nothing reads the model between.
    fn finalize_after_structure_change(&mut self) {
        let changes = self.tree.structure_changes();
        if changes != self.qt_changes {
            self.qt.finalize();
            self.qt_changes = changes;
        }
    }

    /// `clearSelection()`: nothing is left for a pending finalize to merge,
    /// so the model is level with the tree again.
    fn clear_qt(&mut self) {
        self.qt.clear();
        self.qt_changes = self.tree.structure_changes();
    }

    /// The document-order and pick-order lists from the selection model.
    fn sync_selection(&mut self) {
        let picked = self.qt.selected();
        let order = self.tree.all();
        self.selected = order
            .into_iter()
            .filter(|id| picked.contains(id))
            .collect::<Vec<ItemId>>();
        self.selection_order = picked;
    }

    /// The selected rows in the order the operator picked them:
    /// `QTreeWidget::selectedItems()`, which lists them in the order they
    /// were selected, not in document order (checked against the original
    /// by caspar-rundown-tabs/tests/clipboard_oracle.rs and
    /// caspar-ui/tests/selection_differential.rs).
    pub fn selected_in_pick_order(&self) -> Vec<ItemId> {
        self.selection_order.clone()
    }

    /// A row the original rebuilds somewhere else (it takes the row out of
    /// the tree, or clones it and deletes it): the row and what is in it
    /// leave the selection, as a row taken out of a `QTreeWidget` does, and
    /// come back unselected. The caller makes a row current afterwards; a
    /// current row inside it is forgotten first, as the rebuilt row is a new
    /// item to Qt and making it current is a change (which expands the
    /// groups above it, see [`Self::set_shown`]).
    pub(crate) fn unselect_rebuilt(&mut self, id: ItemId) {
        let gone = self.tree.subtree(id);
        self.finalize_after_structure_change();
        self.qt.remove(&gone);
        self.sync_selection_without(&gone);
        if self.current.is_some_and(|current| gone.contains(&current)) {
            self.current = None;
        }
    }

    /// Takes a row that is about to be destroyed out of the selection. When it
    /// is the current row, the current row becomes what Qt's selection model
    /// makes it (`QItemSelectionModel` on `rowsAboutToBeRemoved`, the rundown
    /// tree being in extended selection mode): the row above, else the row
    /// below, else none. When the current row is inside the removed one (a
    /// row of a removed group), nothing is current. (The next sibling first
    /// is `QAbstractItemView`'s rule for single selection mode only;
    /// `oracle/clone_factory` showed the original taking the row above.)
    pub(crate) fn deselect_before_removal(&mut self, id: ItemId) {
        let gone = self.tree.subtree(id);
        self.finalize_after_structure_change();
        self.qt.remove(&gone);
        self.sync_selection_without(&gone);
        let Some(current) = self.current else { return };
        if !gone.contains(&current) {
            return;
        }
        if current != id {
            self.current = None;
            return;
        }
        let parent = self.tree.parent(id);
        let siblings = self.tree.children(parent);
        let row = siblings
            .iter()
            .position(|&sibling| sibling == id)
            .unwrap_or(0);
        self.current = row
            .checked_sub(1)
            .map(|above| siblings[above])
            .or_else(|| siblings.get(row + 1).copied());
        self.current_changed(Some(current));
    }

    /// `RundownTreeBaseWidget::hasItemBelow`.
    ///
    /// For a group this looks at the top level row after the group's own row
    /// number, whatever the group's parent: the original read the row of the
    /// current index and indexed the root with it. For a group at the top
    /// level, which is the case it was written for, that is the next row.
    pub fn has_item_below(&self) -> bool {
        self.neighbour(true).is_some()
    }

    fn neighbour(&self, below: bool) -> Option<ItemId> {
        let current = self.current?;
        if self.tree.is_group(current) {
            let row = self.tree.row(current)?;
            let target = if below {
                row.checked_add(1)
            } else {
                row.checked_sub(1)
            }?;
            self.tree.child(None, target)
        } else if below {
            self.tree.item_below(current)
        } else {
            self.tree.item_above(current)
        }
    }

    /// `RundownTreeBaseWidget::selectItemAbove`. With nothing current, the
    /// first row becomes current.
    pub fn select_item_above(&mut self) {
        self.step_selection(false);
    }

    /// `RundownTreeBaseWidget::selectItemBelow`. With nothing current, the
    /// last top level row becomes current.
    pub fn select_item_below(&mut self) {
        self.step_selection(true);
    }

    fn step_selection(&mut self, below: bool) {
        let Some(previous) = self.current else {
            let edge = if below {
                self.tree.top_level().last()
            } else {
                self.tree.top_level().first()
            };
            self.set_current(edge.copied());
            return;
        };
        if let Some(target) = self.neighbour(below) {
            self.set_current(Some(target));
            self.effects.push(Effect::CurrentItemChanged {
                current: Some(target),
                previous: Some(previous),
            });
        }
    }

    /// `RundownTreeBaseWidget::selectEdgeItem`: the first or the last top
    /// level row, scrolled into view.
    pub fn select_edge_item(&mut self, bottom: bool) {
        let target = if bottom {
            self.tree.top_level().last()
        } else {
            self.tree.top_level().first()
        };
        let Some(&target) = target else { return };
        let previous = self.current;
        if previous != Some(target) {
            self.set_current(Some(target));
            self.effects.push(Effect::CurrentItemChanged {
                current: Some(target),
                previous,
            });
        }
        self.scroll_to_with(
            target,
            if bottom {
                ScrollHint::PositionAtBottom
            } else {
                ScrollHint::PositionAtTop
            },
        );
    }

    // ----- disabled -----

    /// Whether the item is disabled itself or sits in a disabled group, at
    /// any depth: what `refreshDisabledVisual` shows and `executeCommand`
    /// refuses. False for a row that is gone.
    pub fn effective_disabled(&self, id: ItemId) -> bool {
        let mut at = Some(id);
        while let Some(row) = at {
            if self
                .tree
                .get(row)
                .is_some_and(|node| node.item.command.disabled())
            {
                return true;
            }
            at = self.tree.parent(row);
        }
        false
    }

    // ----- used marks -----

    /// `RundownTreeWidget::setUsed`: the current row and, for a group, the
    /// rows directly in it.
    pub fn set_used(&mut self, used: bool) {
        let Some(current) = self.current else { return };
        self.mark_used(current, used);
    }

    /// `RundownTreeWidget::setAllUsed`: every top level row and the rows
    /// directly in each group.
    pub fn set_all_used(&mut self, used: bool) {
        for id in self.tree.top_level().to_vec() {
            self.mark_used(id, used);
        }
    }

    fn mark_used(&mut self, id: ItemId, used: bool) {
        self.tree.node_mut(id).used = used;
        if self.tree.is_group(id) {
            for child in self.tree.children(Some(id)).to_vec() {
                self.tree.node_mut(child).used = used;
            }
        }
    }

    // ----- removing rows -----

    /// Destroys a row and everything under it: out of the selection, the
    /// autoplay queues, the per-channel "last fired" table and the trigger
    /// banks, then out of the tree.
    pub(crate) fn destroy(&mut self, id: ItemId) {
        if !self.tree.contains(id) {
            return;
        }
        self.deselect_before_removal(id);
        for row in self.tree.subtree(id) {
            self.release_bank(row);
            self.forget(row);
        }
        self.tree.remove(id);
    }

    pub(crate) fn release_bank(&mut self, id: ItemId) {
        if let Some(bank) = self.banks.unassign_holder((self.id, id)) {
            self.effects.push(Effect::BankAssignmentChanged {
                bank,
                assigned: false,
            });
        }
    }

    /// `RundownTreeBaseWidget::removeAllItems`. Used by Reload, Versions
    /// Put Back, tab close and undo restore. `StructureChanged` goes out so
    /// on-air drops the removed rows' timers and auto-loops.
    pub fn remove_all_items(&mut self) {
        for id in self.tree.top_level().to_vec() {
            self.destroy(id);
        }
        self.current = None;
        self.clear_qt();
        self.selected.clear();
        self.selection_order.clear();
        self.effects.push(Effect::StructureChanged);
    }

    // ----- undo -----

    /// The undo stack.
    pub fn undo_stack(&self) -> &UndoStack<Snapshot<C>> {
        &self.undo
    }

    /// `undoLimitChanged`. See [`UndoStack::set_limit`] for when it is taken.
    pub fn set_undo_limit(&mut self, limit: usize) -> bool {
        self.undo.set_limit(limit)
    }

    /// `isUndoRestoring`.
    pub fn is_undo_restoring(&self) -> bool {
        self.restoring
    }

    /// `beginUndoSnapshot`: opens an undo step. Steps nest; only the
    /// outermost one captures the rundown and is recorded.
    pub fn begin_undo(&mut self, description: &str) {
        if self.restoring {
            return;
        }
        // Before the depth goes up: an Inspector edit in progress is recorded
        // as a step of its own, ahead of this one (`s_beforeUndoStep`).
        if self.undo_depth == 0 {
            self.commit_edit_capture();
        }
        self.undo_depth += 1;
        if self.undo_depth == 1 {
            self.pending_description = description.to_string();
            let keys = self.keys_now();
            self.pending_before = Some((self.tree.snapshot(), keys));
        }
    }

    /// `endUndoSnapshot`: closes a step, and records it if it was the
    /// outermost and the rundown is not what it was.
    pub fn end_undo(&mut self) {
        if self.restoring || self.undo_depth == 0 {
            return;
        }
        self.undo_depth -= 1;
        if self.undo_depth == 0 {
            let (before, before_keys) = self.pending_before.take().unwrap_or_default();
            let description = std::mem::take(&mut self.pending_description);
            let after = self.tree.snapshot();
            if before != after {
                let after_keys = self.keys_now();
                self.undo.push(UndoStep {
                    description,
                    before,
                    after,
                    before_keys,
                    after_keys,
                });
            }
        }
    }

    /// `pushSnapshotStep`: one step from a capture taken earlier to the
    /// rundown as it is now, if they differ. Ignored inside an open step.
    /// The rows of `before` are taken to be the rows there are now when
    /// there are as many (an edit in place); otherwise who they were is not
    /// known.
    pub fn push_snapshot_step(&mut self, description: &str, before: Snapshot<C>) {
        let keys = if count_rows(&before) == self.tree.len() {
            self.keys_now()
        } else {
            Vec::new()
        };
        self.push_keyed_step(description, before, keys);
    }

    fn push_keyed_step(&mut self, description: &str, before: Snapshot<C>, before_keys: Vec<u64>) {
        if self.restoring || self.undo_depth > 0 {
            return;
        }
        let after = self.tree.snapshot();
        if before != after {
            let after_keys = self.keys_now();
            self.undo.push(UndoStep {
                description: description.to_string(),
                before,
                after,
                before_keys,
                after_keys,
            });
        }
    }

    /// The key of every row, in document order; rows without one get one.
    fn keys_now(&mut self) -> Vec<u64> {
        let mut keys = Vec::new();
        for id in self.tree.all() {
            let next = &mut self.next_row_key;
            let key = *self.row_keys.entry(id).or_insert_with(|| {
                *next += 1;
                *next
            });
            self.key_rows.insert(key, id);
            keys.push(key);
        }
        keys
    }

    /// Starts capturing an Inspector edit (`InspectorUndo`): the rundown as
    /// it is when work on a field starts. A capture already in progress is
    /// kept, so one step covers the whole edit.
    pub fn begin_edit_capture(&mut self, description: &str) {
        if self.restoring || self.edit_capture.is_some() {
            return;
        }
        let keys = self.keys_now();
        self.edit_capture = Some((description.to_string(), self.tree.snapshot(), keys));
    }

    /// Ends an Inspector edit and records it as an undo step if it changed
    /// anything. Also runs before any rundown operation opens its own step.
    pub fn commit_edit_capture(&mut self) {
        if let Some((description, before, keys)) = self.edit_capture.take() {
            self.push_keyed_step(&description, before, keys);
        }
    }

    /// [`Self::commit_edit_capture`] under the description known when the
    /// edit ends: `InspectorUndo::commit` names the step after the item as it
    /// is then, so a label typed during the edit is the one in the step.
    pub fn commit_edit_capture_as(&mut self, description: &str) {
        if let Some((_, before, keys)) = self.edit_capture.take() {
            self.push_keyed_step(description, before, keys);
        }
    }

    /// Whether it has edit capture.
    pub fn has_edit_capture(&self) -> bool {
        self.edit_capture.is_some()
    }

    /// Edit > Undo. Returns whether there was a step to take back.
    pub fn undo(&mut self) -> bool {
        match self.undo.undo_keyed() {
            Some((snapshot, keys)) => {
                let (snapshot, keys) = (snapshot.clone(), keys.to_vec());
                self.restore_keyed(&snapshot, &keys);
                true
            }
            None => false,
        }
    }

    /// Edit > Redo.
    pub fn redo(&mut self) -> bool {
        match self.undo.redo_keyed() {
            Some((snapshot, keys)) => {
                let (snapshot, keys) = (snapshot.clone(), keys.to_vec());
                self.restore_keyed(&snapshot, &keys);
                true
            }
            None => false,
        }
    }

    /// `restoreFromSnapshot`: the rundown is emptied and built again from the
    /// snapshot. Every row is new afterwards, so every id held elsewhere is
    /// stale; `StructureChanged` says so.
    pub fn restore_from_snapshot(&mut self, snapshot: &Snapshot<C>) {
        self.restore_keyed(snapshot, &[]);
    }

    /// [`Self::restore_from_snapshot`] with who each snapshot row was
    /// (`keys`, in document order; empty when not known). A rebuilt row
    /// whose key a row had before the restore is that row again, and
    /// `Effect::Rebuilt` names the pair; a row the restore brings back, or
    /// one whose key is not known, pairs with nothing.
    fn restore_keyed(&mut self, snapshot: &Snapshot<C>, keys: &[u64]) {
        // A capture in progress describes a rundown that is about to be
        // replaced (`s_beforeRestore`).
        self.edit_capture = None;
        self.restoring = true;

        // Every row a key was last given to, rows removed since included.
        let before = self.key_rows.clone();
        self.row_keys.clear();
        let mark = self.effects.len();

        self.remove_all_items();
        let mut at = 0;
        let mut rows = Vec::new();
        for data in snapshot {
            let end = self.tree.child_count(None);
            let id = self.tree.insert_data(None, end, data, 2);
            self.note_read(id);
            self.key_rebuilt(data, Some(id), keys, &mut at, &before, &mut rows);
        }
        self.register_banks_after_restore();

        // Ahead of the `StructureChanged` that `remove_all_items` pushed, so
        // on-air still holds the old rows' state when it hears it.
        self.effects.insert(mark, Effect::Rebuilt { rows });
        self.restoring = false;
    }

    /// Gives the rebuilt row `id` (made from `data`) and its children the
    /// keys their data had, walking `keys` in document order as the data
    /// does (rows deeper than the rebuild keeps still use up their keys).
    fn key_rebuilt(
        &mut self,
        data: &ItemData<C>,
        id: Option<ItemId>,
        keys: &[u64],
        at: &mut usize,
        before: &std::collections::HashMap<u64, ItemId>,
        rows: &mut Vec<(ItemId, ItemId)>,
    ) {
        let key = keys.get(*at).copied();
        *at += 1;
        if let (Some(id), Some(key)) = (id, key) {
            self.row_keys.insert(id, key);
            self.key_rows.insert(key, id);
            self.next_row_key = self.next_row_key.max(key);
            if let Some(&old) = before.get(&key) {
                rows.push((old, id));
            }
        }
        let children = id
            .map(|id| self.tree.children(Some(id)).to_vec())
            .unwrap_or_default();
        for (n, child) in data.children.iter().enumerate() {
            self.key_rebuilt(child, children.get(n).copied(), keys, at, before, rows);
        }
    }

    /// Bank assignments come back from the commands of the rebuilt rows. The
    /// original only looked at top level rows here, so a bank held by an item
    /// inside a group stopped answering its hotkey after any undo; every row
    /// is looked at (see PORTING.md).
    fn register_banks_after_restore(&mut self) {
        for id in self.tree.all() {
            let bank = self.tree.command(id).trigger_bank();
            if bank > 0 {
                for changed in self.banks.assign(bank, (self.id, id)) {
                    self.effects.push(Effect::BankAssignmentChanged {
                        bank: changed,
                        assigned: changed == bank,
                    });
                }
            }
        }
    }
}

/// Rows in detached data, children included.
fn count_rows<C>(data: &[ItemData<C>]) -> usize {
    data.iter().map(|d| 1 + count_rows(&d.children)).sum()
}
