// Gateways: finding partners, focus jumps, command relays, autoplay starting
// after an exit, and adding gateways. The cases follow the gateway branches
// of RundownTreeWidget (CHANGES.md "Gateways").

use crate::basic::{make, BasicCommand};
use crate::item::{types, GatewayProps};
use crate::testkit::*;
use crate::{ActionSource, Effect, Place, PlayoutType, ScrollHint};
use PlayoutType::*;

fn host() -> TestHost {
    TestHost::default()
}

fn gateway_command() -> BasicCommand {
    BasicCommand {
        gateway: Some(GatewayProps::default()),
        ..BasicCommand::default()
    }
}

// ----- finding -----

#[test]
fn exits_are_found_at_the_top_and_directly_in_top_level_groups() {
    let r = build("fg:1> G[fg:1<A H[fg:1<B]] fg:2<A");
    let found = r.find_gateway_exit("1", "").unwrap();
    assert_eq!(label(&r, Some(found.item)), "1<A");
    assert_eq!(found.container, Some(id(&r, "G")));
    assert_eq!(found.index, 0);
    assert_eq!(r.find_gateway_exit("1", "Exit A"), Some(found));
    // An exit in an inner group is out of reach.
    assert_eq!(r.find_gateway_exit("1", "Exit B"), None);
    assert_eq!(r.find_all_gateway_exits("1"), [found]);
    assert!(r.has_gateway_exit("2"));
    assert!(!r.has_gateway_exit("3"));

    let top = r.find_gateway_exit("2", "").unwrap();
    assert_eq!((top.container, top.index), (None, 2));
}

#[test]
fn partners_are_found_at_every_depth() {
    let r = build("G[H[fg:1>]] O[I[fg:1<A fg:1<B]]");
    let exit = r.find_gateway_partner("1", true, "Exit B").unwrap();
    assert_eq!(label(&r, Some(exit.item)), "1<B");
    assert_eq!(
        label(&r, r.find_gateway_partner("1", true, "").map(|l| l.item)),
        "1<A"
    );
    // The label does not matter when looking for the entrance.
    assert_eq!(
        label(
            &r,
            r.find_gateway_partner("1", false, "Exit Q").map(|l| l.item)
        ),
        "1>"
    );
    assert_eq!(r.find_gateway_partner("1", true, "Exit Q"), None);
    assert!(r.has_focus_gateway_partner("1", false, "Exit B"));
    assert!(r.has_focus_gateway_partner("1", true, ""));
    assert!(!r.has_focus_gateway_partner("2", true, ""));
}

#[test]
fn entrances_are_listed_once_per_gateway_and_type() {
    let r = build("fg:1> fg:1<A G[fg:2> cg:3> fg:1>] ag:4>");
    assert_eq!(
        r.gateway_entrances(types::FOCUSGATEWAY),
        [
            ("1".to_string(), "1>".to_string()),
            ("2".to_string(), "2>".to_string())
        ]
    );
    assert_eq!(
        r.gateway_entrances(types::COMMANDGATEWAY),
        [("3".to_string(), "3>".to_string())]
    );
    assert_eq!(r.gateway_entrances(types::AUTOPLAYGATEWAY).len(), 1);
}

#[test]
fn exit_labels_come_sorted() {
    let r = build("fg:1<B fg:1<A G[fg:1<C] fg:2<D");
    assert_eq!(r.gateway_exit_labels("1"), ["Exit A", "Exit B", "Exit C"]);
    assert!(r.gateway_exit_labels("9").is_empty());
}

#[test]
fn an_entrance_shows_a_button_per_exit_and_lights_the_one_it_takes() {
    let mut r = build("fg:1>B fg:1<B fg:1<A G[fg:1<C] fg:2>");
    let entrance = id(&r, "1>B");
    let noon = 12 * 3600 * 1000;
    assert_eq!(
        r.gateway_exit_buttons(entrance, noon),
        Some((
            vec!["Exit A".to_string(), "Exit B".into(), "Exit C".into()],
            "Exit B".to_string()
        ))
    );
    // An exit shows only Return; any other row has no buttons.
    assert_eq!(
        r.gateway_exit_buttons(id(&r, "1<A"), noon),
        Some((Vec::new(), String::new()))
    );
    assert_eq!(r.gateway_exit_buttons(id(&r, "G"), noon), None);
    // With no exit in the rundown, the selected exit is the one button.
    assert_eq!(
        r.gateway_exit_buttons(id(&r, "2>"), noon),
        Some((vec!["Exit A".to_string()], "Exit A".to_string()))
    );

    // A time condition that holds lights its exit instead.
    let props = cmd(&mut r, "1>B").gateway.as_mut().unwrap();
    props.condition_enabled = true;
    props.condition_operator = 1; // before
    props.condition_hour = 13;
    props.condition_exit_label = "Exit C".into();
    assert_eq!(r.gateway_exit_buttons(entrance, noon).unwrap().1, "Exit C");
}

