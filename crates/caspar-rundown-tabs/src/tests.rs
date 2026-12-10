//! Tests for `RundownWidget.cpp`. The original has none for this code: it
//! could only be reached through live `QTabWidget`s. These follow the source
//! slot by slot, and Qt's documented tab bar behaviour where the source
//! leans on it.

use caspar_core::events::{
    AddPresetItemEvent, DeleteRundownEvent, LockRundownEvent, OpenRundownFromUrlEvent,
    RepositoryRundownEvent, SaveAsPresetEvent,
};
use caspar_core::Event;
use caspar_rundown::basic::make;
use caspar_rundown::item::types;
use caspar_rundown::{ActionSource, BasicCommand, Effect, Item, PlayoutType, TriggerBanks};

use crate::clipboard::{MemoryClipboard, SystemClipboard};
use crate::presets::PresetStore;
use crate::testkit::*;
use crate::workspace::{ArrowKey, Orientation, Out, PaneId, Workspace, LOCK_PREFIX};
use crate::{TabId, XmlCodec};

use PaneId::{Primary, Secondary};

fn first(w: &W) -> TabId {
    w.pane_tabs(Primary)[0]
}

/// A workspace with `n` tabs in the primary pane, the last one current.
fn with_tabs(n: usize) -> (W, MemoryClipboard, Vec<TabId>) {
    let (mut w, clipboard) = workspace();
    for _ in 1..n {
        w.create_new_rundown();
    }
    w.take_out();
    let tabs = w.pane_tabs(Primary).to_vec();
    (w, clipboard, tabs)
}

fn entrance(type_name: &str, id: &str, selected: &str) -> Item<BasicCommand> {
    let mut row = make::gateway(type_name, &format!("{id}>"), id, None);
    if !selected.is_empty() {
        row.command.gateway.as_mut().unwrap().selected_exit_label = selected.to_string();
    }
    row
}

fn exit(type_name: &str, id: &str, label: &str) -> Item<BasicCommand> {
    make::gateway(type_name, &format!("{id}<{label}"), id, Some(label))
}

// ----- the constructor and new tabs -----

// difference: rundown-tabs/tab-made-new-rundown-has-no
#[test]
fn it_starts_with_one_active_rundown_named_new_rundown() {
    let mut w = Workspace::<BasicCommand>::new(
        Box::new(TextCodec),
        Box::new(MemoryClipboard::new()),
        TriggerBanks::new(),
    );
    let tab = first(&w);
    assert_eq!(w.total_tab_count(), 1);
    assert_eq!(w.tab(tab).unwrap().text(), "New Rundown");
    assert_eq!(w.tab(tab).unwrap().tooltip(), "New Rundown");
    assert!(w.tab(tab).unwrap().is_active());
    assert_eq!(w.active_tab(), Some(tab));
    assert_eq!(w.undo_tab(), Some(tab));
    assert!(!w.is_split());
    // What setActive(true) announces for an empty rundown.
    // The currentChanged handler deactivates every tab of the pane first,
    // the new one included, and an empty rundown announces itself even
    // then; what setActive(true) announces follows.
    assert_eq!(
        fired(&w.take_out()),
        [
            "emptyRundown",
            "saveAsPresetMenu",
            "allowRemoteTriggering",
            "repositoryRundown",
            "activeRundownChanged",
            "emptyRundown",
            "saveAsPresetMenu"
        ]
    );
    let menu = w.menu();
    assert!(menu.new_rundown_enabled && menu.save_enabled && menu.reload_rundown_enabled);
    assert!(!menu.insert_repository_changes_enabled);
    assert!(menu.split_visible && !menu.close_split_visible);
}

// difference: rundown-tabs/tab-made-new-rundown-has-no
// difference: rundown-tabs/activating-deactivating-tab-both-announce-current
#[test]
fn new_rundown_adds_a_tab_and_makes_it_the_active_one() {
    let (mut w, _) = workspace();
    let old = first(&w);
    w.create_new_rundown();
    let tabs = w.pane_tabs(Primary).to_vec();
    assert_eq!(tabs.len(), 2);
    let new = tabs[1];
    assert_eq!(w.current_tab(Primary), Some(new));
    assert!(!w.tab(old).unwrap().is_active());
    assert!(w.tab(new).unwrap().is_active());
    assert_eq!(w.active_tabs(), [new]);
    assert_eq!(w.undo_tab(), Some(new));
    assert_eq!(w.tab(new).unwrap().text(), "New Rundown");
    // newRundown sets no tooltip; only the constructor and the split do.
    assert_eq!(w.tab(new).unwrap().tooltip(), "");
    let out = w.take_out();
    assert_eq!(fired(&out)[0], "newRundown");
    // The old tab is deactivated first (an empty rundown announces itself
    // even then), the new one activated after.
    assert_eq!(
        fired(&out)[1..],
        [
            "emptyRundown",
            "saveAsPresetMenu",
            "emptyRundown",
            "saveAsPresetMenu",
            "allowRemoteTriggering",
            "repositoryRundown",
            "activeRundownChanged",
            "emptyRundown",
            "saveAsPresetMenu"
        ]
    );
}

// difference: rundown-tabs/closing-tab-re-enables-new-open
#[test]
fn the_tenth_rundown_disables_new_and_open_and_closing_one_enables_them() {
    let (mut w, _, _) = with_tabs(9);
    assert!(w.menu().new_rundown_enabled);
    w.create_new_rundown();
    assert_eq!(w.total_tab_count(), 10);
    let out = w.take_out();
    let names = fired(&out);
    assert_eq!(
        names[names.len() - 3..],
        [
            "newRundownMenu",
            "openRundownMenu",
            "openRundownFromUrlMenu"
        ]
    );
    let menu = w.menu();
    assert!(!menu.new_rundown_enabled);
    assert!(!menu.open_rundown_enabled);
    assert!(!menu.open_rundown_from_url_enabled);

    w.tab_close_requested(Primary, 3);
    let closing = w.pane_tabs(Primary)[3];
    assert_eq!(w.take_out(), [Out::CloseRequested { tab: closing }]);
    w.finish_close(closing);
    assert_eq!(w.total_tab_count(), 9);
    let menu = w.menu();
    assert!(menu.new_rundown_enabled && menu.open_rundown_enabled);
    assert!(menu.open_rundown_from_url_enabled);
}

// ----- opening -----

#[test]
fn open_rundown_without_a_path_asks_for_a_file() {
    let (mut w, _) = workspace();
    w.open_rundown_from_disk();
    let out = w.take_out();
    assert_eq!(fired(&out), ["openRundown"]);
    assert_eq!(out[1], Out::ChooseRundownFile);
    assert_eq!(w.total_tab_count(), 1);
}

// difference: rundown-tabs/tab-renamed-after-file-before-file
#[test]
fn open_rundown_makes_a_tab_named_after_the_file() {
    let (mut w, _) = workspace();
    w.open_rundown("/shows/Evening News.v2.xml");
    let tab = w.pane_tabs(Primary)[1];
    assert_eq!(w.current_tab(Primary), Some(tab));
    let entry = w.tab(tab).unwrap();
    // QFileInfo::baseName: up to the first dot.
    assert_eq!(entry.text(), "Evening News");
    assert_eq!(entry.tooltip(), "/shows/Evening News.v2.xml");
    // activeRundown is the file layer's to set once the file has opened.
    assert_eq!(entry.active_rundown(), "New Rundown");
    let out = w.take_out();
    assert_eq!(
        out.last(),
        Some(&Out::OpenFile {
            tab,
            path: "/shows/Evening News.v2.xml".into(),
            reload: false
        })
    );
    // The tab is activated under its default name, then renamed.
    let paths: Vec<String> = events(&out)
        .into_iter()
        .filter_map(|e| match e {
            Event::ActiveRundownChanged(e) => Some(e.path),
            _ => None,
        })
        .collect();
    assert_eq!(paths, ["New Rundown", "/shows/Evening News.v2.xml"]);
}

