// The editing operations of RundownTreeBaseWidget. The original has no test
// suite for these (they were only reachable through a QTreeWidget); the cases
// follow CHANGES.md "Nestable Groups" and the code's own branches.

use crate::basic::{make, BasicCommand};
use crate::testkit::*;
use crate::{Effect, Place, RundownCommand};

fn group_cmd() -> BasicCommand {
    BasicCommand::default()
}

// ----- remove -----

// Where the current row goes is QItemSelectionModel's rule (the row above,
// else below, else none), checked against Qt 6 and the original's rundown by
// oracle/clone_factory.
#[test]
fn remove_takes_the_selected_rows_and_the_row_above_becomes_current() {
    let mut r = build("a b c d");
    pick_many(&mut r, &["b", "c"]);
    r.remove_selected_items();
    assert_eq!(outline(&r), "a d");
    assert_eq!(label(&r, r.current()), "a");
    assert!(r.selected().is_empty());
    assert!(r.take_effects().contains(&Effect::StructureChanged));
}

// A click after a removal is a fresh selection: Shift SelectCurrent then
// replaces the clicked row, as Qt's finalize ran at the removal itself and
// nothing was left pending (deep review of #428).
#[test]
fn a_click_after_a_removal_leaves_no_finalize_pending() {
    let mut r = build("a b c d");
    pick(&mut r, "b");
    r.remove_selected_items();
    // A click (`CoreRundownVm::select`): the model rebuilt for row c.
    pick_many(&mut r, &["c"]);
    r.set_held(crate::Held {
        ctrl: false,
        shift: true,
    });
    r.select_edge_item(true);
    let selected: Vec<String> = r.selected().iter().map(|&id| label(&r, Some(id))).collect();
    assert_eq!(selected, ["d"]);
}

#[test]
fn removing_the_last_row_makes_the_one_above_current_and_then_none() {
    let mut r = build("G[a b]");
    pick(&mut r, "b");
    r.remove_selected_items();
    assert_eq!(label(&r, r.current()), "a");
    pick(&mut r, "a");
    r.remove_selected_items();
    assert_eq!(outline(&r), "G[]");
    // Qt leaves nothing current, not the parent.
    assert_eq!(r.current(), None);
}

#[test]
fn removing_the_first_row_makes_the_one_below_current() {
    let mut r = build("a b c");
    pick(&mut r, "a");
    r.remove_selected_items();
    assert_eq!(label(&r, r.current()), "b");
}

#[test]
fn removing_a_group_around_the_current_row_leaves_nothing_current() {
    let mut r = build("a G[b c] d");
    pick(&mut r, "b");
    r.destroy(r.tree().parent(r.current().unwrap()).unwrap());
    assert_eq!(r.current(), None);
}

#[test]
fn removing_a_group_removes_what_is_in_it() {
    let mut r = build("a G[b H[c d]] e");
    pick(&mut r, "G");
    r.remove_selected_items();
    assert_eq!(outline(&r), "a e");
    assert_eq!(r.tree().len(), 2);
}

#[test]
fn a_group_and_a_row_inside_it_selected_together_are_removed_once() {
    let mut r = build("G[a b] c");
    pick_many(&mut r, &["G", "a"]);
    r.remove_selected_items();
    assert_eq!(outline(&r), "c");
}

#[test]
fn removing_a_row_releases_its_bank() {
    let mut r = build("a b");
    pick(&mut r, "a");
    r.assign_bank(3);
    assert!(r.banks().holder(3).is_some());
    r.remove_selected_items();
    assert_eq!(r.banks().holder(3), None);
}

// ----- disable -----

#[test]
fn toggle_disable_disables_all_if_any_is_enabled() {
    let mut r = build("a b c");
    cmd(&mut r, "a").disabled = true;
    pick_many(&mut r, &["a", "b"]);
    r.toggle_disable_selected_items();
    assert!(cmd(&mut r, "a").disabled && cmd(&mut r, "b").disabled);
    assert!(!cmd(&mut r, "c").disabled);
    r.toggle_disable_selected_items();
    assert!(!cmd(&mut r, "a").disabled && !cmd(&mut r, "b").disabled);
}

