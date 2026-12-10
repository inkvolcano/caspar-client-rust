//! The mouse on the rundown tree, as Qt's item view handles it.
//!
//! The rundown is a `QTreeWidget` in `ExtendedSelection` mode with drags
//! enabled (`RundownTreeWidget.ui`); `RundownTreeBaseWidget` lets
//! `QAbstractItemView::mousePressEvent` and `mouseReleaseEvent` do the
//! selecting, replaces `mouseMoveEvent` (so a drag never extends the
//! selection, and there is no rubber band) and adds nothing for the other
//! buttons. What a click does is therefore Qt's, and this module is Qt 6's
//! rules for it, checked click by click against the original by
//! `oracle/rundown_mouse` (`caspar-ui/tests/rundown_mouse.rs`):
//!
//! * `QAbstractItemViewPrivate::extendedSelectionCommand`: on a press, Shift
//!   selects from the anchor (any button but the right one), Ctrl toggles
//!   (left and middle), a press on a selected row without either changes
//!   nothing yet, any other press selects only the row. Right with Ctrl or
//!   Shift selects nothing. On the release, a click on a selected row (not
//!   with the right button) or on the empty space under the rows selects
//!   only that row, or nothing.
//! * Every press on a row makes it the current row, whatever the button and
//!   the selection did.
//! * The anchor for Shift is where the last press without Shift was
//!   (`currentSelectionStartIndex`), the empty space included; with no
//!   anchor, the current row.
//! * `QItemSelectionModel` keeps the selection as committed ranges plus the
//!   one being built: Shift replaces only the latter, so rows Ctrl-picked
//!   before stay. `QTreeViewPrivate::select` cuts a Shift range into one
//!   range per parent, a group's rows before the rows around it, and
//!   `QItemSelection::merge` splits ranges it overlaps and puts the pieces
//!   last. `QTreeWidget::selectedItems` lists the ranges in that order, which
//!   is the order Copy writes rows in.
//! * The second press of a double click is no press for the selection
//!   (`QTreeView::mouseDoubleClickEvent`, unless it lands on another row):
//!   a group with rows in it opens or closes instead, with any button.

use crate::{ItemId, Rundown, RundownCommand};

/// A mouse button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Button {
    /// The left (primary) button.
    Left,
    /// The right (secondary) button.
    Right,
    /// The middle button.
    Middle,
}

/// A press or release on the tree: the row under the pointer (`None` for
/// the space under the rows) and the modifiers held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Click {
    /// The row under the pointer, `None` past the last row.
    pub item: Option<ItemId>,
    /// The button.
    pub button: Button,
    /// Ctrl (Command on macOS) held.
    pub ctrl: bool,
    /// Shift held.
    pub shift: bool,
}

/// What a press or release did besides the selection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// `QAbstractItemView::clicked` (left button, released on the row it
    /// was pressed on): `RundownTreeWidget::itemClicked` sends the
    /// Inspector the current row again.
    pub clicked: bool,
    /// A group opened or closed (double click).
    pub toggled: Option<(ItemId, bool)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Merge {
    Select,
    Deselect,
    Toggle,
}

/// Rows of one parent, top down: a `QItemSelectionRange`.
type Range = Vec<ItemId>;

/// `QItemSelectionModel::SelectionFlags` as the mouse uses them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Flags {
    clear: bool,
    merge: Option<Merge>,
    current: bool,
}

impl Flags {
    const NO_UPDATE: Flags = Flags {
        clear: false,
        merge: None,
        current: false,
    };
    const CLEAR: Flags = Flags {
        clear: true,
        merge: None,
        current: false,
    };
    const CLEAR_AND_SELECT: Flags = Flags {
        clear: true,
        merge: Some(Merge::Select),
        current: false,
    };
    const SELECT: Flags = Flags {
        clear: false,
        merge: Some(Merge::Select),
        current: false,
    };
    const SELECT_CURRENT: Flags = Flags {
        clear: false,
        merge: Some(Merge::Select),
        current: true,
    };
    const TOGGLE: Flags = Flags {
        clear: false,
        merge: Some(Merge::Toggle),
        current: false,
    };
}

