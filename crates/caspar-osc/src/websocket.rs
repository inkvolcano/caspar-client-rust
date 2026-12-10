//! Port of `Osc/OscWebSocketListener`: OSC over WebSocket.
//!
//! The protocol is a JSON text frame:
//!
//! ```json
//! { "path": "/valid/path", "args": [ arg1, arg2, ... ] }
//! ```
//!
//! Booleans, numbers (always doubles) and strings become arguments; anything
//! else in `args` is skipped. A frame is dispatched only with a non-empty
//! string `path` and at least one argument. The path is dispatched as it is,
//! with no sender address in front.

use std::io;
use std::net::SocketAddr;

use futures_util::StreamExt;
use tokio::net::TcpStream;
use tokio::sync::mpsc::UnboundedSender;
use tokio_tungstenite::tungstenite::Message;

use crate::listener::{ListenerHandle, OscEvent};
use crate::value::OscValue;
use caspar_common::qt_json::{self, Json};

/// `textMessageReceived`: the event a text frame stands for, if any.
///
/// `text` is the frame as Rust received it. QtWebSockets decodes a frame with
/// a `QStringDecoder` that drops a byte order mark at its start, and then
/// `QJsonDocument::fromJson` drops one more, so both are dropped here.
pub fn parse_text_message(text: &str) -> Option<OscEvent> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    // The strings are only ever sent on as UTF-8, so a lone surrogate is the
    // `?` that `QString::toUtf8` writes for it.
    let document = qt_json::parse_as_utf8(text.as_bytes()).ok();
    // document.object(): an array at the top is an empty object.
    let object = match &document {
        Some(Json::Object(object)) => object,
        _ => return None,
    };

    let path = match object.get("path") {
        Some(Json::String(path)) => path.clone(),
        _ => String::new(),
    };

    // `isDouble()` is true for every JSON number, integer or not.
    let arguments: Vec<OscValue> = match object.get("args") {
        Some(Json::Array(values)) => values
            .iter()
            .filter_map(|value| match value {
                Json::Bool(b) => Some(OscValue::Bool(*b)),
                Json::Integer(n) => Some(OscValue::Double(*n as f64)),
                Json::Double(d) => Some(OscValue::Double(*d)),
                Json::String(s) => Some(OscValue::String(s.clone())),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };

    if path.is_empty() || arguments.is_empty() {
        None
    } else {
        Some(OscEvent { path, arguments })
    }
}

/// `QHostAddress::toString()` of a peer: IPv4 peers on a dual-stack socket
/// show as `::ffff:a.b.c.d`, as Qt shows them.
fn peer_string(peer: &SocketAddr) -> String {
    peer.ip().to_string()
}

/// Starts the WebSocket listener on `port`. Must be called inside a tokio
/// runtime. A port that cannot be bound is logged ("Unable to listen on port
/// N", as before) and returned as the error.
pub fn bind_websocket(port: u16, events: UnboundedSender<OscEvent>) -> io::Result<ListenerHandle> {
    let listener = qtcompat::net::listen_any(port)
        .inspect_err(|_| log::warn!("Unable to listen on port {port}"))?;
    let local_addr = listener.local_addr()?;
    log::debug!(
        "Listening for incoming OSC messages over WebSocket on port {}",
        local_addr.port()
    );
    let task = tokio::spawn(async move {
        let mut connections = tokio::task::JoinSet::new();
        loop {
            tokio::select! {
                accepted = listener.accept() => {
                    if let Ok((stream, peer)) = accepted {
                        connections.spawn(serve(stream, peer, events.clone()));
                    }
                }
                Some(_) = connections.join_next(), if !connections.is_empty() => {}
            }
        }
    });
    Ok(ListenerHandle::new(local_addr, task))
}

async fn serve(stream: TcpStream, peer: SocketAddr, events: UnboundedSender<OscEvent>) {
    let Ok(mut socket) = tokio_tungstenite::accept_async(stream).await else {
        return;
    };
    log::debug!("Accepted connection from {}", peer_string(&peer));
    while let Some(message) = socket.next().await {
        match message {
            Ok(Message::Text(text)) => {
                if let Some(event) = parse_text_message(text.as_str()) {
                    log::debug!(
                        "Received OSC message over WebSocket from {}:{}: {}",
                        peer_string(&peer),
                        peer.port(),
                        event.path
                    );
                    if events.send(event).is_err() {
                        break;
                    }
                }
            }
            Ok(Message::Close(_)) | Err(_) => break,
            // Binary frames were never connected to anything; pings are
            // answered by tungstenite.
            Ok(_) => {}
        }
    }
    log::debug!("Client {} was disconnected", peer_string(&peer));
}