#[test]
fn a_row_in_a_disabled_group_is_disabled_at_any_depth() {
    let mut r = build("G[a H[b]] c");
    cmd(&mut r, "G").disabled = true;
    assert!(r.effective_disabled(id(&r, "a")));
    assert!(r.effective_disabled(id(&r, "b")));
    assert!(!r.effective_disabled(id(&r, "c")));
    cmd(&mut r, "G").disabled = false;
    cmd(&mut r, "H").disabled = true;
    assert!(!r.effective_disabled(id(&r, "a")));
    assert!(r.effective_disabled(id(&r, "b")));
}

// ----- group -----

#[test]
fn grouping_top_level_rows_puts_the_group_where_the_first_was() {
    let mut r = build("a b c d");
    pick_many(&mut r, &["b", "c"]);
    let group = r.group_items(group_cmd()).expect("grouped");
    assert_eq!(outline(&r), "a Group[b c] d");
    assert_eq!(r.current(), Some(group));
    assert!(r.tree().node(group).active);
    assert_eq!(r.tree().item(group).type_name, "GROUP");
}

#[test]
fn grouping_rows_that_are_not_adjacent_gathers_them() {
    let mut r = build("a b c d");
    pick_many(&mut r, &["a", "c"]);
    r.group_items(group_cmd());
    assert_eq!(outline(&r), "Group[a c] b d");
}

#[test]
fn rows_inside_a_group_become_an_inner_group() {
    let mut r = build("G[a b c]");
    pick_many(&mut r, &["b", "c"]);
    r.group_items(group_cmd());
    assert_eq!(outline(&r), "G[a Group[b c]]");
    assert_eq!(r.tree().depth(id(&r, "b")), 2);
}

#[test]
fn a_top_level_group_can_be_wrapped_and_becomes_an_inner_group() {
    let mut r = build("a G(b c)");
    pick_many(&mut r, &["a", "G"]);
    r.group_items(group_cmd());
    assert_eq!(outline(&r), "Group[a G(b c)]");
}

#[test]
fn grouping_is_refused_past_two_levels() {
    // Rows at depth 2.
    let mut r = build("G[H[a b]]");
    pick_many(&mut r, &["a", "b"]);
    assert!(!r.can_group_items());
    assert_eq!(r.group_items(group_cmd()), None);
    assert_eq!(outline(&r), "G[H[a b]]");

    // A group at depth 1.
    let mut r = build("G[H[a] b]");
    pick_many(&mut r, &["H", "b"]);
    assert_eq!(r.group_items(group_cmd()), None);

    // A top level group that already holds a group.
    let mut r = build("G[H[a]] b");
    pick_many(&mut r, &["G", "b"]);
    assert_eq!(r.group_items(group_cmd()), None);
    assert_eq!(outline(&r), "G[H[a]] b");
}

#[test]
fn grouping_is_refused_across_parents_or_depths() {
    let mut r = build("a G[b] c");
    pick_many(&mut r, &["a", "b"]);
    assert_eq!(r.group_items(group_cmd()), None);

    let mut r = build("G[a] H[b]");
    pick_many(&mut r, &["a", "b"]);
    assert_eq!(r.group_items(group_cmd()), None);
}

#[test]
fn grouping_needs_a_current_row_and_a_selection() {
    let mut r = build("a b");
    assert_eq!(r.group_items(group_cmd()), None);
    assert_eq!(r.undo_stack().count(), 0);
}

// difference: rundown/moving-or-grouping-row-keeps-row
#[test]
fn grouped_rows_keep_everything_on_their_commands() {
    let mut r = build("a b");
    {
        let a = cmd(&mut r, "a");
        a.disabled = true;
        a.clone_group_id = "link".into();
        a.note = "wait for the applause".into();
        a.story_id = "story-7".into();
    }
    let before = id(&r, "a");
    pick_many(&mut r, &["a", "b"]);
    r.group_items(group_cmd());
    // The same row, not a copy of it.
    assert_eq!(id(&r, "a"), before);
    let a = cmd(&mut r, "a");
    assert!(a.disabled);
    assert_eq!(a.clone_group_id, "link");
    assert_eq!(a.note, "wait for the applause");
    assert_eq!(a.story_id, "story-7");
}

// ----- ungroup -----

