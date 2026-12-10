//! `RundownKeyerWidget.cpp`: `MIXER c-l KEYER 1`, making the layer a key for
//! the layer above it.

use super::mixer::{mixer_item, MixerItem};
use super::ItemBase;
use caspar_amcp::commands as c;

/// The fields `KeyerCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyerItem {
    /// State every command or item shares.
    pub base: ItemBase,
    /// Whether the MIXER change waits for a `MIXER COMMIT`.
    pub defer: bool,
}

impl MixerItem for KeyerItem {
    fn base(&self) -> &ItemBase {
        &self.base
    }

    fn play(&self, channel: i32) -> Vec<String> {
        vec![c::set_keyer(channel, self.base.videolayer, 1, self.defer)]
    }

    fn stop(&self) -> Vec<String> {
        vec![c::set_keyer(
            self.base.channel,
            self.base.videolayer,
            0,
            false,
        )]
    }
}

mixer_item!(KeyerItem);
