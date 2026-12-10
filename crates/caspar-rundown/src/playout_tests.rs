// executeCommand, the autoplay queues and trigger banks. The original has no
// test suite for these; the cases follow RundownTreeWidget::executeCommand,
// autoPlayRundownItem and chainToNextTopLevelItem branch by branch, and
// CHANGES.md "AutoPlay System".

use crate::testkit::*;
use crate::{ActionSource, Effect, ItemId, PlayoutType, TriggerBanks};
use PlayoutType::*;

fn fx(r: &mut R, host: &TestHost, name: &str, playout: PlayoutType, preview: bool) -> Vec<Effect> {
    let row = id(r, name);
    r.take_effects();
    r.execute_command(host, playout, ActionSource::KeyPress, Some(row), preview);
    r.take_effects()
}

fn activity(effects: &[Effect]) -> Vec<(i32, bool)> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::ChannelActivity {
                channel, active, ..
            } => Some((*channel, *active)),
            _ => None,
        })
        .collect()
}

fn statusbar(effects: &[Effect]) -> Vec<String> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Statusbar { message, .. } => Some(message.clone()),
            _ => None,
        })
        .collect()
}

fn active(r: &R, name: &str) -> bool {
    r.tree().node(id(r, name)).active
}

fn host() -> TestHost {
    TestHost::default()
}

// ----- one item -----

#[test]
fn play_executes_the_item_and_reports_it() {
    let mut r = build("a b");
    let a = id(&r, "a");
    let effects = fx(&mut r, &host(), "a", Play, false);
    assert_eq!(
        effects,
        [
            Effect::ItemFired {
                item: a,
                channel: 1
            },
            Effect::Executed {
                item: a,
                playout: Play,
                channel: 1
            },
            Effect::Execute {
                item: a,
                playout: Play
            },
            Effect::ChannelActivity {
                channel: 1,
                videolayer: 10,
                label: "a".into(),
                item_type: "OPACITY".into(),
                active: true
            },
            Effect::PlayoutAction {
                action: "Play".into(),
                label: "a".into(),
                device: "srv".into(),
                channel: 1,
                videolayer: 10
            },
        ]
    );
    assert!(active(&r, "a"));
    assert_eq!(r.current_playing().get(&1), Some(&a));
    assert!(r.auto_play_queues().is_empty());
}

#[test]
fn with_no_item_named_the_current_row_is_executed() {
    let mut r = build("a b");
    let h = host();
    assert!(r.execute_command(&h, Play, ActionSource::KeyPress, None, false));
    assert!(r.take_effects().is_empty());

    pick(&mut r, "b");
    r.execute_command(&h, Play, ActionSource::KeyPress, None, false);
    let effects = r.take_effects();
    assert_eq!(executes(&r, &effects), ["b:Play"]);
}

#[test]
fn a_stop_or_clear_is_reported_as_going_off_air() {
    let mut r = build("a");
    let a = id(&r, "a");
    let h = host();

    let effects = fx(&mut r, &h, "a", Stop, false);
    assert!(effects.contains(&Effect::ItemStopped {
        item: a,
        channel: 1,
        whole_channel: false
    }));
    assert_eq!(activity(&effects), [(1, false)]);

    let effects = fx(&mut r, &h, "a", ClearChannel, false);
    assert!(effects.contains(&Effect::ItemStopped {
        item: a,
        channel: 1,
        whole_channel: true
    }));
    assert!(effects.contains(&Effect::ChannelCleared {
        device: "srv".into(),
        channel: 1,
        videolayer: -1
    }));

    for playout in [Clear, ClearVideoLayer] {
        let effects = fx(&mut r, &h, "a", playout, false);
        assert!(effects.contains(&Effect::ChannelCleared {
            device: "srv".into(),
            channel: 1,
            videolayer: 10
        }));
    }
}

#[test]
fn disabled_rows_and_rows_in_disabled_groups_do_nothing() {
    let mut r = build("a G[b H[c]]");
    let h = host();
    cmd(&mut r, "a").disabled = true;
    cmd(&mut r, "G").disabled = true;
    for name in ["a", "G", "b", "c"] {
        assert!(fx(&mut r, &h, name, Play, false).is_empty(), "{name}");
    }
}

#[test]
fn a_gpi_pulse_needs_allow_gpi() {
    let mut r = build("a b");
    let h = host();
    cmd(&mut r, "b").allow_gpi = true;
    for (name, expected) in [("a", 0), ("b", 1)] {
        let row = id(&r, name);
        r.execute_command(&h, Play, ActionSource::GpiPulse, Some(row), false);
        let effects = r.take_effects();
        assert_eq!(executes(&r, &effects).len(), expected);
    }
}

#[test]
fn nothing_is_sent_to_a_locked_channel() {
    let mut r = build("a");
    let h = TestHost {
        locked: vec![("srv", 1)],
        ..host()
    };
    let effects = fx(&mut r, &h, "a", Play, false);
    assert_eq!(
        effects,
        [Effect::Statusbar {
            message: "Channel 1 is locked on srv".into(),
            timeout_ms: 3000,
            error: true
        }]
    );
    assert!(!active(&r, "a"));
}

