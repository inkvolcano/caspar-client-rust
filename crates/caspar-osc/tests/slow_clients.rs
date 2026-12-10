//! Slow, greedy and odd clients against the OSC listeners at the socket
//! layer (item 371): a WebSocket client that trickles its handshake, opens
//! too many connections or sends too large a message must not hold the
//! listener; fragmented messages still work; oversized UDP datagrams are
//! dropped and the listener carries on (DIFFERENCES.md).

use std::net::{Ipv4Addr, UdpSocket};
use std::time::{Duration, Instant};

use caspar_osc::listener::{MonitorListener, RECEIVE_BUFFER_SIZE};
use caspar_osc::outbound::OutboundPacketStream;
use caspar_osc::{bind_control, bind_websocket_with_limits, OscEvent, WebSocketLimits};
use futures_util::SinkExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};
use tokio_tungstenite::tungstenite::protocol::frame::coding::{Data, OpCode};
use tokio_tungstenite::tungstenite::protocol::frame::Frame;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

async fn next(events: &mut UnboundedReceiver<OscEvent>) -> OscEvent {
    tokio::time::timeout(Duration::from_secs(5), events.recv())
        .await
        .expect("an event within 5 s")
        .expect("listener still running")
}

fn limits() -> WebSocketLimits {
    WebSocketLimits {
        handshake_timeout: Duration::from_millis(300),
        max_connections: 8,
        max_connections_per_peer: 2,
        max_message_size: 1024,
    }
}

async fn client(port: u16) -> WebSocketStream<TcpStream> {
    let stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    tokio_tungstenite::client_async(format!("ws://127.0.0.1:{port}/"), stream)
        .await
        .unwrap()
        .0
}

const PLAY: &str = r#"{"path":"/control/abc/play","args":[1]}"#;

// difference: osc/websocket-limits
#[tokio::test]
async fn a_handshake_sent_a_byte_at_a_time_is_dropped() {
    let (tx, mut events) = unbounded_channel();
    let listener = bind_websocket_with_limits(0, tx, limits()).unwrap();
    let port = listener.local_addr().port();

    let socket = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let started = Instant::now();
    let (mut read, mut write) = socket.into_split();
    write.write_all(b"GET / HTTP/1.1\r\nX-a: ").await.unwrap();
    let writer = tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(50)).await;
            if write.write_all(b"a").await.is_err() {
                return;
            }
        }
    });
    let mut answer = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), read.read_to_end(&mut answer))
        .await
        .expect("the listener drops a client that trickles its handshake")
        .ok();
    writer.abort();
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );

    // Others are served all along.
    let mut good = client(port).await;
    good.send(Message::text(PLAY)).await.unwrap();
    assert_eq!(next(&mut events).await.path, "/control/abc/play");
}

// difference: osc/websocket-limits
#[tokio::test]
async fn connections_past_the_limit_are_closed_and_the_listener_recovers() {
    let (tx, mut events) = unbounded_channel();
    let listener = bind_websocket_with_limits(0, tx, limits()).unwrap();
    let port = listener.local_addr().port();

    let first = client(port).await;
    let _second = client(port).await;

    // A third from this address is closed before its handshake.
    let stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let refused = tokio::time::timeout(
        Duration::from_secs(2),
        tokio_tungstenite::client_async(format!("ws://127.0.0.1:{port}/"), stream),
    )
    .await
    .expect("closed at once, not held");
    assert!(refused.is_err());

    // One leaves; a new one gets its place.
    drop(first);
    let mut third = None;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(20)).await;
        let stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        if let Ok((socket, _)) =
            tokio_tungstenite::client_async(format!("ws://127.0.0.1:{port}/"), stream).await
        {
            third = Some(socket);
            break;
        }
    }
    let mut third = third.expect("a place frees when a client leaves");
    third.send(Message::text(PLAY)).await.unwrap();
    assert_eq!(next(&mut events).await.path, "/control/abc/play");
}

