//! A rundown playing, with a counted clock: which commands go to which
//! server, in which order, at which millisecond.

mod common;

use caspar_onair::{Event, Output, PlayItem, Player};
use caspar_playout::control::stop_auto_loops::StopAutoLoopsItem;
use caspar_playout::control::ItemBase;
use caspar_rundown::{
    ActionSource, Effect, Item, ItemId, PasteOptions, Place, PlayoutType, Rundown, RundownCommand,
    TriggerBanks,
};
use common::*;

type Timeline = Vec<(u64, String)>;

struct Stage {
    player: Player<TestCommand>,
    /// The client side the rundown asks; no preview channels unless a test
    /// says otherwise.
    host: Box<dyn caspar_rundown::Host>,
    env: FakeEnv,
    now: u64,
    /// Every command, as "device: text", with the time it was sent.
    sent: Timeline,
    /// Everything else that came out.
    other: Vec<(u64, Event)>,
}

impl Stage {
    fn new(env: FakeEnv) -> Self {
        Stage {
            player: Player::new(Rundown::new(TriggerBanks::new())),
            host: Box::new(FakeHost),
            env,
            now: 0,
            sent: Vec::new(),
            other: Vec::new(),
        }
    }

    fn add(&mut self, parent: Option<ItemId>, item: Item<TestCommand>) -> ItemId {
        let is_group = item.is_group();
        let tree = self.player.rundown_mut().tree_mut();
        let id = tree.append(parent, item);
        if is_group {
            tree.node_mut(id).expanded = true;
        }
        id
    }

    fn record(&mut self, events: Vec<Event>) {
        for event in events {
            match event {
                Event::Send { command, .. } if is_reset(&command) => {}
                Event::Send { device, command } => {
                    self.sent.push((self.now, format!("{device}: {command}")))
                }
                other => self.other.push((self.now, other)),
            }
        }
    }

    fn press(&mut self, playout: PlayoutType, item: ItemId) {
        let events = self.player.execute(
            &*self.host,
            &self.env,
            self.now,
            playout,
            ActionSource::KeyPress,
            Some(item),
            false,
        );
        self.record(events);
    }

    /// Lets time pass until `until`, running every timer when it is due.
    fn run_until(&mut self, until: u64) {
        while let Some(due) = self.player.next_deadline().filter(|&due| due <= until) {
            self.now = self.now.max(due);
            let events = self.player.poll(&*self.host, &self.env, self.now);
            self.record(events);
        }
        self.now = until;
    }

    fn take_sent(&mut self) -> Timeline {
        std::mem::take(&mut self.sent)
    }

    fn countdowns(&self) -> Vec<(u64, i32, bool)> {
        self.other
            .iter()
            .filter_map(|(at, event)| match event {
                Event::Item(Output::AutoLoopCountdown(c)) => Some((*at, c.remaining, c.active)),
                _ => None,
            })
            .collect()
    }
}

fn timeline(entries: &[(u64, &str)]) -> Timeline {
    entries
        .iter()
        .map(|(at, text)| (*at, text.to_string()))
        .collect()
}

const PLAY_A: &str = "PLAY 1-10 \"a\" CUT 0 Linear RIGHT   ";

// difference: onair/delay-0-not-now
#[test]
fn a_group_schedules_all_its_items_and_then_they_play_in_rundown_order() {
    let mut stage = Stage::new(FakeEnv::new().with_shadow("backup", true));
    let g = stage.add(None, group("G", |_, _| {}));
    stage.add(Some(g), movie("a", |_| {}));
    stage.add(Some(g), movie("b", |c| c.delay = 100));
    stage.add(Some(g), template("c", |c| c.duration = 500));

    stage.press(PlayoutType::Play, g);
    // A delay of 0 is still a timer: nothing goes out inside the key press.
    assert_eq!(stage.take_sent(), []);
    assert_eq!(stage.player.next_deadline(), Some(0));

    stage.run_until(5000);
    assert_eq!(
        stage.take_sent(),
        timeline(&[
            (0, "main: PLAY 1-10 \"a\" CUT 0 Linear RIGHT   "),
            (0, "backup: PLAY 1-10 \"a\" CUT 0 Linear RIGHT   "),
            (
                0,
                "main: CG 1-20 ADD 1 \"c\" 1 \"<templateData></templateData>\""
            ),
            (
                0,
                "backup: CG 1-20 ADD 1 \"c\" 1 \"<templateData></templateData>\""
            ),
            (100, "main: PLAY 1-10 \"b\" CUT 0 Linear RIGHT   "),
            (100, "backup: PLAY 1-10 \"b\" CUT 0 Linear RIGHT   "),
            (500, "main: CG 1-20 STOP 1"),
            (500, "backup: CG 1-20 STOP 1"),
        ])
    );
    assert_eq!(stage.player.next_deadline(), None);
}

// difference: onair/every-command-offered-every-shadow
// difference: onair/servers-settings-read-again-every-command
#[test]
fn only_connected_servers_are_sent_to_and_a_shadow_does_not_need_the_primary() {
    let env = FakeEnv::new()
        .with_shadow("down", false)
        .with_shadow("backup", true);
    env.targets.borrow_mut().primary.as_mut().unwrap().connected = false;
    let mut stage = Stage::new(env);
    let a = stage.add(None, movie("a", |_| {}));
    stage.press(PlayoutType::PlayNow, a);
    assert_eq!(
        stage.take_sent(),
        timeline(&[(0, &format!("backup: {PLAY_A}"))])
    );

    // The servers are asked again at every command: one that has come back
    // is sent to from then on.
    stage
        .env
        .targets
        .borrow_mut()
        .primary
        .as_mut()
        .unwrap()
        .connected = true;
    stage.now = 10;
    stage.press(PlayoutType::Stop, a);
    assert_eq!(
        stage.take_sent(),
        timeline(&[(10, "main: STOP 1-10"), (10, "backup: STOP 1-10")])
    );
}

// difference: onair/every-command-offered-every-shadow
#[test]
fn a_server_that_is_its_own_shadow_gets_every_command_twice() {
    let mut stage = Stage::new(FakeEnv::new().with_shadow(SERVER, true));
    let a = stage.add(None, movie("a", |_| {}));
    stage.press(PlayoutType::PlayNow, a);
    assert_eq!(
        stage.take_sent(),
        timeline(&[
            (0, &format!("main: {PLAY_A}")),
            (0, &format!("main: {PLAY_A}"))
        ])
    );
}

// difference: onair/stop-due-delay-duration-after-item
// difference: onair/frames-converted-channel-s-rate-truncated
#[test]
fn delay_and_duration_are_counted_in_frames_of_the_items_channel() {
    let mut stage = Stage::new(FakeEnv::new().frames());
    let pal = stage.add(
        None,
        movie("a", |c| {
            c.delay = 25;
            c.duration = 50;
        }),
    );
    let ntsc = stage.add(
        None,
        movie("n", |c| {
            c.channel = 2;
            c.delay = 30;
        }),
    );
    stage.press(PlayoutType::Play, pal);
    stage.press(PlayoutType::Play, ntsc);
    stage.run_until(10_000);
    assert_eq!(
        stage.take_sent(),
        timeline(&[
            (1000, &format!("main: {PLAY_A}")),
            // 30 frames of a 29.97 channel, at the 29 the scheduler is given.
            (1034, "main: PLAY 2-10 \"n\" CUT 0 Linear RIGHT   "),
            (3000, "main: STOP 1-10"),
        ])
    );
}

// difference: onair/scheduler-reads-delaytype-durationunit-when-called
#[test]
fn the_units_are_read_when_the_item_is_scheduled() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(None, movie("a", |c| c.delay = 25));
    stage.press(PlayoutType::Play, a);
    // Changing the setting afterwards does not move a timer that is running.
    stage.env.settings.borrow_mut().delay_type = "Frames".into();
    stage.run_until(500);
    assert_eq!(
        stage.take_sent(),
        timeline(&[(25, &format!("main: {PLAY_A}"))])
    );
    stage.press(PlayoutType::Play, a);
    stage.run_until(5000);
    assert_eq!(
        stage.take_sent(),
        timeline(&[(1500, &format!("main: {PLAY_A}"))])
    );
}

#[test]
fn an_item_on_a_channel_the_server_does_not_have_is_not_scheduled() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(None, movie("a", |c| c.channel = 3));
    stage.press(PlayoutType::Play, a);
    assert_eq!(stage.player.next_deadline(), None);
    // Play Now does not go through the scheduler and is sent regardless.
    stage.press(PlayoutType::PlayNow, a);
    assert_eq!(stage.take_sent().len(), 1);
}