// difference: rundown-tabs/rundown-downloaded-from-repository-not-pasted
#[test]
fn a_rundown_from_a_url_is_named_after_its_last_segment() {
    let (mut w, _) = workspace();
    w.open_rundown_from_repo();
    let out = w.take_out();
    assert_eq!(fired(&out), ["openRundownFromUrl"]);
    assert_eq!(out[1], Out::ShowOpenFromUrlDialog);

    // Accepted with no row selected: nothing opens.
    w.open_from_url_accepted("");
    assert!(w.take_out().is_empty());

    let url = "http://newsroom.example/profile/evening.xml";
    w.open_from_url_accepted(url);
    let tab = w.pane_tabs(Primary)[1];
    let entry = w.tab(tab).unwrap();
    assert_eq!(entry.text(), "evening.xml");
    assert_eq!(entry.tooltip(), url);
    assert_eq!(entry.active_rundown(), url);
    assert!(!w.menu().reload_rundown_enabled);
    let out = w.take_out();
    assert_eq!(
        out.last(),
        Some(&Out::OpenUrl {
            tab,
            url: url.into()
        })
    );
    let names = fired(&out);
    assert_eq!(names[names.len() - 2..], ["statusbar", "reloadRundownMenu"]);

    w.finish_open_from_url(tab, "items\nremote=true\nMOVIE a\nMOVIE b\n");
    let entry = w.tab(tab).unwrap();
    assert!(entry.is_repository_rundown());
    assert_eq!(labels(&w, tab), ["a", "b"]);
    assert_eq!(label(&w, tab, entry.rundown.current()), "a");
    // The paste is not a repository paste, so nothing is locked yet.
    assert!(!entry.rundown.is_locked());
    assert!(entry.rundown.allow_remote_triggering());
    assert!(entry.remote_triggering_icon());
    assert!(w.menu().reload_rundown_enabled);
    let out = w.take_out();
    assert_eq!(
        fired(&out),
        [
            "allowRemoteTriggering",
            "repositoryRundown",
            "saveMenu",
            "saveAsMenu",
            "reloadRundownMenu",
            "statusbar"
        ]
    );
    assert!(out.contains(&Out::FocusTree { tab }));
    assert!(out.contains(&Out::OpenedFromUrl {
        tab,
        data: "items\nremote=true\nMOVIE a\nMOVIE b\n".into()
    }));

    // Becoming active again announces a repository rundown, and that locks it.
    w.create_new_rundown();
    w.select_tab_index(Primary, 1);
    let entry = w.tab(tab).unwrap();
    assert!(entry.rundown.is_locked());
    assert_eq!(entry.text(), format!("{LOCK_PREFIX}evening.xml"));
    let menu = w.menu();
    assert!(!menu.save_enabled && !menu.save_as_enabled);
    assert!(!menu.allow_remote_triggering_enabled);
    assert!(menu.insert_repository_changes_enabled && menu.lock_rundown_checked);
}

// difference: rundown-tabs/openrundownfromurlevent-carries-path-opens-nothing-slot
#[test]
fn an_open_from_url_event_that_carries_a_path_opens_nothing() {
    let (mut w, _) = workspace();
    w.handle_event(&OpenRundownFromUrlEvent::new("http://x/y/z").into());
    assert!(w.take_out().is_empty());
    assert_eq!(w.total_tab_count(), 1);
}

#[test]
fn a_download_for_a_tab_that_was_closed_is_dropped() {
    let (mut w, _) = workspace();
    w.open_from_url_accepted("http://x/p/r");
    let tab = w.pane_tabs(Primary)[1];
    w.finish_close(tab);
    w.take_out();
    w.finish_open_from_url(tab, "items\nMOVIE a\n");
    assert!(w.take_out().is_empty());
}

// ----- reload, save, marks -----

#[test]
fn reload_reopens_what_the_tab_was_opened_from() {
    let (mut w, _) = workspace();
    let tab = first(&w);
    // Never saved: only the status line comes and goes.
    w.reload_current_rundown();
    assert_eq!(
        fired(&w.take_out()),
        ["reloadRundown", "statusbar", "statusbar"]
    );

    fill(&mut w, tab, &["a", "b"]);
    w.tab_mut(tab).unwrap().set_active_rundown("/shows/a.xml");
    w.reload_current_rundown();
    assert!(w.tab(tab).unwrap().is_empty());
    let out = w.take_out();
    assert!(out.contains(&Out::OpenFile {
        tab,
        path: "/shows/a.xml".into(),
        reload: true
    }));
    let messages: Vec<String> = events(&out)
        .into_iter()
        .filter_map(|e| match e {
            Event::Statusbar(e) => Some(e.message),
            _ => None,
        })
        .collect();
    assert_eq!(messages, ["Reloading rundown...", ""]);

    w.tab_mut(tab).unwrap().set_active_rundown("http://x/p/r");
    w.tab_mut(tab).unwrap().set_repository_rundown(true);
    w.reload_current_rundown();
    assert!(w.take_out().contains(&Out::OpenUrl {
        tab,
        url: "http://x/p/r".into()
    }));
}

#[test]
fn save_goes_to_the_focused_panes_current_tab() {
    let (mut w, _, tabs) = with_tabs(2);
    w.save_rundown_to_disk(true);
    let out = w.take_out();
    assert_eq!(fired(&out), ["saveRundown"]);
    assert_eq!(
        out[1],
        Out::Save {
            tab: tabs[1],
            save_as: true
        }
    );
}

#[test]
fn marks_reach_the_focused_panes_current_rundown() {
    let (mut w, _, tabs) = with_tabs(2);
    let rows = fill(&mut w, tabs[1], &["a", "b"]);
    w.mark_item_as_used(true);
    let used = |w: &W, i: usize| w.tab(tabs[1]).unwrap().rundown.tree().node(rows[i]).used;
    assert!(used(&w, 0) && !used(&w, 1));
    w.mark_all_items_as_used(true);
    assert!(used(&w, 0) && used(&w, 1));
    w.mark_item_as_used(false);
    assert!(!used(&w, 0) && used(&w, 1));
    w.mark_all_items_as_used(false);
    assert!(!used(&w, 0) && !used(&w, 1));
}

// ----- lock, remote triggering, compact view -----

#[test]
fn locking_puts_a_padlock_in_the_tab_text() {
    let (mut w, _) = workspace();
    let tab = first(&w);
    w.toggle_lock_rundown(true);
    assert!(w.tab(tab).unwrap().rundown.is_locked());
    assert_eq!(w.tab(tab).unwrap().text(), "\u{1F512} New Rundown");
    // Locking twice does not stack the prefix.
    w.handle_event(&LockRundownEvent::new(true).into());
    assert_eq!(w.tab(tab).unwrap().text(), "\u{1F512} New Rundown");
    assert!(w.menu().lock_rundown_checked);
    // A rename keeps it.
    w.tab_mut(tab).unwrap().set_active_rundown("/x/show.xml");
    w.handle_event(&caspar_core::events::ActiveRundownChangedEvent::new("/x/show.xml").into());
    assert_eq!(w.tab(tab).unwrap().text(), "\u{1F512} show");
    w.fire_lock_rundown(false);
    assert!(!w.tab(tab).unwrap().rundown.is_locked());
    assert_eq!(w.tab(tab).unwrap().text(), "show");
    assert!(!w.menu().lock_rundown_checked);
}

#[test]
fn a_repository_rundown_is_locked_unless_the_operator_chose_otherwise() {
    let (mut w, _) = workspace();
    let tab = first(&w);
    w.handle_event(&RepositoryRundownEvent::new(true).into());
    assert!(w.tab(tab).unwrap().rundown.is_locked());
    // The automatic lock does not count as the operator's choice.
    w.toggle_lock_rundown(false);
    assert!(!w.tab(tab).unwrap().rundown.is_locked());
    w.handle_event(&RepositoryRundownEvent::new(true).into());
    assert!(!w.tab(tab).unwrap().rundown.is_locked());
    assert!(w.menu().insert_repository_changes_enabled);
    w.handle_event(&RepositoryRundownEvent::new(false).into());
    assert!(w.menu().save_enabled && !w.menu().insert_repository_changes_enabled);
}

#[test]
fn remote_triggering_is_per_rundown_and_shows_on_its_tab() {
    let (mut w, _, tabs) = with_tabs(2);
    w.toggle_allow_remote_triggering(true);
    assert!(w.tab(tabs[1]).unwrap().rundown.allow_remote_triggering());
    assert!(w.tab(tabs[1]).unwrap().remote_triggering_icon());
    assert!(!w.tab(tabs[0]).unwrap().rundown.allow_remote_triggering());
    assert!(w.menu().allow_remote_triggering_checked);

    // The check mark follows the tab.
    w.select_tab_index(Primary, 0);
    assert!(!w.menu().allow_remote_triggering_checked);
    assert!(!w.tab(tabs[0]).unwrap().remote_triggering_icon());
    w.select_tab_index(Primary, 1);
    assert!(w.menu().allow_remote_triggering_checked);
    assert!(w.tab(tabs[1]).unwrap().remote_triggering_icon());
}

