// Copy, cut, paste, duplicate and linked clones. The cases follow
// RundownTreeBaseWidget::pasteXml and the clone handling in
// RundownTreeWidget (CHANGES.md "Clone Groups", "Nestable Groups").

use crate::testkit::*;
use crate::{Effect, PasteOptions, Place, RundownCommand, TriggerBanks};

fn plain() -> PasteOptions {
    PasteOptions::default()
}

#[test]
fn copy_takes_the_selected_rows_with_everything_under_them() {
    let mut r = build("a G[b H[c]] d");
    pick_many(&mut r, &["a", "G"]);
    let clip = r.copy_selected_items();
    assert_eq!(clip.items.len(), 2);
    assert_eq!(clip.items[1].children.len(), 2);
    assert_eq!(clip.items[1].children[1].children.len(), 1);
    assert!(!clip.is_cut);
    // The copied rows, each group followed by the rows directly in it.
    assert_eq!(labels(&r, &clip.source_rows), ["a", "G", "b", "H"]);
    assert_eq!(outline(&r), "a G[b H[c]] d");
}

#[test]
fn paste_lands_after_the_current_row_in_order() {
    let mut r = build("a b c");
    pick(&mut r, "a");
    assert!(r.paste(&data("x y"), Place::AfterCurrent, plain()));
    assert_eq!(outline(&r), "a x y b c");
    assert_eq!(r.last_paste_count(), 2);
    assert_eq!(r.undo_stack().undo_text(), Some("Paste Items"));
    r.undo();
    assert_eq!(outline(&r), "a b c");
}

#[test]
fn paste_before_the_current_row_and_into_an_empty_rundown() {
    let mut r = build("a b");
    pick(&mut r, "b");
    r.paste(&data("x y"), Place::BeforeCurrent, plain());
    assert_eq!(outline(&r), "a x y b");

    let mut empty = build("");
    empty.paste(&data("x G[y]"), Place::AfterCurrent, plain());
    assert_eq!(outline(&empty), "x G[y]");
}

#[test]
fn paste_on_a_row_in_a_group_lands_in_that_group() {
    let mut r = build("G[a b] c");
    pick(&mut r, "a");
    r.paste(&data("x"), Place::AfterCurrent, plain());
    assert_eq!(outline(&r), "G[a x b] c");
}

#[test]
fn paste_into_a_named_group_goes_to_its_end() {
    let mut r = build("G[a] E[] c");
    let e = id(&r, "E");
    r.paste(&data("x y"), Place::IntoGroup(e), plain());
    assert_eq!(outline(&r), "G[a] E[x y] c");
}

#[test]
fn a_group_pastes_into_an_outer_group_but_not_into_an_inner_one() {
    let mut r = build("G[a H[b]] c");
    pick(&mut r, "a");
    r.paste(&data("N[x]"), Place::AfterCurrent, plain());
    assert_eq!(outline(&r), "G[a N[x] H[b]] c");

    pick(&mut r, "b");
    r.paste(&data("M[y] z"), Place::AfterCurrent, plain());
    // The group is skipped, the plain item still lands.
    assert_eq!(outline(&r), "G[a N[x] H[b z]] c");
    assert_eq!(r.last_paste_count(), 1);
}

#[test]
fn a_group_that_holds_groups_is_not_pasted_into_any_group() {
    let mut r = build("G[a] c");
    pick(&mut r, "a");
    assert!(r.paste(&data("N[M[x]]"), Place::AfterCurrent, plain()));
    assert_eq!(outline(&r), "G[a] c");
    assert_eq!(r.last_paste_count(), 0);
    // Nothing landed, so nothing to undo.
    assert_eq!(r.undo_stack().count(), 0);

    pick(&mut r, "c");
    r.paste(&data("N[M[x]]"), Place::AfterCurrent, plain());
    assert_eq!(outline(&r), "G[a] c N[M[x]]");
}

#[test]
fn collapsed_groups_stay_collapsed_when_pasted() {
    let mut r = build("a");
    pick(&mut r, "a");
    r.paste(&data("G(x H[y])"), Place::AfterCurrent, plain());
    assert_eq!(outline(&r), "a G(x H[y])");
}