#[test]
fn stop_cancels_a_play_that_was_waiting() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(
        None,
        movie("a", |c| {
            c.delay = 400;
            c.duration = 400;
        }),
    );
    stage.press(PlayoutType::Play, a);
    stage.run_until(200);
    stage.press(PlayoutType::Stop, a);
    stage.run_until(5000);
    assert_eq!(stage.take_sent(), timeline(&[(200, "main: STOP 1-10")]));
}

#[test]
fn playing_again_restarts_the_delay_and_drops_the_old_stop() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(
        None,
        movie("a", |c| {
            c.delay = 100;
            c.duration = 300;
        }),
    );
    stage.press(PlayoutType::Play, a);
    stage.run_until(250);
    stage.press(PlayoutType::Play, a);
    stage.run_until(5000);
    assert_eq!(
        stage.take_sent(),
        timeline(&[
            (100, &format!("main: {PLAY_A}")),
            (350, &format!("main: {PLAY_A}")),
            (650, "main: STOP 1-10"),
        ])
    );
}

// difference: onair/cleardelayedcommands-differs-per-item-type
#[test]
fn clear_delayed_commands_drops_what_was_waiting_and_sends_nothing() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(
        None,
        movie("a", |c| {
            c.delay = 400;
            c.duration = 400;
            c.auto_loop = true;
        }),
    );
    stage.press(PlayoutType::Play, a);
    let events = stage.player.clear_delayed_commands(&stage.env, 100, a);
    assert_eq!(events, []);
    assert_eq!(stage.player.next_deadline(), None);
    stage.run_until(5000);
    assert_eq!(stage.take_sent(), []);
}

#[test]
fn a_row_that_is_removed_takes_its_timers_with_it() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(None, movie("a", |c| c.delay = 400));
    let b = stage.add(None, movie("b", |c| c.delay = 500));
    stage.press(PlayoutType::Play, a);
    stage.press(PlayoutType::Play, b);
    stage.player.rundown_mut().select(Some(a), &[a]);
    stage.player.rundown_mut().remove_selected_items();
    let events = stage.player.settle(&FakeHost, &stage.env, 100);
    assert!(events.contains(&Event::Rundown(Effect::StructureChanged)));
    assert!(!stage.player.engine().contains(a));
    stage.run_until(5000);
    assert_eq!(
        stage.take_sent(),
        timeline(&[(500, "main: PLAY 1-10 \"b\" CUT 0 Linear RIGHT   ")])
    );
}

/// A drag that moves rows pastes copies at the drop and then removes the
/// dragged rows. The removed row's loop must not keep playing.
#[test]
fn a_row_moved_by_drag_takes_its_auto_loop_with_it() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(
        None,
        movie("a", |c| {
            c.auto_loop = true;
            c.auto_loop_delay = 2;
        }),
    );
    stage.add(None, movie("b", |_| {}));
    stage.press(PlayoutType::PlayNow, a);
    stage.run_until(1000);
    assert!(stage.player.engine().auto_loop_active(a));

    let rundown = stage.player.rundown_mut();
    rundown.select(Some(a), &[a]);
    let clip = rundown.copy_selected_items();
    let dragged = rundown.selected().to_vec();
    rundown.paste(&clip.items, Place::AfterCurrent, PasteOptions::default());
    rundown.remove_dragged_rows(&dragged);
    let events = stage.player.settle(&FakeHost, &stage.env, 1000);
    assert!(events.contains(&Event::Rundown(Effect::StructureChanged)));
    assert!(!stage.player.engine().contains(a));

    stage.run_until(20_000);
    assert_eq!(
        stage.take_sent(),
        timeline(&[(0, &format!("main: {PLAY_A}"))])
    );
    assert_eq!(stage.player.next_deadline(), None);
}

/// Reload and Versions Put Back empty the rundown with `remove_all_items`.
/// A Duration STOP that was waiting must not fire afterwards.
#[test]
fn removing_all_items_drops_a_pending_duration_stop() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(None, movie("a", |c| c.duration = 500));
    stage.press(PlayoutType::Play, a);
    stage.run_until(100);
    stage.player.rundown_mut().remove_all_items();
    let events = stage.player.settle(&FakeHost, &stage.env, 100);
    assert!(events.contains(&Event::Rundown(Effect::StructureChanged)));
    assert!(!stage.player.engine().contains(a));

    stage.run_until(5000);
    assert_eq!(
        stage.take_sent(),
        timeline(&[(0, &format!("main: {PLAY_A}"))])
    );
    assert_eq!(stage.player.next_deadline(), None);
}

#[test]
fn stills_with_autoplay_hand_over_when_their_duration_ends() {
    let mut stage = Stage::new(FakeEnv::new().with_shadow("backup", true));
    let g = stage.add(None, group("G", |b, _| b.auto_play = true));
    stage.add(
        Some(g),
        still("one", |c| {
            c.duration = 2000;
            c.auto_play = true;
        }),
    );
    stage.add(
        Some(g),
        still("two", |c| {
            c.duration = 1000;
            c.auto_play = true;
            c.delay = 40;
        }),
    );
    stage.add(
        Some(g),
        still("three", |c| {
            c.duration = 500;
            c.auto_play = true;
        }),
    );
    stage.press(PlayoutType::Play, g);
    stage.run_until(60_000);
    // No STOP between them: each still is replaced by the next one's own
    // transition, and the last stays up.
    assert_eq!(
        stage.take_sent(),
        timeline(&[
            (0, "main: PLAY 1-10 \"one\" CUT 0 Linear RIGHT"),
            (0, "backup: PLAY 1-10 \"one\" CUT 0 Linear RIGHT"),
            (2040, "main: PLAY 1-10 \"two\" CUT 0 Linear RIGHT"),
            (2040, "backup: PLAY 1-10 \"two\" CUT 0 Linear RIGHT"),
            (3040, "main: PLAY 1-10 \"three\" CUT 0 Linear RIGHT"),
            (3040, "backup: PLAY 1-10 \"three\" CUT 0 Linear RIGHT"),
        ])
    );
    assert_eq!(stage.player.next_deadline(), None);
}

// difference: onair/timer-started-another-timer-s-slot
#[test]
fn a_hand_over_schedules_the_next_item_for_the_next_pass_of_the_same_moment() {
    let mut stage = Stage::new(FakeEnv::new());
    let g = stage.add(None, group("G", |b, _| b.auto_play = true));
    stage.add(
        Some(g),
        still("one", |c| {
            c.duration = 1000;
            c.auto_play = true;
        }),
    );
    stage.add(
        Some(g),
        still("two", |c| {
            c.duration = 1000;
            c.auto_play = true;
        }),
    );
    stage.press(PlayoutType::Play, g);
    stage.run_until(999);
    assert_eq!(stage.take_sent().len(), 1);
    // The first still's stop timer starts the second's play timer with
    // nothing to wait for. Qt serves a timer started during a pass of the
    // event loop in the next pass; so the pass that ends the first still
    // sends nothing, and the next one, in the same millisecond, plays the
    // second.
    let events = stage.player.poll(&FakeHost, &stage.env, 1000);
    assert_eq!(caspar_onair::player::sent(&events), []);
    assert_eq!(stage.player.next_deadline(), Some(1000));
    let events = stage.player.poll(&FakeHost, &stage.env, 1000);
    assert_eq!(
        caspar_onair::player::sent(&events),
        [
            ("main", "MIXER 1-10 CLEAR"),
            ("main", "PLAY 1-10 \"two\" CUT 0 Linear RIGHT")
        ]
    );
}

#[test]
fn movies_with_autoplay_follow_what_the_server_reports() {
    use caspar_onair::MovieOscMessage as M;
    let mut stage = Stage::new(FakeEnv::new());
    let g = stage.add(None, group("G", |b, _| b.auto_play = true));
    let a = stage.add(Some(g), movie("a", |c| c.auto_play = true));
    let b = stage.add(Some(g), movie("b", |c| c.auto_play = true));
    stage.add(
        Some(g),
        still("d", |c| {
            c.duration = 500;
            c.auto_play = true;
        }),
    );
    stage.add(
        Some(g),
        still("e", |c| {
            c.duration = 300;
            c.auto_play = true;
        }),
    );
    let report = |stage: &mut Stage, item: ItemId, name: &str, time: f64| {
        for message in [
            M::Clip {
                clip_in: 0.0,
                length: 10.0,
            },
            M::FramesPerSecond(25.0),
            M::Time { time, total: 10.0 },
            M::Name(format!("{name}.mov")),
        ] {
            let events = stage
                .player
                .movie_osc(&FakeHost, &stage.env, stage.now, item, message);
            stage.record(events);
        }
    };

    stage.press(PlayoutType::Play, g);
    // A movie with AutoPlay is played at once, not through its delay timer.
    assert_eq!(
        stage.take_sent(),
        timeline(&[(0, &format!("main: {PLAY_A}"))])
    );

    // The server shows it running: the next movie is loaded behind it.
    stage.run_until(40);
    report(&mut stage, a, "a", 0.04);
    assert_eq!(
        stage.take_sent(),
        timeline(&[(40, "main: LOADBG 1-10 \"b\" CUT 0 Linear RIGHT    AUTO")])
    );
    // Later reports from the first movie change nothing.
    stage.run_until(9950);
    report(&mut stage, a, "a", 9.95);
    assert_eq!(stage.take_sent(), []);

    // The second movie runs. A still cannot be loaded behind a movie, so the
    // movie is asked to say when it is about to end...
    stage.run_until(10_000);
    report(&mut stage, b, "b", 0.04);
    stage.run_until(19_000);
    report(&mut stage, b, "b", 9.0);
    assert_eq!(stage.take_sent(), []);
    // ...which is two frames before its end.
    stage.run_until(19_930);
    report(&mut stage, b, "b", 9.93);
    stage.run_until(30_000);
    assert_eq!(
        stage.take_sent(),
        timeline(&[
            (19_930, "main: PLAY 1-10 \"d\" CUT 0 Linear RIGHT"),
            (20_430, "main: PLAY 1-10 \"e\" CUT 0 Linear RIGHT"),
        ])
    );
}

