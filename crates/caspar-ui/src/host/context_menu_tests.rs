//! The rundown's row context menu and dropdown, driven through the hosted
//! rundown panel's model as the panel drives it, down to the rundown and
//! each tab's on-air player: Add Gateway Exit, the Auto-Loop submenu and
//! Allow Remote Triggering.

use caspar_panel_rundown::menus::{context_menu_state, ContextCommand, RundownCommand as Menu};
use caspar_panel_rundown::model::{ItemId as ViewId, RundownAction, TabId as ViewTab};
use caspar_panel_rundown::RundownViewModel;
use caspar_rundown::{ItemId, Place, RundownCommand};

use crate::config::Config;
use crate::hosted::HostedPanels;
use crate::rundown_vm::{new_item, CoreRundownVm};

fn hosted() -> HostedPanels {
    let mut hosted = HostedPanels::new(&Config::schema_defaults(), None, false);
    hosted.rundown.model = CoreRundownVm::in_memory();
    hosted
}

fn tab(hosted: &HostedPanels) -> ViewTab {
    ViewTab(hosted.rundown.model.active_tab().unwrap().0)
}

fn add(hosted: &mut HostedPanels, item_type: &str, label: &str) -> ItemId {
    hosted.rundown.model.edit(|r| {
        let item = new_item(item_type, label, label, "Studio").unwrap();
        r.insert_item(item, Place::AfterCurrent)
    })
}

fn select(hosted: &mut HostedPanels, rows: &[ItemId]) {
    hosted
        .rundown
        .model
        .edit(|r| r.select(rows.first().copied(), rows));
}

fn context(hosted: &mut HostedPanels, command: ContextCommand) {
    let tab = tab(hosted);
    hosted
        .rundown
        .model
        .apply(RundownAction::ContextMenu { tab, command });
}

/// The submenu as the panel shows it for the current selection.
fn submenu(hosted: &HostedPanels) -> (bool, bool, i32) {
    let view = hosted.rundown.model.view();
    let tab = &view.panes[0].tabs[view.panes[0].current];
    let s = context_menu_state(tab, |id| tab.auto_loops.get(&id).cloned());
    (s.auto_loop_visible, s.auto_loop_enabled, s.auto_loop_delay)
}

fn auto_loop(hosted: &HostedPanels, row: ItemId) -> Option<(bool, i32)> {
    hosted
        .rundown
        .model
        .rundown()
        .tree()
        .command(row)
        .auto_loop()
}

#[test]
fn auto_loop_entries_set_the_selected_rows_and_start_their_loops() {
    let mut h = hosted();
    let movie = add(&mut h, "MOVIE", "Clip");
    let audio = add(&mut h, "AUDIO", "Jingle");
    let still = add(&mut h, "STILL", "Logo");
    let active_tab = h.rundown.model.active_tab().unwrap();

    select(&mut h, &[audio]);
    assert_eq!(submenu(&h).0, false, "no auto-loop row selected");

    select(&mut h, &[movie, audio, still]);
    assert_eq!(submenu(&h), (true, false, 5));

    context(&mut h, ContextCommand::SetAutoLoopDelay(30));
    assert_eq!(auto_loop(&h, movie), Some((false, 30)));
    assert_eq!(auto_loop(&h, still), Some((false, 30)));
    assert_eq!(auto_loop(&h, audio), None);
    assert_eq!(submenu(&h), (true, false, 30));

    context(&mut h, ContextCommand::SetAutoLoop(true));
    assert_eq!(auto_loop(&h, movie), Some((true, 30)));
    assert_eq!(submenu(&h), (true, true, 30));

    // The tab's player hears it on the next pass: both loops count down.
    h.play(None);
    let engine = h.onair_of(active_tab).unwrap().playout().engine();
    assert!(engine.auto_loop_active(movie));
    assert!(engine.auto_loop_active(still));
    assert!(!engine.auto_loop_active(audio));

    // The Custom Delay dialog's OK comes back as a delay like the presets.
    context(&mut h, ContextCommand::SetAutoLoopDelay(7));
    assert_eq!(auto_loop(&h, still), Some((true, 7)));

    context(&mut h, ContextCommand::SetAutoLoop(false));
    h.play(None);
    let engine = h.onair_of(active_tab).unwrap().playout().engine();
    assert!(!engine.auto_loop_active(movie));
    assert!(!engine.auto_loop_active(still));
    assert_eq!(submenu(&h), (true, false, 7));
}

