//! One server connection (`caspar_amcp::AmcpConnection`) against a server
//! that drops, stalls, refuses and stops resolving.
//!
//! Intervals are short here (100-300 ms) so the tests are quick; the
//! original's five seconds are checked in `tests/client.rs`.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use caspar_amcp::connection::{ConnectOptions, Lookup};
use caspar_amcp::{AmcpConnection, ConnectionEvent, DeviceEvent};
use caspar_resilience::{Behaviour, FakeServer};
use tokio::sync::mpsc::UnboundedReceiver;

const INTERVAL: Duration = Duration::from_millis(200);
/// Slack for a loaded test machine.
const SLACK: Duration = Duration::from_millis(400);
/// The longest a call the UI thread makes may take.
const UI_CALL: Duration = Duration::from_millis(20);

/// The next connection change, skipping replies and written messages.
async fn next_change(
    events: &mut UnboundedReceiver<ConnectionEvent>,
    limit: Duration,
) -> Option<bool> {
    let deadline = tokio::time::Instant::now() + limit;
    loop {
        match tokio::time::timeout_at(deadline, events.recv()).await {
            Ok(Some(ConnectionEvent::Device(DeviceEvent::ConnectionStateChanged {
                connected,
            }))) => return Some(connected),
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => return None,
        }
    }
}

fn changes_so_far(events: &mut UnboundedReceiver<ConnectionEvent>) -> Vec<bool> {
    let mut out = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let ConnectionEvent::Device(DeviceEvent::ConnectionStateChanged { connected }) = event {
            out.push(connected);
        }
    }
    out
}

/// Run `call` and check it came back at once, as anything the UI thread
/// calls must.
fn quick<T>(what: &str, call: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let out = call();
    let took = started.elapsed();
    assert!(took < UI_CALL, "{what} took {took:?}");
    out
}

fn options() -> ConnectOptions {
    ConnectOptions::with_interval(INTERVAL)
}

// difference: amcp/after-drop-next-attempt-five-seconds
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_drop_during_playout_is_reported_and_reconnected_one_interval_after_connecting() {
    let mut server = FakeServer::start(Behaviour::Answer).await;
    let (connection, mut events) =
        AmcpConnection::spawn_with("127.0.0.1", server.port(), options());
    connection.connect();
    assert_eq!(next_change(&mut events, SLACK).await, Some(true));
    let connected = Instant::now();

    connection.write("PLAY 1-10 \"AMB\"");
    assert_eq!(
        server
            .wait_for("PLAY 1-10 \"AMB\"", SLACK)
            .await
            .unwrap()
            .connection,
        1
    );
    server.served(1, SLACK).await;

    let dropped = Instant::now();
    server.drop_connections();
    assert_eq!(next_change(&mut events, SLACK).await, Some(false));
    assert!(!connection.is_connected());

    // While it is down, a command goes nowhere, as in the original: it is
    // not kept for the next connection.
    quick("a write while down", || {
        connection.write("PLAY 1-20 \"LOST\"")
    });

    // The original's one reconnect timer started with the attempt that
    // connected, and the drop came within its interval: the retry comes when
    // it runs out, an interval after connecting, not an interval after the
    // drop (tests/reconnect_timer.rs has both cases).
    assert_eq!(next_change(&mut events, INTERVAL + SLACK).await, Some(true));
    let took = connected.elapsed();
    assert!(
        took >= INTERVAL - Duration::from_millis(20),
        "reconnected {took:?} after connecting ({:?} after the drop), before the interval",
        dropped.elapsed()
    );

    connection.write("PLAY 1-10 \"AGAIN\"");
    let line = server.wait_for("PLAY 1-10 \"AGAIN\"", SLACK).await.unwrap();
    assert_eq!(line.connection, 2);
    assert!(server
        .drain()
        .iter()
        .all(|l| l.text != "PLAY 1-20 \"LOST\""));
    assert_eq!(server.accepted(), 2);
}