#[test]
fn ungrouping_a_group_puts_what_was_in_it_in_its_place() {
    let mut r = build("a G[b c] d");
    pick(&mut r, "G");
    r.take_effects();
    r.ungroup_items();
    assert_eq!(outline(&r), "a b c d");
    // The row above the group becomes current.
    assert_eq!(label(&r, r.current()), "a");
    // The group row is gone: on-air drops its slot on this.
    assert!(r.take_effects().contains(&Effect::StructureChanged));
}

#[test]
fn ungrouping_the_first_row_leaves_nothing_current() {
    let mut r = build("G[b c] d");
    pick(&mut r, "G");
    r.ungroup_items();
    assert_eq!(outline(&r), "b c d");
    assert_eq!(r.current(), None);
}

#[test]
fn ungrouping_an_outer_group_promotes_inner_groups_whole() {
    let mut r = build("G[a H[b c]] d");
    pick(&mut r, "G");
    r.ungroup_items();
    assert_eq!(outline(&r), "a H[b c] d");
    assert_eq!(r.tree().depth(id(&r, "H")), 0);
}

#[test]
fn ungrouping_an_inner_group_leaves_its_rows_in_the_outer_group() {
    let mut r = build("G[a H[b c] d]");
    pick(&mut r, "H");
    r.ungroup_items();
    assert_eq!(outline(&r), "G[a b c d]");
    assert_eq!(label(&r, r.current()), "a");
}

#[test]
fn ungroup_on_a_row_moves_the_selected_rows_out_after_the_group() {
    let mut r = build("G[a b c] d");
    pick_many(&mut r, &["a", "b"]);
    r.ungroup_items();
    assert_eq!(outline(&r), "G[c] a b d");
    assert_eq!(label(&r, r.current()), "b");
}

#[test]
fn ungroup_on_a_row_of_an_inner_group_moves_it_to_the_outer_group() {
    let mut r = build("G[H[a b] c]");
    pick(&mut r, "a");
    r.ungroup_items();
    assert_eq!(outline(&r), "G[H[b] a c]");
}

#[test]
fn a_group_emptied_by_ungroup_is_removed() {
    let mut r = build("x G[a] d");
    pick(&mut r, "a");
    r.ungroup_items();
    assert_eq!(outline(&r), "x a d");
    assert_eq!(label(&r, r.current()), "a");
}

#[test]
fn ungroup_does_nothing_on_a_top_level_item() {
    let mut r = build("a b");
    pick(&mut r, "a");
    r.ungroup_items();
    assert_eq!(outline(&r), "a b");
    assert_eq!(r.undo_stack().count(), 0);
}

// ----- move up and down -----

#[test]
fn move_up_and_down_swap_with_the_neighbour() {
    let mut r = build("a b c");
    pick(&mut r, "b");
    r.move_item_up();
    assert_eq!(outline(&r), "b a c");
    assert_eq!(label(&r, r.current()), "b");
    r.move_item_down();
    r.move_item_down();
    assert_eq!(outline(&r), "a c b");
    r.move_item_down();
    assert_eq!(outline(&r), "a c b");
}

#[test]
fn the_first_row_does_not_move_up() {
    let mut r = build("a b");
    pick(&mut r, "a");
    r.move_item_up();
    assert_eq!(outline(&r), "a b");
    assert_eq!(r.undo_stack().count(), 0);
}

#[test]
fn rows_move_within_their_group_only() {
    let mut r = build("x G[a b] y");
    pick(&mut r, "a");
    r.move_item_up();
    assert_eq!(outline(&r), "x G[a b] y");
    r.move_item_down();
    assert_eq!(outline(&r), "x G[b a] y");
    r.move_item_down();
    assert_eq!(outline(&r), "x G[b a] y");
}

#[test]
fn a_group_moves_with_everything_in_it() {
    let mut r = build("a G[b H[c]] d");
    pick(&mut r, "G");
    r.move_item_up();
    assert_eq!(outline(&r), "G[b H[c]] a d");
    r.move_item_down();
    r.move_item_down();
    assert_eq!(outline(&r), "a d G[b H[c]]");
}

// difference: rundown/inner-group-moves-up-down-inside
#[test]
fn an_inner_group_moves_within_its_outer_group() {
    // Deliberate difference: the original inserted it at the top level.
    let mut r = build("x y G[a H[b] c]");
    pick(&mut r, "H");
    r.move_item_up();
    assert_eq!(outline(&r), "x y G[H[b] a c]");
    r.move_item_down();
    r.move_item_down();
    assert_eq!(outline(&r), "x y G[a c H[b]]");
}

