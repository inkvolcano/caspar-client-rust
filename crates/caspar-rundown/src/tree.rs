//! The item tree: what `QTreeWidget` held for the rundown.
//!
//! Items live in an arena and are named by [`ItemId`]. An id is never reused,
//! so an id kept by something else (an autoplay queue, a trigger bank) can be
//! checked for still naming a row, which a `QTreeWidgetItem*` could not.

use caspar_common::id_hash::IdMap;

use crate::item::{Item, ItemData, Share, Shared};

/// Groups are allowed at depth 0 and 1, other items at depth 0, 1 and 2.
pub const MAX_GROUP_DEPTH: usize = 1;
/// The deepest any item may sit: inside a group that is inside a group.
pub const MAX_ITEM_DEPTH: usize = 2;

/// Names one row of one rundown for as long as the row exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemId(u64);

impl ItemId {
    /// The number behind the id, for logs.
    pub fn raw(self) -> u64 {
        self.0
    }
}

/// A row: the item and the state the tree kept beside it.
#[derive(Debug)]
pub struct Node<C> {
    /// The item on this row.
    pub item: Shared<Item<C>>,
    /// `QTreeWidgetItem::isExpanded`. Only ever true for a group.
    pub expanded: bool,
    /// `AbstractRundownWidget::setActive`: the last item fired on its channel.
    pub active: bool,
    /// `AbstractRundownWidget::setUsed`: dimmed as already played.
    pub used: bool,
    parent: Option<ItemId>,
    children: Vec<ItemId>,
}

impl<C> Node<C> {
    /// The row's parent, `None` at the top level.
    pub fn parent(&self) -> Option<ItemId> {
        self.parent
    }

    /// The child items.
    pub fn children(&self) -> &[ItemId] {
        &self.children
    }
}

/// The item tree: rows in an arena, named by [`ItemId`].
#[derive(Debug)]
pub struct Tree<C> {
    nodes: IdMap<ItemId, Node<C>>,
    root: Vec<ItemId>,
    next_id: u64,
    /// Bumped on every row put in, taken out or moved: the model's
    /// `rowsAboutToBeInserted`/`rowsAboutToBeRemoved`, which make Qt's
    /// selection model finalize its current selection.
    changes: u64,
}

impl<C> Default for Tree<C> {
    fn default() -> Self {
        Tree {
            nodes: IdMap::default(),
            root: Vec::new(),
            next_id: 1,
            changes: 0,
        }
    }
}

impl<C> Tree<C> {
    /// Creates a `Tree` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether it is empty.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The row whose [`ItemId::raw`] is `raw`, if this tree has it: for
    /// views that name rows by number (the Inspector does, every frame).
    pub fn id_from_raw(&self, raw: u64) -> Option<ItemId> {
        let id = ItemId(raw);
        self.nodes.contains_key(&id).then_some(id)
    }

    /// Whether the key is present.
    pub fn contains(&self, id: ItemId) -> bool {
        self.nodes.contains_key(&id)
    }

    /// The entry for the key, if any.
    pub fn get(&self, id: ItemId) -> Option<&Node<C>> {
        self.nodes.get(&id)
    }

    /// The get, for changing.
    pub fn get_mut(&mut self, id: ItemId) -> Option<&mut Node<C>> {
        self.nodes.get_mut(&id)
    }

    /// The node behind an id that is known to be in the tree.
    ///
    /// # Panics
    /// When the id is not in the tree.
    pub fn node(&self, id: ItemId) -> &Node<C> {
        &self.nodes[&id]
    }

    /// The node, for changing.
    pub fn node_mut(&mut self, id: ItemId) -> &mut Node<C> {
        self.nodes.get_mut(&id).expect("item is in the tree")
    }

    /// The item on row `id`.
    pub fn item(&self, id: ItemId) -> &Item<C> {
        &self.node(id).item
    }

    /// The command of the item on row `id`.
    pub fn command(&self, id: ItemId) -> &C {
        &self.node(id).item.command
    }

    /// Whether it is group.
    pub fn is_group(&self, id: ItemId) -> bool {
        self.nodes.get(&id).is_some_and(|node| node.item.is_group())
    }

    /// The parent of row `id`, `None` at the top level.
    pub fn parent(&self, id: ItemId) -> Option<ItemId> {
        self.nodes.get(&id).and_then(|node| node.parent)
    }

    /// The rows directly under `parent`; the top level for `None`.
    pub fn children(&self, parent: Option<ItemId>) -> &[ItemId] {
        match parent {
            None => &self.root,
            Some(id) => self.nodes.get(&id).map_or(&[], |node| &node.children[..]),
        }
    }

