//! When the client tries a server again after the server dropped it (work
//! item 325). The original keeps one reconnect timer
//! (`AmcpDevice::scheduleReconnect`): it is started when an attempt starts
//! and is not restarted while it runs, and when it fires while connected it
//! does nothing. So after a drop the next attempt is one interval after the
//! attempt that made the connection, if that is still to come, and one
//! interval after the drop otherwise. The C++ client's own timeline of this
//! is pinned by `crates/caspar-onair/tests/timeline_oracle.rs`
//! (`expected_states`, checked against the original in every restart case).

use std::time::{Duration, Instant};

use caspar_amcp::connection::ConnectOptions;
use caspar_amcp::{AmcpConnection, ConnectionEvent, DeviceEvent};
use caspar_resilience::{Behaviour, FakeServer};
use tokio::sync::mpsc::UnboundedReceiver;

const INTERVAL: Duration = Duration::from_millis(1_000);
/// Slack for a loaded test machine.
const SLACK: Duration = Duration::from_millis(200);

/// When the connection next comes up.
async fn next_up(events: &mut UnboundedReceiver<ConnectionEvent>, limit: Duration) -> Instant {
    let deadline = tokio::time::Instant::now() + limit;
    loop {
        match tokio::time::timeout_at(deadline, events.recv()).await {
            Ok(Some(ConnectionEvent::Device(DeviceEvent::ConnectionStateChanged {
                connected: true,
            }))) => return Instant::now(),
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => panic!("the connection did not come up"),
        }
    }
}

/// The reconnect was the only one (it is counted a moment after the client
/// sees it).
async fn eventually_two(server: &FakeServer) {
    caspar_resilience::eventually("the second connection", SLACK, || server.accepted() >= 2).await;
    assert_eq!(server.accepted(), 2);
}

/// Connects, drops after `after`, and returns how long after the connection
/// the client was back.
async fn back_after_drop(after: Duration) -> Duration {
    let server = FakeServer::start(Behaviour::Answer).await;
    let (connection, mut events) = AmcpConnection::spawn_with(
        "127.0.0.1",
        server.port(),
        ConnectOptions::with_interval(INTERVAL),
    );
    connection.connect();
    let connected = next_up(&mut events, SLACK).await;
    server.served(1, SLACK).await;
    tokio::time::sleep_until((connected + after).into()).await;
    server.drop_connections();
    let back = next_up(&mut events, INTERVAL * 3).await;
    let back = back - connected;
    eventually_two(&server).await;
    back
}

// difference: amcp/after-drop-next-attempt-five-seconds
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_drop_soon_after_connecting_is_retried_when_the_attempt_s_timer_runs_out() {
    // Dropped 300 ms in: tried again 1,000 ms after the attempt, which is
    // 700 ms after the drop (one interval after the drop would be 1,300).
    let back = back_after_drop(Duration::from_millis(300)).await;
    assert!(
        back >= INTERVAL - Duration::from_millis(50) && back < INTERVAL + SLACK,
        "back {back:?} after connecting; the original is back one interval after the attempt"
    );
}

// difference: amcp/after-drop-next-attempt-five-seconds
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_drop_after_the_timer_ran_out_is_retried_one_interval_after_the_drop() {
    // Dropped 1,500 ms in: the attempt's timer has fired (and done nothing),
    // so the drop starts it again: back at 2,500.
    let after = Duration::from_millis(1_500);
    let back = back_after_drop(after).await;
    assert!(
        back >= after + INTERVAL && back < after + INTERVAL + SLACK,
        "back {back:?} after connecting; the original is back one interval after the drop"
    );
}
