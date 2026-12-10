// Drops into a rundown, as RundownTreeBaseWidget::dropMimeData,
// aimAtDropSpot and RundownTreeWidget::insertRundownItem do them. Outlines
// read "a G[b c] d": rows by label, a group's rows in brackets.

use super::*;
use caspar_panel_library::drag::{library_items, preset_item};
use caspar_panel_library::rows::{library_row, Row};
use caspar_rundown::BasicCommand;

use crate::rundown_vm::{library_row as make_row, CoreRundownVm, TAB};
use caspar_panel_rundown::model::{DragPayload, ItemId as ViewId, RundownAction};
use caspar_panel_rundown::RundownViewModel;

type R = Rundown<BasicCommand>;

fn item(label: &str) -> Item<BasicCommand> {
    let kind = if label.starts_with(|c: char| c.is_ascii_uppercase()) {
        "GROUP"
    } else {
        "MOVIE"
    };
    Item::new(kind, label, label, "Server", BasicCommand::default())
}

/// Builds a rundown from an outline.
fn build(outline: &str) -> R {
    let mut r = R::default();
    let mut group: Option<ItemId> = None;
    for word in outline.split_whitespace() {
        let (label, opens, closes) = {
            let closes = word.ends_with(']');
            let word = word.trim_end_matches(']');
            match word.split_once('[') {
                Some((g, first)) => (g.to_string() + "|" + first, true, closes),
                None => (word.to_string(), false, closes),
            }
        };
        if opens {
            let (g, first) = label.split_once('|').unwrap();
            r.set_current(None);
            let id = r.insert_item(item(g), Place::AfterCurrent);
            r.set_expanded(id, true);
            group = Some(id);
            if !first.is_empty() {
                r.insert_item(item(first), Place::IntoGroup(id));
            }
        } else {
            match group {
                Some(g) => {
                    r.insert_item(item(&label), Place::IntoGroup(g));
                }
                None => {
                    r.set_current(None);
                    r.insert_item(item(&label), Place::AfterCurrent);
                }
            }
        }
        if closes {
            group = None;
        }
    }
    r.set_current(None);
    r
}

fn outline(r: &R) -> String {
    fn walk(r: &R, parent: Option<ItemId>, out: &mut Vec<String>) {
        for &id in r.tree().children(parent) {
            let label = r.tree().item(id).label.clone();
            if r.tree().is_group(id) {
                let mut inner = Vec::new();
                walk(r, Some(id), &mut inner);
                out.push(format!("{label}[{}]", inner.join(" ")));
            } else {
                out.push(label);
            }
        }
    }
    let mut out = Vec::new();
    walk(r, None, &mut out);
    out.join(" ")
}

fn id(r: &R, label: &str) -> ItemId {
    r.tree()
        .all()
        .into_iter()
        .find(|&i| r.tree().item(i).label == label)
        .unwrap_or_else(|| panic!("no row {label}"))
}

fn ids(r: &R, labels: &[&str]) -> Vec<ItemId> {
    labels.iter().map(|l| id(r, l)).collect()
}

fn model(label: &str, kind: &str) -> LibraryModel {
    LibraryModel::new(7, label, label, "Server", kind, 0, "00:00:10:00")
}

fn make(m: &LibraryModel) -> Option<Item<BasicCommand>> {
    make_row(m, 2, 30)
}

// --- aimAtDropSpot ----------------------------------------------------------

#[test]
fn the_upper_half_lands_before_the_row_and_the_lower_half_after_it() {
    let mut r = build("a b c");
    let b = id(&r, "b");
    drop_library_items(
        &mut r,
        &[model("x", "MOVIE")],
        Some(b),
        DropPlace::Before,
        make,
    );
    assert_eq!(outline(&r), "a x b c");
    let b = id(&r, "b");
    drop_library_items(
        &mut r,
        &[model("y", "MOVIE")],
        Some(b),
        DropPlace::After,
        make,
    );
    assert_eq!(outline(&r), "a x b y c");
}

