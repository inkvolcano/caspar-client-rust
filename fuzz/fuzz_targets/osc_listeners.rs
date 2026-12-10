//! UDP datagrams as both OSC listeners take them: the input is cut into
//! datagrams (a length byte, then that many bytes, as the socket would hand
//! them over, truncated to oscpack's receive buffer) from a sender address.
//!
//! Besides "no panic": control events are all `/control...` from the sender;
//! a monitor batch never holds more paths than its limit, comes out in Qt's
//! `QMap` order, and leaves the listener empty.
#![no_main]

use caspar_osc::listener::{ControlListener, MonitorListener, RECEIVE_BUFFER_SIZE};
use libfuzzer_sys::fuzz_target;
use std::net::Ipv4Addr;

const MAX_PATHS: usize = 8;

fuzz_target!(|data: &[u8]| {
    let [a, b, rest @ ..] = data else {
        return;
    };
    let from = Ipv4Addr::new(10, 0, *a, *b);
    let prefix = format!("{from}/control");

    let control = ControlListener::new(3250);
    let mut monitor = MonitorListener::with_max_paths(MAX_PATHS);
    let mut rest = rest;
    while let [length, tail @ ..] = rest {
        // 255 stands for "the rest", so one datagram can be large.
        let length = if *length == 255 { tail.len() } else { usize::from(*length) * 4 };
        let (datagram, after) = tail.split_at(length.min(tail.len()));
        rest = after;
        let datagram = &datagram[..datagram.len().min(RECEIVE_BUFFER_SIZE)];

        for event in control.process_packet(datagram, from) {
            assert!(event.path.starts_with(&prefix), "{}", event.path);
        }
        monitor.process_packet(datagram, from);
        if rest.first() == Some(&0) {
            let batch = monitor.take_batch();
            assert!(batch.len() <= MAX_PATHS);
            check_batch(&batch, &prefix);
            assert!(monitor.is_empty());
        }
    }
    let batch = monitor.take_batch();
    assert!(batch.len() <= MAX_PATHS);
    check_batch(&batch, &prefix);
});

fn check_batch(batch: &[caspar_osc::OscEvent], control: &str) {
    for event in batch {
        assert!(!event.path.starts_with(control), "{}", event.path);
    }
    for pair in batch.windows(2) {
        let left: Vec<u16> = pair[0].path.encode_utf16().collect();
        let right: Vec<u16> = pair[1].path.encode_utf16().collect();
        assert!(left < right, "{:?} before {:?}", pair[0].path, pair[1].path);
    }
}
