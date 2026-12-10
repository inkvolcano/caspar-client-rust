//! Port of src/Tests/OscSubscriptionRegistryTest.cpp.

use std::sync::{Arc, Mutex};

use caspar_osc::{OscSubscription, OscSubscriptionRegistry, OscValue};

type Calls = Vec<(String, Vec<OscValue>)>;

/// QSignalSpy on `subscriptionReceived`.
#[derive(Clone, Default)]
struct Spy(Arc<Mutex<Calls>>);

impl Spy {
    fn count(&self) -> usize {
        self.0.lock().unwrap().len()
    }

    fn subscribe(&self, registry: &Arc<OscSubscriptionRegistry>, path: &str) -> OscSubscription {
        let calls = Arc::clone(&self.0);
        OscSubscription::new(registry, path, move |path, arguments| {
            calls
                .lock()
                .unwrap()
                .push((path.to_owned(), arguments.to_vec()));
        })
    }
}

fn registry() -> Arc<OscSubscriptionRegistry> {
    Arc::new(OscSubscriptionRegistry::new())
}

#[test]
fn exact_match_dispatch() {
    let registry = registry();
    let spy = Spy::default();
    let _sub = spy.subscribe(&registry, "/channel/1/time");

    registry.dispatch("/channel/1/time", &[OscValue::Int(42)]);

    assert_eq!(spy.count(), 1);
}

#[test]
fn suffix_match_with_ip_prefix() {
    let registry = registry();
    let spy = Spy::default();
    let _sub = spy.subscribe(&registry, "/channel/1/time");

    registry.dispatch("192.168.1.5/channel/1/time", &[OscValue::Int(100)]);

    assert_eq!(spy.count(), 1);
    // The subscriber hears its own path, not the event's.
    assert_eq!(
        spy.0.lock().unwrap()[0],
        ("/channel/1/time".to_owned(), vec![OscValue::Int(100)])
    );
}

#[test]
fn no_match_no_notification() {
    let registry = registry();
    let spy = Spy::default();
    let _sub = spy.subscribe(&registry, "/channel/1/time");

    registry.dispatch("/channel/2/time", &[]);

    assert_eq!(spy.count(), 0);
}

#[test]
fn unsubscribe_stops_notification() {
    let registry = registry();
    let spy = Spy::default();
    let sub = spy.subscribe(&registry, "/test/path");
    drop(sub);

    registry.dispatch("/test/path", &[]);

    assert_eq!(spy.count(), 0);
    assert_eq!(registry.subscriber_count("/test/path"), 0);
}

#[test]
fn multiple_subscribers_same_path() {
    let registry = registry();
    let spy1 = Spy::default();
    let spy2 = Spy::default();
    let _sub1 = spy1.subscribe(&registry, "/path");
    let _sub2 = spy2.subscribe(&registry, "/path");

    registry.dispatch("/path", &[]);

    assert_eq!(spy1.count(), 1);
    assert_eq!(spy2.count(), 1);
}

#[test]
fn dispatch_non_existent_path_no_crash() {
    let registry = registry();
    registry.dispatch("/nonexistent", &[OscValue::String("data".into())]);
    // Should not crash.
}

#[test]
fn path_without_slash_no_false_suffix_match() {
    let registry = registry();
    let spy = Spy::default();
    let _sub = spy.subscribe(&registry, "/test");

    // eventPath "noSlashPrefix" has no slash — should not trigger suffix match.
    registry.dispatch("noSlashPrefix", &[]);

    assert_eq!(spy.count(), 0);
}

// Beyond the C++ suite: behaviour the registry has that the client relies on.

#[test]
fn unsubscribing_one_of_two_keeps_the_other() {
    let registry = registry();
    let spy1 = Spy::default();
    let spy2 = Spy::default();
    let sub1 = spy1.subscribe(&registry, "/path");
    let _sub2 = spy2.subscribe(&registry, "/path");
    drop(sub1);

    registry.dispatch("/path", &[]);

    assert_eq!(spy1.count(), 0);
    assert_eq!(spy2.count(), 1);
}

#[test]
fn a_leading_slash_is_not_a_prefix() {
    // indexOf('/') == 0: only the exact match is tried, so the event is not
    // delivered twice to the same subscription.
    let registry = registry();
    let spy = Spy::default();
    let _sub = spy.subscribe(&registry, "/a/b");

    registry.dispatch("/a/b", &[]);

    assert_eq!(spy.count(), 1);
}

#[test]
fn the_suffix_starts_at_the_first_slash() {
    let registry = registry();
    let spy = Spy::default();
    let _sub = spy.subscribe(&registry, "/b");

    registry.dispatch("10.0.0.1/a/b", &[]);

    assert_eq!(spy.count(), 0);
}

// difference: osc/subscription-handlers-run-snapshot-subscribers
#[test]
fn a_handler_may_unsubscribe_during_dispatch() {
    let registry = registry();
    let slot: Arc<Mutex<Option<OscSubscription>>> = Arc::default();
    let inner = Arc::clone(&slot);
    let sub = OscSubscription::new(&registry, "/once", move |_, _| {
        inner.lock().unwrap().take();
    });
    *slot.lock().unwrap() = Some(sub);

    registry.dispatch("/once", &[]);
    registry.dispatch("/once", &[]);

    assert_eq!(registry.subscriber_count("/once"), 0);
}

// difference: osc/subscription-handlers-run-snapshot-subscribers
#[test]
fn a_subscription_dropped_by_an_earlier_handler_is_not_called() {
    // A /control handler that deletes another rundown item: that item's
    // handler must not run against it afterwards in the same dispatch.
    let registry = registry();
    let victim_spy = Spy::default();
    let victim: Arc<Mutex<Option<OscSubscription>>> = Arc::default();
    let inner = Arc::clone(&victim);
    let _killer = OscSubscription::new(&registry, "/control/x/play", move |_, _| {
        inner.lock().unwrap().take();
    });
    *victim.lock().unwrap() = Some(victim_spy.subscribe(&registry, "/control/x/play"));

    registry.dispatch("/control/x/play", &[]);

    assert_eq!(victim_spy.count(), 0);
    assert_eq!(registry.subscriber_count("/control/x/play"), 1);
}
