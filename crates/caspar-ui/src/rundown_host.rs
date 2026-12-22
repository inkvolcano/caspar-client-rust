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

    /// `getLibraryByNameAndDeviceId` on the server's id
    /// (`RundownTreeWidget::fireActivityEvent`): no Activity row for a clip
    /// the server's library does not have, or on an unknown server.
    fn in_library(&self, device: &str, name: &str) -> bool {
        self.core
            .devices
            .device_model_by_name(device)
            .is_some_and(|model| {
                !self
                    .core
                    .database
                    .get_library_by_name_and_device_id(name, model.id)
                    .is_empty()
            })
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A started core on a new database with server "srv" (preview
    /// channel 3) behind an address nothing answers on.
    fn core(dir: &tempfile::TempDir) -> ClientCore {
        let db = caspar_db::Database::open(dir.path().join("Database.s3db")).unwrap();
        db.initialize().unwrap();
        // A new database on Windows starts with the server "Localhost".
        for seeded in db.get_devices() {
            db.delete_device(seeded.id);
        }
        db.insert_device(&caspar_db::DeviceModel::new(
            0,
            "srv",
            "127.0.0.1",
            1,
            "",
            "",
            "",
            "",
            "No",
            3,
            "1080i5000",
            3,
            0,
        ))
        .unwrap();
        let mut core = ClientCore::open(db).unwrap();
        core.start();
        core
    }

    /// What a playing row reads from the running client: the server's
    /// preview channel (where F8 and the preview layer clear go), whether
    /// the server is a CasparCG one, its channel locks and Autostep, and the
    /// two row settings from the window's settings.
    #[test]
    fn the_core_host_answers_from_the_servers_and_the_settings() {
        let dir = tempfile::tempdir().unwrap();
        let core = core(&dir);
        let mut config = Config::new();
        let host = CoreRundownHost {
            core: &core,
            config: &config,
        };
        assert_eq!(host.preview_channel("srv"), 3);
        assert_eq!(host.preview_channel("other"), 0);
        assert!(host.is_caspar_device("srv"));
        assert!(!host.is_caspar_device("other"));
        assert!(!host.is_channel_locked("srv", 2));
        assert!(!host.autostep_mode());
        assert!(!host.show_last_action());
        assert!(host.active_indicator_per_channel());
        // The Library has no rows yet: no Activity row for any clip.
        assert!(!host.in_library("srv", "AMB"));
        assert!(!host.in_library("other", "AMB"));
        assert!(host.time_of_day_ms() < 24 * 3600 * 1000);

        core.database.update_library_media(
            "127.0.0.1",
            &[],
            &[caspar_db::LibraryModel::new(
                0, "AMB", "AMB", "srv", "MOVIE", 0, "",
            )],
        );
        assert!(host.in_library("srv", "AMB"));
        assert!(!host.in_library("srv", "CG1080I50"));
        assert!(!host.in_library("other", "AMB"));

        core.devices.toggle_channel_lock("srv", 2);
        core.events.set_autostep_mode(true);
        config.set("ShowLastAction", "true");
        config.set("ActiveIndicatorPerChannel", "false");
        let host = CoreRundownHost {
            core: &core,
            config: &config,
        };
        assert!(host.is_channel_locked("srv", 2));
        assert!(!host.is_channel_locked("srv", 1));
        assert!(host.autostep_mode());
        assert!(host.show_last_action());
        assert!(!host.active_indicator_per_channel());
    }

    /// Without a running client nothing is a server and nothing is locked;
    /// the settings still come from the window.
    #[test]
    fn the_idle_host_has_no_servers() {
        let mut config = Config::new();
        config.set("ShowLastAction", "true");
        let host = IdleRundownHost { config: &config };
        assert_eq!(host.preview_channel("srv"), 0);
        assert!(!host.is_caspar_device("srv"));
        assert!(!host.is_channel_locked("srv", 1));
        assert!(host.in_library("srv", "AMB"));
        assert!(!host.autostep_mode());
        assert!(host.show_last_action());
        assert!(host.active_indicator_per_channel());
        assert!(host.time_of_day_ms() < 24 * 3600 * 1000);
    }
}