// difference: amcp/after-drop-next-attempt-five-seconds
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_server_is_tried_once_an_interval_however_often_connect_is_pressed() {
    // A server that hangs up on every connection counts the attempts.
    let server = FakeServer::start(Behaviour::Hangup).await;
    let (connection, mut events) =
        AmcpConnection::spawn_with("127.0.0.1", server.port(), options());
    let started = Instant::now();
    for _ in 0..50 {
        quick("connect", || connection.connect());
    }
    tokio::time::sleep(INTERVAL * 5 + INTERVAL / 2).await;
    let attempts = server.accepted();
    let elapsed = started.elapsed();
    // One attempt at once, then one per interval after each drop: at most
    // one chain of retries, as the original's single timer.
    let most = (elapsed.as_millis() / INTERVAL.as_millis()) as usize + 1;
    assert!(
        (2..=most).contains(&attempts),
        "{attempts} attempts in {elapsed:?}"
    );

    // Each hang-up was a connection that came and went; nothing else.
    let changes = changes_so_far(&mut events);
    assert!(
        changes
            .chunks(2)
            .all(|pair| pair == [true, false] || pair == [true]),
        "{changes:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_that_is_not_listening_is_found_once_it_restarts() {
    let mut server = FakeServer::start(Behaviour::Answer).await;
    server.stop();
    let (connection, mut events) =
        AmcpConnection::spawn_with("127.0.0.1", server.port(), options());
    connection.connect();
    tokio::time::sleep(INTERVAL * 3).await;
    assert!(
        changes_so_far(&mut events).is_empty(),
        "refusals are not reported"
    );
    assert!(!connection.is_connected());

    let restarted = Instant::now();
    server.restart().await;
    assert_eq!(next_change(&mut events, INTERVAL + SLACK).await, Some(true));
    assert!(restarted.elapsed() <= INTERVAL + SLACK);
}

// difference: amcp/no-amcp-reply-timeout-server-accepts
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_that_never_replies_keeps_the_connection_and_a_late_reply_still_lands() {
    let mut server = FakeServer::start(Behaviour::Silent).await;
    let (connection, mut events) =
        AmcpConnection::spawn_with("127.0.0.1", server.port(), options());
    connection.connect();
    assert_eq!(next_change(&mut events, SLACK).await, Some(true));

    // The original has no AMCP reply timeout: a server that does not
    // answer is still a connected server, and commands keep going out.
    server.served(1, SLACK).await;
    for n in 0..100 {
        quick("a write", || {
            connection.write(format!("CG 1-20 UPDATE 1 \"{n}\""))
        });
    }
    for n in 0..100 {
        let line = server.next_line(SLACK).await.expect("every command read");
        assert_eq!(line.text, format!("CG 1-20 UPDATE 1 \"{n}\""));
    }
    tokio::time::sleep(INTERVAL * 3).await;
    assert!(connection.is_connected());
    assert!(changes_so_far(&mut events).is_empty());

    // The answer to an old question, long after: parsed as any other.
    server.push("201 VERSION OK\r\n2.4.0 Late\r\n");
    let deadline = tokio::time::Instant::now() + SLACK;
    loop {
        match tokio::time::timeout_at(deadline, events.recv()).await {
            Ok(Some(ConnectionEvent::Device(DeviceEvent::VersionChanged(v)))) => {
                assert_eq!(v, "2.4.0 Late");
                break;
            }
            Ok(Some(_)) => {}
            other => panic!("no version: {other:?}"),
        }
    }
}

// difference: amcp/each-connection-starts-fresh-line-decoder
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_half_reply_then_a_drop_does_not_leak_into_the_next_connection() {
    let server = FakeServer::start(Behaviour::Silent).await;
    let (connection, mut events) =
        AmcpConnection::spawn_with("127.0.0.1", server.port(), options());
    connection.connect();
    assert_eq!(next_change(&mut events, SLACK).await, Some(true));
    server.served(1, SLACK).await;
    // Half of a multi-line reply, then the server dies.
    server.push("200 CLS OK\r\n\"AMB\"  MOVIE  6445960 2026");
    tokio::time::sleep(Duration::from_millis(50)).await;
    server.drop_connections();
    assert_eq!(next_change(&mut events, SLACK).await, Some(false));
    assert_eq!(next_change(&mut events, INTERVAL + SLACK).await, Some(true));
    server.served(2, SLACK).await;

    server.push("201 VERSION OK\r\n2.4.0 Stable\r\n");
    let deadline = tokio::time::Instant::now() + SLACK;
    loop {
        match tokio::time::timeout_at(deadline, events.recv()).await {
            Ok(Some(ConnectionEvent::Device(DeviceEvent::VersionChanged(v)))) => {
                assert_eq!(v, "2.4.0 Stable");
                break;
            }
            Ok(Some(ConnectionEvent::Device(DeviceEvent::MediaChanged(media)))) => {
                panic!("the old half reply was finished on the new connection: {media:?}")
            }
            Ok(Some(_)) => {}
            other => panic!("no version: {other:?}"),
        }
    }
}

// difference: amcp/write-never-waits-server
// difference: amcp/disconnect-drops-what-stalled-server-has
/// A server that stops reading: its receive window closes and the client's
/// bytes stop leaving. The original's QTcpSocket buffered without limit and
/// never waited; neither may this - not the caller, not the replies, and
/// not a Disconnect.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_that_stops_reading_blocks_nothing_and_can_be_disconnected() {
    let mut server = FakeServer::start(Behaviour::Answer).await;
    let (connection, mut events) =
        AmcpConnection::spawn_with("127.0.0.1", server.port(), options());
    connection.connect();
    assert_eq!(next_change(&mut events, SLACK).await, Some(true));
    server.served(1, SLACK).await;
    server.set(Behaviour::Deaf);
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Far more than the socket buffers hold (about 32 MiB).
    let big = format!("CG 1-20 ADD 1 \"lower\" 1 \"{}\"", "x".repeat(64 * 1024));
    let started = Instant::now();
    for _ in 0..512 {
        connection.write(big.clone());
    }
    let took = started.elapsed();
    assert!(
        took < Duration::from_millis(500),
        "512 writes took {took:?}"
    );

    // The task is stuck behind the server, yet still reads what it sends.
    tokio::time::sleep(Duration::from_millis(200)).await;
    server.push("201 VERSION OK\r\n2.4.0 Deaf\r\n");
    let deadline = tokio::time::Instant::now() + SLACK;
    loop {
        match tokio::time::timeout_at(deadline, events.recv()).await {
            Ok(Some(ConnectionEvent::Device(DeviceEvent::VersionChanged(v)))) => {
                assert_eq!(v, "2.4.0 Deaf");
                break;
            }
            Ok(Some(_)) => {}
            other => panic!("a reply was not read while writes were stuck: {other:?}"),
        }
    }

    // ...and answers Disconnect at once, dropping what was not taken.
    quick("disconnect", || connection.disconnect());
    assert_eq!(next_change(&mut events, SLACK).await, Some(false));
    assert!(!connection.is_connected());

    // A fresh connection to a server that reads again works as ever.
    server.drop_connections();
    server.set(Behaviour::Answer);
    server.drain();
    connection.connect();
    assert_eq!(next_change(&mut events, SLACK).await, Some(true));
    connection.write("PLAY 1-10 \"AMB\"");
    let line = server.wait_for("PLAY 1-10 \"AMB\"", SLACK).await.unwrap();
    assert_eq!(line.connection, 2);
}

