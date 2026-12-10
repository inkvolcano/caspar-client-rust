//! What this crate uses of the crates beneath it.
//!
//! The models are the real ones, re-exported. The database, a server, the
//! GPI box and the OSC listeners are traits, so the managers can be tested
//! without a file, a socket or a serial port; each trait is implemented for
//! the real type, here or in [`crate::amcp_device`] and [`crate::osc`].
//!
//! A rundown item's command travels on the bus as a [`CommandRef`], a shared
//! caspar-commands [`Command`].

use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::sync::{Arc, Mutex};

use crate::bus::Subscription;

// ---------------------------------------------------------------------------
// caspar-common: Global.h
// ---------------------------------------------------------------------------

/// `Osc::` defaults from `Common/Global.h`.
pub use caspar_common::global::osc as osc_defaults;
/// `Rundown::` item type names from `Common/Global.h`.
pub use caspar_common::global::rundown;

// ---------------------------------------------------------------------------
// caspar-db: Core/Models and DatabaseManager
// ---------------------------------------------------------------------------

pub use caspar_db::{
    DeviceModel, GpiPortModel, GpoPortModel, LibraryModel, PlayoutType, ThumbnailModel,
};

/// The `DatabaseManager` calls the managers make, as a trait so the managers
/// can be tested without a database file. [`caspar_db::Database`] is the real
/// one. Names and arguments are the original's, including the
/// `update_device_*` calls that take a whole `DeviceModel` of which only the
/// address and one other field are read.
pub trait Store: Send + Sync {
    /// The value of one setting; empty when there is no such setting.
    fn get_configuration_by_name(&self, name: &str) -> String;
    /// Every setting, read once.
    fn get_all_configurations(&self) -> BTreeMap<String, String>;

    /// The GPI ports.
    fn get_gpi_ports(&self) -> Vec<GpiPortModel>;
    /// The GPO ports.
    fn get_gpo_ports(&self) -> Vec<GpoPortModel>;

    /// The original's `getDevice()`: every server.
    fn get_devices(&self) -> Vec<DeviceModel>;
    /// `DatabaseManager::updateDeviceVersion`.
    fn update_device_version(&self, model: &DeviceModel);
    /// `DatabaseManager::updateDeviceChannels`.
    fn update_device_channels(&self, model: &DeviceModel);
    /// `DatabaseManager::updateDeviceChannelFormats`.
    fn update_device_channel_formats(&self, model: &DeviceModel);

    /// `DatabaseManager::getLibraryMediaByDeviceAddress`.
    fn get_library_media_by_device_address(&self, address: &str) -> Vec<LibraryModel>;
    /// `DatabaseManager::getLibraryTemplateByDeviceAddress`.
    fn get_library_template_by_device_address(&self, address: &str) -> Vec<LibraryModel>;
    /// `DatabaseManager::getLibraryDataByDeviceAddress`.
    fn get_library_data_by_device_address(&self, address: &str) -> Vec<LibraryModel>;
    /// `DatabaseManager::updateLibraryMedia`: deletes `delete_models` and inserts
    /// `insert_models` for the server at `address`.
    fn update_library_media(
        &self,
        address: &str,
        delete_models: &[LibraryModel],
        insert_models: &[LibraryModel],
    );
    /// `DatabaseManager::updateLibraryMediaDetails`.
    fn update_library_media_details(&self, address: &str, models: &[LibraryModel]);
    /// `DatabaseManager::updateLibraryTemplate`: deletes `delete_models` and
    /// inserts `insert_models` for the server at `address`.
    fn update_library_template(
        &self,
        address: &str,
        delete_models: &[LibraryModel],
        insert_models: &[LibraryModel],
    );
    /// `DatabaseManager::updateLibraryData`: deletes `delete_models` and inserts
    /// `insert_models` for the server at `address`.
    fn update_library_data(
        &self,
        address: &str,
        delete_models: &[LibraryModel],
        insert_models: &[LibraryModel],
    );

    /// `DatabaseManager::getThumbnailByDeviceAddress`.
    fn get_thumbnail_by_device_address(&self, address: &str) -> Vec<ThumbnailModel>;
    /// The same rows without their pictures (`data` empty): what the library
    /// compares a `THUMBNAIL LIST` with. A store that cannot leave the
    /// pictures out returns them all.
    fn get_thumbnail_keys_by_device_address(&self, address: &str) -> Vec<ThumbnailModel> {
        self.get_thumbnail_by_device_address(address)
    }
    /// `DatabaseManager::updateThumbnail`.
    fn update_thumbnail(&self, model: &ThumbnailModel);
}