// difference: onair/auto-loop-ticks-exactly-once-second
#[test]
fn an_auto_loop_plays_the_item_again_every_delay_until_it_is_stopped() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(
        None,
        movie("a", |c| {
            c.auto_loop = true;
            c.auto_loop_delay = 2;
        }),
    );
    stage.press(PlayoutType::PlayNow, a);
    stage.run_until(4500);
    assert_eq!(
        stage.take_sent(),
        timeline(&[
            (0, &format!("main: {PLAY_A}")),
            (2000, &format!("main: {PLAY_A}")),
            (4000, &format!("main: {PLAY_A}")),
        ])
    );
    assert_eq!(
        stage.countdowns(),
        [
            (0, 2, true),
            (1000, 1, true),
            (2000, 2, true),
            (3000, 1, true),
            (4000, 2, true)
        ]
    );
    assert!(stage.player.engine().auto_loop_active(a));

    stage.press(PlayoutType::Stop, a);
    stage.run_until(20_000);
    assert_eq!(stage.take_sent(), timeline(&[(4500, "main: STOP 1-10")]));
    assert_eq!(stage.countdowns().last(), Some(&(4500, 0, false)));
    assert_eq!(stage.player.next_deadline(), None);
}

/// The rundown's context menu: Enable Auto-Loop on a row that is not
/// playing starts its countdown at once (`autoLoopChanged` ->
/// `restartCountdown`); a new delay is taken at the next restart; switching
/// it off stops the countdown.
// difference: onair/auto-loop-ticks-exactly-once-second
#[test]
fn the_context_menus_auto_loop_entries_reach_the_rows_loop() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(None, movie("a", |c| c.auto_loop_delay = 2));
    stage.player.rundown_mut().select(Some(a), &[a]);

    stage.player.rundown_mut().set_selected_auto_loop(true);
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    assert!(stage.player.engine().auto_loop_active(a));
    stage.run_until(2500);
    assert_eq!(
        stage.take_sent(),
        timeline(&[(2000, &format!("main: {PLAY_A}"))])
    );

    // Every 5 seconds: the running count goes on, the next one is 5 s.
    stage.player.rundown_mut().set_selected_auto_loop_delay(5);
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    stage.run_until(9500);
    assert_eq!(
        stage.take_sent(),
        timeline(&[
            (4000, &format!("main: {PLAY_A}")),
            (9000, &format!("main: {PLAY_A}")),
        ])
    );

    stage.player.rundown_mut().set_selected_auto_loop(false);
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    assert!(!stage.player.engine().auto_loop_active(a));
    stage.run_until(30_000);
    assert_eq!(stage.take_sent(), []);
    assert_eq!(stage.countdowns().last(), Some(&(9500, 0, false)));
}

/// Enable Auto-Loop over a row whose loop is running starts its countdown
/// over, and over a row whose box is ticked but whose loop was stopped
/// starts the loop: the widget's `autoLoopChanged(true)` is
/// `restartCountdown` either way, as the C++ (and the timeline oracle) has it.
#[test]
fn enable_auto_loop_restarts_running_loops_and_starts_stopped_ones() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(None, movie("a", |c| c.auto_loop_delay = 2));
    stage.player.rundown_mut().select(Some(a), &[a]);
    stage.player.rundown_mut().set_selected_auto_loop(true);
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    stage.run_until(1500);

    // Again, half way through the count: the count starts over.
    stage.player.rundown_mut().set_selected_auto_loop(true);
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    assert!(stage.player.engine().auto_loop_active(a));
    stage.run_until(5800);
    assert_eq!(
        stage.take_sent(),
        timeline(&[
            (3500, &format!("main: {PLAY_A}")),
            (5500, &format!("main: {PLAY_A}")),
        ])
    );

    // Stop ends the loop and leaves the box ticked.
    stage.press(PlayoutType::Stop, a);
    stage.run_until(6000);
    stage.take_sent();
    assert!(!stage.player.engine().auto_loop_active(a));
    assert_eq!(
        stage.player.rundown().tree().command(a).auto_loop(),
        Some((true, 2))
    );

    // Enable Auto-Loop on it: the loop starts again.
    stage.player.rundown_mut().set_selected_auto_loop(true);
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    assert!(stage.player.engine().auto_loop_active(a));
    stage.run_until(8500);
    assert_eq!(
        stage.take_sent(),
        timeline(&[(8000, &format!("main: {PLAY_A}"))])
    );
}

// difference: onair/stop-from-duration-timer-does-not
#[test]
fn a_duration_stop_does_not_end_the_loop() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(
        None,
        movie("a", |c| {
            c.duration = 500;
            c.auto_loop = true;
            c.auto_loop_delay = 1;
        }),
    );
    stage.press(PlayoutType::Play, a);
    stage.run_until(1600);
    // The loop's own play does not go through the scheduler, so only the
    // first run is stopped by the duration.
    assert_eq!(
        stage.take_sent(),
        timeline(&[
            (0, &format!("main: {PLAY_A}")),
            (500, "main: STOP 1-10"),
            (1000, &format!("main: {PLAY_A}")),
        ])
    );
}

#[test]
fn a_loop_switched_off_or_an_item_disabled_never_fires_again() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(
        None,
        movie("a", |c| {
            c.auto_loop = true;
            c.auto_loop_delay = 1;
        }),
    );
    stage.press(PlayoutType::PlayNow, a);
    stage.take_sent();
    // The Inspector's box is cleared without the playout layer being told:
    // the gate when the delay runs out reads the command as it is then.
    if let Some(caspar_onair::PlayItem::Movie(movie)) =
        &mut stage.player.rundown_mut().tree_mut().command_mut(a).play
    {
        movie.command.auto_loop = false;
    }
    stage.run_until(5000);
    assert_eq!(stage.take_sent(), []);
    assert_eq!(stage.countdowns().last(), Some(&(1000, 0, false)));
}

#[test]
fn a_groups_auto_loop_plays_the_group_again() {
    let mut stage = Stage::new(FakeEnv::new());
    let g = stage.add(
        None,
        group("G", |_, item| {
            item.auto_loop = true;
            item.auto_loop_delay = 3;
        }),
    );
    stage.add(Some(g), movie("a", |_| {}));
    stage.press(PlayoutType::Play, g);
    stage.run_until(7000);
    assert_eq!(
        stage.take_sent(),
        timeline(&[
            (0, &format!("main: {PLAY_A}")),
            (3000, &format!("main: {PLAY_A}")),
            (6000, &format!("main: {PLAY_A}")),
        ])
    );
    stage.press(PlayoutType::Stop, g);
    stage.run_until(20_000);
    assert_eq!(stage.take_sent(), timeline(&[(7000, "main: STOP 1-10")]));
}

/// Ungroup dissolves the group: its loop goes with it, and the rows that
/// were in it stay but are not played again.
#[test]
fn ungrouping_a_looping_group_ends_its_loop() {
    let mut stage = Stage::new(FakeEnv::new());
    let g = stage.add(
        None,
        group("G", |_, item| {
            item.auto_loop = true;
            item.auto_loop_delay = 3;
        }),
    );
    stage.add(Some(g), movie("a", |_| {}));
    stage.press(PlayoutType::Play, g);
    stage.run_until(1000);
    let rundown = stage.player.rundown_mut();
    rundown.select(Some(g), &[g]);
    rundown.ungroup_items();
    let events = stage.player.settle(&FakeHost, &stage.env, 1000);
    assert!(events.contains(&Event::Rundown(Effect::StructureChanged)));
    assert!(!stage.player.engine().contains(g));
    stage.run_until(20_000);
    assert_eq!(
        stage.take_sent(),
        timeline(&[(0, &format!("main: {PLAY_A}"))])
    );
    assert_eq!(stage.player.next_deadline(), None);
}