// difference: rundown-tabs/allowremotetriggeringevent-compact-view-toggle-act-whichever
#[test]
fn compact_view_toggles_the_active_rundown_once_it_has_rows() {
    let (mut w, _) = workspace();
    let tab = first(&w);
    w.toggle_compact_view(true);
    // An empty rundown is left as it is; the check mark still moves.
    assert!(!w.tab(tab).unwrap().compact_view());
    assert!(w.menu().compact_view_checked);
    fill(&mut w, tab, &["a"]);
    w.toggle_compact_view(true);
    assert!(w.tab(tab).unwrap().compact_view());
    // It is a toggle, whatever the event says.
    w.toggle_compact_view(true);
    assert!(!w.tab(tab).unwrap().compact_view());
}

// ----- closing -----

#[test]
fn the_last_rundown_cannot_be_closed() {
    let (mut w, _) = workspace();
    w.tab_close_requested(Primary, 0);
    assert!(w.take_out().is_empty());
    w.close_current_rundown();
    assert_eq!(fired(&w.take_out()), ["closeRundown"]);
    assert_eq!(w.total_tab_count(), 1);
}

#[test]
fn two_close_requests_answered_in_turn_leave_the_last_tab() {
    let (mut w, _, tabs) = with_tabs(2);
    w.tab_close_requested(Primary, 0);
    w.tab_close_requested(Primary, 1);
    let asked: Vec<_> = w
        .take_out()
        .into_iter()
        .filter(|out| matches!(out, Out::CloseRequested { .. }))
        .collect();
    assert_eq!(asked.len(), 2, "both asked while two tabs were open");
    w.finish_close(tabs[0]);
    w.finish_close(tabs[1]);
    assert_eq!(w.pane_tabs(Primary), [tabs[1]]);
    assert!(w.tab(tabs[1]).is_some());
}

#[test]
fn closing_the_current_tab_activates_the_one_to_its_right() {
    let (mut w, _, tabs) = with_tabs(3);
    w.select_tab_index(Primary, 1);
    w.take_out();
    w.close_current_rundown();
    let out = w.take_out();
    assert_eq!(out[1], Out::CloseRequested { tab: tabs[1] });
    // Nothing happens until the unsaved-changes question is settled.
    assert_eq!(w.total_tab_count(), 3);
    w.finish_close(tabs[1]);
    assert_eq!(w.pane_tabs(Primary), [tabs[0], tabs[2]]);
    assert_eq!(w.active_tabs(), [tabs[2]]);
    assert_eq!(w.undo_tab(), Some(tabs[2]));
    assert!(w.take_out().contains(&Out::Closed { tab: tabs[1] }));
    assert!(w.tab(tabs[1]).is_none());
}

#[test]
fn delete_rundown_names_a_tab_of_the_focused_pane() {
    let (mut w, _, tabs) = with_tabs(3);
    w.handle_event(&DeleteRundownEvent::new(0).into());
    assert_eq!(w.take_out(), [Out::CloseRequested { tab: tabs[0] }]);
    w.finish_close(tabs[0]);
    // A tab before the current one: the same rundown stays active.
    assert_eq!(w.active_tabs(), [tabs[2]]);
    w.handle_event(&DeleteRundownEvent::new(7).into());
    assert!(fired(&w.take_out()).iter().all(|n| *n != "closeRundown"));
    assert_eq!(w.total_tab_count(), 2);
}

#[test]
fn closing_a_tab_frees_its_trigger_banks() {
    let banks = TriggerBanks::new();
    let mut w = Workspace::<BasicCommand>::new(
        Box::new(TextCodec),
        Box::new(MemoryClipboard::new()),
        banks.clone(),
    );
    w.create_new_rundown();
    let tab = w.pane_tabs(Primary)[1];
    let rows = fill(&mut w, tab, &["a"]);
    let rundown = w.tab(tab).unwrap().rundown.id();
    banks.assign(3, (rundown, rows[0]));
    w.take_out();
    w.finish_close(tab);
    assert!(banks.holder(3).is_none());
    assert!(w.take_out().contains(&Out::Rundown {
        tab,
        effect: Effect::BankAssignmentChanged {
            bank: 3,
            assigned: false
        }
    }));
}

// ----- split view -----

// difference: rundown-tabs/tab-made-new-rundown-has-no
// difference: rundown-tabs/split-s-new-rundown-takes-undo
#[test]
fn splitting_one_rundown_opens_a_new_one_beside_it() {
    let (mut w, _) = workspace();
    let old = first(&w);
    w.split_horizontal();
    assert_eq!(w.split(), Some(Orientation::Horizontal));
    let new = w.pane_tabs(Secondary)[0];
    assert_eq!(w.tab(new).unwrap().tooltip(), "New Rundown");
    assert_eq!(w.focused_pane(), Primary);
    assert_eq!(w.active_tabs(), [old]);
    let menu = w.menu();
    assert!(!menu.split_visible && menu.close_split_visible);
    // The new rundown's undo stack was made the active one, as in the
    // original, until the focus next settles.
    assert_eq!(w.undo_tab(), Some(new));
}

#[test]
fn splitting_several_rundowns_moves_the_one_right_of_the_current_across() {
    let (mut w, _, tabs) = with_tabs(3);
    w.select_tab_index(Primary, 0);
    w.split_vertical();
    assert_eq!(w.pane_tabs(Primary), [tabs[0], tabs[2]]);
    assert_eq!(w.pane_tabs(Secondary), [tabs[1]]);
    assert_eq!(w.split(), Some(Orientation::Vertical));
    assert_eq!(w.active_tabs(), [tabs[0]]);

    // With the last tab current, it is the last tab that moves.
    let (mut w, _, tabs) = with_tabs(3);
    w.split_horizontal();
    assert_eq!(w.pane_tabs(Primary), [tabs[0], tabs[1]]);
    assert_eq!(w.pane_tabs(Secondary), [tabs[2]]);
    assert_eq!(w.active_tabs(), [tabs[1]]);
}

#[test]
fn the_same_split_again_closes_it_and_the_other_turns_it() {
    let (mut w, _, tabs) = with_tabs(2);
    w.split_horizontal();
    w.split_vertical();
    assert_eq!(w.split(), Some(Orientation::Vertical));
    assert_eq!(w.pane_tabs(Secondary), [tabs[1]]);
    w.split_vertical();
    assert_eq!(w.split(), None);
    assert_eq!(w.pane_tabs(Primary), [tabs[0], tabs[1]]);
    assert!(w.pane_tabs(Secondary).is_empty());
}

// difference: rundown-tabs/closing-split-leaves-one-rundown-active
#[test]
fn closing_the_split_leaves_exactly_one_rundown_active() {
    let (mut w, _, tabs) = with_tabs(3);
    w.select_tab_index(Primary, 0);
    w.split_horizontal();
    // The operator works in the secondary pane, then closes its last tab.
    w.set_focused_pane(Secondary);
    assert_eq!(w.active_tabs(), [tabs[1]]);
    w.tab_close_requested(Secondary, 0);
    assert!(!w.is_split());
    assert_eq!(w.focused_pane(), Primary);
    assert_eq!(w.pane_tabs(Primary), [tabs[0], tabs[2], tabs[1]]);
    assert_eq!(w.current_tab(Primary), Some(tabs[0]));
    assert_eq!(w.active_tabs(), [tabs[0]]);
}

#[test]
fn the_last_tab_of_the_primary_pane_closes_the_split_too() {
    let (mut w, _) = workspace();
    w.split_horizontal();
    w.tab_close_requested(Primary, 0);
    assert!(!w.is_split());
    assert_eq!(w.total_tab_count(), 2);
    // And Close Rundown in a pane with one tab.
    w.split_horizontal();
    assert_eq!(w.pane_tabs(Secondary).len(), 1);
    w.set_focused_pane(Secondary);
    w.close_current_rundown();
    assert!(!w.is_split());
    assert_eq!(w.total_tab_count(), 2);
}

