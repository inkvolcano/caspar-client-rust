//! Port of `Osc/OscControlListener`, `Osc/OscMonitorListener` and `OscThread`.
//!
//! Both listeners bind UDP on 0.0.0.0 (3250 for control and 6250 for monitor
//! by default; the ports come from settings) and turn each OSC message into an
//! [`OscEvent`] whose path is the sender's IPv4 address followed by the
//! address pattern, e.g. `192.168.1.5/channel/1/stage/layer/10/file/time`.
//!
//! - The control listener passes on `/control...` messages at once (upstream
//!   #195) and ignores everything else. Its 400 ms batch timer is not ported:
//!   since #195 nothing fills that batch.
//! - The monitor listener ignores `/control...` and keeps the latest arguments
//!   per path, handing the batch over every `batch_interval` (200 ms by
//!   default) in `QMap` order.
//!
//! The parse and the filtering are plain functions ([`ControlListener`],
//! [`MonitorListener`]) so they can be tested without a socket; [`bind_control`]
//! and [`bind_monitor`] run them on tokio. Events go to a channel: the original
//! dispatched them to the subscription registry on the Qt main thread, and the
//! receiving end of the channel is where that happens now.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;
use tokio::task::JoinHandle;

use crate::loaded_behind::{read_loaded_behind, LoadedBehind};
use crate::packet::{process_packet, Argument, MalformedPacket, ReceivedMessage};
use crate::value::OscValue;

/// One OSC event: the path the registry dispatches on, and its arguments.
#[derive(Debug, Clone, PartialEq)]
pub struct OscEvent {
    /// Path.
    pub path: String,
    /// Arguments.
    pub arguments: Vec<OscValue>,
}

/// oscpack's receive buffer. A longer datagram is truncated to this by the
/// socket, which leaves a length that is not a multiple of four, so it is
/// dropped as malformed.
pub const RECEIVE_BUFFER_SIZE: usize = 4098;

/// Default monitor batch interval.
pub const DEFAULT_MONITOR_BATCH_INTERVAL: Duration = Duration::from_millis(200);

/// What a zero batch interval becomes in [`bind_monitor`].
pub const MINIMUM_BATCH_INTERVAL: Duration = Duration::from_millis(1);

/// `IpEndpointName::AddressAsString`: dotted quad, or `<any>` for
/// 255.255.255.255 (oscpack's `ANY_ADDRESS`).
pub fn address_as_string(address: Ipv4Addr) -> String {
    if address == Ipv4Addr::BROADCAST {
        "<any>".to_owned()
    } else {
        address.to_string()
    }
}

/// A message as both listeners see it in `ProcessMessage`.
#[derive(Debug, Clone, PartialEq)]
pub struct ListenedMessage {
    /// The address pattern alone (`eventMessage`).
    pub message: String,
    /// The event to dispatch (`eventPath` and the arguments).
    pub event: OscEvent,
}

/// The argument conversion in `ProcessMessage`: booleans, int32, int64,
/// float, double and string become `QVariant`s; every other type (symbol,
/// char, blob, nil, infinitum, time tag, colour, MIDI, array markers) is
/// skipped. Arrays are flattened.
pub fn listened_message(message: &ReceivedMessage<'_>, from: Ipv4Addr) -> ListenedMessage {
    let arguments = message
        .arguments
        .iter()
        .filter_map(|argument| match *argument {
            Argument::True => Some(OscValue::Bool(true)),
            Argument::False => Some(OscValue::Bool(false)),
            Argument::Int32(i) => Some(OscValue::Int(i)),
            Argument::Int64(h) => Some(OscValue::LongLong(h)),
            Argument::Float(f) => Some(OscValue::Float(f)),
            Argument::Double(d) => Some(OscValue::Double(d)),
            Argument::String(s) => Some(OscValue::String(qtcompat::utf8::from_utf8(s))),
            _ => None,
        })
        .collect();

    // QString("%1").arg(pattern) and QString("%1%2").arg(address).arg(pattern):
    // the address never holds a '%', so the chained arg() is a concatenation.
    let message_text = qtcompat::utf8::from_utf8(message.address_pattern);
    let path = format!("{}{}", address_as_string(from), message_text);
    ListenedMessage {
        message: message_text,
        event: OscEvent { path, arguments },
    }
}

/// `osc::OscPacketListener::ProcessPacket` wrapped in the listeners' guard:
/// the messages parsed before any error, and the error.
pub fn listen_packet(
    data: &[u8],
    from: Ipv4Addr,
) -> (Vec<ListenedMessage>, Result<(), MalformedPacket>) {
    let mut messages = Vec::new();
    let result = process_packet(data, &mut |m| messages.push(listened_message(&m, from)));
    (messages, result)
}

/// `OscControlListener` without its socket.
#[derive(Debug, Default)]
pub struct ControlListener {
    port: u16,
}

