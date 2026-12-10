//! `RundownCommitWidget.cpp`: `MIXER c COMMIT`, which applies every deferred
//! mixer change on the channel at once.

use super::mixer::{mixer_item, Action, MixerItem};
use super::{Effect, ItemBase};
use crate::target::{Sent, Targets};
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

    // Kept from the original: a shadow with a preview channel is sent the
    // *item's server's* preview channel, not its own. Where the item's server
    // is unknown the original dereferences a null model; this sends nothing
    // to the shadows instead.
    fn preview(&self, targets: &Targets) -> Vec<Effect> {
        let mut effects = Vec::new();
        let Some(primary) = targets.primary.as_ref() else {
            return effects;
        };
        if primary.preview_channel > 0 && primary.connected {
            effects.push(Effect::Send(Sent {
                device: primary.name.clone(),
                command: c::set_commit(primary.preview_channel),
            }));
        }
        for shadow in targets.shadows.iter() {
            if shadow.preview_channel > 0 && shadow.connected {
                effects.push(Effect::Send(Sent {
                    device: shadow.name.clone(),
                    command: c::set_commit(primary.preview_channel),
                }));
            }
        }
        effects
    }
}

mixer_item!(CommitItem);
