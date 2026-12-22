//! A panic inside the on-air engine does not stop the rundown: the timer or
//! report that failed is dropped and reported as `Event::Fault`, its item
//! starts fresh the next time, and every other timer runs when it is due.
//! On a counted clock, so the milliseconds are exact.

mod common;

use std::cell::Cell;

use caspar_onair::{Env, Event, Player, Settings};
use caspar_playout::{DeviceTarget, Targets};
use caspar_rundown::{ActionSource, Host, Item, ItemId, PlayoutType, Rundown, TriggerBanks};
use common::*;

/// The fake servers, where the server "faulty" panics once `armed`.
struct FaultyEnv {
    inner: FakeEnv,
    armed: Cell<bool>,
}

impl Env for FaultyEnv {
    fn targets(&self, device: &str) -> Targets {
        if device == "faulty" {
            if self.armed.get() {
                panic!("injected fault in the on-air engine");
            }
            return Targets {
                primary: Some(DeviceTarget::new("faulty", true, 0)),
                shadows: Vec::new(),
            };
        }
        self.inner.targets(device)
    }
    fn channel_fps(&self, device: &str) -> Option<Vec<f64>> {
        self.inner.channel_fps(device)
    }
    fn settings(&self) -> Settings {
        self.inner.settings()
    }
}

/// A host that panics on the next `fail` calls of any of its methods.
struct FaultyHost {
    fail: Cell<u32>,
}

impl FaultyHost {
    fn check(&self) {
        if self.fail.get() > 0 {
            self.fail.set(self.fail.get() - 1);
            panic!("injected fault in the host");
        }
    }
}

impl Host for FaultyHost {
    fn preview_channel(&self, d: &str) -> i32 {
        self.check();
        FakeHost.preview_channel(d)
    }
    fn is_channel_locked(&self, d: &str, c: i32) -> bool {
        self.check();
        FakeHost.is_channel_locked(d, c)
    }
    fn in_library(&self, d: &str, n: &str) -> bool {
        self.check();
        FakeHost.in_library(d, n)
    }
    fn is_caspar_device(&self, d: &str) -> bool {
        self.check();
        FakeHost.is_caspar_device(d)
    }
    fn show_last_action(&self) -> bool {
        self.check();
        FakeHost.show_last_action()
    }
    fn active_indicator_per_channel(&self) -> bool {
        self.check();
        FakeHost.active_indicator_per_channel()
    }
    fn autostep_mode(&self) -> bool {
        self.check();
        FakeHost.autostep_mode()
    }
    fn time_of_day_ms(&self) -> u32 {
        self.check();
        FakeHost.time_of_day_ms()
    }
}

struct Stage {
    player: Player<TestCommand>,
    env: FaultyEnv,
    host: FaultyHost,
    now: u64,
    sent: Vec<(u64, String)>,
    faults: Vec<(u64, Option<ItemId>, String)>,
}

impl Stage {
    fn new() -> Self {
        Stage {
            player: Player::new(Rundown::new(TriggerBanks::new())),
            env: FaultyEnv {
                inner: FakeEnv::new(),
                armed: Cell::new(false),
            },
            host: FaultyHost { fail: Cell::new(0) },
            now: 0,
            sent: Vec::new(),
            faults: Vec::new(),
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
                Event::Send { device, command } => self
                    .sent
                    .push((self.now, format!("{device}: {}", command.trim()))),
                Event::Fault { item, message } => self.faults.push((self.now, item, message)),
                _ => {}
            }
        }
    }

    fn press(&mut self, playout: PlayoutType, item: ItemId) {
        let events = self.player.execute(
            &self.host,
            &self.env,
            self.now,
            playout,
            ActionSource::KeyPress,
            Some(item),
            false,
        );
        self.record(events);
    }

    fn run_until(&mut self, until: u64) {
        while let Some(due) = self.player.next_deadline().filter(|&due| due <= until) {
            self.now = self.now.max(due);
            let events = self.player.poll(&self.host, &self.env, self.now);
            self.record(events);
        }
        self.now = until;
    }
}

/// An autoplay chain of three stills, 700, 500 and 300 ms.
fn chain(stage: &mut Stage) -> ItemId {
    let g = stage.add(None, group("Chain", |b, _| b.auto_play = true));
    for (name, duration) in [("one", 700), ("two", 500), ("three", 300)] {
        stage.add(
            Some(g),
            still(name, |c| {
                c.videolayer = 20;
                c.duration = duration;
                c.auto_play = true;
            }),
        );
    }
    g
}

fn chain_sent() -> Vec<(u64, String)> {
    [(0, "one"), (700, "two"), (1200, "three")]
        .into_iter()
        .map(|(at, name)| (at, format!("main: PLAY 1-20 \"{name}\" CUT 0 Linear RIGHT")))
        .collect()
}

// difference: onair/panic-engine-does-not-stop-rundown
#[test]
fn a_timer_that_panics_is_dropped_and_the_chain_plays_on() {
    let mut stage = Stage::new();
    let g = chain(&mut stage);
    let bad = stage.add(None, movie("bad", |c| c.delay = 300));
    stage
        .player
        .rundown_mut()
        .tree_mut()
        .node_mut(bad)
        .item
        .device_name = "faulty".into();

    stage.press(PlayoutType::Play, g);
    stage.press(PlayoutType::Play, bad);
    // The server "faulty" fails from now on: the item's delayed play, due
    // at 300 ms, panics when it asks for its servers.
    stage.env.armed.set(true);
    stage.run_until(3000);

    assert_eq!(stage.sent, chain_sent());
    assert_eq!(stage.faults.len(), 1, "{:?}", stage.faults);
    let (at, item, message) = &stage.faults[0];
    assert_eq!((*at, *item), (300, Some(bad)));
    assert!(
        message.starts_with("injected fault in the on-air engine"),
        "{message}"
    );
    // Nothing is left waiting: the item went with its timers.
    assert_eq!(stage.player.next_deadline(), None);

    // The item starts fresh when the operator plays it again.
    stage.env.armed.set(false);
    stage.press(PlayoutType::Play, bad);
    stage.run_until(3300);
    assert_eq!(
        stage.sent.last().unwrap(),
        &(
            3300,
            "faulty: PLAY 1-10 \"bad\" CUT 0 Linear RIGHT".to_string()
        )
    );
}

// difference: onair/panic-engine-does-not-stop-rundown
#[test]
fn a_report_that_panics_is_dropped_and_other_timers_run() {
    let mut stage = Stage::new();
    let g = chain(&mut stage);
    let later = stage.add(None, movie("later", |c| c.delay = 1000));

    stage.press(PlayoutType::Play, g);
    stage.press(PlayoutType::Play, later);
    // The first time the rundown asks the host anything after this (the
    // hand-over at 700 ms), it panics.
    stage.host.fail.set(1);
    stage.run_until(3000);

    assert_eq!(stage.faults.len(), 1, "{:?}", stage.faults);
    assert_eq!(stage.faults[0].0, 700);
    assert!(stage.faults[0].2.starts_with("injected fault in the host"));
    // The hand-over that failed is lost, so the chain stops on "one" (the
    // operator plays "two" to go on); the item on its own timer still
    // played on time.
    assert_eq!(
        stage.sent,
        [
            chain_sent()[0].clone(),
            (
                1000,
                "main: PLAY 1-10 \"later\" CUT 0 Linear RIGHT".to_string()
            ),
        ]
    );
}