impl ControlListener {
    /// Creates a `ControlListener` from the given parts.
    pub fn new(port: u16) -> Self {
        Self { port }
    }

    /// One datagram in, the `/control` events to dispatch now out. A malformed
    /// datagram is logged and dropped; messages before the fault in a bundle
    /// still count, as they did.
    pub fn process_packet(&self, data: &[u8], from: Ipv4Addr) -> Vec<OscEvent> {
        let (messages, result) = listen_packet(data, from);
        if let Err(error) = result {
            log::debug!(
                "Dropped a malformed OSC control packet ({} bytes): {}",
                data.len(),
                error
            );
        }
        messages
            .into_iter()
            .filter(|m| m.message.starts_with("/control"))
            .map(|m| {
                log::debug!(
                    "Received OSC control message over UDP from {}:{}: {}",
                    address_as_string(from),
                    self.port,
                    m.message
                );
                m.event
            })
            .collect()
    }
}

/// A `QString` key in `QMap` order (UTF-16 code units).
#[derive(Debug, Clone, PartialEq, Eq)]
struct QtKey(String);

impl Ord for QtKey {
    fn cmp(&self, other: &Self) -> Ordering {
        qtcompat::compare_utf16(&self.0, &other.0)
    }
}

impl PartialOrd for QtKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The most distinct paths one monitor batch holds. A CasparCG server with
/// many channels and layers reports a few thousand; past this, messages for
/// paths not yet in the batch are dropped (DIFFERENCES.md). A server sends
/// every path again each frame, so the next batch has them.
pub const MAX_MONITOR_BATCH_PATHS: usize = 1 << 16;

/// `OscMonitorListener` without its socket or timer.
#[derive(Debug)]
pub struct MonitorListener {
    events: BTreeMap<QtKey, Vec<OscValue>>,
    max_paths: usize,
    dropped: usize,
}

impl Default for MonitorListener {
    fn default() -> Self {
        Self::with_max_paths(MAX_MONITOR_BATCH_PATHS)
    }
}

impl MonitorListener {
    /// Creates a `MonitorListener` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// One whose batches hold at most `max_paths` paths.
    pub fn with_max_paths(max_paths: usize) -> Self {
        Self {
            events: BTreeMap::new(),
            max_paths,
            dropped: 0,
        }
    }

    /// Messages left out of the current batch because it was full.
    pub fn dropped(&self) -> usize {
        self.dropped
    }

    /// Takes in one datagram. Every message that is not `/control...` replaces
    /// whatever its path held in the current batch. Returns what the datagram
    /// says is loaded behind the layers, which does not wait for the batch.
    pub fn process_packet(&mut self, data: &[u8], from: Ipv4Addr) -> LoadedBehind {
        let mut behind = LoadedBehind::new();
        let (messages, result) = listen_packet(data, from);
        let whole = result.is_ok();
        if let Err(error) = result {
            log::debug!(
                "Dropped a malformed OSC monitor packet ({} bytes): {}",
                data.len(),
                error
            );
        }
        for m in messages {
            if m.message.starts_with("/control") {
                continue;
            }
            if whole {
                read_loaded_behind(&m.message, &m.event.arguments, &mut behind);
            }
            let key = QtKey(m.event.path);
            if self.events.len() >= self.max_paths && !self.events.contains_key(&key) {
                self.dropped += 1;
                continue;
            }
            self.events.insert(key, m.event.arguments);
        }
        behind
    }

    /// `sendEventBatch`: the batch so far, in path order, leaving it empty.
    pub fn take_batch(&mut self) -> Vec<OscEvent> {
        if self.dropped > 0 {
            log::warn!(
                "OSC monitor batch was full ({} paths); {} message(s) left out",
                self.max_paths,
                self.dropped
            );
            self.dropped = 0;
        }
        std::mem::take(&mut self.events)
            .into_iter()
            .map(|(path, arguments)| OscEvent {
                path: path.0,
                arguments,
            })
            .collect()
    }

    /// Whether it is empty.
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
}

/// A running listener. Dropping it stops it, as the C++ destructors stopped
/// the OSC thread.
#[derive(Debug)]
pub struct ListenerHandle {
    local_addr: SocketAddr,
    task: JoinHandle<()>,
}

impl ListenerHandle {
    pub(crate) fn new(local_addr: SocketAddr, task: JoinHandle<()>) -> Self {
        Self { local_addr, task }
    }

    /// Where it listens (useful with port 0).
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Stops listening: dropping the listener ends its task.
    pub fn stop(self) {}
}

