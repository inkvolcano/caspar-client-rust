//! What this crate uses of the crates beneath it.
//!
//! The models are the real ones, re-exported. The database, a server and the
//! GPI box are traits, so the managers can be tested without a file, a socket
//! or a serial port; each trait is implemented here for the real type.
//!
//! Three crates are not merged yet. The part of each that is used here is a
//! stand-in, and says which crate replaces it: the item type names and OSC
//! defaults (caspar-common, batch C), the OSC listeners (caspar-osc) and a
//! command (caspar-commands).

use std::any::Any;
use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::sync::{Arc, Mutex};

use crate::bus::Subscription;

// ---------------------------------------------------------------------------
// caspar-common (wave 1, item 3, not merged): Global.h
// ---------------------------------------------------------------------------

/// `Rundown::` item type names from `Common/Global.h`.
pub mod rundown {
    pub const BLENDMODE: &str = "BLENDMODE";
    pub const BRIGHTNESS: &str = "BRIGHTNESS";
    pub const CONTRAST: &str = "CONTRAST";
    pub const CLIP: &str = "CLIP";
    pub const CROP: &str = "CROP";
    pub const IMAGESCROLLER: &str = "IMAGESCROLLER";
    pub const DECKLINKINPUT: &str = "DECKLINKINPUT";
    pub const NDIINPUT: &str = "NDIINPUT";
    pub const PRINT: &str = "PRINT";
    pub const CLEAROUTPUT: &str = "CLEAROUTPUT";
    pub const FILL: &str = "FILL";
    pub const GPIOUTPUT: &str = "GPIOUTPUT";
    pub const HTTPGET: &str = "HTTPGET";
    pub const HTTPPOST: &str = "HTTPPOST";
    pub const FILERECORDER: &str = "FILERECORDER";
    pub const SEPARATOR: &str = "SEPARATOR";
    pub const GRID: &str = "GRID";
    pub const SOLIDCOLOR: &str = "SOLIDCOLOR";
    pub const KEYER: &str = "KEYER";
    pub const LEVELS: &str = "LEVELS";
    pub const OPACITY: &str = "OPACITY";
    pub const SATURATION: &str = "SATURATION";
    pub const VOLUME: &str = "VOLUME";
    pub const HTML: &str = "HTML";
    pub const COMMIT: &str = "COMMIT";
    pub const AUDIO: &str = "AUDIO";
    pub const STILL: &str = "STILL";
    pub const TEMPLATE: &str = "TEMPLATE";
    pub const MOVIE: &str = "MOVIE";
    pub const CUSTOMCOMMAND: &str = "CUSTOMCOMMAND";
    pub const PLAYOUTCOMMAND: &str = "PLAYOUTCOMMAND";
    pub const FADETOBLACK: &str = "FADETOBLACK";
    pub const CHROMAKEY: &str = "CHROMAKEY";
    pub const OSCOUTPUT: &str = "OSCOUTPUT";
    pub const PERSPECTIVE: &str = "PERSPECTIVE";
    pub const ROTATION: &str = "ROTATION";
    pub const RESET: &str = "RESET";
    pub const ANCHOR: &str = "ANCHOR";
    pub const ROUTECHANNEL: &str = "ROUTECHANNEL";
    pub const ROUTEVIDEOLAYER: &str = "ROUTEVIDEOLAYER";
    pub const AUTOPLAYGATEWAY: &str = "AUTOPLAYGATEWAY";
    pub const FOCUSGATEWAY: &str = "FOCUSGATEWAY";
    pub const COMMANDGATEWAY: &str = "COMMANDGATEWAY";
    pub const STOPAUTOLOOPS: &str = "STOPAUTOLOOPS";
    pub const SHELLCOMMAND: &str = "SHELLCOMMAND";
}