// ----- move out of a group -----

#[test]
fn move_out_puts_the_row_after_its_group() {
    let mut r = build("G[a b] c");
    pick(&mut r, "a");
    r.move_item_out_of_group();
    assert_eq!(outline(&r), "G[b] a c");
    assert_eq!(label(&r, r.current()), "a");
}

#[test]
fn moving_the_last_row_out_removes_the_group_and_says_so() {
    let mut r = build("G[a] c");
    pick(&mut r, "a");
    r.take_effects();
    r.move_item_out_of_group();
    assert_eq!(outline(&r), "a c");
    // On-air drops the removed group's slot on this.
    assert!(r.take_effects().contains(&Effect::StructureChanged));
}

#[test]
fn move_out_of_an_inner_group_lands_in_the_outer_group() {
    let mut r = build("G[H[a b] c]");
    pick(&mut r, "b");
    r.move_item_out_of_group();
    assert_eq!(outline(&r), "G[H[a] b c]");
    r.move_item_out_of_group();
    assert_eq!(outline(&r), "G[H[a] c] b");
}

#[test]
fn an_inner_group_can_be_moved_out_to_the_top_level() {
    let mut r = build("G[a H[b]] c");
    pick(&mut r, "H");
    r.move_item_out_of_group();
    assert_eq!(outline(&r), "G[a] H[b] c");
}

#[test]
fn a_group_emptied_by_move_out_is_removed_and_the_row_above_it_is_current() {
    let mut r = build("x G[a] c");
    pick(&mut r, "a");
    r.move_item_out_of_group();
    assert_eq!(outline(&r), "x a c");
    assert_eq!(label(&r, r.current()), "x");
}

#[test]
fn move_out_does_nothing_at_the_top_level() {
    let mut r = build("a b");
    pick(&mut r, "b");
    r.move_item_out_of_group();
    assert_eq!(outline(&r), "a b");
}

// ----- move into a group -----

#[test]
fn move_into_goes_to_the_end_of_the_group_above() {
    let mut r = build("G[a] b c");
    pick(&mut r, "b");
    r.move_item_into_group();
    assert_eq!(outline(&r), "G[a b] c");
    assert_eq!(label(&r, r.current()), "b");
}

#[test]
fn move_into_needs_a_group_directly_above() {
    let mut r = build("G[a] x b");
    pick(&mut r, "b");
    r.move_item_into_group();
    assert_eq!(outline(&r), "G[a] x b");
    pick(&mut r, "G");
    r.move_item_into_group();
    assert_eq!(outline(&r), "G[a] x b");
}

#[test]
fn a_group_moves_into_a_group_as_an_inner_group() {
    let mut r = build("G[a] H(b c)");
    pick(&mut r, "H");
    r.move_item_into_group();
    assert_eq!(outline(&r), "G[a H(b c)]");
}

#[test]
fn move_into_keeps_the_depth_rules() {
    // A group that holds a group cannot become an inner group.
    let mut r = build("G[a] H[I[b]]");
    pick(&mut r, "H");
    r.move_item_into_group();
    assert_eq!(outline(&r), "G[a] H[I[b]]");

    // An inner group cannot go one deeper.
    let mut r = build("G[H[a] I[b]]");
    pick(&mut r, "I");
    r.move_item_into_group();
    assert_eq!(outline(&r), "G[H[a] I[b]]");

    // An item at depth 1 can go into the inner group above it.
    let mut r = build("G[H[a] b]");
    pick(&mut r, "b");
    r.move_item_into_group();
    assert_eq!(outline(&r), "G[H[a b]]");

    // And then it is as deep as items go.
    r.move_item_into_group();
    assert_eq!(outline(&r), "G[H[a b]]");
}

