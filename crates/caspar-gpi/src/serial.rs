//! `gpio::serial_port_device`: the engine driven over a real serial port.
//!
//! Ported from the IO half of `src/Gpi/gpio-client.cpp`. The original runs a
//! boost::asio `io_context` on its own thread; here one tokio task owns the
//! [`Engine`] and does what it asks, with a reader and a writer task on the
//! open port. Commands from the handles reach it over a channel, as the
//! original's `boost::asio::post` calls do.

use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use crate::engine::{Action, CountKind, DeviceEvent, Engine, GpoId};
use crate::protocol::{Frame, Voltage, FRAME_LEN};

/// An open serial port, or anything that behaves like one.
pub trait SerialIo: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> SerialIo for T {}

/// The future [`SerialOpener::open`] returns.
pub type OpenFuture<'a> = Pin<Box<dyn Future<Output = io::Result<Box<dyn SerialIo>>> + Send + 'a>>;

/// Opens the serial port each time the device (re)connects.
pub trait SerialOpener: Send + Sync + 'static {
    /// Opens `port` (`COM3`, `/dev/ttyUSB0`) at `baud_rate`, 8N1, no flow control.
    fn open<'a>(&'a self, port: &'a str, baud_rate: u32) -> OpenFuture<'a>;
}

/// The system's serial ports, 8N1 with no flow control, as the original
/// sets them up after opening.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemSerial;

impl SerialOpener for SystemSerial {
    fn open<'a>(&'a self, port: &'a str, baud_rate: u32) -> OpenFuture<'a> {
        Box::pin(async move {
            use tokio_serial::{DataBits, FlowControl, Parity, SerialPortBuilderExt, StopBits};
            let stream = tokio_serial::new(port, baud_rate)
                .data_bits(DataBits::Eight)
                .flow_control(FlowControl::None)
                .parity(Parity::None)
                .stop_bits(StopBits::One)
                .open_native_async()
                .map_err(io::Error::from)?;
            Ok(Box::new(stream) as Box<dyn SerialIo>)
        })
    }
}

/// `gpo_handle_expired`: the GPO port was set up again, or the device is
/// gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpoHandleExpired;

impl std::fmt::Display for GpoHandleExpired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GPO handle is expired")
    }
}

impl std::error::Error for GpoHandleExpired {}

