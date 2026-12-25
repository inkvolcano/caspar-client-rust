//! A rundown played on real connections: `caspar-rundown` decides,
//! `caspar-playout` words the commands, this crate times them, and
//! `caspar-core`'s device manager writes them through `caspar-amcp` to two
//! AMCP servers - the item's own and a shadow - that are plain TCP listeners
//! in this test. What each server reads is the exact text, in the exact
//! order, at the time the item's Delay, Duration and Auto-Loop say.
//!
//! The clock is real, so times are checked within a margin; the exact
//! milliseconds are checked on a counted clock in `tests/player.rs`.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use caspar_core::interfaces::Store;
use caspar_core::{AmcpDevice, DeviceManager, EventManager};
use caspar_db::{ConfigurationModel, DeviceModel};
use caspar_onair::{CoreEnv, CoreHost, Event, OnAir};
use caspar_rundown::{ActionSource, Item, ItemId, PlayoutType, Rundown, TriggerBanks};
use common::{group, is_reset, movie, still, TestCommand};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

/// How late a command may arrive: timer and scheduling slack of a loaded
/// test machine. It may not be early at all.
const LATE: u64 = 250;

async fn within<T>(what: &str, future: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(10), future)
        .await
        .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
}

/// An AMCP server that answers nothing and writes down every line it reads
/// with the moment it read it.
struct FakeServer {
    port: i32,
    lines: mpsc::UnboundedReceiver<(Instant, String)>,
}

