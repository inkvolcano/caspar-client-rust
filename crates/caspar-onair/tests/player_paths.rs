//! [`Player`] entry points that change what goes to a server and that no
//! other test reached (work item 367, from the coverage report): the
//! preview layer cleared when a previewed item goes to program, a direct
//! `executePlay`, the Inspector's Auto-Loop box, `channelCleared` and
//! `stopAllAutoLoops` from another rundown, and a group disabled while
//! its loop counts down (through the rundown, as Ctrl+D does).

mod common;

use caspar_onair::{Event, Player};
use caspar_playout::media::movie::MovieCommand;
use caspar_rundown::{ActionSource, Host, ItemId, PlayoutType, Rundown, TriggerBanks};
use common::*;

const PLAY_A: &str = "main: PLAY 1-10 \"a\" CUT 0 Linear RIGHT   ";

/// [`FakeHost`] with Settings > preview channel 2 on every server.
struct PreviewHost;

impl Host for PreviewHost {
    fn preview_channel(&self, _: &str) -> i32 {
        2
    }
    fn is_channel_locked(&self, device: &str, channel: i32) -> bool {
        FakeHost.is_channel_locked(device, channel)
    }
    fn in_library(&self, device: &str, name: &str) -> bool {
        FakeHost.in_library(device, name)
    }
    fn is_caspar_device(&self, device: &str) -> bool {
        FakeHost.is_caspar_device(device)
    }
    fn show_last_action(&self) -> bool {
        FakeHost.show_last_action()
    }
    fn active_indicator_per_channel(&self) -> bool {
        FakeHost.active_indicator_per_channel()
    }
    fn autostep_mode(&self) -> bool {
        FakeHost.autostep_mode()
    }
    fn time_of_day_ms(&self) -> u32 {
        FakeHost.time_of_day_ms()
    }
}

fn player_with(
    items: Vec<caspar_rundown::Item<TestCommand>>,
) -> (Player<TestCommand>, Vec<ItemId>) {
    let mut player = Player::new(Rundown::new(TriggerBanks::new()));
    let ids = items
        .into_iter()
        .map(|item| {
            let is_group = item.is_group();
            let tree = player.rundown_mut().tree_mut();
            let id = tree.append(None, item);
            if is_group {
                tree.node_mut(id).expanded = true;
            }
            id
        })
        .collect();
    (player, ids)
}

fn sent(events: &[Event]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Send { command, .. } if is_reset(command) => None,
            Event::Send { device, command } => Some(format!("{device}: {command}")),
            _ => None,
        })
        .collect()
}

/// Runs every timer due up to `until`, returning what was sent.
fn run_until(player: &mut Player<TestCommand>, env: &FakeEnv, until: u64) -> Vec<(u64, String)> {
    let mut out = Vec::new();
    while let Some(due) = player.next_deadline().filter(|&due| due <= until) {
        let events = player.poll(&FakeHost, env, due);
        out.extend(sent(&events).into_iter().map(|s| (due, s)));
    }
    out
}

/// `RundownTreeWidget`: an item previewed on the preview channel and then
/// played clears the preview layer it lit (`CLEAR 2-10`) with the play.
#[test]
fn playing_a_previewed_item_clears_its_preview_layer() {
    let env = FakeEnv::new();
    let (mut player, ids) = player_with(vec![movie("a", |_| {})]);
    let a = ids[0];
    let preview = player.execute(
        &PreviewHost,
        &env,
        0,
        PlayoutType::Preview,
        ActionSource::KeyPress,
        Some(a),
        false,
    );
    assert!(
        !sent(&preview).iter().any(|s| s.contains("CLEAR")),
        "{preview:?}"
    );
    let play = sent(&player.execute(
        &PreviewHost,
        &env,
        0,
        PlayoutType::PlayNow,
        ActionSource::KeyPress,
        Some(a),
        false,
    ));
    assert!(play.contains(&PLAY_A.to_string()), "{play:?}");
    assert!(play.contains(&"main: CLEAR 2-10".to_string()), "{play:?}");

    // Played again without a preview in between: nothing to clear.
    let again = sent(&player.execute(
        &PreviewHost,
        &env,
        0,
        PlayoutType::PlayNow,
        ActionSource::KeyPress,
        Some(a),
        false,
    ));
    assert!(!again.iter().any(|s| s.contains("CLEAR")), "{again:?}");
}

