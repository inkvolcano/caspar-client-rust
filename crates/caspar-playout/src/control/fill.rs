//! `RundownFillWidget.cpp`: `MIXER c-l MIPMAP` then `MIXER c-l FILL`.

use super::mixer::{mixer_item, MixerItem};
use super::ItemBase;
use caspar_amcp::commands as c;

/// The fields `FillCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct FillItem {
    /// State every command or item shares.
    pub base: ItemBase,
    /// Horizontal position.
    pub position_x: f32,
    /// Vertical position.
    pub position_y: f32,
    /// Horizontal scale.
    pub scale_x: f32,
    /// Vertical scale.
    pub scale_y: f32,
    /// Transition duration, in frames.
    pub transition_duration: i32,
    /// Tween (easing curve) of the transition.
    pub tween: String,
    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub trigger_on_next: bool,
    /// Whether the MIXER change waits for a `MIXER COMMIT`.
    pub defer: bool,
    /// Whether mipmapping is on.
    pub use_mipmap: bool,
}

impl MixerItem for FillItem {
    fn base(&self) -> &ItemBase {
        &self.base
    }

    fn trigger_on_next(&self) -> Option<bool> {
        Some(self.trigger_on_next)
    }

    fn play(&self, channel: i32) -> Vec<String> {
        c::set_fill_tween(
            channel,
            self.base.videolayer,
            self.position_x,
            self.position_y,
            self.scale_x,
            self.scale_y,
            self.transition_duration,
            &self.tween,
            self.defer,
            self.use_mipmap,
        )
        .into()
    }

    fn stop(&self) -> Vec<String> {
        c::set_fill(
            self.base.channel,
            self.base.videolayer,
            0.0,
            0.0,
            1.0,
            1.0,
            false,
            false,
        )
        .into()
    }
}

mixer_item!(FillItem);