/// Deep review of #148, finding 4: however a pane's last tab gets closed
/// (here the host closes it directly, as an answered close prompt does),
/// the split goes and no pane is left empty with nothing active.
#[test]
fn closing_a_panes_last_tab_directly_closes_the_split() {
    for focused in [Secondary, Primary] {
        let (mut w, _, tabs) = with_tabs(2);
        w.split_horizontal();
        assert_eq!(w.pane_tabs(Secondary), [tabs[1]]);
        w.set_focused_pane(focused);
        let closing = w.current_tab(focused).unwrap();
        w.finish_close(closing);
        assert!(!w.is_split(), "{focused:?}");
        assert_eq!(w.focused_pane(), Primary);
        let left: Vec<TabId> = tabs.iter().copied().filter(|&t| t != closing).collect();
        assert_eq!(w.pane_tabs(Primary), left);
        assert_eq!(w.active_tab(), Some(left[0]));
        assert_eq!(w.active_tabs(), [left[0]]);
    }
}

#[test]
fn a_tab_moved_to_the_other_pane_becomes_current_there() {
    let (mut w, _, tabs) = with_tabs(3);
    w.select_tab_index(Primary, 0);
    w.split_horizontal();
    // primary [0, 2], secondary [1]
    w.move_tab_to_other_pane(Primary, 0);
    assert_eq!(w.pane_tabs(Primary), [tabs[2]]);
    assert_eq!(w.pane_tabs(Secondary), [tabs[1], tabs[0]]);
    assert_eq!(w.current_tab(Secondary), Some(tabs[0]));
    // The focus stayed on the primary pane, whose remaining tab is active.
    assert_eq!(w.active_tabs(), [tabs[2]]);

    // Moving the last tab out of a pane closes the split.
    w.move_tab_to_other_pane(Primary, 0);
    assert!(!w.is_split());
    assert_eq!(w.total_tab_count(), 3);
    assert_eq!(w.active_tabs().len(), 1);
}

#[test]
fn a_dropped_tab_takes_the_focus_with_it() {
    let (mut w, _, tabs) = with_tabs(3);
    w.select_tab_index(Primary, 0);
    w.split_horizontal();
    w.drop_tab_on_other_pane(Primary, 1);
    assert_eq!(w.pane_tabs(Secondary), [tabs[1], tabs[2]]);
    assert_eq!(w.focused_pane(), Secondary);
    assert_eq!(w.active_tabs(), [tabs[2]]);

    // Dropping a pane's last tab closes the split once the drag has ended.
    w.drop_tab_on_other_pane(Primary, 0);
    assert!(!w.is_split());
    assert_eq!(w.pane_tabs(Primary), [tabs[1], tabs[2], tabs[0]]);
    assert_eq!(w.active_tabs().len(), 1);

    // Without a split there is no other pane.
    w.drop_tab_on_other_pane(Primary, 0);
    assert_eq!(w.total_tab_count(), 3);
}

#[test]
fn the_focused_pane_has_the_active_rundown() {
    let (mut w, _, tabs) = with_tabs(2);
    w.split_horizontal();
    w.toggle_lock_rundown(true);
    w.take_out();
    w.set_focused_pane(Secondary);
    assert_eq!(w.focused_pane(), Secondary);
    assert_eq!(w.active_tabs(), [tabs[1]]);
    assert_eq!(w.undo_tab(), Some(tabs[1]));
    assert!(!w.menu().lock_rundown_checked);
    assert!(w.take_out().contains(&Out::FocusTree { tab: tabs[1] }));
    // Again: nothing.
    w.set_focused_pane(Secondary);
    assert!(w.take_out().is_empty());
    w.set_focused_pane(Primary);
    assert!(w.menu().lock_rundown_checked);
}

#[test]
fn a_pane_that_is_not_there_cannot_take_the_focus() {
    let (mut w, _) = workspace();
    w.set_focused_pane(Secondary);
    assert_eq!(w.focused_pane(), Primary);
    w.move_tab_to_other_pane(Primary, 0);
    assert_eq!(w.total_tab_count(), 1);
}

#[test]
fn an_arrow_key_twice_switches_pane() {
    let (mut w, _, _) = with_tabs(2);
    // Not split: the keys are not looked at.
    assert!(!w.arrow_key_pressed(ArrowKey::Left, 0));
    assert!(!w.arrow_key_pressed(ArrowKey::Left, 10));
    w.split_horizontal();
    assert!(!w.arrow_key_pressed(ArrowKey::Right, 1000));
    assert!(w.arrow_key_pressed(ArrowKey::Right, 1399));
    assert_eq!(w.focused_pane(), Secondary);
    // Too slow, a different arrow, or another key in between: no switch.
    assert!(!w.arrow_key_pressed(ArrowKey::Left, 2000));
    assert!(!w.arrow_key_pressed(ArrowKey::Left, 2400));
    assert!(!w.arrow_key_pressed(ArrowKey::Right, 2500));
    w.other_key_pressed();
    assert!(!w.arrow_key_pressed(ArrowKey::Right, 2600));
    assert_eq!(w.focused_pane(), Secondary);
    assert!(w.arrow_key_pressed(ArrowKey::Right, 2700));
    assert_eq!(w.focused_pane(), Primary);
}

// ----- the tab bar -----

#[test]
fn tab_shortcuts() {
    let (mut w, _, tabs) = with_tabs(3);
    w.next_tab();
    assert_eq!(w.current_tab(Primary), Some(tabs[0]));
    w.previous_tab();
    assert_eq!(w.current_tab(Primary), Some(tabs[2]));
    w.previous_tab();
    assert_eq!(w.current_tab(Primary), Some(tabs[1]));
    assert_eq!(w.active_tabs(), [tabs[1]]);

    assert!(w.select_tab(3));
    assert_eq!(w.current_tab(Primary), Some(tabs[2]));
    w.select_tab(1);
    assert_eq!(w.current_tab(Primary), Some(tabs[0]));
    // Out of range, and 0 (Qt's index -1): nothing.
    w.select_tab(4);
    w.select_tab(0);
    assert_eq!(w.current_tab(Primary), Some(tabs[0]));

    // One tab: the cycle shortcuts do nothing.
    let (mut w, _) = workspace();
    w.next_tab();
    w.previous_tab();
    assert!(w.take_out().is_empty());
}

#[test]
fn moving_a_tab_along_its_bar_keeps_it_active() {
    let (mut w, _, tabs) = with_tabs(3);
    w.move_tab(Primary, 2, 0);
    assert_eq!(w.pane_tabs(Primary), [tabs[2], tabs[0], tabs[1]]);
    assert_eq!(w.current_index(Primary), Some(0));
    assert_eq!(w.active_tabs(), [tabs[2]]);
    assert!(w.take_out().is_empty());
    assert_eq!(w.locate(tabs[1]), Some((Primary, 2)));
    assert_eq!(w.tab_order(), [tabs[2], tabs[0], tabs[1]]);
}

#[test]
fn a_gpi_binding_reaches_every_rundown() {
    let (mut w, _, tabs) = with_tabs(2);
    w.split_horizontal();
    w.gpi_binding_changed(2, PlayoutType::Stop);
    for tab in tabs {
        assert_eq!(w.tab(tab).unwrap().gpi_binding(2), Some(PlayoutType::Stop));
        assert_eq!(w.tab(tab).unwrap().gpi_binding(1), None);
    }
}

// difference: rundown-tabs/activating-deactivating-tab-both-announce-current
#[test]
fn activating_a_rundown_with_rows_announces_its_current_row() {
    let (mut w, _, tabs) = with_tabs(2);
    let rows = fill(&mut w, tabs[0], &["a", "b"]);
    w.select_tab_index(Primary, 0);
    let out = w.take_out();
    assert!(out.contains(&Out::ItemSelected {
        tab: tabs[0],
        item: rows[0],
        active: true
    }));
    assert!(events(&out).contains(&caspar_core::events::SaveAsPresetMenuEvent::new(true).into()));
    // Leaving it clears its selection but keeps its current row.
    w.select_tab_index(Primary, 1);
    let rundown = &w.tab(tabs[0]).unwrap().rundown;
    assert_eq!(rundown.current(), Some(rows[0]));
    assert!(rundown.selected().is_empty());
    assert!(w.take_out().contains(&Out::ItemSelected {
        tab: tabs[0],
        item: rows[0],
        active: false
    }));
    w.select_tab_index(Primary, 0);
    assert_eq!(w.tab(tabs[0]).unwrap().rundown.selected(), [rows[0]]);
}

