//! Ported from `src/Tests/DeviceManagerLockingTest.cpp`, then the locking the
//! suite does not reach: global locks seen from each server, and timed locks.
//!
//! The original tests share one global `DeviceManager` and clean it first;
//! each test here has its own, with no servers unless it adds them.

mod common;

use std::collections::BTreeSet;
use std::time::Duration;

use caspar_core::bus::Subscription;
use caspar_core::device_manager::DeviceManagerEvent;
use common::{server, Rig};

/// `(device name, channel, locked)` for each lock change heard so far.
fn lock_changes(spy: &mut Subscription<DeviceManagerEvent>) -> Vec<(String, i32, bool)> {
    spy.drain()
        .into_iter()
        .filter_map(|event| match event {
            DeviceManagerEvent::ChannelLockChanged {
                device_name,
                channel,
                locked,
            } => Some((device_name, channel, locked)),
            _ => None,
        })
        .collect()
}

/// Every lock change and tick heard so far, one line each.
fn heard(spy: &mut Subscription<DeviceManagerEvent>) -> Vec<String> {
    spy.drain()
        .into_iter()
        .map(|event| match event {
            DeviceManagerEvent::ChannelLockChanged {
                device_name,
                channel,
                locked,
            } => format!("lock {device_name} {channel} {locked}"),
            DeviceManagerEvent::TimedLockTick {
                device_name,
                channel,
                remaining_secs,
            } => format!("tick {device_name} {channel} {remaining_secs}"),
            other => format!("{other:?}"),
        })
        .collect()
}

#[test]
fn toggle_channel_lock() {
    let dm = Rig::new().devices;

    // Ensure clean state.
    if dm.is_channel_locked("TestDevice", 1) {
        dm.toggle_channel_lock("TestDevice", 1);
    }

    assert!(!dm.is_channel_locked("TestDevice", 1));
    dm.toggle_channel_lock("TestDevice", 1);
    assert!(dm.is_channel_locked("TestDevice", 1));
    dm.toggle_channel_lock("TestDevice", 1);
    assert!(!dm.is_channel_locked("TestDevice", 1));
}

#[test]
fn global_channel_lock() {
    let dm = Rig::new().devices;

    // Ensure clean state.
    if dm.global_locked_channels().contains(&2) {
        dm.toggle_global_channel_lock(2);
    }

    assert!(!dm.is_channel_locked("AnyDevice", 2));
    dm.toggle_global_channel_lock(2);
    // Global lock should make any device's channel locked.
    assert!(dm.is_channel_locked("AnyDevice", 2));
    dm.toggle_global_channel_lock(2);
    assert!(!dm.is_channel_locked("AnyDevice", 2));
}

#[test]
fn get_locked_channels() {
    let dm = Rig::new().devices;

    // Clean state.
    for ch in dm.locked_channels("LockTest") {
        dm.toggle_channel_lock("LockTest", ch);
    }

    dm.toggle_channel_lock("LockTest", 3);
    dm.toggle_channel_lock("LockTest", 5);

    let locked = dm.locked_channels("LockTest");
    assert!(locked.contains(&3));
    assert!(locked.contains(&5));
    assert_eq!(locked.len(), 2);

    // Cleanup.
    dm.toggle_channel_lock("LockTest", 3);
    dm.toggle_channel_lock("LockTest", 5);
}

#[test]
fn channel_lock_changed_signal() {
    let dm = Rig::new().devices;

    // Ensure clean.
    if dm.is_channel_locked("SigTest", 1) {
        dm.toggle_channel_lock("SigTest", 1);
    }

    let mut spy = dm.subscribe();
    dm.toggle_channel_lock("SigTest", 1);
    assert_eq!(spy.len(), 1);
    assert_eq!(
        lock_changes(&mut spy),
        vec![("SigTest".to_string(), 1, true)]
    );

    // Cleanup.
    dm.toggle_channel_lock("SigTest", 1);
}

// ---------------------------------------------------------------------------
// Not in the original suite.
// ---------------------------------------------------------------------------

#[test]
fn a_lock_is_per_server_and_per_channel() {
    let dm = Rig::new().devices;
    dm.toggle_channel_lock("A", 1);
    assert!(dm.is_channel_locked("A", 1));
    assert!(!dm.is_channel_locked("A", 2));
    assert!(!dm.is_channel_locked("B", 1));
    assert!(dm.locked_channels("B").is_empty());
    assert!(dm.global_locked_channels().is_empty());
}

#[test]
fn unlocking_says_so() {
    let dm = Rig::new().devices;
    let mut spy = dm.subscribe();
    dm.toggle_channel_lock("A", 1);
    dm.toggle_channel_lock("A", 1);
    assert_eq!(
        lock_changes(&mut spy),
        vec![("A".to_string(), 1, true), ("A".to_string(), 1, false)]
    );
}

