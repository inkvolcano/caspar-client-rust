//! Fixtures shared by the control items' tests.

use super::ItemBase;
use crate::effect::Effect;
use crate::media::Context;
use crate::target::{DeviceTarget, Targets};

/// The item's server "main" (preview channel 2), a disconnected shadow,
/// and a connected shadow "backup" (preview channel 4).
pub fn targets() -> Targets {
    Targets {
        primary: Some(DeviceTarget::new("main", true, 2)),
        shadows: vec![
            DeviceTarget::new("off", false, 3),
            DeviceTarget::new("backup", true, 4),
        ],
    }
}

pub const FPS: [f64; 2] = [25.0, 29.97];

pub fn ctx(targets: &Targets) -> Context<'_> {
    Context {
        targets,
        channel_fps: Some(&FPS),
        delay_type: "Frames",
        mark_used_items: false,
    }
}

pub fn base() -> ItemBase {
    ItemBase {
        channel: 1,
        videolayer: 10,
        delay: 0,
        duration: 0,
        disabled: false,
    }
}

/// Every effect, AMCP as "device: text" and the rest in debug form.
pub fn show(effects: &[Effect]) -> Vec<String> {
    effects
        .iter()
        .map(|e| match e {
            Effect::Send(s) => format!("{}: {}", s.device, s.command),
            other => format!("{other:?}"),
        })
        .collect()
}
