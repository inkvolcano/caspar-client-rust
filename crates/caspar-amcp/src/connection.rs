//! `AmcpDevice`'s socket: connecting, reconnecting, writing and reading.
//!
//! The original is a `QTcpSocket` on the GUI thread with a five-second
//! single-shot reconnect timer. Here it is a tokio task owned by a handle;
//! what it does is the same:
//!
//! * once asked to connect, it keeps trying every five seconds until it is
//!   told to disconnect - one retry pending at most, however often connect is
//!   asked for. After a drop it tries again when the original's one timer,
//!   started with the attempt that connected, runs out: five seconds after
//!   that attempt, or five seconds after the drop if that timer already has;
//! * a message is written only while connected and while commands are not
//!   disabled, trimmed and ended with `\r\n`; the untrimmed message is then
//!   reported as written, which is what the as-run log listens to;
//! * a connection change is reported, and forgets any reply half read;
//! * a disconnect is reported even when there was no connection.
//!
//! Differences, listed in `DIFFERENCES.md` beside this crate's
//! `Cargo.toml`: each connection starts with fresh line and decoder state (the
//! original carried a half-read line across a reconnect and glued it to the
//! new server's first reply); disconnect cancels a pending reconnect (the
//! original's timer could still reconnect within five seconds of a
//! Connect); one attempt is given up after [`CONNECT_TIMEOUT`]; TCP keepalive
//! notices a server that vanished ([`Keepalive`]); and Disconnect drops what
//! a server that stopped reading has not taken.
//!
//! Nothing here waits on the server: writes go into a buffer the task drains
//! while it goes on reading and answering control messages, as `QTcpSocket`
//! buffers, so a stalled server can hold up neither the caller nor a
//! Disconnect.

use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::notify::{interpret, DeviceEvent};
use crate::parser::{LineDecoder, ReplyParser};

/// How long a Disconnect waits for the socket to take what is still
/// buffered, and for the server to close its side, before it closes anyway.
/// A server that still reads takes a short command at once.
const FLUSH_ON_DISCONNECT: Duration = Duration::from_millis(100);

/// How long the original waits between attempts.
pub const RECONNECT_INTERVAL: Duration = Duration::from_millis(5000);

/// How long one attempt (name lookup and TCP handshake) may take before it is
/// given up and the next one started. The original has no limit: a server
/// whose packets vanish (powered off, unplugged, behind a firewall that
/// drops) held each attempt for the operating system's connect timeout, up
/// to two minutes, before the next five-second retry could start.
pub const CONNECT_TIMEOUT: Duration = RECONNECT_INTERVAL;

/// A name lookup: the addresses to try for `(host, port)`, in order.
pub type Lookup = Arc<
    dyn Fn(String, u16) -> Pin<Box<dyn Future<Output = io::Result<Vec<SocketAddr>>> + Send>>
        + Send
        + Sync,
>;

/// The system's resolver, off the calling thread (tokio's `lookup_host`).
///
/// A scoped IPv6 literal (`fe80::1%eth0`, `::1%lo`) is taken as Qt's
/// `connectToHost` takes it, as an address with its scope, without asking
/// the resolver: glibc's takes a scope only on link-local addresses.
pub fn system_lookup() -> Lookup {
    Arc::new(|host: String, port: u16| {
        Box::pin(async move {
            if let Some(address) = scoped_ipv6(&host, port) {
                return Ok(vec![address]);
            }
            // `[::1]`, as in a URL: QHostInfo finds the name invalid without
            // asking. So does glibc's resolver, but Windows' takes it.
            if host.starts_with('[') {
                return Err(io::Error::new(io::ErrorKind::NotFound, "invalid host name"));
            }
            Ok(tokio::net::lookup_host((host.as_str(), port))
                .await?
                .collect())
        })
    })
}