/// A write made just before Disconnect reaches the server, as
/// `disconnectFromHost` writes what is buffered before it closes. The Live
/// panel's REMOVE on quit is followed at once by the server connections
/// closing; the connection task used to take the Disconnect first and drop
/// the REMOVE about one time in twenty.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_write_just_before_disconnect_is_still_sent() {
    let mut server = FakeServer::start(Behaviour::Answer).await;
    let (connection, mut events) =
        AmcpConnection::spawn_with("127.0.0.1", server.port(), options());
    for round in 1..=100 {
        connection.connect();
        assert_eq!(next_change(&mut events, SLACK).await, Some(true));
        server.served(round, SLACK).await;
        connection.write("REMOVE 1 STREAM udp://127.0.0.1:9250");
        connection.disconnect();
        assert_eq!(next_change(&mut events, SLACK).await, Some(false));
        let line = server
            .wait_for("REMOVE 1 STREAM udp://127.0.0.1:9250", SLACK)
            .await
            .unwrap_or_else(|| panic!("round {round}: the REMOVE was dropped"));
        assert_eq!(line.connection, round);
        server.drain();
    }
}

/// A name lookup the test controls: `names` maps a host to an IP, and
/// `stalled` makes every lookup hang.
#[derive(Clone, Default)]
struct Dns {
    names: Arc<Mutex<HashMap<String, IpAddr>>>,
    stalled: Arc<AtomicBool>,
    lookups: Arc<AtomicUsize>,
}

impl Dns {
    fn set(&self, name: &str, ip: Option<&str>) {
        let mut names = self.names.lock().unwrap();
        match ip {
            Some(ip) => names.insert(name.to_string(), ip.parse().unwrap()),
            None => names.remove(name),
        };
    }