#[test]
fn in_preview_mode_the_preview_channel_is_the_one_checked() {
    let mut r = build("a");
    let h = TestHost {
        preview: 2,
        locked: vec![("srv", 2)],
        ..host()
    };
    assert_eq!(
        statusbar(&fx(&mut r, &h, "a", Play, true)),
        ["Channel 2 is locked on srv"]
    );
    // Not in preview mode the item's own channel is free.
    assert_eq!(run(&mut r, &h, "a", Play), ["a:Play"]);
}

#[test]
fn preview_overrides_the_channel_and_program_clears_what_was_previewed() {
    let mut r = build("a");
    let a = id(&r, "a");
    let h = TestHost {
        preview: 2,
        ..host()
    };

    let effects = fx(&mut r, &h, "a", Play, true);
    assert_eq!(statusbar(&effects), ["PVW: override ch\u{2192}2 (dev=srv)"]);
    assert_eq!(cmd(&mut r, "a").channel_override, 2);
    assert_eq!(activity(&effects), [(2, true)]);
    // The last-fired mark is kept by the configured channel.
    assert!(effects.contains(&Effect::ItemFired {
        item: a,
        channel: 1
    }));

    let effects = fx(&mut r, &h, "a", Play, false);
    assert_eq!(cmd(&mut r, "a").channel_override, 0);
    assert_eq!(activity(&effects), [(1, true)]);
    let clear = Effect::ClearVideolayer {
        device: "srv".into(),
        channel: 2,
        videolayer: 10,
    };
    assert!(effects.contains(&clear));

    // Only once.
    assert!(!fx(&mut r, &h, "a", Play, false).contains(&clear));
}

#[test]
fn the_preview_command_is_remembered_like_a_preview_redirect() {
    let mut r = build("a");
    let h = TestHost {
        preview: 2,
        ..host()
    };
    fx(&mut r, &h, "a", Preview, false);
    let effects = fx(&mut r, &h, "a", PlayNow, false);
    assert!(effects.contains(&Effect::ClearVideolayer {
        device: "srv".into(),
        channel: 2,
        videolayer: 10
    }));
}

#[test]
fn preview_without_a_preview_channel_says_so_and_plays_as_configured() {
    let mut r = build("a");
    let effects = fx(&mut r, &host(), "a", Play, true);
    assert_eq!(statusbar(&effects), ["PVW: no preview channel on 'srv'"]);
    assert_eq!(activity(&effects), [(1, true)]);
}

#[test]
fn taking_an_item_down_also_takes_down_its_preview_row() {
    let mut r = build("a");
    let h = TestHost {
        preview: 2,
        ..host()
    };
    assert_eq!(
        activity(&fx(&mut r, &h, "a", Stop, false)),
        [(1, false), (2, false)]
    );
}

#[test]
fn media_missing_from_the_library_is_executed_but_not_reported_as_up() {
    let mut r = build("m:x a");
    let h = TestHost {
        missing: vec!["x"],
        ..host()
    };
    let effects = fx(&mut r, &h, "x", Play, false);
    assert_eq!(executes(&r, &effects), ["x:Play"]);
    assert!(activity(&effects).is_empty());
    // Taking it down is reported.
    assert_eq!(activity(&fx(&mut r, &h, "x", Stop, false)), [(1, false)]);
}

#[test]
fn a_played_template_is_noted() {
    let mut r = build("t:x");
    cmd(&mut r, "x").auto_play = false;
    let x = id(&r, "x");
    let h = host();
    assert!(fx(&mut r, &h, "x", Play, false).contains(&Effect::TemplatePlayed { item: x }));
    assert!(fx(&mut r, &h, "x", PlayNow, false).contains(&Effect::TemplatePlayed { item: x }));
    assert!(!fx(&mut r, &h, "x", Update, false).contains(&Effect::TemplatePlayed { item: x }));
}

#[test]
fn the_last_action_goes_to_the_statusbar_when_switched_on() {
    let mut r = build("a");
    let h = TestHost {
        show_last_action: true,
        ..host()
    };
    let effects = fx(&mut r, &h, "a", PlayNow, false);
    assert!(effects.contains(&Effect::Statusbar {
        message: "Play: a on srv CH1-L10".into(),
        timeout_ms: 0,
        error: false
    }));
}

#[test]
fn the_last_fired_mark_is_kept_per_channel() {
    let mut r = build("a b c");
    cmd(&mut r, "b").channel = 2;
    let h = host();
    for name in ["a", "b", "c"] {
        fx(&mut r, &h, name, Play, false);
    }
    assert_eq!(
        [active(&r, "a"), active(&r, "b"), active(&r, "c")],
        [false, true, true]
    );
    assert_eq!(r.current_playing().len(), 2);
}

#[test]
fn in_legacy_mode_there_is_one_mark_for_the_rundown() {
    let mut r = build("a b c");
    cmd(&mut r, "b").channel = 2;
    let h = TestHost {
        per_channel: false,
        ..host()
    };
    for name in ["a", "b", "c"] {
        fx(&mut r, &h, name, Play, false);
    }
    assert_eq!(
        [active(&r, "a"), active(&r, "b"), active(&r, "c")],
        [false, false, true]
    );
    assert_eq!(r.current_playing().len(), 1);
}

// ----- groups -----