/// `Osc::` defaults from `Common/Global.h`.
pub mod osc_defaults {
    pub const DEFAULT_REFRESH_RATE: i32 = 200;
    pub const DEFAULT_MONITOR_PORT: i32 = 6250;
    pub const DEFAULT_CONTROL_PORT: i32 = 3250;
    pub const DEFAULT_WEBSOCKET_PORT: i32 = 4250;
}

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

    fn get_gpi_ports(&self) -> Vec<GpiPortModel>;
    fn get_gpo_ports(&self) -> Vec<GpoPortModel>;

    /// The original's `getDevice()`: every server.
    fn get_devices(&self) -> Vec<DeviceModel>;
    fn update_device_version(&self, model: &DeviceModel);
    fn update_device_channels(&self, model: &DeviceModel);
    fn update_device_channel_formats(&self, model: &DeviceModel);

    fn get_library_media_by_device_address(&self, address: &str) -> Vec<LibraryModel>;
    fn get_library_template_by_device_address(&self, address: &str) -> Vec<LibraryModel>;
    fn get_library_data_by_device_address(&self, address: &str) -> Vec<LibraryModel>;
    fn update_library_media(
        &self,
        address: &str,
        delete_models: &[LibraryModel],
        insert_models: &[LibraryModel],
    );
    fn update_library_media_details(&self, address: &str, models: &[LibraryModel]);
    fn update_library_template(
        &self,
        address: &str,
        delete_models: &[LibraryModel],
        insert_models: &[LibraryModel],
    );
    fn update_library_data(
        &self,
        address: &str,
        delete_models: &[LibraryModel],
        insert_models: &[LibraryModel],
    );

    fn get_thumbnail_by_device_address(&self, address: &str) -> Vec<ThumbnailModel>;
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
    fn address(&self) -> String;
    fn port(&self) -> i32;
    fn is_connected(&self) -> bool;

    fn connect_device(&self);
    fn disconnect_device(&self);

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

    /// The device's signals from now on.
    fn subscribe(&self) -> Subscription<DeviceEvent>;
}

/// A shared server connection: the original's `QSharedPointer<CasparDevice>`.
pub type SharedDevice = Arc<dyn CasparDevice>;

/// `new CasparDevice(address, port)`.
pub trait DeviceFactory: Send + Sync {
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
    fn setup_gpi_port(&mut self, gpi: i32, rising_edge: bool);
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
// caspar-osc (wave 1, item 4, not merged): the listeners and the sender
// ---------------------------------------------------------------------------

/// `OscMonitorListener`: what the servers report about themselves.
pub trait OscMonitorListener: Send + Sync {
    fn start(&self, port: i32, batch_interval: i32);
}

/// `OscControlListener`: remote triggering.
pub trait OscControlListener: Send + Sync {
    fn start(&self, port: i32, batch_interval: i32);
}

/// `OscWebSocketListener`: remote triggering over a WebSocket.
pub trait OscWebSocketListener: Send + Sync {
    fn start(&self, port: i32);
}

/// Builds what `OscDeviceManager` owns.
pub trait OscFactory {
    type Sender;
    type Monitor: OscMonitorListener;
    type Control: OscControlListener;

    fn sender(&self) -> Arc<Self::Sender>;
    fn monitor_listener(&self) -> Arc<Self::Monitor>;
    fn control_listener(&self) -> Arc<Self::Control>;
}

// ---------------------------------------------------------------------------
// caspar-commands (wave 1, item 8, not merged): AbstractCommand
// ---------------------------------------------------------------------------

/// An `AbstractCommand*` carried by an event: a shared reference to a rundown
/// item's command, of whatever type the commands crate gives it. Two are
/// equal when they are the same command, as two pointers are.
#[derive(Clone)]
pub struct CommandRef(pub Arc<dyn Any + Send + Sync>);

impl CommandRef {
    pub fn new<T: Any + Send + Sync>(command: T) -> Self {
        Self(Arc::new(command))
    }

    /// The command, if it is a `T`.
    pub fn downcast_ref<T: Any>(&self) -> Option<&T> {
        self.0.downcast_ref::<T>()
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
    pub fn new(model: LibraryModel) -> Self {
        Self(Arc::new(Mutex::new(model)))
    }

    /// A copy of the model as it is now.
    pub fn get(&self) -> LibraryModel {
        crate::qt::lock(&self.0).clone()
    }

    /// Change the model in place.
    pub fn update(&self, change: impl FnOnce(&mut LibraryModel)) {
        change(&mut crate::qt::lock(&self.0));
    }
}

impl PartialEq for LibraryModelRef {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