    /// The rows at the top level, in order.
    pub fn top_level(&self) -> &[ItemId] {
        &self.root
    }

    /// Number of children of `parent` (`None`: the top level).
    pub fn child_count(&self, parent: Option<ItemId>) -> usize {
        self.children(parent).len()
    }

    /// Child `index` of `parent` (`None`: the top level).
    pub fn child(&self, parent: Option<ItemId>, index: usize) -> Option<ItemId> {
        self.children(parent).get(index).copied()
    }

    /// The item's row among its siblings: `QModelIndex::row`.
    pub fn row(&self, id: ItemId) -> Option<usize> {
        let node = self.nodes.get(&id)?;
        self.children(node.parent)
            .iter()
            .position(|&child| child == id)
    }

    /// `RundownTreeBaseWidget::getItemDepth`: 0 at the top level.
    pub fn depth(&self, id: ItemId) -> usize {
        let mut depth = 0;
        let mut parent = self.parent(id);
        while let Some(p) = parent {
            depth += 1;
            parent = self.parent(p);
        }
        depth
    }

    /// Whether `ancestor` is `id` or sits above it.
    pub fn is_self_or_ancestor(&self, ancestor: ItemId, id: ItemId) -> bool {
        let mut at = Some(id);
        while let Some(current) = at {
            if current == ancestor {
                return true;
            }
            at = self.parent(current);
        }
        false
    }

    /// Whether any direct child of `id` is a group.
    pub fn has_inner_groups(&self, id: ItemId) -> bool {
        self.children(Some(id))
            .iter()
            .any(|&child| self.is_group(child))
    }

    /// The item and everything under it, parents before children.
    pub fn subtree(&self, id: ItemId) -> Vec<ItemId> {
        let mut out = Vec::new();
        self.walk_from(vec![id], &mut out);
        out
    }

    /// Takes the rows on `stack` from its end, each with everything under
    /// it, into `out`.
    fn walk_from(&self, mut stack: Vec<ItemId>, out: &mut Vec<ItemId>) {
        while let Some(at) = stack.pop() {
            if !self.contains(at) {
                continue;
            }
            out.push(at);
            stack.extend(self.children(Some(at)).iter().rev());
        }
    }

    /// Every item in document order.
    pub fn all(&self) -> Vec<ItemId> {
        let mut out = Vec::with_capacity(self.len());
        self.walk_from(self.root.iter().rev().copied().collect(), &mut out);
        out
    }

    /// Whether every ancestor is expanded, so the row is on screen.
    fn is_shown(&self, id: ItemId) -> bool {
        let mut parent = self.parent(id);
        while let Some(p) = parent {
            if !self.node(p).expanded {
                return false;
            }
            parent = self.parent(p);
        }
        true
    }

    /// The rows on screen, top to bottom: children appear only under an
    /// expanded parent.
    pub fn visible(&self) -> Vec<ItemId> {
        self.all()
            .into_iter()
            .filter(|&id| self.is_shown(id))
            .collect()
    }

    /// `QTreeWidget::itemBelow`: the next row on screen.
    pub fn item_below(&self, id: ItemId) -> Option<ItemId> {
        let visible = self.visible();
        let at = visible.iter().position(|&row| row == id)?;
        visible.get(at + 1).copied()
    }

    /// `QTreeWidget::itemAbove`: the previous row on screen.
    pub fn item_above(&self, id: ItemId) -> Option<ItemId> {
        let visible = self.visible();
        let at = visible.iter().position(|&row| row == id)?;
        at.checked_sub(1).map(|above| visible[above])
    }

    /// How many times rows were put in, taken out or moved (see
    /// [`crate::selection`]: each of those finalizes Qt's selection).
    pub(crate) fn structure_changes(&self) -> u64 {
        self.changes
    }

    fn allocate(&mut self) -> ItemId {
        let id = ItemId(self.next_id);
        self.next_id += 1;
        id
    }

    fn siblings_mut(&mut self, parent: Option<ItemId>) -> &mut Vec<ItemId> {
        match parent {
            None => &mut self.root,
            Some(id) => {
                &mut self
                    .nodes
                    .get_mut(&id)
                    .expect("parent is in the tree")
                    .children
            }
        }
    }

