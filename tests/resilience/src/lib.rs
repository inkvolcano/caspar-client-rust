//! A CasparCG server for the resilience tests that misbehaves on request.
//!
//! [`FakeServer`] listens on a local port and answers AMCP the way a real
//! server does, until a test tells it otherwise:
//!
//! * [`Behaviour::Answer`] - replies to what the client asks for on connect
//!   (`VERSION SERVER`, `INFO`, `CLS`, `TLS`, `DATA LIST`, `THUMBNAIL LIST`)
//!   and `202 <COMMAND> OK` to everything else;
//! * [`Behaviour::Silent`] - reads every command and answers none (a server
//!   that hangs above the socket: AMCP replies never come);
//! * [`Behaviour::Deaf`] - stops reading altogether, so the kernel buffers
//!   fill and the client's writes stop being taken (a half-open socket: the
//!   connection looks up, nothing moves);
//! * [`Behaviour::Hangup`] - accepts and closes straight away.
//!
//! Beside those: [`FakeServer::drop_connections`] closes every connection,
//! [`FakeServer::stop`] closes the port as well (the next attempt is
//! refused), and [`FakeServer::restart`] opens the same port again, which is
//! a server restart. Every line read is kept with the connection it came on
//! and when it arrived.

#![deny(missing_docs)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

/// How the server treats its connections, from now on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Behaviour {
    /// Reads and answers.
    Answer,
    /// Reads, never answers.
    Silent,
    /// Never reads.
    Deaf,
    /// Accepts and closes.
    Hangup,
}

/// One line the server read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Which connection, counted from 1 in the order they were accepted.
    pub connection: usize,
    /// When it was read.
    pub at: Instant,
    /// The line, without its `\r\n`.
    pub text: String,
}

/// A live connection: its task, and a way to write to it.
type Served = (JoinHandle<()>, mpsc::UnboundedSender<Vec<u8>>);

struct Shared {
    behaviour: watch::Sender<Behaviour>,
    lines: mpsc::UnboundedSender<Line>,
    accepted: AtomicUsize,
    /// Connections served (accepted, not hung up on, and ready for
    /// [`FakeServer::push`] and [`FakeServer::drop_connections`]).
    served: AtomicUsize,
    /// Live connections: their task and a way to write to them.
    connections: Mutex<Vec<Served>>,
}

/// See the crate documentation.
pub struct FakeServer {
    ip: std::net::IpAddr,
    port: u16,
    shared: Arc<Shared>,
    lines: mpsc::UnboundedReceiver<Line>,
    acceptor: Option<JoinHandle<()>>,
}

impl FakeServer {
    /// A server on a free local port. Must be called inside a tokio runtime.
    pub async fn start(behaviour: Behaviour) -> FakeServer {
        Self::start_on(std::net::Ipv4Addr::LOCALHOST.into(), behaviour)
            .await
            .expect("bind")
    }

    /// A server on a free port of `ip` (`::1` for the IPv6 tests). `Err`
    /// when this machine cannot listen there (no IPv6 on the loopback).
    pub async fn start_on(
        ip: std::net::IpAddr,
        behaviour: Behaviour,
    ) -> std::io::Result<FakeServer> {
        let listener = TcpListener::bind((ip, 0)).await?;
        let port = listener.local_addr()?.port();
        let (lines_tx, lines) = mpsc::unbounded_channel();
        let shared = Arc::new(Shared {
            behaviour: watch::channel(behaviour).0,
            lines: lines_tx,
            accepted: AtomicUsize::new(0),
            served: AtomicUsize::new(0),
            connections: Mutex::new(Vec::new()),
        });
        let acceptor = Some(tokio::spawn(accept(listener, shared.clone())));
        Ok(FakeServer {
            ip,
            port,
            shared,
            lines,
            acceptor,
        })
    }

    /// The port it listens on (and listens on again after a restart).
    pub fn port(&self) -> u16 {
        self.port
    }

    /// How many connections it has accepted, all told.
    pub fn accepted(&self) -> usize {
        self.shared.accepted.load(Ordering::SeqCst)
    }

    /// Wait until the `n`th connection is being served. The client can see
    /// itself connected a moment before the server has the connection in
    /// hand, so a test that pushes or drops right after connecting waits
    /// here first.
    pub async fn served(&self, n: usize, limit: Duration) {
        eventually("the server to serve the connection", limit, || {
            self.shared.served.load(Ordering::SeqCst) >= n
        })
        .await;
    }

    /// Change how it behaves, on the connections it has and the ones to come.
    pub fn set(&self, behaviour: Behaviour) {
        self.shared.behaviour.send_replace(behaviour);
    }