/// Move Out of Group on a group's only row leaves the group empty, and an
/// empty group is removed: its loop goes with it.
#[test]
fn moving_the_last_row_out_of_a_looping_group_ends_its_loop() {
    let mut stage = Stage::new(FakeEnv::new());
    let g = stage.add(
        None,
        group("G", |_, item| {
            item.auto_loop = true;
            item.auto_loop_delay = 3;
        }),
    );
    let a = stage.add(Some(g), movie("a", |_| {}));
    stage.press(PlayoutType::Play, g);
    stage.run_until(1000);
    let rundown = stage.player.rundown_mut();
    rundown.select(Some(a), &[a]);
    rundown.move_item_out_of_group();
    assert!(!stage.player.rundown().tree().contains(g));
    let events = stage.player.settle(&FakeHost, &stage.env, 1000);
    assert!(events.contains(&Event::Rundown(Effect::StructureChanged)));
    assert!(!stage.player.engine().contains(g));
    stage.run_until(20_000);
    assert_eq!(
        stage.take_sent(),
        timeline(&[(0, &format!("main: {PLAY_A}"))])
    );
    assert_eq!(stage.player.next_deadline(), None);
}

#[test]
fn clearing_a_channel_stops_the_loops_on_it() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(
        None,
        movie("a", |c| {
            c.auto_loop = true;
            c.auto_loop_delay = 1;
        }),
    );
    let other = stage.add(
        None,
        movie("n", |c| {
            c.channel = 2;
            c.auto_loop = true;
            c.auto_loop_delay = 1;
        }),
    );
    let plain = stage.add(None, movie("p", |_| {}));
    stage.press(PlayoutType::PlayNow, a);
    stage.press(PlayoutType::PlayNow, other);
    stage.take_sent();
    stage.now = 100;
    stage.press(PlayoutType::ClearChannel, plain);
    assert!(!stage.player.engine().auto_loop_active(a));
    assert!(stage.player.engine().auto_loop_active(other));
}

/// `RundownClearOutputWidget::executeClearChannel` /
/// `executeClearVideolayer` fire `channelCleared`: a Clear Output row stops
/// the Auto-Loops on its channel (or layer) of its server, and the event
/// goes on to the other rundowns and the Activity panel.
#[test]
fn a_clear_output_row_stops_the_loops_on_its_channel() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(
        None,
        movie("a", |c| {
            c.auto_loop = true;
            c.auto_loop_delay = 1;
        }),
    );
    let layer20 = stage.add(
        None,
        movie("b", |c| {
            c.videolayer = 20;
            c.auto_loop = true;
            c.auto_loop_delay = 1;
        }),
    );
    let other = stage.add(
        None,
        movie("n", |c| {
            c.channel = 2;
            c.auto_loop = true;
            c.auto_loop_delay = 1;
        }),
    );
    let clear_layer = stage.add(
        None,
        clear_output("clear layer", |c| {
            c.channel = 1;
            c.videolayer = 10;
            c.clear_channel = false;
        }),
    );
    let clear_channel = stage.add(
        None,
        clear_output("clear channel", |c| {
            c.channel = 1;
            c.clear_channel = true;
        }),
    );
    for row in [a, layer20, other] {
        stage.press(PlayoutType::PlayNow, row);
    }
    stage.take_sent();
    stage.now = 100;

    // Clears layer 1-10 only.
    stage.press(PlayoutType::Play, clear_layer);
    stage.run_until(100);
    assert_eq!(stage.take_sent(), timeline(&[(100, "main: CLEAR 1-10")]));
    assert!(!stage.player.engine().auto_loop_active(a));
    assert!(stage.player.engine().auto_loop_active(layer20));
    assert!(stage.player.engine().auto_loop_active(other));
    let cleared = |stage: &Stage| -> Vec<(String, i32, i32)> {
        stage
            .other
            .iter()
            .filter_map(|(_, event)| match event {
                Event::Rundown(Effect::ChannelCleared {
                    device,
                    channel,
                    videolayer,
                }) => Some((device.clone(), *channel, *videolayer)),
                _ => None,
            })
            .collect()
    };
    assert_eq!(cleared(&stage), [("main".to_string(), 1, 10)]);

    // Clears the whole of channel 1.
    stage.press(PlayoutType::Play, clear_channel);
    stage.run_until(200);
    assert!(!stage.player.engine().auto_loop_active(layer20));
    assert!(stage.player.engine().auto_loop_active(other));
    assert_eq!(
        cleared(&stage),
        [("main".to_string(), 1, 10), ("main".to_string(), 1, -1)]
    );
    stage.take_sent();
    stage.run_until(5000);
    assert!(stage
        .take_sent()
        .iter()
        .all(|(_, line)| line.contains("\"n\"")));
}

/// A group's Auto-Loop replays through `executeRundownItem`, which is
/// `executeCommand(Play, KeyPress, item, true)`: `allowPreview` is true, so
/// it goes to the preview channel only while `shouldPreviewRedirect()`
/// holds (PVW toggle, preview modifier), and to program otherwise.
#[test]
fn a_groups_auto_loop_replays_on_program_unless_preview_is_asked() {
    let mut stage = Stage::new(FakeEnv::new());
    stage.host = Box::new(PreviewHost(9));
    let g = stage.add(
        None,
        group("G", |_, item| {
            item.auto_loop = true;
            item.auto_loop_delay = 3;
        }),
    );
    let a = stage.add(Some(g), movie("a", |_| {}));
    stage.press(PlayoutType::Play, g);
    stage.run_until(3500);
    assert_eq!(
        stage.take_sent(),
        timeline(&[
            (0, &format!("main: {PLAY_A}")),
            (3000, &format!("main: {PLAY_A}")),
        ])
    );
    // The replay left the rows on program (`clearChannelOverride`); it used
    // to set the preview channel's override on them.
    assert_eq!(stage.player.rundown().tree().command(a).channel(), 1);
    assert_eq!(stage.player.rundown().tree().command(g).channel(), 1);

    // The PVW toggle is on (or the modifier held) when the loop runs out:
    // the replay takes the preview channel (`setChannelOverride(9)`).
    stage.player.set_preview_redirect(true);
    stage.run_until(6500);
    assert_eq!(stage.player.rundown().tree().command(a).channel(), 9);
}

/// Ctrl+D (`toggleDisableSelectedItems`) on a looping row: `disabledChanged`
/// reaches its widget, whose `setRundownDisabled(true)` stops the loop.
#[test]
fn disabling_a_looping_row_stops_its_loop() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(
        None,
        movie("a", |c| {
            c.auto_loop = true;
            c.auto_loop_delay = 1;
        }),
    );
    stage.press(PlayoutType::PlayNow, a);
    stage.take_sent();
    assert!(stage.player.engine().auto_loop_active(a));
    stage.now = 500;
    stage.player.rundown_mut().select(Some(a), &[a]);
    stage.player.rundown_mut().toggle_disable_selected_items();
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    assert!(stage.player.rundown().tree().command(a).disabled());
    assert!(!stage.player.engine().auto_loop_active(a));
    assert_eq!(stage.countdowns().last(), Some(&(500, 0, false)));
    stage.run_until(5000);
    assert_eq!(stage.take_sent(), []);

    // Enabling it again does not restart anything.
    stage.player.rundown_mut().toggle_disable_selected_items();
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    assert!(!stage.player.engine().auto_loop_active(a));
}

/// Ctrl+D on a looping group: `RundownGroupWidget::setRundownDisabled`
/// stops the group's loop and cascades `setRundownDisabled(true)` to its
/// rows, whose loops stop too; their own Disabled flag is left alone.
#[test]
fn disabling_a_looping_group_stops_its_loop_and_its_rows_loops() {
    let mut stage = Stage::new(FakeEnv::new());
    let g = stage.add(
        None,
        group("G", |_, item| {
            item.auto_loop = true;
            item.auto_loop_delay = 3;
        }),
    );
    let a = stage.add(
        Some(g),
        movie("a", |c| {
            c.auto_loop = true;
            c.auto_loop_delay = 1;
        }),
    );
    stage.press(PlayoutType::Play, g);
    stage.run_until(500);
    stage.take_sent();
    assert!(stage.player.engine().auto_loop_active(g));
    assert!(stage.player.engine().auto_loop_active(a));

    stage.player.rundown_mut().select(Some(g), &[g]);
    stage.player.rundown_mut().toggle_disable_selected_items();
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    assert!(!stage.player.engine().auto_loop_active(g));
    assert!(!stage.player.engine().auto_loop_active(a));
    assert!(!stage.player.rundown().tree().command(a).disabled());
    stage.run_until(20_000);
    assert_eq!(stage.take_sent(), []);
}

