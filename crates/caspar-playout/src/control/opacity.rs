//! `RundownOpacityWidget.cpp`: `MIXER c-l OPACITY`.

use super::mixer::{mixer_item, MixerItem};
use super::ItemBase;
use caspar_amcp::commands as c;

/// The fields `OpacityCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct OpacityItem {
    /// State every command or item shares.
    pub base: ItemBase,
    /// Opacity.
    pub opacity: f32,
    /// Transition duration, in frames.
    pub transition_duration: i32,
    /// Tween (easing curve) of the transition.
    pub tween: String,
    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub trigger_on_next: bool,
    /// Whether the MIXER change waits for a `MIXER COMMIT`.
    pub defer: bool,
}

impl MixerItem for OpacityItem {
    fn base(&self) -> &ItemBase {
        &self.base
    }
    fn trigger_on_next(&self) -> Option<bool> {
        Some(self.trigger_on_next)
    }

    fn play(&self, channel: i32) -> Vec<String> {
        vec![c::set_opacity_tween(
            channel,
            self.base.videolayer,
            self.opacity,
            self.transition_duration,
            &self.tween,
            self.defer,
        )]
    }

    fn stop(&self) -> Vec<String> {
        vec![c::set_opacity(
            self.base.channel,
            self.base.videolayer,
            1.0,
            false,
        )]
    }
}

mixer_item!(OpacityItem);