#[test]
fn a_click_on_an_exit_button_changes_the_exit_the_entrance_takes() {
    let mut r = build("fg:1> fg:1<A fg:1<B");
    let entrance = id(&r, "1>");
    assert!(r.select_gateway_exit(entrance, "Exit B"));
    run(&mut r, &host(), "1>", Play);
    assert_eq!(label(&r, r.current()), "1<B");
    // Not on an exit, and not an undo step.
    assert!(!r.select_gateway_exit(id(&r, "1<A"), "Exit B"));
    assert!(!r.undo_stack().can_undo());
}

#[test]
fn return_on_an_exit_selects_the_entrance_or_asks_the_other_tabs() {
    let mut r = build("fg:1> a fg:1<A fg:2<A");
    r.take_effects();
    r.focus_jump_to_entrance("1");
    let entrance = id(&r, "1>");
    assert_eq!(r.current(), Some(entrance));
    assert_eq!(
        r.take_effects(),
        [Effect::ScrollTo {
            item: entrance,
            hint: ScrollHint::EnsureVisible
        }]
    );

    r.focus_jump_to_entrance("2");
    assert_eq!(r.current(), Some(entrance));
    assert_eq!(
        r.take_effects(),
        [Effect::CrossTabFocusGateway {
            gateway_id: "2".into(),
            from_is_exit: true,
            exit_label: String::new(),
        }]
    );
}

// ----- focus jumps -----

#[test]
fn executing_a_focus_gateway_moves_the_selection_and_plays_nothing() {
    let mut r = build("fg:1> a fg:1<A b fg:1<B");
    let h = host();
    let exit = id(&r, "1<A");
    let entrance = id(&r, "1>");
    r.take_effects();
    r.execute_command(&h, Play, ActionSource::KeyPress, Some(entrance), false);
    assert_eq!(r.current(), Some(exit));
    assert_eq!(r.selected(), [exit]);
    assert_eq!(
        r.take_effects(),
        [Effect::ScrollTo {
            item: exit,
            hint: ScrollHint::EnsureVisible
        }]
    );

    // And back from any exit.
    assert!(run(&mut r, &h, "1<B", Stop).is_empty());
    assert_eq!(r.current(), Some(entrance));
}

#[test]
fn a_focus_jump_opens_the_collapsed_groups_above_the_partner() {
    // `scrollToItem` expands every collapsed parent of the row it shows
    // (QTreeView::scrollTo), so the jump changes the tree: here the inner
    // group then plays as part of its parent's autoplay chain rather than as
    // a batch. Found by the random shows of the timeline oracle (item 348).
    let mut r = build("a:G[H(ag:1>) s] ag:1<A");
    let h = host();
    r.take_effects();
    assert!(run(&mut r, &h, "1<A", Play).is_empty());
    let entrance = id(&r, "1>");
    assert_eq!(r.current(), Some(entrance));
    assert_eq!(outline(&r), "G[H[1>] s] 1<A");

    // An exit at the top level has nothing to open.
    let mut r = build("O(ag:1>) ag:1<A");
    run(&mut r, &h, "1>", Stop);
    assert_eq!(outline(&r), "O(1>) 1<A");
}

