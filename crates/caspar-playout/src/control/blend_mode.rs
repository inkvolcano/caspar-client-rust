//! `RundownBlendModeWidget.cpp`: `MIXER c-l BLEND`.

use super::mixer::{mixer_item, MixerItem};
use super::ItemBase;
use caspar_amcp::commands as c;

/// The fields `BlendModeCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct BlendModeItem {
    /// State every command or item shares.
    pub base: ItemBase,
    /// Blend mode.
    pub blend_mode: String,
}

impl MixerItem for BlendModeItem {
    fn base(&self) -> &ItemBase {
        &self.base
    }

    fn play(&self, channel: i32) -> Vec<String> {
        vec![c::set_blend_mode(
            channel,
            self.base.videolayer,
            &self.blend_mode,
        )]
    }

    fn stop(&self) -> Vec<String> {
        vec![c::set_blend_mode(
            self.base.channel,
            self.base.videolayer,
            "Normal",
        )]
    }
}

mixer_item!(BlendModeItem);
