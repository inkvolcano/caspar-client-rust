//! `RundownClipWidget.cpp`: `MIXER c-l CLIP`.

use super::mixer::{mixer_item, MixerItem};
use super::ItemBase;
use caspar_amcp::commands as c;

/// The fields `ClipCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipItem {
    pub base: ItemBase,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub transition_duration: i32,
    pub tween: String,
    pub defer: bool,
}

impl ClipItem {
    fn tweened(&self, channel: i32, duration: i32) -> Vec<String> {
        vec![c::set_clipping_tween(
            channel,
            self.base.videolayer,
            self.left,
            self.top,
            self.width,
            self.height,
            duration,
            &self.tween,
            self.defer,
        )]
    }
}

impl MixerItem for ClipItem {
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
        vec![c::set_clipping(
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

mixer_item!(ClipItem);
