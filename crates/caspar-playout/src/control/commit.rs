//! `RundownCommitWidget.cpp`: `MIXER c COMMIT`, which applies every deferred
//! mixer change on the channel at once.

use super::mixer::{mixer_item, Action, MixerItem};
use super::{Effect, ItemBase};
use crate::target::Targets;
use caspar_amcp::commands as c;

/// Commit carries nothing beyond the common fields.
#[derive(Debug, Clone, PartialEq)]
pub struct CommitItem {
    /// State every command or item shares.
    pub base: ItemBase,
}

impl MixerItem for CommitItem {
    fn base(&self) -> &ItemBase {
        &self.base
    }

    fn plays_on_load(&self) -> bool {
        false
    }

    fn play(&self, channel: i32) -> Vec<String> {
        vec![c::set_commit(channel)]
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

    // Each server, shadows included, commits its own preview channel
    // (nick's decision Q4c). The original sends each shadow the *item's
    // server's* preview channel, and dereferences a null model when the
    // item's server is unknown; known issue 8's sibling in
    // `RundownCommitWidget::executePlayPreview`.
    fn preview(&self, targets: &Targets) -> Vec<Effect> {
        targets
            .each_preview(|channel| vec![c::set_commit(channel)])
            .into_iter()
            .map(Effect::Send)
            .collect()
    }
}

mixer_item!(CommitItem);