#[test]
fn a_group_passes_the_command_to_the_rows_directly_in_it() {
    let mut r = build("G[a H[b] c]");
    let h = host();
    assert_eq!(
        run(&mut r, &h, "G", Play),
        ["G:Play", "a:Play", "H:Play", "c:Play"]
    );
    assert_eq!(
        run(&mut r, &h, "G", Stop),
        ["G:Stop", "a:Stop", "H:Stop", "c:Stop"]
    );
}

#[test]
fn rows_on_a_locked_channel_are_skipped() {
    let mut r = build("G[a b]");
    cmd(&mut r, "a").channel = 2;
    let h = TestHost {
        locked: vec![("srv", 2)],
        ..host()
    };
    let effects = fx(&mut r, &h, "G", Play, false);
    assert_eq!(executes(&r, &effects), ["G:Play", "b:Play"]);
    assert_eq!(
        statusbar(&effects),
        ["Channel 2 is locked on srv (skipped)"]
    );
}

#[test]
fn a_group_is_logged_only_for_clears() {
    let mut r = build("G[]");
    let h = host();
    let logged = |effects: &[Effect]| {
        effects
            .iter()
            .any(|e| matches!(e, Effect::PlayoutAction { .. }))
    };
    assert!(!logged(&fx(&mut r, &h, "G", Play, false)));
    assert!(logged(&fx(&mut r, &h, "G", ClearChannel, false)));
}

#[test]
fn a_dropdown_group_sends_everything_to_its_chosen_row() {
    let mut r = build("G[a b c]");
    let h = host();
    cmd(&mut r, "G").treat_as_dropdown = true;
    cmd(&mut r, "G").dropdown_index = 1;
    assert_eq!(run(&mut r, &h, "G", Play), ["b:Play"]);
    cmd(&mut r, "G").dropdown_index = 9;
    assert_eq!(run(&mut r, &h, "G", Stop), ["c:Stop"]);
    cmd(&mut r, "G").dropdown_index = -1;
    assert_eq!(run(&mut r, &h, "G", Play), ["a:Play"]);
}

// ----- autoplay: starting -----

#[test]
fn a_top_level_autoplay_movie_is_played_directly_and_is_a_chain_of_one() {
    let mut r = build("am:x s:y m:z");
    let h = host();
    assert_eq!(run(&mut r, &h, "x", Play), ["x:Next"]);
    assert_eq!(queues(&r), [["x"]]);
    assert!(r.auto_play_queues()[0].is_top_level_chain);
    assert_eq!(r.auto_play_queues()[0].group, None);
    assert_eq!(label(&r, r.current_auto_play()), "x");
    assert_eq!(label(&r, r.auto_play_highlight()), "x");

    assert_eq!(run(&mut r, &h, "y", Play), ["y:Play"]);
    assert_eq!(queues(&r).len(), 2);
    // No AutoPlay, no chain; and nothing but Play starts one.
    assert_eq!(run(&mut r, &h, "z", Play), ["z:Play"]);
    assert_eq!(run(&mut r, &h, "x", Load), ["x:Load"]);
    assert_eq!(queues(&r).len(), 2);
}

// difference: rundown/template-autoplay-group-played-group-not
#[test]
fn play_on_an_autoplay_group_starts_the_first_and_queues_the_rest() {
    let mut r = build("a:G[am:x am:y s:z t:w p]");
    let h = host();
    // The template and the plain item go up with the group.
    assert_eq!(
        run(&mut r, &h, "G", Play),
        ["G:Play", "x:Next", "w:Play", "p:Play"]
    );
    assert_eq!(queues(&r), [["x", "y", "z"]]);
    let info = &r.auto_play_queues()[0];
    assert_eq!(info.group, Some(id(&r, "G")));
    assert!(info.is_top_level_chain);
    assert_eq!(label(&r, r.current_auto_play()), "x");
}

#[test]
fn the_group_puts_its_autoplay_on_its_movies_and_stills() {
    let mut r = build("a:G[m:x ps:y H[m:p]]");
    let h = host();
    // The still has no duration: it gets AutoPlay but cannot hold a chain.
    assert_eq!(run(&mut r, &h, "G", Play), ["G:Play", "x:Next", "y:Play"]);
    assert!(cmd(&mut r, "x").auto_play);
    assert!(cmd(&mut r, "y").auto_play);
    assert!(cmd(&mut r, "p").auto_play);
    assert_eq!(queues(&r), [["x", "p"]]);
}

#[test]
fn a_first_still_is_played_and_a_movie_after_it_waits() {
    let mut r = build("a:G[s:x am:y]");
    assert_eq!(run(&mut r, &host(), "G", Play), ["G:Play", "x:Play"]);
    assert_eq!(queues(&r), [["x", "y"]]);
}

#[test]
fn load_on_an_autoplay_group_loads_up_to_the_first_queueable_row() {
    let mut r = build("a:G[p am:x am:y q]");
    assert_eq!(
        run(&mut r, &host(), "G", Load),
        ["G:Load", "p:Load", "x:Load"]
    );
    assert!(r.auto_play_queues().is_empty());
    assert_eq!(r.current_auto_play(), None);
}

#[test]
fn an_inner_autoplay_group_is_not_a_top_level_chain() {
    let mut r = build("O[a:G[am:x am:y]] am:z");
    let h = host();
    assert_eq!(run(&mut r, &h, "G", Play), ["G:Play", "x:Next"]);
    assert!(!r.auto_play_queues()[0].is_top_level_chain);
    assert_eq!(report(&mut r, &h, "x"), ["y:Play"]);
    assert!(report(&mut r, &h, "y").is_empty());
    assert!(r.auto_play_queues().is_empty());
}

