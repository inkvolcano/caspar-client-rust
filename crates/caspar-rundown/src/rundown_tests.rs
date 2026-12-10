// The timing walk, repository changes, group summaries and OSC control.

use crate::basic::make;
use crate::item::types;
use crate::repository::RepositoryChangeKind;
use crate::testkit::*;
use crate::{Effect, ItemId, PlayoutType, RepositoryChange, RundownControl};

// ----- timing -----

/// a = 1 s, b = 2 s, c = 4 s, d = 8 s: every sum names its rows.
fn seconds(r: &R) -> impl Fn(ItemId) -> f64 + '_ {
    |id| match r.tree().item(id).label.as_str() {
        "a" => 1.0,
        "b" => 2.0,
        "c" => 4.0,
        "d" => 8.0,
        _ => 0.0,
    }
}

fn timed(r: &R) -> Vec<(String, f64)> {
    r.timing(&seconds(r))
        .items
        .iter()
        .map(|t| (label(r, Some(t.item)), t.seconds))
        .collect()
}

#[test]
fn the_total_is_every_row_in_play_order() {
    let r = build("a G[b c] d");
    let timing = r.timing(&seconds(&r));
    assert_eq!(
        timed(&r),
        [
            ("a".into(), 1.0),
            ("b".into(), 2.0),
            ("c".into(), 4.0),
            ("d".into(), 8.0)
        ]
    );
    assert_eq!(timing.total_seconds, 15.0);
    assert_eq!(timing.remaining_seconds, 15.0);
    assert_eq!(timing.group_lengths, [(id(&r, "G"), 6.0)]);
}

#[test]
fn what_is_left_counts_from_the_selected_row() {
    let mut r = build("a G[b c] d");
    for (current, left) in [("a", 15.0), ("c", 12.0), ("G", 14.0), ("d", 8.0)] {
        pick(&mut r, current);
        assert_eq!(r.timing(&seconds(&r)).remaining_seconds, left, "{current}");
    }
}

#[test]
fn disabled_rows_and_groups_count_nothing() {
    let mut r = build("a G[b H[c]] d");
    cmd(&mut r, "b").disabled = true;
    let timing = r.timing(&seconds(&r));
    assert_eq!(timing.total_seconds, 13.0);
    // Inner groups first.
    assert_eq!(
        timing.group_lengths,
        [(id(&r, "H"), 4.0), (id(&r, "G"), 4.0)]
    );

    cmd(&mut r, "G").disabled = true;
    let timing = r.timing(&seconds(&r));
    assert_eq!(timing.total_seconds, 9.0);
    assert!(timing.group_lengths.is_empty());
}

#[test]
fn a_group_with_a_duration_counts_as_that_and_not_its_rows() {
    let mut r = build("a G[b c] d");
    cmd(&mut r, "G").duration = 10_000;
    let timing = r.timing(&seconds(&r));
    assert_eq!(
        timed(&r),
        [("a".into(), 1.0), ("G".into(), 10.0), ("d".into(), 8.0)]
    );
    assert_eq!(timing.total_seconds, 19.0);
    // The group's own row still shows the sum of what is in it.
    assert_eq!(timing.group_lengths, [(id(&r, "G"), 6.0)]);

    // A row inside it selected: left counts from the group.
    pick(&mut r, "c");
    assert_eq!(r.timing(&seconds(&r)).remaining_seconds, 18.0);
}

// ----- repository changes -----

fn story(r: &mut R, name: &str, story: &str) {
    cmd(r, name).story_id = story.into();
}

fn add(story_id: &str, outline: &str) -> RepositoryChange<crate::BasicCommand> {
    let mut items = data(outline);
    for item in &mut items {
        item.item.command.story_id = story_id.into();
    }
    RepositoryChange {
        kind: RepositoryChangeKind::Add,
        story_id: story_id.into(),
        items,
    }
}

fn remove(story_id: &str) -> RepositoryChange<crate::BasicCommand> {
    RepositoryChange {
        kind: RepositoryChangeKind::Remove,
        story_id: story_id.into(),
        items: Vec::new(),
    }
}

