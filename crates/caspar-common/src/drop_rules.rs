//! `Common/DropRules.h`: whether a rundown will accept something being
//! dropped into it, and where it lands.
//!
//! Dragging items between two rundowns side by side arrived with split view.
//! What did not arrive with it is the other half of the lock: a locked rundown
//! refuses keyboard edits and refuses to be dragged *from*, but nothing refused
//! a drop *into* one, so a repository rundown - the case the lock exists for,
//! where the content belongs to somebody else - could be edited by dragging
//! into it.
//!
//! The rule is stated once here and used both by the handler that performs the
//! drop and by the events that decide what the cursor looks like on the way
//! in. Those two disagreeing is its own bug: a cursor that says "yes" over a
//! target that then silently does nothing.

/// What the drag is carrying. Anything else is not ours and is declined
/// without comment, because another application's drag is not a rundown's
/// business.
pub fn is_rundown_payload(has_library_item: bool, has_rundown_item: bool) -> bool {
    has_library_item || has_rundown_item
}

/// Whether the target rundown takes the drop.
pub fn accepts(target_locked: bool, has_library_item: bool, has_rundown_item: bool) -> bool {
    if !is_rundown_payload(has_library_item, has_rundown_item) {
        return false;
    }

    // The whole point of the lock.
    !target_locked
}

/// Whether a drop from another rundown takes the items out of where they came
/// from. A locked rundown keeps its items: it can be dragged from, and what
/// lands elsewhere is a copy. Refusing the drag outright was the wrong reading
/// of the lock - it protects the locked rundown, not the other one.
pub fn removes_from_source(source_locked: bool) -> bool {
    !source_locked
}

/// What the operator is told when the drop was a copy rather than a move.
pub fn copied_notice(source_locked: bool) -> &'static str {
    if !source_locked {
        return "";
    }
    "Copied from the locked rundown; the original stays where it is."
}

/// Why a drop was refused, for the status bar. Empty when it was accepted, or
/// when it was not a rundown drag at all - a drag from another application
/// ending on the client is not something to explain to the operator.
pub fn refusal_reason(
    target_locked: bool,
    has_library_item: bool,
    has_rundown_item: bool,
) -> &'static str {
    if !is_rundown_payload(has_library_item, has_rundown_item) {
        return "";
    }
    if target_locked {
        return "That rundown is locked, so nothing was moved into it.";
    }
    ""
}

/// Where a dropped item lands, read from the cursor.
///
/// Qt hands a tree's drop a container and a row number, and only a cursor in
/// the middle of a row names that row: the top and bottom margin of a row
/// name its container instead, which for a top-level row was the end of the
/// list. The rule reads the cursor itself: the upper half of a row lands before
/// it, the lower half after it. The lower half of an open group with children
/// lands first inside it, which is where the eye puts a line drawn under the
/// group's header. Past the last row is the end of the list. The indicator
/// line is drawn by the same rule, so it shows where the drop will go.
///
/// The lower half of an EMPTY group lands inside it (upstream #224): until
/// 321 it had no first child to anchor on, so the drop went after the group
/// and the only way in was Ctrl+Right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Before the row.
    Before,
    /// After the row.
    After,
    /// Inside the row, which is a group.
    Into,
    /// Inside the row, which is an empty group.
    IntoEmpty,
    /// At the end of the list, below the last row.
    End,
}

/// Where a drop lands for a cursor at `cursor_y` over a row from `row_top`
/// that is `row_height` tall.
pub fn place_for(
    over_row: bool,
    cursor_y: i32,
    row_top: i32,
    row_height: i32,
    open_group_with_children: bool,
    empty_group: bool,
) -> Place {
    if !over_row {
        return Place::End;
    }

    // C++ integer division truncates toward zero, as Rust's does.
    if cursor_y < row_top + row_height / 2 {
        return Place::Before;
    }

    if empty_group {
        return Place::IntoEmpty;
    }

    if open_group_with_children {
        return Place::Into;
    }

    Place::After
}

/// The line's y: the row's top edge when landing before it, its bottom edge
/// otherwise.
pub fn indicator_y(place: Place, row_top: i32, row_bottom: i32) -> i32 {
    if place == Place::Before {
        row_top
    } else {
        row_bottom
    }
}

/// What the paste adds to the anchor row's number. Before lands on the
/// anchor's own row, pushing it down; After lands on the next. Into anchors on
/// the group's first child and lands on its row.
pub fn paste_offset(place: Place) -> i32 {
    match place {
        Place::Before | Place::Into | Place::IntoEmpty => 0,
        Place::After | Place::End => 1,
    }
}

