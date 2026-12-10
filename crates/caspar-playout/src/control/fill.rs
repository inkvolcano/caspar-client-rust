//! `RundownFillWidget.cpp`: `MIXER c-l MIPMAP` then `MIXER c-l FILL`.

use super::mixer::{mixer_item, MixerItem};
use super::ItemBase;
use caspar_amcp::commands as c;

/// The fields `FillCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct FillItem {
    pub base: ItemBase,
    pub position_x: f32,
    pub position_y: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub transition_duration: i32,
    pub tween: String,
    pub trigger_on_next: bool,
    pub defer: bool,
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
