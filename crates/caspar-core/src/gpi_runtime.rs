//! The GPI box as the rest of the client sees it: `GpiManager`'s device, the
//! `gpiTriggered` and `connectionStateChanged` signals, and the GPI bindings
//! every `RundownTreeWidget` keeps.
//!
//! In the original, everything that touched the box called into it directly
//! on the GUI thread. Here the device lives in a worker task that takes
//! [`GpiCommand`]s one at a time, so setting a port up, moving to another
//! serial port and pulsing an output happen in the order they were asked for,
//! and nothing on the UI thread waits for the serial port. The UI side is
//! [`GpiRuntime`]: it hands out [`GpiHandle`]s and turns the device's events
//! into [`GpiUpdate`]s once per frame ([`GpiRuntime::pump`]).

use std::collections::BTreeMap;
// std and tokio, or loom's under `--cfg caspar_loom` (tests/loom.rs).
use crate::sync::shim::{mpsc, Arc as FlagArc, AtomicBool, Ordering};
use std::sync::Arc;

use caspar_gpi::SerialOpener;

use crate::gpi_manager::GpiManager;
use crate::interfaces::{GpiDevice, GpiPortModel, PlayoutType, Store};

pub use caspar_gpi::GpiEvent;

/// What the worker does to the device, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpiCommand {
    /// `GpiManager::initialize` (`Main.cpp`, at startup).
    Initialize,
    /// `GpiManager::reinitialize` (Settings: serial port or baud rate).
    Reinitialize,
    /// `getGpiDevice()->setupGpiPort`.
    SetupGpiPort {
        /// GPI port.
        gpi: i32,
        /// Whether it fires on the rising edge (otherwise the falling edge).
        rising_edge: bool,
    },
    /// `getGpiDevice()->setupGpoPort`.
    SetupGpoPort {
        /// GPO port.
        gpo: i32,
        /// Pulse length, in milliseconds.
        pulse_length_millis: i32,
        /// Whether the trigger fires on the rising edge (otherwise the falling edge).
        rising_edge: bool,
    },
    /// `getGpiDevice()->trigger` (a GPI Output item fired).
    Trigger {
        /// GPO port.
        gpo: i32,
    },
}

/// A cheap, cloneable way to ask the worker for something. It also answers
/// `isConnected()`, which the rundown items ask when they draw.
#[derive(Clone)]
pub struct GpiHandle {
    commands: mpsc::UnboundedSender<GpiCommand>,
    connected: FlagArc<AtomicBool>,
}

impl GpiHandle {
    /// Queue a command. After the worker has stopped this does nothing, as
    /// the original's calls on a device past `uninitialize` would not have
    /// reached a box either.
    pub fn send(&self, command: GpiCommand) {
        let _ = self.commands.send(command);
    }

    /// `getGpiDevice()->trigger(gpo)`.
    pub fn trigger(&self, gpo: i32) {
        self.send(GpiCommand::Trigger { gpo });
    }

    /// `getGpiDevice()->isConnected()`, as of the last connection event the
    /// device sent.
    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::SeqCst)
    }
}

/// The settings dialog's GPI tab (`SettingsDialog::updateGpi`, `updateGpo`,
/// `updateGpiDevice`) reaches the box through these.
impl GpiHandle {
    /// `getGpiDevice()->setupGpiPort`.
    pub fn setup_gpi_port(&self, gpi: i32, rising_edge: bool) {
        self.send(GpiCommand::SetupGpiPort { gpi, rising_edge });
    }

    /// `getGpiDevice()->setupGpoPort`.
    pub fn setup_gpo_port(&self, gpo: i32, pulse_length_millis: i32, rising_edge: bool) {
        self.send(GpiCommand::SetupGpoPort {
            gpo,
            pulse_length_millis,
            rising_edge,
        });
    }

    /// `GpiManager::reinitialize`: reopen on the serial port and baud rate
    /// Settings now hold, and set every port up again.
    pub fn reinitialize(&self) {
        self.send(GpiCommand::Reinitialize);
    }
}

/// Run the commands against `manager`'s device until every [`GpiHandle`] is
/// dropped. Must run inside a tokio runtime (the real device spawns tasks).
pub async fn run_worker<D: GpiDevice + 'static>(
    manager: Arc<GpiManager<D>>,
    mut commands: mpsc::UnboundedReceiver<GpiCommand>,
) {
    while let Some(command) = commands.recv().await {
        match command {
            GpiCommand::Initialize => manager.initialize(),
            GpiCommand::Reinitialize => manager.reinitialize().await,
            GpiCommand::SetupGpiPort { gpi, rising_edge } => {
                if let Some(device) = manager.gpi_device() {
                    device.lock().await.setup_gpi_port(gpi, rising_edge);
                }
            }
            GpiCommand::SetupGpoPort {
                gpo,
                pulse_length_millis,
                rising_edge,
            } => {
                if let Some(device) = manager.gpi_device() {
                    device.lock().await.setup_gpo_port(
                        gpo,
                        u64::try_from(pulse_length_millis).unwrap_or(0),
                        rising_edge,
                    );
                }
            }
            GpiCommand::Trigger { gpo } => {
                if let Some(device) = manager.gpi_device() {
                    // The original lets "GPO not setup for port" escape from
                    // a Qt slot; here it is logged.
                    if let Err(error) = device.lock().await.trigger(gpo) {
                        tracing::error!("GPI output {gpo}: {error}");
                    }
                }
            }
        }
    }
}