impl Store for caspar_db::Database {
    fn get_configuration_by_name(&self, name: &str) -> String {
        caspar_db::Database::get_configuration_by_name(self, name).value
    }

    fn get_all_configurations(&self) -> BTreeMap<String, String> {
        // Into a map as the original reads them into a QMap: of two settings
        // with one name, the later wins.
        caspar_db::Database::get_all_configurations(self)
            .into_iter()
            .collect()
    }

    fn get_gpi_ports(&self) -> Vec<GpiPortModel> {
        caspar_db::Database::get_gpi_ports(self)
    }

    fn get_gpo_ports(&self) -> Vec<GpoPortModel> {
        caspar_db::Database::get_gpo_ports(self)
    }

    fn get_devices(&self) -> Vec<DeviceModel> {
        caspar_db::Database::get_devices(self)
    }

    fn update_device_version(&self, model: &DeviceModel) {
        caspar_db::Database::update_device_version(self, model);
    }

    fn update_device_channels(&self, model: &DeviceModel) {
        caspar_db::Database::update_device_channels(self, model);
    }

    fn update_device_channel_formats(&self, model: &DeviceModel) {
        caspar_db::Database::update_device_channel_formats(self, model);
    }

    fn get_library_media_by_device_address(&self, address: &str) -> Vec<LibraryModel> {
        caspar_db::Database::get_library_media_by_device_address(self, address)
    }

    fn get_library_template_by_device_address(&self, address: &str) -> Vec<LibraryModel> {
        caspar_db::Database::get_library_template_by_device_address(self, address)
    }

    fn get_library_data_by_device_address(&self, address: &str) -> Vec<LibraryModel> {
        caspar_db::Database::get_library_data_by_device_address(self, address)
    }

    fn update_library_media(
        &self,
        address: &str,
        delete_models: &[LibraryModel],
        insert_models: &[LibraryModel],
    ) {
        caspar_db::Database::update_library_media(self, address, delete_models, insert_models);
    }

    fn update_library_media_details(&self, address: &str, models: &[LibraryModel]) {
        caspar_db::Database::update_library_media_details(self, address, models);
    }

    fn update_library_template(
        &self,
        address: &str,
        delete_models: &[LibraryModel],
        insert_models: &[LibraryModel],
    ) {
        caspar_db::Database::update_library_template(self, address, delete_models, insert_models);
    }

    fn update_library_data(
        &self,
        address: &str,
        delete_models: &[LibraryModel],
        insert_models: &[LibraryModel],
    ) {
        caspar_db::Database::update_library_data(self, address, delete_models, insert_models);
    }

    fn get_thumbnail_by_device_address(&self, address: &str) -> Vec<ThumbnailModel> {
        caspar_db::Database::get_thumbnail_by_device_address(self, address)
    }

    fn get_thumbnail_keys_by_device_address(&self, address: &str) -> Vec<ThumbnailModel> {
        caspar_db::Database::get_thumbnail_keys_by_device_address(self, address)
    }

    fn update_thumbnail(&self, model: &ThumbnailModel) {
        caspar_db::Database::update_thumbnail(self, model);
    }
}

// ---------------------------------------------------------------------------
// caspar-amcp: CasparDevice and its models
// ---------------------------------------------------------------------------

pub use caspar_amcp::{CasparData, CasparMedia, CasparTemplate, CasparThumbnail, DeviceEvent};

/// `CasparDevice` as the managers use it: one server connection.
/// [`AmcpDevice`](crate::amcp_device::AmcpDevice) is the real one.
pub trait CasparDevice: Send + Sync {
    /// The address.
    fn address(&self) -> String;
    /// The port.
    fn port(&self) -> i32;
    /// Whether it is connected.
    fn is_connected(&self) -> bool;

    /// `AmcpDevice::localAddress()`: this machine's end of the connection,
    /// empty while not connected. The Live panel asks the server to stream
    /// to it.
    fn local_address(&self) -> String {
        String::new()
    }