impl Drop for ListenerHandle {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// `OscThread::run`: the listener's loop, with the original's backstop. A
/// panic that escapes it ends OSC input (as an exception ended the C++
/// thread) and is logged with the original's line; the client carries on.
pub async fn osc_thread(body: impl std::future::Future<Output = ()>) {
    use futures_util::FutureExt;
    if let Err(payload) = std::panic::AssertUnwindSafe(body).catch_unwind().await {
        match panic_text(payload.as_ref()) {
            Some(what) => log::debug!("OSC thread stopped on an unhandled exception: {what}"),
            None => log::debug!("OSC thread stopped on an unknown exception"),
        }
    }
}

/// `e.what()`: the panic's message, when it has one.
fn panic_text(payload: &(dyn std::any::Any + Send)) -> Option<&str> {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
}

/// `UdpSocket` + `SetAllowReuse(true)` + `Bind(0.0.0.0:port)`.
fn bind_udp(port: u16) -> io::Result<tokio::net::UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    #[cfg(target_os = "macos")]
    socket.set_reuse_port(true)?;
    socket.bind(&SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port)).into())?;
    socket.set_nonblocking(true)?;
    tokio::net::UdpSocket::from_std(socket.into())
}

/// Receives one datagram the way oscpack's multiplexer does: at most
/// [`RECEIVE_BUFFER_SIZE`] bytes, empty datagrams and receive errors skipped.
async fn receive<'b>(
    socket: &tokio::net::UdpSocket,
    buffer: &'b mut [u8],
) -> Option<(&'b [u8], Ipv4Addr)> {
    match socket.recv_from(buffer).await {
        Ok((size, from)) if size > 0 => {
            let from = match from {
                SocketAddr::V4(v4) => *v4.ip(),
                SocketAddr::V6(v6) => v6.ip().to_ipv4_mapped().unwrap_or(Ipv4Addr::UNSPECIFIED),
            };
            Some((&buffer[..size], from))
        }
        // Windows reports an oversized datagram (WSAEMSGSIZE) and ICMP port
        // unreachable (WSAECONNRESET) as receive errors; oscpack skips them.
        _ => None,
    }
}

/// Starts the control listener on `port`. Must be called inside a tokio
/// runtime. A bind failure is logged, as the original logged it, and returned.
pub fn bind_control(port: u16, events: UnboundedSender<OscEvent>) -> io::Result<ListenerHandle> {
    let socket = bind_udp(port).inspect_err(|e| log::debug!("unable to bind udp socket: {e}"))?;
    let local_addr = socket.local_addr()?;
    log::debug!(
        "Listening for incoming OSC control messages over UDP on port {}",
        local_addr.port()
    );
    let listener = ControlListener::new(local_addr.port());
    let task = tokio::spawn(osc_thread(async move {
        let mut buffer = vec![0u8; RECEIVE_BUFFER_SIZE];
        loop {
            let Some((data, from)) = receive(&socket, &mut buffer).await else {
                continue;
            };
            for event in listener.process_packet(data, from) {
                if events.send(event).is_err() {
                    return;
                }
            }
        }
    }));
    Ok(ListenerHandle::new(local_addr, task))
}

/// Starts the monitor listener on `port`, handing over a batch every
/// `batch_interval` (at least [`MINIMUM_BATCH_INTERVAL`]). Must be called
/// inside a tokio runtime. `reports` hears what each datagram says is loaded
/// behind the layers, as it arrives, with the sender's address.
pub fn bind_monitor(
    port: u16,
    batch_interval: Duration,
    events: UnboundedSender<OscEvent>,
    reports: impl Fn(&str, &LoadedBehind) + Send + 'static,
) -> io::Result<ListenerHandle> {
    let socket = bind_udp(port).inspect_err(|e| log::debug!("unable to bind udp socket: {e}"))?;
    let local_addr = socket.local_addr()?;
    log::debug!(
        "Listening for incoming OSC monitor messages over UDP on port {}",
        local_addr.port()
    );
    // The interval is the OscRefreshRate setting, `toInt()` of free text, so 0
    // (or negative) is possible. Qt's singleShot(0) then flushes on every
    // event-loop pass; tokio's interval panics on zero, so 1 ms stands in.
    let batch_interval = batch_interval.max(MINIMUM_BATCH_INTERVAL);
    let task = tokio::spawn(osc_thread(async move {
        let mut listener = MonitorListener::new();
        let mut buffer = vec![0u8; RECEIVE_BUFFER_SIZE];
        // QTimer::singleShot re-armed after each batch.
        let mut timer =
            tokio::time::interval_at(tokio::time::Instant::now() + batch_interval, batch_interval);
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                received = receive(&socket, &mut buffer) => {
                    if let Some((data, from)) = received {
                        let behind = listener.process_packet(data, from);
                        if !behind.is_empty() {
                            reports(&address_as_string(from), &behind);
                        }
                    }
                }
                _ = timer.tick() => {
                    for event in listener.take_batch() {
                        if events.send(event).is_err() {
                            return;
                        }
                    }
                }
            }
        }
    }));
    Ok(ListenerHandle::new(local_addr, task))
}