#[test]
fn past_the_last_row_is_the_end_of_the_top_level_even_under_an_open_group() {
    // The last visible row is inside the group; the drop still goes after it,
    // at the top level (current item none, addChild on the root).
    let mut r = build("a G[b c]");
    drop_library_items(&mut r, &[model("x", "MOVIE")], None, DropPlace::End, make);
    assert_eq!(outline(&r), "a G[b c] x");
}

#[test]
fn the_lower_half_of_an_open_group_lands_first_inside_it() {
    // The panel's resolve_drop anchors Into on the group's first child.
    let mut r = build("a G[b c] d");
    let b = id(&r, "b");
    drop_library_items(
        &mut r,
        &[model("x", "MOVIE")],
        Some(b),
        DropPlace::Into,
        make,
    );
    assert_eq!(outline(&r), "a G[x b c] d");
}

#[test]
fn the_lower_half_of_an_empty_group_lands_inside_it_and_opens_it() {
    let mut r = build("a E[] d");
    let e = id(&r, "E");
    r.set_expanded(e, false);
    drop_library_items(
        &mut r,
        &[model("x", "MOVIE"), model("y", "STILL")],
        Some(e),
        DropPlace::IntoEmpty,
        make,
    );
    assert_eq!(outline(&r), "a E[x y] d");
    assert!(r.tree().node(e).expanded);
}

#[test]
fn the_upper_half_of_a_row_in_a_group_lands_in_that_group() {
    let mut r = build("G[a b] c");
    let b = id(&r, "b");
    drop_library_items(
        &mut r,
        &[model("x", "MOVIE")],
        Some(b),
        DropPlace::Before,
        make,
    );
    assert_eq!(outline(&r), "G[a x b] c");
}

// --- Library rows -----------------------------------------------------------

#[test]
fn several_library_rows_keep_their_order_wherever_they_land() {
    // Deliberate difference: the original reversed them on an upper half.
    for (place, expected) in [
        (DropPlace::Before, "a x y z b"),
        (DropPlace::After, "a b x y z"),
    ] {
        let mut r = build("a b");
        let b = id(&r, "b");
        let models = [
            model("x", "MOVIE"),
            model("y", "AUDIO"),
            model("z", "TEMPLATE"),
        ];
        let landed = drop_library_items(&mut r, &models, Some(b), place, make);
        assert_eq!(landed.len(), 3);
        assert_eq!(outline(&r), expected, "{place:?}");
        // The last one dropped is current, as each insert makes it so.
        assert_eq!(r.current(), Some(id(&r, "z")));
    }
}

#[test]
fn a_library_drop_is_one_undo_step() {
    let mut r = build("a b");
    let a = id(&r, "a");
    let models = [model("x", "MOVIE"), model("y", "MOVIE")];
    drop_library_items(&mut r, &models, Some(a), DropPlace::After, make);
    assert_eq!(r.undo_stack().undo_text(), Some("Drag & Drop"));
    r.undo();
    assert_eq!(outline(&r), "a b");
}

#[test]
fn a_dropped_row_takes_the_librarys_channel_and_layer() {
    let mut r = build("");
    drop_library_items(&mut r, &[model("x", "MOVIE")], None, DropPlace::End, make);
    let x = r.tree().item(id(&r, "x"));
    assert_eq!((x.command.channel, x.command.videolayer), (2, 30));
    assert_eq!(x.type_name, "MOVIE");
    assert_eq!(x.device_name, "Server");
}

#[test]
fn a_gateway_comes_in_as_an_entrance_and_its_first_exit() {
    let mut r = build("a");
    let a = id(&r, "a");
    let landed = drop_library_items(
        &mut r,
        &[model("Gateway", "FOCUSGATEWAY")],
        Some(a),
        DropPlace::After,
        make,
    );
    assert_eq!(landed.len(), 2);
    let exit = r.tree().item(landed[1]);
    let props = exit.command.gateway.as_ref().unwrap();
    assert!(props.is_exit);
    assert_eq!(props.exit_label, "Exit A");
    assert_eq!(r.tree().item(landed[0]).label, "Gateway 1");
}

