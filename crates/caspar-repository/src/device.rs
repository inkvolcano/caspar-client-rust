//! Port of `RrupDevice` and `RepositoryDevice`: a TCP client of the rundown
//! repository that keeps itself connected and reports story changes.
//!
//! Qt signals become [`RepositoryEvent`]s on a channel. The connection is
//! driven by one tokio task per device, which follows the original's rules:
//!
//! - `connect_device` starts an attempt only when the socket is idle, and
//!   arms a single five-second retry timer if none is pending; when the
//!   timer fires it calls `connect_device` again, so a device that never
//!   answers keeps being tried every five seconds.
//! - A failed attempt is silent (Qt reports no `disconnected` for a socket
//!   that never connected). Losing an established connection reports
//!   `ConnectionStateChanged { connected: false }` and arms the timer.
//! - `disconnect_device` closes the socket without the disconnected signal,
//!   reports `ConnectionStateChanged { connected: false }` itself, and
//!   cancels a pending retry, as caspar-amcp does (the original left the
//!   timer running; see DIFFERENCES.md).
//! - Messages are only written while connected; otherwise they are dropped.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::time::Instant;

use crate::model::RepositoryChange;
use crate::protocol::{self, Notification, RrupParser};
use crate::resolve;

/// Port the original connects to unless told otherwise.
pub const DEFAULT_PORT: u16 = 8250;
/// The original's reconnect interval.
pub const RECONNECT_INTERVAL: Duration = Duration::from_secs(5);

/// The device's signals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RepositoryEvent {
    /// `connectionStateChanged`. `connected` is what `isConnected()` returns
    /// when the signal is emitted.
    ConnectionStateChanged {
        /// Whether the repository is connected.
        connected: bool,
    },
    /// `repositoryChanged`.
    RepositoryChanged(RepositoryChange),
}

enum Command {
    Connect,
    Disconnect,
    Write(Vec<u8>),
}

/// Handle to one repository connection. Dropping it closes the connection,
/// like deleting the original object.
pub struct RepositoryDevice {
    address: String,
    port: u16,
    connected: Arc<AtomicBool>,
    commands: UnboundedSender<Command>,
}

impl RepositoryDevice {
    /// `RepositoryDevice(address, port)`. Must be called inside a tokio
    /// runtime. Events arrive on the returned receiver.
    pub fn new(address: &str, port: u16) -> (Self, UnboundedReceiver<RepositoryEvent>) {
        Self::with_reconnect_interval(address, port, RECONNECT_INTERVAL)
    }

    /// As `new`, with another retry interval (tests use a short one).
    pub fn with_reconnect_interval(
        address: &str,
        port: u16,
        interval: Duration,
    ) -> (Self, UnboundedReceiver<RepositoryEvent>) {
        let (commands, command_rx) = unbounded_channel();
        let (events, event_rx) = unbounded_channel();
        let connected = Arc::new(AtomicBool::new(false));
        let actor = Actor {
            address: address.to_string(),
            port,
            interval,
            connected: connected.clone(),
            events,
            stream: None,
            connecting: None,
            retry_at: None,
            parser: RrupParser::new(),
        };
        tokio::spawn(actor.run(command_rx));
        (
            Self {
                address: address.to_string(),
                port,
                connected,
                commands,
            },
            event_rx,
        )
    }

    /// `connectDevice`.
    pub fn connect_device(&self) {
        let _ = self.commands.send(Command::Connect);
    }

    /// `disconnectDevice`.
    pub fn disconnect_device(&self) {
        self.connected.store(false, Ordering::SeqCst);
        let _ = self.commands.send(Command::Disconnect);
    }

    /// `isConnected`.
    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::SeqCst)
    }

    /// The port.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The address.
    pub fn address(&self) -> &str {
        &self.address
    }

    /// `resolveIpAddress`. Blocks while a name is looked up.
    pub fn resolve_ip_address(&self) -> String {
        resolve::resolve_ip_address(&self.address)
    }

    /// `subscribe(rundown, profile)`: ask for updates to one rundown.
    pub fn subscribe(&self, rundown: &str, profile: &str) {
        self.write_message(&protocol::subscribe_message(rundown, profile));
    }

    /// `writeMessage`: sent as one trimmed line, if connected when the
    /// device task gets to it.
    pub fn write_message(&self, message: &str) {
        let _ = self
            .commands
            .send(Command::Write(protocol::encode_message(message)));
    }
}

type ConnectResult = std::io::Result<TcpStream>;

struct Actor {
    address: String,
    port: u16,
    interval: Duration,
    connected: Arc<AtomicBool>,
    events: UnboundedSender<RepositoryEvent>,
    stream: Option<TcpStream>,
    connecting: Option<tokio::task::JoinHandle<ConnectResult>>,
    retry_at: Option<Instant>,
    parser: RrupParser,
}

