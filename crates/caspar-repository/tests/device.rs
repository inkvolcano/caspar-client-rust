//! Behaviour of `RepositoryDevice` the oracle script does not reach. The
//! original has no unit tests for src/Repository.

use std::time::Duration;

use caspar_repository::{RepositoryChange, RepositoryDevice, RepositoryEvent};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

async fn next(
    events: &mut tokio::sync::mpsc::UnboundedReceiver<RepositoryEvent>,
) -> RepositoryEvent {
    tokio::time::timeout(Duration::from_secs(5), events.recv())
        .await
        .expect("event")
        .expect("open")
}

#[tokio::test]
async fn keeps_retrying_until_the_repository_comes_up() {
    // reserve a port, then free it so the first attempts are refused
    let port = TcpListener::bind("127.0.0.1:0")
        .await
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let (device, mut events) =
        RepositoryDevice::with_reconnect_interval("127.0.0.1", port, Duration::from_millis(100));
    device.connect_device();
    device.connect_device(); // a second press adds no second retry chain
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert!(
        events.try_recv().is_err(),
        "a refused attempt reports nothing"
    );
    let listener = TcpListener::bind(("127.0.0.1", port)).await.unwrap();
    let (_sock, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        next(&mut events).await,
        RepositoryEvent::ConnectionStateChanged { connected: true }
    );
    assert!(device.is_connected());
}

// difference: repository/message-cut-off-lost-connection-dropped
#[tokio::test]
async fn a_message_cut_off_by_a_lost_connection_is_dropped() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (device, mut events) =
        RepositoryDevice::with_reconnect_interval("127.0.0.1", port, Duration::from_millis(50));
    device.connect_device();
    let (mut first, _) = listener.accept().await.unwrap();
    assert_eq!(
        next(&mut events).await,
        RepositoryEvent::ConnectionStateChanged { connected: true }
    );
    first.write_all(b"ADD\r\nhalf").await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    drop(first);
    assert_eq!(
        next(&mut events).await,
        RepositoryEvent::ConnectionStateChanged { connected: false }
    );
    let (mut second, _) = listener.accept().await.unwrap();
    assert_eq!(
        next(&mut events).await,
        RepositoryEvent::ConnectionStateChanged { connected: true }
    );
    second.write_all(b"REMOVE\r\nwhole\r\n\r\n").await.unwrap();
    assert_eq!(
        next(&mut events).await,
        RepositoryEvent::RepositoryChanged(RepositoryChange::remove("whole"))
    );
}

// difference: repository/malformed-add-or-remove-skipped
#[tokio::test]
async fn malformed_add_is_dropped_and_the_stream_continues() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (device, mut events) = RepositoryDevice::new("127.0.0.1", port);
    device.connect_device();
    let (mut sock, _) = listener.accept().await.unwrap();
    assert_eq!(
        next(&mut events).await,
        RepositoryEvent::ConnectionStateChanged { connected: true }
    );
    sock.write_all(b"ADD\r\nno-data\r\n\r\nREMOVE\r\n\r\nADD\r\nok\r\n<x/>\r\n\r\n")
        .await
        .unwrap();
    // both malformed messages would crash the original; the port skips them
    assert_eq!(
        next(&mut events).await,
        RepositoryEvent::RepositoryChanged(RepositoryChange::add("ok", "<x/>"))
    );
}

// difference: repository/disconnectdevice-reports-connection-change-even-when
#[tokio::test]
async fn writes_only_while_connected_and_disconnect_reports_itself() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (device, mut events) = RepositoryDevice::new("127.0.0.1", port);
    assert_eq!(device.port(), port);
    device.subscribe("dropped", "before connecting");
    device.connect_device();
    let (mut sock, _) = listener.accept().await.unwrap();
    assert_eq!(
        next(&mut events).await,
        RepositoryEvent::ConnectionStateChanged { connected: true }
    );
    device.subscribe("show", "profile");
    let mut buf = [0u8; 64];
    let n = sock.read(&mut buf).await.unwrap();
    assert_eq!(&buf[..n], b"SUBSCRIBE show profile\r\n");
    device.disconnect_device();
    assert!(!device.is_connected());
    assert_eq!(
        next(&mut events).await,
        RepositoryEvent::ConnectionStateChanged { connected: false }
    );
    assert_eq!(sock.read(&mut buf).await.unwrap(), 0, "socket closed");
}

// difference: repository/disconnect-cancels-pending-retry
#[tokio::test]
async fn disconnect_cancels_a_pending_retry() {
    // as caspar-amcp: once told to disconnect, a device stays down
    let port = TcpListener::bind("127.0.0.1:0")
        .await
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let (device, mut events) =
        RepositoryDevice::with_reconnect_interval("127.0.0.1", port, Duration::from_millis(100));
    device.connect_device();
    tokio::time::sleep(Duration::from_millis(50)).await;
    device.disconnect_device();
    assert_eq!(
        next(&mut events).await,
        RepositoryEvent::ConnectionStateChanged { connected: false }
    );
    let listener = TcpListener::bind(("127.0.0.1", port)).await.unwrap();
    let accepted = tokio::time::timeout(Duration::from_millis(600), listener.accept()).await;
    assert!(accepted.is_err(), "no retry after disconnect");
    assert!(!device.is_connected());
}

#[tokio::test]
async fn address_and_resolved_address_come_from_the_settings() {
    // Mutation testing (docs/mutants.md): the getters were never read by a test.
    let (device, _events) = RepositoryDevice::new("localhost", 8250);
    assert_eq!(device.address(), "localhost");
    assert_eq!(device.port(), 8250);
    assert_eq!(device.resolve_ip_address(), "127.0.0.1");
    let (literal, _events) = RepositoryDevice::new("10.1.2.3", 8250);
    assert_eq!(literal.resolve_ip_address(), "10.1.2.3");
}

#[tokio::test]
async fn a_refused_attempt_waits_the_reconnect_interval() {
    // QTimer::start(interval) after a failed connect: the next attempt is
    // one interval later, not straight away.
    let port = TcpListener::bind("127.0.0.1:0")
        .await
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    // One attempt tries the address twice (as QTcpSocket does), and Windows
    // takes up to two seconds to say a try was refused: how long that is here.
    let started = std::time::Instant::now();
    assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());
    let attempt = 2 * started.elapsed();
    let (device, _events) = RepositoryDevice::with_reconnect_interval(
        "127.0.0.1",
        port,
        attempt + Duration::from_millis(1500),
    );
    device.connect_device();
    tokio::time::sleep(attempt + Duration::from_millis(150)).await;
    let listener = TcpListener::bind(("127.0.0.1", port)).await.unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(700), listener.accept())
            .await
            .is_err(),
        "retried before the interval was up"
    );
    tokio::time::timeout(Duration::from_secs(5), listener.accept())
        .await
        .expect("retried after the interval")
        .unwrap();
}