/// `QItemSelectionModel` and the press state of `QAbstractItemView` for one
/// rundown. Kept beside the rundown: when the selection has been changed
/// some other way (keys, a menu, an edit) it starts again from that
/// selection.
#[derive(Clone, Debug, Default)]
pub struct MouseSelection {
    /// `ranges`.
    ranges: Vec<Range>,
    /// `currentSelection`.
    building: Vec<Range>,
    /// `currentCommand`.
    merge: Option<Merge>,
    /// `currentSelectionStartIndex`; `None` is an invalid index.
    anchor: Option<ItemId>,
    /// `pressedIndex`.
    pressed: Option<ItemId>,
    /// `pressedAlreadySelected`.
    pressed_selected: bool,
    /// `noSelectionOnMousePress`.
    no_selection_on_press: bool,
    /// `releaseFromDoubleClick`.
    release_from_double: bool,
    /// The current row and selection this left behind, to notice changes
    /// made elsewhere.
    left: Option<(Option<ItemId>, Vec<ItemId>)>,
}

impl MouseSelection {
    /// Starts again from the rundown's selection when it is not the one this
    /// left: what was selected becomes the range being built (as a
    /// `setCurrentIndex` with `ClearAndSelect` leaves it) and the anchor
    /// falls back to the current row.
    fn sync<C: RundownCommand>(&mut self, rundown: &Rundown<C>) {
        let now = (rundown.current(), rundown.selected_in_pick_order());
        let tree = rundown.tree();
        if self.left.as_ref() == Some(&now) {
            // Rows may have gone: forget them.
            for ranges in [&mut self.ranges, &mut self.building] {
                for range in ranges.iter_mut() {
                    range.retain(|&id| tree.contains(id));
                }
                ranges.retain(|range| !range.is_empty());
            }
            for row in [&mut self.anchor, &mut self.pressed] {
                if row.is_some_and(|id| !tree.contains(id)) {
                    *row = None;
                }
            }
            return;
        }
        self.ranges.clear();
        self.building = now.1.iter().map(|&id| vec![id]).collect();
        self.merge = Some(Merge::Select);
        self.anchor = None;
        self.pressed = None;
        self.pressed_selected = false;
        self.no_selection_on_press = false;
        self.release_from_double = false;
    }

    fn is_selected(&self, item: Option<ItemId>) -> bool {
        item.is_some_and(|item| self.selection().contains(&item))
    }

    /// `QItemSelectionModel::selection()` as `selectedItems` lists it.
    fn selection(&self) -> Vec<ItemId> {
        let mut ranges = self.ranges.clone();
        if let Some(merge) = self.merge {
            merge_into(&mut ranges, &self.building, merge);
        }
        let mut items = Vec::new();
        for id in ranges.into_iter().flatten() {
            if !items.contains(&id) {
                items.push(id);
            }
        }
        items
    }

    /// `QItemSelectionModel::select(selection, command)`.
    fn select(&mut self, selection: Vec<Range>, flags: Flags) {
        if flags == Flags::NO_UPDATE {
            return;
        }
        if flags.clear {
            self.ranges.clear();
            self.building.clear();
        }
        if !flags.current {
            // `finalize`
            if let Some(merge) = self.merge {
                let building = std::mem::take(&mut self.building);
                merge_into(&mut self.ranges, &building, merge);
            }
            self.building.clear();
        }
        if let Some(merge) = flags.merge {
            self.merge = Some(merge);
            self.building = selection;
        }
    }

    /// Hands the selection to the rundown, with `current` as its current row.
    fn apply<C: RundownCommand>(&mut self, rundown: &mut Rundown<C>, current: Option<ItemId>) {
        let selected = self.selection();
        rundown.select(current, &selected);
        self.left = Some((rundown.current(), rundown.selected_in_pick_order()));
    }

    /// `QAbstractItemViewPrivate::extendedSelectionCommand` on a press.
    fn press_command(&self, item: Option<ItemId>, click: Click) -> Flags {
        let right = click.button == Button::Right;
        if (click.shift || click.ctrl) && right {
            return Flags::NO_UPDATE;
        }
        if !click.shift && !click.ctrl && self.is_selected(item) {
            return Flags::NO_UPDATE;
        }
        if item.is_none() && !right && !click.shift && !click.ctrl {
            return Flags::CLEAR;
        }
        if item.is_none() {
            return Flags::NO_UPDATE;
        }
        // "since the press might start a drag, deselect only on release"
        if click.ctrl && !right && self.pressed_selected {
            return Flags::NO_UPDATE;
        }
        Self::modifier_command(click)
    }