fn stories() -> R {
    let mut r = build("a b c");
    story(&mut r, "a", "s1");
    story(&mut r, "b", "s1");
    story(&mut r, "c", "s2");
    r
}

#[test]
fn changes_wait_until_they_are_applied() {
    let mut r = stories();
    assert!(!r.has_repository_changes());
    r.add_repository_change(add("s1", "n G[x]"));
    r.add_repository_change(remove("s2"));
    assert!(r.has_repository_changes());
    assert_eq!(outline(&r), "a b c");

    pick(&mut r, "a");
    r.take_effects();
    caspar_log::capture::start();
    r.apply_repository_changes();
    assert_eq!(
        caspar_log::capture::taken(),
        ["[D] Apply repository changes"]
    );
    // The added items are for the selected story, so they keep waiting.
    assert_eq!(outline(&r), "a b");
    assert!(r.has_repository_changes());
    assert_eq!(
        r.take_effects(),
        [
            Effect::status("Updating rundown..."),
            Effect::StructureChanged,
            Effect::status("")
        ]
    );
}

#[test]
fn added_items_go_after_the_last_row_of_their_story_or_to_the_top() {
    let mut r = stories();
    pick(&mut r, "c");
    r.add_repository_change(add("s1", "n G[x]"));
    r.add_repository_change(add("s9", "top"));
    r.apply_repository_changes();
    // Groups arrive collapsed.
    assert_eq!(outline(&r), "top a b n G(x) c");
    assert!(!r.has_repository_changes());
    assert_eq!(label(&r, r.current()), "c");
}

#[test]
fn a_removal_takes_every_top_level_row_of_the_story_except_under_the_selection() {
    let mut r = build("a G[x] c");
    story(&mut r, "a", "s1");
    story(&mut r, "G", "s1");
    story(&mut r, "c", "s2");
    // A row inside a group is in the group's story.
    pick(&mut r, "x");
    r.add_repository_change(remove("s1"));
    r.apply_repository_changes();
    assert_eq!(outline(&r), "a G[x] c");
    assert!(r.has_repository_changes());

    pick(&mut r, "c");
    r.apply_repository_changes();
    assert_eq!(outline(&r), "c");
    assert!(!r.has_repository_changes());
}

// ----- group summaries -----

#[test]
fn a_group_counts_the_rows_directly_in_it_by_type() {
    let mut r = build("G[s:a m:b m:c t:d H[m:deep] e]");
    let g = id(&r, "G");
    let mut audio = make::item(types::AUDIO, "f");
    audio.command.channel = 3;
    r.append_to_group(g, audio);

    let info = r.group_info(g);
    assert_eq!(
        (
            info.images,
            info.videos,
            info.templates,
            info.audio,
            info.others
        ),
        (1, 2, 1, 1, 2)
    );
    assert_eq!(info.channels.iter().copied().collect::<Vec<_>>(), [1, 3]);
    assert_eq!(r.group_info(id(&r, "H")).videos, 1);
}

// ----- OSC control -----

#[test]
fn remote_control_needs_to_be_allowed_and_a_button_going_down() {
    let mut r = build("a b c");
    let h = TestHost::default();
    pick(&mut r, "b");
    assert!(!r.allow_remote_triggering());
    assert!(!r.remote_control(&h, RundownControl::Up, Some(1), false));
    assert_eq!(label(&r, r.current()), "b");

    r.set_allow_remote_triggering(true);
    assert!(!r.remote_control(&h, RundownControl::Up, None, false));
    assert!(!r.remote_control(&h, RundownControl::Up, Some(0), false));
    assert!(r.remote_control(&h, RundownControl::Up, Some(1), false));
    assert_eq!(label(&r, r.current()), "a");
    r.remote_control(&h, RundownControl::Bottom, Some(1), false);
    assert_eq!(label(&r, r.current()), "c");
    r.remote_control(&h, RundownControl::Top, Some(1), false);
    assert_eq!(label(&r, r.current()), "a");
    r.remote_control(&h, RundownControl::Down, Some(1), false);
    assert_eq!(label(&r, r.current()), "b");
}

