//! The device loop, for the widgets that send their shadows something other
//! than what they send their own server.
//!
//! ```text
//! device = getDeviceByName(model.getDeviceName());
//! if (device != NULL && device->isConnected()) device->X(a);
//! foreach (model, getDeviceModels())
//!     if (model.getShadow() == "No") continue;
//!     shadow = getDeviceByName(model.getName());
//!     if (shadow != NULL && shadow->isConnected()) shadow->X(b);
//! ```

use super::Effect;
use crate::target::{DeviceTarget, Sent, Targets};

pub(crate) fn send_to(device: &DeviceTarget, command: String) -> Effect {
    Effect::Send(Sent {
        device: device.name.clone(),
        command,
    })
}

/// The primary then every shadow, each only if connected, `primary`'s
/// commands to the first and `shadow`'s to the rest.
pub fn each_split(
    targets: &Targets,
    primary: impl Fn(&DeviceTarget) -> Vec<String>,
    shadow: impl Fn(&DeviceTarget) -> Vec<String>,
) -> Vec<Effect> {
    let mut effects = Vec::new();
    if let Some(device) = targets.primary.as_ref().filter(|d| d.connected) {
        effects.extend(primary(device).into_iter().map(|c| send_to(device, c)));
    }
    for device in targets.shadows.iter().filter(|d| d.connected) {
        effects.extend(shadow(device).into_iter().map(|c| send_to(device, c)));
    }
    effects
}
