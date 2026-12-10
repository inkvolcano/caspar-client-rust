//! The rundown's selection as Qt's `QItemSelectionModel` keeps it (work item
//! 425).
//!
//! The original's rundown is a `QTreeWidget` in extended selection mode, and
//! what is selected after an operation is what Qt's selection model makes of
//! the calls the operation makes:
//!
//! - `setCurrentItem(item)` selects by `QAbstractItemView::selectionCommand`,
//!   which reads `QGuiApplication::keyboardModifiers()`: with nothing held it
//!   is ClearAndSelect (the row alone), with Ctrl held it is Toggle (the row
//!   is added to the selection, or taken out of it if it was in), with Shift
//!   held SelectCurrent. Every rundown key is a Ctrl key (Ctrl+Up, Ctrl+G,
//!   Ctrl+L, ...), so the row an operation makes current after Ctrl+Up is
//!   added to what was selected, not selected alone. [`Held`] is what the
//!   operator holds.
//! - A row taken out of the tree (deleted, or taken to be put back elsewhere)
//!   leaves the selection; a row put in is not selected.
//! - The selection is a list of ranges and a "current selection" that the
//!   next command without `Current` merges into them. `selectedItems()`
//!   lists the ranges in that order, which is the order Copy writes rows in.
//!   Rows put in or taken out also merge it (`finalize()` on
//!   `rowsAboutToBeInserted`/`rowsAboutToBeRemoved`), so a Shift
//!   `setCurrentItem` after an insert adds to what was selected instead of
//!   replacing it.
//!
//! The rundown's rows are whole rows and every range here is one row (the
//! client selects rows one at a time: `setSelected`, `setCurrentItem`), so a
//! range is an [`ItemId`] and the ranges are a list of them.
//! `QItemSelection::merge` is ported as it is: a row selected again moves to
//! the end, Toggle takes out what was in and adds what was not, Deselect only
//! takes out.

use crate::tree::ItemId;

/// The keyboard modifiers held while the rundown is changed:
/// `QGuiApplication::keyboardModifiers()` as the original's selection model
/// reads it. Ctrl is Cmd on macOS, as Qt's ControlModifier is there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Held {
    /// Ctrl (Cmd on macOS).
    pub ctrl: bool,
    /// Shift.
    pub shift: bool,
}

impl Held {
    /// Nothing held.
    pub const NONE: Held = Held {
        ctrl: false,
        shift: false,
    };
    /// Ctrl alone: every rundown shortcut but Delete.
    pub const CTRL: Held = Held {
        ctrl: true,
        shift: false,
    };
    /// Ctrl+Shift: Duplicate, Paste as Linked Clones.
    pub const CTRL_SHIFT: Held = Held {
        ctrl: true,
        shift: true,
    };
}

/// `QItemSelectionModel::SelectionFlag` without the row/column bits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Command {
    #[default]
    Select,
    Deselect,
    Toggle,
}

/// `QItemSelectionModel`'s `ranges`, `currentSelection` and
/// `currentCommand`, with one row per range.
#[derive(Debug, Clone, Default)]
pub(crate) struct QtSelection {
    ranges: Vec<ItemId>,
    current: Vec<ItemId>,
    command: Command,
}

/// `QItemSelection::merge`.
fn merge(base: &mut Vec<ItemId>, other: &[ItemId], command: Command) {
    if other.is_empty() {
        return;
    }
    let intersections: Vec<ItemId> = other
        .iter()
        .copied()
        .filter(|id| base.contains(id))
        .collect();
    base.retain(|id| !intersections.contains(id));
    if command == Command::Deselect {
        return;
    }
    for &id in other {
        // Only Toggle splits the new selection by what was already in.
        if command == Command::Toggle && intersections.contains(&id) {
            continue;
        }
        if !base.contains(&id) {
            base.push(id);
        }
    }
}

impl QtSelection {
    /// `QItemSelectionModel::select(selection, command)`: `clear` is
    /// `Clear`, `current` is `Current`, `command` is `Select`, `Deselect` or
    /// `Toggle` (`None` for neither).
    pub(crate) fn select(
        &mut self,
        rows: &[ItemId],
        clear: bool,
        current: bool,
        command: Option<Command>,
    ) {
        if !clear && command.is_none() {
            // NoUpdate.
            return;
        }
        if clear {
            self.ranges.clear();
            self.current.clear();
        }
        // Without Current the current selection is merged in and a new one
        // starts.
        if !current {
            let finished = std::mem::take(&mut self.current);
            merge(&mut self.ranges, &finished, self.command);
        }
        if let Some(command) = command {
            self.command = command;
            self.current = rows.to_vec();
        }
    }

    /// `setCurrentIndex(index, selectionCommand(index))` with `held` held:
    /// ClearAndSelect, Toggle with Ctrl, SelectCurrent with Shift.
    pub(crate) fn select_current(&mut self, row: Option<ItemId>, held: Held) {
        let rows: Vec<ItemId> = row.into_iter().collect();
        if held.shift {
            self.select(&rows, false, true, Some(Command::Select));
        } else if held.ctrl {
            self.select(&rows, false, false, Some(Command::Toggle));
        } else {
            self.select(&rows, true, false, Some(Command::Select));
        }
    }