#[test]
fn a_remote_command_runs_on_the_current_row() {
    let mut r = build("a b");
    let h = TestHost::default();
    r.set_allow_remote_triggering(true);
    let stop = RundownControl::Command(PlayoutType::Stop);
    assert!(!r.remote_control(&h, stop, Some(1), false));

    pick(&mut r, "b");
    r.take_effects();
    assert!(r.remote_control(&h, stop, Some(1), false));
    let effects = r.take_effects();
    assert_eq!(executes(&r, &effects), ["b:Stop"]);
}

#[test]
fn play_now_if_channel_plays_the_rows_on_that_channel() {
    let mut r = build("G[a b c] d");
    let h = TestHost::default();
    r.set_allow_remote_triggering(true);
    cmd(&mut r, "b").channel = 2;
    cmd(&mut r, "c").channel = 2;
    let c = id(&r, "c");
    r.tree_mut().node_mut(c).item.device_name = "atem".into();

    let control = RundownControl::PlayNowIfChannel;
    assert!(!r.remote_control(&h, control, Some(2), false));

    pick(&mut r, "G");
    r.take_effects();
    assert!(r.remote_control(&h, control, Some(2), false));
    let effects = r.take_effects();
    // Only CasparCG devices.
    assert_eq!(executes(&r, &effects), ["b:PlayNow"]);
    assert!(!r.remote_control(&h, control, Some(7), false));

    pick(&mut r, "d");
    assert!(r.remote_control(&h, control, Some(1), false));
    assert!(!r.remote_control(&h, control, Some(2), false));
}

// ----- OSC control of single rows and trigger banks -----

mod item_control {
    use super::*;
    use crate::remote::{
        bank_of_uid, bank_uid, item_control_address, item_controls, parse_item_control_address,
    };
    use crate::TriggerBanks;

    fn remote(r: &mut R, label: &str, uid: &str) -> ItemId {
        let row = id(r, label);
        let command = r.tree_mut().command_mut(row);
        command.allow_remote_triggering = true;
        command.remote_trigger_id = uid.into();
        row
    }