#[test]
fn a_plain_paste_clears_clone_ids_and_a_preserving_one_keeps_them() {
    let mut rows = data("x G[y]");
    rows[0].item.command.clone_group_id = "c1".into();
    rows[1].children[0].item.command.clone_group_id = "c2".into();

    let mut r = build("a");
    pick(&mut r, "a");
    r.paste(&rows, Place::AfterCurrent, plain());
    assert_eq!(cmd(&mut r, "x").clone_group_id, "");
    assert_eq!(cmd(&mut r, "y").clone_group_id, "");

    let mut r = build("a");
    pick(&mut r, "a");
    r.paste(
        &rows,
        Place::AfterCurrent,
        PasteOptions {
            preserve_clone_links: true,
            ..plain()
        },
    );
    assert_eq!(cmd(&mut r, "x").clone_group_id, "c1");
    assert_eq!(cmd(&mut r, "y").clone_group_id, "c2");
}

#[test]
fn a_cut_keeps_clone_links_for_one_paste() {
    let mut r = build("a b c");
    cmd(&mut r, "b").clone_group_id = "c1".into();
    pick(&mut r, "b");
    let mut clip = r.cut_selected_items();
    assert!(clip.is_cut);
    assert_eq!(outline(&r), "a c");

    pick(&mut r, "a");
    r.paste_clipboard(&mut clip);
    assert_eq!(outline(&r), "a b c");
    assert_eq!(cmd(&mut r, "b").clone_group_id, "c1");
    assert!(!clip.is_cut);

    // The second paste of the same copy is an independent copy.
    pick(&mut r, "c");
    r.paste_clipboard(&mut clip);
    assert_eq!(outline(&r), "a b c b");
    let last = *r.tree().top_level().last().unwrap();
    assert_eq!(r.tree().command(last).clone_group_id, "");
}

// difference: rundown/pasted-bank-number-settled-every-depth
#[test]
fn a_pasted_bank_is_taken_when_free_and_dropped_when_held() {
    let banks = TriggerBanks::new();
    let mut r = build_with("a", banks.clone());
    let mut rows = data("x");
    rows[0].item.command.trigger_bank = 3;

    pick(&mut r, "a");
    r.take_effects();
    r.paste(&rows, Place::AfterCurrent, plain());
    let x = id(&r, "x");
    assert_eq!(banks.holder(3), Some((r.id(), x)));
    assert!(r.take_effects().contains(&Effect::BankAssignmentChanged {
        bank: 3,
        assigned: true
    }));

    // The same data again: the bank is held, the new copy loses the number.
    r.set_current(Some(x));
    r.paste(&rows, Place::AfterCurrent, plain());
    let second = r.tree().top_level()[2];
    assert_eq!(r.tree().command(second).trigger_bank, 0);
    assert_eq!(banks.holder(3), Some((r.id(), x)));
    assert_eq!(r.tree().command(x).trigger_bank, 3);
}

// difference: rundown/pasted-bank-number-settled-every-depth
#[test]
fn a_row_inside_an_inner_group_keeps_a_duplicate_bank() {
    // pasteXml settles banks on top-level rows and their children only.
    let banks = TriggerBanks::new();
    let mut r = build_with("", banks.clone());
    let mut rows = data("a G[b H[c]]");
    rows[0].item.command.trigger_bank = 3;
    rows[1].children[0].item.command.trigger_bank = 3;
    rows[1].children[1].children[0].item.command.trigger_bank = 3;
    r.paste(&rows, Place::AfterCurrent, plain());

    assert_eq!(r.tree().command(id(&r, "a")).trigger_bank, 3);
    assert_eq!(r.tree().command(id(&r, "b")).trigger_bank, 0);
    assert_eq!(r.tree().command(id(&r, "c")).trigger_bank, 3);
    assert_eq!(banks.holder(3), Some((r.id(), id(&r, "a"))));
}

#[test]
fn a_bank_held_in_another_rundown_is_not_taken() {
    let banks = TriggerBanks::new();
    let mut first = build_with("a", banks.clone());
    let a = pick(&mut first, "a");
    first.assign_bank(2);

    let mut second = build_with("b", banks.clone());
    let mut rows = data("x");
    rows[0].item.command.trigger_bank = 2;
    pick(&mut second, "b");
    second.paste(&rows, Place::AfterCurrent, plain());
    assert_eq!(cmd(&mut second, "x").trigger_bank, 0);
    assert_eq!(banks.holder(2), Some((first.id(), a)));
}

