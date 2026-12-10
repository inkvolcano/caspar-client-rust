//! `RundownSaturationWidget.cpp`: `MIXER c-l SATURATION`.

use super::mixer::{mixer_item, MixerItem};
use super::ItemBase;
use caspar_amcp::commands as c;

/// The fields `SaturationCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct SaturationItem {
    pub base: ItemBase,
    pub saturation: f32,
    pub transition_duration: i32,
    pub tween: String,
    pub defer: bool,
}

impl MixerItem for SaturationItem {
    fn base(&self) -> &ItemBase {
        &self.base
    }

    fn play(&self, channel: i32) -> Vec<String> {
        vec![c::set_saturation_tween(
            channel,
            self.base.videolayer,
            self.saturation,
            self.transition_duration,
            &self.tween,
            self.defer,
        )]
    }

    fn stop(&self) -> Vec<String> {
        vec![c::set_saturation(
            self.base.channel,
            self.base.videolayer,
            1.0,
            false,
        )]
    }
}

mixer_item!(SaturationItem);
