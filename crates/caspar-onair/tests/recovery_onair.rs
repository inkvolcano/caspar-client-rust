//! The on-air engine on a real clock keeps playing after a panic: a write
//! that panics on its way to a server is dropped and reported, and the
//! autoplay chain on the same server hands over on time.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use caspar_core::interfaces::Store;
use caspar_core::{AmcpDevice, DeviceManager, EventManager};
use caspar_db::{ConfigurationModel, DeviceModel};
use caspar_onair::onair::Servers;
use caspar_onair::{CoreEnv, CoreHost, Env, Event, OnAir, Settings};
use caspar_playout::Targets;
use caspar_rundown::{ActionSource, Item, ItemId, PlayoutType, Rundown, TriggerBanks};
use common::{group, movie, still, TestCommand};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

const LATE: u64 = 250;

/// How early a command may look. The engine's clock counts whole milliseconds,
/// as the C++ client's does, so a delay runs from the start of the millisecond
/// the key press or report fell in: up to 1 ms before the moment noted here.
const EARLY: u64 = 1;

/// The real servers, except that a command naming "bad" panics on its way
/// out.
struct Faulty(CoreEnv);

impl Env for Faulty {
    fn targets(&self, device: &str) -> Targets {
        self.0.targets(device)
    }
    fn channel_fps(&self, device: &str) -> Option<Vec<f64>> {
        self.0.channel_fps(device)
    }
    fn settings(&self) -> Settings {
        self.0.settings()
    }
}

impl Servers for Faulty {
    fn send(&self, device: &str, command: &str) {
        if command.contains("\"bad\"") {
            panic!("injected fault writing to {device}");
        }
        Servers::send(&self.0, device, command);
    }
}

fn add(
    rundown: &mut Rundown<TestCommand>,
    parent: Option<ItemId>,
    item: Item<TestCommand>,
) -> ItemId {
    let is_group = item.is_group();
    let id = rundown.tree_mut().append(parent, item);
    if is_group {
        rundown.tree_mut().node_mut(id).expanded = true;
    }
    id
}

// difference: onair/panic-engine-does-not-stop-rundown
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_write_that_panics_does_not_stop_the_chain() {
    // The default report of the injected panic reads this binary's debug
    // symbols for its backtrace, on the engine's thread: a second on a CI
    // runner, which the times below would show. The client's own report
    // (caspar-log) does not.
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if !info.to_string().contains("injected fault") {
            report(info);
        }
    }));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = i32::from(listener.local_addr().unwrap().port());
    let (sender, mut lines) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        let (socket, _) = listener.accept().await.unwrap();
        let mut reader = BufReader::new(socket).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            let _ = sender.send((Instant::now(), line));
        }
    });

    let folder = tempfile::tempdir().unwrap();
    let database =
        Arc::new(caspar_db::Database::open(folder.path().join("Database.s3db")).unwrap());
    database.initialize().unwrap();
    database
        .insert_device(&DeviceModel::new(
            0,
            "main",
            "127.0.0.1",
            port,
            "",
            "",
            "",
            "",
            "No",
            2,
            "PAL,NTSC",
            0,
            0,
        ))
        .unwrap();
    database.update_configuration(&ConfigurationModel::new(0, "DurationUnit", "Milliseconds"));
    database.update_configuration(&ConfigurationModel::new(0, "DelayType", "Milliseconds"));
    let devices = DeviceManager::new(
        Arc::clone(&database) as Arc<dyn Store>,
        AmcpDevice::factory(),
    );
    devices.initialize();
    tokio::time::timeout(Duration::from_secs(10), async {
        while !devices
            .device_by_name("main")
            .is_some_and(|d| d.is_connected())
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("connected");
    tokio::time::sleep(Duration::from_millis(200)).await;
    while lines.try_recv().is_ok() {}

    let mut rundown: Rundown<TestCommand> = Rundown::new(TriggerBanks::new());
    let chain = add(
        &mut rundown,
        None,
        group("Chain", |b, _| b.auto_play = true),
    );
    for (name, duration) in [("one", 700), ("two", 500), ("three", 300)] {
        add(
            &mut rundown,
            Some(chain),
            still(name, |c| {
                c.videolayer = 20;
                c.duration = duration;
                c.auto_play = true;
            }),
        );
    }
    let bad = add(&mut rundown, None, movie("bad", |c| c.delay = 300));

    let env = CoreEnv::new(Arc::clone(&database), devices.clone());
    let host = CoreHost::new(env.clone(), Arc::new(EventManager::new()));
    // A rehearsal with a rundown of its own, now and once more from a timer:
    // a program's code is read from disk when it first runs, and a runner's
    // slow disk held the first play up for 0.3 s.
    let mut rehearsal: Rundown<TestCommand> = Rundown::new(TriggerBanks::new());
    let rehearsed = add(
        &mut rehearsal,
        None,
        movie("rehearsal", |c| c.duration = 100),
    );
    let (warm_up, _) = OnAir::spawn(
        rehearsal,
        Arc::new(env.clone()),
        Arc::new(CoreHost::new(env.clone(), Arc::new(EventManager::new()))),
    );
    warm_up.execute(
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(rehearsed),
        false,
    );
    tokio::time::timeout(Duration::from_secs(10), async {
        while !lines.recv().await.unwrap().1.starts_with("STOP") {}
    })
    .await
    .expect("the rehearsal");
    drop(warm_up);

    let (onair, mut events) = OnAir::spawn(rundown, Arc::new(Faulty(env)), Arc::new(host));

    let zero = Instant::now();
    onair.execute(
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(chain),
        false,
    );
    onair.execute(PlayoutType::Play, ActionSource::KeyPress, Some(bad), false);
    tokio::time::sleep_until((zero + Duration::from_millis(1700)).into()).await;

    let expected = [(0, "one"), (700, "two"), (1200, "three")];
    let mut read = Vec::new();
    while let Ok((at, line)) = lines.try_recv() {
        read.push((at.saturating_duration_since(zero).as_millis() as u64, line));
    }
    let texts: Vec<String> = read.iter().map(|(_, l)| l.clone()).collect();
    let wanted: Vec<String> = expected
        .iter()
        .map(|(_, n)| format!("PLAY 1-20 \"{n}\" CUT 0 Linear RIGHT"))
        .collect();
    assert_eq!(texts, wanted);
    for ((at, line), (due, _)) in read.iter().zip(&expected) {
        assert!(
            *at + EARLY >= *due && *at <= due + LATE,
            "read {line:?} at {at} ms, due at {due} ms"
        );
    }

    let mut faults = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let Event::Fault { message, .. } = event {
            faults.push(message);
        }
    }
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(faults[0].starts_with("injected fault writing to main"));
}