// ----- the clipboard -----

#[test]
fn copy_puts_the_selected_rows_on_the_clipboard_and_paste_reads_them_back() {
    let (mut w, clipboard, tabs) = with_tabs(2);
    let rows = fill(&mut w, tabs[1], &["a", "b", "c"]);
    w.tab_mut(tabs[1])
        .unwrap()
        .rundown
        .select(Some(rows[2]), &[rows[0], rows[2]]);
    assert!(w.copy_selected_items(tabs[1]));
    assert_eq!(clipboard.text(), "items\nMOVIE a\nMOVIE c\n");

    // Into another rundown, which is empty: at the end.
    assert!(w.paste_selected_items(tabs[0]));
    assert_eq!(labels(&w, tabs[0]), ["a", "c"]);
    // After the current row.
    assert!(w.paste_selected_items(tabs[1]));
    assert_eq!(labels(&w, tabs[1]), ["a", "b", "c", "a", "c"]);
    // Paste is one undo step.
    assert!(w.tab_mut(tabs[1]).unwrap().rundown.undo());
    assert_eq!(labels(&w, tabs[1]), ["a", "b", "c"]);
}

#[test]
fn text_that_is_not_rundown_data_is_not_pasted() {
    let (mut w, mut clipboard) = workspace();
    let tab = first(&w);
    clipboard.set_text("just some words");
    assert!(!w.paste_selected_items(tab));
    assert!(!w.paste_item_properties(tab, false));
    assert!(!w.paste_as_linked_clones(tab));
    assert!(w.tab(tab).unwrap().is_empty());
    assert_eq!(
        w.tab(tab).unwrap().last_parse_error(),
        "there is no <items> element, so this is not rundown data"
    );
    // Nothing is announced either.
    assert!(w.take_out().is_empty());
    clipboard.set_text("");
    assert!(!w.paste_as_linked_clones(tab));
}

// difference: rundown-tabs/allowremotetriggeringevent-compact-view-toggle-act-whichever
#[test]
fn a_paste_announces_the_documents_remote_triggering_and_that_it_is_no_repository() {
    let (mut w, _) = workspace();
    let tab = first(&w);
    assert_eq!(
        w.paste_xml(tab, "items\nremote=true\nMOVIE a\n", false, false),
        Ok(())
    );
    let out = w.take_out();
    assert_eq!(fired(&out), ["allowRemoteTriggering", "repositoryRundown"]);
    assert!(out.contains(&Out::Rundown {
        tab,
        effect: Effect::ItemsChanged
    }));
    assert!(w.tab(tab).unwrap().rundown.allow_remote_triggering());
    // A repository paste locks the rundown it lands in.
    assert_eq!(w.paste_xml(tab, "items\nMOVIE b\n", true, false), Ok(()));
    assert!(w.tab(tab).unwrap().rundown.is_locked());
}

// difference: rundown-tabs/damaged-row-inside-pasted-data
#[test]
fn a_damaged_row_costs_the_rest_of_the_paste_and_is_reported() {
    let (mut w, _) = workspace();
    let tab = first(&w);
    let result = w.paste_xml(tab, "items\nMOVIE a\n!bad\nMOVIE c\n", false, false);
    assert_eq!(
        result,
        Err("conversion of data to type \"int\" failed".to_string())
    );
    assert_eq!(labels(&w, tab), ["a"]);
    assert_eq!(
        w.tab(tab).unwrap().last_parse_error(),
        "conversion of data to type \"int\" failed"
    );
}

#[test]
fn rows_that_were_cut_keep_their_clone_links_for_one_paste() {
    let (mut w, clipboard) = workspace();
    let tab = first(&w);
    let rows = fill(&mut w, tab, &["a", "b"]);
    w.tab_mut(tab)
        .unwrap()
        .rundown
        .tree_mut()
        .command_mut(rows[0])
        .clone_group_id = "g1".into();
    w.cut_selected_items(tab);
    assert_eq!(labels(&w, tab), ["b"]);
    assert_eq!(clipboard.text(), "items\nMOVIE a clone=g1\n");

    let clone_ids = |w: &W| -> Vec<String> {
        let tree = w.tab(tab).unwrap().rundown.tree();
        tree.top_level()
            .iter()
            .map(|&id| tree.command(id).clone_group_id.clone())
            .collect()
    };
    assert!(w.paste_selected_items(tab));
    assert!(clone_ids(&w).contains(&"g1".to_string()));
    // The second paste of the same text is an independent copy.
    assert!(w.paste_selected_items(tab));
    assert_eq!(clone_ids(&w).iter().filter(|id| *id == "g1").count(), 1);
    assert_eq!(labels(&w, tab).len(), 3);
}

// difference: rundown-tabs/duplicate-leaves-clipboard-text-but-not
#[test]
fn duplicate_leaves_the_clipboard_text_alone() {
    let (mut w, mut clipboard) = workspace();
    let tab = first(&w);
    fill(&mut w, tab, &["a", "b"]);
    clipboard.set_text("the operator's own text");
    assert!(w.duplicate_selected_items(tab));
    assert_eq!(labels(&w, tab), ["a", "a", "b"]);
    assert_eq!(clipboard.text(), "the operator's own text");
}

#[test]
fn paste_item_properties_copies_settings_onto_rows_of_the_same_type() {
    let (mut w, _, tabs) = with_tabs(2);
    let source = fill(&mut w, tabs[0], &["a"]);
    w.tab_mut(tabs[0])
        .unwrap()
        .rundown
        .tree_mut()
        .command_mut(source[0])
        .note = "fade".into();
    w.select_tab_index(Primary, 0);
    // Copy Item Properties is a copy, made by the active rundown.
    w.copy_item_properties_menu();

    let target = fill(&mut w, tabs[1], &["x", "y"]);
    let still = append(&mut w, tabs[1], make::still("s", 0, false));
    w.tab_mut(tabs[1])
        .unwrap()
        .rundown
        .select(Some(target[1]), &[target[1], still]);
    w.select_tab_index(Primary, 1);
    w.paste_item_properties_menu(false);

    let tree = w.tab(tabs[1]).unwrap().rundown.tree();
    assert_eq!(tree.command(target[1]).note, "fade");
    // The row keeps its own label; unselected rows and other types are
    // left alone.
    assert_eq!(tree.item(target[1]).label, "y");
    assert_eq!(tree.command(target[0]).note, "");
    assert_eq!(tree.command(still).note, "");
}

#[test]
fn copy_item_properties_needs_a_current_row() {
    let (mut w, mut clipboard) = workspace();
    clipboard.set_text("before");
    w.copy_item_properties_menu();
    assert_eq!(clipboard.text(), "before");
}

// difference: rundown-tabs/paste-linked-clones-rewrites-clipboard-copy
#[test]
fn paste_as_linked_clones_links_back_to_the_rows_that_were_copied() {
    let (mut w, clipboard, tabs) = with_tabs(2);
    let rows = fill(&mut w, tabs[0], &["a", "b"]);
    let mut n = 0;
    w.tab_mut(tabs[0])
        .unwrap()
        .rundown
        .set_uuid_source(move || {
            n += 1;
            format!("uuid-{n}")
        });
    w.tab_mut(tabs[0])
        .unwrap()
        .rundown
        .select(Some(rows[0]), &[rows[0], rows[1]]);
    w.copy_selected_items(tabs[0]);

    // Pasted into the other rundown: the originals get ids, the copies the
    // same ones, and the clipboard is rewritten with them.
    assert!(w.paste_as_linked_clones(tabs[1]));
    let source = w.tab(tabs[0]).unwrap().rundown.tree();
    assert_eq!(source.command(rows[0]).clone_group_id, "uuid-1");
    assert_eq!(source.command(rows[1]).clone_group_id, "uuid-2");
    let target = w.tab(tabs[1]).unwrap().rundown.tree();
    let ids: Vec<&str> = target
        .top_level()
        .iter()
        .map(|&id| target.command(id).clone_group_id.as_str())
        .collect();
    assert_eq!(ids, ["uuid-1", "uuid-2"]);
    assert_eq!(
        clipboard.text(),
        "items\nMOVIE a clone=uuid-1\nMOVIE b clone=uuid-2\n"
    );

    // A row removed since the copy leaves its copy with what the text says.
    w.tab_mut(tabs[0])
        .unwrap()
        .rundown
        .set_current(Some(rows[0]));
    w.tab_mut(tabs[0]).unwrap().rundown.remove_selected_items();
    assert!(w.paste_as_linked_clones(tabs[1]));
    assert_eq!(labels(&w, tabs[1]).len(), 4);
}