#[test]
fn expanded_inner_groups_are_flattened_into_the_queue() {
    let mut r = build("a:G[H[am:p am:q] am:z]");
    assert_eq!(run(&mut r, &host(), "G", Play), ["G:Play", "p:Next"]);
    assert_eq!(queues(&r), [["p", "q", "z"]]);
}

#[test]
fn a_collapsed_inner_group_first_goes_up_as_a_batch() {
    let mut r = build("a:G[H(q am:p) am:z]");
    let h = host();
    assert_eq!(run(&mut r, &h, "G", Play), ["G:Play", "q:Play", "p:Play"]);
    // Its first autoplay movie stands for it in the queue.
    assert_eq!(queues(&r), [["p", "z"]]);
    assert_eq!(label(&r, r.current_auto_play()), "p");
    assert_eq!(report(&mut r, &h, "p"), ["z:Play"]);
}

#[test]
fn a_collapsed_inner_group_later_waits_as_one_entry_and_is_played_as_a_batch() {
    let mut r = build("a:G[am:x H(am:p q) am:z]");
    let h = host();
    assert_eq!(run(&mut r, &h, "G", Play), ["G:Play", "x:Next"]);
    assert_eq!(queues(&r), [["x", "H", "z"]]);

    // A batch cannot be loaded behind the movie: wait for its end.
    let x = id(&r, "x");
    r.take_effects();
    r.auto_play_item(&h, x);
    assert_eq!(r.take_effects(), [Effect::RequestEndOfClip { item: x }]);
    assert!(r.auto_play_queues()[0].pending_end_of_clip);

    // At the end: the batch, and the movie after it is played directly.
    assert_eq!(report(&mut r, &h, "x"), ["p:Play", "q:Play", "z:Next"]);
    assert_eq!(queues(&r), [["z"]]);
    assert_eq!(label(&r, r.current_auto_play()), "z");
}

#[test]
fn play_on_a_row_of_an_autoplay_group_chains_from_that_row() {
    let mut r = build("a:G[am:x am:y t:w am:z] am:n");
    let h = host();
    assert_eq!(run(&mut r, &h, "y", Play), ["y:Play"]);
    assert_eq!(queues(&r), [["y", "z"]]);
    assert!(!r.auto_play_queues()[0].is_top_level_chain);
    assert_eq!(report(&mut r, &h, "y"), ["z:Play"]);
    // Not a top level chain: it ends with the group.
    assert!(report(&mut r, &h, "z").is_empty());
    assert!(r.auto_play_queues().is_empty());
}

// ----- autoplay: advancing -----

// difference: rundown/end-chain-autoplay-tint-removed-while
#[test]
fn movies_follow_each_other_and_the_chain_ends() {
    let mut r = build("a:G[am:x am:y am:z]");
    let h = host();
    run(&mut r, &h, "G", Play);
    // Only the front of the queue is listened to.
    assert!(report(&mut r, &h, "z").is_empty());
    assert_eq!(report(&mut r, &h, "x"), ["y:Play"]);
    assert_eq!(label(&r, r.current_auto_play()), "y");
    assert_eq!(report(&mut r, &h, "y"), ["z:Play"]);
    assert!(report(&mut r, &h, "z").is_empty());
    assert!(r.auto_play_queues().is_empty());
    // The tint goes, the pointer stays.
    assert_eq!(r.auto_play_highlight(), None);
    assert_eq!(label(&r, r.current_auto_play()), "z");
    // A report from a row in no queue is ignored.
    assert!(report(&mut r, &h, "x").is_empty());
}

#[test]
fn a_movie_before_a_still_reports_again_at_its_end() {
    let mut r = build("a:G[am:x s:y am:z]");
    let h = host();
    run(&mut r, &h, "G", Play);
    let x = id(&r, "x");
    r.take_effects();
    r.auto_play_item(&h, x);
    assert_eq!(r.take_effects(), [Effect::RequestEndOfClip { item: x }]);
    assert_eq!(queues(&r), [["x", "y", "z"]]);

    assert_eq!(report(&mut r, &h, "x"), ["y:Play"]);
    assert!(!r.auto_play_queues()[0].pending_end_of_clip);
    // After a still a movie is played directly.
    assert_eq!(report(&mut r, &h, "y"), ["z:Next"]);
}

#[test]
fn an_advance_reports_the_started_item_to_the_status_panel() {
    let mut r = build("a:G[am:x am:y am:gone]");
    let h = TestHost {
        missing: vec!["gone"],
        ..host()
    };
    run(&mut r, &h, "G", Play);
    let x = id(&r, "x");
    let y = id(&r, "y");
    r.take_effects();
    r.auto_play_item(&h, x);
    assert_eq!(activity(&r.take_effects()), [(1, true)]);
    r.auto_play_item(&h, y);
    let effects = r.take_effects();
    assert_eq!(executes(&r, &effects), ["gone:Play"]);
    assert!(activity(&effects).is_empty());
}

