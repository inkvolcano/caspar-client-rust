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

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use std::pin::Pin;
use std::task::{Context, Poll};

use futures_util::StreamExt;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::sync::mpsc::UnboundedSender;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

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

/// What WebSocket clients may hold of the listener.
///
/// QWebSocketServer took any number of connections, waited for a handshake
/// as long as the client liked and accepted messages up to 2 GB, so one
/// machine on the network could hold every handle or all memory
/// (DIFFERENCES.md). A controller sends one small JSON frame per trigger and
/// keeps one connection, so these are far from anything real.
#[derive(Clone, Debug, PartialEq)]
pub struct WebSocketLimits {
    /// The HTTP upgrade must be complete within this.
    pub handshake_timeout: Duration,
    /// Connections open at once; more are closed as they arrive.
    pub max_connections: usize,
    /// Connections open at once from one address.
    pub max_connections_per_peer: usize,
    /// The largest message (all its fragments), and the largest frame.
    pub max_message_size: usize,
}

impl Default for WebSocketLimits {
    fn default() -> Self {
        Self {
            handshake_timeout: Duration::from_secs(10),
            max_connections: 256,
            max_connections_per_peer: 32,
            max_message_size: 1024 * 1024,
        }
    }
}

/// How long the accept loop waits after the system refused a connection
/// (out of file handles, say) before it tries again, rather than spinning.
pub const ACCEPT_BACKOFF: Duration = Duration::from_millis(100);

/// Starts the WebSocket listener on `port`. Must be called inside a tokio
/// runtime. A port that cannot be bound is logged ("Unable to listen on port
/// N", as before) and returned as the error.
pub fn bind_websocket(port: u16, events: UnboundedSender<OscEvent>) -> io::Result<ListenerHandle> {
    bind_websocket_with_limits(port, events, WebSocketLimits::default())
}

/// [`bind_websocket`] with other limits (tests use small ones).
pub fn bind_websocket_with_limits(
    port: u16,
    events: UnboundedSender<OscEvent>,
    limits: WebSocketLimits,
) -> io::Result<ListenerHandle> {
    let listener = qtcompat::net::listen_any(port)
        .inspect_err(|_| log::warn!("Unable to listen on port {port}"))?;
    let local_addr = listener.local_addr()?;
    log::debug!(
        "Listening for incoming OSC messages over WebSocket on port {}",
        local_addr.port()
    );
    let limits = Arc::new(limits);
    let task = tokio::spawn(async move {
        let mut connections = tokio::task::JoinSet::new();
        let per_peer: Arc<Mutex<HashMap<IpAddr, usize>>> = Arc::default();
        let mut refused_since_last_log = false;
        loop {
            tokio::select! {
                accepted = listener.accept() => {
                    let (stream, peer) = match accepted {
                        Ok(accepted) => accepted,
                        // EMFILE and the like come back at once: without a
                        // pause this loop would spin a core.
                        Err(error) => {
                            log::warn!("OSC WebSocket listener cannot accept a connection: {error}");
                            tokio::time::sleep(ACCEPT_BACKOFF).await;
                            continue;
                        }
                    };
                    let ip = canonical(peer.ip());
                    let place = PeerPlace::take(&per_peer, ip, limits.max_connections_per_peer);
                    let Some(place) = place.filter(|_| connections.len() < limits.max_connections) else {
                        if !refused_since_last_log {
                            log::warn!("OSC WebSocket listener is full; closing new connections from {ip}");
                            refused_since_last_log = true;
                        }
                        drop(stream);
                        continue;
                    };
                    refused_since_last_log = false;
                    let limits = limits.clone();
                    let events = events.clone();
                    connections.spawn(async move {
                        // Given back when the task ends, by panic too.
                        let _place = place;
                        serve(stream, peer, events, &limits).await;
                    });
                }
                Some(_) = connections.join_next(), if !connections.is_empty() => {}
            }
        }
    });
    Ok(ListenerHandle::new(local_addr, task))
}

/// One connection's place in the per-address count; gives it back when
/// dropped, however the connection's task ends.
struct PeerPlace {
    counts: Arc<Mutex<HashMap<IpAddr, usize>>>,
    ip: IpAddr,
}

impl PeerPlace {
    fn take(counts: &Arc<Mutex<HashMap<IpAddr, usize>>>, ip: IpAddr, max: usize) -> Option<Self> {
        let mut map = counts.lock().unwrap_or_else(|e| e.into_inner());
        let count = map.entry(ip).or_default();
        if *count >= max {
            if *count == 0 {
                map.remove(&ip);
            }
            return None;
        }
        *count += 1;
        Some(Self {
            counts: counts.clone(),
            ip,
        })
    }
}

impl Drop for PeerPlace {
    fn drop(&mut self) {
        let mut map = self.counts.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(count) = map.get_mut(&self.ip) {
            *count -= 1;
            if *count == 0 {
                map.remove(&self.ip);
            }
        }
    }
}

/// localhost seen through a dual-stack socket is still localhost.
fn canonical(peer: IpAddr) -> IpAddr {
    match peer {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(peer, IpAddr::V4),
        v4 => v4,
    }
}

/// The tungstenite settings for [`WebSocketLimits`].
fn config(limits: &WebSocketLimits) -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(Some(limits.max_message_size))
        .max_frame_size(Some(limits.max_message_size))
}