#[test]
fn a_rundown_serialises_with_its_remote_triggering_switch() {
    let (mut w, _) = workspace();
    let tab = first(&w);
    fill(&mut w, tab, &["a"]);
    w.toggle_allow_remote_triggering(true);
    let entry = w.tab(tab).unwrap();
    assert!(!entry.is_empty());
    assert_eq!(
        String::from_utf8(entry.serialise(&TextCodec, "20:00:00")).unwrap(),
        "items\nremote=true\nhardout=20:00:00\nMOVIE a\n"
    );
    // What was written reads back.
    let text = String::from_utf8(entry.serialise(&TextCodec, "")).unwrap();
    assert_eq!(TextCodec.read(&text).unwrap().items.len(), 1);
}

// ----- presets -----

#[derive(Default)]
struct Presets(Vec<(String, String)>);

impl PresetStore for Presets {
    fn insert_preset(&mut self, name: &str, value: &str) {
        self.0.push((name.to_string(), value.to_string()));
    }
}

// difference: rundown-tabs/save-preset-replaces-what-operator-had
#[test]
fn save_as_preset_stores_the_selected_rows_under_a_name() {
    let (mut w, clipboard, tabs) = with_tabs(2);
    fill(&mut w, tabs[0], &["never"]);
    fill(&mut w, tabs[1], &["a", "b"]);
    // The event reaches the active rundown only.
    w.handle_event(&SaveAsPresetEvent::new().into());
    assert_eq!(w.take_out(), [Out::ShowPresetDialog { tab: tabs[1] }]);
    assert_eq!(clipboard.text(), "items\nMOVIE a\n");

    let mut store = Presets::default();
    w.finish_save_as_preset("Opener", &mut store);
    assert_eq!(
        store.0,
        [("Opener".to_string(), "items\nMOVIE a\n".to_string())]
    );
    assert_eq!(fired(&w.take_out()), ["presetChanged"]);
}

#[test]
fn a_preset_is_pasted_after_the_current_row_without_touching_the_clipboard() {
    let (mut w, mut clipboard, tabs) = with_tabs(2);
    fill(&mut w, tabs[0], &["never"]);
    fill(&mut w, tabs[1], &["a", "b"]);
    clipboard.set_text("the operator's own text");
    w.handle_event(&AddPresetItemEvent::new("items\nMOVIE p\nMOVIE q clone=g\n").into());
    assert_eq!(labels(&w, tabs[1]), ["a", "p", "q", "b"]);
    assert_eq!(labels(&w, tabs[0]), ["never"]);
    assert_eq!(clipboard.text(), "the operator's own text");
    // The selection steps one row down, and the rows are independent copies.
    let rundown = &w.tab(tabs[1]).unwrap().rundown;
    assert_eq!(label(&w, tabs[1], rundown.current()), "p");
    assert!(rundown.tree().top_level().iter().all(|&id| rundown
        .tree()
        .command(id)
        .clone_group_id
        .is_empty()));

    // A drop names its rundown, active or not.
    w.insert_preset_item(tabs[0], "items\nMOVIE d\n");
    assert_eq!(labels(&w, tabs[0]), ["never", "d"]);
}

#[test]
fn presets_are_kept_in_the_database() {
    let dir = tempfile::tempdir().unwrap();
    let mut database = caspar_db::Database::open(dir.path().join("Database.s3db")).unwrap();
    database.initialize().unwrap();
    let (mut w, _) = workspace();
    let tab = first(&w);
    fill(&mut w, tab, &["a"]);
    w.save_as_preset(tab);
    w.finish_save_as_preset("Opener", &mut database);
    let preset = database.get_preset("Opener");
    assert_eq!(preset.value, "items\nMOVIE a\n");
    assert!(database.get_presets().iter().any(|p| p.name == "Opener"));
}

// ----- gateways across tabs -----

#[test]
fn a_command_gateway_reaches_its_exit_in_another_tab() {
    let (mut w, _, tabs) = with_tabs(3);
    let gate = append(&mut w, tabs[0], entrance(types::COMMANDGATEWAY, "1", ""));
    append(&mut w, tabs[1], make::movie("unrelated"));
    append(&mut w, tabs[2], exit(types::COMMANDGATEWAY, "1", "Exit A"));
    let target = append(&mut w, tabs[2], make::movie("target"));
    w.select_tab_index(Primary, 0);
    w.take_out();

    let host = TestHost;
    w.tab_mut(tabs[0]).unwrap().rundown.execute_command(
        &host,
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(gate),
        false,
    );
    w.pump(&host);

    assert_eq!(w.current_tab(Primary), Some(tabs[2]));
    assert_eq!(w.active_tabs(), [tabs[2]]);
    assert_eq!(w.tab(tabs[2]).unwrap().rundown.current(), Some(target));
    assert!(w.take_out().contains(&Out::Rundown {
        tab: tabs[2],
        effect: Effect::Execute {
            item: target,
            playout: PlayoutType::Play
        }
    }));
}

#[test]
fn an_exit_in_the_other_pane_takes_the_focus() {
    let (mut w, _, tabs) = with_tabs(2);
    w.split_horizontal();
    let gate = append(&mut w, tabs[0], entrance(types::COMMANDGATEWAY, "7", ""));
    append(&mut w, tabs[1], exit(types::COMMANDGATEWAY, "7", "Exit A"));
    let target = append(&mut w, tabs[1], make::movie("target"));
    let host = TestHost;
    w.tab_mut(tabs[0]).unwrap().rundown.execute_command(
        &host,
        PlayoutType::Stop,
        ActionSource::KeyPress,
        Some(gate),
        false,
    );
    w.pump(&host);
    assert_eq!(w.focused_pane(), Secondary);
    assert_eq!(w.active_tabs(), [tabs[1]]);
    assert_eq!(w.tab(tabs[1]).unwrap().rundown.current(), Some(target));
}

#[test]
fn an_autoplay_chain_carries_on_after_the_exit_in_another_tab() {
    let (mut w, _, tabs) = with_tabs(2);
    let mut group = make::group("G");
    group.command.auto_play = true;
    let g = append(&mut w, tabs[0], group);
    let (x, _gate) = {
        let tree = w.tab_mut(tabs[0]).unwrap().rundown.tree_mut();
        let x = tree.append(Some(g), make::auto_movie("x"));
        let gate = tree.append(Some(g), entrance(types::AUTOPLAYGATEWAY, "1", "Exit B"));
        (x, gate)
    };
    append(&mut w, tabs[1], exit(types::AUTOPLAYGATEWAY, "1", "Exit A"));
    append(&mut w, tabs[1], make::auto_movie("wrong"));
    append(&mut w, tabs[1], exit(types::AUTOPLAYGATEWAY, "1", "Exit B"));
    let y = append(&mut w, tabs[1], make::auto_movie("y"));
    w.select_tab_index(Primary, 0);

    let host = TestHost;
    let rundown = &mut w.tab_mut(tabs[0]).unwrap().rundown;
    rundown.execute_command(
        &host,
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(g),
        false,
    );
    rundown.auto_play_item(&host, x);
    w.take_out();
    w.pump(&host);

    assert_eq!(w.current_tab(Primary), Some(tabs[1]));
    assert_eq!(w.active_tabs(), [tabs[1]]);
    // The row after "Exit B" is started, not the one after "Exit A".
    let started: Vec<_> = w
        .take_out()
        .into_iter()
        .filter_map(|out| match out {
            Out::Rundown {
                tab,
                effect: Effect::Execute { item, .. },
            } if tab == tabs[1] => Some(item),
            _ => None,
        })
        .collect();
    assert_eq!(started, [y]);
}