/// `host` as a scoped IPv6 address (`QHostAddress` with a scope id), if it
/// is one.
fn scoped_ipv6(host: &str, port: u16) -> Option<SocketAddr> {
    let address = qtcompat::ip::HostAddress::parse(host)?;
    match address.ip() {
        std::net::IpAddr::V6(ip) if !address.scope_id().is_empty() => {
            Some(SocketAddr::V6(std::net::SocketAddrV6::new(
                ip,
                port,
                0,
                qtcompat::net::scope_index(address.scope_id()),
            )))
        }
        _ => None,
    }
}

/// TCP keepalive on each connection, so a server that is gone without a word
/// (power cut, cable pulled, a switch that died) is noticed and reconnected
/// to. The original leaves keepalive off: a vanished server looked connected
/// until a write timed out, which takes the system about fifteen minutes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keepalive {
    /// Silence before the first probe.
    pub idle: Duration,
    /// Time between probes.
    pub interval: Duration,
    /// Probes unanswered before the connection is dropped (not on Windows,
    /// which always sends ten).
    pub probes: u32,
    /// How long written data may stay unacknowledged before the connection
    /// is dropped (Linux only; elsewhere keepalive alone).
    pub unacknowledged: Duration,
}

impl Default for Keepalive {
    fn default() -> Self {
        Keepalive {
            idle: Duration::from_secs(10),
            interval: Duration::from_secs(2),
            probes: 5,
            unacknowledged: Duration::from_secs(20),
        }
    }
}

/// How a connection connects and reconnects.
#[derive(Clone)]
pub struct ConnectOptions {
    /// Between attempt starts, and from the attempt that connected (or from
    /// the drop, if that is later) to the retry after a drop
    /// ([`RECONNECT_INTERVAL`]).
    pub interval: Duration,
    /// The longest the lookup, and each address it gave, may take
    /// ([`CONNECT_TIMEOUT`]).
    pub connect_timeout: Duration,
    /// Keepalive for each connection; `None` leaves it off, as the original.
    pub keepalive: Option<Keepalive>,
    /// How the address is turned into socket addresses ([`system_lookup`]).
    pub lookup: Lookup,
}

impl Default for ConnectOptions {
    fn default() -> Self {
        ConnectOptions {
            interval: RECONNECT_INTERVAL,
            connect_timeout: CONNECT_TIMEOUT,
            keepalive: Some(Keepalive::default()),
            lookup: system_lookup(),
        }
    }
}

impl ConnectOptions {
    /// The defaults with another reconnect interval (and attempt limit).
    pub fn with_interval(interval: Duration) -> Self {
        ConnectOptions {
            interval,
            connect_timeout: interval,
            ..Self::default()
        }
    }
}

impl std::fmt::Debug for ConnectOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectOptions")
            .field("interval", &self.interval)
            .field("connect_timeout", &self.connect_timeout)
            .field("keepalive", &self.keepalive)
            .finish_non_exhaustive()
    }
}

/// What a connection reports to its owner.
#[derive(Debug, Clone, PartialEq)]
pub enum ConnectionEvent {
    /// A reply, or a connection change, as a device event.
    Device(DeviceEvent),
    /// A command really was written to the server.
    MessageWritten(String),
}

enum Control {
    Connect,
    Disconnect,
    /// [`Control::Disconnect`], then the task ends: nothing will connect
    /// again (quit).
    Close,
    Write(String),
}

#[derive(Debug)]
struct Shared {
    address: String,
    port: u16,
    connected: AtomicBool,
    disable_commands: AtomicBool,
    local_address: Mutex<Option<SocketAddr>>,
}

/// A handle on one server connection. Cloning it shares the connection.
#[derive(Clone)]
pub struct AmcpConnection {
    control: mpsc::UnboundedSender<Control>,
    shared: Arc<Shared>,
}

impl AmcpConnection {
    /// Start the connection task, idle until [`AmcpConnection::connect`].
    /// Must be called inside a tokio runtime.
    pub fn spawn(address: &str, port: u16) -> (Self, mpsc::UnboundedReceiver<ConnectionEvent>) {
        Self::spawn_with(address, port, ConnectOptions::default())
    }

