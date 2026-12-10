//! `RundownRotationWidget.cpp`: `MIXER c-l ROTATION`.

use super::mixer::{mixer_item, MixerItem};
use super::ItemBase;
use caspar_amcp::commands as c;

/// The fields `RotationCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct RotationItem {
    pub base: ItemBase,
    pub rotation: f32,
    pub transition_duration: i32,
    pub tween: String,
    pub trigger_on_next: bool,
    pub defer: bool,
}

impl MixerItem for RotationItem {
    fn base(&self) -> &ItemBase {
        &self.base
    }
    fn trigger_on_next(&self) -> Option<bool> {
        Some(self.trigger_on_next)
    }

    fn play(&self, channel: i32) -> Vec<String> {
        vec![c::set_rotation_tween(
            channel,
            self.base.videolayer,
            self.rotation,
            self.transition_duration,
            &self.tween,
            self.defer,
        )]
    }

    fn stop(&self) -> Vec<String> {
        vec![c::set_rotation(
            self.base.channel,
            self.base.videolayer,
            0.0,
            false,
        )]
    }
}

mixer_item!(RotationItem);
