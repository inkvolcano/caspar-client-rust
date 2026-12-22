//! The listeners and the sender over real sockets on the loopback interface.

use std::net::UdpSocket;
use std::time::Duration;

use caspar_osc::listener::DEFAULT_MONITOR_BATCH_INTERVAL;
use caspar_osc::outbound::OutboundPacketStream;
use caspar_osc::{bind_control, bind_monitor, bind_websocket, OscEvent, OscSender, OscValue};
use futures_util::SinkExt;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};
use tokio_tungstenite::tungstenite::Message;

async fn next(events: &mut UnboundedReceiver<OscEvent>) -> OscEvent {
    tokio::time::timeout(Duration::from_secs(5), events.recv())
        .await
        .expect("an event within 5 s")
        .expect("listener still running")
}

async fn nothing_for(events: &mut UnboundedReceiver<OscEvent>, wait: Duration) {
    if let Ok(Some(event)) = tokio::time::timeout(wait, events.recv()).await {
        panic!("unexpected event {event:?}");
    }
}

#[tokio::test]
async fn the_control_listener_hears_the_sender() {
    let (tx, mut events) = unbounded_channel();
    let listener = bind_control(0, tx).unwrap();
    let port = listener.local_addr().port();

    let sender = OscSender::new();
    sender
        .send(
            "127.0.0.1",
            port,
            "/channel/1/ignored",
            &OscValue::Int(1),
            false,
        )
        .unwrap();
    sender
        .send(
            "127.0.0.1",
            port,
            "/control/abc/play",
            &OscValue::Int(1),
            false,
        )
        .unwrap();
    sender
        .send(
            "localhost",
            port,
            "/control/abc/stop",
            &OscValue::Bool(true),
            true,
        )
        .unwrap();

    let play = next(&mut events).await;
    assert_eq!(play.path, "127.0.0.1/control/abc/play");
    assert_eq!(play.arguments, vec![OscValue::Int(1)]);
    let stop = next(&mut events).await;
    assert_eq!(stop.path, "127.0.0.1/control/abc/stop");
    assert_eq!(stop.arguments, vec![OscValue::Bool(true)]);
}

#[tokio::test]
async fn oversized_and_empty_datagrams_are_dropped() {
    let (tx, mut events) = unbounded_channel();
    let listener = bind_control(0, tx).unwrap();
    let target = listener.local_addr();
    let target = ("127.0.0.1", target.port());

    // A valid message of 5,000 bytes: truncated to 4,098 by the receive
    // buffer, so no longer a multiple of four, so dropped - as before.
    let mut stream = OutboundPacketStream::new(8192);
    stream.begin_message(b"/control/big/play").unwrap();
    stream.blob(&[7; 4960]).unwrap();
    stream.int32(1).unwrap();
    stream.end_message().unwrap();
    assert!(stream.data().len() > 4098);

    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket.send_to(stream.data(), target).unwrap();
    socket.send_to(&[], target).unwrap();
    socket.send_to(b"x", target).unwrap();
    OscSender::new()
        .send(
            "127.0.0.1",
            target.1,
            "/control/after/play",
            &OscValue::Int(1),
            false,
        )
        .unwrap();

    assert_eq!(next(&mut events).await.path, "127.0.0.1/control/after/play");
}

#[tokio::test]
async fn the_monitor_listener_batches() {
    let (tx, mut events) = unbounded_channel();
    let listener = bind_monitor(0, DEFAULT_MONITOR_BATCH_INTERVAL, tx, |_, _| {}).unwrap();
    let port = listener.local_addr().port();

    let sender = OscSender::new();
    sender
        .send(
            "127.0.0.1",
            port,
            "/channel/1/time",
            &OscValue::Float(1.0),
            false,
        )
        .unwrap();
    sender
        .send(
            "127.0.0.1",
            port,
            "/channel/1/time",
            &OscValue::Float(2.0),
            false,
        )
        .unwrap();
    sender
        .send(
            "127.0.0.1",
            port,
            "/control/x/play",
            &OscValue::Int(1),
            false,
        )
        .unwrap();

    let event = next(&mut events).await;
    assert_eq!(event.path, "127.0.0.1/channel/1/time");
    assert_eq!(event.arguments, vec![OscValue::Float(2.0)]);
    nothing_for(&mut events, Duration::from_millis(500)).await;
}

