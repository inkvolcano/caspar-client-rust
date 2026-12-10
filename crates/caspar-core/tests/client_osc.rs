//! `ClientCore::start` starts OSC as `Main.cpp` does (after the servers): a
//! control message sent to the control port reaches a subscription on the
//! process-wide registry, and shutting down closes the port.

use std::net::UdpSocket;
use std::sync::mpsc;
use std::time::Duration;

use caspar_core::client::{open_database, DatabaseSource};
use caspar_core::interfaces::Store;
use caspar_core::ClientCore;
use caspar_db::ConfigurationModel;
use caspar_osc::{OscSubscription, OscValue};

/// One OSC message with one int32 argument.
fn osc_message(path: &str, value: i32) -> Vec<u8> {
    fn padded(bytes: &[u8]) -> Vec<u8> {
        let mut out = bytes.to_vec();
        out.push(0);
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
        out
    }
    let mut out = padded(path.as_bytes());
    out.extend(padded(b",i"));
    out.extend(value.to_be_bytes());
    out
}

#[test]
fn start_listens_for_osc_control_and_shutdown_stops() {
    let database = open_database(&DatabaseSource::Memory).unwrap();
    for (name, value) in [
        ("EnableOscInputMonitor", "true"),
        ("OscMonitorPort", "0"),
        ("EnableOscInputControl", "true"),
        ("EnableOscInputWebSocket", "true"),
        ("OscControlPort", "0"),
        ("OscWebSocketPort", "0"),
    ] {
        database.update_configuration(&ConfigurationModel::new(0, name, value));
        assert_eq!(Store::get_configuration_by_name(&database, name), value);
    }
    let mut core = ClientCore::open(database).unwrap();
    assert!(core.osc_devices().is_none());
    core.start();

    let control = core
        .osc_devices()
        .and_then(|m| m.osc_control_listener())
        .and_then(|l| l.local_addr())
        .expect("the control listener to be bound");
    assert!(core
        .osc_web_socket()
        .and_then(|m| m.osc_web_socket_listener())
        .and_then(|l| l.local_addr())
        .is_some());
    assert!(core
        .osc_devices()
        .and_then(|m| m.osc_monitor_listener())
        .and_then(|l| l.local_addr())
        .is_some());

    let (tx, heard) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let _subscription = OscSubscription::global("/control/client-osc/play", move |path, args| {
        let _ = tx.lock().unwrap().send((path.to_string(), args.to_vec()));
    });

    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket
        .send_to(
            &osc_message("/control/client-osc/play", 1),
            ("127.0.0.1", control.port()),
        )
        .unwrap();
    let (path, args) = heard
        .recv_timeout(Duration::from_secs(10))
        .expect("the control message to be dispatched");
    assert_eq!(path, "/control/client-osc/play");
    assert_eq!(args, [OscValue::Int(1)]);

    core.shutdown();
    assert!(core.osc_devices().is_none());
}
