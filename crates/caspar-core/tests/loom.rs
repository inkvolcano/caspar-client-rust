//! Loom models of the parts shared between the window's thread and the
//! runtime's tasks (item 355): [`Bus`] and the GPI handle/runtime pair.
//!
//! Loom runs each model under every interleaving of its threads (bounded by
//! `LOOM_MAX_PREEMPTIONS`), on the real `Bus` and `GpiRuntime` code: built
//! with `--cfg caspar_loom` their mutexes, atomics and channels are loom's
//! (`caspar_core::sync::shim`). Run with
//!
//! ```text
//! RUSTFLAGS="--cfg caspar_loom" CARGO_TARGET_DIR=target/loom \
//!   cargo test -p caspar-core --test loom --release
//! ```
//!
//! Without the cfg this file is empty. docs/concurrency.md lists what is
//! modelled and what is not.

#![cfg(caspar_loom)]

use caspar_core::bus::Bus;
use caspar_core::loom_mpsc::unbounded_channel;
use caspar_core::{GpiBindings, GpiCommand, GpiRuntime, GpiUpdate};
use caspar_db::PlayoutType;
use caspar_gpi::GpiEvent;
use loom::thread;

/// `loom::model` with a preemption bound: `LOOM_MAX_PREEMPTIONS` when set,
/// 3 otherwise (unbounded, the waiting-subscriber model alone runs for
/// hours; bugs of this kind need very few preemptions to show).
fn model(f: impl Fn() + Sync + Send + 'static) {
    let mut builder = loom::model::Builder::new();
    if builder.preemption_bound.is_none() {
        builder.preemption_bound = Some(3);
    }
    builder.check(f);
}

/// Whether `seen` holds `a` before `b` wherever it holds both.
fn in_order(seen: &[u32], a: u32, b: u32) -> bool {
    match (
        seen.iter().position(|&x| x == a),
        seen.iter().position(|&x| x == b),
    ) {
        (Some(i), Some(j)) => i < j,
        _ => true,
    }
}

/// Two threads publish at once to two subscribers: each subscriber gets
/// every event, each publisher's in the order it published them, and both
/// subscribers see the same order (Qt calls the slots of one signal in one
/// order for every emit; queued delivery keeps it per receiver).
#[test]
fn concurrent_publishers_reach_every_subscriber_in_one_order() {
    model(|| {
        let bus = Bus::new();
        let mut first = bus.subscribe();
        let mut second = bus.subscribe();

        let a = bus.clone();
        let t = thread::spawn(move || {
            assert_eq!(a.publish(1u32), 2);
            assert_eq!(a.publish(2), 2);
        });
        assert_eq!(bus.publish(10), 2);
        assert_eq!(bus.publish(20), 2);
        t.join().unwrap();

        let one = first.drain();
        let two = second.drain();
        assert_eq!(one.len(), 4);
        assert_eq!(one, two);
        assert!(in_order(&one, 1, 2));
        assert!(in_order(&one, 10, 20));
    });
}

/// A subscription made or dropped while another thread publishes: the late
/// subscriber gets everything published after `subscribe` returned and
/// nothing twice; the dropped one is pruned and never counted again; the
/// one that stays loses nothing.
#[test]
fn subscribing_and_dropping_while_publishing() {
    model(|| {
        let bus = Bus::new();
        let mut stays = bus.subscribe();
        let leaves = bus.subscribe();

        let publisher = bus.clone();
        let t = thread::spawn(move || {
            let first = publisher.publish(1u32);
            let second = publisher.publish(2);
            // Once a publish missed the dropped subscriber, so do the later
            // ones; and the late subscriber is never lost once counted.
            assert!((1..=3).contains(&first));
            assert!((1..=3).contains(&second));
        });

        drop(leaves);
        let mut late = bus.subscribe();
        bus.publish(3);
        t.join().unwrap();

        let kept = stays.drain();
        assert_eq!(kept.len(), 3);
        assert!(in_order(&kept, 1, 2));
        // The late subscriber gets 3 (published after it subscribed, on
        // this thread) and, of 1 and 2, what came after it subscribed: a
        // suffix. What it shares with the first subscriber comes in the
        // same order.
        let got = late.drain();
        assert_eq!(got.iter().filter(|&&x| x == 3).count(), 1, "{got:?}");
        let theirs: Vec<u32> = got.iter().copied().filter(|&x| x != 3).collect();
        assert!(
            matches!(theirs.as_slice(), [] | [2] | [1, 2]),
            "late subscriber got {got:?}"
        );
        let shared: Vec<u32> = kept.iter().copied().filter(|x| got.contains(x)).collect();
        assert_eq!(shared, got);
        assert_eq!(bus.subscriber_count(), 2);
    });
}