/// The most of the HTTP upgrade request read before deciding how to answer
/// it; a longer request goes to tungstenite as before, which refuses it.
const MAX_REQUEST_HEAD: usize = 16 * 1024;

/// Reads the upgrade request up to its blank line (or [`MAX_REQUEST_HEAD`],
/// or the end of the stream). The bytes come back in full, including any the
/// client sent after the request.
async fn read_request_head<S: AsyncRead + Unpin>(stream: &mut S) -> io::Result<Vec<u8>> {
    let mut head = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    while head.len() < MAX_REQUEST_HEAD && !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        head.extend_from_slice(&chunk[..n]);
    }
    Ok(head)
}

/// The `Sec-WebSocket-Key` of an upgrade request that tungstenite 0.30 would
/// refuse only for the key's form (not 24 base64 characters of 16 bytes),
/// with the length of the request head. QWebSocketServer only needs the key
/// to be there and non-empty (`QWebSocketHandshakeRequest`), and so did this
/// listener before; every other check is tungstenite's own.
fn key_only_qt_accepts(head: &[u8]) -> Option<(String, usize)> {
    let end = head.windows(4).position(|w| w == b"\r\n\r\n")? + 4;
    let text = std::str::from_utf8(&head[..end]).ok()?;
    let mut lines = text.split("\r\n");
    let mut request_line = lines.next()?.split(' ');
    let (method, _target, version) = (
        request_line.next()?,
        request_line.next()?,
        request_line.next()?,
    );
    if method != "GET"
        || !(version == "HTTP/1.1"
            || version.starts_with("HTTP/2")
            || version.starts_with("HTTP/3"))
    {
        return None;
    }
    let header = |name: &str| {
        text.split("\r\n").skip(1).find_map(|line| {
            let (n, v) = line.split_once(':')?;
            n.trim()
                .eq_ignore_ascii_case(name)
                .then(|| v.trim().to_string())
        })
    };
    let connection = header("Connection")?;
    if !connection
        .split([' ', ','])
        .any(|p| p.eq_ignore_ascii_case("Upgrade"))
    {
        return None;
    }
    if !header("Upgrade")?.eq_ignore_ascii_case("websocket")
        || header("Sec-WebSocket-Version")? != "13"
    {
        return None;
    }
    let key = header("Sec-WebSocket-Key")?;
    let well_formed = key.len() == 24
        && base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &key)
            .is_ok_and(|bytes| bytes.len() == 16);
    (!key.is_empty() && !well_formed).then_some((key, end))
}

/// A stream that first gives back bytes already read from it.
struct Replayed<S> {
    read: Vec<u8>,
    at: usize,
    stream: S,
}

impl<S: AsyncRead + Unpin> AsyncRead for Replayed<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.at < self.read.len() {
            let n = buf.remaining().min(self.read.len() - self.at);
            let at = self.at;
            buf.put_slice(&self.read[at..at + n]);
            self.at += n;
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut self.stream).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Replayed<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

/// The upgrade, as QWebSocketServer does it: tungstenite's handshake for
/// every request, except one it would refuse only for the form of its key,
/// which is answered here with the `Sec-WebSocket-Accept` of that key.
async fn handshake<S>(
    mut stream: S,
    limits: &WebSocketLimits,
) -> Option<WebSocketStream<Replayed<S>>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let head = read_request_head(&mut stream).await.ok()?;
    if let Some((key, end)) = key_only_qt_accepts(&head) {
        let response = format!(
            "HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Accept: {}\r\n\r\n",
            derive_accept_key(key.as_bytes())
        );
        stream.write_all(response.as_bytes()).await.ok()?;
        let rest = head[end..].to_vec();
        let stream = Replayed {
            read: Vec::new(),
            at: 0,
            stream,
        };
        return Some(
            WebSocketStream::from_partially_read(stream, rest, Role::Server, Some(config(limits)))
                .await,
        );
    }
    let stream = Replayed {
        read: head,
        at: 0,
        stream,
    };
    tokio_tungstenite::accept_async_with_config(stream, Some(config(limits)))
        .await
        .ok()
}

/// One connection, from the upgrade to the close: the handshake within the
/// limits' timeout, then every text frame to `events`. Public for the
/// socket-level fuzz target, which runs it on an in-memory stream.
pub async fn serve<S>(
    stream: S,
    peer: SocketAddr,
    events: UnboundedSender<OscEvent>,
    limits: &WebSocketLimits,
) where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let Ok(Some(mut socket)) =
        tokio::time::timeout(limits.handshake_timeout, handshake(stream, limits)).await
    else {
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

#[cfg(test)]
mod place_tests {
    use super::*;

    #[tokio::test]
    async fn a_place_is_given_back_when_its_task_panics() {
        let counts: Arc<Mutex<HashMap<IpAddr, usize>>> = Arc::default();
        let ip = IpAddr::from([10, 0, 0, 1]);
        let place = PeerPlace::take(&counts, ip, 1).unwrap();
        assert!(PeerPlace::take(&counts, ip, 1).is_none());
        let task = tokio::spawn(async move {
            let _place = place;
            panic!("a connection task that panics");
        });
        assert!(task.await.is_err());
        assert!(counts.lock().unwrap().is_empty());
        assert!(PeerPlace::take(&counts, ip, 1).is_some());
    }
}