#[test]
fn the_return_button_of_an_exit_goes_back_to_the_entrance() {
    // handleFocusJumpToEntrance, for an exit of any of the three kinds.
    for kind in ["fg", "ag", "cg"] {
        let mut r = build(&format!("{kind}:1> a {kind}:1<A b"));
        let entrance = id(&r, "1>");
        r.set_current(Some(id(&r, "b")));
        r.take_effects();
        r.focus_jump_to_entrance("1");
        assert_eq!(r.current(), Some(entrance), "{kind}");
        assert_eq!(
            r.take_effects(),
            [Effect::ScrollTo {
                item: entrance,
                hint: ScrollHint::EnsureVisible
            }]
        );
    }

    // No entrance here: another tab is asked, as the exit itself would.
    let mut r = build("fg:1<A b");
    r.take_effects();
    r.focus_jump_to_entrance("1");
    assert_eq!(
        r.take_effects(),
        [Effect::CrossTabFocusGateway {
            gateway_id: "1".into(),
            from_is_exit: true,
            exit_label: String::new(),
        }]
    );
}

#[test]
fn the_entrance_leads_to_its_selected_exit_or_the_one_its_condition_names() {
    let mut r = build("fg:1>B fg:1<A fg:1<B fg:1<C");
    let h = host(); // noon
    run(&mut r, &h, "1>B", Play);
    assert_eq!(label(&r, r.current()), "1<B");

    let props = cmd(&mut r, "1>B").gateway.as_mut().unwrap();
    props.condition_enabled = true;
    props.condition_operator = 1; // before
    props.condition_hour = 13;
    props.condition_exit_label = "Exit C".into();
    run(&mut r, &h, "1>B", Play);
    assert_eq!(label(&r, r.current()), "1<C");
}

#[test]
fn an_autoplay_gateway_that_is_executed_jumps_too() {
    let mut r = build("ag:1> am:x ag:1<A");
    assert!(run(&mut r, &host(), "1>", Play).is_empty());
    assert_eq!(label(&r, r.current()), "1<A");
    assert!(r.auto_play_queues().is_empty());
}

#[test]
fn a_partner_in_another_rundown_is_asked_for() {
    let mut r = build("fg:1>B a");
    let h = host();
    let entrance = id(&r, "1>B");
    r.take_effects();
    r.execute_command(&h, Play, ActionSource::KeyPress, Some(entrance), false);
    assert_eq!(
        r.take_effects(),
        [Effect::CrossTabFocusGateway {
            gateway_id: "1".into(),
            from_is_exit: false,
            exit_label: "Exit B".into()
        }]
    );

    let mut other = build("z fg:1<A fg:1<B");
    assert!(other.execute_focus_jump("1", false, "Exit B"));
    assert_eq!(label(&other, other.current()), "1<B");
    assert!(!other.execute_focus_jump("2", false, ""));

    let mut r = build("fg:1<A");
    let exit = id(&r, "1<A");
    r.execute_command(&h, Play, ActionSource::KeyPress, Some(exit), false);
    assert_eq!(
        r.take_effects(),
        [Effect::CrossTabFocusGateway {
            gateway_id: "1".into(),
            from_is_exit: true,
            exit_label: String::new()
        }]
    );
}

// ----- command gateways -----

#[test]
fn a_command_gateway_hands_the_command_to_the_row_after_its_exit() {
    let mut r = build("cg:1> a cg:1<A b c");
    let h = host();
    assert_eq!(run(&mut r, &h, "1>", Stop), ["b:Stop"]);
    assert_eq!(label(&r, r.current()), "b");

    // Its exit jumps back.
    assert!(run(&mut r, &h, "1<A", Play).is_empty());
    assert_eq!(label(&r, r.current()), "1>");
}

#[test]
fn a_command_gateway_relay_opens_the_collapsed_groups_above_the_row() {
    // `setCurrentItem` on the shown tree scrolls to the row
    // (`QAbstractItemView::currentChanged` -> `QTreeView::scrollTo`), which
    // expands every collapsed parent: from here and from another tab.
    let mut r = build("G(cg:1> cg:1<A b)");
    let h = host();
    assert_eq!(run(&mut r, &h, "1>", Play), ["b:Play"]);
    assert_eq!(outline(&r), "G[1> 1<A b]");

    let mut r = build("a O(cg:1<A b)");
    assert!(r.relay_command_to_gateway_exit(&h, "1", Play, "Exit A"));
    assert_eq!(label(&r, r.current()), "b");
    assert_eq!(outline(&r), "a O[1<A b]");
}

