//! Stand-ins for the database and for a server, shared by the test files.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use caspar_core::bus::{Bus, Subscription};
use caspar_core::device_manager::DeviceManager;
use caspar_core::event_manager::EventManager;
use caspar_core::interfaces::{
    CasparDevice, DeviceEvent, DeviceModel, GpiPortModel, GpoPortModel, LibraryModel, SharedDevice,
    Store, ThumbnailModel,
};
use caspar_core::library_manager::Services;

/// A database that answers from memory and writes down what it is told.
#[derive(Default)]
pub struct FakeDatabase {
    pub configuration: Mutex<BTreeMap<String, String>>,
    pub devices: Mutex<Vec<DeviceModel>>,
    pub gpi_ports: Mutex<Vec<GpiPortModel>>,
    pub gpo_ports: Mutex<Vec<GpoPortModel>>,
    pub media: Mutex<Vec<LibraryModel>>,
    pub templates: Mutex<Vec<LibraryModel>>,
    pub data: Mutex<Vec<LibraryModel>>,
    pub thumbnails: Mutex<Vec<ThumbnailModel>>,
    /// Every write, in order, as one line each.
    pub writes: Mutex<Vec<String>>,
    /// How often the thumbnails were read with their pictures.
    pub picture_reads: std::sync::atomic::AtomicUsize,
}

impl FakeDatabase {
    pub fn set(&self, name: &str, value: &str) {
        self.configuration
            .lock()
            .unwrap()
            .insert(name.to_string(), value.to_string());
    }

    pub fn set_devices(&self, devices: Vec<DeviceModel>) {
        *self.devices.lock().unwrap() = devices;
    }

    pub fn take_writes(&self) -> Vec<String> {
        std::mem::take(&mut self.writes.lock().unwrap())
    }

    fn wrote(&self, line: String) {
        self.writes.lock().unwrap().push(line);
    }
}

fn names(models: &[LibraryModel]) -> String {
    models
        .iter()
        .map(|model| model.name.as_str())
        .collect::<Vec<_>>()
        .join(",")
}

impl Store for FakeDatabase {
    fn get_configuration_by_name(&self, name: &str) -> String {
        self.configuration
            .lock()
            .unwrap()
            .get(name)
            .cloned()
            .unwrap_or_default()
    }

    fn get_all_configurations(&self) -> BTreeMap<String, String> {
        self.configuration.lock().unwrap().clone()
    }

    fn get_gpi_ports(&self) -> Vec<GpiPortModel> {
        self.gpi_ports.lock().unwrap().clone()
    }

    fn get_gpo_ports(&self) -> Vec<GpoPortModel> {
        self.gpo_ports.lock().unwrap().clone()
    }

    fn get_devices(&self) -> Vec<DeviceModel> {
        self.devices.lock().unwrap().clone()
    }

    fn update_device_version(&self, model: &DeviceModel) {
        self.wrote(format!("version {} {}", model.address, model.version));
    }

    fn update_device_channels(&self, model: &DeviceModel) {
        self.wrote(format!("channels {} {}", model.address, model.channels));
    }

    fn update_device_channel_formats(&self, model: &DeviceModel) {
        self.wrote(format!(
            "formats {} {}",
            model.address, model.channel_formats
        ));
    }

    fn get_library_media_by_device_address(&self, _address: &str) -> Vec<LibraryModel> {
        self.media.lock().unwrap().clone()
    }

    fn get_library_template_by_device_address(&self, _address: &str) -> Vec<LibraryModel> {
        self.templates.lock().unwrap().clone()
    }

    fn get_library_data_by_device_address(&self, _address: &str) -> Vec<LibraryModel> {
        self.data.lock().unwrap().clone()
    }

    fn update_library_media(
        &self,
        address: &str,
        delete_models: &[LibraryModel],
        insert_models: &[LibraryModel],
    ) {
        self.wrote(format!(
            "media {address} delete[{}] insert[{}]",
            names(delete_models),
            names(insert_models)
        ));
    }

    fn update_library_media_details(&self, address: &str, models: &[LibraryModel]) {
        let rows = models
            .iter()
            .map(|model| {
                let timestamp = model.timestamp.as_deref().unwrap_or("NULL");
                format!("{}#{}={}@{}", model.name, model.id, model.size, timestamp)
            })
            .collect::<Vec<_>>()
            .join(",");
        self.wrote(format!("details {address} [{rows}]"));
    }

    fn update_library_template(
        &self,
        address: &str,
        delete_models: &[LibraryModel],
        insert_models: &[LibraryModel],
    ) {
        self.wrote(format!(
            "template {address} delete[{}] insert[{}]",
            names(delete_models),
            names(insert_models)
        ));
    }

    fn update_library_data(
        &self,
        address: &str,
        delete_models: &[LibraryModel],
        insert_models: &[LibraryModel],
    ) {
        self.wrote(format!(
            "data {address} delete[{}] insert[{}]",
            names(delete_models),
            names(insert_models)
        ));
    }

