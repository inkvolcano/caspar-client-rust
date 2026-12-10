//! `RundownAnchorWidget.cpp`: `MIXER c-l ANCHOR`.

use super::mixer::{mixer_item, MixerItem};
use super::ItemBase;
use caspar_amcp::commands as c;

/// The fields `AnchorCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct AnchorItem {
    pub base: ItemBase,
    pub position_x: f32,
    pub position_y: f32,
    pub transition_duration: i32,
    pub tween: String,
    pub trigger_on_next: bool,
    pub defer: bool,
}

impl MixerItem for AnchorItem {
    fn base(&self) -> &ItemBase {
        &self.base
    }

    fn trigger_on_next(&self) -> Option<bool> {
        Some(self.trigger_on_next)
    }

    fn play(&self, channel: i32) -> Vec<String> {
        vec![c::set_anchor_tween(
            channel,
            self.base.videolayer,
            self.position_x,
            self.position_y,
            self.transition_duration,
            &self.tween,
            self.defer,
        )]
    }

    fn stop(&self) -> Vec<String> {
        vec![c::set_anchor(
            self.base.channel,
            self.base.videolayer,
            0.0,
            0.0,
            false,
        )]
    }
}

mixer_item!(AnchorItem);
