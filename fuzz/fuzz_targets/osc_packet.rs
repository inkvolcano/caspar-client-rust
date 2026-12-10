//! A UDP datagram on the OSC control or monitor port: oscpack's packet and
//! bundle walk (`packet::process_packet`), the argument conversion both
//! listeners do, and the monitor's batch.
//!
//! Besides "no panic": every argument a message yields lies inside the
//! datagram, and the listeners agree with `listen_packet`.
#![no_main]

use caspar_osc::listener::{listen_packet, ControlListener, MonitorListener};
use caspar_osc::packet::{parse_message, process_packet, Argument};
use libfuzzer_sys::fuzz_target;
use std::net::Ipv4Addr;

fn inside(data: &[u8], slice: &[u8]) -> bool {
    let start = data.as_ptr() as usize;
    let at = slice.as_ptr() as usize;
    slice.is_empty() || (at >= start && at + slice.len() <= start + data.len())
}

fuzz_target!(|data: &[u8]| {
    let from = Ipv4Addr::new(127, 0, 0, 1);

    let mut count = 0usize;
    let _ = process_packet(data, &mut |message| {
        count += 1;
        assert!(inside(data, message.address_pattern));
        for argument in &message.arguments {
            match *argument {
                Argument::String(s) | Argument::Symbol(s) | Argument::Blob(Some(s)) => {
                    assert!(inside(data, s), "argument outside the datagram");
                }
                _ => {}
            }
        }
    });
    // Without the 4-byte rule the message parser also sees odd sizes.
    let _ = parse_message(data);

    let (messages, _) = listen_packet(data, from);
    assert_eq!(messages.len(), count);

    let control = ControlListener::new(6250).process_packet(data, from);
    assert_eq!(
        control.len(),
        messages
            .iter()
            .filter(|m| m.message.starts_with("/control"))
            .count()
    );

    let mut monitor = MonitorListener::new();
    monitor.process_packet(data, from);
    let batch = monitor.take_batch();
    assert!(monitor.is_empty());
    assert!(batch.len() <= messages.len());
});
