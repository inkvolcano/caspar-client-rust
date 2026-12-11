//! `RundownRotationWidget.cpp`: `MIXER c-l ROTATION`.

use super::mixer::{mixer_item, MixerItem};
use super::ItemBase;
use caspar_amcp::commands as c;

/// The fields `RotationCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct RotationItem {
    /// State every command or item shares.
    pub base: ItemBase,
    /// Rotation, in degrees.
    pub rotation: f32,
    /// Transition duration, in frames.
    pub transition_duration: i32,
    /// Tween (easing curve) of the transition.
    pub tween: String,
    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub trigger_on_next: bool,
    /// Whether the MIXER change waits for a `MIXER COMMIT`.
    pub defer: bool,
}

impl MixerItem for RotationItem {
    fn base(&self) -> &ItemBase {
        &self.base
    }
    fn trigger_on_next(&self) -> Option<bool> {
        Some(self.trigger_on_next)
    }

    fn play(&self, channel: i32) -> Vec<String> {
        vec![c::set_rotation_tween(
            channel,
            self.base.videolayer,
            self.rotation,
            self.transition_duration,
            &self.tween,
            self.defer,
        )]
    }

    fn stop(&self) -> Vec<String> {
        vec![c::set_rotation(
            self.base.channel,
            self.base.videolayer,
            0.0,
            false,
        )]
    }
}

mixer_item!(RotationItem);
