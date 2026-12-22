//! Embedded transforms on the client's engine: when an item goes to a layer
//! where another one is on air (known issue 118). The rules themselves are
//! `caspar-playout`'s `tests/takes.rs`.

mod common;

use caspar_onair::{Event, MovieOscMessage, Player, SharedTakes};
use caspar_playout::media::movie::MovieCommand;
use caspar_playout::media::transform::{Fill, TransformData};
use caspar_rundown::{ActionSource, Item, ItemId, PlayoutType, Rundown, TriggerBanks};
use common::*;

fn small(c: &mut MovieCommand) {
    c.transform = TransformData {
        fill: Some(Fill {
            scale_x: 0.5,
            scale_y: 0.5,
            ..Fill::default()
        }),
        ..TransformData::default()
    };
}

/// One rundown tab.
struct Tab {
    player: Player<TestCommand>,
    env: FakeEnv,
    rows: Vec<ItemId>,
}

impl Tab {
    fn new(rows: Vec<Item<TestCommand>>, env: FakeEnv) -> Self {
        let mut rundown = Rundown::new(TriggerBanks::new());
        let group = rundown.tree_mut().append(
            None,
            group("G", |basic, _| {
                basic.auto_play = true;
            }),
        );
        rundown.tree_mut().node_mut(group).expanded = true;
        let mut ids = vec![group];
        for row in rows {
            ids.push(rundown.tree_mut().append(Some(group), row));
        }
        Tab {
            player: Player::new(rundown),
            env,
            rows: ids,
        }
    }

    /// Presses a key and lets time run on to `until`; gives what was sent.
    fn press(&mut self, at: u64, playout: PlayoutType, row: usize, until: u64) -> Vec<String> {
        let source = ActionSource::KeyPress;
        let row = Some(self.rows[row]);
        let events = self
            .player
            .execute(&FakeHost, &self.env, at, playout, source, row, false);
        let mut sent = lines(at, events);
        sent.extend(self.run(until));
        sent
    }

    fn run(&mut self, until: u64) -> Vec<String> {
        let mut sent = Vec::new();
        while let Some(due) = self.player.next_deadline().filter(|&due| due <= until) {
            sent.extend(lines(due, self.player.poll(&FakeHost, &self.env, due)));
        }
        sent
    }

    fn report(&mut self, at: u64, row: usize, message: MovieOscMessage) -> Vec<String> {
        let row = self.rows[row];
        let events = self
            .player
            .movie_osc(&FakeHost, &self.env, at, row, message);
        lines(at, events)
    }
}

/// `time device: VERB ...`, with a block of mixer commands as one line.
fn lines(at: u64, events: Vec<Event>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for event in events {
        if let Event::Send { device, command } = event {
            let command = command.trim();
            if command.ends_with(" DEFER") || command.contains(" BLEND ") {
                continue;
            }
            let command = match command.strip_prefix("MIXER 1 COMMIT") {
                Some(_) => "(transforms)",
                None => command,
            };
            out.push(format!("{at} {device}: {command}"));
        }
    }
    out
}

const ON: &str = "CUT 0 Linear RIGHT";

#[test]
fn an_item_brings_its_transforms_and_takes_them_with_it() {
    let env = FakeEnv::new().with_shadow("backup", true);
    let mut tab = Tab::new(vec![movie("a", |_| {}), movie("b", small)], env);
    assert_eq!(
        tab.press(0, PlayoutType::Play, 1, 500),
        [
            "0 main: MIXER 1-10 CLEAR".to_string(),
            format!("0 main: PLAY 1-10 \"a\" {ON}"),
            "0 backup: MIXER 1-10 CLEAR".to_string(),
            format!("0 backup: PLAY 1-10 \"a\" {ON}"),
        ]
    );
    // On both servers the clip loads behind the one on air.
    let held = tab.press(1000, PlayoutType::Play, 2, 1099);
    assert_eq!(
        held,
        [
            format!("1000 main: LOADBG 1-10 \"b\" {ON}"),
            format!("1000 backup: LOADBG 1-10 \"b\" {ON}"),
        ]
    );
    assert_eq!(tab.player.next_deadline(), Some(1100));
    let mut taken = tab.run(5000);
    taken.sort();
    assert_eq!(
        taken,
        [
            "1100 backup: (transforms)",
            "1100 backup: PLAY 1-10",
            "1100 main: (transforms)",
            "1100 main: PLAY 1-10",
        ]
    );
    // And back.
    assert_eq!(
        tab.press(6000, PlayoutType::Play, 1, 7000)[2..],
        [
            "6100 backup: MIXER 1-10 CLEAR",
            "6100 backup: PLAY 1-10",
            "6100 main: MIXER 1-10 CLEAR",
            "6100 main: PLAY 1-10",
        ]
    );
}

#[test]
fn a_stop_or_clear_right_after_play_leaves_nothing_to_come_on() {
    for (key, last) in [
        (PlayoutType::Stop, "STOP 1-10"),
        (PlayoutType::Clear, "CLEAR 1-10"),
    ] {
        let rows = vec![movie("a", |_| {}), movie("b", small)];
        let mut tab = Tab::new(rows, FakeEnv::new());
        tab.press(0, PlayoutType::Play, 1, 500);
        tab.press(1000, PlayoutType::Play, 2, 1010);
        let sent = tab.press(1050, key, 2, 1051);
        assert!(sent.iter().any(|line| line.ends_with(last)), "{sent:?}");
        assert_eq!(tab.run(5000), Vec::<String>::new());
    }
}