#[test]
fn a_repository_rundown_locks_the_rundown_it_lands_in() {
    let mut r = build("");
    r.take_effects();
    r.paste(&data("x"), Place::AfterCurrent, plain());
    assert!(!r.is_locked());
    assert!(r
        .take_effects()
        .contains(&Effect::RepositoryRundown { repository: false }));

    let options = PasteOptions {
        repository_rundown: true,
        allow_remote_triggering: Some(true),
        ..plain()
    };
    r.paste(&data("y"), Place::AfterCurrent, options);
    assert!(r.is_locked());
    let effects = r.take_effects();
    assert!(effects.contains(&Effect::RepositoryRundown { repository: true }));
    assert!(effects.contains(&Effect::AllowRemoteTriggering { enabled: true }));
}

#[test]
fn duplicate_puts_independent_copies_after_the_current_row() {
    let mut r = build("a G[b] c");
    cmd(&mut r, "G").clone_group_id = "c1".into();
    cmd(&mut r, "G").note = "kept".into();
    pick(&mut r, "G");
    r.duplicate_selected_items();
    assert_eq!(outline(&r), "a G[b] G[b] c");
    let copy = r.tree().top_level()[2];
    assert_eq!(r.tree().command(copy).clone_group_id, "");
    assert_eq!(r.tree().command(copy).note, "kept");
    assert_eq!(r.undo_stack().count(), 1);
    assert_eq!(r.undo_stack().undo_text(), Some("Duplicate Items"));
}

#[test]
fn item_properties_go_to_selected_rows_of_the_same_type() {
    let mut r = build("m:a m:b s:c");
    cmd(&mut r, "a").note = "settings".into();
    cmd(&mut r, "a").videolayer = 20;
    pick(&mut r, "a");
    let clip = r.copy_selected_items();

    pick_many(&mut r, &["b", "c"]);
    r.paste_item_properties(&clip, true);
    assert_eq!(cmd(&mut r, "b").videolayer, 20);
    assert_eq!(cmd(&mut r, "b").note, "settings");
    assert_eq!(label(&r, Some(id(&r, "b"))), "b");
    // A still takes nothing from a movie.
    assert_eq!(cmd(&mut r, "c").videolayer, 10);
}

// ----- linked clones -----

#[test]
fn a_linked_clone_lands_after_its_source_and_shares_a_new_id() {
    let mut r = build("a b");
    cmd(&mut r, "a").trigger_bank = 4;
    pick(&mut r, "a");
    assert!(r.can_create_linked_clone());
    let clone = r.create_linked_clone().unwrap();
    assert_eq!(outline(&r), "a a b");
    assert_eq!(r.current(), Some(clone));
    assert_eq!(r.tree().row(clone), Some(1));
    assert_eq!(r.tree().command(clone).clone_group_id, "uuid-1");
    assert_eq!(cmd(&mut r, "a").clone_group_id, "uuid-1");
    // The copy does not take the bank.
    assert_eq!(r.tree().command(clone).trigger_bank, 0);

    // A clone of a clone joins the same group.
    let third = r.create_linked_clone().unwrap();
    assert_eq!(r.tree().command(third).clone_group_id, "uuid-1");
}

#[test]
fn groups_gateways_and_multiple_rows_are_not_cloned() {
    let mut r = build("G[a] b c");
    pick(&mut r, "G");
    assert!(!r.can_create_linked_clone());
    assert_eq!(r.create_linked_clone(), None);

    pick_many(&mut r, &["b", "c"]);
    assert!(!r.can_create_linked_clone());

    r.set_current(None);
    assert!(!r.can_create_linked_clone());

    let gateway = crate::basic::make::gateway(crate::item::types::AUTOPLAYGATEWAY, "gw", "1", None);
    let row = r.insert_item(gateway, Place::AfterCurrent);
    r.set_current(Some(row));
    assert!(!r.can_create_linked_clone());
}

#[test]
fn unlink_clears_the_id_of_the_current_row_only() {
    let mut r = build("a b");
    pick(&mut r, "a");
    assert!(!r.unlink_clone());
    let clone = r.create_linked_clone().unwrap();
    assert!(r.unlink_clone());
    assert_eq!(r.tree().command(clone).clone_group_id, "");
    assert_eq!(cmd(&mut r, "a").clone_group_id, "uuid-1");
    assert!(!r.unlink_clone());
}

