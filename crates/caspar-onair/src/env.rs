//! What the playout layer asks the rest of the client.

use caspar_playout::control::osc_output::OscOutputTarget;
use caspar_playout::Targets;

/// The settings the item widgets and `ItemScheduler` read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// `DelayType`: "Frames" or "Milliseconds". Unset counts as
    /// milliseconds.
    pub delay_type: String,
    /// `DurationUnit`, the same two values.
    pub duration_unit: String,
    /// `MarkUsedItems == "true"`.
    pub mark_used_items: bool,
    /// `PreviewFreezeTemplate == "true"`.
    pub preview_freeze_template: bool,
    /// `AllowShellCommands == "true"`.
    pub allow_shell_commands: bool,
    /// Settings > Frozen clip alarm (`FrozenAlarmSeconds`, build 314) in
    /// milliseconds: three seconds unless set to a positive number.
    pub frozen_after_ms: i64,
}

impl Default for Settings {
    /// A database with none of the settings in it.
    fn default() -> Self {
        Settings {
            delay_type: String::new(),
            duration_unit: String::new(),
            mark_used_items: false,
            preview_freeze_template: false,
            allow_shell_commands: false,
            frozen_after_ms: caspar_common::frozen_rules::FROZEN_AFTER_MS,
        }
    }
}

impl Settings {
    /// Read from a lookup of setting values by name (empty when unset).
    pub fn read(get: impl Fn(&str) -> String) -> Self {
        Settings {
            delay_type: get("DelayType"),
            duration_unit: get("DurationUnit"),
            mark_used_items: get("MarkUsedItems") == "true",
            preview_freeze_template: get("PreviewFreezeTemplate") == "true",
            allow_shell_commands: get("AllowShellCommands") == "true",
            frozen_after_ms: frozen_after_ms(&get("FrozenAlarmSeconds")),
        }
    }
}

/// `frozenAfterMs()`: `QString::toInt` seconds when positive, otherwise
/// [`caspar_common::frozen_rules::FROZEN_AFTER_MS`].
pub fn frozen_after_ms(seconds: &str) -> i64 {
    match seconds.trim().parse::<i32>() {
        Ok(s) if s > 0 => i64::from(s) * 1000,
        _ => caspar_common::frozen_rules::FROZEN_AFTER_MS,
    }
}

/// The servers and settings as an item sees them at the moment it acts.
/// Everything is asked again at each action and each timer, as the original
/// asks `DeviceManager` and `DatabaseManager` each time.
pub trait Env {
    /// The item's own server and the shadow servers
    /// (see [`caspar_playout::Targets`]).
    fn targets(&self, device: &str) -> Targets;

    /// The frame rate of each channel of the server, from its channel
    /// formats. `None` when `device` is empty (no server selected); a server
    /// not in the database has one channel of rate 0, as an empty string
    /// split on commas has one part.
    fn channel_fps(&self, device: &str) -> Option<Vec<f64>>;

    /// The frame rate each channel's Seek counts in: frames of the channel's
    /// format. Mostly [`channel_fps`](Env::channel_fps), but the Format
    /// table (copied from the C++) stores 1080i5994 as its field rate,
    /// 59.94, where its frame rate is 30000/1001
    /// ([`crate::osc::format_frame_rate`]). Only the AutoPlay Seek fallback
    /// reads this; delays keep the table's value, as the C++ does.
    fn seek_fps(&self, device: &str) -> Option<Vec<f64>> {
        self.channel_fps(device)
    }

    /// The settings as they stand now, read each time an item is executed.
    fn settings(&self) -> Settings;

    /// `GpiManager::getGpiDevice()->isConnected()`.
    fn gpi_connected(&self) -> bool {
        false
    }

    /// `DatabaseManager::getOscOutputByName`.
    fn osc_output(&self, _name: &str) -> OscOutputTarget {
        OscOutputTarget::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_switches_are_on_only_for_true() {
        let read = |value: &'static str| {
            Settings::read(move |name| match name {
                "MarkUsedItems" | "PreviewFreezeTemplate" | "AllowShellCommands" => value.into(),
                "FrozenAlarmSeconds" => "7".into(),
                _ => String::new(),
            })
        };
        let on = read("true");
        assert!(on.mark_used_items && on.preview_freeze_template && on.allow_shell_commands);
        assert_eq!(on.frozen_after_ms, 7000);
        for value in ["false", "", "True", "1"] {
            let off = read(value);
            assert!(
                !off.mark_used_items && !off.preview_freeze_template && !off.allow_shell_commands,
                "{value}"
            );
        }
    }
}
