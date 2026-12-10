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
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};

use futures_util::StreamExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::UnboundedSender;
use tokio_tungstenite::tungstenite::Message;

use crate::json::{from_json, JsonValue};
use crate::listener::{ListenerHandle, OscEvent};
use crate::value::OscValue;

/// `textMessageReceived`: the event a text frame stands for, if any.
///
/// `text` is the frame as Rust received it. QtWebSockets decodes a frame with
/// a `QStringDecoder` that drops a byte order mark at its start, and then
/// `QJsonDocument::fromJson` drops one more, so both are dropped here.
pub fn parse_text_message(text: &str) -> Option<OscEvent> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let document = from_json(text.as_bytes());
    // document.object(): an array at the top is an empty object.
    let object = match &document {
        Some(object @ JsonValue::Object(_)) => object,
        _ => return None,
    };

    let path = match object.get("path") {
        Some(JsonValue::String(units)) => qtcompat::utf8::utf16_to_string(units),
        _ => String::new(),
    };

    let arguments: Vec<OscValue> = match object.get("args") {
        Some(JsonValue::Array(values)) => values
            .iter()
            .filter_map(|value| match value {
                JsonValue::Bool(b) => Some(OscValue::Bool(*b)),
                JsonValue::Double(d) => Some(OscValue::Double(*d)),
                JsonValue::String(units) => {
                    Some(OscValue::String(qtcompat::utf8::utf16_to_string(units)))
                }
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

/// `EAFNOSUPPORT` / `WSAEAFNOSUPPORT`: the system has no IPv6.
fn is_no_ipv6(error: &io::Error) -> bool {
    if error.kind() == io::ErrorKind::AddrNotAvailable {
        return true;
    }
    #[cfg(target_os = "linux")]
    const EAFNOSUPPORT: i32 = 97;
    #[cfg(windows)]
    const EAFNOSUPPORT: i32 = 10047;
    #[cfg(not(any(target_os = "linux", windows)))]
    const EAFNOSUPPORT: i32 = 47; // macOS and the BSDs
    error.raw_os_error() == Some(EAFNOSUPPORT)
}

fn listen_on(socket: socket2::Socket, address: SocketAddr) -> io::Result<socket2::Socket> {
    #[cfg(unix)]
    socket.set_reuse_address(true)?;
    socket.bind(&address.into())?;
    socket.listen(128)?;
    Ok(socket)
}

/// `QHostAddress::Any`: dual-stack where the system allows it, else IPv4.
///
/// IPv4 alone is used only when the system has no IPv6 (or no dual-stack
/// sockets). Every other failure is returned: falling back on, say, a port in
/// use would let Windows, where the IPv4 side of a dual-stack port is not held
/// for it, "listen" on a port another listener owns. Qt reported "Unable to
/// listen" there.
fn bind_any(port: u16) -> io::Result<TcpListener> {
    use socket2::{Domain, Protocol, Socket, Type};
    let any_v6 = SocketAddr::V6(SocketAddrV6::new(Ipv6Addr::UNSPECIFIED, port, 0, 0));
    let any_v4 = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port));
    let ipv4_only = || {
        listen_on(
            Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))?,
            any_v4,
        )
    };

    let socket = match Socket::new(Domain::IPV6, Type::STREAM, Some(Protocol::TCP)) {
        Err(_) => ipv4_only()?,
        Ok(v6) => match v6.set_only_v6(false) {
            Err(_) => ipv4_only()?,
            Ok(()) => match listen_on(v6, any_v6) {
                Ok(socket) => socket,
                Err(e) if is_no_ipv6(&e) => ipv4_only()?,
                Err(e) => return Err(e),
            },
        },
    };
    socket.set_nonblocking(true)?;
    TcpListener::from_std(socket.into())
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
    let listener = bind_any(port).inspect_err(|_| log::warn!("Unable to listen on port {port}"))?;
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
