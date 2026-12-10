//! `RundownResetWidget.cpp`: `MIXER c-l CLEAR`, every mixer property on the
//! layer back to its default.

use super::mixer::{mixer_item, Action, MixerItem};
use super::ItemBase;
use caspar_amcp::commands as c;

/// Reset carries nothing beyond the common fields.
#[derive(Debug, Clone, PartialEq)]
pub struct ResetItem {
    /// State every command or item shares.
    pub base: ItemBase,
}

impl MixerItem for ResetItem {
    fn base(&self) -> &ItemBase {
        &self.base
    }

    fn plays_on_load(&self) -> bool {
        false
    }

    fn scheduled_duration(&self) -> i32 {
        0
    }

    fn play(&self, channel: i32) -> Vec<String> {
        vec![c::set_reset(channel, self.base.videolayer)]
    }

    fn has_preview(&self) -> bool {
        false
    }

    // executeStop only cancels the timers.
    fn stop(&self) -> Vec<String> {
        Vec::new()
    }

    fn on_clear_videolayer(&self) -> Action {
        Action::Stop
    }

    fn on_clear_channel(&self) -> Action {
        Action::Stop
    }
}

mixer_item!(ResetItem);