/// `recv().await` on one thread while another publishes and then lets the
/// bus go: every event arrives, then `None` (the window's subscriptions end
/// when the core is dropped on quit).
#[test]
fn a_waiting_subscriber_wakes_for_each_event_and_ends_with_the_bus() {
    model(|| {
        let bus = Bus::new();
        let mut subscription = bus.subscribe();
        let t = thread::spawn(move || {
            bus.publish(1u32);
            bus.publish(2);
            drop(bus);
        });
        let got = loom::future::block_on(async {
            let mut got = Vec::new();
            while let Some(event) = subscription.recv().await {
                got.push(event);
            }
            got
        });
        t.join().unwrap();
        assert_eq!(got, vec![1, 2]);
    });
}

fn bindings() -> GpiBindings {
    let mut bindings = GpiBindings::default();
    bindings.set(1, PlayoutType::Play);
    bindings
}

/// The box's events arrive from the device task while the window pumps:
/// every pulse with a binding comes out once and in order, connection
/// changes in order, and once the last change is pumped `is_connected` on
/// any handle answers it.
#[test]
fn gpi_events_and_the_connected_flag_under_pumping() {
    model(|| {
        let (commands, _worker) = unbounded_channel();
        let (events, device) = unbounded_channel();
        let mut runtime = GpiRuntime::new(commands, device, bindings());
        let handle = runtime.handle();

        let box_task = thread::spawn(move || {
            events.send(GpiEvent::ConnectionStateChanged(true)).unwrap();
            events.send(GpiEvent::GpiTriggered(1)).unwrap();
            events.send(GpiEvent::GpiTriggered(7)).unwrap(); // no binding
            events
                .send(GpiEvent::ConnectionStateChanged(false))
                .unwrap();
        });
        // A GPI Output item drawing its "disconnected" label meanwhile.
        let reader = thread::spawn(move || handle.is_connected());

        let mut updates = runtime.pump();
        box_task.join().unwrap();
        updates.extend(runtime.pump());
        let _ = reader.join().unwrap();

        assert_eq!(
            updates,
            vec![
                GpiUpdate::ConnectionStateChanged(true),
                GpiUpdate::Pulse {
                    port: 1,
                    playout: PlayoutType::Play
                },
                GpiUpdate::ConnectionStateChanged(false),
            ]
        );
        assert!(!runtime.is_connected());
    });
}

/// Commands from the window and from a handle on another thread (Settings,
/// a GPI Output item) reach the worker whole, each sender's in its order;
/// once the runtime and every handle are gone the worker's queue ends, so
/// `run_worker` returns on quit.
#[test]
fn gpi_commands_keep_their_order_and_the_worker_ends_with_the_handles() {
    model(|| {
        let (commands, mut worker) = unbounded_channel();
        let (_events, device) = unbounded_channel::<GpiEvent>();
        let runtime = GpiRuntime::new(commands, device, bindings());
        let handle = runtime.handle();

        let settings = thread::spawn(move || {
            handle.setup_gpo_port(2, 100, true);
            handle.trigger(2);
        });
        runtime.handle().reinitialize();
        drop(runtime);
        settings.join().unwrap();

        let got = loom::future::block_on(async {
            let mut got = Vec::new();
            while let Some(command) = worker.recv().await {
                got.push(command);
            }
            got
        });
        assert_eq!(got.len(), 3);
        let setup = got
            .iter()
            .position(|c| matches!(c, GpiCommand::SetupGpoPort { .. }))
            .unwrap();
        let trigger = got
            .iter()
            .position(|c| *c == GpiCommand::Trigger { gpo: 2 })
            .unwrap();
        assert!(setup < trigger);
    });
}