    /// Write `text` to every live connection, whatever the behaviour.
    pub fn push(&self, text: &str) {
        for (_, writer) in self.connections().iter() {
            let _ = writer.send(text.as_bytes().to_vec());
        }
    }

    /// Close every connection; the port stays open.
    pub fn drop_connections(&self) {
        for (task, _) in self.connections().drain(..) {
            task.abort();
        }
    }

    /// Close every connection and the port: the server is gone, and the
    /// next attempt is refused.
    pub fn stop(&mut self) {
        if let Some(acceptor) = self.acceptor.take() {
            acceptor.abort();
        }
        self.drop_connections();
    }

    /// Listen on the same port again.
    pub async fn restart(&mut self) {
        self.stop();
        // The aborted acceptor drops its listener when the task is next
        // polled; give it a moment, then bind until the port is free.
        let started = Instant::now();
        let listener = loop {
            match TcpListener::bind((self.ip, self.port)).await {
                Ok(listener) => break listener,
                Err(error) if started.elapsed() < Duration::from_secs(5) => {
                    let _ = error;
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                Err(error) => panic!("cannot listen on {} again: {error}", self.port),
            }
        };
        self.acceptor = Some(tokio::spawn(accept(listener, self.shared.clone())));
    }

    /// The next line read, waiting at most `limit`.
    pub async fn next_line(&mut self, limit: Duration) -> Option<Line> {
        tokio::time::timeout(limit, self.lines.recv())
            .await
            .ok()
            .flatten()
    }

    /// Wait for a line with this text, returning it; lines before it are
    /// skipped.
    pub async fn wait_for(&mut self, text: &str, limit: Duration) -> Option<Line> {
        let deadline = Instant::now() + limit;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = self.next_line(left).await?;
            if line.text == text {
                return Some(line);
            }
        }
    }

    /// Every line read so far and not yet taken.
    pub fn drain(&mut self) -> Vec<Line> {
        let mut out = Vec::new();
        while let Ok(line) = self.lines.try_recv() {
            out.push(line);
        }
        out
    }