// difference: rundown/pvw-auto-play-chain-stays-on-preview
#[test]
fn a_chain_started_on_preview_hands_over_on_preview() {
    let mut r = build("al:G[am:x am:y]");
    let h = TestHost {
        preview: 2,
        ..host()
    };
    fx(&mut r, &h, "G", Play, true);
    assert_eq!(cmd(&mut r, "x").channel_override, 2);
    assert!(r.auto_play_queues()[0].preview);
    assert_eq!(report(&mut r, &h, "x"), ["y:Play"]);
    assert_eq!(cmd(&mut r, "y").channel_override, 2, "the hand-over");
    // The loop starts over on preview too.
    assert_eq!(report(&mut r, &h, "y"), ["x:Next"]);
    assert_eq!(cmd(&mut r, "x").channel_override, 2);

    // Started on program, a row left on preview by an earlier preview goes
    // back to its own channel when the chain reaches it.
    let mut r = build("a:G[am:x am:y]");
    fx(&mut r, &h, "y", Play, true);
    assert_eq!(cmd(&mut r, "y").channel_override, 2);
    fx(&mut r, &h, "G", Play, false);
    assert_eq!(report(&mut r, &h, "x"), ["y:Play"]);
    assert_eq!(cmd(&mut r, "y").channel_override, 0);
}

#[test]
fn a_group_with_loop_starts_over() {
    let mut r = build("al:G[am:x am:y t:w]");
    let h = host();
    run(&mut r, &h, "G", Play);
    assert_eq!(report(&mut r, &h, "x"), ["y:Play"]);
    // The rebuilt queue starts with a movie: played directly; the template
    // is not played again.
    assert_eq!(report(&mut r, &h, "y"), ["x:Next"]);
    assert_eq!(queues(&r), [["x", "y"]]);
    assert_eq!(label(&r, r.auto_play_highlight()), "x");
}

#[test]
fn a_loop_back_to_a_still_or_a_batch_waits_for_the_end_of_the_movie() {
    let mut r = build("al:G[s:x am:y]");
    let h = host();
    run(&mut r, &h, "G", Play);
    assert_eq!(report(&mut r, &h, "x"), ["y:Next"]);
    assert!(report(&mut r, &h, "y").is_empty());
    assert!(r.auto_play_queues()[0].pending_end_of_clip);
    assert_eq!(report(&mut r, &h, "y"), ["x:Play"]);

    let mut r = build("al:G[H(am:p q) am:y]");
    run(&mut r, &h, "G", Play);
    assert_eq!(report(&mut r, &h, "p"), ["y:Play"]);
    assert!(report(&mut r, &h, "y").is_empty());
    assert_eq!(report(&mut r, &h, "y"), ["p:Play", "q:Play"]);
    assert_eq!(queues(&r), [["p", "y"]]);
}

#[test]
fn a_looping_group_of_one_still_repeats() {
    let mut r = build("al:G[s:x]");
    let h = host();
    run(&mut r, &h, "G", Play);
    assert_eq!(report(&mut r, &h, "x"), ["x:Play"]);
    assert_eq!(report(&mut r, &h, "x"), ["x:Play"]);
}

#[test]
fn a_top_level_chain_goes_on_with_the_next_top_level_row() {
    let mut r = build("am:x am:y z am:n");
    let h = host();
    run(&mut r, &h, "x", Play);
    // Across top level rows nothing can be loaded behind the movie.
    assert!(report(&mut r, &h, "x").is_empty());
    assert_eq!(report(&mut r, &h, "x"), ["y:Next"]);
    assert_eq!(queues(&r), [["y"]]);
    // The next row has no AutoPlay: the chain ends there.
    assert!(report(&mut r, &h, "y").is_empty());
    assert!(r.auto_play_queues().is_empty());
}

#[test]
fn a_chain_runs_from_an_item_into_a_group_and_out_again() {
    let mut r = build("s:x a:G[am:p am:q] am:y");
    let h = host();
    run(&mut r, &h, "x", Play);
    assert_eq!(report(&mut r, &h, "x"), ["G:Play", "p:Next"]);
    assert_eq!(queues(&r), [["p", "q"]]);
    assert_eq!(report(&mut r, &h, "p"), ["q:Play"]);
    assert!(report(&mut r, &h, "q").is_empty());
    assert_eq!(report(&mut r, &h, "q"), ["y:Next"]);
}

#[test]
fn a_chain_does_not_continue_into_a_group_without_autoplay() {
    let mut r = build("s:x G[am:p]");
    let h = host();
    run(&mut r, &h, "x", Play);
    assert!(report(&mut r, &h, "x").is_empty());
    assert!(r.auto_play_queues().is_empty());
}

// ----- autoplay gateways in a chain -----

#[test]
fn an_entrance_jumps_the_chain_to_after_its_exit() {
    let mut r = build("a:G[am:x ag:1> am:skipped ag:1<A am:y]");
    let h = host();
    assert_eq!(run(&mut r, &h, "G", Play), ["G:Play", "x:Next"]);
    assert_eq!(queues(&r), [["x", "1>", "skipped", "1<A", "y"]]);
    assert_eq!(report(&mut r, &h, "x"), ["y:Play"]);
    assert_eq!(queues(&r), [["y"]]);
}

#[test]
fn an_exit_is_only_a_marker() {
    let mut r = build("a:G[am:x ag:1<A am:y]");
    let h = host();
    run(&mut r, &h, "G", Play);
    assert_eq!(report(&mut r, &h, "x"), ["y:Play"]);
}