    /// The end of `extendedSelectionCommand`: Shift, Ctrl, else only this.
    fn modifier_command(click: Click) -> Flags {
        if click.shift {
            Flags::SELECT_CURRENT
        } else if click.ctrl {
            Flags::TOGGLE
        } else {
            Flags::CLEAR_AND_SELECT
        }
    }

    /// `QAbstractItemView::mousePressEvent` (`double`: the second press of a
    /// double click, `QTreeView::mouseDoubleClickEvent`).
    pub fn press<C: RundownCommand>(
        &mut self,
        rundown: &mut Rundown<C>,
        click: Click,
        double: bool,
    ) -> Outcome {
        self.sync(rundown);
        let item = click.item.filter(|&id| rundown.tree().contains(id));
        let mut outcome = Outcome::default();
        if double {
            // "user clicked outside the items"
            let Some(row) = item else {
                return outcome;
            };
            if Some(row) == self.pressed {
                // `doubleClicked`, then a group with rows opens or closes.
                let tree = rundown.tree();
                if tree.is_group(row) && !tree.children(Some(row)).is_empty() {
                    let open = !tree.node(row).expanded;
                    rundown.set_expanded(row, open);
                    outcome.toggled = Some((row, open));
                }
                self.release_from_double = true;
                return outcome;
            }
        }
        self.release_from_double = false;
        self.pressed_selected = self.is_selected(item);
        self.pressed = item;
        let mut flags = self.press_command(item, click);
        self.no_selection_on_press = flags == Flags::NO_UPDATE || item.is_none();
        if !flags.current {
            self.anchor = item;
        } else if self.anchor.is_none() {
            self.anchor = rundown.current();
        }

        let Some(item) = item else {
            // "Forces a finalize() even if mouse is pressed, but not on a
            // item"; the release clears.
            self.select(Vec::new(), Flags::SELECT);
            self.apply(rundown, rundown.current());
            return outcome;
        };
        if flags.merge == Some(Merge::Toggle) {
            flags.merge = Some(if self.is_selected(Some(item)) {
                Merge::Deselect
            } else {
                Merge::Select
            });
        }
        let ranges = if flags.current {
            tree_select(rundown, self.anchor.unwrap_or(item), item)
        } else {
            vec![vec![item]]
        };
        self.select(ranges, flags);
        self.apply(rundown, Some(item));
        outcome
    }

    /// `QAbstractItemView::mouseReleaseEvent`.
    pub fn release<C: RundownCommand>(
        &mut self,
        rundown: &mut Rundown<C>,
        click: Click,
    ) -> Outcome {
        self.sync(rundown);
        let item = click.item.filter(|&id| rundown.tree().contains(id));
        let from_double = std::mem::take(&mut self.release_from_double);
        let on_pressed = item == self.pressed;
        if self.no_selection_on_press {
            self.no_selection_on_press = false;
            let right = click.button == Button::Right;
            let flags = if ((on_pressed && self.is_selected(item)) || item.is_none())
                && !click.shift
                && !click.ctrl
                && (!right || item.is_none())
            {
                Flags::CLEAR_AND_SELECT
            } else if on_pressed && item.is_some() && click.ctrl && !right {
                Self::modifier_command(click)
            } else {
                Flags::NO_UPDATE
            };
            if flags != Flags::NO_UPDATE {
                self.select(item.map(|id| vec![vec![id]]).unwrap_or_default(), flags);
                self.apply(rundown, rundown.current());
            }
        }
        Outcome {
            clicked: on_pressed && item.is_some() && !from_double && click.button == Button::Left,
            toggled: None,
        }
    }
}