#[test]
fn a_type_the_factory_does_not_make_is_skipped() {
    let mut r = build("a");
    let landed = drop_library_items(
        &mut r,
        &[model("G", "GROUP"), model("?", "NOPE"), model("x", "MOVIE")],
        None,
        DropPlace::End,
        make,
    );
    assert_eq!(landed.len(), 1);
    assert_eq!(outline(&r), "a x");
}

/// Every Library tree that drags rows, through the text the Library builds
/// and the reading the rundown does.
#[test]
fn every_library_tree_drops_its_rows() {
    let cases = [
        ("treeWidgetVideo", "MOVIE"),
        ("treeWidgetAudio", "AUDIO"),
        ("treeWidgetImage", "STILL"),
        ("treeWidgetTemplate", "TEMPLATE"),
        ("treeWidgetTool", "SOLIDCOLOR"),
    ];
    for (tree, kind) in cases {
        let a = library_row(&model("one", kind), "", "00:00:10:00");
        let b = library_row(&model("two", kind), "", "00:00:10:00");
        let drag = library_items(tree, &[&a, &b]);
        let Some(LibraryDropped::Items(models)) = read_library_item(&drag.data) else {
            panic!("{tree} did not read back");
        };
        let mut r = build("");
        let landed = drop_library_items(&mut r, &models, None, DropPlace::End, make);
        assert_eq!(landed.len(), 2, "{tree}");
        assert_eq!(outline(&r), "one two", "{tree}");
        assert_eq!(r.tree().item(landed[0]).type_name, kind, "{tree}");
    }
}

#[test]
fn a_preset_and_stored_data_read_as_the_rundown_reads_them() {
    let preset = Row {
        cols: vec!["Open".into(), "4".into(), "<items/>".into()],
        icon: "",
        tooltip: None,
    };
    assert_eq!(
        read_library_item(&preset_item(&preset).data),
        Some(LibraryDropped::Preset("<items/>".into()))
    );
    // Stored data is the Inspector's, never the rundown's.
    assert_eq!(read_library_item("<treeWidgetData>,,scores"), None);
    // A payload the original would have indexed past the end of.
    assert_eq!(read_library_item("<treeWidgetVideo>,,x"), None);
}

#[test]
fn a_preset_lands_at_the_drop_and_the_selection_moves_down() {
    let mut r = build("a b");
    let preset = vec![r.tree().to_data(id(&r, "a"))];
    let b = id(&r, "b");
    drop_preset(
        &mut r,
        &preset,
        Some(b),
        DropPlace::Before,
        PasteOptions::default(),
    );
    assert_eq!(outline(&r), "a a b");
    assert_eq!(r.undo_stack().undo_text(), Some("Drag & Drop"));
}

// --- Inside one rundown -----------------------------------------------------

#[test]
fn rows_move_to_where_they_are_dropped() {
    let mut r = build("a b c d");
    let rows = ids(&r, &["a", "b"]);
    let d = id(&r, "d");
    let out = drop_within(&mut r, &rows, Some(d), DropPlace::Before, false);
    assert!(out.landed);
    assert_eq!(outline(&r), "c a b d");
    assert_eq!(r.undo_stack().undo_text(), Some("Drag & Drop"));
    r.undo();
    assert_eq!(outline(&r), "a b c d");
}

#[test]
fn a_row_moves_into_and_out_of_a_group() {
    let mut r = build("a G[b] c");
    let rows = ids(&r, &["a"]);
    let b = id(&r, "b");
    drop_within(&mut r, &rows, Some(b), DropPlace::After, false);
    assert_eq!(outline(&r), "G[b a] c");

    let rows = ids(&r, &["b"]);
    let c = id(&r, "c");
    drop_within(&mut r, &rows, Some(c), DropPlace::After, false);
    assert_eq!(outline(&r), "G[a] c b");

    let rows = ids(&r, &["a"]);
    drop_within(&mut r, &rows, None, DropPlace::End, false);
    assert_eq!(outline(&r), "G[] c b a");

    let rows = ids(&r, &["c"]);
    let g = id(&r, "G");
    drop_within(&mut r, &rows, Some(g), DropPlace::IntoEmpty, false);
    assert_eq!(outline(&r), "G[c] b a");
}