// difference: osc/websocket-limits
#[tokio::test]
async fn a_message_past_the_size_limit_closes_only_its_connection() {
    let (tx, mut events) = unbounded_channel();
    let listener = bind_websocket_with_limits(0, tx, limits()).unwrap();
    let port = listener.local_addr().port();

    let mut greedy = client(port).await;
    let mut good = client(port).await;

    let big = format!(
        r#"{{"path":"/control/big","args":["{}"]}}"#,
        "x".repeat(2000)
    );
    greedy.send(Message::text(big)).await.unwrap();
    // Small fragments that add up past the limit count as one message.
    let mut fragments = Vec::new();
    for i in 0..4 {
        let opcode = if i == 0 {
            OpCode::Data(Data::Text)
        } else {
            OpCode::Data(Data::Continue)
        };
        fragments.push(Frame::message(vec![b' '; 400], opcode, i == 3));
    }
    for fragment in fragments {
        if greedy.send(Message::Frame(fragment)).await.is_err() {
            break;
        }
    }

    good.send(Message::text(PLAY)).await.unwrap();
    assert_eq!(next(&mut events).await.path, "/control/abc/play");
    let closed = tokio::time::timeout(
        Duration::from_secs(2),
        futures_util::StreamExt::next(&mut greedy),
    )
    .await
    .expect("the greedy connection is closed");
    assert!(!matches!(closed, Some(Ok(Message::Text(_)))));
}

#[tokio::test]
async fn a_message_in_fragments_is_dispatched_whole() {
    let (tx, mut events) = unbounded_channel();
    let listener = bind_websocket_with_limits(0, tx, limits()).unwrap();
    let port = listener.local_addr().port();
    let mut socket = client(port).await;

    let bytes = PLAY.as_bytes();
    let pieces: Vec<&[u8]> = bytes.chunks(7).collect();
    for (i, piece) in pieces.iter().enumerate() {
        let opcode = if i == 0 {
            OpCode::Data(Data::Text)
        } else {
            OpCode::Data(Data::Continue)
        };
        let last = i + 1 == pieces.len();
        socket
            .send(Message::Frame(Frame::message(piece.to_vec(), opcode, last)))
            .await
            .unwrap();
        // A ping between fragments is allowed and answered.
        if i == 1 {
            socket
                .send(Message::Ping(b"p".to_vec().into()))
                .await
                .unwrap();
        }
    }
    let event = next(&mut events).await;
    assert_eq!(event.path, "/control/abc/play");
}

fn control_datagram(path: &str) -> Vec<u8> {
    let mut stream = OutboundPacketStream::new(256);
    stream.begin_message(path.as_bytes()).unwrap();
    stream.int32(1).unwrap();
    stream.end_message().unwrap();
    stream.data().to_vec()
}

#[tokio::test]
async fn an_oversized_datagram_is_dropped_and_the_listener_carries_on() {
    let (tx, mut events) = unbounded_channel();
    let listener = bind_control(0, tx).unwrap();
    let port = listener.local_addr().port();
    let sender = UdpSocket::bind("127.0.0.1:0").unwrap();

    // A whole message, padded far past the receive buffer: the socket cuts
    // it, and the cut packet is malformed.
    let mut big = control_datagram("/control/big");
    // Twice the buffer: past it, but under macOS's 9,216-byte UDP send limit.
    big.resize(RECEIVE_BUFFER_SIZE * 2, 0);
    sender.send_to(&big, ("127.0.0.1", port)).unwrap();
    sender.send_to(&[], ("127.0.0.1", port)).unwrap();
    sender.send_to(&[0xff; 3], ("127.0.0.1", port)).unwrap();
    sender
        .send_to(&control_datagram("/control/abc/play"), ("127.0.0.1", port))
        .unwrap();
    assert_eq!(next(&mut events).await.path, "127.0.0.1/control/abc/play");
}

