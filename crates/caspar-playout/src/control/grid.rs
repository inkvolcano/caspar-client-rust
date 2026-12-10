//! `RundownGridWidget.cpp`: `MIXER c GRID n`, which splits the channel into
//! an n-by-n grid of its first n*n layers.

use super::mixer::{mixer_item, Action, MixerItem};
use super::{Effect, ItemBase};
use crate::target::{Sent, Targets};
use caspar_amcp::commands as c;

/// The fields `GridCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct GridItem {
    /// State every command or item shares.
    pub base: ItemBase,
    /// Grid size.
    pub grid: i32,
    /// Transition duration, in frames.
    pub transition_duration: i32,
    /// Tween (easing curve) of the transition.
    pub tween: String,
    /// Whether the MIXER change waits for a `MIXER COMMIT`.
    pub defer: bool,
}

impl GridItem {
    fn clear_layers(&self) -> Vec<String> {
        (1..=self.grid * self.grid)
            .map(|layer| c::clear_mixer_videolayer(self.base.channel, layer))
            .collect()
    }
}

impl MixerItem for GridItem {
    fn base(&self) -> &ItemBase {
        &self.base
    }

    fn scheduled_duration(&self) -> i32 {
        0
    }

    fn play(&self, channel: i32) -> Vec<String> {
        vec![c::set_grid(
            channel,
            self.grid,
            self.transition_duration,
            &self.tween,
            self.defer,
        )]
    }

    // Grid has no executeStop; Stop and Clear clear the grid's layers.
    fn stop(&self) -> Vec<String> {
        Vec::new()
    }

    fn on_stop(&self) -> Action {
        Action::ClearVideolayer
    }

    fn stop_timer_connected(&self) -> bool {
        false
    }

    // Kept from the original: inside the shadow loop it clears through
    // `device`, the item's own server, not `deviceShadow`. So every connected
    // shadow makes the item's server clear its layers once more, and the
    // shadows themselves are never cleared. Where the item's server is
    // unknown the original dereferences null; this sends nothing.
    fn clear_videolayer(&self, targets: &Targets) -> Vec<Effect> {
        let mut effects = Vec::new();
        let Some(primary) = targets.primary.as_ref().filter(|d| d.connected) else {
            return effects;
        };
        let rounds = 1 + targets.shadows.iter().filter(|d| d.connected).count();
        for _ in 0..rounds {
            for command in self.clear_layers() {
                effects.push(Effect::Send(Sent {
                    device: primary.name.clone(),
                    command,
                }));
            }
        }
        effects
    }
}

mixer_item!(GridItem);
