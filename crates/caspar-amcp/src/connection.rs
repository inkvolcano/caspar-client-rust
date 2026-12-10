//! `AmcpDevice`'s socket: connecting, reconnecting, writing and reading.
//!
//! The original is a `QTcpSocket` on the GUI thread with a five-second
//! single-shot reconnect timer. Here it is a tokio task owned by a handle;
//! what it does is the same:
//!
//! * once asked to connect, it keeps trying every five seconds until it is
//!   told to disconnect, and tries again five seconds after a drop - one retry
//!   pending at most, however often connect is asked for;
//! * a message is written only while connected and while commands are not
//!   disabled, trimmed and ended with `\r\n`; the untrimmed message is then
//!   reported as written, which is what the as-run log listens to;
//! * a connection change is reported, and forgets any reply half read;
//! * a disconnect is reported even when there was no connection.
//!
//! Two differences, both in PORTING.md: each connection starts with fresh line
//! and decoder state (the original carried a half-read line across a
//! reconnect and glued it to the new server's first reply), and disconnect
//! cancels a pending reconnect (the original's timer could still reconnect
//! within five seconds of a Connect).

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;

use crate::notify::{interpret, DeviceEvent};
use crate::parser::{LineDecoder, ReplyParser};

/// How long the original waits between attempts.
pub const RECONNECT_INTERVAL: Duration = Duration::from_millis(5000);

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
        Self::spawn_with_interval(address, port, RECONNECT_INTERVAL)
    }

    /// [`AmcpConnection::spawn`] with another reconnect interval, for tests.
    pub fn spawn_with_interval(
        address: &str,
        port: u16,
        interval: Duration,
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
        tokio::spawn(run(shared.clone(), control_rx, event_tx, interval));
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
            .expect("not poisoned")
            .map(|a| a.ip().to_string())
            .unwrap_or_default()
    }
}

/// The original logs with qDebug; this logs with tracing.
fn log_received(shared: &Shared, first_line: &str) {
    tracing::debug!(
        "Received message from {}:{}: {}\\r\\n",
        shared.address,
        shared.port,
        first_line.trim()
    );
}

async fn run(
    shared: Arc<Shared>,
    mut control: mpsc::UnboundedReceiver<Control>,
    events: mpsc::UnboundedSender<ConnectionEvent>,
    interval: Duration,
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
                Some(Control::Write(_)) => {}
            }
            continue;
        }

        let target = format!("{}:{}", shared.address, shared.port);
        let attempt = TcpStream::connect(target);
        tokio::pin!(attempt);
        let stream = loop {
            tokio::select! {
                result = &mut attempt => break result.ok(),
                message = control.recv() => match message {
                    None => return,
                    Some(Control::Disconnect) => {
                        wanted = false;
                        report_down(&events);
                        continue 'outer;
                    }
                    Some(_) => {}
                },
            }
        };

        let Some(stream) = stream else {
            if !wait(&mut control, &events, interval, &mut wanted).await {
                return;
            }
            continue;
        };

        let _ = stream.set_nodelay(true);
        *shared.local_address.lock().expect("not poisoned") = stream.local_addr().ok();
        shared.connected.store(true, Ordering::SeqCst);
        let _ = events.send(ConnectionEvent::Device(
            DeviceEvent::ConnectionStateChanged { connected: true },
        ));

        let mut parser = ReplyParser::new();
        let mut decoder = LineDecoder::new();
        let (mut reader, mut writer) = stream.into_split();
        let mut buffer = vec![0u8; 64 * 1024];

        let dropped_by_server = loop {
            tokio::select! {
                read = reader.read(&mut buffer) => match read {
                    Ok(0) | Err(_) => break true,
                    Ok(n) => {
                        for line in decoder.push(&buffer[..n]) {
                            if let Some(reply) = parser.feed_line(&line) {
                                if let Some(first) = reply.lines.first() {
                                    log_received(&shared, first);
                                }
                                for event in interpret(&reply) {
                                    let _ = events.send(ConnectionEvent::Device(event));
                                }
                            }
                        }
                    }
                },
                message = control.recv() => match message {
                    None => return,
                    Some(Control::Connect) => {}
                    Some(Control::Disconnect) => {
                        let _ = writer.shutdown().await;
                        wanted = false;
                        break false;
                    }
                    Some(Control::Write(message)) => {
                        let wire = format!("{}\r\n", message.trim_matches(char::is_whitespace));
                        if writer.write_all(wire.as_bytes()).await.is_err() {
                            break true;
                        }
                        let _ = writer.flush().await;
                        tracing::debug!(
                            "Sent message to {}:{}: {}\\r\\n",
                            shared.address, shared.port, message.trim()
                        );
                        let _ = events.send(ConnectionEvent::MessageWritten(message));
                    }
                },
            }
        };

        shared.connected.store(false, Ordering::SeqCst);
        *shared.local_address.lock().expect("not poisoned") = None;
        let _ = events.send(ConnectionEvent::Device(
            DeviceEvent::ConnectionStateChanged { connected: false },
        ));

        if dropped_by_server && !wait(&mut control, &events, interval, &mut wanted).await {
            return;
        }
    }
}

/// Wait out the reconnect interval, still answering control messages. False
/// when the handle is gone.
fn report_down(events: &mpsc::UnboundedSender<ConnectionEvent>) {
    let _ = events.send(ConnectionEvent::Device(
        DeviceEvent::ConnectionStateChanged { connected: false },
    ));
}

async fn wait(
    control: &mut mpsc::UnboundedReceiver<Control>,
    events: &mpsc::UnboundedSender<ConnectionEvent>,
    interval: Duration,
    wanted: &mut bool,
) -> bool {
    let sleep = tokio::time::sleep(interval);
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
                Some(Control::Connect) | Some(Control::Write(_)) => {}
            },
        }
    }
}