/// `QItemSelection::merge`: ranges of `into` that `other` overlaps are cut
/// (`split`: the part above, then the part below, put last), and `other` is
/// added after them unless it deselects.
fn merge_into(into: &mut Vec<Range>, other: &[Range], merge: Merge) {
    let mut intersections: Vec<Range> = Vec::new();
    for range in other {
        for old in into.iter() {
            let common: Range = old
                .iter()
                .copied()
                .filter(|id| range.contains(id))
                .collect();
            if !common.is_empty() {
                intersections.push(common);
            }
        }
    }
    for cut in &intersections {
        let mut t = 0;
        while t < into.len() {
            if into[t].iter().any(|id| cut.contains(id)) {
                let range = into.remove(t);
                split(&range, cut, into);
            } else {
                t += 1;
            }
        }
    }
    let mut new: Vec<Range> = other.iter().filter(|r| !r.is_empty()).cloned().collect();
    if merge == Merge::Toggle {
        // Only a toggle cuts the new ranges too.
        for cut in &intersections {
            let mut n = 0;
            while n < new.len() {
                if new[n].iter().any(|id| cut.contains(id)) {
                    let range = new.remove(n);
                    split(&range, cut, &mut new);
                } else {
                    n += 1;
                }
            }
        }
    }
    if merge != Merge::Deselect {
        into.extend(new);
    }
}

/// `QItemSelection::split`: what is left of `range` without `cut`, the
/// part above it and then the part below, put at the end of `out`.
fn split(range: &Range, cut: &Range, out: &mut Vec<Range>) {
    let first = range.iter().position(|id| cut.contains(id));
    let last = range.iter().rposition(|id| cut.contains(id));
    if let (Some(first), Some(last)) = (first, last) {
        if first > 0 {
            out.push(range[..first].to_vec());
        }
        if last + 1 < range.len() {
            out.push(range[last + 1..].to_vec());
        }
    }
}

/// `QTreeViewPrivate::select`: the rows on screen from `a` to `b` (either
/// order), as ranges of one parent each. Going into a group's rows sets the
/// range above aside and starts one for them; coming out, theirs is closed
/// and the range above goes on.
fn tree_select<C: RundownCommand>(rundown: &Rundown<C>, a: ItemId, b: ItemId) -> Vec<Range> {
    let tree = rundown.tree();
    let rows = tree.visible();
    let (Some(pa), Some(pb)) = (
        rows.iter().position(|&id| id == a),
        rows.iter().position(|&id| id == b),
    ) else {
        return vec![vec![b]];
    };
    let (top, bottom) = (pa.min(pb), pa.max(pb));
    let row_of = |id: ItemId| {
        tree.children(tree.parent(id))
            .iter()
            .position(|&s| s == id)
            .unwrap_or(0)
    };
    let mut selection: Vec<Range> = Vec::new();
    let mut stack: Vec<Range> = Vec::new();
    let mut current: Range = Vec::new();
    let mut previous: Option<ItemId> = None;
    let mut i = top;
    while i <= bottom {
        let index = rows[i];
        let parent = tree.parent(index);
        match previous {
            Some(prev) if parent == tree.parent(prev) => {
                if row_of(prev).abs_diff(row_of(index)) > 1 {
                    if !current.is_empty() {
                        selection.push(std::mem::take(&mut current));
                    }
                    current = vec![index];
                } else {
                    current.push(index);
                }
                previous = Some(index);
                i += 1;
            }
            Some(prev) if parent == Some(prev) => {
                stack.push(std::mem::take(&mut current));
                current = vec![index];
                previous = Some(index);
                i += 1;
            }
            _ => {
                if !current.is_empty() {
                    selection.push(std::mem::take(&mut current));
                }
                match stack.pop() {
                    None => {
                        current = vec![index];
                        previous = Some(index);
                        i += 1;
                    }
                    Some(resumed) => {
                        // The row is looked at again, after the range above.
                        previous = resumed.last().copied();
                        current = resumed;
                    }
                }
            }
        }
    }
    if !current.is_empty() {
        selection.push(current);
    }
    selection.extend(stack.into_iter().filter(|r| !r.is_empty()));
    selection
}

#[cfg(test)]
mod tests {
    //! A few of `oracle/rundown_mouse`'s cases on a bare rundown; the window
    //! runs all of them (`caspar-ui/tests/rundown_mouse.rs`).
    use super::*;
    use crate::testkit::{build, id, label, labels, R};

    fn rundown() -> R {
        let mut r = build("A B G[ G1 G2 ] E[ ] C D");
        let a = id(&r, "A");
        r.select(Some(a), &[a]);
        r
    }

