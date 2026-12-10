//! The OSC WebSocket listener at the socket layer: whatever a client sends,
//! cut into writes of any size, into `websocket::serve` on an in-memory
//! stream. Half the inputs start with a valid upgrade request, so the frames
//! after it (masked, fragmented, control frames, oversized) are reached.
//!
//! Besides "no panic": the connection ends once the client stops sending (no
//! stall), and every event has a path and arguments.
#![no_main]

use caspar_osc::websocket::{serve, WebSocketLimits};
use libfuzzer_sys::fuzz_target;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

const UPGRADE: &[u8] = b"GET / HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n";

fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    })
}

fuzz_target!(|data: &[u8]| {
    let [flags, cut, rest @ ..] = data else {
        return;
    };
    let mut input = Vec::new();
    if flags & 1 == 1 {
        input.extend_from_slice(UPGRADE);
    }
    input.extend_from_slice(rest);
    let limits = WebSocketLimits {
        handshake_timeout: Duration::from_secs(5),
        max_message_size: 512,
        ..WebSocketLimits::default()
    };
    let step = 1 + usize::from(*cut);

    runtime().block_on(async {
        let (client, server) = tokio::io::duplex(64 * 1024);
        let (tx, mut events) = tokio::sync::mpsc::unbounded_channel();
        let served = tokio::spawn(async move {
            serve(server, "127.0.0.1:9".parse().unwrap(), tx, &limits).await;
        });
        let (mut from_server, mut to_server) = tokio::io::split(client);
        // Drain what the server writes, so it never blocks on a full pipe.
        let drain = tokio::spawn(async move {
            let _ = tokio::io::copy(&mut from_server, &mut tokio::io::sink()).await;
        });
        for piece in input.chunks(step) {
            if to_server.write_all(piece).await.is_err() {
                break;
            }
        }
        let _ = to_server.shutdown().await;
        drop(to_server);
        tokio::time::timeout(Duration::from_secs(10), served)
            .await
            .expect("the connection ends once the client is done")
            .unwrap();
        drain.abort();
        while let Ok(event) = events.try_recv() {
            assert!(!event.path.is_empty());
            assert!(!event.arguments.is_empty());
        }
    });
});
