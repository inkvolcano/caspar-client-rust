//! Where the sheets code reads and writes its settings, and the servers it
//! knows: `DatabaseManager::getConfigurationByName` / `updateConfiguration` /
//! `getDevice` in the original.
//!
//! [`Settings`] is the interface; the client's database
//! ([`caspar_db::Database`]) implements it, and [`MemorySettings`] holds them
//! in memory for tests, examples and a window that runs without a database.

use std::collections::HashMap;
use std::sync::RwLock;

/// A device as far as the sheets code cares: its name and its template folder.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    /// The server's name in Settings.
    pub name: String,
    /// Its template folder, empty when none is set.
    pub template_path: String,
}

impl From<caspar_db::DeviceModel> for Device {
    fn from(model: caspar_db::DeviceModel) -> Self {
        Device {
            name: model.name,
            template_path: model.template_path,
        }
    }
}

/// The configuration and the device list. A missing setting reads as empty,
/// as it does in the original.
pub trait Settings: Send + Sync {
    /// `getConfigurationByName(name).getValue()`.
    fn get(&self, name: &str) -> String;
    /// `updateConfiguration(ConfigurationModel(0, name, value))`.
    fn set(&self, name: &str, value: &str);
    /// `getDevice()`.
    fn devices(&self) -> Vec<Device>;

    /// `getDeviceByName`: an empty device when there is none.
    fn device_by_name(&self, name: &str) -> Device {
        self.devices()
            .into_iter()
            .find(|d| d.name == name)
            .unwrap_or_default()
    }
}

impl Settings for caspar_db::Database {
    fn get(&self, name: &str) -> String {
        self.get_configuration_by_name(name).value
    }

    fn set(&self, name: &str, value: &str) {
        self.update_configuration(&caspar_db::ConfigurationModel::new(0, name, value));
    }

    fn devices(&self) -> Vec<Device> {
        self.get_devices().into_iter().map(Device::from).collect()
    }

    fn device_by_name(&self, name: &str) -> Device {
        Device::from(self.get_device_by_name(name))
    }
}

/// Settings held in memory, for tests, the example and anything without a database.
#[derive(Default)]
pub struct MemorySettings {
    values: RwLock<HashMap<String, String>>,
    devices: RwLock<Vec<Device>>,
}

impl MemorySettings {
    /// No settings and no devices.
    pub fn new() -> Self {
        Self::default()
    }

    /// The same settings with `name` set to `value`.
    pub fn with(self, name: &str, value: &str) -> Self {
        self.set(name, value);
        self
    }

    /// Replaces the device list.
    pub fn set_devices(&self, devices: Vec<Device>) {
        *self.devices.write().unwrap() = devices;
    }
}

impl Settings for MemorySettings {
    fn get(&self, name: &str) -> String {
        self.values
            .read()
            .unwrap()
            .get(name)
            .cloned()
            .unwrap_or_default()
    }

    fn set(&self, name: &str, value: &str) {
        self.values
            .write()
            .unwrap()
            .insert(name.to_string(), value.to_string());
    }

    fn devices(&self) -> Vec<Device> {
        self.devices.read().unwrap().clone()
    }
}
