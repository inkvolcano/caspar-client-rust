//! The devices an item's commands go to.
//!
//! Every item widget in the original sends to its own device first, if that
//! device exists and is connected, and then repeats the same command on every
//! device whose `shadow` setting is not `"No"` and that is connected - in
//! `DeviceManager::getDeviceModels()` order, and including the item's own
//! device if that one is itself marked as a shadow. [`Targets`] holds exactly
//! that list so the fan-out can be computed without the managers.

/// One device as an item sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceTarget {
    /// The device's name in the database (`DeviceModel::getName`).
    pub name: String,
    /// `CasparDevice::isConnected()`. A device the manager has no connection
    /// object for at all counts as not connected.
    pub connected: bool,
    /// `DeviceModel::getPreviewChannel()`; 0 means none.
    pub preview_channel: i32,
}

impl DeviceTarget {
    /// Creates a `DeviceTarget` from the given parts.
    pub fn new(name: impl Into<String>, connected: bool, preview_channel: i32) -> Self {
        DeviceTarget {
            name: name.into(),
            connected,
            preview_channel,
        }
    }
}

/// The item's own device and the shadow devices.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Targets {
    /// The device named by the item (`model.getDeviceName()`); `None` when no
    /// device by that name exists.
    pub primary: Option<DeviceTarget>,
    /// Every device model whose shadow setting is not `"No"`, in the
    /// manager's order.
    pub shadows: Vec<DeviceTarget>,
}

/// One command for one device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    /// Server (device) name.
    pub device: String,
    /// The text as the device method builds it, before the connection trims
    /// it (see `caspar_amcp::commands`).
    pub command: String,
}

impl Targets {
    /// Calls `build` for the primary device and then each shadow, skipping
    /// the ones not connected, and tags each command with its device.
    pub fn each(&self, mut build: impl FnMut(&DeviceTarget) -> Vec<String>) -> Vec<Sent> {
        let mut out = Vec::new();
        for target in self.primary.iter().chain(self.shadows.iter()) {
            if target.connected {
                for command in build(target) {
                    out.push(Sent {
                        device: target.name.clone(),
                        command,
                    });
                }
            }
        }
        out
    }

    /// The same for a preview: only devices with a preview channel take part,
    /// and `build` is given that device's own preview channel.
    pub fn each_preview(&self, mut build: impl FnMut(i32) -> Vec<String>) -> Vec<Sent> {
        self.each(|t| {
            if t.preview_channel > 0 {
                build(t.preview_channel)
            } else {
                Vec::new()
            }
        })
    }

    /// The item's own device's preview channel, 0 when it has none.
    pub fn primary_preview_channel(&self) -> i32 {
        self.primary.as_ref().map_or(0, |t| t.preview_channel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primary_first_then_connected_shadows() {
        let targets = Targets {
            primary: Some(DeviceTarget::new("main", true, 0)),
            shadows: vec![
                DeviceTarget::new("down", false, 0),
                DeviceTarget::new("backup", true, 0),
            ],
        };
        let sent = targets.each(|_| vec!["STOP 1-10".into()]);
        let devices: Vec<_> = sent.iter().map(|s| s.device.as_str()).collect();
        assert_eq!(devices, ["main", "backup"]);
    }

    // difference: playout/primary-device-also-marked-shadow-receives
    #[test]
    fn a_primary_that_is_also_a_shadow_gets_the_command_twice() {
        let main = DeviceTarget::new("main", true, 0);
        let targets = Targets {
            primary: Some(main.clone()),
            shadows: vec![main],
        };
        assert_eq!(targets.each(|_| vec!["X".into()]).len(), 2);
    }

    #[test]
    fn preview_uses_each_devices_own_preview_channel() {
        let targets = Targets {
            primary: Some(DeviceTarget::new("main", true, 3)),
            shadows: vec![
                DeviceTarget::new("nopreview", true, 0),
                DeviceTarget::new("backup", true, 4),
            ],
        };
        let sent = targets.each_preview(|ch| vec![format!("CLEAR {ch}")]);
        assert_eq!(
            sent,
            [
                Sent {
                    device: "main".into(),
                    command: "CLEAR 3".into()
                },
                Sent {
                    device: "backup".into(),
                    command: "CLEAR 4".into()
                },
            ]
        );
    }
}