#[test]
fn a_group_let_go_inside_an_inner_group_moves_nothing_and_says_so() {
    // Groups nest one level: a group lands in a top-level group, not in a
    // group inside one.
    let mut r = build("a G[b] H[c]");
    let g = id(&r, "G");
    let inner = r.insert_item(item("I"), Place::IntoGroup(g));
    r.insert_item(item("i"), Place::IntoGroup(inner));
    assert_eq!(outline(&r), "a G[b I[i]] H[c]");
    let rows = ids(&r, &["H"]);
    let b = id(&r, "i");
    let out = drop_within(&mut r, &rows, Some(b), DropPlace::After, false);
    assert!(!out.landed);
    assert_eq!(out.notice, drop_rules::nothing_landed_notice());
    assert_eq!(outline(&r), "a G[b I[i]] H[c]");

    // One level down is fine.
    let rows = ids(&r, &["H"]);
    let b = id(&r, "b");
    assert!(drop_within(&mut r, &rows, Some(b), DropPlace::After, false).landed);
    assert_eq!(outline(&r), "a G[b H[c] I[i]]");
}

#[test]
fn a_ctrl_drag_places_linked_clones_at_the_drop_and_keeps_the_rows() {
    let mut r = build("a b G[c] d");
    let rows = ids(&r, &["a", "G"]);
    let d = id(&r, "d");
    let out = drop_within(&mut r, &rows, Some(d), DropPlace::Before, true);
    assert!(out.landed);
    // Groups are not cloned.
    assert_eq!(outline(&r), "a b G[c] a d");
    let all: Vec<ItemId> = r
        .tree()
        .all()
        .into_iter()
        .filter(|&i| r.tree().item(i).label == "a")
        .collect();
    let link = &r.tree().item(all[0]).command.clone_group_id;
    assert!(!link.is_empty());
    assert_eq!(&r.tree().item(all[1]).command.clone_group_id, link);
}

#[test]
fn a_moved_linked_clone_stays_linked() {
    // Deliberate difference: the original unlinked it.
    let mut r = build("a b c");
    let rows = ids(&r, &["a"]);
    let c = id(&r, "c");
    drop_within(&mut r, &rows, Some(c), DropPlace::Before, true);
    let clone = id(&r, "a");
    let link = r.tree().item(clone).command.clone_group_id.clone();
    drop_within(&mut r, &[clone], None, DropPlace::End, false);
    assert_eq!(outline(&r), "b a c a");
    let last = *r.tree().top_level().last().unwrap();
    assert_eq!(r.tree().item(last).command.clone_group_id, link);
}

// --- Between rundowns (the other pane, another tab) -------------------------

#[test]
fn rows_dragged_from_another_rundown_move_there() {
    let mut source = build("a b c");
    let mut target = build("x y");
    let rows = ids(&source, &["a", "c"]);
    let y = id(&target, "y");
    let out = drop_between(
        &mut source,
        &mut target,
        &rows,
        Some(y),
        DropPlace::Before,
        false,
    );
    assert!(out.landed);
    assert_eq!(out.notice, "");
    assert_eq!(outline(&target), "x a c y");
    assert_eq!(outline(&source), "b");
}

#[test]
fn a_locked_source_keeps_its_rows_and_the_drop_is_a_copy() {
    let mut source = build("a b");
    source.set_locked(true);
    let mut target = build("x");
    let rows = ids(&source, &["a"]);
    let out = drop_between(&mut source, &mut target, &rows, None, DropPlace::End, false);
    assert_eq!(out.notice, drop_rules::copied_notice(true));
    assert_eq!(outline(&target), "x a");
    assert_eq!(outline(&source), "a b");
}

