//! `RundownLevelsWidget.cpp`: `MIXER c-l LEVELS`.

use super::mixer::{mixer_item, MixerItem};
use super::ItemBase;
use caspar_amcp::commands as c;

/// The fields `LevelsCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct LevelsItem {
    /// State every command or item shares.
    pub base: ItemBase,
    /// Minimum input level.
    pub min_in: f32,
    /// Maximum input level.
    pub max_in: f32,
    /// Gamma.
    pub gamma: f32,
    /// Minimum output level.
    pub min_out: f32,
    /// Maximum output level.
    pub max_out: f32,
    /// Transition duration, in frames.
    pub transition_duration: i32,
    /// Tween (easing curve) of the transition.
    pub tween: String,
    /// Whether the MIXER change waits for a `MIXER COMMIT`.
    pub defer: bool,
}

impl MixerItem for LevelsItem {
    fn base(&self) -> &ItemBase {
        &self.base
    }

    fn play(&self, channel: i32) -> Vec<String> {
        vec![c::set_levels_tween(
            channel,
            self.base.videolayer,
            self.min_in,
            self.max_in,
            self.gamma,
            self.min_out,
            self.max_out,
            self.transition_duration,
            &self.tween,
            self.defer,
        )]
    }

    fn stop(&self) -> Vec<String> {
        vec![c::set_levels(
            self.base.channel,
            self.base.videolayer,
            0.0,
            1.0,
            1.0,
            0.0,
            1.0,
            false,
        )]
    }
}

mixer_item!(LevelsItem);
