//! `RundownGridWidget.cpp`: `MIXER c GRID n`, which splits the channel into
//! an n-by-n grid of its first n*n layers.

use super::mixer::{mixer_item, Action, MixerItem};
use super::{Effect, ItemBase};
use crate::target::Targets;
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

    // Every connected server, shadows included, clears the grid's layers
    // (nick's decision Q4b). The original clears through `device`, the
    // item's own server, inside the shadow loop: the item's server cleared
    // once more per connected shadow and the shadows never (known issue 8).
    fn clear_videolayer(&self, targets: &Targets) -> Vec<Effect> {
        targets
            .each(|_| self.clear_layers())
            .into_iter()
            .map(Effect::Send)
            .collect()
    }
}

mixer_item!(GridItem);