    /// `CasparDevice::resolveIpAddress()`: the address OSC from this server
    /// arrives from. Empty when the name does not resolve.
    fn resolve_ip_address(&self) -> String {
        self.address()
    }

    /// [`resolve_ip_address`](Self::resolve_ip_address) without waiting:
    /// `None` while a lookup is still under way (it goes on in the
    /// background; ask again later). For the window's thread.
    fn try_resolve_ip_address(&self) -> Option<String> {
        Some(self.resolve_ip_address())
    }

    /// `CasparDevice::connectDevice`: opens the connection.
    fn connect_device(&self);
    /// `CasparDevice::disconnectDevice`: closes the connection.
    fn disconnect_device(&self);
    /// [`disconnect_device`](Self::disconnect_device) for good, on quit: the
    /// connection's task ends once it has closed.
    fn close_device(&self) {
        self.disconnect_device();
    }

    /// `VERSION SERVER`.
    fn refresh_server_version(&self);
    /// `INFO`.
    fn refresh_channels(&self);
    /// `CLS`.
    fn refresh_media(&self);
    /// `TLS`.
    fn refresh_template(&self);
    /// `DATA LIST`.
    fn refresh_data(&self);
    /// `THUMBNAIL LIST`.
    fn refresh_thumbnail(&self);
    /// `THUMBNAIL RETRIEVE "name"`.
    fn retrieve_thumbnail(&self, name: &str);

    /// `setDisableCommands`: while set, nothing is written to the server
    /// (Other > Disable Commands).
    fn set_disable_commands(&self, disable: bool);

    /// `AmcpDevice::writeMessage`: one command as text, which is where every
    /// `CasparDevice` method of the original ends. Dropped while the server
    /// is not connected. The rundown's playout layer (`caspar-onair`) sends
    /// what `caspar-playout` computed through this.
    fn write(&self, command: &str);

    /// The device's signals from now on.
    fn subscribe(&self) -> Subscription<DeviceEvent>;

    /// Every command as it is written to the server, from now on
    /// (`CasparDevice::messageWritten`, which the as-run log listens to).
    /// `None` for a device that does not report them.
    fn subscribe_written(&self) -> Option<Subscription<String>> {
        None
    }
}

/// A shared server connection: the original's `QSharedPointer<CasparDevice>`.
pub type SharedDevice = Arc<dyn CasparDevice>;

/// `new CasparDevice(address, port)`.
pub trait DeviceFactory: Send + Sync {
    /// A device for the server at `address`:`port`.
    fn create(&self, address: &str, port: i32) -> SharedDevice;
}

impl<F> DeviceFactory for F
where
    F: Fn(&str, i32) -> SharedDevice + Send + Sync,
{
    fn create(&self, address: &str, port: i32) -> SharedDevice {
        self(address, port)
    }
}

// ---------------------------------------------------------------------------
// caspar-gpi: GpiDevice
// ---------------------------------------------------------------------------

/// `GpiDevice` as `GpiManager` uses it. [`caspar_gpi::GpiDevice`] is the real
/// one.
pub trait GpiDevice: Send {
    /// Move to another serial port or baud rate. Every port setup is lost.
    fn reset(&mut self, serial_port: &str, baud_rate: u32) -> impl Future<Output = ()> + Send;
    /// `setupGpiPort`: watch GPI port `gpi` for the given edge.
    fn setup_gpi_port(&mut self, gpi: i32, rising_edge: bool);
    /// `setupGpoPort`: set GPO port `gpo` up to pulse for `pulse_length_millis`.
    fn setup_gpo_port(&mut self, gpo: i32, pulse_length_millis: u64, rising_edge: bool);
    /// `isConnected`: the box answered on the serial port.
    fn is_connected(&self) -> bool;
    /// `trigger`: pulse a GPO port set up with `setup_gpo_port`.
    fn trigger(&self, gpo: i32) -> Result<(), caspar_gpi::TriggerError>;
}

impl GpiDevice for caspar_gpi::GpiDevice {
    fn reset(&mut self, serial_port: &str, baud_rate: u32) -> impl Future<Output = ()> + Send {
        caspar_gpi::GpiDevice::reset(self, serial_port, baud_rate)
    }

    fn setup_gpi_port(&mut self, gpi: i32, rising_edge: bool) {
        caspar_gpi::GpiDevice::setup_gpi_port(self, gpi, rising_edge);
    }

