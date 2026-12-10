//! OSC from a server is UDP: packets get lost, arrive cut short or as
//! rubbish, and stop altogether while a server restarts. The client's
//! listeners (`caspar_core::OscListeners` behind `OscDeviceManager`) must
//! keep listening through all of it and pass on what does arrive, the
//! latest value last. There is nothing to reconnect: as in the original, a
//! subscription simply hears the server again when it sends again.

use std::net::UdpSocket;
use std::sync::Arc;
use std::time::Duration;

use caspar_core::interfaces::{OscSubscription, OscSubscriptionRegistry, OscValue, Store};
use caspar_core::{OscDeviceManager, OscListeners};
use caspar_db::ConfigurationModel;
use tokio::sync::mpsc;

fn set(database: &caspar_db::Database, name: &str, value: &str) {
    database.update_configuration(&ConfigurationModel::new(0, name, value));
}

/// An OSC message as a server sends it: `path ,f <value>`.
fn float_message(path: &str, value: f32) -> Vec<u8> {
    fn pad(bytes: &mut Vec<u8>) {
        bytes.push(0);
        while !bytes.len().is_multiple_of(4) {
            bytes.push(0);
        }
    }
    let mut out = path.as_bytes().to_vec();
    pad(&mut out);
    out.extend_from_slice(b",f");
    pad(&mut out);
    out.extend_from_slice(&value.to_be_bytes());
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lost_cut_short_and_rubbish_packets_leave_the_listener_listening() {
    let database = caspar_db::Database::from_connection(rusqlite_memory());
    database.initialize().unwrap();
    let database = Arc::new(database);
    set(&database, "EnableOscInputMonitor", "true");
    set(&database, "EnableOscInputControl", "false");
    set(&database, "EnableOscInputWebSocket", "false");
    set(&database, "OscMonitorPort", "0");
    set(&database, "OscRefreshRate", "20");

    let registry = Arc::new(OscSubscriptionRegistry::new());
    let (listeners, dispatcher) = OscListeners::new(Arc::clone(&registry));
    let manager = OscDeviceManager::new(Arc::clone(&database) as Arc<dyn Store>, listeners);
    manager.initialize();
    let dispatching = tokio::spawn(dispatcher.run());
    let port = manager
        .osc_monitor_listener()
        .unwrap()
        .local_addr()
        .expect("monitor bound")
        .port();

    let path = "/channel/1/stage/layer/10/file/time";
    let (tx, mut heard) = mpsc::unbounded_channel();
    let _subscription = OscSubscription::new(
        &registry,
        &format!("127.0.0.1{path}"),
        move |_, arguments| {
            let _ = tx.send(arguments.to_vec());
        },
    );

    let server = UdpSocket::bind("127.0.0.1:0").unwrap();
    let send = |bytes: &[u8]| {
        server.send_to(bytes, ("127.0.0.1", port)).unwrap();
    };

    // Half the updates lost on the way, the rest mixed with what a bad
    // network or a confused sender delivers.
    let rubbish: [&[u8]; 6] = [
        b"",
        b"\0\0\0\0",
        b"/channel/1/stage",
        b"#bundle\0\xff\xff\xff\xfc",
        &[0xff; 1500],
        &float_message(path, 1.0)[..13],
    ];
    for (n, junk) in (0u32..40).zip(rubbish.iter().cycle()) {
        if n.is_multiple_of(2) {
            send(&float_message(path, n as f32));
        }
        send(junk);
    }
    let mut last = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while last != Some(vec![OscValue::Float(38.0)]) {
        last = Some(
            tokio::time::timeout_at(deadline, heard.recv())
                .await
                .expect("the latest value to arrive")
                .unwrap(),
        );
    }

    // The server goes quiet (restarting), then sends again: heard as before.
    tokio::time::sleep(Duration::from_millis(500)).await;
    while heard.try_recv().is_ok() {}
    send(&float_message(path, 99.5));
    let value = tokio::time::timeout(Duration::from_secs(5), heard.recv())
        .await
        .expect("heard after the gap")
        .unwrap();
    assert_eq!(value, vec![OscValue::Float(99.5)]);

    dispatching.abort();
    manager.uninitialize();
}

fn rusqlite_memory() -> rusqlite::Connection {
    rusqlite::Connection::open_in_memory().unwrap()
}
