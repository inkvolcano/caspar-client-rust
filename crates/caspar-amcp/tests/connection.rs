//! The connection against a fake server on a local socket.

use std::time::Duration;

use caspar_amcp::{AmcpConnection, ConnectionEvent, DeviceEvent};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

async fn next(events: &mut UnboundedReceiver<ConnectionEvent>) -> ConnectionEvent {
    timeout(Duration::from_secs(5), events.recv())
        .await
        .expect("an event in time")
        .expect("the task is alive")
}

fn up(connected: bool) -> ConnectionEvent {
    ConnectionEvent::Device(DeviceEvent::ConnectionStateChanged { connected })
}

// difference: amcp/commands-written-while-server-disconnected-dropped
#[tokio::test]
async fn commands_go_out_trimmed_with_crlf_and_replies_come_back() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (connection, mut events) = AmcpConnection::spawn("127.0.0.1", port);

    // Nothing is written before the connection is up.
    connection.write("CLS");
    connection.connect();
    let (socket, _) = listener.accept().await.unwrap();
    assert_eq!(next(&mut events).await, up(true));
    assert!(connection.is_connected());
    assert_eq!(connection.local_address(), "127.0.0.1");

    let (read, mut write) = socket.into_split();
    let mut read = BufReader::new(read);

    // The untrimmed message is what is reported as written.
    connection.write("PLAY 1-10 \"AMB\" MIX 20 Linear RIGHT   ");
    assert_eq!(
        next(&mut events).await,
        ConnectionEvent::MessageWritten("PLAY 1-10 \"AMB\" MIX 20 Linear RIGHT   ".into())
    );
    let mut line = String::new();
    read.read_line(&mut line).await.unwrap();
    assert_eq!(line, "PLAY 1-10 \"AMB\" MIX 20 Linear RIGHT\r\n");

    // A reply split across writes, with a character split across them too.
    write
        .write_all("201 VERSION OK\r\n2.3.3 ü".as_bytes()[..22].as_ref())
        .await
        .unwrap();
    write.flush().await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    write
        .write_all(&"201 VERSION OK\r\n2.3.3 ü\r\n".as_bytes()[22..])
        .await
        .unwrap();
    assert_eq!(
        next(&mut events).await,
        ConnectionEvent::Device(DeviceEvent::VersionChanged("2.3.3 ü".into()))
    );

    // Disabled commands are not written and not reported.
    connection.set_disable_commands(true);
    connection.write("STOP 1-10");
    connection.set_disable_commands(false);
    connection.write("CLEAR 1");
    assert_eq!(
        next(&mut events).await,
        ConnectionEvent::MessageWritten("CLEAR 1".into())
    );
    line.clear();
    read.read_line(&mut line).await.unwrap();
    assert_eq!(line, "CLEAR 1\r\n");

    connection.disconnect();
    assert_eq!(next(&mut events).await, up(false));
    assert!(!connection.is_connected());
    assert_eq!(connection.local_address(), "");
}

#[tokio::test]
async fn a_dropped_connection_is_retried() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (connection, mut events) =
        AmcpConnection::spawn_with_interval("127.0.0.1", port, Duration::from_millis(100));
    connection.connect();

    let (socket, _) = listener.accept().await.unwrap();
    assert_eq!(next(&mut events).await, up(true));
    drop(socket);
    assert_eq!(next(&mut events).await, up(false));

    let (_socket, _) = timeout(Duration::from_secs(5), listener.accept())
        .await
        .expect("a retry")
        .unwrap();
    assert_eq!(next(&mut events).await, up(true));
}

#[tokio::test]
async fn a_server_that_is_not_there_is_tried_until_it_is() {
    // Find a free port, then leave it closed for a while.
    let port = {
        let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        probe.local_addr().unwrap().port()
    };
    let (connection, mut events) =
        AmcpConnection::spawn_with_interval("127.0.0.1", port, Duration::from_millis(100));
    connection.connect();
    tokio::time::sleep(Duration::from_millis(350)).await;
    assert!(
        events.try_recv().is_err(),
        "nothing to report while it cannot connect"
    );

    let listener = TcpListener::bind(("127.0.0.1", port)).await.unwrap();
    let _accepted = timeout(Duration::from_secs(5), listener.accept())
        .await
        .expect("found once it is up")
        .unwrap();
    assert_eq!(next(&mut events).await, up(true));
}

#[tokio::test]
async fn a_disconnect_is_reported_even_without_a_connection() {
    let (connection, mut events) = AmcpConnection::spawn("127.0.0.1", 1);
    connection.disconnect();
    assert_eq!(next(&mut events).await, up(false));
}