#[test]
fn unlocking_a_channel_that_is_also_locked_globally_reports_it_still_locked() {
    let dm = Rig::new().devices;
    dm.toggle_channel_lock("A", 1);
    dm.toggle_global_channel_lock(1);

    let mut spy = dm.subscribe();
    dm.toggle_channel_lock("A", 1);
    assert_eq!(lock_changes(&mut spy), vec![("A".to_string(), 1, true)]);
    assert!(dm.is_channel_locked("A", 1));
    assert!(dm.locked_channels("A").is_empty());
}

#[test]
fn a_global_lock_is_reported_for_each_server_in_name_order_then_for_all() {
    let rig = Rig::new();
    rig.database.set_devices(vec![
        server("Zulu", "10.0.0.3"),
        server("Alpha", "10.0.0.1"),
        server("Mike", "10.0.0.2"),
    ]);
    rig.devices.initialize();
    rig.devices.toggle_channel_lock("Mike", 4);

    let mut spy = rig.devices.subscribe();
    rig.devices.toggle_global_channel_lock(4);
    assert_eq!(
        lock_changes(&mut spy),
        vec![
            ("Alpha".to_string(), 4, true),
            ("Mike".to_string(), 4, true),
            ("Zulu".to_string(), 4, true),
            (String::new(), 4, true),
        ]
    );
    assert_eq!(rig.devices.global_locked_channels(), BTreeSet::from([4]));

    // Lifting it leaves the server that has its own lock locked.
    rig.devices.toggle_global_channel_lock(4);
    assert_eq!(
        lock_changes(&mut spy),
        vec![
            ("Alpha".to_string(), 4, false),
            ("Mike".to_string(), 4, true),
            ("Zulu".to_string(), 4, false),
            (String::new(), 4, false),
        ]
    );
    assert!(rig.devices.is_channel_locked("Mike", 4));
    assert!(!rig.devices.is_channel_locked("Alpha", 4));
}

#[test]
fn a_global_lock_with_no_servers_is_reported_once() {
    let dm = Rig::new().devices;
    let mut spy = dm.subscribe();
    dm.toggle_global_channel_lock(7);
    assert_eq!(lock_changes(&mut spy), vec![(String::new(), 7, true)]);
}

#[tokio::test(start_paused = true)]
async fn a_timed_lock_counts_down_and_unlocks() {
    let dm = Rig::new().devices;
    let mut spy = dm.subscribe();

    dm.set_timed_channel_lock("A", 1, 3);
    assert!(dm.is_channel_locked("A", 1));
    assert!(dm.is_timed_lock("A", 1));
    assert_eq!(dm.remaining_lock_seconds("A", 1), 3);
    assert_eq!(heard(&mut spy), vec!["lock A 1 true", "tick A 1 3"]);

    tokio::time::sleep(Duration::from_millis(1050)).await;
    assert_eq!(heard(&mut spy), vec!["tick A 1 2"]);
    assert_eq!(dm.remaining_lock_seconds("A", 1), 2);

    tokio::time::sleep(Duration::from_millis(1000)).await;
    assert_eq!(heard(&mut spy), vec!["tick A 1 1"]);

    tokio::time::sleep(Duration::from_millis(1000)).await;
    assert_eq!(heard(&mut spy), vec!["lock A 1 false"]);
    assert!(!dm.is_channel_locked("A", 1));
    assert!(!dm.is_timed_lock("A", 1));
    assert_eq!(dm.remaining_lock_seconds("A", 1), 0);

    // The timer has stopped: nothing more is said.
    tokio::time::sleep(Duration::from_secs(10)).await;
    assert!(heard(&mut spy).is_empty());
}

#[tokio::test(start_paused = true)]
async fn toggling_by_hand_cancels_a_timed_lock() {
    let dm = Rig::new().devices;
    dm.set_timed_channel_lock("A", 1, 30);
    let mut spy = dm.subscribe();

    // The channel is locked, so the toggle unlocks it.
    dm.toggle_channel_lock("A", 1);
    assert_eq!(heard(&mut spy), vec!["lock A 1 false"]);
    assert!(!dm.is_timed_lock("A", 1));
    assert_eq!(dm.remaining_lock_seconds("A", 1), 0);

    tokio::time::sleep(Duration::from_secs(60)).await;
    assert!(heard(&mut spy).is_empty());
    assert!(!dm.is_channel_locked("A", 1));
}

#[tokio::test(start_paused = true)]
async fn setting_a_timed_lock_again_starts_it_over() {
    let dm = Rig::new().devices;
    dm.set_timed_channel_lock("A", 1, 5);
    tokio::time::sleep(Duration::from_millis(3500)).await;
    assert_eq!(dm.remaining_lock_seconds("A", 1), 2);

    let mut spy = dm.subscribe();
    dm.set_timed_channel_lock("A", 1, 10);
    assert_eq!(heard(&mut spy), vec!["lock A 1 true", "tick A 1 10"]);
    assert_eq!(dm.remaining_lock_seconds("A", 1), 10);
    assert_eq!(dm.locked_channels("A"), BTreeSet::from([1]));
}