    /// `clearSelection()`.
    pub(crate) fn clear(&mut self) {
        self.ranges.clear();
        self.current.clear();
        self.command = Command::Select;
    }

    /// `QItemSelectionModelPrivate::finalize`: the current selection is
    /// merged into the ranges, so the next `Current` command starts a new
    /// one instead of replacing it. The model runs it first on
    /// `rowsAboutToBeInserted` and `rowsAboutToBeRemoved`.
    pub(crate) fn finalize(&mut self) {
        let finished = std::mem::take(&mut self.current);
        merge(&mut self.ranges, &finished, self.command);
    }

    /// `rowsAboutToBeRemoved`: the current selection is finalized, then rows
    /// leaving the tree leave the selection.
    pub(crate) fn remove(&mut self, gone: &[ItemId]) {
        self.finalize();
        self.ranges.retain(|id| !gone.contains(id));
        self.current.retain(|id| !gone.contains(id));
    }

    /// `selectedIndexes()`: the ranges with the current selection merged in,
    /// in the order `selectedItems()` lists them.
    pub(crate) fn selected(&self) -> Vec<ItemId> {
        let mut rows = self.ranges.clone();
        merge(&mut rows, &self.current, self.command);
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::basic::BasicCommand;
    use crate::tree::Tree;

    fn ids(n: usize) -> Vec<ItemId> {
        let mut tree: Tree<BasicCommand> = Tree::new();
        (0..n)
            .map(|i| tree.append(None, crate::basic::make::item("MOVIE", &format!("{i}"))))
            .collect()
    }

    #[test]
    fn set_current_item_with_nothing_held_selects_the_row_alone() {
        let r = ids(3);
        let mut s = QtSelection::default();
        s.select(&[r[0]], false, false, Some(Command::Select));
        s.select(&[r[1]], false, false, Some(Command::Select));
        s.select_current(Some(r[2]), Held::NONE);
        assert_eq!(s.selected(), [r[2]]);
    }

    #[test]
    fn set_current_item_with_ctrl_held_toggles_the_row() {
        let r = ids(3);
        let mut s = QtSelection::default();
        s.select(&[r[0]], false, false, Some(Command::Select));
        s.select_current(Some(r[2]), Held::CTRL);
        assert_eq!(s.selected(), [r[0], r[2]]);
        // Twice: out again (what Reload does under Ctrl+L).
        s.select_current(Some(r[2]), Held::CTRL);
        assert_eq!(s.selected(), [r[0]]);
    }

    #[test]
    fn set_current_item_with_shift_held_replaces_the_current_selection() {
        let r = ids(3);
        let mut s = QtSelection::default();
        s.select(&[r[0]], false, false, Some(Command::Select));
        s.select(&[r[1]], false, false, Some(Command::Select));
        s.select_current(Some(r[2]), Held::CTRL_SHIFT);
        assert_eq!(s.selected(), [r[0], r[2]]);
    }

    #[test]
    fn a_row_selected_again_moves_to_the_end() {
        let r = ids(3);
        let mut s = QtSelection::default();
        for &id in &[r[0], r[1], r[0]] {
            s.select(&[id], false, false, Some(Command::Select));
        }
        assert_eq!(s.selected(), [r[1], r[0]]);
    }

    #[test]
    fn an_insert_or_removal_finalizes_the_current_selection() {
        // Qt: rowsAboutToBeInserted/Removed finalize(), so SelectCurrent
        // afterwards adds to the selection instead of replacing it.
        let r = ids(4);
        let mut s = QtSelection::default();
        s.select_current(Some(r[0]), Held::NONE);
        s.finalize();
        s.select_current(Some(r[1]), Held::CTRL_SHIFT);
        assert_eq!(s.selected(), [r[0], r[1]]);

        let mut s = QtSelection::default();
        s.select_current(Some(r[0]), Held::NONE);
        s.remove(&[r[3]]);
        s.select_current(Some(r[2]), Held::CTRL_SHIFT);
        assert_eq!(s.selected(), [r[0], r[2]]);

        // Without either, Shift replaces it, as before.
        let mut s = QtSelection::default();
        s.select_current(Some(r[0]), Held::NONE);
        s.select_current(Some(r[2]), Held::CTRL_SHIFT);
        assert_eq!(s.selected(), [r[2]]);
    }

    #[test]
    fn removed_rows_leave_the_selection() {
        let r = ids(3);
        let mut s = QtSelection::default();
        s.select(&[r[0]], false, false, Some(Command::Select));
        s.select(&[r[1]], false, false, Some(Command::Select));
        s.remove(&[r[1]]);
        assert_eq!(s.selected(), [r[0]]);
        s.clear();
        assert!(s.selected().is_empty());
    }
}