#[test]
fn move_into_a_named_group_takes_plain_items_only() {
    let mut r = build("G[a] b H[c]");
    let g = id(&r, "G");
    pick(&mut r, "b");
    assert!(r.move_current_item_into(g));
    assert_eq!(outline(&r), "G[a b] H[c]");
    // Already there.
    assert!(!r.move_current_item_into(g));
    // Not a group as the target, and not a group as the cargo.
    let a = id(&r, "a");
    assert!(!r.move_current_item_into(a));
    pick(&mut r, "H");
    assert!(!r.move_current_item_into(g));
    assert_eq!(r.undo_stack().undo_text(), Some("Move Into Shotbox"));
}

// ----- adding -----

#[test]
fn an_inserted_item_lands_by_its_place() {
    let mut r = build("a b");
    r.insert_item(make::movie("end"), Place::AfterCurrent);
    assert_eq!(outline(&r), "a b end");
    assert_eq!(label(&r, r.current()), "end");

    pick(&mut r, "a");
    r.insert_item(make::movie("after"), Place::AfterCurrent);
    assert_eq!(outline(&r), "a after b end");

    pick(&mut r, "a");
    r.insert_item(make::movie("before"), Place::BeforeCurrent);
    assert_eq!(outline(&r), "before a after b end");
}

#[test]
fn an_inserted_item_joins_the_group_of_the_current_row_or_a_named_group() {
    let mut r = build("G[a b] E[]");
    pick(&mut r, "a");
    r.insert_item(make::movie("x"), Place::AfterCurrent);
    assert_eq!(outline(&r), "G[a x b] E[]");
    let e = id(&r, "E");
    r.insert_item(make::movie("y"), Place::IntoGroup(e));
    r.insert_item(make::movie("z"), Place::IntoGroup(e));
    assert_eq!(outline(&r), "G[a x b] E[y z]");
    assert_eq!(r.undo_stack().undo_text(), Some("Add Item"));
}

#[test]
fn a_watch_folder_appends_without_touching_selection_or_undo() {
    let mut r = build("G[a] b");
    pick(&mut r, "b");
    let g = id(&r, "G");
    assert!(r.append_to_group(g, make::movie("new")).is_some());
    assert_eq!(outline(&r), "G[a new] b");
    assert_eq!(label(&r, r.current()), "b");
    assert_eq!(r.undo_stack().count(), 0);
    let b = id(&r, "b");
    assert!(r.append_to_group(b, make::movie("no")).is_none());
}

// ----- selection -----

#[test]
fn select_below_and_above_follow_the_rows_on_screen() {
    let mut r = build("a G[b c] H(d) e");
    pick(&mut r, "a");
    let mut seen = vec![];
    for _ in 0..3 {
        r.select_item_below();
        seen.push(label(&r, r.current()));
    }
    // From a group, the next top level row.
    assert_eq!(seen, ["G", "H", "e"]);
    r.select_item_below();
    assert_eq!(label(&r, r.current()), "e");

    pick(&mut r, "b");
    r.select_item_below();
    assert_eq!(label(&r, r.current()), "c");
    r.select_item_below();
    assert_eq!(label(&r, r.current()), "H");
    pick(&mut r, "c");
    r.select_item_above();
    r.select_item_above();
    assert_eq!(label(&r, r.current()), "G");
    r.select_item_above();
    assert_eq!(label(&r, r.current()), "a");
}

#[test]
fn stepping_the_selection_says_so() {
    let mut r = build("a b");
    let a = pick(&mut r, "a");
    r.take_effects();
    r.select_item_below();
    let b = id(&r, "b");
    assert_eq!(
        r.take_effects(),
        [Effect::CurrentItemChanged {
            current: Some(b),
            previous: Some(a)
        }]
    );
    assert!(!r.has_item_below());
}

#[test]
fn with_nothing_current_the_edge_row_is_taken() {
    let mut r = build("a b c");
    r.select_item_below();
    assert_eq!(label(&r, r.current()), "c");
    r.set_current(None);
    r.select_item_above();
    assert_eq!(label(&r, r.current()), "a");
}

// difference: rundown/stepping-selection-above-or-below-inner
#[test]
fn an_inner_group_steps_by_its_row_number_at_the_top_level() {
    // Kept from the original: for a group, the next row is looked up at the
    // top level by the group's own row number.
    let mut r = build("x y z G[a H[b]]");
    pick(&mut r, "H");
    r.select_item_below();
    assert_eq!(label(&r, r.current()), "z");
}

