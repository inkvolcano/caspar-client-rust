//! Work item 297: servers given as IPv6 literals, names with several
//! addresses, and the network changing under a connection.
//!
//! What Qt does is pinned by `oracle/network_env` (see
//! `docs/network-environment.md`): `QTcpSocket::connectToHost` tries the
//! addresses a name resolves to in order and gives one up after 30 s
//! (`QT_CONNECT_TIMEOUT`); `[::1]` with brackets is not a host Qt resolves;
//! `::1` and `fe80::1%eth0` are literals.
//!
//! The IPv6 tests need `::1` on the loopback; where it is missing (some
//! containers) they say so and pass.

use std::net::{IpAddr, Ipv6Addr};
use std::time::Duration;

use caspar_amcp::connection::ConnectOptions;
use caspar_amcp::{AmcpConnection, ConnectionEvent, DeviceEvent};
use caspar_resilience::{Behaviour, FakeServer};
use tokio::sync::mpsc::UnboundedReceiver;

const INTERVAL: Duration = Duration::from_millis(200);
const SLACK: Duration = Duration::from_millis(600);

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

/// A server on `::1`, or `None` (and a note) where the loopback has no IPv6.
async fn ipv6_server() -> Option<FakeServer> {
    match FakeServer::start_on(IpAddr::V6(Ipv6Addr::LOCALHOST), Behaviour::Answer).await {
        Ok(server) => Some(server),
        Err(error) => {
            eprintln!("no IPv6 on this machine's loopback ({error}); skipped");
            None
        }
    }
}

// difference: amcp/each-address-given-up-after-five
/// A name whose first address never answers (an AAAA record for a server
/// that only listens on IPv4, a second network card that is unplugged):
/// Qt gives that address up after 30 s and connects to the next; the port
/// does the same after its attempt limit. Before item 297 the whole attempt
/// timed out on the first address and the server was never reached.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_name_whose_first_address_is_dead_connects_to_the_next() {
    use caspar_amcp::connection::Lookup;
    use caspar_resilience::Blackhole;
    use std::net::SocketAddr;
    use std::sync::Arc;

    let server = FakeServer::start(Behaviour::Answer).await;
    let hole = Blackhole::new();
    let dead = SocketAddr::from(([127, 0, 0, 1], hole.port()));
    let alive = SocketAddr::from(([127, 0, 0, 1], server.port()));
    let lookup: Lookup =
        Arc::new(move |_host: String, _port: u16| Box::pin(async move { Ok(vec![dead, alive]) }));
    let options = ConnectOptions {
        lookup,
        ..ConnectOptions::with_interval(INTERVAL)
    };
    let (connection, mut events) =
        AmcpConnection::spawn_with("caspar-dual", server.port(), options);
    connection.connect();
    assert_eq!(
        next_change(&mut events, INTERVAL + SLACK).await,
        Some(true),
        "the second address was never tried"
    );
    server.served(1, SLACK).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_ipv6_literal_server_connects_and_plays() {
    let Some(mut server) = ipv6_server().await else {
        return;
    };
    let (connection, mut events) = AmcpConnection::spawn_with(
        "::1",
        server.port(),
        ConnectOptions::with_interval(INTERVAL),
    );
    connection.connect();
    assert_eq!(next_change(&mut events, SLACK).await, Some(true));
    server.served(1, SLACK).await;
    connection.write("PLAY 1-10 \"AMB\"");
    assert!(server.wait_for("PLAY 1-10 \"AMB\"", SLACK).await.is_some());

    // The server restarts on the same address: found again.
    server.restart().await;
    assert_eq!(next_change(&mut events, SLACK).await, Some(false));
    assert_eq!(next_change(&mut events, INTERVAL + SLACK).await, Some(true));
}

/// `::1%lo`: a scoped literal, as a link-local server address is written
/// (`fe80::1%eth0`). Qt's QHostAddress takes the scope; so does the
/// system resolver the port uses.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_scoped_ipv6_literal_connects() {
    let Some(server) = ipv6_server().await else {
        return;
    };
    let (connection, mut events) = AmcpConnection::spawn_with(
        "::1%lo",
        server.port(),
        ConnectOptions::with_interval(INTERVAL),
    );
    connection.connect();
    let change = next_change(&mut events, SLACK).await;
    assert_eq!(change, Some(true), "{}", scoped_diagnosis(server.port()));
}

/// What the system makes of `::1%lo` on this machine, for a failure message:
/// the resolver's answer and a plain connect to each address it gives.
#[cfg(target_os = "linux")]
fn scoped_diagnosis(port: u16) -> String {
    use std::net::{TcpStream, ToSocketAddrs};
    match ("::1%lo", port).to_socket_addrs() {
        Err(e) => format!("resolving ::1%lo failed: {e}"),
        Ok(addrs) => addrs
            .map(|a| {
                let scope = match a {
                    std::net::SocketAddr::V6(v6) => v6.scope_id(),
                    std::net::SocketAddr::V4(_) => 0,
                };
                match TcpStream::connect_timeout(&a, Duration::from_secs(2)) {
                    Ok(_) => format!("{a} (scope {scope}) connects"),
                    Err(e) => format!("{a} (scope {scope}) fails: {e}"),
                }
            })
            .collect::<Vec<_>>()
            .join("; "),
    }
}

/// `[::1]`, brackets and all, as someone may type it from a URL: Qt's
/// `connectToHost` treats it as a name, the lookup fails (HostNotFound) and
/// the client keeps retrying. So does the port: never connected.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_bracketed_ipv6_address_is_not_a_host() {
    let Some(server) = ipv6_server().await else {
        return;
    };
    let (connection, mut events) = AmcpConnection::spawn_with(
        "[::1]",
        server.port(),
        ConnectOptions::with_interval(INTERVAL),
    );
    connection.connect();
    assert_eq!(next_change(&mut events, INTERVAL * 3).await, None);
    assert_eq!(server.accepted(), 0);
}

/// A connection over a network that goes away and comes back while the
/// client is idle (cable out and in, Wi-Fi roaming): TCP carries on, the
/// connection stays up in both clients, and a command written while the
/// path was gone arrives once it is back. Here the path is a relay that
/// stops passing bytes (without closing anything) and starts again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_short_network_outage_keeps_the_connection_and_delivers_late() {
    let mut server = FakeServer::start(Behaviour::Answer).await;
    let relay = caspar_resilience::Relay::start(server.port()).await;
    let (connection, mut events) = AmcpConnection::spawn_with(
        "127.0.0.1",
        relay.port(),
        ConnectOptions::with_interval(INTERVAL),
    );
    connection.connect();
    assert_eq!(next_change(&mut events, SLACK).await, Some(true));
    server.served(1, SLACK).await;
    server.drain();

    relay.cut();
    connection.write("PLAY 1-10 \"DURING\"");
    assert!(server
        .wait_for("PLAY 1-10 \"DURING\"", INTERVAL * 3)
        .await
        .is_none());
    relay.restore();
    let line = server
        .wait_for("PLAY 1-10 \"DURING\"", SLACK)
        .await
        .expect("delivered once the path is back");
    assert_eq!(line.connection, 1, "on the same connection");
    assert_eq!(
        next_change(&mut events, INTERVAL).await,
        None,
        "never shown as down"
    );
}
