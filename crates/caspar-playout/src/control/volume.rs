//! `RundownVolumeWidget.cpp`: `MIXER c-l VOLUME`.

use super::mixer::{mixer_item, MixerItem};
use super::ItemBase;
use caspar_amcp::commands as c;

/// The fields `VolumeCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct VolumeItem {
    /// State every command or item shares.
    pub base: ItemBase,
    /// Volume.
    pub volume: f32,
    /// Transition duration, in frames.
    pub transition_duration: i32,
    /// Tween (easing curve) of the transition.
    pub tween: String,
    /// Whether the MIXER change waits for a `MIXER COMMIT`.
    pub defer: bool,
}

impl MixerItem for VolumeItem {
    fn base(&self) -> &ItemBase {
        &self.base
    }
    // Load is not among the actions that schedule this item.
    fn plays_on_load(&self) -> bool {
        false
    }
    // No executePlayPreview.
    fn has_preview(&self) -> bool {
        false
    }

    fn play(&self, channel: i32) -> Vec<String> {
        vec![c::set_volume_tween(
            channel,
            self.base.videolayer,
            self.volume,
            self.transition_duration,
            &self.tween,
            self.defer,
        )]
    }

    fn stop(&self) -> Vec<String> {
        vec![c::set_volume(
            self.base.channel,
            self.base.videolayer,
            1.0,
            false,
        )]
    }
}

mixer_item!(VolumeItem);