impl FakeServer {
    async fn start() -> FakeServer {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = i32::from(listener.local_addr().unwrap().port());
        let (sender, lines) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let mut reader = BufReader::new(socket).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                if sender.send((Instant::now(), line)).is_err() {
                    break;
                }
            }
        });
        FakeServer { port, lines }
    }

    /// Waits until the device manager's connection to this server is up,
    /// and forgets anything it was asked on connecting.
    async fn greeted(&mut self, devices: &DeviceManager, name: &str) {
        within("the server to be connected", async {
            while !devices
                .device_by_name(name)
                .is_some_and(|device| device.is_connected())
            {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        while self.lines.try_recv().is_ok() {}
    }

    /// Every line read so far, with its time in milliseconds after `zero`.
    fn drain(&mut self, zero: Instant) -> Vec<(u64, String)> {
        let mut out = Vec::new();
        while let Ok((at, line)) = self.lines.try_recv() {
            if is_reset(&line) {
                continue;
            }
            out.push((at.saturating_duration_since(zero).as_millis() as u64, line));
        }
        out
    }
}

fn set(database: &caspar_db::Database, name: &str, value: &str) {
    database.update_configuration(&ConfigurationModel::new(0, name, value));
    assert_eq!(Store::get_configuration_by_name(database, name), value);
}

fn server(name: &str, port: i32, shadow: &str) -> DeviceModel {
    // Two channels: PAL (25 fps) and NTSC (29.97).
    DeviceModel::new(
        0,
        name,
        "127.0.0.1",
        port,
        "",
        "",
        "",
        "",
        shadow,
        2,
        "PAL,NTSC",
        0,
        0,
    )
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

// difference: onair/rundown-plays-own-task-not-window
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rundown_plays_on_its_server_and_the_shadow_in_order_and_on_time() {
    let mut main = FakeServer::start().await;
    let mut backup = FakeServer::start().await;

    // The database as the client has it, with two servers in Settings: the
    // one the items name, and a shadow.
    let folder = tempfile::tempdir().unwrap();
    let database =
        Arc::new(caspar_db::Database::open(folder.path().join("Database.s3db")).unwrap());
    database.initialize().unwrap();
    database
        .insert_device(&server("main", main.port, "No"))
        .unwrap();
    database
        .insert_device(&server("backup", backup.port, "Yes"))
        .unwrap();
    // Delay in frames, Duration in milliseconds: the two settings are
    // independent, and the frame rate is the item's channel's.
    set(&database, "DelayType", "Frames");
    set(&database, "DurationUnit", "Milliseconds");

    let devices = DeviceManager::new(
        Arc::clone(&database) as Arc<dyn Store>,
        AmcpDevice::factory(),
    );
    devices.initialize();
    main.greeted(&devices, "main").await;
    backup.greeted(&devices, "backup").await;

    // The rundown.
    let mut rundown: Rundown<TestCommand> = Rundown::new(TriggerBanks::new());
    // A plain group: Play fires everything in it, each after its own delay.
    let plain = add(&mut rundown, None, group("Plain", |_, _| {}));
    add(&mut rundown, Some(plain), movie("a", |_| {}));
    add(
        &mut rundown,
        Some(plain),
        // 10 frames on the PAL channel: 400 ms. Stops itself 600 ms later.
        movie("b", |c| {
            c.videolayer = 11;
            c.delay = 10;
            c.duration = 600;
        }),
    );
    add(
        &mut rundown,
        Some(plain),
        // 30 frames on the NTSC channel, at the 29 its 29.97 arrives as:
        // 1034 ms.
        movie("n", |c| {
            c.channel = 2;
            c.delay = 30;
        }),
    );
    // An autoplay group: each still hands over when its duration ends.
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
    // An item on Auto-Loop, every two seconds.
    let looped = add(
        &mut rundown,
        None,
        movie("loop", |c| {
            c.videolayer = 30;
            c.auto_loop = true;
            c.auto_loop_delay = 2;
        }),
    );

    let env = CoreEnv::new(Arc::clone(&database), devices.clone());
    let host = CoreHost::new(env.clone(), Arc::new(EventManager::new()));

    // A rehearsal, with a rundown of its own: one still, now and once more
    // from a timer. A program's code is read from disk when it first runs, and
    // a runner's slow disk held the show's first play up for 0.4 s.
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
    for server in [&mut main, &mut backup] {
        for wanted in ["PLAY", "STOP"] {
            let (_, line) = within("the rehearsal", server.lines.recv()).await.unwrap();
            assert!(line.starts_with(wanted), "the rehearsal sent {line:?}");
        }
    }
    drop(warm_up);

    let (onair, mut events) = OnAir::spawn(rundown, Arc::new(env), Arc::new(host));

    // The operator: Play Now on the loop and Play on both groups, at once.
    // Play Now comes first, because a group's timer may fire before the next
    // key press reaches the engine.
    let zero = Instant::now();
    onair.execute(
        PlayoutType::PlayNow,
        ActionSource::KeyPress,
        Some(looped),
        false,
    );
    onair.execute(
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(plain),
        false,
    );
    onair.execute(
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(chain),
        false,
    );
    // ...and Stop on the loop after its second round.
    tokio::time::sleep_until((zero + Duration::from_millis(2600)).into()).await;
    onair.execute(
        PlayoutType::Stop,
        ActionSource::KeyPress,
        Some(looped),
        false,
    );
    tokio::time::sleep_until((zero + Duration::from_millis(4600)).into()).await;

    // What each server read. The connection trims every command, as
    // AmcpDevice::writeMessage does.
    let expected: [(u64, &str); 10] = [
        // Play Now is sent inside the key press...
        (0, "PLAY 1-30 \"loop\" CUT 0 Linear RIGHT"),
        // ...the scheduled plays after it, in the order they were scheduled.
        (0, "PLAY 1-10 \"a\" CUT 0 Linear RIGHT"),
        (0, "PLAY 1-20 \"one\" CUT 0 Linear RIGHT"),
        (400, "PLAY 1-11 \"b\" CUT 0 Linear RIGHT"),
        (700, "PLAY 1-20 \"two\" CUT 0 Linear RIGHT"),
        (1000, "STOP 1-11"),
        (1034, "PLAY 2-10 \"n\" CUT 0 Linear RIGHT"),
        (1200, "PLAY 1-20 \"three\" CUT 0 Linear RIGHT"),
        (2000, "PLAY 1-30 \"loop\" CUT 0 Linear RIGHT"),
        (2600, "STOP 1-30"),
    ];
    // The last still stays up and the stopped loop never plays again:
    // nothing more was read in the two seconds after the Stop.

    for (name, server) in [("main", &mut main), ("backup", &mut backup)] {
        let mut read = server.drain(zero);
        // Two threads send: Play Now from the key press, the scheduled plays
        // from the engine. When this thread is held up between the presses,
        // the plays due at 0 go out first.
        if let Some(at) = read.iter().take(3).position(|(_, l)| l.contains("loop")) {
            read[..=at].rotate_right(1);
        }
        let texts: Vec<&str> = read.iter().map(|(_, line)| line.as_str()).collect();
        let wanted: Vec<&str> = expected.iter().map(|(_, line)| *line).collect();
        assert_eq!(texts, wanted, "what {name} read");
        for ((at, line), (due, _)) in read.iter().zip(&expected) {
            assert!(
                at >= due && *at <= due + LATE,
                "{name} read {line:?} at {at} ms, due at {due} ms"
            );
        }
    }

    // The same commands came out as events, the item's own server first and
    // then the shadow, for each command.
    let mut sent = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let Event::Send { device, command } = event {
            if is_reset(&command) {
                continue;
            }
            sent.push((device, command.trim().to_string()));
        }
    }
    let pairs: Vec<(String, String)> = expected
        .iter()
        .flat_map(|(_, line)| {
            ["main", "backup"].map(|device| (device.to_string(), line.to_string()))
        })
        .collect();
    if let Some(at) = sent.iter().take(6).position(|(_, l)| l.contains("loop")) {
        sent[..at + 2].rotate_right(2);
    }
    assert_eq!(sent, pairs);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_that_is_down_is_skipped_and_the_shadow_still_plays() {
    let mut backup = FakeServer::start().await;
    // A port nothing listens on.
    let dead = {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        i32::from(listener.local_addr().unwrap().port())
    };

    let folder = tempfile::tempdir().unwrap();
    let database =
        Arc::new(caspar_db::Database::open(folder.path().join("Database.s3db")).unwrap());
    database.initialize().unwrap();
    database.insert_device(&server("main", dead, "No")).unwrap();
    database
        .insert_device(&server("backup", backup.port, "Yes"))
        .unwrap();
    set(&database, "DelayType", "Milliseconds");

    let devices = DeviceManager::new(
        Arc::clone(&database) as Arc<dyn Store>,
        AmcpDevice::factory(),
    );
    devices.initialize();
    backup.greeted(&devices, "backup").await;

    let mut rundown: Rundown<TestCommand> = Rundown::new(TriggerBanks::new());
    let a = add(&mut rundown, None, movie("a", |c| c.delay = 100));
    let env = CoreEnv::new(Arc::clone(&database), devices.clone());
    let host = CoreHost::new(env.clone(), Arc::new(EventManager::new()));
    let (onair, _events) = OnAir::spawn(rundown, Arc::new(env), Arc::new(host));

    let zero = Instant::now();
    onair.execute(PlayoutType::Play, ActionSource::KeyPress, Some(a), false);
    let (_, line) = within("the shadow's reset", backup.lines.recv())
        .await
        .unwrap();
    assert_eq!(line, "MIXER 1-10 CLEAR");
    let (at, line) = within("the shadow's command", backup.lines.recv())
        .await
        .unwrap();
    assert_eq!(line, "PLAY 1-10 \"a\" CUT 0 Linear RIGHT");
    let at = at.saturating_duration_since(zero).as_millis() as u64;
    assert!((100..=100 + LATE).contains(&at), "read at {at} ms");
}