/// `RundownGroupWidget`'s `channelCleared` handler: a group's loop stops
/// when the channel matches and the clear is the whole channel or the
/// group's own layer (the code, not its "match on channel only" comment).
#[test]
fn a_layer_clear_stops_a_groups_loop_only_on_its_own_layer() {
    let mut stage = Stage::new(FakeEnv::new());
    let g = stage.add(
        None,
        group("G", |basic, item| {
            basic.channel = 1;
            basic.videolayer = 10;
            item.auto_loop = true;
            item.auto_loop_delay = 3;
        }),
    );
    stage.add(Some(g), movie("a", |_| {}));
    stage.press(PlayoutType::Play, g);
    stage.run_until(500);
    assert!(stage.player.engine().auto_loop_active(g));

    stage.player.channel_cleared("main", 1, 20);
    assert!(stage.player.engine().auto_loop_active(g));
    stage.player.channel_cleared("main", 2, -1);
    assert!(stage.player.engine().auto_loop_active(g));
    stage.player.channel_cleared("main", 1, 10);
    assert!(!stage.player.engine().auto_loop_active(g));

    stage.press(PlayoutType::Play, g);
    stage.run_until(1000);
    assert!(stage.player.engine().auto_loop_active(g));
    stage.player.channel_cleared("main", 1, -1);
    assert!(!stage.player.engine().auto_loop_active(g));
}

/// The group's handler also stops on `stopAllAutoLoops`.
#[test]
fn stop_all_auto_loops_stops_a_groups_loop() {
    let mut stage = Stage::new(FakeEnv::new());
    let g = stage.add(
        None,
        group("G", |_, item| {
            item.auto_loop = true;
            item.auto_loop_delay = 3;
        }),
    );
    stage.add(Some(g), movie("a", |_| {}));
    stage.press(PlayoutType::Play, g);
    stage.run_until(500);
    stage.take_sent();
    assert!(stage.player.engine().auto_loop_active(g));
    stage.player.stop_all_auto_loops();
    assert!(!stage.player.engine().auto_loop_active(g));
    stage.run_until(20_000);
    assert_eq!(stage.take_sent(), []);
}

/// `RundownGroupWidget::autoLoopChanged(true)` restarts the countdown
/// whether or not the group is disabled; when it runs out, the `firePlay`
/// gate sees the group disabled and stops, playing nothing.
// difference: onair/auto-loop-starts-when-item-played
#[test]
fn enabling_auto_loop_on_a_disabled_group_counts_down_and_then_stops() {
    let mut stage = Stage::new(FakeEnv::new());
    let g = stage.add(
        None,
        group("G", |basic, item| {
            basic.disabled = true;
            item.disabled = true;
            item.auto_loop_delay = 2;
        }),
    );
    stage.add(Some(g), movie("a", |_| {}));
    stage.player.rundown_mut().select(Some(g), &[g]);
    stage.player.rundown_mut().set_selected_auto_loop(true);
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    assert!(stage.player.engine().auto_loop_active(g));
    assert_eq!(stage.countdowns(), [(0, 2, true)]);
    stage.run_until(10_000);
    assert_eq!(stage.take_sent(), []);
    assert!(!stage.player.engine().auto_loop_active(g));
    assert_eq!(stage.countdowns().last().map(|c| c.2), Some(false));
}

#[test]
fn the_stop_auto_loops_item_stops_every_loop() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(
        None,
        movie("a", |c| {
            c.auto_loop = true;
            c.auto_loop_delay = 1;
        }),
    );
    let panic = stage.add(
        None,
        Item::new(
            "STOPAUTOLOOPS",
            "panic",
            "",
            "",
            TestCommand {
                play: Some(
                    StopAutoLoopsItem {
                        base: ItemBase::default(),
                    }
                    .into(),
                ),
                ..TestCommand::default()
            },
        ),
    );
    stage.press(PlayoutType::PlayNow, a);
    stage.take_sent();
    stage.press(PlayoutType::Play, panic);
    assert!(!stage.player.engine().auto_loop_active(a));
    stage.run_until(5000);
    assert_eq!(stage.take_sent(), []);
}

#[test]
fn used_items_are_marked_when_the_setting_is_on() {
    let mut stage = Stage::new(FakeEnv::new());
    stage.env.settings.borrow_mut().mark_used_items = true;
    let a = stage.add(None, movie("a", |_| {}));
    stage.press(PlayoutType::Play, a);
    assert!(!stage.player.rundown().tree().node(a).used);
    stage.run_until(0);
    assert!(stage.player.rundown().tree().node(a).used);
}

#[test]
fn the_mixer_preview_plays_the_selected_row_even_when_it_is_disabled() {
    use caspar_playout::control::opacity::OpacityItem;
    use caspar_rundown::BasicCommand;

    let mut stage = Stage::new(FakeEnv::new());
    let opacity = OpacityItem {
        base: ItemBase {
            channel: 1,
            videolayer: 10,
            delay: 300,
            duration: 0,
            disabled: true,
        },
        opacity: 0.5,
        transition_duration: 1,
        tween: "Linear".to_string(),
        trigger_on_next: false,
        defer: false,
    };
    let basic = BasicCommand {
        channel: 1,
        videolayer: 10,
        ..BasicCommand::default()
    };
    let item = Item::new(
        "OPACITY",
        "o",
        "o",
        SERVER,
        TestCommand {
            basic,
            play: Some(opacity.into()),
        },
    );
    let o = stage.add(None, item);
    stage.player.rundown_mut().select(Some(o), &[o]);
    // executePlay() is what the scheduler itself calls: no delay applies.
    stage.player.rundown_mut().preview_event();
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    stage.run_until(5000);
    assert_eq!(
        stage.take_sent(),
        timeline(&[(0, "main: MIXER 1-10 OPACITY 0.5 1 Linear ")])
    );
}

#[test]
fn a_pending_invoke_override_is_used_once() {
    let mut stage = Stage::new(FakeEnv::new());
    let t = stage.add(
        None,
        template("t", |c| {
            c.invokes = vec!["label".to_string()];
            c.invoke_hotkey_index = 0;
            c.pending_invoke_override = "once".to_string();
        }),
    );
    stage.press(PlayoutType::Invoke, t);
    stage.now = 100;
    stage.press(PlayoutType::Invoke, t);
    assert_eq!(
        stage.take_sent(),
        timeline(&[
            (0, "main: CG 1-20 INVOKE 1 \"once\""),
            (100, "main: CG 1-20 INVOKE 1 \"label\""),
        ])
    );
}

// difference: onair/frozen-clips-follow-item-s-own
#[test]
fn a_playing_clip_whose_time_stands_still_is_frozen() {
    use caspar_onair::MovieOscMessage as M;
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(None, movie("a", |_| {}));
    let time = |stage: &mut Stage, time: f64| {
        let events = stage.player.movie_osc(
            &FakeHost,
            &stage.env,
            stage.now,
            a,
            M::Time { time, total: 60.0 },
        );
        stage.record(events);
    };
    let frozen = |stage: &Stage| -> Vec<(u64, bool)> {
        stage
            .other
            .iter()
            .filter_map(|(at, event)| match event {
                Event::Item(Output::Frozen { on, channel, .. }) => {
                    assert_eq!(*channel, 1);
                    Some((*at, *on))
                }
                _ => None,
            })
            .collect()
    };
    let name = |stage: &mut Stage, file: &str| {
        let events =
            stage
                .player
                .movie_osc(&FakeHost, &stage.env, stage.now, a, M::Name(file.into()));
        stage.record(events);
    };
    stage.press(PlayoutType::Play, a);
    // Times count once the layer names this item's file.
    stage.run_until(500);
    time(&mut stage, 0.5);
    stage.run_until(4000);
    assert_eq!(frozen(&stage), []);
    name(&mut stage, "A.MOV");
    stage.run_until(1000);
    time(&mut stage, 1.0);
    stage.run_until(2000);
    time(&mut stage, 2.0);
    // The time stops at 2.0: frozen three seconds after it last moved.
    stage.run_until(4999);
    assert_eq!(frozen(&stage), []);
    stage.run_until(5000);
    assert_eq!(frozen(&stage), [(5000, true)]);
    // The same time again changes nothing; it moving clears it at once.
    stage.run_until(6500);
    time(&mut stage, 2.0);
    assert_eq!(frozen(&stage), [(5000, true)]);
    stage.run_until(7000);
    time(&mut stage, 2.04);
    assert_eq!(frozen(&stage), [(5000, true), (7000, false)]);

    // Another file on the layer: this row is not what stands still there.
    stage.run_until(11_000);
    assert_eq!(
        frozen(&stage),
        [(5000, true), (7000, false), (10_000, true)]
    );
    name(&mut stage, "other.mov");
    assert_eq!(
        frozen(&stage),
        [(5000, true), (7000, false), (10_000, true), (11_000, false)]
    );
    time(&mut stage, 5.0);
    stage.run_until(20_000);
    assert_eq!(frozen(&stage).len(), 4);
    name(&mut stage, "a.mov");
    time(&mut stage, 2.08);

    // Paused: the time standing still is not a freeze.
    stage.press(PlayoutType::PauseResume, a);
    stage.run_until(40_000);
    assert_eq!(frozen(&stage).len(), 4);
}