// difference: amcp/disconnect-cancels-pending-reconnect
#[tokio::test]
async fn a_disconnect_cancels_the_pending_reconnect() {
    // A closed port: the connection keeps retrying every 100 ms.
    let port = {
        let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        probe.local_addr().unwrap().port()
    };
    let (connection, mut events) =
        AmcpConnection::spawn_with_interval("127.0.0.1", port, Duration::from_millis(100));
    connection.connect();
    tokio::time::sleep(Duration::from_millis(250)).await;
    connection.disconnect();
    assert_eq!(next(&mut events).await, up(false));

    // The server comes up; the original's timer would still connect to it.
    let listener = TcpListener::bind(("127.0.0.1", port)).await.unwrap();
    assert!(
        timeout(Duration::from_millis(600), listener.accept())
            .await
            .is_err(),
        "no attempt after Disconnect"
    );
    assert!(events.try_recv().is_err());
}

/// Quit (item 355): `close` writes what is still buffered, closes like a
/// disconnect, and the task ends although the handle is still held, so the
/// runtime has nothing of it left to cancel. In every state of the task.
#[tokio::test]
async fn close_ends_the_task_in_every_state() {
    async fn ended(events: &mut UnboundedReceiver<ConnectionEvent>) {
        assert_eq!(next(events).await, up(false));
        let end = timeout(Duration::from_secs(5), events.recv()).await;
        assert_eq!(end.expect("the task ends in time"), None);
    }

    // Idle.
    let (connection, mut events) = AmcpConnection::spawn("127.0.0.1", 1);
    connection.close();
    ended(&mut events).await;

    // Between attempts, with nothing listening.
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let (connection, mut events) = AmcpConnection::spawn("127.0.0.1", port);
    connection.connect();
    tokio::time::sleep(Duration::from_millis(100)).await;
    connection.close();
    ended(&mut events).await;

    // Connected, with a write just before the close: it still goes out.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (connection, mut events) = AmcpConnection::spawn("127.0.0.1", port);
    connection.connect();
    let (socket, _) = listener.accept().await.unwrap();
    assert_eq!(next(&mut events).await, up(true));
    connection.write("REMOVE 1 STREAM");
    connection.close();
    assert_eq!(
        next(&mut events).await,
        ConnectionEvent::MessageWritten("REMOVE 1 STREAM".into())
    );
    ended(&mut events).await;
    let mut line = String::new();
    BufReader::new(socket).read_line(&mut line).await.unwrap();
    assert_eq!(line, "REMOVE 1 STREAM\r\n");
    assert!(!connection.is_connected());
    // Later calls on the handle do nothing.
    connection.connect();
    connection.write("PLAY 1");
}

/// Item 355: the window, the on-air timers and the panels write on one
/// connection from several threads at once. Every line reaches the server
/// whole and once, each thread's in its order, also while the server reads
/// slowly (the task's write buffer fills and drains between the writes).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn writes_from_many_threads_arrive_whole_and_in_each_threads_order() {
    const THREADS: usize = 6;
    const EACH: usize = 300;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (connection, mut events) = AmcpConnection::spawn("127.0.0.1", port);
    connection.connect();
    let (socket, _) = listener.accept().await.unwrap();
    assert_eq!(next(&mut events).await, up(true));

    // A slow reader: small reads with pauses, so the client buffers.
    let reader = tokio::spawn(async move {
        let mut read = BufReader::with_capacity(64, socket);
        let mut lines = Vec::new();
        while lines.len() < THREADS * EACH {
            let mut line = String::new();
            if read.read_line(&mut line).await.unwrap() == 0 {
                break;
            }
            if lines.len() % 97 == 0 {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            lines.push(line);
        }
        lines
    });

    let writers: Vec<_> = (0..THREADS)
        .map(|t| {
            let connection = connection.clone();
            std::thread::spawn(move || {
                for i in 0..EACH {
                    // Long enough that a line spans several socket writes.
                    connection.write(format!("CG {t}-{i} ADD 1 \"{}\" 1", "x".repeat(200)));
                }
            })
        })
        .collect();
    for writer in writers {
        writer.join().unwrap();
    }

    let lines = timeout(Duration::from_secs(30), reader)
        .await
        .expect("every line in time")
        .unwrap();
    assert_eq!(lines.len(), THREADS * EACH);
    let mut next_of = [0usize; THREADS];
    for line in &lines {
        let body = line.strip_suffix("\r\n").expect("a whole line");
        let id = body
            .strip_prefix("CG ")
            .and_then(|rest| rest.split(' ').next())
            .expect("not torn");
        let (t, i) = id.split_once('-').unwrap();
        let (t, i): (usize, usize) = (t.parse().unwrap(), i.parse().unwrap());
        assert_eq!(i, next_of[t], "thread {t}'s writes out of order");
        next_of[t] += 1;
        assert_eq!(body.len(), format!("CG {t}-{i} ADD 1 \"\" 1").len() + 200);
    }
}