#[test]
fn gateways_before_the_first_item_are_not_queued() {
    let mut r = build("a:G[ag:1> am:x ag:1<A am:y]");
    run(&mut r, &host(), "G", Play);
    assert_eq!(queues(&r), [["x", "1<A", "y"]]);
}

#[test]
fn the_first_exit_stands_in_for_a_label_that_is_not_there() {
    let mut r = build("a:G[am:x ag:1>B am:skipped ag:1<A am:y]");
    let h = host();
    run(&mut r, &h, "G", Play);
    assert_eq!(report(&mut r, &h, "x"), ["y:Play"]);
}

#[test]
fn an_entrance_whose_exit_is_elsewhere_hands_the_chain_over() {
    let mut r = build("a:G[am:x ag:1>B am:y]");
    let h = host();
    run(&mut r, &h, "G", Play);
    let x = id(&r, "x");
    r.take_effects();
    r.auto_play_item(&h, x);
    assert_eq!(
        r.take_effects(),
        [Effect::CrossTabGateway {
            gateway_id: "1".into(),
            exit_label: "Exit B".into()
        }]
    );
    assert!(r.auto_play_queues().is_empty());
    assert_eq!(r.current_auto_play(), None);
}

#[test]
fn an_exit_above_its_entrance_loops_only_over_something_playable() {
    let mut r = build("a:G[am:x ag:1<A ag:1> am:y]");
    let h = host();
    run(&mut r, &h, "G", Play);
    // Nothing between exit and entrance: the entrance is stepped over.
    assert_eq!(report(&mut r, &h, "x"), ["y:Play"]);

    let mut r = build("a:G[am:x ag:1<A am:m ag:1> am:y]");
    run(&mut r, &h, "G", Play);
    assert_eq!(report(&mut r, &h, "x"), ["m:Play"]);
    assert_eq!(report(&mut r, &h, "m"), ["m:Play"]);
    assert_eq!(queues(&r), [["m", "1>", "y"]]);
}

// difference: rundown/autoplay-gateway-circle-skipped
#[test]
fn entrances_that_lead_round_in_a_circle_do_not_freeze_the_hand_over() {
    // 1> jumps to after 1<A, which is 2>; 2> jumps back above 1>, and the
    // movie between is jumped over each time. The original looped here for
    // ever; the entrance met a second time is stepped over.
    let mut r = build("a:G[am:x ag:2<A ag:1> am:m ag:1<A ag:2>]");
    let h = host();
    run(&mut r, &h, "G", Play);
    assert_eq!(report(&mut r, &h, "x"), ["m:Play"]);
    assert_eq!(queues(&r), [["m", "1<A", "2>"]]);
}

// difference: rundown/template-autoplay-group-played-group-not
#[test]
fn a_queue_rebuilt_after_a_gateway_takes_templates_and_inner_groups() {
    let mut r = build("a:G[am:x ag:1> ag:1<A t:w H[am:p] K(am:q) n]");
    let h = host();
    run(&mut r, &h, "G", Play);
    r.take_effects();
    assert_eq!(report(&mut r, &h, "x"), ["w:Play"]);
    assert_eq!(queues(&r), [["w", "p", "K"]]);
}

#[test]
fn a_time_condition_chooses_the_exit() {
    let outline = "a:G[am:x ag:1> ag:1<A am:y ag:1<B am:z]";
    let h = host(); // noon
    for (hour, expected) in [(11, "z:Play"), (13, "y:Play")] {
        let mut r = build(outline);
        let props = cmd(&mut r, "1>").gateway.as_mut().unwrap();
        props.condition_enabled = true;
        props.condition_operator = 0; // after
        props.condition_hour = hour;
        props.condition_exit_label = "Exit B".into();
        run(&mut r, &h, "G", Play);
        assert_eq!(report(&mut r, &h, "x"), [expected]);
    }
}

#[test]
fn a_top_level_chain_follows_gateways_between_rows() {
    let mut r = build("am:x ag:1<Z ag:1> am:skipped ag:1<A am:y");
    let h = host();
    run(&mut r, &h, "x", Play);
    assert_eq!(report(&mut r, &h, "x"), ["y:Next"]);
    assert_eq!(queues(&r), [["y"]]);

    let mut r = build("am:x ag:1> am:y");
    run(&mut r, &h, "x", Play);
    let x = id(&r, "x");
    r.take_effects();
    r.auto_play_item(&h, x);
    assert_eq!(
        r.take_effects(),
        [Effect::CrossTabGateway {
            gateway_id: "1".into(),
            exit_label: "Exit A".into()
        }]
    );
    assert!(r.auto_play_queues().is_empty());
}

// ----- Next, Pause, Stop on a running group -----

#[test]
fn next_and_pause_on_an_autoplay_group_go_to_the_playing_item() {
    let mut r = build("a:G[am:x am:y]");
    let h = host();
    // Nothing running: only the group itself gets the command.
    assert_eq!(run(&mut r, &h, "G", Next), ["G:Next"]);
    assert_eq!(run(&mut r, &h, "G", PauseResume), ["G:PauseResume"]);

    run(&mut r, &h, "G", Play);
    assert_eq!(run(&mut r, &h, "G", Next), ["G:Next", "x:Next"]);
    assert_eq!(
        run(&mut r, &h, "G", PauseResume),
        ["G:PauseResume", "x:PauseResume"]
    );
    // Next on a row of the group steps the chain and nothing else.
    assert_eq!(run(&mut r, &h, "y", Next), ["x:Next"]);
    assert!(!active(&r, "y"));
}