#[test]
fn a_command_gateway_picks_the_exit_by_label_and_falls_back_to_the_first() {
    let mut r = build("cg:1>B cg:1<A a cg:1<B b");
    let h = host();
    assert_eq!(run(&mut r, &h, "1>B", Play), ["b:Play"]);
    let mut r = build("cg:1>C cg:1<A a cg:1<B b");
    assert_eq!(run(&mut r, &h, "1>C", Play), ["a:Play"]);
}

// difference: rundown/command-gateway-leads-back-stops
#[test]
fn a_command_gateway_that_leads_back_to_itself_stops_instead_of_overflowing_the_stack() {
    let h = host();
    // The row after the exit is the entrance itself, or another entrance
    // whose exit is followed by the first.
    for (outline, entrance) in [
        ("cg:1<A cg:1>", "1>"),
        ("cg:2<A cg:1> a cg:1<A cg:2>", "1>"),
    ] {
        let mut r = build(outline);
        let row = id(&r, entrance);
        r.take_effects();
        assert!(r.execute_command(&h, Play, ActionSource::KeyPress, Some(row), false));
        let effects = r.take_effects();
        assert!(executes(&r, &effects).is_empty(), "{outline}");
        assert!(
            effects.iter().any(|effect| matches!(
                effect,
                Effect::Statusbar { message, error: true, .. }
                    if message.contains("leads back to itself")
            )),
            "{outline}: {effects:?}"
        );
        // Nothing is left half followed: the next press acts the same way.
        assert!(r.following_gateways.is_empty());
    }
    // Named by its row, not its id.
    let mut r = build("cg:1<A cg:1>");
    let row = id(&r, "1>");
    r.take_effects();
    r.execute_command(&h, Play, ActionSource::KeyPress, Some(row), false);
    assert!(r.take_effects().contains(&Effect::Statusbar {
        message: "Gateway \"1>\" leads back to itself; stopped".into(),
        timeout_ms: 3000,
        error: true,
    }));
    // A press after a panic that left a gateway marked as followed is a
    // fresh press.
    {
        let mut r = build("cg:1> cg:1<A b");
        let entrance = id(&r, "1>");
        r.following_gateways.push(entrance);
        assert_eq!(run(&mut r, &h, "1>", Play), ["b:Play"]);
    }
    // A chain through two gateways that ends somewhere still plays.
    let mut r = build("cg:1> cg:1<A cg:2> cg:2<A b");
    assert_eq!(run(&mut r, &h, "1>", Play), ["b:Play"]);
}

#[test]
fn a_command_with_no_exit_among_its_siblings_is_relayed() {
    let h = host();
    for outline in ["cg:1> a", "cg:1> cg:1<A", "G[cg:1> a] cg:1<A b"] {
        let mut r = build(outline);
        let entrance = id(&r, "1>");
        r.take_effects();
        r.execute_command(&h, Load, ActionSource::KeyPress, Some(entrance), false);
        assert_eq!(
            r.take_effects(),
            [Effect::CrossTabGatewayRelay {
                gateway_id: "1".into(),
                playout: Load,
                exit_label: "Exit A".into()
            }],
            "{outline}"
        );
    }
    // An exit with no entrance here asks the other rundowns for it.
    let mut r = build("cg:1<A");
    let exit = id(&r, "1<A");
    r.execute_command(&h, Play, ActionSource::KeyPress, Some(exit), false);
    assert!(matches!(
        r.take_effects()[..],
        [Effect::CrossTabFocusGateway {
            from_is_exit: true,
            ..
        }]
    ));
}

#[test]
fn a_relayed_command_runs_on_the_row_after_the_exit() {
    let mut r = build("x G[cg:1<A b] cg:2<A");
    let h = host();
    r.take_effects();
    assert!(r.relay_command_to_gateway_exit(&h, "1", Play, "Exit A"));
    assert_eq!(label(&r, r.current()), "b");
    let effects = r.take_effects();
    assert_eq!(executes(&r, &effects), ["b:Play"]);

    assert!(!r.relay_command_to_gateway_exit(&h, "1", Play, "Exit B"));
    // Nothing after the exit.
    assert!(!r.relay_command_to_gateway_exit(&h, "2", Play, ""));
}

// ----- autoplay arriving from another rundown -----