#[tokio::test(start_paused = true)]
async fn timed_locks_tick_in_server_then_channel_order_and_end_separately() {
    let dm = Rig::new().devices;
    dm.set_timed_channel_lock("B", 2, 2);
    dm.set_timed_channel_lock("A", 3, 3);
    dm.set_timed_channel_lock("A", 1, 1);
    let mut spy = dm.subscribe();

    tokio::time::sleep(Duration::from_millis(1050)).await;
    // The ones still running are reported first, the expired one after.
    assert_eq!(
        heard(&mut spy),
        vec!["tick A 3 2", "tick B 2 1", "lock A 1 false"]
    );

    tokio::time::sleep(Duration::from_millis(1000)).await;
    assert_eq!(heard(&mut spy), vec!["tick A 3 1", "lock B 2 false"]);

    tokio::time::sleep(Duration::from_millis(1000)).await;
    assert_eq!(heard(&mut spy), vec!["lock A 3 false"]);
    assert!(dm.locked_channels("A").is_empty());
    assert!(dm.locked_channels("B").is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_timed_lock_that_runs_out_under_a_global_lock_stays_locked() {
    let dm = Rig::new().devices;
    dm.toggle_global_channel_lock(1);
    dm.set_timed_channel_lock("A", 1, 1);
    let mut spy = dm.subscribe();

    tokio::time::sleep(Duration::from_millis(1050)).await;
    assert_eq!(heard(&mut spy), vec!["lock A 1 true"]);
    assert!(dm.is_channel_locked("A", 1));
    assert!(!dm.is_timed_lock("A", 1));
    assert!(dm.locked_channels("A").is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_timed_lock_set_after_the_last_ended_ticks_on_its_own_clock() {
    let dm = Rig::new().devices;
    dm.set_timed_channel_lock("A", 1, 1);
    tokio::time::sleep(Duration::from_millis(1050)).await;
    assert!(!dm.is_channel_locked("A", 1));

    // 400 ms into what would have been the old timer's next second.
    tokio::time::sleep(Duration::from_millis(350)).await;
    let mut spy = dm.subscribe();
    dm.set_timed_channel_lock("A", 1, 2);
    heard(&mut spy);

    // The old timer would tick 600 ms from now; the new one a second from now.
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(heard(&mut spy).is_empty());
    tokio::time::sleep(Duration::from_millis(350)).await;
    assert_eq!(heard(&mut spy), vec!["tick A 1 1"]);
}

#[test]
fn without_a_runtime_a_timed_lock_still_runs_out() {
    // The window sets timed locks from its UI thread, which has no tokio
    // runtime: the lock must end by itself, as the original's QTimer does.
    let dm = Rig::new().devices;
    let mut spy = dm.subscribe();
    dm.set_timed_channel_lock("A", 1, 1);
    assert_eq!(heard(&mut spy), vec!["lock A 1 true", "tick A 1 1"]);
    assert!(dm.is_channel_locked("A", 1));

    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while dm.is_channel_locked("A", 1) && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!dm.is_channel_locked("A", 1), "the lock never ran out");
    assert!(!dm.is_timed_lock("A", 1));
    assert_eq!(heard(&mut spy), vec!["lock A 1 false"]);
}

#[test]
fn without_a_runtime_the_caller_may_still_tick() {
    let dm = Rig::new().devices;
    let mut spy = dm.subscribe();
    dm.set_timed_channel_lock("A", 1, 0);
    assert_eq!(heard(&mut spy), vec!["lock A 1 true", "tick A 1 0"]);
    assert!(dm.is_timed_lock("A", 1));

    dm.timed_lock_tick_update();
    assert_eq!(heard(&mut spy), vec!["lock A 1 false"]);
    assert!(!dm.is_timed_lock("A", 1));
}

/// Work item 295: the client stopped (SIGSTOP, a machine asleep) for half a
/// minute with a timed lock running. The original's one-second QTimer fires
/// once when it wakes, with the time that is really left; it does not
/// replay the thirty seconds it missed.
#[tokio::test(start_paused = true)]
async fn a_stall_gives_one_timed_lock_tick_not_one_per_missed_second() {
    let dm = Rig::new().devices;
    let mut spy = dm.subscribe();
    dm.set_timed_channel_lock("A", 1, 120);
    tokio::time::sleep(Duration::from_millis(1050)).await;
    assert_eq!(
        heard(&mut spy),
        vec!["lock A 1 true", "tick A 1 120", "tick A 1 119"]
    );

    // Asleep: nothing runs, the clock goes on.
    tokio::time::advance(Duration::from_secs(30)).await;
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
    assert_eq!(heard(&mut spy), vec!["tick A 1 89"]);
    // Then once a second again, from the wake.
    tokio::time::sleep(Duration::from_millis(1050)).await;
    assert_eq!(heard(&mut spy), vec!["tick A 1 88"]);
}