    fn connections(&self) -> std::sync::MutexGuard<'_, Vec<Served>> {
        self.shared
            .connections
            .lock()
            .unwrap_or_else(|p| p.into_inner())
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn accept(listener: TcpListener, shared: Arc<Shared>) {
    loop {
        let Ok((socket, _)) = listener.accept().await else {
            continue;
        };
        let number = shared.accepted.fetch_add(1, Ordering::SeqCst) + 1;
        if *shared.behaviour.borrow() == Behaviour::Hangup {
            drop(socket);
            continue;
        }
        let (writer_tx, writer_rx) = mpsc::unbounded_channel();
        let task = tokio::spawn(serve(socket, number, shared.clone(), writer_rx));
        let mut connections = shared.connections.lock().unwrap_or_else(|p| p.into_inner());
        connections.retain(|(task, _)| !task.is_finished());
        connections.push((task, writer_tx));
        shared.served.fetch_add(1, Ordering::SeqCst);
    }
}

async fn serve(
    socket: TcpStream,
    number: usize,
    shared: Arc<Shared>,
    mut pushed: mpsc::UnboundedReceiver<Vec<u8>>,
) {
    let mut behaviour = shared.behaviour.subscribe();
    let (reader, mut writer) = socket.into_split();
    let mut reader = BufReader::new(reader);
    let mut line = String::new();
    loop {
        let now = *behaviour.borrow_and_update();
        if now == Behaviour::Hangup {
            return;
        }
        let reading = now != Behaviour::Deaf;
        tokio::select! {
            read = reader.read_line(&mut line), if reading => {
                match read {
                    Ok(0) | Err(_) => return,
                    Ok(_) => {}
                }
                let text = line.trim_end_matches(['\r', '\n']).to_string();
                line.clear();
                let _ = shared.lines.send(Line { connection: number, at: Instant::now(), text: text.clone() });
                if *behaviour.borrow() == Behaviour::Answer
                    && writer.write_all(answer(&text).as_bytes()).await.is_err()
                {
                    return;
                }
            }
            bytes = pushed.recv() => {
                let Some(bytes) = bytes else { return };
                if writer.write_all(&bytes).await.is_err() {
                    return;
                }
            }
            changed = behaviour.changed() => {
                if changed.is_err() {
                    return;
                }
            }
        }
    }
}

/// What a CasparCG 2.4 server says to `command`.
pub fn answer(command: &str) -> String {
    match command {
        "VERSION SERVER" => "201 VERSION OK\r\n2.4.0 Stable\r\n".into(),
        "INFO" => "200 INFO OK\r\n1 1080i5000 PLAYING\r\n\r\n".into(),
        "CLS" => "200 CLS OK\r\n\"AMB\"  MOVIE  6445960 20260101120000 268 1/25\r\n\r\n".into(),
        "TLS" => "200 TLS OK\r\n\r\n".into(),
        "DATA LIST" => "200 DATA LIST OK\r\n\r\n".into(),
        "THUMBNAIL LIST" => "200 THUMBNAIL LIST OK\r\n\r\n".into(),
        other => {
            let verb = other.split_whitespace().next().unwrap_or("");
            format!("202 {verb} OK\r\n")
        }
    }
}

/// What the client asks a server for each time it connects, in order
/// (`LibraryManager::connectionStateChanged`).
pub const GREETING: [&str; 6] = [
    "VERSION SERVER",
    "INFO",
    "CLS",
    "TLS",
    "DATA LIST",
    "THUMBNAIL LIST",
];

/// Wait until `check` holds, polling; panics with `what` after `limit`.
pub async fn eventually(what: &str, limit: Duration, mut check: impl FnMut() -> bool) {
    let deadline = Instant::now() + limit;
    while !check() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// A port whose handshakes never finish: packets to it vanish, as they do to
/// a server that is powered off or behind a firewall that drops. Made from
/// a listener with a backlog of one that is never accepted from, filled by
/// one connection of its own, so the kernel drops every further SYN (Linux;
/// other systems may refuse instead).
pub struct Blackhole {
    port: u16,
    _listener: std::net::TcpListener,
    _held: Vec<std::net::TcpStream>,
}

impl Blackhole {
    /// A black hole on a free port of 127.0.0.1.
    pub fn new() -> Blackhole {
        let socket = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = socket.local_addr().expect("bound").port();
        // Listen again with the smallest backlog; std's bind uses 128.
        let raw = socket2::Socket::from(socket);
        raw.listen(0).expect("listen");
        let listener: std::net::TcpListener = raw.into();
        let mut held = Vec::new();
        for _ in 0..2 {
            let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
            if let Ok(stream) =
                std::net::TcpStream::connect_timeout(&address, Duration::from_millis(300))
            {
                held.push(stream);
            }
        }
        Blackhole {
            port,
            _listener: listener,
            _held: held,
        }
    }

    /// Its port on 127.0.0.1.
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Default for Blackhole {
    fn default() -> Self {
        Self::new()
    }
}

/// A TCP relay in front of a server on 127.0.0.1: the network path. While
/// [`Relay::cut`], it passes nothing either way but closes nothing (a cable
/// out, a Wi-Fi gap: both ends still think they are connected); after
/// [`Relay::restore`] what was held goes through.
pub struct Relay {
    port: u16,
    open: watch::Sender<bool>,
    acceptor: JoinHandle<()>,
}

impl Relay {
    /// A relay on a free port of 127.0.0.1 to `server_port`.
    pub async fn start(server_port: u16) -> Relay {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let port = listener.local_addr().expect("bound").port();
        let open = watch::channel(true).0;
        let gate = open.clone();
        let acceptor = tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                let Ok(server) = TcpStream::connect(("127.0.0.1", server_port)).await else {
                    continue;
                };
                let (client_read, client_write) = client.into_split();
                let (server_read, server_write) = server.into_split();
                tokio::spawn(pass(client_read, server_write, gate.subscribe()));
                tokio::spawn(pass(server_read, client_write, gate.subscribe()));
            }
        });
        Relay {
            port,
            open,
            acceptor,
        }
    }

    /// Its port.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Stop passing bytes.
    pub fn cut(&self) {
        self.open.send_replace(false);
    }

    /// Pass bytes again, what was held first.
    pub fn restore(&self) {
        self.open.send_replace(true);
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.acceptor.abort();
    }
}

async fn pass(
    mut from: tokio::net::tcp::OwnedReadHalf,
    mut to: tokio::net::tcp::OwnedWriteHalf,
    mut open: watch::Receiver<bool>,
) {
    use tokio::io::AsyncReadExt;
    let mut buf = vec![0u8; 16 * 1024];
    loop {
        let n = match from.read(&mut buf).await {
            Ok(0) | Err(_) => {
                let _ = to.shutdown().await;
                return;
            }
            Ok(n) => n,
        };
        if open.wait_for(|on| *on).await.is_err() {
            return;
        }
        if to.write_all(&buf[..n]).await.is_err() {
            return;
        }
    }
}
