//! The subscription handles name their path, the process-wide registry is
//! one registry, and send errors read as the log shows them.

use std::sync::Arc;

use caspar_osc::sender::SendError;
use caspar_osc::{OscSubscription, OscSubscriptionRegistry};

#[test]
fn subscriptions_name_their_path() {
    let registry = Arc::new(OscSubscriptionRegistry::new());
    let id = registry.subscribe("/channel/1/stage/layer/10/file/time", Arc::new(|_, _| {}));
    assert_eq!(id.path(), "/channel/1/stage/layer/10/file/time");
    let subscription = OscSubscription::new(&registry, "/control/abc/play", |_, _| {});
    assert_eq!(subscription.path(), "/control/abc/play");
}

#[test]
fn the_process_wide_registry_is_one_registry() {
    let first = OscSubscriptionRegistry::instance();
    let second = OscSubscriptionRegistry::instance();
    assert!(Arc::ptr_eq(first, second));
    let path = "/registry_and_errors/global";
    let subscription = OscSubscription::global(path, |_, _| {});
    assert_eq!(second.subscriber_count(path), 1);
    drop(subscription);
    assert_eq!(first.subscriber_count(path), 0);
}

#[test]
fn send_errors_say_what_failed() {
    assert_eq!(
        SendError::Resolve("caspar.invalid".into()).to_string(),
        "unable to resolve caspar.invalid"
    );
    let io = std::io::Error::new(std::io::ErrorKind::Other, "network unreachable");
    assert_eq!(SendError::Io(io).to_string(), "network unreachable");
}