// difference: osc/monitor-batch-path-cap
#[test]
fn a_monitor_batch_holds_a_bounded_number_of_paths() {
    let mut monitor = MonitorListener::with_max_paths(3);
    for i in 0..5 {
        monitor.process_packet(
            &control_datagram(&format!("/channel/{i}")),
            Ipv4Addr::LOCALHOST,
        );
    }
    assert_eq!(monitor.dropped(), 2);
    // A path already in the batch still takes its latest value.
    monitor.process_packet(&control_datagram("/channel/0"), Ipv4Addr::LOCALHOST);
    assert_eq!(monitor.dropped(), 2);
    let batch = monitor.take_batch();
    assert_eq!(
        batch.iter().map(|e| e.path.as_str()).collect::<Vec<_>>(),
        [
            "127.0.0.1/channel/0",
            "127.0.0.1/channel/1",
            "127.0.0.1/channel/2"
        ]
    );
    assert_eq!(monitor.dropped(), 0);
    monitor.process_packet(&control_datagram("/channel/4"), Ipv4Addr::LOCALHOST);
    assert_eq!(monitor.take_batch().len(), 1);
}

/// A masked text frame as a client sends it.
fn client_text_frame(text: &str) -> Vec<u8> {
    let mask = [0x12, 0x34, 0x56, 0x78];
    let payload = text.as_bytes();
    assert!(payload.len() < 126);
    let mut frame = vec![0x81, 0x80 | payload.len() as u8];
    frame.extend_from_slice(&mask);
    frame.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    frame
}

// QWebSocketServer upgrades any request whose Sec-WebSocket-Key is present
// and non-empty; tungstenite 0.30 refuses a key that is not 16 bytes of
// base64. Controllers with a hand-made handshake must keep working.
#[tokio::test]
async fn a_hand_made_key_is_upgraded_as_qt_upgrades_it() {
    let (tx, mut events) = unbounded_channel();
    let listener = bind_websocket_with_limits(0, tx, limits()).unwrap();
    let port = listener.local_addr().port();

    let mut socket = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    // The request and a first frame in one write: the frame must not be lost.
    let mut bytes = b"GET / HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: casparcg\r\nSec-WebSocket-Version: 13\r\n\r\n".to_vec();
    bytes.extend(client_text_frame(PLAY));
    socket.write_all(&bytes).await.unwrap();

    let mut response = Vec::new();
    while !response.windows(4).any(|w| w == b"\r\n\r\n") {
        let mut byte = [0u8; 1];
        socket.read_exact(&mut byte).await.unwrap();
        response.push(byte[0]);
    }
    let response = String::from_utf8(response).unwrap();
    assert!(response.starts_with("HTTP/1.1 101"), "{response}");
    let accept = tokio_tungstenite::tungstenite::handshake::derive_accept_key(b"casparcg");
    assert!(
        response.contains(&format!("Sec-WebSocket-Accept: {accept}\r\n")),
        "{response}"
    );
    assert_eq!(next(&mut events).await.path, "/control/abc/play");

    socket
        .write_all(&client_text_frame(
            r#"{"path":"/control/abc/stop","args":[1]}"#,
        ))
        .await
        .unwrap();
    assert_eq!(next(&mut events).await.path, "/control/abc/stop");
}

#[tokio::test]
async fn an_empty_key_is_still_refused() {
    let (tx, _events) = unbounded_channel();
    let listener = bind_websocket_with_limits(0, tx, limits()).unwrap();
    let port = listener.local_addr().port();
    let mut socket = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    socket
        .write_all(b"GET / HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: \r\nSec-WebSocket-Version: 13\r\n\r\n")
        .await
        .unwrap();
    let mut answer = Vec::new();
    let read = tokio::time::timeout(Duration::from_secs(5), socket.read_to_end(&mut answer)).await;
    assert!(read.is_ok(), "the listener closes the connection");
    assert!(!String::from_utf8_lossy(&answer).starts_with("HTTP/1.1 101"));
}
