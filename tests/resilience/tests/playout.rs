//! A rundown on air (`caspar_onair::OnAir` over `caspar_core`'s device
//! manager) while its server restarts in the middle of an autoplay group.
//!
//! What the original does, and so what this expects: the group's timers run
//! on in the client whatever the server does; a command due while the server
//! is down is not sent (AmcpDevice::writeMessage drops it) and not kept for
//! later; once the client has reconnected, the rest of the group plays on
//! the new connection at the times it always would have.

#[path = "../../../crates/caspar-onair/tests/common/mod.rs"]
mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use caspar_amcp::connection::ConnectOptions;
use caspar_amcp::resolve::SharedResolver;
use caspar_core::interfaces::Store;
use caspar_core::{AmcpDevice, DeviceManager, EventManager};
use caspar_db::{ConfigurationModel, DeviceModel};
use caspar_onair::{CoreEnv, CoreHost, OnAir};
use caspar_resilience::{eventually, Behaviour, FakeServer, Line};
use caspar_rundown::{ActionSource, Item, ItemId, PlayoutType, Rundown, TriggerBanks};
use common::{group, still, TestCommand};

const INTERVAL: Duration = Duration::from_millis(300);
const STEP: u64 = 300;
/// How early a command may look. The engine's clock counts whole milliseconds,
/// as the C++ client's does, so a delay runs from the start of the millisecond
/// the key press or report fell in: up to 1 ms before the moment noted here.
const EARLY: u64 = 1;
const NAMES: [&str; 8] = [
    "one", "two", "three", "four", "five", "six", "seven", "eight",
];

fn set(database: &caspar_db::Database, name: &str, value: &str) {
    database.update_configuration(&ConfigurationModel::new(0, name, value));
    assert_eq!(Store::get_configuration_by_name(database, name), value);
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

/// Whether `line` plays the still `name` (the transition's wording is
/// `caspar-playout`'s business, not this test's).
fn plays_still(line: &str, name: &str) -> bool {
    line.starts_with(&format!("PLAY 1-20 \"{name}\""))
}

/// The PLAY lines among `lines`, as (connection, still name, ms after zero).
fn plays(lines: &[Line], zero: Instant) -> Vec<(usize, String, u64)> {
    lines
        .iter()
        .filter_map(|line| {
            NAMES
                .iter()
                .find(|name| plays_still(&line.text, name))
                .map(|name| {
                    (
                        line.connection,
                        name.to_string(),
                        line.at.saturating_duration_since(zero).as_millis() as u64,
                    )
                })
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_restart_in_the_middle_of_a_group_loses_only_what_was_due_while_it_was_down() {
    let mut server = FakeServer::start(Behaviour::Answer).await;

    let folder = tempfile::tempdir().unwrap();
    let database =
        Arc::new(caspar_db::Database::open(folder.path().join("Database.s3db")).unwrap());
    database.initialize().unwrap();
    database
        .insert_device(&DeviceModel::new(
            0,
            "main",
            "127.0.0.1",
            i32::from(server.port()),
            "",
            "",
            "",
            "",
            "No",
            1,
            "PAL",
            0,
            0,
        ))
        .unwrap();
    set(&database, "DelayType", "Milliseconds");
    set(&database, "DurationUnit", "Milliseconds");

    let devices = DeviceManager::new(
        Arc::clone(&database) as Arc<dyn Store>,
        AmcpDevice::factory_with(
            ConnectOptions::with_interval(INTERVAL),
            SharedResolver::default(),
        ),
    );
    devices.initialize();
    eventually("the connection", Duration::from_secs(5), || {
        devices
            .device_by_name("main")
            .is_some_and(|d| d.is_connected())
    })
    .await;
    server.served(1, Duration::from_secs(5)).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    server.drain();

    // An autoplay group: each still hands over when its 300 ms are up.
    let mut rundown: Rundown<TestCommand> = Rundown::new(TriggerBanks::new());
    let chain = add(
        &mut rundown,
        None,
        group("Chain", |b, _| b.auto_play = true),
    );
    for name in NAMES {
        add(
            &mut rundown,
            Some(chain),
            still(name, |c| {
                c.videolayer = 20;
                c.duration = STEP as i32;
                c.auto_play = true;
            }),
        );
    }
    let env = CoreEnv::new(Arc::clone(&database), devices.clone());
    let host = CoreHost::new(env.clone(), Arc::new(EventManager::new()));
    // A rehearsal with a rundown of its own, now and once more from a timer:
    // a program's code is read from disk when it first runs, and a runner's
    // slow disk held the first play up for 0.3 s.
    let mut rehearsal: Rundown<TestCommand> = Rundown::new(TriggerBanks::new());
    let rehearsed = add(
        &mut rehearsal,
        None,
        still("rehearsal", |c| c.duration = 100),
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
    let mut read = Vec::new();
    eventually("the rehearsal", Duration::from_secs(10), || {
        read.extend(server.drain());
        read.iter().any(|line| line.text.starts_with("STOP"))
    })
    .await;
    drop(warm_up);

    let (onair, _events) = OnAir::spawn(rundown, Arc::new(env), Arc::new(host));

    let zero = Instant::now();
    onair.execute(
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(chain),
        false,
    );

    // "three" goes out at 600 ms. At 700 the server goes away; at 800 it
    // listens again. The client saw the drop at 700 and tries again one
    // interval later, at 1000: "four" (900) is due while it is down.
    tokio::time::sleep_until((zero + Duration::from_millis(700)).into()).await;
    server.stop();
    tokio::time::sleep_until((zero + Duration::from_millis(800)).into()).await;
    server.restart().await;
    tokio::time::sleep_until((zero + Duration::from_millis(STEP * 8 + 500)).into()).await;

    let lines = server.drain();
    let got = plays(&lines, zero);
    let order: Vec<(usize, &str)> = got.iter().map(|(c, n, _)| (*c, n.as_str())).collect();
    assert_eq!(
        order,
        vec![
            (1, "one"),
            (1, "two"),
            (1, "three"),
            (2, "five"),
            (2, "six"),
            (2, "seven"),
            (2, "eight"),
        ],
        "what the server read, by connection"
    );
    // The schedule did not slip across the outage.
    for (_, name, at) in &got {
        let due = STEP * NAMES.iter().position(|n| n == name).unwrap() as u64;
        assert!(
            *at + EARLY >= due && *at <= due + 250,
            "{name} read at {at} ms, due at {due} ms"
        );
    }
    // One reconnect (the reload it triggers is checked in tests/client.rs,
    // which runs the library manager).
    assert_eq!(server.accepted(), 2);

    // Playout is whole again: the group plays from the top.
    let again = Instant::now();
    onair.execute(
        PlayoutType::Play,
        ActionSource::KeyPress,
        Some(chain),
        false,
    );
    tokio::time::sleep(Duration::from_millis(STEP * 8 + 300)).await;
    let got: Vec<(usize, String)> = plays(&server.drain(), again)
        .into_iter()
        .map(|(c, n, _)| (c, n))
        .collect();
    let all: Vec<(usize, String)> = NAMES.iter().map(|n| (2, n.to_string())).collect();
    assert_eq!(got, all);

    devices.uninitialize();
}