#[test]
fn stop_on_a_running_group_stops_its_rows_and_empties_the_queue() {
    let mut r = build("a:G[am:x am:y]");
    let h = host();
    run(&mut r, &h, "G", Play);
    assert_eq!(run(&mut r, &h, "G", Stop), ["G:Stop", "x:Stop", "y:Stop"]);
    assert!(r.auto_play_queues().is_empty());
    assert_eq!(r.current_auto_play(), None);
}

// difference: rundown/removed-moved-rows-forgotten-autoplay-completely
#[test]
fn an_item_taken_out_of_a_queue_is_forgotten() {
    let mut r = build("a:G[am:x am:y] b");
    let h = host();
    run(&mut r, &h, "G", Play);
    let x = id(&r, "x");
    r.remove_item_from_auto_play_queue(x);
    assert_eq!(queues(&r), [["y"]]);
    assert_eq!(r.current_auto_play(), None);

    run(&mut r, &h, "b", Play);
    let b = id(&r, "b");
    r.clear_current_playing_item(b);
    assert!(r.current_playing().is_empty());
}

// difference: rundown/removed-moved-rows-forgotten-autoplay-completely
#[test]
fn removing_a_group_drops_its_queue() {
    let mut r = build("a:G[am:x am:y] b");
    run(&mut r, &host(), "G", Play);
    pick(&mut r, "G");
    r.remove_selected_items();
    assert!(r.auto_play_queues().is_empty());
    assert_eq!(r.current_auto_play(), None);
    assert_eq!(r.auto_play_highlight(), None);
}

#[test]
fn switching_autoplay_on_a_group_switches_what_is_in_it() {
    let mut r = build("G[m:x ps:y t:w H[m:p] q]");
    cmd(&mut r, "w").auto_play = false;
    pick(&mut r, "G");
    r.auto_play_changed(true);
    for name in ["x", "y", "w", "p"] {
        assert!(cmd(&mut r, name).auto_play, "{name}");
    }
    assert!(!cmd(&mut r, "q").auto_play);
    r.auto_play_changed(false);
    for name in ["x", "y", "w", "p"] {
        assert!(!cmd(&mut r, name).auto_play, "{name}");
    }
}

// ----- autostep -----

#[test]
fn autostep_moves_the_selection_on_after_a_play() {
    let mut r = build("a b G[c d] H(e) f");
    let h = TestHost {
        autostep: true,
        ..host()
    };
    let step = |r: &mut R, playout| {
        r.execute_command(&h, playout, ActionSource::KeyPress, None, false);
        label(r, r.current())
    };
    pick(&mut r, "a");
    assert_eq!(step(&mut r, Stop), "a");
    assert_eq!(r.autostep_highlight(), None);
    assert_eq!(step(&mut r, Play), "b");
    assert_eq!(label(&r, r.autostep_highlight()), "b");
    assert_eq!(step(&mut r, PlayNow), "G");
    // An expanded group is stepped into, a collapsed one stays selected.
    r.take_effects();
    assert_eq!(step(&mut r, Play), "c");
    let g: ItemId = id(&r, "G");
    let c = id(&r, "c");
    assert!(r.take_effects().contains(&Effect::CurrentItemChanged {
        current: Some(c),
        previous: Some(g)
    }));
    pick(&mut r, "H");
    assert_eq!(step(&mut r, Play), "H");
    assert_eq!(label(&r, r.autostep_highlight()), "H");

    r.autostep_mode_changed(true);
    assert!(r.autostep_highlight().is_some());
    r.autostep_mode_changed(false);
    assert_eq!(r.autostep_highlight(), None);
}

// ----- trigger banks -----

#[test]
fn a_bank_is_assigned_to_the_current_row_and_the_same_bank_again_takes_it_off() {
    let banks = TriggerBanks::new();
    let mut r = build_with("a b", banks.clone());
    assert_eq!(r.assign_bank(1), None);
    assert!(banks.assignments().is_empty());

    let a = pick(&mut r, "a");
    r.take_effects();
    r.assign_bank(1);
    assert_eq!(banks.holder(1), Some((r.id(), a)));
    assert_eq!(cmd(&mut r, "a").trigger_bank, 1);
    assert_eq!(
        r.take_effects(),
        [Effect::BankAssignmentChanged {
            bank: 1,
            assigned: true
        }]
    );

    // Another bank: the row leaves the first.
    r.assign_bank(2);
    assert_eq!(banks.holder(1), None);
    assert_eq!(cmd(&mut r, "a").trigger_bank, 2);
    assert_eq!(
        r.take_effects(),
        [
            Effect::BankAssignmentChanged {
                bank: 1,
                assigned: false
            },
            Effect::BankAssignmentChanged {
                bank: 2,
                assigned: true
            }
        ]
    );

    r.assign_bank(2);
    assert_eq!(banks.holder(2), None);
    assert_eq!(cmd(&mut r, "a").trigger_bank, 0);
    assert_eq!(
        r.take_effects(),
        [Effect::BankAssignmentChanged {
            bank: 2,
            assigned: false
        }]
    );

    // There are nine banks.
    r.assign_bank(10);
    assert!(banks.assignments().is_empty());
}