/// What the operator is told when a drop placed nothing: every dragged item
/// was refused by the paste, which is what happens to a group let go inside a
/// group. Nothing landed, so nothing is taken.
pub fn nothing_landed_notice() -> &'static str {
    "Nothing was moved: a group cannot be placed inside a group."
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-droprules.cpp`: whether a rundown accepts a
    //! drop, and where it lands.
    //!
    //! A locked rundown is one whose content belongs to somebody else - a
    //! repository rundown. It refuses key presses, and it refuses to be dragged
    //! from. Nothing refused a drop into one, so the lock held every door but
    //! that one, and the second pane put a new door right next to it.

    use super::*;

    #[test]
    fn an_unlocked_rundown_takes_what_is_offered() {
        assert!(
            accepts(false, true, false),
            "an unlocked rundown takes a library item"
        );
        assert!(
            accepts(false, false, true),
            "and an item dragged from another rundown"
        );
        assert!(accepts(false, true, true), "and a drag carrying both");
    }

    #[test]
    fn a_locked_rundown_takes_nothing() {
        // The bug this exists to close: the second pane made it easy to drag
        // into a locked rundown, and nothing stopped it.
        assert!(
            !accepts(true, false, true),
            "a locked rundown refuses an item from another pane"
        );
        assert!(!accepts(true, true, false), "and refuses a library item");
        assert!(
            !accepts(true, true, true),
            "and refuses a drag carrying both"
        );
    }

    #[test]
    fn something_else_entirely_is_not_ours() {
        // A file dragged from the desktop, or a drag from another application.
        assert!(
            !accepts(false, false, false),
            "an unlocked rundown ignores a foreign drag"
        );
        assert!(!accepts(true, false, false), "and so does a locked one");
        assert!(
            !is_rundown_payload(false, false),
            "a foreign drag is not a rundown payload"
        );
        assert!(is_rundown_payload(true, false), "a library item is");
        assert!(is_rundown_payload(false, true), "and so is a rundown item");

        // The other direction. A locked rundown can be dragged from; what it
        // gives is a copy, and it keeps its own.
        assert!(
            removes_from_source(false),
            "a drag out of an unlocked rundown moves the items"
        );
        assert!(
            !removes_from_source(true),
            "a drag out of a locked rundown leaves them, so the drop is a copy"
        );
        assert!(copied_notice(true).contains("locked"), "and says so");
        assert!(copied_notice(false).is_empty(), "a move says nothing extra");
    }

    #[test]
    fn a_refusal_that_matters_is_explained() {
        // Silence here is the failure mode that wastes an operator's time.
        assert!(
            !refusal_reason(true, false, true).is_empty(),
            "refusing a locked target says so"
        );
        assert!(
            refusal_reason(true, false, true).contains("locked"),
            "and the message names the lock"
        );
        assert!(
            refusal_reason(false, false, true).is_empty(),
            "an accepted drop explains nothing"
        );
        assert!(
            refusal_reason(false, false, false).is_empty(),
            "a foreign drag over an unlocked rundown says nothing"
        );
        assert!(
            refusal_reason(true, false, false).is_empty(),
            "and nothing over a locked one either"
        );
    }

    #[test]
    fn the_cursor_and_the_drop_cannot_disagree() {
        // The drag events refuse on the lock; the drop refuses on accepts().
        // Walking the whole truth table keeps them from drifting apart.
        for locked in [false, true] {
            for library in [false, true] {
                for rundown in [false, true] {
                    let accepted = accepts(locked, library, rundown);
                    let cursor_would_allow = !locked;
                    if is_rundown_payload(library, rundown) {
                        assert!(
                            accepted == cursor_would_allow,
                            "locked={} library={} rundown={}: cursor and drop agree",
                            locked as i32,
                            library as i32,
                            rundown as i32
                        );
                    } else {
                        assert!(
                            !accepted,
                            "locked={}: a foreign drag is never accepted",
                            locked as i32
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_drop_lands_where_the_line_is() {
        // A row from y=100 to y=159.
        assert!(
            place_for(true, 100, 100, 60, false, false) == Place::Before,
            "the row's top pixel lands before it"
        );
        assert!(
            place_for(true, 129, 100, 60, false, false) == Place::Before,
            "so does the last pixel of the upper half"
        );
        assert!(
            place_for(true, 130, 100, 60, false, false) == Place::After,
            "the first pixel of the lower half lands after it"
        );
        assert!(
            place_for(true, 157, 100, 60, false, false) == Place::After,
            "and so does three pixels from its bottom edge - not the end of the list"
        );
        assert!(
            place_for(true, 102, 100, 60, false, false) == Place::Before,
            "two pixels from its top edge lands before it - not the end of the list"
        );
        assert!(
            place_for(true, 150, 100, 60, true, false) == Place::Into,
            "the lower half of an open group lands first inside it"
        );
        assert!(
            place_for(true, 110, 100, 60, true, false) == Place::Before,
            "its upper half lands before the group"
        );
        assert!(
            place_for(true, 150, 100, 60, false, false) == Place::After,
            "a closed group is a row like any other"
        );
        assert!(
            place_for(true, 150, 100, 60, false, true) == Place::IntoEmpty,
            "the lower half of an empty group lands inside it (#224)"
        );
        assert!(
            place_for(true, 110, 100, 60, false, true) == Place::Before,
            "its upper half still lands before the group"
        );
        assert!(
            indicator_y(Place::IntoEmpty, 100, 159) == 159,
            "the line for an empty group is under its header"
        );
        assert!(
            paste_offset(Place::IntoEmpty) == 0,
            "into an empty group: its first row"
        );
        assert!(
            place_for(false, 900, 0, 0, false, false) == Place::End,
            "past the last row is the end of the list"
        );
        assert!(
            indicator_y(Place::Before, 100, 159) == 100,
            "the line sits on the top edge for Before"
        );
        assert!(
            indicator_y(Place::After, 100, 159) == 159,
            "on the bottom edge for After"
        );
        assert!(
            indicator_y(Place::Into, 100, 159) == 159,
            "and on the bottom edge of the group's header for Into"
        );
        assert!(
            paste_offset(Place::Before) == 0,
            "Before pastes on the anchor's own row"
        );
        assert!(
            paste_offset(Place::Into) == 0,
            "Into pastes on the first child's row"
        );
        assert!(
            paste_offset(Place::After) == 1,
            "After pastes on the next row"
        );
        assert!(
            paste_offset(Place::End) == 1,
            "End keeps the keyboard paste's offset; with no current item that is the end"
        );

        // A drop that placed nothing must say so, because the alternative was
        // the originals disappearing.
        assert!(
            nothing_landed_notice().contains("group"),
            "a refused group drop names the reason"
        );
    }
}
