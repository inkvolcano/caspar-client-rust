//! `RundownBrightnessWidget.cpp`: `MIXER c-l BRIGHTNESS`.

use super::mixer::{mixer_item, MixerItem};
use super::ItemBase;
use caspar_amcp::commands as c;

/// The fields `BrightnessCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct BrightnessItem {
    /// State every command or item shares.
    pub base: ItemBase,
    /// Brightness.
    pub brightness: f32,
    /// Transition duration, in frames.
    pub transition_duration: i32,
    /// Tween (easing curve) of the transition.
    pub tween: String,
    /// Whether the MIXER change waits for a `MIXER COMMIT`.
    pub defer: bool,
}

impl MixerItem for BrightnessItem {
    fn base(&self) -> &ItemBase {
        &self.base
    }

    fn play(&self, channel: i32) -> Vec<String> {
        vec![c::set_brightness_tween(
            channel,
            self.base.videolayer,
            self.brightness,
            self.transition_duration,
            &self.tween,
            self.defer,
        )]
    }

    fn stop(&self) -> Vec<String> {
        vec![c::set_brightness(
            self.base.channel,
            self.base.videolayer,
            1.0,
            false,
        )]
    }
}

mixer_item!(BrightnessItem);