// Decided fix (both clients): Clear Output takes the clip off air, so the
// time standing still after it is not a freeze, and a raised FROZEN goes.
#[test]
fn a_clip_cleared_by_clear_output_is_not_frozen() {
    use caspar_onair::MovieOscMessage as M;
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(None, movie("a", |_| {}));
    let osc = |stage: &mut Stage, message: M| {
        let events = stage
            .player
            .movie_osc(&FakeHost, &stage.env, stage.now, a, message);
        stage.record(events);
    };
    let frozen = |stage: &Stage| -> Vec<(u64, bool)> {
        stage
            .other
            .iter()
            .filter_map(|(at, event)| match event {
                Event::Item(Output::Frozen { on, .. }) => Some((*at, *on)),
                _ => None,
            })
            .collect()
    };
    let clear = |stage: &mut Stage, device: &str, channel: i32, layer: i32| {
        let events = stage.player.channel_cleared(device, channel, layer);
        stage.record(events);
    };
    stage.press(PlayoutType::Play, a);
    osc(&mut stage, M::Name("a.mov".into()));
    stage.run_until(1000);
    osc(
        &mut stage,
        M::Time {
            time: 1.0,
            total: 60.0,
        },
    );
    // Another channel, layer or server clears nothing of this row.
    clear(&mut stage, "other", 1, 10);
    clear(&mut stage, "main", 2, -1);
    clear(&mut stage, "main", 1, 11);
    stage.run_until(4000);
    assert_eq!(frozen(&stage), [(4000, true)]);
    // A raised FROZEN goes with the clear.
    stage.run_until(4500);
    clear(&mut stage, "main", 1, -1);
    assert_eq!(frozen(&stage), [(4000, true), (4500, false)]);
    // The server's last report, sent before the CLEAR, comes in after it
    // (20 ms later on a real 2.4.3): the clip is still off air.
    stage.run_until(4520);
    osc(&mut stage, M::Name("a.mov".into()));
    osc(
        &mut stage,
        M::Time {
            time: 1.04,
            total: 60.0,
        },
    );
    stage.run_until(20_000);
    assert_eq!(frozen(&stage).len(), 2);

    // Played again, then cleared before the time stops: never raised.
    stage.press(PlayoutType::Play, a);
    osc(
        &mut stage,
        M::Time {
            time: 0.04,
            total: 60.0,
        },
    );
    stage.run_until(21_000);
    osc(
        &mut stage,
        M::Time {
            time: 1.0,
            total: 60.0,
        },
    );
    clear(&mut stage, "main", 1, 10);
    stage.run_until(40_000);
    assert_eq!(frozen(&stage).len(), 2);
}

// difference: onair/finished-clip-is-not-frozen
#[test]
fn a_clip_that_ended_on_its_last_frame_is_not_frozen() {
    use caspar_onair::MovieOscMessage as M;
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(None, movie("a", |_| {}));
    let osc = |stage: &mut Stage, message: M| {
        let events = stage
            .player
            .movie_osc(&FakeHost, &stage.env, stage.now, a, message);
        stage.record(events);
    };
    stage.press(PlayoutType::Play, a);
    stage.run_until(500);
    osc(&mut stage, M::Name("a.mov".into()));
    osc(
        &mut stage,
        M::Time {
            time: 59.0,
            total: 60.0,
        },
    );
    stage.run_until(1500);
    osc(
        &mut stage,
        M::Time {
            time: 60.0,
            total: 60.0,
        },
    );
    // The server holds the last frame and goes on reporting it, as a
    // finished clip does: no alarm (FrozenRules::END_MARGIN_SECONDS).
    for at in (1600..20_000).step_by(100) {
        stage.run_until(at);
        osc(&mut stage, M::Name("a.mov".into()));
        osc(
            &mut stage,
            M::Time {
                time: 60.0,
                total: 60.0,
            },
        );
    }
    let frozen = stage
        .other
        .iter()
        .filter(|(_, event)| matches!(event, Event::Item(Output::Frozen { .. })))
        .count();
    assert_eq!(frozen, 0);
}

/// Plays a clip with SEEK 100 LENGTH 250 at 25 fps (in 4 s, out 14 s) in a
/// 60 s file and has the server report `time` from 1.5 s to 20 s, as 2.5 does
/// (`file/time` from the file's start, `file/clip` the in point and length).
fn frozen_alarms_for_trimmed_clip_held_at(time: f64) -> usize {
    use caspar_onair::MovieOscMessage as M;
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(None, movie("a", |_| {}));
    let osc = |stage: &mut Stage, message: M| {
        let events = stage
            .player
            .movie_osc(&FakeHost, &stage.env, stage.now, a, message);
        stage.record(events);
    };
    stage.press(PlayoutType::Play, a);
    stage.run_until(500);
    osc(&mut stage, M::Name("a.mov".into()));
    osc(
        &mut stage,
        M::Clip {
            clip_in: 4.0,
            length: 10.0,
        },
    );
    osc(
        &mut stage,
        M::Time {
            time: time - 1.0,
            total: 60.0,
        },
    );
    for at in (1500..20_000).step_by(100) {
        stage.run_until(at);
        osc(&mut stage, M::Name("a.mov".into()));
        osc(
            &mut stage,
            M::Clip {
                clip_in: 4.0,
                length: 10.0,
            },
        );
        osc(&mut stage, M::Time { time, total: 60.0 });
    }
    stage
        .other
        .iter()
        .filter(|(_, event)| matches!(event, Event::Item(Output::Frozen { on: true, .. })))
        .count()
}

// difference: onair/finished-clip-is-not-frozen
#[test]
fn a_trimmed_clip_that_ended_on_its_out_point_is_not_frozen() {
    // Held at in + length = 14 s, far from the file's 60 s end.
    assert_eq!(frozen_alarms_for_trimmed_clip_held_at(14.0), 0);
    // Stuck half way through the part it plays: still an alarm.
    assert_eq!(frozen_alarms_for_trimmed_clip_held_at(9.0), 1);
}

#[test]
fn the_frozen_clip_alarm_time_comes_from_settings() {
    assert_eq!(caspar_onair::env::frozen_after_ms(""), 3000);
    assert_eq!(caspar_onair::env::frozen_after_ms("0"), 3000);
    assert_eq!(caspar_onair::env::frozen_after_ms("7"), 7000);
    assert_eq!(caspar_onair::env::frozen_after_ms("x"), 3000);
}

// difference: onair/servers-settings-read-again-every-command
#[test]
fn a_shadow_that_connects_between_play_and_stop_gets_the_stop() {
    let mut stage = Stage::new(FakeEnv::new().with_shadow("backup", false));
    let a = stage.add(
        None,
        movie("a", |c| {
            c.delay = 100;
            c.duration = 300;
        }),
    );
    stage.press(PlayoutType::Play, a);
    stage.run_until(200);
    stage.env.targets.borrow_mut().shadows[0].connected = true;
    stage.run_until(5000);
    assert_eq!(
        stage.take_sent(),
        timeline(&[
            (100, &format!("main: {PLAY_A}")),
            (400, "main: STOP 1-10"),
            (400, "backup: STOP 1-10"),
        ])
    );
}

// difference: onair/removed-row-sends-no-loop-ended
#[test]
fn a_removed_row_with_a_running_loop_sends_no_loop_ended() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(
        None,
        movie("a", |c| {
            c.auto_loop = true;
            c.auto_loop_delay = 3;
        }),
    );
    stage.press(PlayoutType::PlayNow, a);
    stage.run_until(1500);
    let before = stage.countdowns();
    stage.take_sent();
    assert!(before.last().is_some_and(|&(_, _, active)| active));
    stage.player.rundown_mut().select(Some(a), &[a]);
    stage.player.rundown_mut().remove_selected_items();
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    stage.run_until(10_000);
    // No countdown at all after the removal, not even an inactive one.
    assert_eq!(stage.countdowns(), before);
    assert_eq!(stage.take_sent(), []);
}

