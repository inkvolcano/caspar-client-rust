//! The row context menu's Auto-Loop submenu (`RundownTreeWidget`'s
//! `autoLoopEnableTriggered`, `autoLoopDelayPresetTriggered` and
//! `autoLoopDelayCustomTriggered`, and the part of
//! `customContextMenuRequested` that ticks the submenu).
//!
//! Every entry acts on the selected rows whose command has an auto-loop
//! (movie, still, template and group: `forEachSelectedAutoLoopCommand`), in
//! the order they were selected. The commands' own setters are used, as the
//! original calls them: no undo step is made. Each change is also reported
//! as an [`Effect`], because in the original the row's widget hears the
//! command's signal and starts or stops its `AutoLoopController`; here the
//! on-air layer does that.

use crate::effect::Effect;
use crate::item::RundownCommand;
use crate::rundown::Rundown;
use crate::tree::ItemId;

/// The delay the submenu and the Custom Delay dialog start from when no
/// selected row has an auto-loop (`int firstAutoLoopDelay = 5`).
pub const DEFAULT_DELAY: i32 = 5;

/// The Custom Delay dialog's range (`QInputDialog::getInt(..., 1, 3600, 1)`).
pub const CUSTOM_DELAY_RANGE: std::ops::RangeInclusive<i32> = 1..=3600;

impl<C: RundownCommand> Rundown<C> {
    /// The selected rows the Auto-Loop submenu acts on, in the order the
    /// rundown keeps its selection (rundown order).
    pub fn auto_loop_targets(&self) -> Vec<ItemId> {
        self.selected
            .iter()
            .copied()
            .filter(|&id| self.tree.contains(id) && self.tree.command(id).auto_loop().is_some())
            .collect()
    }

    /// What the submenu shows ticked: the first target's switch and delay.
    /// `None` hides the submenu (no target selected).
    pub fn selected_auto_loop(&self) -> Option<(bool, i32)> {
        self.auto_loop_targets()
            .first()
            .and_then(|&id| self.tree.command(id).auto_loop())
    }

    /// The value the Custom Delay dialog starts at: the first target's
    /// delay, or [`DEFAULT_DELAY`].
    pub fn custom_auto_loop_delay_seed(&self) -> i32 {
        self.selected_auto_loop()
            .map_or(DEFAULT_DELAY, |(_, delay)| delay)
    }

    /// Enable Auto-Loop: every target's switch is set to `enabled` (the
    /// entry's new checked state). Returns the rows changed.
    pub fn set_selected_auto_loop(&mut self, enabled: bool) -> Vec<ItemId> {
        let targets = self.auto_loop_targets();
        for &item in &targets {
            self.tree.command_mut(item).set_auto_loop(enabled);
            self.effects.push(Effect::AutoLoopChanged {
                item,
                auto_loop: enabled,
            });
        }
        targets
    }

    /// Every 5/10/30/60 seconds, and the Custom Delay dialog's OK: every
    /// target's delay is set to `seconds`. Returns the rows changed.
    pub fn set_selected_auto_loop_delay(&mut self, seconds: i32) -> Vec<ItemId> {
        let targets = self.auto_loop_targets();
        for &item in &targets {
            self.tree.command_mut(item).set_auto_loop_delay(seconds);
            self.effects
                .push(Effect::AutoLoopDelayChanged { item, seconds });
        }
        targets
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{new_item, CommandRundown};
    use crate::Place;

    fn rundown(types: &[&str]) -> (CommandRundown, Vec<ItemId>) {
        let mut r = CommandRundown::default();
        let ids = types
            .iter()
            .map(|t| r.insert_item(new_item(t).expect(t), Place::AfterCurrent))
            .collect();
        r.take_effects();
        (r, ids)
    }

    #[test]
    fn targets_are_movie_still_template_and_group() {
        let (mut r, ids) = rundown(&["MOVIE", "AUDIO", "TEMPLATE", "STILL", "SEPARATOR"]);
        r.select(Some(ids[3]), &[ids[3], ids[1], ids[0], ids[4], ids[2]]);
        assert_eq!(r.auto_loop_targets(), vec![ids[0], ids[2], ids[3]]);

        let (mut r, ids) = rundown(&["GROUP"]);
        r.select(Some(ids[0]), &[ids[0]]);
        assert_eq!(r.auto_loop_targets(), vec![ids[0]]);
    }

    #[test]
    fn no_target_hides_the_submenu_and_seeds_five() {
        let (mut r, ids) = rundown(&["AUDIO", "MOVIE"]);
        r.select(Some(ids[0]), &[ids[0]]);
        assert_eq!(r.selected_auto_loop(), None);
        assert_eq!(r.custom_auto_loop_delay_seed(), DEFAULT_DELAY);
        assert!(r.set_selected_auto_loop(true).is_empty());
        assert!(r.take_effects().is_empty());
        assert_eq!(r.tree().command(ids[1]).auto_loop(), Some((false, 5)));
    }

    #[test]
    fn enable_and_delay_reach_every_target_and_report_each() {
        let (mut r, ids) = rundown(&["STILL", "AUDIO", "MOVIE"]);
        r.select(Some(ids[2]), &[ids[2], ids[1], ids[0]]);
        assert_eq!(r.set_selected_auto_loop(true), vec![ids[0], ids[2]]);
        assert_eq!(r.set_selected_auto_loop_delay(30), vec![ids[0], ids[2]]);
        assert_eq!(
            r.take_effects(),
            vec![
                Effect::AutoLoopChanged {
                    item: ids[0],
                    auto_loop: true
                },
                Effect::AutoLoopChanged {
                    item: ids[2],
                    auto_loop: true
                },
                Effect::AutoLoopDelayChanged {
                    item: ids[0],
                    seconds: 30
                },
                Effect::AutoLoopDelayChanged {
                    item: ids[2],
                    seconds: 30
                },
            ]
        );
        assert_eq!(r.tree().command(ids[0]).auto_loop(), Some((true, 30)));
        assert_eq!(r.tree().command(ids[2]).auto_loop(), Some((true, 30)));
        assert_eq!(r.tree().command(ids[1]).auto_loop(), None);
        assert_eq!(r.selected_auto_loop(), Some((true, 30)));
        assert_eq!(r.custom_auto_loop_delay_seed(), 30);
    }

    #[test]
    fn the_first_target_in_the_rundown_decides_the_ticks() {
        let (mut r, ids) = rundown(&["MOVIE", "TEMPLATE"]);
        r.select(Some(ids[1]), &[ids[1]]);
        r.set_selected_auto_loop_delay(60);
        r.select(Some(ids[1]), &[ids[1], ids[0]]);
        assert_eq!(r.selected_auto_loop(), Some((false, 5)));
        r.select(Some(ids[1]), &[ids[1]]);
        assert_eq!(r.selected_auto_loop(), Some((false, 60)));
    }
}