    /// [`AmcpConnection::spawn`] with another reconnect interval, for tests.
    pub fn spawn_with_interval(
        address: &str,
        port: u16,
        interval: Duration,
    ) -> (Self, mpsc::UnboundedReceiver<ConnectionEvent>) {
        Self::spawn_with(address, port, ConnectOptions::with_interval(interval))
    }

    /// [`AmcpConnection::spawn`] with every connect setting given.
    pub fn spawn_with(
        address: &str,
        port: u16,
        options: ConnectOptions,
    ) -> (Self, mpsc::UnboundedReceiver<ConnectionEvent>) {
        let (control_tx, control_rx) = mpsc::unbounded_channel();
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        let shared = Arc::new(Shared {
            address: address.to_string(),
            port,
            connected: AtomicBool::new(false),
            disable_commands: AtomicBool::new(false),
            local_address: Mutex::new(None),
        });
        tokio::spawn(run(shared.clone(), control_rx, event_tx, options));
        (
            AmcpConnection {
                control: control_tx,
                shared,
            },
            event_rx,
        )
    }

    /// `connectDevice`: connect, and keep reconnecting every
    /// [`RECONNECT_INTERVAL`] until [`AmcpConnection::disconnect`].
    pub fn connect(&self) {
        let _ = self.control.send(Control::Connect);
    }

    /// `disconnectDevice`: close the connection and cancel any reconnect.
    pub fn disconnect(&self) {
        let _ = self.control.send(Control::Disconnect);
    }

    /// [`disconnect`](Self::disconnect) for good, on quit: the connection
    /// writes what it holds and closes as a disconnect does, and then its
    /// task ends, though handles on it remain (the device manager keeps its
    /// devices, as the original's does). Later calls do nothing.
    pub fn close(&self) {
        let _ = self.control.send(Control::Close);
    }

    /// `writeMessage`. Dropped, as in the original, while not connected or
    /// while commands are disabled.
    pub fn write(&self, message: impl Into<String>) {
        // Decided when called, as the original decides it, so a write made
        // while commands are disabled stays unwritten even if they are
        // enabled again before the connection task gets to it.
        if !self.is_connected() || self.shared.disable_commands.load(Ordering::SeqCst) {
            return;
        }
        let _ = self.control.send(Control::Write(message.into()));
    }

    /// Write each of several messages in order (FILL and PERSPECTIVE send two).
    pub fn write_all<I: IntoIterator<Item = String>>(&self, messages: I) {
        for message in messages {
            self.write(message);
        }
    }

    /// `setDisableCommands`: while set, writes are dropped. The main window's
    /// Disable Commands toggle sets it on every server.
    pub fn set_disable_commands(&self, disable: bool) {
        self.shared
            .disable_commands
            .store(disable, Ordering::SeqCst);
    }

    /// `isConnected`.
    pub fn is_connected(&self) -> bool {
        self.shared.connected.load(Ordering::SeqCst)
    }

    /// The server's address as configured.
    pub fn address(&self) -> &str {
        &self.shared.address
    }

    /// The server's AMCP port.
    pub fn port(&self) -> u16 {
        self.shared.port
    }

    /// This machine's address on the connection: the one the server can reach
    /// the client on. Empty while not connected.
    pub fn local_address(&self) -> String {
        if !self.is_connected() {
            return String::new();
        }
        self.shared
            .local_address
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .map(|a| a.ip().to_string())
            .unwrap_or_default()
    }
}