#[test]
fn autoplay_goes_on_after_a_top_level_exit() {
    let mut r = build("ag:1<A am:x ag:2<A");
    let h = host();
    r.take_effects();
    assert!(r.start_auto_play_from_gateway_exit(&h, "1", "Exit A"));
    let effects = r.take_effects();
    assert_eq!(executes(&r, &effects), ["x:Next"]);
    assert_eq!(queues(&r), [["x"]]);

    assert!(!r.start_auto_play_from_gateway_exit(&h, "9", ""));
    // An exit with nothing after it is found and nothing plays.
    assert!(r.start_auto_play_from_gateway_exit(&h, "2", ""));
    assert!(r.take_effects().is_empty());
}

#[test]
fn autoplay_goes_on_with_the_rows_of_the_group_after_the_exit() {
    let mut r = build("G[m:w ag:2> ag:1<A m:x s:y p ag:3> m:z]");
    let h = host();
    r.take_effects();
    assert!(r.start_auto_play_from_gateway_exit(&h, "1", "Exit A"));
    let effects = r.take_effects();
    assert_eq!(executes(&r, &effects), ["x:Next"]);
    assert_eq!(queues(&r), [["x", "y", "3>", "z"]]);
    let info = &r.auto_play_queues()[0];
    assert_eq!(info.group, Some(id(&r, "G")));
    assert!(info.is_top_level_chain);
    assert_eq!(label(&r, r.current_auto_play()), "x");
    // Every movie and still of the group got AutoPlay, also before the exit.
    assert!(cmd(&mut r, "w").auto_play);
}

#[test]
fn a_still_first_after_the_exit_is_played_and_nothing_queueable_makes_no_queue() {
    let mut r = build("G[ag:1<A s:y] H[ag:2<A p]");
    let h = host();
    r.take_effects();
    r.start_auto_play_from_gateway_exit(&h, "1", "");
    let effects = r.take_effects();
    assert_eq!(executes(&r, &effects), ["y:Play"]);
    assert!(r.start_auto_play_from_gateway_exit(&h, "2", ""));
    assert_eq!(queues(&r), [["y"]]);
}

// ----- adding gateways -----

#[test]
fn gateways_are_numbered_by_type() {
    let mut r = build("a");
    assert_eq!(r.gateway_label(types::FOCUSGATEWAY), "Gateway 1");
    assert_eq!(r.gateway_label(types::COMMANDGATEWAY), "Command Gateway 1");
    assert_eq!(
        r.gateway_label(types::AUTOPLAYGATEWAY),
        "Autoplay Gateway 1"
    );

    let mut row = make::gateway(types::FOCUSGATEWAY, "Gateway 7", "x", None);
    r.insert_item(row.clone(), Place::AfterCurrent);
    row.label = "My own name".into();
    r.insert_item(row, Place::AfterCurrent);
    assert_eq!(r.next_gateway_number(types::FOCUSGATEWAY), 8);
    assert_eq!(r.next_gateway_number(types::COMMANDGATEWAY), 1);
}

#[test]
fn a_new_gateway_is_an_entrance_and_its_first_exit() {
    let mut r = build("a b");
    pick(&mut r, "a");
    r.take_effects();
    let template = make::gateway(types::FOCUSGATEWAY, "", "", None);
    let (entrance, exit) = r
        .insert_gateway_pair(template, Place::AfterCurrent)
        .unwrap();
    assert_eq!(outline(&r), "a Gateway 1 Gateway 1 b");
    assert_eq!(r.tree().top_level()[1..3], [entrance, exit]);
    assert_eq!(r.current(), Some(exit));

    let props = r.tree().command(entrance).gateway.clone().unwrap();
    assert_eq!(
        (props.gateway_id.as_str(), props.is_exit),
        ("{uuid-1}", false)
    );
    assert_eq!(props.selected_exit_label, "Exit A");
    let props = r.tree().command(exit).gateway.clone().unwrap();
    assert_eq!(
        (props.gateway_id.as_str(), props.is_exit),
        ("{uuid-1}", true)
    );
    assert_eq!(props.exit_label, "Exit A");

    assert!(r.take_effects().contains(&Effect::GatewayExitsChanged {
        gateway_id: "{uuid-1}".into()
    }));
    assert_eq!(r.undo_stack().count(), 1);
    assert_eq!(r.undo_stack().undo_text(), Some("Add Item"));
    r.undo();
    assert_eq!(outline(&r), "a b");

    // Not a gateway: nothing happens.
    assert_eq!(
        r.insert_gateway_pair(make::movie("m"), Place::AfterCurrent),
        None
    );
    assert_eq!(outline(&r), "a b");
}