/// What is loaded behind the layers is told as it arrives, not with the batch.
#[tokio::test]
async fn the_monitor_listener_tells_what_is_loaded_at_once() {
    let (tx, _events) = unbounded_channel();
    let (told, mut reports) = unbounded_channel();
    let listener = bind_monitor(0, Duration::from_secs(60), tx, move |address, behind| {
        let _ = told.send((address.to_string(), behind.clone()));
    })
    .unwrap();
    let port = listener.local_addr().port();
    let sender = OscSender::new();
    for (path, value) in [
        ("foreground/producer", "image"),
        ("background/transition/type", "cut"),
        ("background/producer", "empty"),
        ("background/transition/producer", "ffmpeg"),
    ] {
        let path = format!("/channel/2/stage/layer/10/{path}");
        let value = OscValue::String(value.into());
        sender
            .send("127.0.0.1", port, &path, &value, false)
            .unwrap();
    }
    for producer in ["", "ffmpeg"] {
        let report = tokio::time::timeout(Duration::from_secs(5), reports.recv());
        let (address, behind) = report.await.expect("a report").unwrap();
        assert_eq!(address, "127.0.0.1");
        assert_eq!(behind[&2][&10], producer);
    }
}

#[tokio::test]
async fn stopping_a_listener_frees_its_port() {
    let (tx, _events) = unbounded_channel();
    let listener = bind_websocket(0, tx.clone()).unwrap();
    let port = listener.local_addr().port();
    assert!(
        bind_websocket(port, tx.clone()).is_err(),
        "the port is taken"
    );
    listener.stop();
    // Stopping aborts the listener's task; the runtime drops its socket the
    // next time it gets to the task, which on a busy Windows runner can take
    // longer than a fixed sleep (docs/testing/flakes.md). Wait for it.
    let started = std::time::Instant::now();
    loop {
        match bind_websocket(port, tx.clone()) {
            Ok(_) => break,
            Err(e) => assert!(
                started.elapsed() < Duration::from_secs(5),
                "the port was not freed: {e}"
            ),
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn the_websocket_listener_dispatches_json() {
    let (tx, mut events) = unbounded_channel();
    let listener = bind_websocket(0, tx).unwrap();
    let port = listener.local_addr().port();

    let stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let (mut socket, _) =
        tokio_tungstenite::client_async(format!("ws://127.0.0.1:{port}/"), stream)
            .await
            .unwrap();

    socket
        .send(Message::text(r#"{"path":"/control/abc/play","args":[]}"#))
        .await
        .unwrap();
    socket.send(Message::text("not json")).await.unwrap();
    socket
        .send(Message::binary(
            b"{\"path\":\"/bin\",\"args\":[1]}".to_vec(),
        ))
        .await
        .unwrap();
    socket
        .send(Message::text(
            r#"{"path":"/control/abc/play","args":[1, "two", true, null]}"#,
        ))
        .await
        .unwrap();

    let event = next(&mut events).await;
    assert_eq!(event.path, "/control/abc/play");
    assert_eq!(
        event.arguments,
        vec![
            OscValue::Double(1.0),
            OscValue::String("two".into()),
            OscValue::Bool(true)
        ]
    );
    socket.close(None).await.unwrap();
    nothing_for(&mut events, Duration::from_millis(200)).await;
}

// difference: osc/host-name-did-not-resolve-sent
#[test]
fn an_unresolvable_host_is_an_error() {
    let result = OscSender::new().send("no-such-host.invalid", 9, "/a", &OscValue::Int(1), false);
    assert!(result.is_err());
}

// difference: osc/message-too-long-oscsender-s-256
#[test]
fn a_message_too_long_for_256_bytes_is_refused() {
    let long = "x".repeat(300);
    let result = OscSender::new().send("127.0.0.1", 9, "/a", &OscValue::String(long), false);
    assert!(matches!(
        result,
        Err(caspar_osc::sender::SendError::Encode(_))
    ));
}

// difference: osc/monitor-batch-interval-0-or-less
#[tokio::test]
async fn a_zero_monitor_interval_still_flushes() {
    // OscRefreshRate is toInt() of a setting, so 0 happens; Qt flushed on
    // every event-loop pass. It must not panic here.
    let (tx, mut events) = unbounded_channel();
    let listener = bind_monitor(0, Duration::ZERO, tx, |_, _| {}).unwrap();
    let port = listener.local_addr().port();

    OscSender::new()
        .send(
            "127.0.0.1",
            port,
            "/channel/1/time",
            &OscValue::Int(5),
            false,
        )
        .unwrap();

    assert_eq!(next(&mut events).await.path, "127.0.0.1/channel/1/time");
}

// difference: osc/control-listener-s-400-ms-batch
#[tokio::test]
async fn a_control_message_is_dispatched_without_waiting_for_a_batch() {
    let (tx, mut events) = unbounded_channel();
    let listener = bind_control(0, tx).unwrap();
    let port = listener.local_addr().port();
    let started = std::time::Instant::now();
    OscSender::new()
        .send(
            "127.0.0.1",
            port,
            "/control/abc/play",
            &OscValue::Int(1),
            false,
        )
        .unwrap();
    let play = next(&mut events).await;
    assert_eq!(play.path, "127.0.0.1/control/abc/play");
    // The original's 400 ms batch timer would hold it back; allow a loaded
    // machine half of that.
    assert!(
        started.elapsed() < Duration::from_millis(200),
        "{:?}",
        started.elapsed()
    );
}