    fn setup_gpo_port(&mut self, gpo: i32, pulse_length_millis: u64, rising_edge: bool) {
        caspar_gpi::GpiDevice::setup_gpo_port(self, gpo, pulse_length_millis, rising_edge);
    }

    fn is_connected(&self) -> bool {
        caspar_gpi::GpiDevice::is_connected(self)
    }

    fn trigger(&self, gpo: i32) -> Result<(), caspar_gpi::TriggerError> {
        caspar_gpi::GpiDevice::trigger(self, gpo)
    }
}

// ---------------------------------------------------------------------------
// caspar-osc: the listeners and the sender
// ---------------------------------------------------------------------------

pub use caspar_osc::{OscEvent, OscSender, OscSubscription, OscSubscriptionRegistry, OscValue};

/// `OscMonitorListener`: what the servers report about themselves.
/// [`UdpMonitorListener`](crate::osc::UdpMonitorListener) is the real one.
pub trait OscMonitorListener: Send + Sync {
    /// Starts listening on `port`, batching messages every `batch_interval` ms.
    fn start(&self, port: i32, batch_interval: i32);
}

/// `OscControlListener`: remote triggering.
/// [`UdpControlListener`](crate::osc::UdpControlListener) is the real one.
pub trait OscControlListener: Send + Sync {
    /// Starts listening on `port`, batching messages every `batch_interval` ms.
    fn start(&self, port: i32, batch_interval: i32);
}

/// `OscWebSocketListener`: remote triggering over a WebSocket.
/// [`WebSocketListener`](crate::osc::WebSocketListener) is the real one.
pub trait OscWebSocketListener: Send + Sync {
    /// Starts listening on `port`.
    fn start(&self, port: i32);
}

/// Builds what `OscDeviceManager` owns.
/// [`OscListeners`](crate::osc::OscListeners) builds the real ones.
pub trait OscFactory {
    /// The OSC sender.
    type Sender;
    /// The listener for what the servers report.
    type Monitor: OscMonitorListener;
    /// The listener for remote triggering.
    type Control: OscControlListener;

    /// The sender.
    fn sender(&self) -> Arc<Self::Sender>;
    /// The monitor listener.
    fn monitor_listener(&self) -> Arc<Self::Monitor>;
    /// The control listener.
    fn control_listener(&self) -> Arc<Self::Control>;
}

// ---------------------------------------------------------------------------
// caspar-commands: AbstractCommand
// ---------------------------------------------------------------------------

/// The command type a rundown item holds (`AbstractCommand`).
pub use caspar_commands::Command;

/// An `AbstractCommand*` carried by an event: a shared reference to a rundown
/// item's command. Whoever holds it sees what the others write through it, as
/// with the original's pointer, and two are equal when they are the same
/// command, as two pointers are.
#[derive(Clone)]
pub struct CommandRef(pub Arc<Mutex<Command>>);

impl CommandRef {
    /// A new shared command.
    pub fn new(command: Command) -> Self {
        Self(Arc::new(Mutex::new(command)))
    }

    /// A copy of the command as it is now.
    pub fn get(&self) -> Command {
        crate::sync::lock(&self.0).clone()
    }

    /// Change the command in place.
    pub fn update(&self, change: impl FnOnce(&mut Command)) {
        change(&mut crate::sync::lock(&self.0));
    }
}

impl PartialEq for CommandRef {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for CommandRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CommandRef({:p})", Arc::as_ptr(&self.0))
    }
}

/// A `LibraryModel*` carried by an event. The Inspector writes through it
/// (label, name, device, timecode), so it is shared and lockable rather than
/// a copy. Two are equal when they are the same model.
#[derive(Clone, Debug)]
pub struct LibraryModelRef(pub Arc<Mutex<LibraryModel>>);

impl LibraryModelRef {
    /// Creates a `LibraryModelRef` from the given parts.
    pub fn new(model: LibraryModel) -> Self {
        Self(Arc::new(Mutex::new(model)))
    }

    /// A copy of the model as it is now.
    pub fn get(&self) -> LibraryModel {
        crate::sync::lock(&self.0).clone()
    }

    /// Change the model in place.
    pub fn update(&self, change: impl FnOnce(&mut LibraryModel)) {
        change(&mut crate::sync::lock(&self.0));
    }
}

impl PartialEq for LibraryModelRef {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