/// One attempt: look the address up and try each answer in turn, the whole
/// list twice ([`qtcompat::socket::connect_order`]), as
/// `QTcpSocket::connectToHost` does, so a refused server sees two SYNs per
/// attempt from both clients (oracle/wire). The lookup, and each address, may take
/// up to `options.connect_timeout`: an address whose packets vanish is given
/// up and the next one tried, as Qt gives one up after `QT_CONNECT_TIMEOUT`
/// (30 s) and moves on. A host name with a dead first address (an AAAA record
/// for a server that only answers on IPv4, a second NIC that is unplugged)
/// is still reached.
async fn attempt(shared: &Shared, options: &ConnectOptions) -> Option<TcpStream> {
    let limit = options.connect_timeout;
    let addresses =
        tokio::time::timeout(limit, (options.lookup)(shared.address.clone(), shared.port))
            .await
            .ok()?
            .ok()?;
    for address in qtcompat::socket::connect_order(&addresses) {
        if let Ok(Ok(stream)) = tokio::time::timeout(limit, TcpStream::connect(address)).await {
            return Some(stream);
        }
    }
    None
}

fn set_keepalive(stream: &TcpStream, keepalive: &Keepalive) {
    let socket = socket2::SockRef::from(stream);
    #[allow(unused_mut)]
    let mut params = socket2::TcpKeepalive::new()
        .with_time(keepalive.idle)
        .with_interval(keepalive.interval);
    #[cfg(not(windows))]
    {
        params = params.with_retries(keepalive.probes);
    }
    if let Err(error) = socket.set_tcp_keepalive(&params) {
        tracing::debug!("Could not turn on TCP keepalive: {error}");
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if let Err(error) = socket.set_tcp_user_timeout(Some(keepalive.unacknowledged)) {
        tracing::debug!("Could not set the TCP user timeout: {error}");
    }
}

/// What woke the connected loop.
enum Woke {
    Read(io::Result<usize>),
    Wrote(io::Result<usize>),
    Control(Option<Control>),
}

async fn run(
    shared: Arc<Shared>,
    mut control: mpsc::UnboundedReceiver<Control>,
    events: mpsc::UnboundedSender<ConnectionEvent>,
    options: ConnectOptions,
) {
    let mut wanted = false;

    'outer: loop {
        // Idle or between attempts: only control messages matter. Writes are
        // dropped, as they are by the original while disconnected.
        if !wanted {
            match control.recv().await {
                None => return,
                Some(Control::Connect) => wanted = true,
                // The original reports a disconnect whether or not it was
                // connected, so a panel asking to disconnect always hears back.
                Some(Control::Disconnect) => report_down(&events),
                Some(Control::Close) => {
                    report_down(&events);
                    return;
                }
                Some(Control::Write(_)) => {}
            }
            continue;
        }

        // The original's timer is started when an attempt starts, so the
        // next attempt is due one interval after this one began, however
        // long this one takes to fail.
        let started = Instant::now();
        let attempt = attempt(&shared, &options);
        tokio::pin!(attempt);
        let stream = loop {
            tokio::select! {
                result = &mut attempt => break result,
                message = control.recv() => match message {
                    None => return,
                    Some(Control::Disconnect) => {
                        wanted = false;
                        report_down(&events);
                        continue 'outer;
                    }
                    Some(Control::Close) => {
                        report_down(&events);
                        return;
                    }
                    Some(_) => {}
                },
            }
        };

        let Some(stream) = stream else {
            if !wait_until(
                &mut control,
                &events,
                started + options.interval,
                &mut wanted,
            )
            .await
            {
                return;
            }
            continue;
        };

        // Nagle stays on, as on the original's QTcpSocket (no LowDelayOption),
        // nick's call (item 413): a command written while an earlier one is
        // unanswered waits for the server's ACK, as in the C++ client.
        if let Some(keepalive) = &options.keepalive {
            set_keepalive(&stream, keepalive);
        }
        *shared
            .local_address
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = stream.local_addr().ok();
        shared.connected.store(true, Ordering::SeqCst);
        let _ = events.send(ConnectionEvent::Device(
            DeviceEvent::ConnectionStateChanged { connected: true },
        ));

        let mut parser = ReplyParser::new();
        let mut decoder = LineDecoder::new();
        let (mut reader, mut writer) = stream.into_split();
        let mut buffer = vec![0u8; 64 * 1024];
        // What is written but not yet taken by the socket. QTcpSocket keeps
        // such a buffer too: a write never waits for the server, so a server
        // that stops reading cannot stall replies, Disconnect, or the caller.
        let mut outgoing: Vec<u8> = Vec::new();
        let mut sent = 0usize;
        let mut closing = false;

        let dropped_by_server = loop {
            let pending = sent < outgoing.len();
            let woke = tokio::select! {
                read = reader.read(&mut buffer) => Woke::Read(read),
                wrote = writer.write(&outgoing[sent..]), if pending => Woke::Wrote(wrote),
                message = control.recv() => Woke::Control(message),
            };
            match woke {
                Woke::Read(Ok(0) | Err(_)) => break true,
                Woke::Read(Ok(n)) => {
                    for line in decoder.push(&buffer[..n]) {
                        if let Some(reply) = parser.feed_line(&line) {
                            // The log line is written by whoever handles
                            // the replies in order (DeviceEvent::Received).
                            if let Some(first) = reply.lines.first() {
                                let _ = events.send(ConnectionEvent::Device(
                                    DeviceEvent::Received(first.trim().to_string()),
                                ));
                            }
                            for event in interpret(&reply) {
                                let _ = events.send(ConnectionEvent::Device(event));
                            }
                        }
                    }
                }
                Woke::Wrote(Ok(0) | Err(_)) => break true,
                Woke::Wrote(Ok(n)) => {
                    sent += n;
                    if sent == outgoing.len() {
                        outgoing.clear();
                        sent = 0;
                    }
                }
                Woke::Control(None) => return,
                Woke::Control(Some(Control::Connect)) => {}
                Woke::Control(Some(message @ (Control::Disconnect | Control::Close))) => {
                    closing = matches!(message, Control::Close);
                    // `disconnectFromHost` writes what is still buffered
                    // before it closes, so a write made just before the
                    // Disconnect (the Live panel's REMOVE on quit) reaches
                    // the server. The select above may take the Disconnect
                    // before the write, so the buffer is flushed here, for
                    // at most FLUSH_ON_DISCONNECT. What a server that stopped
                    // reading has not taken by then is dropped: it would
                    // otherwise hold the close forever (the original's
                    // socket then sat in its closing state and never
                    // connected again).
                    let deadline = Instant::now() + FLUSH_ON_DISCONNECT;
                    if sent < outgoing.len() {
                        let _ =
                            tokio::time::timeout_at(deadline, writer.write_all(&outgoing[sent..]))
                                .await;
                    }
                    let _ = writer.shutdown().await;
                    // Then read until the server closes its side too. A
                    // socket closed with replies still unread is reset, and
                    // a reset makes the server's end drop what it has not
                    // read yet, the last write included. QTcpSocket reads
                    // whatever arrives, so the original's close was a clean
                    // one.
                    let _ = tokio::time::timeout_at(deadline, async {
                        while let Ok(n) = reader.read(&mut buffer).await {
                            if n == 0 {
                                break;
                            }
                        }
                    })
                    .await;
                    wanted = false;
                    break false;
                }
                Woke::Control(Some(Control::Write(message))) => {
                    let wire = format!("{}\r\n", message.trim_matches(char::is_whitespace));
                    outgoing.extend_from_slice(wire.as_bytes());
                    tracing::debug!(
                        "Sent message to {}:{}: {}\\r\\n",
                        shared.address,
                        shared.port,
                        message.trim()
                    );
                    let _ = events.send(ConnectionEvent::MessageWritten(message));
                }
            }
        };

        shared.connected.store(false, Ordering::SeqCst);
        *shared
            .local_address
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        let _ = events.send(ConnectionEvent::Device(
            DeviceEvent::ConnectionStateChanged { connected: false },
        ));
        if closing {
            return;
        }

        // The original's one reconnect timer was started with the attempt
        // that made this connection and is not restarted while it runs
        // (`AmcpDevice::scheduleReconnect`): a server that drops the client
        // within an interval of that attempt is tried again when the
        // interval is up, not an interval after the drop.
        if dropped_by_server
            && !wait_until(
                &mut control,
                &events,
                next_try_after_drop(started, Instant::now(), options.interval),
                &mut wanted,
            )
            .await
        {
            return;
        }
    }
}