#[test]
fn a_bank_moves_from_the_row_that_held_it() {
    let banks = TriggerBanks::new();
    let mut r = build_with("a b", banks.clone());
    pick(&mut r, "a");
    r.assign_bank(3);
    let b = pick(&mut r, "b");
    assert_eq!(r.assign_bank(3), None);
    assert_eq!(banks.holder(3), Some((r.id(), b)));
    assert_eq!(cmd(&mut r, "a").trigger_bank, 0);

    // From another rundown: the old holder is handed back to be cleared.
    let mut other = build_with("z", banks.clone());
    let z = pick(&mut other, "z");
    assert_eq!(other.assign_bank(3), Some((r.id(), b)));
    assert_eq!(banks.holder(3), Some((other.id(), z)));
    r.clear_bank_number(b);
    assert_eq!(cmd(&mut r, "b").trigger_bank, 0);
}

#[test]
fn a_triggered_bank_takes_the_last_fired_mark_of_its_channel() {
    let banks = TriggerBanks::new();
    let mut r = build_with("a b c", banks.clone());
    let h = host();
    cmd(&mut r, "c").channel = 2;
    run(&mut r, &h, "a", Play);
    run(&mut r, &h, "c", Play);
    let b = pick(&mut r, "b");
    r.assign_bank(5);

    assert_eq!(r.bank_triggered(&h, 4), None);
    assert_eq!(r.bank_triggered(&h, 5), Some(b));
    assert!(!active(&r, "a"));
    assert!(active(&r, "c"));
    assert_eq!(r.current_playing().get(&1), Some(&b));

    // A bank held in another rundown is not this one's to answer.
    let mut other = build_with("z", banks);
    assert_eq!(other.bank_triggered(&h, 5), None);

    let legacy = TestHost {
        per_channel: false,
        ..host()
    };
    r.bank_triggered(&legacy, 5);
    assert!(!active(&r, "c"));
    assert_eq!(r.current_playing().len(), 1);
}

// difference: rundown/movie-followed-gateway-not-asked-report
#[test]
fn a_movie_followed_by_a_gateway_is_not_asked_to_report_at_its_end() {
    // A still after the gateway's exit would make a movie wait for its end;
    // behind a gateway it is played as soon as the movie reports its start.
    let mut r = build("am:x ag:1> am:skipped ag:1<A s:y");
    let h = host();
    run(&mut r, &h, "x", Play);
    let x = id(&r, "x");
    r.take_effects();
    r.auto_play_item(&h, x);
    let effects = r.take_effects();
    assert!(
        !effects.contains(&Effect::RequestEndOfClip { item: x }),
        "{effects:?}"
    );
    assert_eq!(executes(&r, &effects), ["y:Play"]);
}

#[test]
fn a_collapsed_inner_group_without_a_movie_is_stood_for_by_its_first_timed_still() {
    let mut r = build("a:G[H(ps:q s:p s:r) am:z]");
    let h = host();
    let first = run(&mut r, &h, "G", Play);
    assert_eq!(first[..2], ["G:Play".to_string(), "q:Play".to_string()]);
    // The still without AutoPlay and duration does not stand for it, and the
    // second timed still does not replace the first.
    assert_eq!(queues(&r), [["p", "z"]]);
    assert_eq!(label(&r, r.current_auto_play()), "p");
}

#[test]
fn a_template_does_not_stand_for_a_collapsed_group_that_goes_up_first() {
    for (outline, queue, current) in [
        ("a:G[H(t:w s:p) am:z]", vec!["p", "z"], "p"),
        ("a:G[H(s:p t:w) am:z]", vec!["p", "z"], "p"),
        ("a:G[H(t:w t:v) am:z]", vec!["z"], "-"),
    ] {
        let mut r = build(outline);
        let h = host();
        run(&mut r, &h, "G", Play);
        assert_eq!(queues(&r), [queue], "{outline}");
        assert_eq!(label(&r, r.current_auto_play()), current, "{outline}");
    }
}

#[test]
fn in_preview_mode_without_a_preview_channel_the_items_own_is_checked() {
    let mut r = build("a");
    let h = TestHost {
        preview: 0,
        locked: vec![("srv", 1)],
        ..host()
    };
    assert_eq!(
        statusbar(&fx(&mut r, &h, "a", Play, true)),
        ["Channel 1 is locked on srv"]
    );
}

#[test]
fn removing_another_row_keeps_the_chain_where_it_is() {
    let mut r = build("a:G[am:x am:y] b c");
    let h = host();
    run(&mut r, &h, "G", Play);
    assert_eq!(label(&r, r.current_auto_play()), "x");
    let highlights = (r.auto_play_highlight(), r.autostep_highlight());
    pick(&mut r, "b");
    r.remove_selected_items();
    assert_eq!(label(&r, r.current_auto_play()), "x");
    assert_eq!(
        (r.auto_play_highlight(), r.autostep_highlight()),
        highlights
    );
    assert_eq!(queues(&r), [["x", "y"]]);
    // Removing the row the chain is at forgets it.
    pick(&mut r, "x");
    r.remove_selected_items();
    assert_eq!(r.current_auto_play(), None);
}