#[test]
fn another_exit_gets_the_next_letter_after_the_last_exit() {
    let mut r = build("a b");
    pick(&mut r, "a");
    let template = make::gateway(types::COMMANDGATEWAY, "", "", None);
    let (entrance, first) = r
        .insert_gateway_pair(template, Place::AfterCurrent)
        .unwrap();

    r.set_current(Some(entrance));
    r.take_effects();
    let second = r.add_gateway_exit(gateway_command()).unwrap();
    assert_eq!(r.tree().top_level()[1..4], [entrance, first, second]);
    assert_eq!(r.current(), Some(second));
    let item = r.tree().item(second);
    assert_eq!(item.type_name, types::COMMANDGATEWAY);
    assert_eq!(item.label, "Command Gateway 1");
    let props = item.command.gateway.clone().unwrap();
    assert_eq!((props.is_exit, props.exit_label.as_str()), (true, "Exit B"));
    assert_eq!(
        r.take_effects(),
        [Effect::GatewayExitsChanged {
            gateway_id: "{uuid-1}".into()
        }]
    );

    // From an exit as well.
    let third = r.add_gateway_exit(gateway_command()).unwrap();
    assert_eq!(r.tree().row(third), Some(4));
    assert_eq!(
        r.tree().command(third).gateway.as_ref().unwrap().exit_label,
        "Exit C"
    );
}

#[test]
fn an_exit_is_added_among_the_siblings_of_the_current_row() {
    let mut r = build("G[fg:1<A x] fg:1>");
    pick(&mut r, "1<A");
    let exit = r.add_gateway_exit(gateway_command()).unwrap();
    assert_eq!(r.tree().parent(exit), Some(id(&r, "G")));
    assert_eq!(r.tree().row(exit), Some(1));
    // The entrance is not among them: the new exit is named after the row.
    assert_eq!(r.tree().item(exit).label, "1<A");
    assert_eq!(
        r.tree().command(exit).gateway.as_ref().unwrap().exit_label,
        "Exit B"
    );

    // With no exit among the siblings it goes after the entrance.
    pick(&mut r, "1>");
    let exit = r.add_gateway_exit(gateway_command()).unwrap();
    assert_eq!((r.tree().parent(exit), r.tree().row(exit)), (None, Some(2)));
    assert_eq!(
        r.tree().command(exit).gateway.as_ref().unwrap().exit_label,
        "Exit A"
    );
}

#[test]
fn an_exit_needs_one_gateway_selected_and_a_gateway_command() {
    let mut r = build("a fg:1> fg:1<A");
    assert_eq!(r.add_gateway_exit(gateway_command()), None);
    pick(&mut r, "a");
    assert_eq!(r.add_gateway_exit(gateway_command()), None);
    pick_many(&mut r, &["1>", "1<A"]);
    assert_eq!(r.add_gateway_exit(gateway_command()), None);
    pick(&mut r, "1>");
    assert_eq!(r.add_gateway_exit(BasicCommand::default()), None);
    assert_eq!(outline(&r), "a 1> 1<A");
}

#[test]
fn an_exit_seen_first_is_not_listed_as_the_entrance() {
    let r = build("fg:5<A fg:5>");
    assert_eq!(
        r.gateway_entrances(types::FOCUSGATEWAY),
        [("5".to_string(), "5>".to_string())]
    );
}

#[test]
fn a_lone_entrance_has_no_focus_partner_and_a_lone_exit_none_either() {
    let r = build("fg:7> fg:8<A");
    assert!(!r.has_focus_gateway_partner("7", false, ""));
    assert!(!r.has_focus_gateway_partner("8", true, ""));
}

#[test]
fn an_exit_added_from_an_exit_is_named_after_the_entrance() {
    let mut r = build("fg:1> fg:1<A");
    pick(&mut r, "1<A");
    let exit = r.add_gateway_exit(gateway_command()).unwrap();
    assert_eq!(r.tree().item(exit).label, "1>");
}