/// Undo and Redo rebuild every row (`restoreFromSnapshot`). In the C++ the
/// new rows read their commands and `setAutoLoop(true)` restarts each
/// looping row's countdown, so the loops go on after an Undo, and undoing an
/// untick brings that loop back. A row that was never playing waits for
/// Play, as an opened rundown does.
// difference: onair/auto-loop-starts-when-item-played
#[test]
fn undo_keeps_running_auto_loops_and_brings_back_an_unticked_one() {
    let mut stage = Stage::new(FakeEnv::new());
    let looping = |c: &mut caspar_playout::media::movie::MovieCommand| {
        c.auto_loop = true;
        c.auto_loop_delay = 2;
    };
    let a = stage.add(None, movie("a", looping));
    let b = stage.add(None, movie("b", looping));
    let idle = stage.add(None, movie("c", looping));
    stage.press(PlayoutType::PlayNow, a);
    stage.press(PlayoutType::PlayNow, b);
    stage.run_until(1500);
    stage.take_sent();

    // Untick b in one undo step: its loop ends.
    let rundown = stage.player.rundown_mut();
    rundown.begin_undo("Auto-Loop");
    rundown.set_item_auto_loop(b, false);
    rundown.end_undo();
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    assert!(!stage.player.engine().auto_loop_active(b));

    // Ctrl+Z: every row is new; a and b loop again from a full delay.
    assert!(stage.player.rundown_mut().undo());
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    let rows = stage.player.rundown().tree().top_level().to_vec();
    assert_eq!(rows.len(), 3);
    assert!(stage.player.engine().auto_loop_active(rows[0]));
    assert!(stage.player.engine().auto_loop_active(rows[1]));
    assert!(!stage.player.engine().auto_loop_active(rows[2]));
    assert!(!stage.player.engine().contains(a));
    let _ = idle;
    stage.run_until(3600);
    let sent = stage.take_sent();
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert!(sent.iter().all(|(at, _)| *at == 3500), "{sent:?}");

    // Ctrl+Y: b's box is cleared again and its loop ends; a keeps looping.
    assert!(stage.player.rundown_mut().redo());
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    let rows = stage.player.rundown().tree().top_level().to_vec();
    assert!(stage.player.engine().auto_loop_active(rows[0]));
    assert!(!stage.player.engine().auto_loop_active(rows[1]));

    // And Ctrl+Z once more brings b back.
    assert!(stage.player.rundown_mut().undo());
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    let rows = stage.player.rundown().tree().top_level().to_vec();
    assert!(stage.player.engine().auto_loop_active(rows[0]));
    assert!(stage.player.engine().auto_loop_active(rows[1]));
    assert!(!stage.player.engine().auto_loop_active(rows[2]));
}

/// Rows `[X, B, A]`: A loops, B has Auto-Loop ticked but was never played.
/// Deleting B and pressing Ctrl+Z must give A its loop back and leave B
/// silent: rows are told apart by who they are, not where they stand
/// (second review on #364).
#[test]
fn undo_of_a_delete_keeps_the_loop_on_its_own_row() {
    let mut stage = Stage::new(FakeEnv::new());
    let looping = |c: &mut caspar_playout::media::movie::MovieCommand| {
        c.auto_loop = true;
        c.auto_loop_delay = 2;
    };
    stage.add(None, movie("x", |_| {}));
    let b = stage.add(None, movie("b", looping));
    let a = stage.add(None, movie("a", looping));
    stage.press(PlayoutType::PlayNow, a);
    stage.run_until(500);
    stage.take_sent();

    stage.player.rundown_mut().select(Some(b), &[b]);
    stage.player.rundown_mut().remove_selected_items();
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    assert!(stage.player.engine().auto_loop_active(a));

    assert!(stage.player.rundown_mut().undo());
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    let rows = stage.player.rundown().tree().top_level().to_vec();
    assert_eq!(rows.len(), 3);
    assert!(
        !stage.player.engine().auto_loop_active(rows[1]),
        "B stays silent"
    );
    assert!(
        stage.player.engine().auto_loop_active(rows[2]),
        "A loops on"
    );
    stage.run_until(10_000);
    let sent = stage.take_sent();
    assert!(!sent.is_empty());
    assert!(
        sent.iter()
            .all(|(_, line)| line == &format!("main: {PLAY_A}")),
        "{sent:?}"
    );
}

/// Move Down then Ctrl+Z: the loop stays with its row wherever it stands.
#[test]
fn undo_of_a_move_keeps_the_loop_on_its_own_row() {
    let mut stage = Stage::new(FakeEnv::new());
    let looping = |c: &mut caspar_playout::media::movie::MovieCommand| {
        c.auto_loop = true;
        c.auto_loop_delay = 2;
    };
    let a = stage.add(None, movie("a", looping));
    stage.add(None, movie("b", looping));
    stage.press(PlayoutType::PlayNow, a);
    stage.run_until(500);
    stage.take_sent();

    stage.player.rundown_mut().select(Some(a), &[a]);
    stage.player.rundown_mut().move_item_down();
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    let rows = stage.player.rundown().tree().top_level().to_vec();
    assert_eq!(rows[1], a, "A moved down");

    assert!(stage.player.rundown_mut().undo());
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    let rows = stage.player.rundown().tree().top_level().to_vec();
    assert!(
        stage.player.engine().auto_loop_active(rows[0]),
        "A, first again, loops"
    );
    assert!(
        !stage.player.engine().auto_loop_active(rows[1]),
        "B was never played"
    );
    stage.run_until(10_000);
    let sent = stage.take_sent();
    assert!(!sent.is_empty());
    assert!(
        sent.iter()
            .all(|(_, line)| line == &format!("main: {PLAY_A}")),
        "{sent:?}"
    );
}

/// Untick a looping row, make another edit, then undo both: the loop comes
/// back, as the C++ row rebuilt with Auto-Loop on restarts it (deep review
/// on #364).
#[test]
fn undoing_an_untick_two_steps_back_still_brings_the_loop_back() {
    let mut stage = Stage::new(FakeEnv::new());
    let b = stage.add(
        None,
        movie("b", |c| {
            c.auto_loop = true;
            c.auto_loop_delay = 2;
        }),
    );
    let other = stage.add(None, movie("x", |_| {}));
    stage.press(PlayoutType::PlayNow, b);
    stage.run_until(500);

    let rundown = stage.player.rundown_mut();
    rundown.begin_undo("Auto-Loop");
    rundown.set_item_auto_loop(b, false);
    rundown.end_undo();
    rundown.begin_undo("Rename");
    rundown.tree_mut().node_mut(other).item.label = "renamed".into();
    rundown.end_undo();
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    assert!(!stage.player.engine().auto_loop_active(b));

    for _ in 0..2 {
        assert!(stage.player.rundown_mut().undo());
        let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
        stage.record(events);
    }
    let rows = stage.player.rundown().tree().top_level().to_vec();
    assert!(
        stage.player.engine().auto_loop_active(rows[0]),
        "B loops again"
    );
}

/// Two undos reach on-air in one batch (two Ctrl+Z repeats in one frame):
/// the looping row still loops after both (deep review on #364).
#[test]
fn two_undos_in_one_batch_keep_the_loop() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(
        None,
        movie("a", |c| {
            c.auto_loop = true;
            c.auto_loop_delay = 2;
        }),
    );
    let x = stage.add(None, movie("x", |_| {}));
    stage.press(PlayoutType::PlayNow, a);
    stage.run_until(500);
    for label in ["one", "two"] {
        let rundown = stage.player.rundown_mut();
        rundown.begin_undo("Rename");
        rundown.tree_mut().node_mut(x).item.label = label.into();
        rundown.end_undo();
    }
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);

    assert!(stage.player.rundown_mut().undo());
    assert!(stage.player.rundown_mut().undo());
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    let rows = stage.player.rundown().tree().top_level().to_vec();
    assert!(
        stage.player.engine().auto_loop_active(rows[0]),
        "A loops on"
    );
}

/// A looping row deleted by mistake and brought back with Ctrl+Z loops
/// again, as the C++ row rebuilt with Auto-Loop on does (deep review on
/// #364).
#[test]
fn undoing_the_delete_of_a_looping_row_restarts_its_loop() {
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(
        None,
        movie("a", |c| {
            c.auto_loop = true;
            c.auto_loop_delay = 2;
        }),
    );
    stage.add(None, movie("x", |_| {}));
    stage.press(PlayoutType::PlayNow, a);
    stage.run_until(500);

    stage.player.rundown_mut().select(Some(a), &[a]);
    stage.player.rundown_mut().remove_selected_items();
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    assert!(!stage.player.engine().contains(a));

    assert!(stage.player.rundown_mut().undo());
    let events = stage.player.settle(&FakeHost, &stage.env, stage.now);
    stage.record(events);
    let rows = stage.player.rundown().tree().top_level().to_vec();
    assert!(
        stage.player.engine().auto_loop_active(rows[0]),
        "A loops again"
    );
}