#[test]
fn a_groups_auto_loop_is_set_from_the_menu() {
    let mut h = hosted();
    let group = add(&mut h, "GROUP", "Block");
    select(&mut h, &[group]);
    assert_eq!(submenu(&h), (true, false, 5));
    context(&mut h, ContextCommand::SetAutoLoop(true));
    assert_eq!(auto_loop(&h, group), Some((true, 5)));
}

#[test]
fn add_gateway_exit_adds_the_next_lettered_exit_after_the_last() {
    let mut h = hosted();
    let (entrance, exit_a) = h
        .rundown
        .model
        .edit(|r| {
            let template = new_item("AUTOPLAYGATEWAY", "", "", "").unwrap();
            r.insert_gateway_pair(template, Place::AfterCurrent)
        })
        .unwrap();
    let after = add(&mut h, "MOVIE", "After");
    // Rows: entrance, Exit A, After.

    select(&mut h, &[entrance]);
    context(&mut h, ContextCommand::AddGatewayExit);
    select(&mut h, &[exit_a]);
    context(&mut h, ContextCommand::AddGatewayExit);

    let r = h.rundown.model.rundown();
    let rows = r.tree().top_level().to_vec();
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[0], entrance);
    assert_eq!(rows[1], exit_a);
    assert_eq!(rows[4], after);
    let gateway = |row: ItemId| r.tree().command(row).gateway().cloned().unwrap();
    let id = gateway(entrance).gateway_id;
    for (row, label) in [(rows[2], "Exit B"), (rows[3], "Exit C")] {
        let g = gateway(row);
        assert!(g.is_exit);
        assert_eq!(g.gateway_id, id);
        assert_eq!(g.exit_label, label);
        assert_eq!(r.tree().item(row).type_name, "AUTOPLAYGATEWAY");
        assert_eq!(r.tree().item(row).label, r.tree().item(entrance).label);
    }
    // The new exit is current, and the entrance's dropdown lists it.
    assert_eq!(r.current(), Some(rows[3]));
    let view = h.rundown.model.view();
    let entrance_row = view.panes[0].tabs[0]
        .find(ViewId(entrance.raw()))
        .unwrap()
        .0;
    let exits: Vec<_> = entrance_row
        .gateway
        .as_ref()
        .unwrap()
        .exits
        .iter()
        .cloned()
        .collect();
    assert_eq!(exits, ["Exit A", "Exit B", "Exit C"]);
}

#[test]
fn add_gateway_exit_does_nothing_off_a_gateway_or_on_several_rows() {
    let mut h = hosted();
    let (entrance, _) = h
        .rundown
        .model
        .edit(|r| {
            let template = new_item("FOCUSGATEWAY", "", "", "").unwrap();
            r.insert_gateway_pair(template, Place::AfterCurrent)
        })
        .unwrap();
    let movie = add(&mut h, "MOVIE", "Clip");
    select(&mut h, &[movie]);
    context(&mut h, ContextCommand::AddGatewayExit);
    select(&mut h, &[entrance, movie]);
    context(&mut h, ContextCommand::AddGatewayExit);
    assert_eq!(h.rundown.model.rundown().tree().top_level().len(), 3);
}

#[test]
fn allow_remote_triggering_switches_the_rundown_and_tells_the_window() {
    let mut h = hosted();
    let tab = h.rundown.model.active_tab().unwrap();
    assert!(!h
        .rundown
        .model
        .rundown_of(tab)
        .unwrap()
        .allow_remote_triggering());
    h.rundown
        .model
        .apply(RundownAction::Rundown(Menu::AllowRemoteTriggering(true)));
    assert!(h
        .rundown
        .model
        .rundown_of(tab)
        .unwrap()
        .allow_remote_triggering());
    let view = h.rundown.model.view();
    assert!(view.panes[0].tabs[0].allow_remote_triggering);
    // The main menu's tick follows the bus event (MainWindow::allowRemoteTriggering).
    let fired = h.rundown.model.take_fired();
    assert!(
        fired.iter().any(|e| matches!(
            e,
            caspar_core::Event::AllowRemoteTriggering(ev) if ev.enabled
        )),
        "{fired:?}"
    );

    h.rundown
        .model
        .apply(RundownAction::Rundown(Menu::AllowRemoteTriggering(false)));
    assert!(!h
        .rundown
        .model
        .rundown_of(tab)
        .unwrap()
        .allow_remote_triggering());
}