/// `QMap<int, Playout::PlayoutType> gpiBindings` of `RundownTreeWidget`: which
/// action a pulse on each GPI port runs. Every rundown tab holds the same
/// map, so the shell keeps one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GpiBindings(BTreeMap<i32, PlayoutType>);

impl GpiBindings {
    /// The constructor's `foreach (port, getGpiPorts()) gpiBindingChanged(...)`.
    pub fn from_ports(ports: &[GpiPortModel]) -> Self {
        let mut bindings = Self::default();
        for port in ports {
            bindings.set(port.port, port.action);
        }
        bindings
    }

    /// `gpiBindingChanged`.
    pub fn set(&mut self, port: i32, action: PlayoutType) {
        self.0.insert(port, action);
    }

    /// `gpiBindings[gpiPort]`. A port with no row has no action; the
    /// original's `operator[]` would insert a zero `PlayoutType`, which no
    /// item acts on.
    pub fn get(&self, port: i32) -> Option<PlayoutType> {
        self.0.get(&port).copied()
    }
}

/// What happened at the box since the last [`GpiRuntime::pump`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpiUpdate {
    /// `connectionStateChanged`: every item showing a GPI icon redraws it
    /// (`checkGpiConnection`), and GPI Output items show or hide their
    /// "disconnected" label.
    ConnectionStateChanged(bool),
    /// `gpiTriggered` through `RundownTreeWidget::gpiPortTriggered`: every
    /// open rundown is to run
    /// `executeCommand(playout, Action::ActionType::GpiPulse, nullptr, true)`
    /// on its current item. Items without "Allow GPI" ignore it.
    Pulse {
        /// GPI port that pulsed.
        port: i32,
        /// Playout action to run.
        playout: PlayoutType,
    },
}

/// The UI thread's side of the GPI box.
pub struct GpiRuntime {
    handle: GpiHandle,
    events: mpsc::UnboundedReceiver<GpiEvent>,
    bindings: GpiBindings,
}

impl GpiRuntime {
    /// Wire a runtime up: `commands` goes to [`run_worker`], `events` is
    /// what the device reports. Initial bindings come from the database's
    /// GpiPort rows.
    pub fn new(
        commands: mpsc::UnboundedSender<GpiCommand>,
        events: mpsc::UnboundedReceiver<GpiEvent>,
        bindings: GpiBindings,
    ) -> Self {
        Self {
            handle: GpiHandle {
                commands,
                connected: FlagArc::new(AtomicBool::new(false)),
            },
            events,
            bindings,
        }
    }

    /// Start the real box on `runtime`: open the serial port Settings names
    /// (`GpiManager::initialize`, as `Main.cpp` does before the main window
    /// is shown) and set every port up.
    pub fn start_real(
        runtime: &tokio::runtime::Handle,
        database: Arc<caspar_db::Database>,
    ) -> Self {
        Self::start(runtime, database, Arc::new(caspar_gpi::SystemSerial))
    }

    /// [`start_real`](Self::start_real) with any database and any way of
    /// opening the serial port (an in-memory box under test).
    pub fn start(
        runtime: &tokio::runtime::Handle,
        database: Arc<dyn Store>,
        opener: Arc<dyn SerialOpener>,
    ) -> Self {
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        let bindings = GpiBindings::from_ports(&database.get_gpi_ports());
        let manager = Arc::new(GpiManager::new(
            database,
            move |serial_port: &str, baud_rate: u32| {
                let (device, mut events) =
                    caspar_gpi::GpiDevice::with_opener(serial_port, baud_rate, opener.clone());
                let forward = event_tx.clone();
                tokio::spawn(async move {
                    while let Some(event) = events.recv().await {
                        if forward.send(event).is_err() {
                            break;
                        }
                        // Read by GpiRuntime::pump, once a frame.
                        crate::wake::wake();
                    }
                });
                device
            },
        ));
        let (command_tx, command_rx) = mpsc::unbounded_channel();
        runtime.spawn(run_worker(manager, command_rx));
        let runtime = Self::new(command_tx, event_rx, bindings);
        runtime.handle.send(GpiCommand::Initialize);
        runtime
    }

    /// A handle for the settings dialog and the GPI Output items.
    pub fn handle(&self) -> GpiHandle {
        self.handle.clone()
    }

    /// Whether it is connected.
    pub fn is_connected(&self) -> bool {
        self.handle.is_connected()
    }

    /// The bindings.
    pub fn bindings(&self) -> &GpiBindings {
        &self.bindings
    }

    /// `RundownWidget::gpiBindingChanged`, from the settings dialog's
    /// `gpiBindingChanged(int, Playout::PlayoutType)`.
    pub fn binding_changed(&mut self, port: i32, action: PlayoutType) {
        self.bindings.set(port, action);
    }

    /// Everything the box reported since the last call, in order. Call it
    /// once per frame.
    pub fn pump(&mut self) -> Vec<GpiUpdate> {
        let mut updates = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            match event {
                GpiEvent::ConnectionStateChanged(state) => {
                    self.handle.connected.store(state, Ordering::SeqCst);
                    updates.push(GpiUpdate::ConnectionStateChanged(state));
                }
                GpiEvent::GpiTriggered(port) => {
                    if let Some(playout) = self.bindings.get(port) {
                        updates.push(GpiUpdate::Pulse { port, playout });
                    }
                }
            }
        }
        updates
    }
}