/// Two tabs play on the same server: one finds what the other left.
#[test]
fn tabs_know_of_each_other_s_items() {
    let takes = SharedTakes::default();
    let mut first = Tab::new(vec![movie("a", small)], FakeEnv::new());
    let mut second = Tab::new(vec![movie("b", |_| {})], FakeEnv::new());
    first.player.share_takes(&takes);
    second.player.share_takes(&takes);
    first.press(0, PlayoutType::Play, 1, 500);
    assert_eq!(
        second.press(1000, PlayoutType::Play, 1, 2000),
        [
            format!("1000 main: LOADBG 1-10 \"b\" {ON}"),
            "1100 main: MIXER 1-10 CLEAR".to_string(),
            "1100 main: PLAY 1-10".to_string(),
        ]
    );
}

/// The AutoPlay clip behind the one on air has its transforms when that one
/// ends, whatever the server has reported by then.
#[test]
fn an_autoplay_clip_waits_with_its_transforms() {
    let rows = vec![
        movie("a", |c| c.auto_play = true),
        movie("b", |c| {
            c.auto_play = true;
            small(c);
        }),
    ];
    let mut tab = Tab::new(rows, FakeEnv::new());
    let mut sent = tab.press(0, PlayoutType::Play, 0, 10);
    // 4 s at 50 frames, reported every 200 ms.
    for batch in 1..=19u64 {
        let at = batch * 200;
        sent.extend(tab.run(at));
        for message in [
            MovieOscMessage::Name("a.mp4".into()),
            MovieOscMessage::Clip {
                clip_in: 0.0,
                length: 4.0,
            },
            MovieOscMessage::Time {
                time: at as f64 / 1000.0,
                total: 4.0,
            },
            MovieOscMessage::FramesPerSecond(50.0),
        ] {
            sent.extend(tab.report(at, 1, message));
        }
    }
    sent.extend(tab.run(4100));
    // 60 ms ahead of the end, which the reports put a hair before 4 s.
    let loaded = sent.iter().position(|line| line.contains("LOADBG"));
    let loaded = loaded.unwrap_or_else(|| panic!("{sent:?}"));
    assert!(sent[loaded].ends_with("AUTO"), "{sent:?}");
    assert_eq!(
        sent[loaded + 1..],
        ["3939 main: (transforms)", "3939 main: PLAY 1-10"],
        "{sent:?}"
    );
}

/// A server's report sends what waits at once, to that server alone.
#[test]
fn a_report_sends_what_waits_on_the_server_it_is_from() {
    use caspar_onair::ReportLink;
    use caspar_osc::OscSubscriptionRegistry;
    use caspar_playout::Take;
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    let registry = Arc::new(OscSubscriptionRegistry::new());
    let takes = SharedTakes::default();
    let hears = takes.hear_reports(&registry);
    let sent: Arc<Mutex<Vec<String>>> = Arc::default();
    let small = Take {
        before: vec!["MIXER 1-10 FILL 0 0 0.5 0.5 0 Linear".into()],
        ..Take::plain(1, 10, "PLAY 1-10 \"B\" CUT 0 Linear RIGHT".into())
    };
    let load = |takes: &SharedTakes| {
        for device in ["One", "Two", "Away"] {
            takes.pass(device, "CLEAR 1");
            takes.play(device, &Take::plain(1, 10, "PLAY 1-10 \"A\"".into()), 0);
            let now = takes.play(device, &small, 0);
            assert!(now[0].1.starts_with("LOADBG 1-10 \"B\""), "{now:?}");
        }
    };
    let report = |address: &str| {
        let behind = BTreeMap::from([(1, BTreeMap::from([(10, "image".to_string())]))]);
        registry.report(address, &behind);
        std::mem::take(&mut *sent.lock().unwrap())
    };

    load(&takes);
    assert!(report("10.0.0.1").is_empty(), "nowhere to send it yet");
    let into = Arc::clone(&sent);
    let link = ReportLink {
        send: Arc::new(move |device, command| {
            into.lock().unwrap().push(format!("{device}: {command}"));
        }),
        started: std::time::Instant::now(),
        offset_ms: 0,
    };
    takes.connect(link, |device| match device {
        "One" => Some("10.0.0.1".into()),
        "Two" => Some("10.0.0.2".into()),
        _ => None,
    });
    let one = [
        "One: MIXER 1-10 CLEAR",
        "One: MIXER 1-10 FILL 0 0 0.5 0.5 0 Linear",
        "One: PLAY 1-10",
    ];
    assert_eq!(report("10.0.0.1"), one);
    assert!(report("10.0.0.1").is_empty(), "once");
    assert!(report("10.0.0.9").is_empty(), "a stranger");
    assert_eq!(report("10.0.0.2").len(), 3);
    // The one without an address is still there for the timer.
    assert_eq!(takes.poll(100, u64::MAX).len(), 3);

    load(&takes);
    drop(hears);
    assert!(report("10.0.0.1").is_empty(), "no longer heard");
}
