//! `Core/GpiManager`: owns the GPI/GPO device and sets its ports up from
//! Settings.

use std::sync::{Arc, Mutex};

use crate::interfaces::{GpiDevice, Store};
use crate::sync::lock;
use qtcompat::to_int_or_zero as to_int;

/// `new GpiDevice(serialPort, baudRate)`. With the real device,
/// `caspar_gpi::GpiDevice::new` also returns the queue its triggers arrive
/// on; the factory is where the caller keeps that.
pub type GpiDeviceFactory<D> = Box<dyn Fn(&str, u32) -> D + Send + Sync>;

/// The device, shared and locked: setting a port up or moving to another
/// serial port changes it, and a rundown item triggering an output must not
/// do so halfway through.
pub type SharedGpiDevice<D> = Arc<tokio::sync::Mutex<D>>;

/// `GpiManager`: owns the GPI/GPO device and sets its ports up from Settings.
pub struct GpiManager<D: GpiDevice> {
    database: Arc<dyn Store>,
    factory: GpiDeviceFactory<D>,
    device: Mutex<Option<SharedGpiDevice<D>>>,
}

impl<D: GpiDevice> GpiManager<D> {
    /// Creates a `GpiManager` from the given parts.
    pub fn new(
        database: Arc<dyn Store>,
        factory: impl Fn(&str, u32) -> D + Send + Sync + 'static,
    ) -> Self {
        Self {
            database,
            factory: Box::new(factory),
            device: Mutex::new(None),
        }
    }

    /// `(GpiSerialPort, GpiBaudRate)` as Settings holds them. A baud rate
    /// that is not a number is 0, as `toInt()` makes it; so is a negative one.
    fn serial_settings(&self) -> (String, u32) {
        let baud_rate = to_int(&self.database.get_configuration_by_name("GpiBaudRate"));
        (
            self.database.get_configuration_by_name("GpiSerialPort"),
            u32::try_from(baud_rate).unwrap_or(0),
        )
    }

    /// Open the device on the serial port Settings names and set its ports
    /// up.
    pub fn initialize(&self) {
        let (serial_port, baud_rate) = self.serial_settings();
        let mut device = (self.factory)(&serial_port, baud_rate);
        self.setup_ports(&mut device);

        *lock(&self.device) = Some(Arc::new(tokio::sync::Mutex::new(device)));
    }

    /// The original's `uninitialize()`, which does nothing.
    pub fn uninitialize(&self) {}

    /// Settings changed: move the device to the port it now names and set its
    /// ports up again.
    ///
    /// Before [`initialize`](Self::initialize) there is no device to move and
    /// the original would dereference null; here it is the same as
    /// initializing.
    pub async fn reinitialize(&self) {
        let Some(device) = self.gpi_device() else {
            self.initialize();
            return;
        };

        let (serial_port, baud_rate) = self.serial_settings();
        let mut device = device.lock().await;
        device.reset(&serial_port, baud_rate).await;

        self.setup_ports(&mut device);
    }

    fn setup_ports(&self, device: &mut D) {
        for gpi_port in self.database.get_gpi_ports() {
            device.setup_gpi_port(gpi_port.port, gpi_port.rising_edge);
        }

        for gpo_port in self.database.get_gpo_ports() {
            device.setup_gpo_port(
                gpo_port.port,
                u64::try_from(gpo_port.pulse_length_millis).unwrap_or(0),
                gpo_port.rising_edge,
            );
        }
    }

    /// The device; `None` before [`initialize`](Self::initialize).
    pub fn gpi_device(&self) -> Option<SharedGpiDevice<D>> {
        lock(&self.device).clone()
    }
}