impl Actor {
    fn emit(&self, event: RepositoryEvent) {
        let _ = self.events.send(event);
    }

    fn set_connected(&mut self, connected: bool) {
        self.connected.store(connected, Ordering::SeqCst);
        self.emit(RepositoryEvent::ConnectionStateChanged { connected });
    }

    fn schedule_reconnect(&mut self) {
        if self.retry_at.is_none() {
            self.retry_at = Some(Instant::now() + self.interval);
        }
    }

    fn connect_device(&mut self) {
        if self.stream.is_some() {
            return;
        }
        if self.connecting.is_none() {
            let target = (self.address.clone(), self.port);
            self.connecting = Some(tokio::spawn(async move {
                connect_in_order(&target.0, target.1).await
            }));
        }
        self.schedule_reconnect();
    }

    async fn run(mut self, mut commands: UnboundedReceiver<Command>) {
        let mut buf = vec![0u8; 16 * 1024];
        loop {
            let step = {
                let retry = self.retry_at;
                let connecting = &mut self.connecting;
                let stream = &mut self.stream;
                tokio::select! {
                    command = commands.recv() => match command {
                        None => return,
                        Some(c) => Step::Command(c),
                    },
                    _ = async { tokio::time::sleep_until(retry.unwrap()).await }, if retry.is_some() => Step::Retry,
                    result = async { connecting.as_mut().unwrap().await }, if connecting.is_some() => {
                        Step::Connected(result.ok().and_then(|r| r.ok()))
                    }
                    read = async { stream.as_mut().unwrap().read(&mut buf).await }, if stream.is_some() => {
                        match read {
                            Ok(n) if n > 0 => Step::Read(n),
                            _ => Step::Lost,
                        }
                    }
                }
            };
            match step {
                Step::Command(Command::Connect) => self.connect_device(),
                Step::Command(Command::Disconnect) => {
                    if let Some(mut s) = self.stream.take() {
                        let _ = s.shutdown().await;
                    }
                    if let Some(c) = self.connecting.take() {
                        c.abort();
                    }
                    self.retry_at = None;
                    self.set_connected(false);
                }
                Step::Command(Command::Write(bytes)) => {
                    if let Some(s) = self.stream.as_mut() {
                        if s.write_all(&bytes).await.is_ok() {
                            let _ = s.flush().await;
                        }
                    }
                }
                Step::Retry => {
                    self.retry_at = None;
                    self.connect_device();
                }
                Step::Connected(result) => {
                    self.connecting = None;
                    if let Some(stream) = result {
                        // Nagle stays on, as on the original's QTcpSocket.
                        // a message cut off by the previous connection's loss
                        // must not run into the first one on this connection
                        self.parser.clear();
                        self.stream = Some(stream);
                        self.set_connected(true);
                    }
                }
                Step::Read(n) => {
                    for response in self.parser.feed(&buf[..n]) {
                        match protocol::notification(&response) {
                            Notification::Changed(change) => {
                                self.emit(RepositoryEvent::RepositoryChanged(change))
                            }
                            Notification::Ignored => {}
                            Notification::Malformed => {
                                log::warn!("RepositoryDevice: malformed message {response:?}")
                            }
                        }
                    }
                }
                Step::Lost => {
                    self.stream = None;
                    self.set_connected(false);
                    self.schedule_reconnect();
                }
            }
        }
    }
}

enum Step {
    Command(Command),
    Retry,
    Connected(Option<TcpStream>),
    Read(usize),
    Lost,
}

/// `QTcpSocket::connectToHost`: every address the name resolves to, in
/// order; one that has not answered after `QT_CONNECT_TIMEOUT` (30 s) is
/// given up for the next, the last waits for the system's own timeout.
async fn connect_in_order(host: &str, port: u16) -> std::io::Result<TcpStream> {
    const QT_CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
    let addresses: Vec<_> = tokio::net::lookup_host((host, port)).await?.collect();
    let mut last = std::io::Error::new(std::io::ErrorKind::NotFound, "host not found");
    let addresses = qtcompat::socket::connect_order(&addresses);
    for (i, address) in addresses.iter().enumerate() {
        let result = if i + 1 < addresses.len() {
            tokio::time::timeout(QT_CONNECT_TIMEOUT, TcpStream::connect(address))
                .await
                .unwrap_or_else(|_| Err(std::io::ErrorKind::TimedOut.into()))
        } else {
            TcpStream::connect(address).await
        };
        match result {
            Ok(stream) => return Ok(stream),
            Err(error) => last = error,
        }
    }
    Err(last)
}