    /// Adds a row under `parent` at `index`. An index past the end appends,
    /// as `QTreeWidgetItem::insertChild` does not but every caller in the
    /// original relied on by passing a row it had just computed.
    pub fn insert(
        &mut self,
        parent: Option<ItemId>,
        index: usize,
        item: impl Into<Shared<Item<C>>>,
    ) -> ItemId {
        let item = item.into();
        let id = self.allocate();
        self.nodes.insert(
            id,
            Node {
                item,
                expanded: false,
                active: false,
                used: false,
                parent,
                children: Vec::new(),
            },
        );
        let siblings = self.siblings_mut(parent);
        let index = index.min(siblings.len());
        siblings.insert(index, id);
        self.changes += 1;
        id
    }

    /// Adds `item` as the last child of `parent` and returns its row.
    pub fn append(&mut self, parent: Option<ItemId>, item: impl Into<Shared<Item<C>>>) -> ItemId {
        let end = self.child_count(parent);
        self.insert(parent, end, item)
    }

    /// Removes the row and everything under it, and returns the ids that went.
    pub fn remove(&mut self, id: ItemId) -> Vec<ItemId> {
        if !self.contains(id) {
            return Vec::new();
        }
        let gone = self.subtree(id);
        let parent = self.parent(id);
        self.changes += 1;
        self.siblings_mut(parent).retain(|&child| child != id);
        for removed in &gone {
            self.nodes.remove(removed);
        }
        gone
    }

    /// Removes everything.
    pub fn clear(&mut self) {
        self.changes += 1;
        self.nodes.clear();
        self.root.clear();
    }

    /// Moves a row, with everything under it, to `index` under `new_parent`.
    /// The index is where the row ends up, counted after it has been taken
    /// out of where it was. Refused when it would put a row inside itself.
    pub fn move_to(&mut self, id: ItemId, new_parent: Option<ItemId>, index: usize) -> bool {
        if !self.contains(id) {
            return false;
        }
        if let Some(parent) = new_parent {
            if !self.contains(parent) || self.is_self_or_ancestor(id, parent) {
                return false;
            }
        }
        let old_parent = self.parent(id);
        self.siblings_mut(old_parent).retain(|&child| child != id);
        let siblings = self.siblings_mut(new_parent);
        let index = index.min(siblings.len());
        siblings.insert(index, id);
        self.node_mut(id).parent = new_parent;
        self.changes += 1;
        true
    }

    /// Moves a row, with everything under it, to directly after `anchor`,
    /// under the anchor's parent.
    pub fn move_after(&mut self, id: ItemId, anchor: ItemId) -> bool {
        if id == anchor || !self.contains(id) || !self.contains(anchor) {
            return false;
        }
        if self.is_self_or_ancestor(id, anchor) {
            return false;
        }
        let old_parent = self.parent(id);
        self.siblings_mut(old_parent).retain(|&child| child != id);
        let new_parent = self.parent(anchor);
        let row = self.row(anchor).expect("anchor is in the tree");
        self.siblings_mut(new_parent).insert(row + 1, id);
        self.node_mut(id).parent = new_parent;
        self.changes += 1;
        true
    }
}

impl<C: Share> Tree<C> {
    /// The command of the item on row `id`, for changing.
    pub fn command_mut(&mut self, id: ItemId) -> &mut C {
        &mut self.node_mut(id).item.command
    }

    /// The item with everything under it, as detached data.
    pub fn to_data(&self, id: ItemId) -> ItemData<C> {
        let node = self.node(id);
        ItemData {
            item: node.item.clone(),
            expanded: node.item.is_group() && node.expanded,
            children: node
                .children
                .iter()
                .map(|&child| self.to_data(child))
                .collect(),
        }
    }

    /// The whole rundown as detached data: `serializeTree`.
    pub fn snapshot(&self) -> Vec<ItemData<C>> {
        self.root.iter().map(|&id| self.to_data(id)).collect()
    }

