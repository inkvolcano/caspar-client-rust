//! `OnAir`, the rundown's own timer task: its clock, OSC delivery, and that
//! dropping it stops what it was playing.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use caspar_onair::onair::Servers;
use caspar_onair::{Env, Event, MovieOscMessage, OnAir, Output, Settings};
use caspar_playout::{DeviceTarget, Targets};
use caspar_rundown::{ActionSource, PlayoutType, Rundown, TriggerBanks};
use common::{movie, FakeHost, TestCommand};

/// One connected server, "main", at 25 fps; what is written to it is kept.
#[derive(Default)]
struct Main {
    written: Mutex<Vec<String>>,
}

impl Main {
    fn plays(&self) -> usize {
        let written = self.written.lock().unwrap();
        written.iter().filter(|c| c.starts_with("PLAY")).count()
    }
}

impl Env for Main {
    fn targets(&self, device: &str) -> Targets {
        Targets {
            primary: (device == "main").then(|| DeviceTarget::new("main", true, 0)),
            shadows: Vec::new(),
        }
    }
    fn channel_fps(&self, device: &str) -> Option<Vec<f64>> {
        (!device.is_empty()).then(|| vec![25.0])
    }
    fn settings(&self) -> Settings {
        Settings::default()
    }
}

impl Servers for Main {
    fn send(&self, _device: &str, command: &str) {
        self.written.lock().unwrap().push(command.to_string());
    }
}

#[tokio::test]
async fn the_clock_runs_and_dropping_the_rundown_stops_its_loop() {
    let mut rundown: Rundown<TestCommand> = Rundown::new(TriggerBanks::new());
    let a = rundown.tree_mut().append(
        None,
        movie("a", |c| {
            c.auto_loop = true;
            c.auto_loop_delay = 1;
        }),
    );
    let main = Arc::new(Main::default());
    let (onair, _events) = OnAir::spawn(rundown, main.clone(), Arc::new(FakeHost));
    onair.execute(PlayoutType::PlayNow, ActionSource::KeyPress, Some(a), false);
    tokio::time::sleep(Duration::from_millis(1300)).await;
    assert!(onair.now_ms() >= 1300, "{}", onair.now_ms());
    assert!(main.plays() >= 2, "looped {} times", main.plays());

    drop(onair);
    let before = main.plays();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(main.plays(), before, "still looping after the drop");
}

#[tokio::test]
async fn movie_osc_reaches_the_row() {
    let mut rundown: Rundown<TestCommand> = Rundown::new(TriggerBanks::new());
    let a = rundown.tree_mut().append(None, movie("a", |_| {}));
    let (onair, mut events) = OnAir::spawn(rundown, Arc::new(Main::default()), Arc::new(FakeHost));
    onair.execute(PlayoutType::Play, ActionSource::KeyPress, Some(a), false);
    onair.movie_osc(a, MovieOscMessage::Name("A.MOV".into()));
    onair.movie_osc(a, MovieOscMessage::FramesPerSecond(25.0));
    onair.movie_osc(
        a,
        MovieOscMessage::Time {
            time: 1.0,
            total: 10.0,
        },
    );
    let progress = tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(event) = events.recv().await {
            if let Event::Item(Output::MovieProgress { item, .. }) = event {
                return item;
            }
        }
        panic!("events ended");
    })
    .await
    .expect("progress in time");
    assert_eq!(progress, a);
}