#[test]
fn paste_as_linked_clones_links_the_copies_to_the_rows_they_came_from() {
    let mut r = build("a G[b c] d");
    cmd(&mut r, "b").clone_group_id = "old".into();
    pick_many(&mut r, &["a", "G"]);
    let mut clip = r.copy_selected_items();
    pick(&mut r, "d");
    assert!(r.paste_as_linked_clones(&mut clip));
    assert_eq!(outline(&r), "a G[b c] d a G[b c]");

    let top = r.tree().top_level().to_vec();
    let id_of = |row| r.tree().command(row).clone_group_id.clone();
    assert_eq!(id_of(top[0]), "uuid-1");
    assert_eq!(id_of(top[3]), "uuid-1");
    assert_eq!(id_of(top[1]), "uuid-2");
    assert_eq!(id_of(top[4]), "uuid-2");
    let inner = r.tree().children(Some(top[4])).to_vec();
    // A row that already had an id keeps it; the copy joins it.
    assert_eq!(id_of(inner[0]), "old");
    assert_eq!(id_of(inner[1]), "uuid-3");
}

#[test]
fn a_copy_whose_source_is_gone_keeps_the_id_it_was_copied_with() {
    let mut r = build("a b");
    cmd(&mut r, "a").clone_group_id = "was".into();
    pick(&mut r, "a");
    let mut clip = r.copy_selected_items();
    r.remove_selected_items();
    pick(&mut r, "b");
    r.paste_as_linked_clones(&mut clip);
    assert_eq!(cmd(&mut r, "a").clone_group_id, "was");

    let mut empty = r.copy_selected_items();
    empty.items.clear();
    assert!(!r.paste_as_linked_clones(&mut empty));
}

#[test]
fn a_copy_from_another_rundown_is_linked_there_first() {
    let mut from = build("a");
    pick(&mut from, "a");
    let mut clip = from.copy_selected_items();

    let mut to = build("z");
    // The wrong rundown does not touch the copy.
    to.link_clipboard_to_sources(&mut clip);
    assert_eq!(clip.items[0].item.command.clone_group_id, "");

    from.link_clipboard_to_sources(&mut clip);
    pick(&mut to, "z");
    to.paste(
        &clip.items,
        Place::AfterCurrent,
        PasteOptions {
            preserve_clone_links: true,
            ..plain()
        },
    );
    assert_eq!(cmd(&mut from, "a").clone_group_id, "uuid-1");
    assert_eq!(cmd(&mut to, "a").clone_group_id, "uuid-1");
}

// difference: rundown/linked-clone-ctrl-drag-copy-keep
#[test]
fn a_ctrl_drag_drops_linked_clones_and_skips_groups() {
    let mut r = build("a G[b] c");
    pick_many(&mut r, &["a", "G"]);
    let sources = r.clone_sources();
    assert_eq!(sources.len(), 1);
    pick(&mut r, "c");
    r.take_effects();
    let placed = r.drop_linked_clones(&sources, Place::BeforeCurrent);
    assert_eq!(outline(&r), "a G[b] a c");
    assert_eq!(placed.len(), 1);
    assert_eq!(r.tree().command(placed[0]).clone_group_id(), "uuid-1");
    assert_eq!(cmd(&mut r, "a").clone_group_id, "uuid-1");
    assert!(r.take_effects().contains(&Effect::ItemsChanged));
}

// dropMimeData's Ctrl branch walks `selectedItems()`: the clones go in in
// the order the rows were picked, not the rundown's.
#[test]
fn a_ctrl_drag_places_the_clones_in_pick_order() {
    let mut r = build("a b c");
    pick_many(&mut r, &["b", "a"]);
    let sources = r.clone_sources();
    let labels: Vec<&str> = sources.iter().map(|s| s.label.as_str()).collect();
    assert_eq!(labels, ["b", "a"]);
    pick(&mut r, "c");
    r.drop_linked_clones(&sources, Place::AfterCurrent);
    assert_eq!(outline(&r), "a b c b a");
}

#[test]
fn a_drop_that_moves_removes_the_dragged_rows_where_they_came_from() {
    let mut from = build("a G[b] c");
    pick_many(&mut from, &["a", "G"]);
    let clip = from.copy_selected_items();
    let dragged = from.selected().to_vec();

    let mut to = build("z");
    pick(&mut to, "z");
    to.paste(&clip.items, Place::AfterCurrent, plain());
    assert_eq!(to.last_paste_count(), 2);
    from.take_effects();
    from.remove_dragged_rows(&dragged);
    assert_eq!(outline(&from), "c");
    assert_eq!(outline(&to), "z a G[b]");
    // On-air drops the removed rows' timers and loops on this.
    assert!(from.take_effects().contains(&Effect::StructureChanged));
}