    fn get_thumbnail_by_device_address(&self, _address: &str) -> Vec<ThumbnailModel> {
        self.picture_reads
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.thumbnails.lock().unwrap().clone()
    }

    fn get_thumbnail_keys_by_device_address(&self, _address: &str) -> Vec<ThumbnailModel> {
        let mut keys = self.thumbnails.lock().unwrap().clone();
        for key in &mut keys {
            key.data.clear();
        }
        keys
    }

    fn update_thumbnail(&self, model: &ThumbnailModel) {
        self.wrote(format!(
            "thumbnail {} {} data={} timestamp={} size={}",
            model.address, model.name, model.data, model.timestamp, model.size
        ));
    }
}

/// A server that writes down what it is asked and says what a test tells it
/// to.
pub struct FakeDevice {
    pub address: String,
    pub port: i32,
    pub connected: AtomicBool,
    /// Every call, in order.
    pub calls: Mutex<Vec<String>>,
    pub signals: Bus<DeviceEvent>,
}

impl FakeDevice {
    pub fn new(address: &str, port: i32) -> Arc<Self> {
        Arc::new(Self {
            address: address.to_string(),
            port,
            connected: AtomicBool::new(false),
            calls: Mutex::new(Vec::new()),
            signals: Bus::new(),
        })
    }

    pub fn take_calls(&self) -> Vec<String> {
        std::mem::take(&mut self.calls.lock().unwrap())
    }

    /// The server came up: the state changes, then the signal is sent.
    pub fn come_up(&self) {
        self.connected.store(true, Ordering::SeqCst);
        self.signals
            .publish(DeviceEvent::ConnectionStateChanged { connected: true });
    }

    pub fn say(&self, event: DeviceEvent) {
        self.signals.publish(event);
    }

    fn called(&self, call: &str) {
        self.calls.lock().unwrap().push(call.to_string());
    }
}

impl CasparDevice for FakeDevice {
    fn address(&self) -> String {
        self.address.clone()
    }

    fn port(&self) -> i32 {
        self.port
    }

    fn is_connected(&self) -> bool {
        self.connected.load(Ordering::SeqCst)
    }

    fn connect_device(&self) {
        self.called("connect");
    }

    fn disconnect_device(&self) {
        self.connected.store(false, Ordering::SeqCst);
        self.called("disconnect");
    }

    fn write(&self, command: &str) {
        self.called(command);
    }

    fn refresh_server_version(&self) {
        self.called("VERSION");
    }

    fn refresh_channels(&self) {
        self.called("INFO");
    }

    fn refresh_media(&self) {
        self.called("CLS");
    }

    fn refresh_template(&self) {
        self.called("TLS");
    }

    fn refresh_data(&self) {
        self.called("DATA LIST");
    }

    fn refresh_thumbnail(&self) {
        self.called("THUMBNAIL LIST");
    }

    fn retrieve_thumbnail(&self, name: &str) {
        self.called(&format!("THUMBNAIL RETRIEVE {name}"));
    }

    fn set_disable_commands(&self, disable: bool) {
        self.called(&format!("disable commands {disable}"));
    }

    fn subscribe(&self) -> Subscription<DeviceEvent> {
        self.signals.subscribe()
    }
}

/// Everything a manager test needs, with the servers the factory has made.
pub struct Rig {
    pub database: Arc<FakeDatabase>,
    pub events: Arc<EventManager>,
    pub devices: DeviceManager,
    /// Every server made, in the order they were made.
    pub made: Arc<Mutex<Vec<Arc<FakeDevice>>>>,
}

impl Rig {
    pub fn new() -> Self {
        let database = Arc::new(FakeDatabase::default());
        let made: Arc<Mutex<Vec<Arc<FakeDevice>>>> = Arc::default();
        let factory_made = Arc::clone(&made);
        let devices = DeviceManager::new(
            Arc::clone(&database) as Arc<dyn Store>,
            move |address: &str, port: i32| -> SharedDevice {
                let device = FakeDevice::new(address, port);
                factory_made.lock().unwrap().push(Arc::clone(&device));
                device
            },
        );
        Self {
            database,
            events: Arc::new(EventManager::new()),
            devices,
            made,
        }
    }

    pub fn services(&self) -> Services {
        Services {
            events: Arc::clone(&self.events),
            devices: self.devices.clone(),
            database: Arc::clone(&self.database) as Arc<dyn Store>,
        }
    }

    /// The `index`th server the factory made.
    pub fn device(&self, index: usize) -> Arc<FakeDevice> {
        Arc::clone(&self.made.lock().unwrap()[index])
    }

    pub fn made_count(&self) -> usize {
        self.made.lock().unwrap().len()
    }
}

/// A server as Settings would hold it.
pub fn server(name: &str, address: &str) -> DeviceModel {
    DeviceModel::new(0, name, address, 5250, "", "", "", "", "No", 0, "", 0, 0)
}
