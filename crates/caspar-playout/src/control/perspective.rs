//! `RundownPerspectiveWidget.cpp`: `MIXER c-l MIPMAP` then
//! `MIXER c-l PERSPECTIVE`.

use super::mixer::{mixer_item, MixerItem};
use super::ItemBase;
use caspar_amcp::commands::{self as c, Corners};

/// The fields `PerspectiveCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct PerspectiveItem {
    pub base: ItemBase,
    pub upper_left_x: f32,
    pub upper_left_y: f32,
    pub upper_right_x: f32,
    pub upper_right_y: f32,
    pub lower_right_x: f32,
    pub lower_right_y: f32,
    pub lower_left_x: f32,
    pub lower_left_y: f32,
    pub transition_duration: i32,
    pub tween: String,
    pub trigger_on_next: bool,
    pub defer: bool,
    pub use_mipmap: bool,
}

impl MixerItem for PerspectiveItem {
    fn base(&self) -> &ItemBase {
        &self.base
    }

    fn trigger_on_next(&self) -> Option<bool> {
        Some(self.trigger_on_next)
    }

    fn play(&self, channel: i32) -> Vec<String> {
        let corners = Corners {
            upper_left: (self.upper_left_x, self.upper_left_y),
            upper_right: (self.upper_right_x, self.upper_right_y),
            lower_right: (self.lower_right_x, self.lower_right_y),
            lower_left: (self.lower_left_x, self.lower_left_y),
        };
        c::set_perspective_tween(
            channel,
            self.base.videolayer,
            corners,
            self.transition_duration,
            &self.tween,
            self.defer,
            self.use_mipmap,
        )
        .into()
    }

    fn stop(&self) -> Vec<String> {
        let corners = Corners {
            upper_left: (0.0, 0.0),
            upper_right: (1.0, 0.0),
            lower_right: (1.0, 1.0),
            lower_left: (0.0, 1.0),
        };
        c::set_perspective(
            self.base.channel,
            self.base.videolayer,
            corners,
            false,
            false,
        )
        .into()
    }
}

mixer_item!(PerspectiveItem);