#[test]
fn a_focus_gateway_jumps_to_its_partner_in_another_tab() {
    let (mut w, _, tabs) = with_tabs(2);
    let gate = append(&mut w, tabs[0], entrance(types::FOCUSGATEWAY, "1", ""));
    append(&mut w, tabs[1], make::movie("z"));
    let partner = append(&mut w, tabs[1], exit(types::FOCUSGATEWAY, "1", "Exit A"));
    w.select_tab_index(Primary, 0);
    let host = TestHost;
    w.tab_mut(tabs[0]).unwrap().rundown.execute_command(
        &host,
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(gate),
        false,
    );
    w.take_out();
    w.pump(&host);
    assert_eq!(w.current_tab(Primary), Some(tabs[1]));
    assert_eq!(w.tab(tabs[1]).unwrap().rundown.current(), Some(partner));
    assert!(w.take_out().contains(&Out::Rundown {
        tab: tabs[1],
        effect: Effect::ScrollTo {
            item: partner,
            hint: caspar_rundown::ScrollHint::EnsureVisible
        }
    }));

    // And back from the exit to the entrance.
    w.tab_mut(tabs[1]).unwrap().rundown.execute_command(
        &host,
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(partner),
        false,
    );
    w.pump(&host);
    assert_eq!(w.current_tab(Primary), Some(tabs[0]));
    assert_eq!(w.tab(tabs[0]).unwrap().rundown.current(), Some(gate));
}

#[test]
fn a_gateway_with_no_partner_anywhere_changes_nothing() {
    let (mut w, _, tabs) = with_tabs(2);
    let gate = append(&mut w, tabs[1], entrance(types::COMMANDGATEWAY, "9", ""));
    let host = TestHost;
    w.tab_mut(tabs[1]).unwrap().rundown.execute_command(
        &host,
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(gate),
        false,
    );
    w.take_out();
    w.pump(&host);
    assert_eq!(w.current_tab(Primary), Some(tabs[1]));
    assert!(fired(&w.take_out()).is_empty());
}

#[test]
fn the_inspector_is_told_of_gateways_in_every_tab() {
    let (mut w, _, tabs) = with_tabs(2);
    w.split_horizontal();
    append(&mut w, tabs[1], entrance(types::FOCUSGATEWAY, "b", ""));
    append(&mut w, tabs[0], entrance(types::FOCUSGATEWAY, "a", ""));
    append(&mut w, tabs[0], entrance(types::COMMANDGATEWAY, "c", ""));
    append(&mut w, tabs[0], exit(types::FOCUSGATEWAY, "a", "Exit B"));
    append(&mut w, tabs[1], exit(types::FOCUSGATEWAY, "a", "Exit C"));
    append(&mut w, tabs[1], exit(types::FOCUSGATEWAY, "a", "Exit A"));
    // Primary pane first.
    assert_eq!(
        w.gateway_entrances(types::FOCUSGATEWAY),
        [
            ("a".to_string(), "a>".to_string()),
            ("b".to_string(), "b>".to_string())
        ]
    );
    // Each tab's labels sorted, the tabs in order.
    assert_eq!(w.gateway_exit_labels("a"), ["Exit B", "Exit A", "Exit C"]);
    assert!(w.gateway_exit_labels("zz").is_empty());
}

// ----- search -----

#[test]
fn find_in_all_rundowns() {
    let (mut w, _, tabs) = with_tabs(2);
    w.split_horizontal();
    fill(&mut w, tabs[0], &["Opener", "Weather"]);
    let g = append(&mut w, tabs[1], make::group("Sports"));
    let inner = w
        .tab_mut(tabs[1])
        .unwrap()
        .rundown
        .tree_mut()
        .append(Some(g), make::movie("weather map"));
    w.take_out();

    w.search_text_changed("WEATHER");
    assert_eq!(w.search_results().len(), 2);
    assert_eq!(w.search_count_label(), "1 of 2");
    assert_eq!(w.focused_pane(), Primary);
    let rundown = &w.tab(tabs[0]).unwrap().rundown;
    assert_eq!(label(&w, tabs[0], rundown.current()), "Weather");

    // The next match is inside a group in the other pane.
    w.search_next();
    assert_eq!(w.search_count_label(), "2 of 2");
    assert_eq!(w.focused_pane(), Secondary);
    assert_eq!(w.tab(tabs[1]).unwrap().rundown.current(), Some(inner));
    assert!(w.take_out().contains(&Out::Rundown {
        tab: tabs[1],
        effect: Effect::ScrollTo {
            item: inner,
            hint: caspar_rundown::ScrollHint::EnsureVisible
        }
    }));
    // It wraps both ways.
    w.search_next();
    assert_eq!(w.search_count_label(), "1 of 2");
    w.search_prev();
    assert_eq!(w.search_count_label(), "2 of 2");

    w.search_text_changed("nothing like it");
    assert_eq!(w.search_count_label(), "0 of 0");
    w.search_next();
    w.search_prev();
    assert_eq!(w.search_current(), None);

    w.search_text_changed("");
    assert_eq!(w.search_count_label(), "");
}

/// `setCurrentItem` with Ctrl or Shift held selects as Qt's selection
/// model does (the C++ steps are in caspar-ui/tests/golden/rundown_search.golden).
#[test]
fn landing_with_ctrl_or_shift_held_selects_as_qt_does() {
    use crate::SelectionCommand::{ClearAndSelect, SelectCurrent, Toggle};
    let (mut w, _, tabs) = with_tabs(1);
    let ids = fill(&mut w, tabs[0], &["One", "Two", "Three"]);
    let (one, three) = (ids[0], ids[2]);
    let selected = |w: &W| w.tab(tabs[0]).unwrap().rundown.selected().to_vec();
    let current = |w: &W| w.tab(tabs[0]).unwrap().rundown.current();

    w.reveal_with(Primary, tabs[0], one, ClearAndSelect);
    assert_eq!(selected(&w), [one]);
    // Ctrl: Three joins, then One flips off while it becomes current.
    w.reveal_with(Primary, tabs[0], three, Toggle);
    assert_eq!(selected(&w), [one, three]);
    w.reveal_with(Primary, tabs[0], one, Toggle);
    assert_eq!(selected(&w), [three]);
    assert_eq!(current(&w), Some(one));
    // Shift replaces that last flip: One is back, Three stays.
    w.reveal_with(Primary, tabs[0], three, SelectCurrent);
    assert_eq!(selected(&w), [one, three]);
    // After a plain landing Shift replaces it outright.
    w.reveal_with(Primary, tabs[0], one, ClearAndSelect);
    w.reveal_with(Primary, tabs[0], three, SelectCurrent);
    assert_eq!(selected(&w), [three]);
}

/// A Ctrl landing adds the match after the rows picked before it, in the
/// order they were picked (`selectedItems()`, which Copy follows).
#[test]
fn a_ctrl_landing_keeps_the_pick_order() {
    use crate::SelectionCommand::Toggle;
    let (mut w, _, tabs) = with_tabs(1);
    let ids = fill(&mut w, tabs[0], &["One", "Two", "Three"]);
    w.tab_mut(tabs[0])
        .unwrap()
        .rundown
        .select(Some(ids[0]), &[ids[2], ids[0]]);
    w.reveal_with(Primary, tabs[0], ids[1], Toggle);
    assert_eq!(
        w.tab(tabs[0]).unwrap().rundown.selected_in_pick_order(),
        [ids[2], ids[0], ids[1]]
    );
}

// difference: rundown-tabs/search-shift-after-other-selection
#[test]
fn shift_landing_after_a_selection_made_elsewhere_keeps_it() {
    use crate::SelectionCommand::SelectCurrent;
    let (mut w, _, tabs) = with_tabs(1);
    let ids = fill(&mut w, tabs[0], &["One", "Two", "Three"]);
    // A plain click (ClearAndSelect) is replaced, as in Qt.
    w.tab_mut(tabs[0])
        .unwrap()
        .rundown
        .select(Some(ids[0]), &[ids[0]]);
    w.reveal_with(Primary, tabs[0], ids[2], SelectCurrent);
    assert_eq!(w.tab(tabs[0]).unwrap().rundown.selected(), [ids[2]]);
    // Rows picked some other way are kept.
    w.tab_mut(tabs[0])
        .unwrap()
        .rundown
        .select(Some(ids[1]), &[ids[0], ids[1]]);
    w.reveal_with(Primary, tabs[0], ids[2], SelectCurrent);
    assert_eq!(w.tab(tabs[0]).unwrap().rundown.selected(), ids);
}

