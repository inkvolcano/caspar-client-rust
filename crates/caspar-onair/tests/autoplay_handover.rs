//! Issue #194: against a real server, an AutoPlay chain of a clip and a
//! still once handed over 1.8 s into a 4 s clip. These pin down the two
//! leads on a counted clock: a report of an earlier run of the same file
//! read just after the new PLAY, and the still's own duration timer.

mod common;

use caspar_onair::{Event, MovieOscMessage as M, Player};
use caspar_rundown::{ActionSource, ItemId, PlayoutType, Rundown, TriggerBanks};
use common::*;

const PLAY_CLIP: &str = "main: PLAY 1-10 \"AMB\" CUT 0 Linear RIGHT";
const PLAY_CARD: &str = "main: PLAY 1-10 \"CARD\" CUT 0 Linear RIGHT";

struct Show {
    player: Player<TestCommand>,
    env: FakeEnv,
    now: u64,
    group: ItemId,
    clip: ItemId,
    sent: Vec<(u64, String)>,
}

impl Show {
    /// `tests/real_server/fixtures/show.xml`'s "Chain": a 4 s clip with
    /// AutoPlay, then a still with AutoPlay held for 2000 ms, both on 1-10.
    fn chain() -> Self {
        let mut rundown = Rundown::new(TriggerBanks::new());
        let tree = rundown.tree_mut();
        let group = tree.append(None, group("Chain", |b, _| b.auto_play = true));
        tree.node_mut(group).expanded = true;
        let clip = tree.append(Some(group), movie("AMB", |c| c.auto_play = true));
        tree.append(
            Some(group),
            still("CARD", |c| {
                c.duration = 2000;
                c.auto_play = true;
            }),
        );
        Show {
            player: Player::new(rundown),
            env: FakeEnv::new(),
            now: 0,
            group,
            clip,
            sent: Vec::new(),
        }
    }

    fn record(&mut self, events: Vec<Event>) {
        for event in events {
            if let Event::Send { device, command } = event {
                self.sent
                    .push((self.now, format!("{device}: {}", command.trim())));
            }
        }
    }

    fn press_play(&mut self) {
        let events = self.player.execute(
            &FakeHost,
            &self.env,
            self.now,
            PlayoutType::Play,
            ActionSource::KeyPress,
            Some(self.group),
            false,
        );
        self.record(events);
    }

    fn run_until(&mut self, until: u64) {
        while let Some(due) = self.player.next_deadline().filter(|&due| due <= until) {
            self.now = self.now.max(due);
            let events = self.player.poll(&FakeHost, &self.env, self.now);
            self.record(events);
        }
        self.now = until;
    }

    /// One OSC batch from the server for the clip's layer, read now: the
    /// order a 2.4 server sends a layer's values in.
    fn report(&mut self, time: f64) {
        for message in [
            M::Name("AMB.mp4".into()),
            M::Clip {
                clip_in: 0.0,
                length: 4.0,
            },
            M::Time { time, total: 4.0 },
            M::FramesPerSecond(50.0),
        ] {
            let events = self
                .player
                .movie_osc(&FakeHost, &self.env, self.now, self.clip, message);
            self.record(events);
        }
    }

    /// The clip runs from `from_ms` to `to_ms` after the PLAY, one batch
    /// every 20 ms frame, the time counted from the PLAY.
    fn clip_runs(&mut self, from_ms: u64, to_ms: u64) {
        for at in (from_ms..=to_ms).step_by(20) {
            self.run_until(at);
            self.report(at as f64 / 1000.0);
        }
    }

    fn take_sent(&mut self) -> Vec<(u64, String)> {
        std::mem::take(&mut self.sent)
    }
}

#[test]
fn a_report_of_an_earlier_run_read_with_the_new_play_does_not_hand_over() {
    let mut show = Show::chain();
    // The same clip was near its end on the layer when the chain was
    // played: its last batches were still on their way, and are read in
    // the same pass as the new PLAY.
    show.press_play();
    show.report(3.94);
    show.report(3.96);
    show.report(3.98);
    show.run_until(0);
    assert_eq!(show.take_sent(), [(0, PLAY_CLIP.to_string())]);

    // The new run: the still goes on as the clip ends (4.0 - 3.96 is a hair
    // over two frames in doubles, in the original too), not before.
    show.clip_runs(20, 3_900);
    assert_eq!(show.take_sent(), []);
    show.clip_runs(3_920, 4_000);
    assert_eq!(show.take_sent(), [(3_980, PLAY_CARD.to_string())]);
}

#[test]
fn a_report_of_an_earlier_run_after_the_play_does_not_hand_over_either() {
    let mut show = Show::chain();
    show.press_play();
    // The new run reports that it started; then a late batch of the old
    // run, near its end, and the new run again.
    show.clip_runs(20, 100);
    show.run_until(120);
    show.report(3.98);
    show.clip_runs(120, 3_900);
    assert_eq!(show.take_sent(), [(0, PLAY_CLIP.to_string())]);
    show.clip_runs(3_920, 4_000);
    assert_eq!(show.take_sent(), [(3_980, PLAY_CARD.to_string())]);
}

#[test]
fn the_stills_duration_starts_only_when_the_still_plays() {
    let mut show = Show::chain();
    show.press_play();
    // Two seconds and more into the clip: the still's 2000 ms play no part
    // yet, and nothing else hands over.
    show.clip_runs(20, 2_500);
    assert_eq!(show.take_sent(), [(0, PLAY_CLIP.to_string())]);
    show.clip_runs(2_520, 4_000);
    // The still holds the chain for its 2000 ms; then the chain is over.
    show.run_until(10_000);
    assert_eq!(show.take_sent(), [(3_980, PLAY_CARD.to_string())]);
    assert!(show.player.rundown().auto_play_queues().is_empty());
}

#[test]
fn a_report_as_late_as_the_run_itself_still_counts() {
    let mut show = Show::chain();
    show.press_play();
    // A server that sends its first report half a second late, and whose
    // clock runs a little fast, is still the new run.
    show.run_until(400);
    show.report(0.85);
    show.run_until(3_500);
    show.report(3.98);
    show.run_until(3_500);
    assert_eq!(
        show.take_sent(),
        [(0, PLAY_CLIP.to_string()), (3_500, PLAY_CARD.to_string())]
    );
}
