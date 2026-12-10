//! `RundownCropWidget.cpp`: `MIXER c-l CROP`.

use super::mixer::{mixer_item, MixerItem};
use super::ItemBase;
use caspar_amcp::commands as c;

/// The fields `CropCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct CropItem {
    pub base: ItemBase,
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub transition_duration: i32,
    pub tween: String,
    pub defer: bool,
}

impl CropItem {
    fn tweened(&self, channel: i32, duration: i32) -> Vec<String> {
        vec![c::set_crop_tween(
            channel,
            self.base.videolayer,
            self.left,
            self.top,
            self.right,
            self.bottom,
            duration,
            &self.tween,
            self.defer,
        )]
    }
}

impl MixerItem for CropItem {
    fn base(&self) -> &ItemBase {
        &self.base
    }

    fn play(&self, channel: i32) -> Vec<String> {
        self.tweened(channel, self.transition_duration)
    }

    // Kept from the original: the shadow servers are sent the item's
    // *duration* (`getDuration()`) where the item's own server gets the
    // transition duration, in both executePlay and executePlayPreview.
    fn play_shadow(&self, channel: i32) -> Vec<String> {
        self.tweened(channel, self.base.duration)
    }

    fn stop(&self) -> Vec<String> {
        vec![c::set_crop(
            self.base.channel,
            self.base.videolayer,
            0.0,
            0.0,
            1.0,
            1.0,
            false,
        )]
    }
}

mixer_item!(CropItem);