enum Command {
    GpiPulse(i32, Voltage),
    GpiTally(i32, Voltage),
    StopGpi(i32),
    GpoPulse {
        id: GpoId,
        port: i32,
        silent_state: Voltage,
        duration: Duration,
        writer: Arc<()>,
        handle: Weak<()>,
    },
    GpoSwitch {
        id: GpoId,
        port: i32,
        off_state: Voltage,
        writer: Arc<()>,
        handle: Weak<()>,
    },
    // The writer token rides along like the strong pointer the original's
    // posted closure captures.
    Fire(GpoId, #[allow(dead_code)] Arc<()>),
    SwitchSet(GpoId, bool, #[allow(dead_code)] Arc<()>),
    Count(CountKind, oneshot::Sender<i32>),
}

/// `gpo_trigger`: fires a pulse on the GPO port it was set up for.
#[derive(Debug)]
pub struct GpoTrigger {
    id: GpoId,
    writer: Weak<()>,
    _alive: Arc<()>,
    commands: mpsc::UnboundedSender<Command>,
}

impl GpoTrigger {
    /// Fire off the GPO now. Pulses fired while one is running follow it.
    pub fn fire(&self) -> Result<(), GpoHandleExpired> {
        let writer = self.writer.upgrade().ok_or(GpoHandleExpired)?;
        self.commands
            .send(Command::Fire(self.id, writer))
            .map_err(|_| GpoHandleExpired)
    }
}

/// `gpo_switch`: holds a GPO port on or off.
#[derive(Debug)]
pub struct GpoSwitch {
    id: GpoId,
    writer: Weak<()>,
    _alive: Arc<()>,
    state: AtomicBool,
    commands: mpsc::UnboundedSender<Command>,
}

impl GpoSwitch {
    /// Turn the tally on (`true`) or off.
    pub fn set(&self, state: bool) -> Result<(), GpoHandleExpired> {
        let writer = self.writer.upgrade().ok_or(GpoHandleExpired)?;
        self.state.store(state, Ordering::SeqCst);
        self.commands
            .send(Command::SwitchSet(self.id, state, writer))
            .map_err(|_| GpoHandleExpired)
    }

    /// The current state.
    pub fn get(&self) -> Result<bool, GpoHandleExpired> {
        self.writer.upgrade().ok_or(GpoHandleExpired)?;
        Ok(self.state.load(Ordering::SeqCst))
    }

    /// Flip the state.
    pub fn toggle(&self) -> Result<(), GpoHandleExpired> {
        self.set(!self.get()?)
    }
}

/// A serial-port GPIO box (Arduino, IoCore or similar). See the crate docs
/// for the protocol.
///
/// Must be created inside a tokio runtime. Dropping it stops the device and
/// closes the port shortly after; [`SerialPortDevice::shutdown`] waits for
/// that.
#[derive(Debug)]
pub struct SerialPortDevice {
    commands: mpsc::UnboundedSender<Command>,
    next_id: AtomicU64,
    stop: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<()>>,
}

impl SerialPortDevice {
    /// `serial_port_device::create` on a system serial port. Connection
    /// changes and GPI reports arrive on the returned receiver.
    pub fn create(
        serial_port: &str,
        baud_rate: u32,
    ) -> (Self, mpsc::UnboundedReceiver<DeviceEvent>) {
        Self::with_opener(serial_port, baud_rate, SystemSerial)
    }

    /// The same, opening the port with `opener`.
    pub fn with_opener(
        serial_port: &str,
        baud_rate: u32,
        opener: impl SerialOpener,
    ) -> (Self, mpsc::UnboundedReceiver<DeviceEvent>) {
        let (commands, command_rx) = mpsc::unbounded_channel();
        let (events, event_rx) = mpsc::unbounded_channel();
        let (stop, stop_rx) = oneshot::channel();
        let driver = Driver {
            engine: Engine::new(),
            opener: Box::new(opener),
            port: serial_port.to_string(),
            baud_rate,
            events,
            conn: None,
            generation: 0,
            waiters: HashMap::new(),
        };
        let task = tokio::spawn(driver.run(command_rx, stop_rx));
        (
            SerialPortDevice {
                commands,
                next_id: AtomicU64::new(1),
                stop: Some(stop),
                task: Some(task),
            },
            event_rx,
        )
    }

    fn send(&self, command: Command) {
        // Only fails once the driver has stopped, when there is nothing left
        // to set up.
        let _ = self.commands.send(command);
    }

    /// `get_num_gpi_ports`: `-1` unless a box is connected and answers
    /// within a second.
    pub async fn num_gpi_ports(&self) -> i32 {
        self.count(CountKind::Gpi).await
    }

    /// `get_num_gpo_ports`: `-1` unless a box is connected and answers
    /// within a second.
    pub async fn num_gpo_ports(&self) -> i32 {
        self.count(CountKind::Gpo).await
    }

    async fn count(&self, kind: CountKind) -> i32 {
        let (tx, rx) = oneshot::channel();
        self.send(Command::Count(kind, tx));
        match tokio::time::timeout(Duration::from_millis(1000), rx).await {
            Ok(Ok(n)) => n,
            _ => -1,
        }
    }

    /// Report pulses on a GPI port as [`DeviceEvent::GpiPulse`]. A silent
    /// level of [`Voltage::Low`] fires on the rising edge.
    pub fn setup_gpi_pulse(&self, gpi_port: i32, silent_state: Voltage) {
        self.send(Command::GpiPulse(gpi_port, silent_state));
    }

    /// Report levels on a GPI port as [`DeviceEvent::GpiTally`].
    pub fn setup_gpi_tally(&self, gpi_port: i32, off_state: Voltage) {
        self.send(Command::GpiTally(gpi_port, off_state));
    }

    /// Stop listening on a GPI port. No-op if not listening.
    pub fn stop_gpi(&self, gpi_port: i32) {
        self.send(Command::StopGpi(gpi_port));
    }

    /// Use a GPO port for pulses of `duration_milliseconds`, replacing any
    /// earlier use; the port is driven to `silent_state` at once.
    pub fn setup_gpo_pulse(
        &self,
        gpo_port: i32,
        silent_state: Voltage,
        duration_milliseconds: u64,
    ) -> GpoTrigger {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let writer = Arc::new(());
        let alive = Arc::new(());
        let trigger = GpoTrigger {
            id,
            writer: Arc::downgrade(&writer),
            _alive: alive.clone(),
            commands: self.commands.clone(),
        };
        self.send(Command::GpoPulse {
            id,
            port: gpo_port,
            silent_state,
            duration: Duration::from_millis(duration_milliseconds),
            writer,
            handle: Arc::downgrade(&alive),
        });
        trigger
    }

    /// Use a GPO port as a tally output, replacing any earlier use; the port
    /// is switched off at once.
    pub fn setup_gpo_tally(&self, gpo_port: i32, off_state: Voltage) -> GpoSwitch {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let writer = Arc::new(());
        let alive = Arc::new(());
        let switch = GpoSwitch {
            id,
            writer: Arc::downgrade(&writer),
            _alive: alive.clone(),
            state: AtomicBool::new(false),
            commands: self.commands.clone(),
        };
        self.send(Command::GpoSwitch {
            id,
            port: gpo_port,
            off_state,
            writer,
            handle: Arc::downgrade(&alive),
        });
        switch
    }

    /// Stop the device, close the port and wait until it is closed.
    pub async fn shutdown(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
    }
}

impl Drop for SerialPortDevice {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

enum Io {
    Frame(Frame),
    ReadError,
    WriteDone,
    WriteError,
}

struct Conn {
    reader: JoinHandle<()>,
    writer: JoinHandle<()>,
    writes: mpsc::UnboundedSender<Frame>,
}

impl Conn {
    fn spawn(
        port: Box<dyn SerialIo>,
        generation: u64,
        io: mpsc::UnboundedSender<(u64, Io)>,
    ) -> Self {
        let (mut rd, mut wr) = tokio::io::split(port);
        let read_io = io.clone();
        let reader = tokio::spawn(async move {
            loop {
                let mut buf = [0u8; FRAME_LEN];
                let event = match rd.read_exact(&mut buf).await {
                    Ok(_) => Io::Frame(buf),
                    Err(_) => Io::ReadError,
                };
                let failed = matches!(event, Io::ReadError);
                if read_io.send((generation, event)).is_err() || failed {
                    break;
                }
            }
        });
        let (writes, mut write_rx) = mpsc::unbounded_channel::<Frame>();
        let writer = tokio::spawn(async move {
            while let Some(frame) = write_rx.recv().await {
                let result = async {
                    wr.write_all(&frame).await?;
                    wr.flush().await
                }
                .await;
                let event = match result {
                    Ok(()) => Io::WriteDone,
                    Err(_) => Io::WriteError,
                };
                let failed = matches!(event, Io::WriteError);
                if io.send((generation, event)).is_err() || failed {
                    break;
                }
            }
        });
        Conn {
            reader,
            writer,
            writes,
        }
    }

    async fn close(self) {
        self.reader.abort();
        self.writer.abort();
        let _ = self.reader.await;
        let _ = self.writer.await;
    }
}

struct Driver {
    engine: Engine,
    opener: Box<dyn SerialOpener>,
    port: String,
    baud_rate: u32,
    events: mpsc::UnboundedSender<DeviceEvent>,
    conn: Option<Conn>,
    generation: u64,
    waiters: HashMap<CountKind, Vec<oneshot::Sender<i32>>>,
}

fn now() -> std::time::Instant {
    Instant::now().into_std()
}

impl Driver {
    async fn run(
        mut self,
        mut commands: mpsc::UnboundedReceiver<Command>,
        mut stop: oneshot::Receiver<()>,
    ) {
        let (io_tx, mut io_rx) = mpsc::unbounded_channel::<(u64, Io)>();
        self.engine.start();
        loop {
            self.perform(&io_tx).await;
            let deadline = self.engine.next_deadline();
            // Commands before port events: a command was sent before any
            // frame that arrives with it, as the original's posts are queued
            // before the read completion that follows them.
            tokio::select! {
                biased;
                _ = &mut stop => break,
                command = commands.recv() => match command {
                    Some(command) => self.apply(command),
                    None => break,
                },
                Some((generation, io)) = io_rx.recv() => {
                    if generation == self.generation && self.conn.is_some() {
                        match io {
                            Io::Frame(frame) => self.engine.frame_received(frame),
                            Io::WriteDone => self.engine.write_done(now()),
                            Io::ReadError | Io::WriteError => self.engine.io_error(now()),
                        }
                    }
                }
                _ = sleep_until(deadline), if deadline.is_some() => {
                    self.engine.handle_timeout(now());
                }
            }
        }
        if let Some(conn) = self.conn.take() {
            conn.close().await;
        }
    }

    async fn perform(&mut self, io: &mpsc::UnboundedSender<(u64, Io)>) {
        while let Some(action) = self.engine.poll_action() {
            match action {
                Action::Open => match self.opener.open(&self.port, self.baud_rate).await {
                    Ok(port) => {
                        self.generation += 1;
                        self.conn = Some(Conn::spawn(port, self.generation, io.clone()));
                        self.engine.opened(now());
                    }
                    Err(_) => self.engine.open_failed(now()),
                },
                Action::Close => {
                    if let Some(conn) = self.conn.take() {
                        conn.close().await;
                    }
                }
                Action::Write(frame) => {
                    if let Some(conn) = &self.conn {
                        let _ = conn.writes.send(frame);
                    }
                }
                Action::Event(event) => {
                    let _ = self.events.send(event);
                }
                Action::CountKnown(kind, n) => {
                    for waiter in self.waiters.remove(&kind).unwrap_or_default() {
                        let _ = waiter.send(n);
                    }
                }
            }
        }
    }

    fn apply(&mut self, command: Command) {
        match command {
            Command::GpiPulse(port, silent) => self.engine.setup_gpi_pulse(port, silent),
            Command::GpiTally(port, off) => self.engine.setup_gpi_tally(port, off),
            Command::StopGpi(port) => self.engine.stop_gpi(port),
            Command::GpoPulse {
                id,
                port,
                silent_state,
                duration,
                writer,
                handle,
            } => self
                .engine
                .setup_gpo_pulse(id, port, silent_state, duration, writer, handle),
            Command::GpoSwitch {
                id,
                port,
                off_state,
                writer,
                handle,
            } => self
                .engine
                .setup_gpo_switch(id, port, off_state, writer, handle),
            Command::Fire(id, _) => self.engine.fire(id),
            Command::SwitchSet(id, state, _) => self.engine.switch_set(id, state),
            Command::Count(kind, reply) => match self.engine.request_count(kind) {
                Some(n) => {
                    let _ = reply.send(n);
                }
                None => self.waiters.entry(kind).or_default().push(reply),
            },
        }
    }
}

async fn sleep_until(deadline: Option<std::time::Instant>) {
    if let Some(deadline) = deadline {
        tokio::time::sleep_until(Instant::from_std(deadline)).await;
    }
}