/// When to try again after the server dropped a connection made by the
/// attempt that began at `started`: when the original's reconnect timer,
/// started with that attempt, runs out, or one interval after the drop if it
/// already has (it fired while connected, did nothing and was not restarted).
fn next_try_after_drop(started: Instant, dropped: Instant, interval: Duration) -> Instant {
    let pending = started + interval;
    if pending > dropped {
        pending
    } else {
        dropped + interval
    }
}

fn report_down(events: &mpsc::UnboundedSender<ConnectionEvent>) {
    let _ = events.send(ConnectionEvent::Device(
        DeviceEvent::ConnectionStateChanged { connected: false },
    ));
}

/// Wait for the next attempt, still answering control messages. False when
/// the handle is gone.
async fn wait_until(
    control: &mut mpsc::UnboundedReceiver<Control>,
    events: &mpsc::UnboundedSender<ConnectionEvent>,
    deadline: Instant,
    wanted: &mut bool,
) -> bool {
    let sleep = tokio::time::sleep_until(deadline);
    tokio::pin!(sleep);
    loop {
        tokio::select! {
            _ = &mut sleep => return true,
            message = control.recv() => match message {
                None => return false,
                Some(Control::Disconnect) => {
                    *wanted = false;
                    report_down(events);
                    return true;
                }
                // The caller ends the task, as it does when the handle is gone.
                Some(Control::Close) => {
                    report_down(events);
                    return false;
                }
                Some(Control::Connect) | Some(Control::Write(_)) => {}
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_ipv6_literals_skip_the_resolver() {
        let scope = |host: &str| match scoped_ipv6(host, 5250) {
            Some(SocketAddr::V6(v6)) => Some((v6.ip().to_string(), v6.port(), v6.scope_id())),
            _ => None,
        };
        assert_eq!(scope("fe80::1%7"), Some(("fe80::1".into(), 5250, 7)));
        #[cfg(target_os = "linux")]
        assert!(matches!(scope("::1%lo"), Some((ip, 5250, index)) if ip == "::1" && index != 0));
        // Without a scope the system resolver answers, as before.
        assert_eq!(scope("::1"), None);
        assert_eq!(scope("127.0.0.1"), None);
        assert_eq!(scope("localhost"), None);
        assert_eq!(scope("[::1]"), None);
    }

    #[test]
    fn with_interval_also_bounds_each_attempt() {
        let options = ConnectOptions::with_interval(Duration::from_millis(250));
        assert_eq!(options.interval, Duration::from_millis(250));
        assert_eq!(options.connect_timeout, Duration::from_millis(250));
        assert_eq!(options.keepalive, Some(Keepalive::default()));
    }

    #[tokio::test]
    async fn set_keepalive_turns_keepalive_on_with_the_given_times() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let socket = socket2::SockRef::from(&stream);
        assert!(!socket.keepalive().unwrap());

        let keepalive = Keepalive {
            idle: Duration::from_secs(13),
            interval: Duration::from_secs(3),
            probes: 4,
            unacknowledged: Duration::from_secs(21),
        };
        set_keepalive(&stream, &keepalive);
        assert!(socket.keepalive().unwrap());
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            assert_eq!(socket.tcp_keepalive_time().unwrap(), keepalive.idle);
            assert_eq!(socket.tcp_keepalive_interval().unwrap(), keepalive.interval);
            assert_eq!(socket.tcp_keepalive_retries().unwrap(), keepalive.probes);
        }
        #[cfg(target_os = "linux")]
        assert_eq!(
            socket.tcp_user_timeout().unwrap(),
            Some(keepalive.unacknowledged)
        );
    }
}