/// `executePlay` called on a row (the mixer preview's path) plays it,
/// past the playout switch; an id that is not a row sends nothing.
#[test]
fn execute_play_plays_the_row() {
    let env = FakeEnv::new();
    let (mut player, ids) = player_with(vec![movie("a", |_| {}), movie("gone", |_| {})]);
    let events = player.execute_play(&FakeHost, &env, 0, ids[0]);
    assert_eq!(sent(&events), [PLAY_A]);
    player.rundown_mut().tree_mut().remove(ids[1]);
    assert!(player.execute_play(&FakeHost, &env, 0, ids[1]).is_empty());
}

/// The Inspector's Auto-Loop box: ticking it starts the countdown and the
/// row plays when it runs out; clearing it stops the loop.
#[test]
fn the_inspectors_auto_loop_box_starts_and_stops_the_loop() {
    let env = FakeEnv::new();
    let (mut player, ids) = player_with(vec![movie("a", |c| c.auto_loop_delay = 2)]);
    let a = ids[0];
    if let Some(caspar_onair::PlayItem::Movie(movie)) =
        &mut player.rundown_mut().tree_mut().command_mut(a).play
    {
        movie.command.auto_loop = true;
    }
    player.auto_loop_changed(&FakeHost, &env, 0, a, true);
    assert!(player.engine().auto_loop_active(a));
    assert_eq!(
        run_until(&mut player, &env, 2500),
        [(2000, PLAY_A.to_string())]
    );

    if let Some(caspar_onair::PlayItem::Movie(movie)) =
        &mut player.rundown_mut().tree_mut().command_mut(a).play
    {
        movie.command.auto_loop = false;
    }
    player.auto_loop_changed(&FakeHost, &env, 2500, a, false);
    assert!(!player.engine().auto_loop_active(a));
    assert_eq!(run_until(&mut player, &env, 20_000), []);
}

/// `channelCleared` from another rundown on the row's layer, and
/// `stopAllAutoLoops`, both end a running loop: nothing plays again.
#[test]
fn a_cleared_channel_or_stop_all_auto_loops_ends_the_loop() {
    let env = FakeEnv::new();
    let looping = |c: &mut MovieCommand| {
        c.auto_loop = true;
        c.auto_loop_delay = 1;
    };

    let (mut player, ids) = player_with(vec![movie("a", looping)]);
    let a = ids[0];
    player.execute(
        &FakeHost,
        &env,
        0,
        PlayoutType::PlayNow,
        ActionSource::KeyPress,
        Some(a),
        false,
    );
    assert!(player.engine().auto_loop_active(a));
    // Another layer on the channel leaves it running.
    player.channel_cleared("main", 1, 20);
    assert!(player.engine().auto_loop_active(a));
    player.channel_cleared("main", 1, 10);
    assert!(!player.engine().auto_loop_active(a));
    assert_eq!(run_until(&mut player, &env, 10_000), []);

    let (mut player, ids) = player_with(vec![movie("a", looping)]);
    let a = ids[0];
    player.execute(
        &FakeHost,
        &env,
        0,
        PlayoutType::PlayNow,
        ActionSource::KeyPress,
        Some(a),
        false,
    );
    player.stop_all_auto_loops();
    assert!(!player.engine().auto_loop_active(a));
    assert_eq!(run_until(&mut player, &env, 10_000), []);
}

/// A group disabled while its Auto-Loop counts down (Ctrl+D, the
/// Inspector's Disabled box: `setRundownDisabled(true)`) stops its loop at
/// once, and nothing plays again.
#[test]
fn a_group_disabled_during_its_loop_stops_the_loop_at_once() {
    let env = FakeEnv::new();
    let (mut player, ids) = player_with(vec![group("G", |_, item| {
        item.auto_loop = true;
        item.auto_loop_delay = 2;
    })]);
    let g = ids[0];
    player
        .rundown_mut()
        .tree_mut()
        .append(Some(g), movie("a", |_| {}));
    player.execute(
        &FakeHost,
        &env,
        0,
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(g),
        false,
    );
    assert_eq!(run_until(&mut player, &env, 1), [(0, PLAY_A.to_string())]);
    assert!(player.engine().auto_loop_active(g));

    player.rundown_mut().set_item_disabled(g, true);
    let events = player.settle(&FakeHost, &env, 1000);
    assert_eq!(sent(&events), Vec::<String>::new());
    assert!(!player.engine().auto_loop_active(g));
    assert_eq!(player.next_deadline(), None);
    assert_eq!(run_until(&mut player, &env, 10_000), []);
}