#[test]
fn a_clip_whose_time_last_moved_at_the_engine_start_is_frozen_too() {
    // The engine's clock starts at 0, so a time heard at 0 ms is a real
    // change, not "never moved".
    use caspar_onair::MovieOscMessage as M;
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(None, movie("a", |_| {}));
    stage.press(PlayoutType::Play, a);
    for message in [
        M::Name("A.MOV".into()),
        M::Time {
            time: 1.0,
            total: 60.0,
        },
    ] {
        let events = stage
            .player
            .movie_osc(&FakeHost, &stage.env, stage.now, a, message);
        stage.record(events);
    }
    assert_eq!(stage.now, 0);
    stage.run_until(3000);
    let frozen: Vec<(u64, bool)> = stage
        .other
        .iter()
        .filter_map(|(at, event)| match event {
            Event::Item(Output::Frozen { on, .. }) => Some((*at, *on)),
            _ => None,
        })
        .collect();
    assert_eq!(frozen, [(3000, true)]);
}

#[test]
fn a_template_with_autoplay_hands_over_once_at_its_duration_stop() {
    let mut stage = Stage::new(FakeEnv::new());
    let g = stage.add(None, group("G", |b, _| b.auto_play = true));
    let t = stage.add(
        Some(g),
        template("lower", |c| {
            c.duration = 1000;
            c.auto_play = true;
        }),
    );
    stage.add(Some(g), still("next", |_| {}));
    stage.press(PlayoutType::Play, g);
    stage.run_until(10_000);
    let sent = stage.take_sent();
    let handed_over = sent
        .iter()
        .filter(|(_, line)| line.contains("\"next\""))
        .count();
    assert_eq!(handed_over, 1, "{sent:?}");
    // The handover leaves the template unarmed and unloaded.
    let Some(PlayItem::Template(template)) = stage.player.engine().item(t) else {
        panic!("a template");
    };
    assert!(!template.send_auto_play && !template.loaded);
}

#[test]
fn a_clip_back_on_its_layer_at_the_same_time_is_watched_again() {
    use caspar_onair::MovieOscMessage as M;
    let mut stage = Stage::new(FakeEnv::new());
    let a = stage.add(None, movie("a", |_| {}));
    stage.press(PlayoutType::Play, a);
    let osc = |stage: &mut Stage, at: u64, message: M| {
        stage.run_until(at);
        let events = stage
            .player
            .movie_osc(&FakeHost, &stage.env, stage.now, a, message);
        stage.record(events);
    };
    osc(&mut stage, 100, M::Name("A.MOV".into()));
    osc(
        &mut stage,
        100,
        M::Time {
            time: 1.0,
            total: 60.0,
        },
    );
    // Another file takes the layer, then this one is back at the same time.
    osc(&mut stage, 500, M::Name("other.mov".into()));
    osc(&mut stage, 600, M::Name("A.MOV".into()));
    osc(
        &mut stage,
        600,
        M::Time {
            time: 1.0,
            total: 60.0,
        },
    );
    stage.run_until(5000);
    let frozen: Vec<(u64, bool)> = stage
        .other
        .iter()
        .filter_map(|(at, event)| match event {
            Event::Item(Output::Frozen { on, .. }) => Some((*at, *on)),
            _ => None,
        })
        .collect();
    assert_eq!(frozen, [(3600, true)]);
}

#[test]
fn another_rundowns_clear_or_stop_all_ends_the_loop_and_says_so() {
    for how in ["clear", "other clear", "stop all"] {
        let mut stage = Stage::new(FakeEnv::new());
        let a = stage.add(
            None,
            movie("a", |c| {
                c.auto_loop = true;
                c.auto_loop_delay = 2;
            }),
        );
        stage.press(PlayoutType::PlayNow, a);
        stage.run_until(1000);
        let events = match how {
            "clear" => stage.player.channel_cleared("main", 1, 10),
            // Another layer: the loop goes on.
            "other clear" => stage.player.channel_cleared("main", 1, 11),
            _ => stage.player.stop_all_auto_loops(),
        };
        stage.record(events);
        stage.run_until(5000);
        let plays = stage
            .take_sent()
            .iter()
            .filter(|(_, line)| line.contains("PLAY"))
            .count();
        if how == "other clear" {
            assert_eq!(plays, 3, "{how}");
            assert!(stage.player.engine().auto_loop_active(a));
        } else {
            assert_eq!(plays, 1, "{how}");
            assert_eq!(stage.countdowns().last(), Some(&(1000, 0, false)), "{how}");
        }
    }
}

#[test]
fn execute_play_plays_at_once_and_executes_are_noted() {
    let mut playout = caspar_onair::Playout::new();
    let mut rundown: Rundown<TestCommand> = Rundown::new(TriggerBanks::new());
    let a = rundown
        .tree_mut()
        .append(None, movie("a", |c| c.delay = 500));
    let env = FakeEnv::new();
    let events = playout.execute_play(&mut rundown, &FakeHost, &env, 0, a);
    assert_eq!(
        caspar_onair::player::sent(&events),
        [("main", "MIXER 1-10 CLEAR"), ("main", PLAY_A)]
    );
    // A direct executePlay (the Inspector's live preview) is not a run-sheet
    // action.
    assert_eq!(playout.take_executed(), []);
    let events = playout.execute(
        &mut rundown,
        &FakeHost,
        &env,
        0,
        PlayoutType::Stop,
        ActionSource::KeyPress,
        Some(a),
        false,
    );
    assert_eq!(caspar_onair::player::sent(&events), [("main", "STOP 1-10")]);
    assert_eq!(playout.take_executed(), [(a, PlayoutType::Stop)]);
    assert_eq!(playout.take_executed(), []);
}

#[test]
fn stopping_a_shell_command_kills_its_program_only_while_it_runs() {
    use caspar_playout::control::shell_command::ShellCommandItem;
    use caspar_playout::control::ControlEffect;
    let shell = ShellCommandItem {
        base: ItemBase::default(),
        command_line: "sleep 60".into(),
        working_directory: String::new(),
        wait_for_finish: false,
        timeout: 0,
        trigger_on_next: false,
    };
    let mut playout = caspar_onair::Playout::new();
    let mut rundown: Rundown<TestCommand> = Rundown::new(TriggerBanks::new());
    let s = rundown.tree_mut().append(
        None,
        Item::new(
            "SHELLCOMMAND",
            "sleep",
            "",
            "",
            TestCommand {
                basic: Default::default(),
                play: Some(PlayItem::ShellCommand(shell)),
            },
        ),
    );
    let env = FakeEnv::new();
    let mut kills = |playout: &mut caspar_onair::Playout| {
        playout
            .execute(
                &mut rundown,
                &FakeHost,
                &env,
                0,
                PlayoutType::Stop,
                ActionSource::KeyPress,
                Some(s),
                false,
            )
            .into_iter()
            .filter(|event| {
                matches!(
                    event,
                    Event::Item(Output::Control {
                        effect: ControlEffect::ShellKill,
                        ..
                    })
                )
            })
            .count()
    };
    assert_eq!(kills(&mut playout), 0);
    playout.set_shell_running(s, true);
    assert_eq!(kills(&mut playout), 1);
    playout.set_shell_running(s, false);
    assert_eq!(kills(&mut playout), 0);
}

/// `RundownGroupWidget::executeCommand`: a group with a duration played
/// from the rundown starts the Duration (iNews) panel's count; its Stop
/// resets it, and every clear resets it, duration or not. A group without
/// a duration never starts it and its Stop leaves the count alone.
#[test]
fn a_group_drives_the_duration_panel_on_play_stop_and_clear() {
    fn durations(stage: &mut Stage) -> Vec<i32> {
        std::mem::take(&mut stage.other)
            .into_iter()
            .filter_map(|(_, event)| match event {
                Event::Rundown(Effect::DurationChanged { duration }) => Some(duration),
                _ => None,
            })
            .collect()
    }
    let mut stage = Stage::new(FakeEnv::new());
    let timed = stage.add(None, group("Story", |_, item| item.duration = 90_000));
    stage.add(Some(timed), movie("a", |_| {}));
    let plain = stage.add(None, group("Plain", |_, _| {}));
    stage.add(Some(plain), movie("a", |_| {}));

    stage.press(PlayoutType::Play, timed);
    assert_eq!(durations(&mut stage), [90_000]);
    stage.press(PlayoutType::PlayNow, timed);
    assert_eq!(durations(&mut stage), [90_000]);
    stage.press(PlayoutType::Stop, timed);
    assert_eq!(durations(&mut stage), [0]);
    for clear in [
        PlayoutType::Clear,
        PlayoutType::ClearVideoLayer,
        PlayoutType::ClearChannel,
    ] {
        stage.press(clear, timed);
        assert_eq!(durations(&mut stage), [0], "{clear:?}");
        stage.press(clear, plain);
        assert_eq!(durations(&mut stage), [0], "{clear:?} without a duration");
    }

    stage.press(PlayoutType::Play, plain);
    stage.press(PlayoutType::Stop, plain);
    assert_eq!(durations(&mut stage), Vec::<i32>::new());
}
