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
    /// The clip's in point in the file, seconds (`file/clip`'s first value).
    in_point: f64,
    /// Whether a batch sends `file/clip` before the values that complete a
    /// set, or after them.
    clip_first: bool,
}

impl Show {
    /// `tests/real_server/fixtures/show.xml`'s "Chain": a 4 s clip with
    /// AutoPlay, then a still with AutoPlay held for 2000 ms, both on 1-10.
    fn chain() -> Self {
        Self::chain_from(0, true)
    }

    /// The chain with the clip cut from further into its file: `seek`
    /// frames of 50 fps in, 4 s long.
    fn chain_from(seek: i32, clip_first: bool) -> Self {
        let mut rundown = Rundown::new(TriggerBanks::new());
        let tree = rundown.tree_mut();
        let group = tree.append(None, group("Chain", |b, _| b.auto_play = true));
        tree.node_mut(group).expanded = true;
        let clip = tree.append(
            Some(group),
            movie("AMB", |c| {
                c.auto_play = true;
                c.seek = seek;
                if seek > 0 {
                    c.length = 200;
                }
            }),
        );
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
            in_point: f64::from(seek) / 50.0,
            clip_first,
        }
    }

    fn record(&mut self, events: Vec<Event>) {
        for event in events {
            if let Event::Send { device, command } = event {
                if is_reset(&command) {
                    continue;
                }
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
        let clip = M::Clip {
            clip_in: self.in_point,
            length: 4.0,
        };
        let mut batch = vec![
            M::Name("AMB.mp4".into()),
            M::Time {
                time: self.in_point + time,
                total: self.in_point + 4.0,
            },
            M::FramesPerSecond(50.0),
        ];
        if self.clip_first {
            batch.insert(1, clip);
        } else {
            batch.push(clip);
        }
        for message in batch {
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

    /// When the still went out, each time it did.
    fn cards(&mut self) -> Vec<u64> {
        self.take_sent()
            .into_iter()
            .filter(|(_, line)| line == PLAY_CARD)
            .map(|(at, _)| at)
            .collect()
    }
}

// difference: onair/report-earlier-run-does-not-move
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

/// Second review of #214: `file/time` counts from the start of the file, not
/// from the in point, so a clip with Seek must be measured from its in point.
#[test]
fn a_clip_with_an_in_point_hands_over_at_the_end_of_its_length() {
    for clip_first in [true, false] {
        let mut show = Show::chain_from(1_500, clip_first);
        show.press_play();
        show.clip_runs(20, 3_900);
        assert_eq!(show.cards(), Vec::<u64>::new(), "clip first: {clip_first}");
        show.clip_runs(3_920, 4_000);
        // Two frames before the end, give or take a frame of doubles.
        let cards = show.cards();
        assert!(
            matches!(cards[..], [at] if (3_940..=4_000).contains(&at)),
            "clip first: {clip_first}: {cards:?}"
        );
    }
}

#[test]
fn a_stale_report_with_the_same_in_point_is_still_refused() {
    for clip_first in [true, false] {
        let mut show = Show::chain_from(1_500, clip_first);
        show.press_play();
        show.report(3.94);
        show.report(3.96);
        show.report(3.98);
        show.run_until(0);
        show.clip_runs(20, 3_900);
        assert_eq!(show.cards(), Vec::<u64>::new(), "clip first: {clip_first}");
        show.clip_runs(3_920, 4_000);
        // Two frames before the end, give or take a frame of doubles.
        let cards = show.cards();
        assert!(
            matches!(cards[..], [at] if (3_940..=4_000).contains(&at)),
            "clip first: {clip_first}: {cards:?}"
        );
    }
}

/// A chain of a clip (cut `seek` frames into its 50 fps file) and NEXT,
/// both with AutoPlay, on a 50p channel, played; `between` runs after the PLAY, then 40 ms
/// in a batch with no `file/clip` reports `time` seconds into the file.
/// Returns what was sent.
fn start_report_without_file_clip(
    seek: i32,
    time: f64,
    between: impl FnOnce(&mut Player<TestCommand>, &FakeEnv, ItemId) -> Vec<Event>,
) -> Vec<String> {
    let mut env = FakeEnv::new();
    env.fps = vec![50.0];
    start_report_on(env, 50.0, seek, time, between)
}

/// As [`start_report_without_file_clip`], on a server whose channel
/// formats are `env`'s and whose OSC `framerate` reads `osc_fps`.
fn start_report_on(
    env: FakeEnv,
    osc_fps: f64,
    seek: i32,
    time: f64,
    between: impl FnOnce(&mut Player<TestCommand>, &FakeEnv, ItemId) -> Vec<Event>,
) -> Vec<String> {
    let mut rundown = Rundown::new(TriggerBanks::new());
    let tree = rundown.tree_mut();
    let chain = tree.append(None, group("Chain", |b, _| b.auto_play = true));
    tree.node_mut(chain).expanded = true;
    let clip = tree.append(
        Some(chain),
        movie("AMB", |c| {
            c.auto_play = true;
            c.seek = seek;
        }),
    );
    tree.append(Some(chain), movie("NEXT", |c| c.auto_play = true));
    let mut player = Player::new(rundown);
    let mut sent = Vec::new();
    let mut keep = |events: Vec<Event>| {
        for event in events {
            if let Event::Send { command, .. } = event {
                sent.push(command.trim().to_string());
            }
        }
    };
    keep(player.execute(
        &FakeHost,
        &env,
        0,
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(chain),
        false,
    ));
    keep(between(&mut player, &env, clip));
    for message in [
        M::Name("AMB.mp4".into()),
        M::Time { time, total: 60.0 },
        M::FramesPerSecond(osc_fps),
    ] {
        keep(player.movie_osc(&FakeHost, &env, 40, clip, message));
    }
    while let Some(due) = player.next_deadline().filter(|&due| due <= 40) {
        keep(player.poll(&FakeHost, &env, due));
    }
    sent
}

fn loads_next(sent: &[String]) -> bool {
    sent.iter()
        .any(|line| line.starts_with("LOADBG 1-10 \"NEXT\""))
}

/// A server that sends no `file/clip` (or a set completed before its first
/// one): the in point is the item's Seek, so the start report still goes
/// out and the next movie is loaded behind the clip.
#[test]
fn without_file_clip_the_in_point_is_the_seek() {
    let sent = start_report_without_file_clip(1_500, 30.04, |_, _, _| Vec::new());
    assert!(loads_next(&sent), "{sent:?}");
}

/// A negative Seek (a hand-edited rundown file; the Inspector's box stops
/// at 0) is an in point of 0, not one before the file starts. Read as it
/// stood, every set looked 2 s older than the run and was refused, so the
/// chain stopped behind the clip.
#[test]
fn a_negative_seek_counts_from_the_start_of_the_file() {
    let sent = start_report_without_file_clip(-100, 0.04, |_, _, _| Vec::new());
    assert!(loads_next(&sent), "{sent:?}");
}

/// On 1080i50 OSC `framerate` is the field rate, [50, 1], while Seek
/// counts frames of the format, 25 a second. A Seek of 750 frames is 30 s
/// in; read at 50 a second it was 15 s, so every set looked 15 s older
/// than its run and the chain stopped.
#[test]
fn an_interlaced_channel_counts_seek_in_frames_not_fields() {
    let mut env = FakeEnv::new();
    env.fps = vec![25.0];
    let sent = start_report_on(env, 50.0, 750, 30.04, |_, _, _| Vec::new());
    assert!(loads_next(&sent), "{sent:?}");
}

/// 1080i5994: OSC `framerate` is [60000, 1001], 59.94 fields, while Seek
/// counts 29.97 frames a second (`Env::seek_fps`, which reads 30000/1001
/// for that format although its Format row says 59.94). Seek 900 is
/// 30.03 s in; read at 59.94 it was 15 s, and the chain stopped.
#[test]
fn a_1080i5994_channel_counts_seek_in_frames_not_fields() {
    let mut env = FakeEnv::new();
    env.fps = vec![30_000.0 / 1_001.0];
    let sent = start_report_on(env, 60_000.0 / 1_001.0, 900, 30.07, |_, _, _| Vec::new());
    assert!(loads_next(&sent), "{sent:?}");
}

/// The in point is the Seek the server was sent with the file. An edit to
/// Seek after the PLAY that reaches the item (here with a pause, which
/// takes the row's settings as they are now) sends no new file, so it does
/// not move the in point. Read from the edited Seek of 0, the clip looked
/// 30 s older than its run and the start report was refused.
#[test]
fn the_seek_sent_with_the_file_counts_not_an_edit_made_since() {
    let sent = start_report_without_file_clip(1_500, 30.04, |player, env, clip| {
        let item = &mut player.rundown_mut().tree_mut().node_mut(clip).item;
        if let Some(caspar_onair::PlayItem::Movie(movie)) = &mut item.command.play {
            movie.command.seek = 0;
        }
        player.execute(
            &FakeHost,
            env,
            20,
            PlayoutType::PauseResume,
            ActionSource::KeyPress,
            Some(clip),
            false,
        )
    });
    assert!(
        sent.iter().any(|line| line.starts_with("PAUSE 1-10")),
        "the pause reached the clip: {sent:?}"
    );
    assert!(loads_next(&sent), "{sent:?}");
}