/// `scrollToItem` opens every collapsed group around the row it scrolls to.
#[test]
fn landing_inside_a_collapsed_group_opens_it() {
    let (mut w, _, tabs) = with_tabs(1);
    let g = append(&mut w, tabs[0], make::group("Outer"));
    let h = w
        .tab_mut(tabs[0])
        .unwrap()
        .rundown
        .tree_mut()
        .append(Some(g), make::group("Inner"));
    let row = w
        .tab_mut(tabs[0])
        .unwrap()
        .rundown
        .tree_mut()
        .append(Some(h), make::movie("Deep"));
    w.search_text_changed("deep");
    let tree = w.tab(tabs[0]).unwrap().rundown.tree();
    assert!(tree.node(g).expanded && tree.node(h).expanded);
    assert_eq!(w.tab(tabs[0]).unwrap().rundown.current(), Some(row));
}

#[test]
fn closing_the_split_searches_again_and_escape_clears() {
    let (mut w, _, tabs) = with_tabs(2);
    w.split_horizontal();
    fill(&mut w, tabs[1], &["Weather"]);
    w.search_text_changed("weather");
    assert_eq!(w.search_results()[0].pane, Secondary);
    w.close_split_view();
    assert_eq!(w.search_results()[0].pane, Primary);
    assert_eq!(w.current_tab(Primary), Some(tabs[1]));

    w.take_out();
    w.hide_search();
    assert_eq!(w.search_text(), "");
    assert!(w.search_results().is_empty());
    assert_eq!(w.take_out(), [Out::FocusTree { tab: tabs[1] }]);
}

// difference: rundown-tabs/search-matches-whose-row-has-gone
#[test]
fn a_match_whose_tab_has_gone_is_skipped() {
    let (mut w, _, tabs) = with_tabs(2);
    let rows = fill(&mut w, tabs[0], &["Weather"]);
    assert!(w.reveal(Primary, tabs[0], rows[0]));
    w.finish_close(tabs[0]);
    assert!(!w.reveal(Primary, tabs[0], rows[0]));
    assert!(!w.reveal(Secondary, tabs[1], rows[0]));
}

// difference: rundown-tabs/search-matches-whose-row-has-gone
#[test]
fn a_match_whose_row_has_gone_selects_nothing() {
    let (mut w, _, tabs) = with_tabs(2);
    let rows = fill(&mut w, tabs[0], &["Weather", "Sport"]);
    w.tab_mut(tabs[0])
        .unwrap()
        .rundown
        .tree_mut()
        .remove(rows[1]);
    w.take_out();
    // The tab is still there, so it comes to the front, but the row is not
    // selected or scrolled to.
    assert!(w.reveal(Primary, tabs[0], rows[1]));
    assert_eq!(w.current_tab(Primary), Some(tabs[0]));
    assert_eq!(w.tab(tabs[0]).unwrap().rundown.current(), Some(rows[0]));
    assert!(!w.take_out().iter().any(|out| matches!(
        out,
        Out::Rundown {
            effect: Effect::ScrollTo { .. },
            ..
        }
    )));
}

/// Collects the messages of every event logged while it is the default.
struct Messages(std::sync::Mutex<Vec<String>>);

impl tracing::Subscriber for Messages {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        struct Visit<'a>(&'a mut String);
        impl tracing::field::Visit for Visit<'_> {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                if field.name() == "message" {
                    *self.0 = format!("{value:?}");
                }
            }
        }
        let mut message = String::new();
        event.record(&mut Visit(&mut message));
        self.0.lock().unwrap().push(message);
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

// difference: rundown-tabs/tab-drag-log-lines
#[test]
fn a_tab_dropped_on_the_other_pane_logs_the_drag() {
    let (mut w, _, _) = with_tabs(3);
    w.select_tab_index(Primary, 0);
    w.split_horizontal();
    let messages = std::sync::Arc::new(Messages(Default::default()));
    tracing::subscriber::with_default(messages.clone(), || {
        w.drop_tab_on_other_pane(Primary, 0);
    });
    let logged = messages.0.lock().unwrap().clone();
    let drag: Vec<&String> = logged
        .iter()
        .filter(|m| m.starts_with("Tab drag"))
        .collect();
    assert_eq!(drag.len(), 2, "{logged:?}");
    assert!(drag[0].starts_with("Tab drag started from "), "{}", drag[0]);
    assert!(drag[0].ends_with(", tab 0"), "{}", drag[0]);
    assert_eq!(drag[1], "Tab drag ended: moved");
}

// difference: rundown-tabs/duplicate-leaves-clipboard-text-but-not
#[test]
fn paste_as_linked_clones_after_a_duplicate_links_to_the_duplicated_rows() {
    let (mut w, clipboard, tabs) = with_tabs(2);
    let rows = fill(&mut w, tabs[0], &["a", "b"]);
    w.tab_mut(tabs[0])
        .unwrap()
        .rundown
        .set_uuid_source(|| "uuid-1".to_string());
    w.tab_mut(tabs[0])
        .unwrap()
        .rundown
        .select(Some(rows[0]), &[rows[0]]);
    w.copy_selected_items(tabs[0]);
    w.tab_mut(tabs[0])
        .unwrap()
        .rundown
        .select(Some(rows[1]), &[rows[1]]);
    assert!(w.duplicate_selected_items(tabs[0]));
    let before = clipboard.text();
    assert!(w.paste_as_linked_clones(tabs[1]));
    let source = w.tab(tabs[0]).unwrap().rundown.tree();
    let target = w.tab(tabs[1]).unwrap().rundown.tree();
    let pasted: Vec<(String, String)> = target
        .top_level()
        .iter()
        .map(|&id| {
            (
                target.item(id).label.clone(),
                target.command(id).clone_group_id.clone(),
            )
        })
        .collect();
    // The text on the clipboard is still the copy of "a" ...
    assert_eq!(before, "items\nMOVIE a\n");
    assert_eq!(pasted, [("a".to_string(), "uuid-1".to_string())]);
    // ... but the link goes to the row that was duplicated.
    assert_eq!(source.command(rows[0]).clone_group_id, "");
    assert_eq!(source.command(rows[1]).clone_group_id, "uuid-1");
    assert_eq!(clipboard.text(), "items\nMOVIE a clone=uuid-1\n");
}
/// Two Command Gateways whose exits sit right before each other's entrance,
/// in two tabs, relay a command back and forth for ever (the original
/// recursed until the stack ran out). The chain is cut, and the cut is
/// logged as a warning so whoever built the loop can find it.
#[test]
fn command_gateways_leading_into_each_other_are_cut_with_a_warning() {
    let (mut w, _, tabs) = with_tabs(2);
    append(&mut w, tabs[0], exit(types::COMMANDGATEWAY, "2", "Exit A"));
    let gate = append(&mut w, tabs[0], entrance(types::COMMANDGATEWAY, "1", ""));
    append(&mut w, tabs[1], exit(types::COMMANDGATEWAY, "1", "Exit A"));
    append(&mut w, tabs[1], entrance(types::COMMANDGATEWAY, "2", ""));
    w.select_tab_index(Primary, 0);
    w.take_out();

    let host = TestHost;
    let messages = std::sync::Arc::new(Messages(Default::default()));
    tracing::subscriber::with_default(messages.clone(), || {
        w.tab_mut(tabs[0]).unwrap().rundown.execute_command(
            &host,
            PlayoutType::Play,
            ActionSource::KeyPress,
            Some(gate),
            false,
        );
        w.pump(&host);
    });
    let logged = messages.0.lock().unwrap().clone();
    let cut: Vec<&String> = logged.iter().filter(|m| m.contains("chain cut")).collect();
    assert_eq!(cut.len(), 1, "{logged:?}");
    assert!(
        cut[0].starts_with("Cross-tab gateways keep leading"),
        "{}",
        cut[0]
    );

    // Nothing is left over for the next pump to carry on with.
    let messages = std::sync::Arc::new(Messages(Default::default()));
    tracing::subscriber::with_default(messages.clone(), || w.pump(&host));
    let again = messages.0.lock().unwrap().clone();
    assert!(again.is_empty(), "{again:?}");
}
