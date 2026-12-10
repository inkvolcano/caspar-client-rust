//! What a rundown asks the running client while it plays
//! ([`caspar_rundown::Host`]): server lookups and channel locks from the core,
//! settings from the window's configuration.

use caspar_core::ClientCore;
use caspar_rundown::Host;

use crate::config::Config;

/// [`Host`] over the running core and the window's settings.
pub struct CoreRundownHost<'a> {
    /// The running client.
    pub core: &'a ClientCore,
    /// The window's settings.
    pub config: &'a Config,
}

impl Host for CoreRundownHost<'_> {
    fn preview_channel(&self, device: &str) -> i32 {
        self.core
            .devices
            .device_model_by_name(device)
            .map_or(0, |model| model.preview_channel)
    }

    fn is_channel_locked(&self, device: &str, channel: i32) -> bool {
        self.core.devices.is_channel_locked(device, channel)
    }

    /// The library is the Library panel's; until rows are checked against it
    /// here, every name counts as found (the activity rows are shown).
    fn in_library(&self, _device: &str, _name: &str) -> bool {
        true
    }

    fn is_caspar_device(&self, device: &str) -> bool {
        self.core.devices.device_model_by_name(device).is_some()
    }

    fn show_last_action(&self) -> bool {
        self.config.get("ShowLastAction") == "true"
    }

    fn active_indicator_per_channel(&self) -> bool {
        self.config.get("ActiveIndicatorPerChannel") != "false"
    }

    fn autostep_mode(&self) -> bool {
        self.core.events.autostep_mode()
    }

    fn time_of_day_ms(&self) -> u32 {
        use chrono::Timelike;
        let now = chrono::Local::now().time();
        now.num_seconds_from_midnight() * 1000 + now.nanosecond() / 1_000_000 % 1000
    }
}

/// [`Host`] for a window without a running client (the examples, tests):
/// no servers, nothing locked, the window's settings.
pub struct IdleRundownHost<'a> {
    /// The window's settings.
    pub config: &'a Config,
}

impl Host for IdleRundownHost<'_> {
    fn preview_channel(&self, _device: &str) -> i32 {
        0
    }

    fn is_channel_locked(&self, _device: &str, _channel: i32) -> bool {
        false
    }

    fn in_library(&self, _device: &str, _name: &str) -> bool {
        true
    }

    fn is_caspar_device(&self, _device: &str) -> bool {
        false
    }

    fn show_last_action(&self) -> bool {
        self.config.get("ShowLastAction") == "true"
    }

    fn active_indicator_per_channel(&self) -> bool {
        self.config.get("ActiveIndicatorPerChannel") != "false"
    }

    fn autostep_mode(&self) -> bool {
        false
    }

    fn time_of_day_ms(&self) -> u32 {
        use chrono::Timelike;
        let now = chrono::Local::now().time();
        now.num_seconds_from_midnight() * 1000 + now.nanosecond() / 1_000_000 % 1000
    }
}