#[test]
fn a_locked_target_takes_nothing() {
    let mut source = build("a b");
    let mut target = build("x");
    target.set_locked(true);
    let rows = ids(&source, &["a"]);
    let out = drop_between(&mut source, &mut target, &rows, None, DropPlace::End, false);
    assert!(!out.landed);
    assert_eq!(out.notice, drop_rules::refusal_reason(true, false, true));
    assert_eq!(outline(&target), "x");
    assert_eq!(outline(&source), "a b");
}

#[test]
fn a_group_refused_by_the_target_is_not_taken_from_the_source() {
    let mut source = build("H[c]");
    let mut target = build("G[b]");
    let g = id(&target, "G");
    let inner = target.insert_item(item("I"), Place::IntoGroup(g));
    target.insert_item(item("i"), Place::IntoGroup(inner));
    let rows = ids(&source, &["H"]);
    let b = id(&target, "i");
    let out = drop_between(
        &mut source,
        &mut target,
        &rows,
        Some(b),
        DropPlace::After,
        false,
    );
    assert_eq!(out.notice, drop_rules::nothing_landed_notice());
    assert_eq!(outline(&source), "H[c]");
}

#[test]
fn a_ctrl_drag_from_another_rundown_links_and_keeps_the_rows() {
    let mut source = build("a b");
    let mut target = build("x");
    let rows = ids(&source, &["b"]);
    drop_between(&mut source, &mut target, &rows, None, DropPlace::End, true);
    assert_eq!(outline(&source), "a b");
    assert_eq!(outline(&target), "x b");
    let link = &source.tree().item(id(&source, "b")).command.clone_group_id;
    assert!(!link.is_empty());
    assert_eq!(
        &target.tree().item(id(&target, "b")).command.clone_group_id,
        link
    );
}

// --- The window's rundown ----------------------------------------------------

fn vm_ids(vm: &CoreRundownVm, label: &str) -> ViewId {
    let r = vm.rundown();
    ViewId(id(r, label).raw())
}

#[test]
fn the_windows_rundown_takes_a_library_drop_at_the_cursor() {
    let mut vm = CoreRundownVm::new(build("a b"));
    vm.set_library_drop(3, 40);
    let row = library_row(&model("clip", "MOVIE"), "", "00:00:10:00");
    let drag = library_items("treeWidgetVideo", &[&row]);
    let anchor = vm_ids(&vm, "b");
    vm.apply(RundownAction::Drop {
        tab: TAB,
        payload: DragPayload::LibraryItem(drag.data),
        anchor: Some(anchor),
        place: DropPlace::Before,
    });
    assert_eq!(outline(vm.rundown()), "a clip b");
    let clip = vm.rundown().tree().item(id(vm.rundown(), "clip"));
    assert_eq!((clip.command.channel, clip.command.videolayer), (3, 40));
}

#[test]
fn the_windows_rundown_moves_rows_into_a_group() {
    let mut vm = CoreRundownVm::new(build("a G[b] c"));
    let a = vm_ids(&vm, "a");
    let b = vm_ids(&vm, "b");
    vm.apply(RundownAction::Drop {
        tab: TAB,
        payload: DragPayload::RundownItems {
            source: TAB,
            items: vec![a],
            linked_clone: false,
        },
        anchor: Some(b),
        place: DropPlace::Into,
    });
    assert_eq!(outline(vm.rundown()), "G[a b] c");
}

// --- Library requests in the window (item 164) -------------------------------

const PRESET: &str = "<items><item><type>MOVIE</type><label>p1</label><name>AMB</name>\
                      <channel>2</channel><color>Sienna</color></item>\
                      <item><type>STILL</type><label>p2</label></item></items>";