    /// Adds detached data as a row with its children, down to `levels` levels
    /// below it; anything deeper is left out, as the original's three nested
    /// loops left it out.
    pub fn insert_data(
        &mut self,
        parent: Option<ItemId>,
        index: usize,
        data: &ItemData<C>,
        levels: usize,
    ) -> ItemId {
        let id = self.insert(parent, index, data.item.clone());
        if data.item.is_group() {
            self.node_mut(id).expanded = data.expanded;
            if levels > 0 {
                for child in &data.children {
                    let end = self.child_count(Some(id));
                    self.insert_data(Some(id), end, child, levels - 1);
                }
            }
        }
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf(label: &str) -> Item<()> {
        Item::new("MOVIE", label, "", "", ())
    }

    fn group(label: &str) -> Item<()> {
        Item::new("GROUP", label, "", "", ())
    }

    #[test]
    fn a_snapshot_keeps_what_it_was_and_shares_the_rows_that_did_not_change() {
        let mut tree = Tree::new();
        let top = tree.append(None, group("G"));
        let a = tree.append(Some(top), leaf("a"));
        tree.append(Some(top), leaf("b"));
        let before = tree.snapshot();
        tree.node_mut(a).item.label = "changed".into();
        let after = tree.snapshot();
        assert_eq!(before[0].children[0].item.label, "a");
        assert_eq!(after[0].children[0].item.label, "changed");
        assert_ne!(before, after);
        assert!(before[0].item.is_same_copy(&after[0].item));
        assert!(!before[0].children[0]
            .item
            .is_same_copy(&after[0].children[0].item));
        assert!(before[0].children[1]
            .item
            .is_same_copy(&after[0].children[1].item));
        // Equal by value, too, when the copies are not the same one.
        tree.node_mut(a).item.label = "a".into();
        assert_eq!(tree.snapshot(), before);
    }

    fn labels(tree: &Tree<()>, ids: &[ItemId]) -> Vec<String> {
        ids.iter().map(|&id| tree.item(id).label.clone()).collect()
    }

    fn sample() -> (Tree<()>, ItemId, ItemId, ItemId) {
        // a, G[ b, H[ c ] ], d
        let mut tree = Tree::new();
        tree.append(None, leaf("a"));
        let g = tree.append(None, group("G"));
        tree.append(Some(g), leaf("b"));
        let h = tree.append(Some(g), group("H"));
        let c = tree.append(Some(h), leaf("c"));
        tree.append(None, leaf("d"));
        (tree, g, h, c)
    }

    #[test]
    fn depth_counts_parents() {
        let (tree, g, h, c) = sample();
        assert_eq!(tree.depth(g), 0);
        assert_eq!(tree.depth(h), 1);
        assert_eq!(tree.depth(c), 2);
    }

    #[test]
    fn document_order_is_parents_before_children() {
        let (tree, ..) = sample();
        assert_eq!(labels(&tree, &tree.all()), ["a", "G", "b", "H", "c", "d"]);
    }

    #[test]
    fn collapsed_groups_hide_their_rows() {
        let (mut tree, g, h, c) = sample();
        assert_eq!(labels(&tree, &tree.visible()), ["a", "G", "d"]);
        tree.node_mut(g).expanded = true;
        assert_eq!(labels(&tree, &tree.visible()), ["a", "G", "b", "H", "d"]);
        tree.node_mut(h).expanded = true;
        assert_eq!(tree.item_below(h), Some(c));
        assert_eq!(tree.item_above(c), Some(h));
        assert_eq!(tree.item_above(tree.top_level()[0]), None);
    }

    #[test]
    fn removing_a_group_takes_everything_under_it() {
        let (mut tree, g, h, c) = sample();
        let gone = tree.remove(g);
        assert_eq!(gone.len(), 4);
        assert!(!tree.contains(h) && !tree.contains(c));
        assert_eq!(labels(&tree, &tree.all()), ["a", "d"]);
    }

    #[test]
    fn ids_are_not_reused() {
        let mut tree = Tree::new();
        let a = tree.append(None, leaf("a"));
        tree.remove(a);
        let b = tree.append(None, leaf("b"));
        assert_ne!(a, b);
    }

    #[test]
    fn a_row_cannot_be_moved_into_itself() {
        let (mut tree, g, h, _) = sample();
        assert!(!tree.move_to(g, Some(h), 0));
        assert!(!tree.move_to(g, Some(g), 0));
        assert!(tree.move_to(h, None, 0));
        assert_eq!(labels(&tree, tree.top_level()), ["H", "a", "G", "d"]);
        assert_eq!(tree.depth(h), 0);
    }

    #[test]
    fn data_round_trips_and_drops_what_is_too_deep() {
        let (mut tree, g, ..) = sample();
        tree.node_mut(g).expanded = true;
        let data = tree.to_data(g);
        assert!(data.expanded);
        assert!(data.has_inner_groups());

        let mut other = Tree::new();
        let copy = other.insert_data(None, 0, &data, 2);
        assert_eq!(other.to_data(copy), data);

        let mut shallow = Tree::new();
        let copy = shallow.insert_data(None, 0, &data, 1);
        assert_eq!(labels(&shallow, &shallow.subtree(copy)), ["G", "b", "H"]);
    }
}
