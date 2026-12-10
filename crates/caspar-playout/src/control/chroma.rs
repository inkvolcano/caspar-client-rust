//! `RundownChromaWidget.cpp`: `MIXER c-l CHROMA`.

use super::mixer::{mixer_item, MixerItem};
use super::ItemBase;
use caspar_amcp::commands as c;

/// The fields `ChromaCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct ChromaItem {
    pub base: ItemBase,
    pub key: String,
    pub threshold: f32,
    pub spread: f32,
    pub spill: f32,
}

impl MixerItem for ChromaItem {
    fn base(&self) -> &ItemBase {
        &self.base
    }

    fn play(&self, channel: i32) -> Vec<String> {
        vec![c::set_chroma(
            channel,
            self.base.videolayer,
            &self.key,
            self.threshold,
            self.spread,
            self.spill,
        )]
    }

    fn stop(&self) -> Vec<String> {
        vec![c::set_chroma(
            self.base.channel,
            self.base.videolayer,
            "None",
            0.0,
            0.0,
            0.0,
        )]
    }
}

mixer_item!(ChromaItem);
