//! The servers, the shadows and the settings, read from `caspar-core` and
//! the database the way the item widgets read them.

use std::sync::Arc;

use caspar_core::{DeviceManager, EventManager};
use caspar_playout::control::osc_output::OscOutputTarget;
use caspar_playout::{DeviceTarget, Targets};
use caspar_rundown::Host;

use crate::env::{Env, Settings};

/// [`Env`] over the device manager and the database.
#[derive(Clone)]
pub struct CoreEnv {
    /// The client's database (`DatabaseManager`): settings, OSC outputs.
    pub database: Arc<caspar_db::Database>,
    /// The server connections (`DeviceManager`) the items send to.
    pub devices: DeviceManager,
    /// `GpiManager::getGpiDevice()->isConnected()`, asked when a GPI Output
    /// item is played. Nothing is connected until one is set.
    pub gpi_connected: Arc<dyn Fn() -> bool + Send + Sync>,
}

impl CoreEnv {
    /// An environment over `database` and `devices`, with no GPI box
    /// connected.
    pub fn new(database: Arc<caspar_db::Database>, devices: DeviceManager) -> Self {
        CoreEnv {
            database,
            devices,
            gpi_connected: Arc::new(|| false),
        }
    }

    /// `device->writeMessage`: the command goes to the server of that name,
    /// if there is one. The connection drops it when it is not connected.
    pub fn send(&self, device: &str, command: &str) {
        if let Some(connection) = self.devices.device_by_name(device) {
            connection.write(command);
        }
    }

    fn target(&self, name: &str, preview_channel: i32) -> DeviceTarget {
        let connected = self
            .devices
            .device_by_name(name)
            .is_some_and(|device| device.is_connected());
        DeviceTarget::new(name, connected, preview_channel)
    }
}

impl Env for CoreEnv {
    fn targets(&self, device: &str) -> Targets {
        let models = self.devices.device_models();
        // `DeviceManager::getDeviceByName(model.getDeviceName())`: no
        // connection object, no primary. Its preview channel is the device
        // model's, 0 when the manager has none by that name.
        let primary = self.devices.device_by_name(device).map(|connection| {
            let preview = models
                .iter()
                .find(|model| model.name == device)
                .map_or(0, |model| model.preview_channel);
            DeviceTarget::new(device, connection.is_connected(), preview)
        });
        let shadows = models
            .iter()
            .filter(|model| model.shadow != "No")
            .map(|model| self.target(&model.name, model.preview_channel))
            .collect();
        Targets { primary, shadows }
    }

    fn channel_fps(&self, device: &str) -> Option<Vec<f64>> {
        if device.is_empty() {
            return None;
        }
        // DatabaseManager::getDeviceByName(...).getChannelFormats().split(","),
        // each looked up with getFormat(...).getFramesPerSecond().toDouble().
        let formats = self.database.get_device_by_name(device).channel_formats;
        Some(
            formats
                .split(',')
                .map(|format| {
                    let fps = self.database.get_format(format).frames_per_second;
                    fps.trim().parse::<f64>().unwrap_or(0.0)
                })
                .collect(),
        )
    }

    fn seek_fps(&self, device: &str) -> Option<Vec<f64>> {
        if device.is_empty() {
            return None;
        }
        let formats = self.database.get_device_by_name(device).channel_formats;
        Some(
            formats
                .split(',')
                .map(|format| {
                    let fps = self.database.get_format(format).frames_per_second;
                    crate::osc::format_frame_rate(format, fps.trim().parse::<f64>().unwrap_or(0.0))
                })
                .collect(),
        )
    }

    fn settings(&self) -> Settings {
        Settings::read(|name| self.database.get_configuration_by_name(name).value)
    }

    fn gpi_connected(&self) -> bool {
        (self.gpi_connected)()
    }

    fn osc_output(&self, name: &str) -> OscOutputTarget {
        let model = self.database.get_osc_output_by_name(name);
        OscOutputTarget {
            address: model.address,
            port: model.port,
        }
    }
}

/// `caspar_rundown::Host` over the same managers: what
/// `RundownTreeWidget::executeCommand` asks the rest of the client.
#[derive(Clone)]
pub struct CoreHost {
    /// The servers, shadows and settings the commands read.
    pub env: CoreEnv,
    /// The client's `EventManager`, where the rundown's events go.
    pub events: Arc<EventManager>,
}

impl CoreHost {
    /// A host over `env` that fires its events on `events`.
    pub fn new(env: CoreEnv, events: Arc<EventManager>) -> Self {
        CoreHost { env, events }
    }

    fn setting(&self, name: &str) -> String {
        self.env.database.get_configuration_by_name(name).value
    }
}

impl Host for CoreHost {
    fn preview_channel(&self, device: &str) -> i32 {
        self.env
            .devices
            .device_models()
            .iter()
            .find(|model| model.name == device)
            .map_or(0, |model| model.preview_channel)
    }

    fn is_channel_locked(&self, device: &str, channel: i32) -> bool {
        self.env.devices.is_channel_locked(device, channel)
    }

    fn in_library(&self, device: &str, name: &str) -> bool {
        self.env
            .devices
            .device_models()
            .iter()
            .find(|model| model.name == device)
            .is_some_and(|model| {
                !self
                    .env
                    .database
                    .get_library_by_name_and_device_id(name, model.id)
                    .is_empty()
            })
    }

    fn is_caspar_device(&self, device: &str) -> bool {
        self.env.devices.device_by_name(device).is_some()
    }

    fn show_last_action(&self) -> bool {
        self.setting("ShowLastAction") == "true"
    }

    fn active_indicator_per_channel(&self) -> bool {
        self.setting("ActiveIndicatorPerChannel") != "false"
    }

    fn autostep_mode(&self) -> bool {
        self.events.autostep_mode()
    }

    fn time_of_day_ms(&self) -> u32 {
        use chrono::Timelike;
        let now = chrono::Local::now();
        now.num_seconds_from_midnight() * 1000 + now.nanosecond().min(999_999_999) / 1_000_000
    }
}
