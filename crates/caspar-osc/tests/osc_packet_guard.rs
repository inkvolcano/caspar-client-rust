//! Port of src/Tests/OscPacketGuardTest.cpp.
//!
//! One malformed UDP datagram used to end the client: oscpack throws while
//! parsing, and nothing on the OSC thread caught it. Both listeners bind
//! 0.0.0.0 and are on by default, on 3250 and 6250, so a stray byte from
//! anything on the venue network, or a truncated frame from the CasparCG
//! server itself, ended the process.
//!
//! The parse here returns an error instead of throwing, so there is nothing to
//! escape; these keep the guarantee that a bad datagram is dropped and the
//! next good one still arrives. No socket is opened: `process_packet` is what
//! the receive loop calls.

use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};

use caspar_osc::listener::{ControlListener, MonitorListener};
use caspar_osc::{OscSubscription, OscSubscriptionRegistry, OscValue};

/// A well formed OSC message: address, padded to four; a type tag string,
/// padded to four; then the argument, big endian.
fn osc_message(address: &str, value: i32) -> Vec<u8> {
    let mut packet = address.as_bytes().to_vec();
    packet.push(0);
    while !packet.len().is_multiple_of(4) {
        packet.push(0);
    }
    let mut tags = b",i".to_vec();
    tags.push(0);
    while !tags.len().is_multiple_of(4) {
        tags.push(0);
    }
    packet.extend_from_slice(&tags);
    packet.extend_from_slice(&value.to_be_bytes());
    packet
}

const FROM: Ipv4Addr = Ipv4Addr::LOCALHOST;

/// What the receive loop does with a datagram on the control port, up to the
/// registry.
fn feed(listener: &ControlListener, registry: &OscSubscriptionRegistry, bytes: &[u8]) {
    for event in listener.process_packet(bytes, FROM) {
        registry.dispatch(&event.path, &event.arguments);
    }
}

fn spy(
    registry: &Arc<OscSubscriptionRegistry>,
    path: &str,
) -> (OscSubscription, Arc<Mutex<usize>>) {
    let count = Arc::new(Mutex::new(0));
    let inner = Arc::clone(&count);
    let sub = OscSubscription::new(registry, path, move |_: &str, _: &[OscValue]| {
        *inner.lock().unwrap() += 1;
    });
    (sub, count)
}

#[test]
fn a_single_byte_does_not_end_the_control_listener() {
    let listener = ControlListener::new(3250);
    let registry = OscSubscriptionRegistry::new();

    // "message size must be multiple of four" - the cheapest throw there is.
    feed(&listener, &registry, b"x");
}

#[test]
fn an_empty_datagram_does_not_end_the_control_listener() {
    let listener = ControlListener::new(3250);
    let registry = OscSubscriptionRegistry::new();

    feed(&listener, &registry, b"");
}

#[test]
fn junk_of_a_legal_length_does_not_end_the_control_listener() {
    let listener = ControlListener::new(3250);
    let registry = OscSubscriptionRegistry::new();

    // A multiple of four, so it gets past the size check and dies further in:
    // no leading slash, no type tags, nothing terminated.
    feed(&listener, &registry, b"\xff\xfe\xfd\xfc");
    feed(&listener, &registry, b"/nope");
    feed(&listener, &registry, b"#bundle");
}

#[test]
fn the_monitor_listener_is_guarded_too() {
    // 6250 takes the server's own stream, so this one is not only exposed to
    // strangers - a truncated frame from the server reaches it.
    let mut listener = MonitorListener::new();

    listener.process_packet(b"x", FROM);
    listener.process_packet(b"", FROM);
    listener.process_packet(b"\xff\xfe\xfd\xfc", FROM);

    assert!(listener.take_batch().is_empty());
}

#[test]
fn a_valid_message_still_arrives() {
    // The guard must drop malformed packets, not swallow real ones. Without
    // this, catching everything and doing nothing would pass every test above.
    let listener = ControlListener::new(3250);
    let registry = Arc::new(OscSubscriptionRegistry::new());
    let (_subscription, count) = spy(&registry, "/control/abc/play");

    feed(&listener, &registry, &osc_message("/control/abc/play", 1));

    assert_eq!(*count.lock().unwrap(), 1);
}

#[test]
fn a_valid_message_after_a_bad_one_still_arrives() {
    // A dropped packet must not leave the listener wedged for the next one.
    let listener = ControlListener::new(3250);
    let registry = Arc::new(OscSubscriptionRegistry::new());
    let (_subscription, count) = spy(&registry, "/control/abc/stop");

    feed(&listener, &registry, b"x");
    feed(&listener, &registry, &osc_message("/control/abc/stop", 1));

    assert_eq!(*count.lock().unwrap(), 1);
}

// Beyond the C++ suite.

// difference: osc/bundle-element-size-0xfffffffc-hung-osc
#[test]
fn a_bundle_element_size_that_hung_oscpack_is_dropped() {
    // In oscpack `p += 4 + elementSize` wraps to `p += 0` for 0xFFFFFFFC and
    // the OSC thread spins for good. One datagram from anyone did it.
    let listener = ControlListener::new(3250);
    let registry = Arc::new(OscSubscriptionRegistry::new());
    let (_subscription, count) = spy(&registry, "/control/abc/play");

    let mut hang = b"#bundle\0".to_vec();
    hang.extend_from_slice(&1u64.to_be_bytes());
    hang.extend_from_slice(&0xFFFF_FFFCu32.to_be_bytes());
    feed(&listener, &registry, &hang);
    feed(&listener, &registry, &osc_message("/control/abc/play", 1));

    assert_eq!(*count.lock().unwrap(), 1);
}

#[test]
fn the_control_listener_passes_only_control_messages() {
    let listener = ControlListener::new(3250);
    let events = listener.process_packet(
        &osc_message("/channel/1/time", 1),
        Ipv4Addr::new(10, 1, 2, 3),
    );
    assert!(events.is_empty());

    let events = listener.process_packet(
        &osc_message("/control/x/play", 1),
        Ipv4Addr::new(10, 1, 2, 3),
    );
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].path, "10.1.2.3/control/x/play");
    assert_eq!(events[0].arguments, vec![OscValue::Int(1)]);
}

#[test]
fn the_monitor_keeps_the_last_value_per_path_in_qmap_order() {
    let mut listener = MonitorListener::new();
    let from = Ipv4Addr::new(192, 168, 1, 5);
    listener.process_packet(&osc_message("/b", 1), from);
    listener.process_packet(&osc_message("/a", 2), from);
    listener.process_packet(&osc_message("/b", 3), from);
    listener.process_packet(&osc_message("/control/x/play", 1), from);

    let batch = listener.take_batch();
    let summary: Vec<(String, Vec<OscValue>)> =
        batch.into_iter().map(|e| (e.path, e.arguments)).collect();
    assert_eq!(
        summary,
        vec![
            ("192.168.1.5/a".to_owned(), vec![OscValue::Int(2)]),
            ("192.168.1.5/b".to_owned(), vec![OscValue::Int(3)]),
        ]
    );
    assert!(listener.take_batch().is_empty());
}

#[test]
fn the_monitor_batch_is_empty_until_a_message_and_after_it_is_taken() {
    let mut listener = MonitorListener::new();
    assert!(listener.is_empty());
    listener.process_packet(&osc_message("/channel/1/stage/layer/10/file/time", 1), FROM);
    assert!(!listener.is_empty());
    assert_eq!(listener.take_batch().len(), 1);
    assert!(listener.is_empty());
}