#[test]
fn go_to_top_and_bottom() {
    let mut r = build("a G[b] c");
    pick(&mut r, "b");
    r.take_effects();
    r.select_edge_item(true);
    assert_eq!(label(&r, r.current()), "c");
    let effects = r.take_effects();
    assert!(matches!(effects[0], Effect::CurrentItemChanged { .. }));
    // `selectEdgeItem`: the last row at the bottom of the view.
    assert!(matches!(
        effects[1],
        Effect::ScrollTo {
            hint: crate::ScrollHint::PositionAtBottom,
            ..
        }
    ));
    // Already there: scrolled to, not reselected.
    r.select_edge_item(true);
    assert_eq!(r.take_effects().len(), 1);
    r.select_edge_item(false);
    assert!(r.take_effects().contains(&Effect::ScrollTo {
        item: r.current().unwrap(),
        hint: crate::ScrollHint::PositionAtTop,
    }));
    r.select_edge_item(false);
    assert_eq!(label(&r, r.current()), "a");
}

#[test]
fn select_keeps_document_order_and_drops_rows_that_are_gone() {
    let mut r = build("a b c");
    let (a, c) = (id(&r, "a"), id(&r, "c"));
    pick(&mut r, "b");
    r.remove_selected_items();
    r.select(Some(c), &[c, a]);
    assert_eq!(labels(&r, r.selected()), ["a", "c"]);
}

// ----- used marks -----

#[test]
fn used_marks_cover_a_group_and_the_rows_directly_in_it() {
    let mut r = build("a G[b H[c]] d");
    pick(&mut r, "G");
    r.set_used(true);
    let used: Vec<String> = r
        .tree()
        .all()
        .into_iter()
        .filter(|&row| r.tree().node(row).used)
        .map(|row| label(&r, Some(row)))
        .collect();
    assert_eq!(used, ["G", "b", "H"]);
    r.set_all_used(true);
    assert!(r.tree().node(id(&r, "a")).used && r.tree().node(id(&r, "d")).used);
    r.set_all_used(false);
    assert!(!r.tree().node(id(&r, "H")).used);
}

// ----- undo -----

#[test]
fn each_operation_is_one_undo_step_with_its_name() {
    let mut r = build("a b c");
    pick_many(&mut r, &["a", "b"]);
    r.group_items(group_cmd());
    assert_eq!(r.undo_stack().count(), 1);
    assert_eq!(r.undo_stack().undo_text(), Some("Group Items"));
    pick(&mut r, "c");
    r.remove_selected_items();
    assert_eq!(r.undo_stack().undo_text(), Some("Remove Items"));

    assert!(r.undo());
    assert_eq!(outline(&r), "Group[a b] c");
    assert!(r.undo());
    assert_eq!(outline(&r), "a b c");
    assert!(!r.undo());
    assert!(r.redo());
    assert!(r.redo());
    assert_eq!(outline(&r), "Group[a b]");
    assert!(!r.redo());
}

#[test]
fn an_operation_that_changes_nothing_is_not_a_step() {
    let mut r = build("a b");
    pick(&mut r, "a");
    r.move_item_up();
    r.ungroup_items();
    r.move_item_into_group();
    r.toggle_disable_selected_items();
    r.toggle_disable_selected_items();
    // Two toggles are two steps; the three refused moves are none.
    assert_eq!(r.undo_stack().count(), 2);
}

#[test]
fn nested_steps_are_recorded_as_the_outermost_one() {
    let mut r = build("a b");
    r.begin_undo("Drag & Drop");
    pick(&mut r, "a");
    r.duplicate_selected_items();
    pick(&mut r, "b");
    r.remove_selected_items();
    r.end_undo();
    assert_eq!(outline(&r), "a a");
    assert_eq!(r.undo_stack().count(), 1);
    assert_eq!(r.undo_stack().undo_text(), Some("Drag & Drop"));
    r.undo();
    assert_eq!(outline(&r), "a b");
}

#[test]
fn undo_restores_commands_and_expanded_groups() {
    let mut r = build("G[a b] H(c)");
    pick(&mut r, "a");
    r.toggle_disable_selected_items();
    pick(&mut r, "G");
    r.remove_selected_items();
    r.undo();
    assert_eq!(outline(&r), "G[a b] H(c)");
    assert!(cmd(&mut r, "a").disabled);
    r.undo();
    assert!(!cmd(&mut r, "a").disabled);
}

