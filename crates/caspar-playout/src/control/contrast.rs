//! `RundownContrastWidget.cpp`: `MIXER c-l CONTRAST`.

use super::mixer::{mixer_item, MixerItem};
use super::ItemBase;
use caspar_amcp::commands as c;

/// The fields `ContrastCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct ContrastItem {
    pub base: ItemBase,
    pub contrast: f32,
    pub transition_duration: i32,
    pub tween: String,
    pub defer: bool,
}

impl MixerItem for ContrastItem {
    fn base(&self) -> &ItemBase {
        &self.base
    }

    fn play(&self, channel: i32) -> Vec<String> {
        vec![c::set_contrast_tween(
            channel,
            self.base.videolayer,
            self.contrast,
            self.transition_duration,
            &self.tween,
            self.defer,
        )]
    }

    fn stop(&self) -> Vec<String> {
        vec![c::set_contrast(
            self.base.channel,
            self.base.videolayer,
            1.0,
            false,
        )]
    }
}

mixer_item!(ContrastItem);
