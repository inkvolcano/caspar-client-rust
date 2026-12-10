//! `GpiDevice`: the client's view of its one GPI box.
//!
//! Ported from `src/Gpi/GpiDevice.{h,cpp}`. It wraps a
//! [`SerialPortDevice`], uses every GPI port as a pulse input and every GPO
//! port as a pulse output, and reports what happens as [`GpiEvent`]s where
//! the original emits the `connectionStateChanged` and `gpiTriggered`
//! signals. The receiver from [`GpiDevice::new`] keeps working across
//! [`GpiDevice::reset`].

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::engine::DeviceEvent;
use crate::protocol::Voltage;
use crate::serial::{GpoHandleExpired, GpoTrigger, SerialOpener, SerialPortDevice, SystemSerial};

/// The signals of the original class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpiEvent {
    /// `connectionStateChanged(bool, GpiDevice*)`.
    ConnectionStateChanged(bool),
    /// `gpiTriggered(int, GpiDevice*)`: the GPI port that saw its edge.
    GpiTriggered(i32),
}

/// Why [`GpiDevice::trigger`] did nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerError {
    /// "GPO not setup for port" (`std::runtime_error` in the original).
    NotSetUp,
    /// The handle expired (`gpio::gpo_handle_expired`).
    Expired,
}

impl std::fmt::Display for TriggerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TriggerError::NotSetUp => f.write_str("GPO not setup for port"),
            TriggerError::Expired => f.write_str("GPO trigger is expired"),
        }
    }
}

impl std::error::Error for TriggerError {}

impl From<GpoHandleExpired> for TriggerError {
    fn from(_: GpoHandleExpired) -> Self {
        TriggerError::Expired
    }
}

/// `GpiDevice`. Must be used inside a tokio runtime.
pub struct GpiDevice {
    connected: Arc<AtomicBool>,
    gpo_triggers: BTreeMap<i32, GpoTrigger>,
    device: Option<SerialPortDevice>,
    forward: Option<JoinHandle<()>>,
    events: mpsc::UnboundedSender<GpiEvent>,
    opener: Arc<dyn SerialOpener>,
}

struct SharedOpener(Arc<dyn SerialOpener>);

impl SerialOpener for SharedOpener {
    fn open<'a>(&'a self, port: &'a str, baud_rate: u32) -> crate::serial::OpenFuture<'a> {
        self.0.open(port, baud_rate)
    }
}

impl GpiDevice {
    /// `GpiDevice(serialPort, baudRate)` on a system serial port.
    pub fn new(serial_port: &str, baud_rate: u32) -> (Self, mpsc::UnboundedReceiver<GpiEvent>) {
        Self::with_opener(serial_port, baud_rate, Arc::new(SystemSerial))
    }

    /// The same, opening the port with `opener` (every reset reuses it).
    pub fn with_opener(
        serial_port: &str,
        baud_rate: u32,
        opener: Arc<dyn SerialOpener>,
    ) -> (Self, mpsc::UnboundedReceiver<GpiEvent>) {
        let (events, rx) = mpsc::unbounded_channel();
        let mut device = GpiDevice {
            connected: Arc::new(AtomicBool::new(false)),
            gpo_triggers: BTreeMap::new(),
            device: None,
            forward: None,
            events,
            opener,
        };
        device.create(serial_port, baud_rate);
        (device, rx)
    }

    fn create(&mut self, serial_port: &str, baud_rate: u32) {
        let (device, mut device_events) = SerialPortDevice::with_opener(
            serial_port,
            baud_rate,
            SharedOpener(self.opener.clone()),
        );
        let connected = self.connected.clone();
        let events = self.events.clone();
        self.forward = Some(tokio::spawn(async move {
            while let Some(event) = device_events.recv().await {
                let event = match event {
                    // onConnected
                    DeviceEvent::Connection(state) => {
                        connected.store(state, Ordering::SeqCst);
                        GpiEvent::ConnectionStateChanged(state)
                    }
                    // onTrigger
                    DeviceEvent::GpiPulse { port } => GpiEvent::GpiTriggered(port),
                    DeviceEvent::GpiTally { .. } | DeviceEvent::UnsubscribedGpi { .. } => continue,
                };
                let _ = events.send(event);
            }
        }));
        self.device = Some(device);
    }

    fn device(&self) -> &SerialPortDevice {
        self.device.as_ref().expect("a device exists outside reset")
    }

    /// `reset`: report "disconnected", drop every GPO setup, close the old
    /// port and open the new one. GPI and GPO ports must be set up again,
    /// as `GpiManager::reinitialize` does.
    pub async fn reset(&mut self, serial_port: &str, baud_rate: u32) {
        if let Some(forward) = self.forward.take() {
            forward.abort();
        }
        let _ = self.events.send(GpiEvent::ConnectionStateChanged(false));
        self.connected.store(false, Ordering::SeqCst);
        self.gpo_triggers.clear();
        if let Some(device) = self.device.take() {
            device.shutdown().await;
        }
        // ~serial_port_device: "Cannot reopen otherwise".
        tokio::time::sleep(Duration::from_millis(100)).await;
        self.create(serial_port, baud_rate);
    }

    /// `isConnected`.
    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::SeqCst)
    }

    /// `trigger`: pulse a GPO port set up with
    /// [`GpiDevice::setup_gpo_port`].
    pub fn trigger(&self, gpo: i32) -> Result<(), TriggerError> {
        match self.gpo_triggers.get(&gpo) {
            Some(trigger) => Ok(trigger.fire()?),
            None => Err(TriggerError::NotSetUp),
        }
    }

    /// `getNumGpi`: `-1` unless connected and the box answers within 1 s.
    pub async fn num_gpi(&self) -> i32 {
        self.device().num_gpi_ports().await
    }

    /// `getNumGpo`: `-1` unless connected and the box answers within 1 s.
    pub async fn num_gpo(&self) -> i32 {
        self.device().num_gpo_ports().await
    }

    /// `setupGpoPort`: a rising-edge port idles low and pulses high.
    pub fn setup_gpo_port(&mut self, gpo: i32, pulse_length_millis: u64, rising_edge: bool) {
        self.gpo_triggers.remove(&gpo);
        let silent = if rising_edge {
            Voltage::Low
        } else {
            Voltage::High
        };
        let trigger = self
            .device()
            .setup_gpo_pulse(gpo, silent, pulse_length_millis);
        self.gpo_triggers.insert(gpo, trigger);
    }

    /// `setupGpiPort`: a rising-edge port fires when it goes high.
    pub fn setup_gpi_port(&self, gpi: i32, rising_edge: bool) {
        let silent = if rising_edge {
            Voltage::Low
        } else {
            Voltage::High
        };
        self.device().setup_gpi_pulse(gpi, silent);
    }
}

impl Drop for GpiDevice {
    fn drop(&mut self) {
        if let Some(forward) = self.forward.take() {
            forward.abort();
        }
    }
}