    fn click(r: &mut R, m: &mut MouseSelection, spec: &str) {
        let f: Vec<&str> = spec.split(' ').collect();
        let item = (f[2] != "empty").then(|| id(r, f[2]));
        let c = Click {
            item,
            button: match f[0] {
                "left" => Button::Left,
                "right" => Button::Right,
                _ => Button::Middle,
            },
            ctrl: f[1].contains("ctrl"),
            shift: f[1].contains("shift"),
        };
        m.press(r, c, false);
        m.release(r, c);
    }

    fn state(r: &R) -> String {
        format!(
            "{} / {}",
            labels(r, &r.selected_in_pick_order()).join(","),
            label(r, r.current())
        )
    }

    fn run(steps: &[&str]) -> String {
        let mut r = rundown();
        let mut m = MouseSelection::default();
        for step in steps {
            click(&mut r, &mut m, step);
        }
        state(&r)
    }

    #[test]
    fn shift_ranges_list_a_groups_rows_first() {
        // From the row selected on opening (no anchor: the current row).
        assert_eq!(run(&["left shift C"]), "G1,G2,A,B,G,E,C / C");
        assert_eq!(run(&["left - D", "left shift B"]), "G1,G2,B,G,E,C,D / B");
        assert_eq!(run(&["left - G1", "left shift C"]), "G1,G2,E,C / C");
    }

    #[test]
    fn shift_keeps_rows_picked_with_ctrl_before() {
        assert_eq!(
            run(&["left - A", "left ctrl C", "left shift D"]),
            "A,C,D / D"
        );
        assert_eq!(
            run(&["left - B", "left ctrl D", "left ctrl+shift G1"]),
            "B,G1,G2,E,C,D / G1"
        );
    }

    #[test]
    fn ctrl_shift_on_a_selected_row_selects_it_on_the_release() {
        assert_eq!(
            run(&["left - B", "left ctrl D", "left ctrl+shift B"]),
            "B / B"
        );
    }

    #[test]
    fn the_right_button_moves_the_current_row_only_with_modifiers() {
        assert_eq!(run(&["left - B", "left ctrl D", "right ctrl C"]), "B,D / C");
        assert_eq!(run(&["left - B", "left ctrl D", "right - D"]), "B,D / D");
        assert_eq!(run(&["left - B", "right - C"]), "C / C");
        // And the anchor moves with it.
        assert_eq!(
            run(&["left - B", "right ctrl D", "left shift C"]),
            "C,D / C"
        );
    }

    #[test]
    fn under_the_rows_clears_without_modifiers_and_keeps_the_current_row() {
        assert_eq!(run(&["left - B", "left - empty"]), " / B");
        assert_eq!(run(&["left - B", "middle - empty"]), " / B");
        assert_eq!(run(&["left - B", "right - empty"]), " / B");
        assert_eq!(run(&["left - B", "left ctrl empty"]), "B / B");
        assert_eq!(
            run(&["left - B", "left - empty", "left shift D"]),
            "G1,G2,B,G,E,C,D / D"
        );
    }

    #[test]
    fn ctrl_takes_the_last_row_out_and_the_middle_button_selects() {
        assert_eq!(
            run(&["left - B", "left ctrl D", "left ctrl D", "left ctrl B"]),
            " / B"
        );
        assert_eq!(run(&["middle ctrl C"]), "A,C / C");
        assert_eq!(run(&["left - B", "left ctrl D", "left - B"]), "B / B");
    }

    #[test]
    fn a_double_click_opens_and_closes_a_group_with_rows_only() {
        let mut r = rundown();
        let mut m = MouseSelection::default();
        let g = id(&r, "G");
        let e = id(&r, "E");
        for button in [Button::Left, Button::Right, Button::Middle] {
            let c = Click {
                item: Some(g),
                button,
                ctrl: false,
                shift: false,
            };
            let open = r.tree().node(g).expanded;
            m.press(&mut r, c, false);
            m.release(&mut r, c);
            assert_eq!(m.press(&mut r, c, true).toggled, Some((g, !open)));
            assert!(!m.release(&mut r, c).clicked, "no click after a double");
        }
        let c = Click {
            item: Some(e),
            button: Button::Left,
            ctrl: true,
            shift: false,
        };
        m.press(&mut r, c, false);
        m.release(&mut r, c);
        assert_eq!(m.press(&mut r, c, true).toggled, None);
        m.release(&mut r, c);
        // Ctrl+double click toggles the row once.
        assert!(r.selected().contains(&e));
    }
}