#[test]
fn the_windows_rundown_takes_a_preset_drop_at_the_cursor() {
    let mut vm = CoreRundownVm::new(build("a b"));
    let preset = Row {
        cols: vec!["Opener".into(), "1".into(), PRESET.into()],
        icon: "",
        tooltip: None,
    };
    let drag = preset_item(&preset);
    let anchor = vm_ids(&vm, "b");
    vm.apply(RundownAction::Drop {
        tab: TAB,
        payload: DragPayload::LibraryItem(drag.data),
        anchor: Some(anchor),
        place: DropPlace::Before,
    });
    assert_eq!(outline(vm.rundown()), "a p1 p2 b");
    // One undo step takes the whole drop back.
    vm.edit(|r| r.undo());
    assert_eq!(outline(vm.rundown()), "a b");
}

#[test]
fn a_preset_remembers_what_its_rows_were_read_as() {
    let mut vm = CoreRundownVm::new(build("a b"));
    vm.add_preset(PRESET);
    let pasted = vm.take_pasted();
    assert_eq!(pasted.len(), 1);
    let (ids, read) = &pasted[0];
    assert_eq!(ids.len(), 2);
    assert_eq!(read[0].label, "p1");
    assert_eq!(vm.rundown().tree().item(ids[0]).label, "p1");
    assert!(vm.take_pasted().is_empty());
}

#[test]
fn add_preset_lands_below_the_current_row_and_moves_the_selection_down() {
    let mut vm = CoreRundownVm::new(build("a b"));
    let a = id(vm.rundown(), "a");
    vm.edit(|r| r.select(Some(a), &[a]));
    vm.add_preset(PRESET);
    assert_eq!(outline(vm.rundown()), "a p1 p2 b");
    // The paste leaves the current row where it was; `selectItemBelow`
    // then moves it onto the first pasted row.
    let current = vm.rundown().current().unwrap();
    assert_eq!(vm.rundown().tree().item(current).label, "p1");
    // The preset's channel came with it, clone links did not.
    let p1 = vm.rundown().tree().item(id(vm.rundown(), "p1"));
    assert_eq!(p1.command.channel, 2);
}

#[test]
fn a_library_double_click_adds_a_row_below_the_current_one() {
    let mut vm = CoreRundownVm::new(build("a b"));
    vm.set_library_drop(3, 40);
    let a = id(vm.rundown(), "a");
    vm.edit(|r| r.select(Some(a), &[a]));
    vm.add_library_item(&model("clip", "MOVIE"));
    assert_eq!(outline(vm.rundown()), "a clip b");
    let clip = id(vm.rundown(), "clip");
    assert_eq!(vm.rundown().current(), Some(clip));
    let row = vm.rundown().tree().item(clip);
    assert_eq!((row.command.channel, row.command.videolayer), (3, 40));
    // One "Add Item" step.
    assert_eq!(
        vm.rundown().undo_stack().undo_text(),
        Some("Add Item")
    );
}

#[test]
fn a_library_double_click_with_nothing_current_adds_at_the_end() {
    let mut vm = CoreRundownVm::new(build("a b"));
    vm.add_library_item(&model("clip", "MOVIE"));
    vm.add_library_item(&model("NOSUCHTYPE", "NOSUCHTYPE"));
    assert_eq!(outline(vm.rundown()), "a b clip");
}

#[test]
fn a_library_gateway_adds_its_entrance_and_first_exit() {
    let mut vm = CoreRundownVm::new(build("a"));
    vm.add_library_item(&model("Gateway", "FOCUSGATEWAY"));
    assert_eq!(vm.rundown().tree().top_level().len(), 3);
}

#[test]
fn stored_data_dropped_on_a_template_row_goes_to_the_inspector() {
    let mut vm = CoreRundownVm::new(build("a"));
    vm.apply(RundownAction::AddTemplateData {
        tab: TAB,
        value: "weather".into(),
    });
    assert_eq!(vm.take_template_data(), ["weather"]);
    assert!(vm.take_messages().is_empty(), "no longer a 'waits' message");
}