    fn logs(effects: &[Effect]) -> Vec<String> {
        effects
            .iter()
            .filter_map(|e| match e {
                Effect::PlayoutAction {
                    action,
                    label,
                    device,
                    channel,
                    videolayer,
                } => Some(format!("{action}|{label}|{device}|{channel}|{videolayer}")),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn addresses_are_the_original_filters() {
        assert_eq!(
            item_control_address("cue1", PlayoutType::PauseResume).as_deref(),
            Some("/control/cue1/pause")
        );
        assert_eq!(
            item_control_address("", PlayoutType::Play).as_deref(),
            Some("/control//play")
        );
        assert_eq!(
            parse_item_control_address("/control/cue1/clearvideolayer"),
            Some(("cue1", PlayoutType::ClearVideoLayer))
        );
        assert_eq!(
            parse_item_control_address("/control//play"),
            Some(("", PlayoutType::Play))
        );
        // The rundown's own controls are not item controls.
        assert_eq!(parse_item_control_address("/control/play"), None);
        assert_eq!(parse_item_control_address("/control/a/up"), None);
        assert_eq!(bank_uid(3), "bank3");
        assert_eq!(bank_of_uid("bank3"), Some(3));
        assert_eq!(bank_of_uid("bank"), None);
        assert_eq!(bank_of_uid("bank+3"), None);
    }

    // difference: rundown/osc-triggers-single-rows-trigger-banks
    #[test]
    fn each_type_answers_what_its_widget_subscribed() {
        use PlayoutType::*;
        assert_eq!(
            item_controls("STILL"),
            [
                Stop,
                Play,
                PlayNow,
                Load,
                PauseResume,
                Next,
                Clear,
                ClearVideoLayer,
                ClearChannel
            ]
        );
        assert!(!item_controls("GROUP").contains(&PlayNow));
        assert!(!item_controls("TEMPLATE").contains(&PauseResume));
        assert_eq!(item_controls("PLAYOUTCOMMAND"), [Play, PlayNow]);
        assert_eq!(item_controls("CUSTOMCOMMAND").len(), 12);
        for none in [
            "SEPARATOR",
            "AUTOPLAYGATEWAY",
            "FOCUSGATEWAY",
            "COMMANDGATEWAY",
            "STOPAUTOLOOPS",
            "NOPE",
        ] {
            assert!(item_controls(none).is_empty(), "{none}");
        }
    }

    // difference: rundown/osc-triggers-single-rows-trigger-banks
    #[test]
    fn a_row_plays_on_its_own_address_and_logs_it() {
        let mut r = build("m:a s:b");
        let h = TestHost::default();
        let a = remote(&mut r, "a", "cue1");
        r.tree_mut().node_mut(a).item.device_name = "srv".into();
        r.tree_mut().command_mut(a).channel_override = 4;
        r.take_effects();

        assert!(!r.item_remote_trigger(&h, a, PlayoutType::Play, None, false, false));
        assert!(!r.item_remote_trigger(&h, a, PlayoutType::Play, Some(0), false, false));
        assert!(r.take_effects().is_empty());
        assert_eq!(r.tree().command(a).channel_override, 4);

        assert!(r.item_remote_trigger(&h, a, PlayoutType::PlayNow, Some(1), false, false));
        // The preview override goes first.
        assert_eq!(r.tree().command(a).channel_override, 0);
        let effects = r.take_effects();
        assert_eq!(executes(&r, &effects), ["a:PlayNow"]);
        assert_eq!(logs(&effects), ["Play (OSC)|a|srv|1|10"]);

        assert_eq!(r.rows_for_item_control("cue1", PlayoutType::Play), [a]);
        assert!(r
            .rows_for_item_control("cue2", PlayoutType::Play)
            .is_empty());
    }

    #[test]
    fn only_allowed_rows_answer() {
        let mut r = build("m:a");
        let h = TestHost::default();
        let a = id(&r, "a");
        r.tree_mut().command_mut(a).remote_trigger_id = "cue1".into();
        assert!(r
            .rows_for_item_control("cue1", PlayoutType::Play)
            .is_empty());
        assert!(!r.item_remote_trigger(&h, a, PlayoutType::Play, Some(1), false, false));
        assert!(r.item_control_addresses().is_empty());
    }

    #[test]
    fn a_locked_channel_is_skipped_and_not_logged() {
        let mut r = build("m:a");
        let h = TestHost {
            locked: vec![("srv", 1)],
            ..TestHost::default()
        };
        let a = remote(&mut r, "a", "x");
        r.tree_mut().node_mut(a).item.device_name = "srv".into();
        // Locked on the item's own channel; the override is already gone.
        r.tree_mut().command_mut(a).channel_override = 2;
        r.take_effects();
        assert!(!r.item_remote_trigger(&h, a, PlayoutType::Play, Some(1), false, false));
        assert!(r.take_effects().is_empty());
        assert_eq!(r.tree().command(a).channel_override, 0);
    }

    // difference: rundown/osc-triggers-single-rows-trigger-banks
    #[test]
    fn a_disabled_row_still_fires_as_its_widget_did() {
        let mut r = build("m:a");
        let h = TestHost::default();
        let a = remote(&mut r, "a", "x");
        r.tree_mut().command_mut(a).disabled = true;
        r.take_effects();
        assert!(r.item_remote_trigger(&h, a, PlayoutType::Stop, Some(1), false, false));
        let effects = r.take_effects();
        assert_eq!(executes(&r, &effects), ["a:Stop"]);
    }

    #[test]
    fn a_top_level_group_runs_through_the_rundown() {
        let mut r = build("G[a b] H[I[c]]");
        let h = TestHost::default();
        let g = remote(&mut r, "G", "g");
        r.tree_mut().command_mut(g).duration = 5000;
        r.take_effects();
        assert!(r.item_remote_trigger(&h, g, PlayoutType::Play, Some(1), false, true));
        let effects = r.take_effects();
        assert_eq!(executes(&r, &effects), ["G:Play", "a:Play", "b:Play"]);
        assert!(effects.contains(&Effect::DurationChanged { duration: 5000 }));
        let osc: Vec<String> = logs(&effects)
            .into_iter()
            .filter(|l| l.contains("(OSC)"))
            .collect();
        assert_eq!(osc, ["Play (OSC)|G||1|10"]);
        assert!(r.tree().node(g).used);
        assert!(!r.tree().node(id(&r, "a")).used);

        // A group inside a group does nothing, but is still logged.
        let inner = remote(&mut r, "I", "i");
        r.take_effects();
        assert!(r.item_remote_trigger(&h, inner, PlayoutType::Play, Some(1), false, true));
        let effects = r.take_effects();
        assert!(executes(&r, &effects).is_empty());
        assert_eq!(logs(&effects), ["Play (OSC)|I||1|10"]);
        assert!(!r.tree().node(inner).used);
    }

    #[test]
    fn a_bank_fires_its_row_without_the_switch() {
        let banks = TriggerBanks::new();
        let mut r = build_with("m:a m:b", banks.clone());
        let h = TestHost::default();
        let b = pick(&mut r, "b");
        r.assign_bank(3);
        r.tree_mut().command_mut(b).channel_override = 2;
        r.take_effects();

        assert_eq!(r.rows_for_bank(3), [b]);
        assert!(r
            .item_control_addresses()
            .contains(&"/control/bank3/clearchannel".to_string()));
        assert!(!r
            .item_control_addresses()
            .contains(&"/control/bank3/update".to_string()));

        assert_eq!(r.bank_triggered(&h, 3), Some(b));
        assert!(r.bank_remote_trigger(&h, b, PlayoutType::Play, Some(1)));
        assert!(r.tree().node(b).active);
        // Tracked on the channel it had when the bank fired (the override).
        assert_eq!(r.current_playing().get(&2), Some(&b));
        assert_eq!(r.tree().command(b).channel_override, 0);
        let effects = r.take_effects();
        assert_eq!(executes(&r, &effects), ["b:Play"]);
        assert_eq!(logs(&effects), ["Play (OSC)|b|srv|1|10"]);
    }

    // difference: rundown/osc-triggers-single-rows-trigger-banks
    #[test]
    fn a_bank_checks_the_lock_before_clearing_the_override() {
        let mut r = build("m:a");
        let h = TestHost {
            locked: vec![("srv", 2)],
            ..TestHost::default()
        };
        let a = pick(&mut r, "a");
        r.assign_bank(1);
        r.tree_mut().node_mut(a).item.device_name = "srv".into();
        r.tree_mut().command_mut(a).channel_override = 2;
        r.take_effects();
        assert!(!r.bank_remote_trigger(&h, a, PlayoutType::Play, Some(1)));
        assert_eq!(r.tree().command(a).channel_override, 2);
        assert!(!r.tree().node(a).active);
        assert!(r.take_effects().is_empty());
        assert!(!r.bank_remote_trigger(&h, a, PlayoutType::Play, Some(0)));
    }
}

// difference: rundown/repository-change-whose-items-have-no
#[test]
fn a_change_without_a_story_waits_while_nothing_is_selected() {
    let mut r = stories();
    r.add_repository_change(add("", "n"));
    r.apply_repository_changes();
    // Nothing selected reads as the empty story, which is the change's.
    assert_eq!(outline(&r), "a b c");
    assert!(r.has_repository_changes());

    pick(&mut r, "a");
    r.apply_repository_changes();
    assert!(!r.has_repository_changes());
    assert!(outline(&r).contains('n'), "{}", outline(&r));
}