    fn lookup(&self) -> Lookup {
        let dns = self.clone();
        Arc::new(move |host: String, port: u16| {
            let dns = dns.clone();
            Box::pin(async move {
                dns.lookups.fetch_add(1, Ordering::SeqCst);
                if dns.stalled.load(Ordering::SeqCst) {
                    std::future::pending::<()>().await;
                }
                match dns.names.lock().unwrap().get(&host) {
                    Some(ip) => Ok(vec![SocketAddr::new(*ip, port)]),
                    None => Err(std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        "NXDOMAIN",
                    )),
                }
            })
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_name_that_stops_resolving_is_retried_until_it_resolves_again() {
    let server = FakeServer::start(Behaviour::Answer).await;
    let dns = Dns::default();
    dns.set("caspar-main", Some("127.0.0.1"));
    let options = ConnectOptions {
        lookup: dns.lookup(),
        ..options()
    };
    let (connection, mut events) =
        AmcpConnection::spawn_with("caspar-main", server.port(), options);
    connection.connect();
    assert_eq!(next_change(&mut events, SLACK).await, Some(true));
    server.served(1, SLACK).await;

    // The venue's DNS goes, then the server drops.
    dns.set("caspar-main", None);
    server.drop_connections();
    assert_eq!(next_change(&mut events, SLACK).await, Some(false));
    let before = dns.lookups.load(Ordering::SeqCst);
    tokio::time::sleep(INTERVAL * 4).await;
    let tried = dns.lookups.load(Ordering::SeqCst) - before;
    assert!(
        (2..=5).contains(&tried),
        "{tried} lookups in four intervals"
    );
    assert!(changes_so_far(&mut events).is_empty());
    quick("connect while unresolvable", || connection.connect());

    dns.set("caspar-main", Some("127.0.0.1"));
    assert_eq!(next_change(&mut events, INTERVAL + SLACK).await, Some(true));
    server.served(2, SLACK).await;
    assert_eq!(server.accepted(), 2);
}

// difference: amcp/one-attempt-given-up-after-five
/// A lookup (or a handshake) that never answers - a DNS server that is gone,
/// a server whose packets vanish - is given up after the attempt limit, so
/// the next attempt can find the server when it is back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stalled_attempt_is_given_up_and_disconnect_still_answers() {
    let server = FakeServer::start(Behaviour::Answer).await;
    let dns = Dns::default();
    dns.set("caspar-main", Some("127.0.0.1"));
    dns.stalled.store(true, Ordering::SeqCst);
    let options = ConnectOptions {
        lookup: dns.lookup(),
        ..options()
    };
    let (connection, mut events) =
        AmcpConnection::spawn_with("caspar-main", server.port(), options);
    connection.connect();
    tokio::time::sleep(INTERVAL * 3 + INTERVAL / 2).await;
    let attempts = dns.lookups.load(Ordering::SeqCst);
    assert!(
        (3..=5).contains(&attempts),
        "{attempts} attempts in 3.5 intervals"
    );

    // Disconnect in the middle of a hung attempt is answered at once.
    quick("disconnect", || connection.disconnect());
    assert_eq!(
        next_change(&mut events, Duration::from_millis(100)).await,
        Some(false)
    );
    tokio::time::sleep(INTERVAL * 2).await;
    let after = dns.lookups.load(Ordering::SeqCst);
    tokio::time::sleep(INTERVAL * 2).await;
    assert_eq!(
        dns.lookups.load(Ordering::SeqCst),
        after,
        "no attempts after Disconnect"
    );

    // DNS back: Connect finds the server with the next attempt.
    dns.stalled.store(false, Ordering::SeqCst);
    connection.connect();
    assert_eq!(next_change(&mut events, SLACK).await, Some(true));
}

// difference: amcp/tcp-keepalive
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn keepalive_is_on_for_each_connection() {
    // The probes themselves cannot be seen on loopback (the kernel answers
    // them); that they are asked for can.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (connection, mut events) = AmcpConnection::spawn_with("127.0.0.1", port, options());
    connection.connect();
    let (_server_side, _) = listener.accept().await.unwrap();
    assert_eq!(next_change(&mut events, SLACK).await, Some(true));
    assert_eq!(connection.local_address(), "127.0.0.1");
    // Checked through /proc on Linux: the socket's timer column shows the
    // keepalive timer ("2") once the connection is idle.
    #[cfg(target_os = "linux")]
    {
        let ours = format!("{:04X}", port);
        let table = std::fs::read_to_string("/proc/net/tcp").unwrap();
        let row = table
            .lines()
            .find(|row| {
                let cols: Vec<&str> = row.split_whitespace().collect();
                cols.len() > 5 && cols[2].ends_with(&format!(":{ours}")) && cols[3] == "01"
            })
            .expect("the client's socket");
        let timer = row.split_whitespace().nth(5).unwrap();
        assert!(timer.starts_with("02:"), "keepalive timer not armed: {row}");
    }
}