#[test]
fn every_row_is_new_after_a_restore() {
    let mut r = build("a b");
    let a = pick(&mut r, "a");
    r.move_item_down();
    r.take_effects();
    r.undo();
    assert!(!r.tree().contains(a));
    assert_eq!(r.current(), None);
    assert!(r.take_effects().contains(&Effect::StructureChanged));
}

// difference: rundown/after-undo-redo-trigger-banks-registered
#[test]
fn bank_assignments_follow_the_rebuilt_rows_at_every_depth() {
    let mut r = build("G[a] b");
    pick(&mut r, "a");
    r.assign_bank(2);
    pick(&mut r, "b");
    r.move_item_up();
    r.undo();
    let holder = r.banks().holder(2).expect("bank 2 is still held");
    assert_eq!(holder, (r.id(), id(&r, "a")));
}

#[test]
fn an_inspector_edit_is_one_step_and_is_recorded_before_the_next_operation() {
    let mut r = build("a b");
    r.begin_edit_capture("Edit Channel");
    cmd(&mut r, "a").channel = 2;
    cmd(&mut r, "a").channel = 3;
    assert!(r.has_edit_capture());
    // An operation starts: the edit becomes its own step first.
    pick(&mut r, "b");
    r.remove_selected_items();
    assert_eq!(r.undo_stack().count(), 2);
    r.undo();
    assert_eq!(r.undo_stack().undo_text(), Some("Edit Channel"));
    assert_eq!(cmd(&mut r, "a").channel, 3);
    r.undo();
    assert_eq!(cmd(&mut r, "a").channel, 1);
}

#[test]
fn an_edit_that_changed_nothing_is_not_a_step_and_a_restore_drops_a_capture() {
    let mut r = build("a");
    r.begin_edit_capture("Edit Label");
    r.commit_edit_capture();
    assert_eq!(r.undo_stack().count(), 0);

    pick(&mut r, "a");
    r.toggle_disable_selected_items();
    r.begin_edit_capture("Edit Channel");
    cmd(&mut r, "a").channel = 9;
    r.undo();
    assert!(!r.has_edit_capture());
    assert_eq!(r.undo_stack().count(), 1);
}

#[test]
fn the_undo_limit_is_taken_only_before_anything_is_done() {
    let mut r = build("a b");
    assert!(r.set_undo_limit(1));
    pick(&mut r, "a");
    r.move_item_down();
    r.move_item_up();
    assert_eq!(r.undo_stack().count(), 1);
    assert!(!r.set_undo_limit(10));
}

// difference: rundown/removed-moved-rows-forgotten-autoplay-completely
#[test]
fn moved_rows_leave_the_autoplay_queue_and_the_last_fired_table() {
    let host = TestHost::default();
    let mut r = build("a:G[am:x am:y] z");
    run(&mut r, &host, "G", crate::PlayoutType::Play);
    assert_eq!(queues(&r), [["x", "y"]]);
    pick(&mut r, "y");
    r.move_item_out_of_group();
    assert_eq!(queues(&r), [["x"]]);
    pick(&mut r, "G");
    r.move_item_down();
    assert!(queues(&r).is_empty());
    assert!(r.current_playing().is_empty());
    assert_eq!(r.current_auto_play(), None);
}

#[test]
fn a_command_trait_duplicate_drops_the_bank() {
    let mut command = BasicCommand {
        trigger_bank: 4,
        note: "n".into(),
        ..BasicCommand::default()
    };
    command.set_clone_group_id("g");
    let copy = command.duplicate();
    assert_eq!(copy.trigger_bank, 0);
    assert_eq!(copy.note, "n");
    assert_eq!(copy.clone_group_id, "g");
}

#[test]
fn an_inspector_edit_takes_its_description_when_it_ends() {
    let mut r = build("a");
    r.begin_edit_capture("Edit");
    cmd(&mut r, "a").channel = 4;
    r.commit_edit_capture_as("Edit Opening titles");
    assert!(!r.has_edit_capture());
    assert_eq!(r.undo_stack().undo_text(), Some("Edit Opening titles"));
    r.commit_edit_capture_as("Edit again");
    assert_eq!(r.undo_stack().count(), 1, "no capture, no step");
}
