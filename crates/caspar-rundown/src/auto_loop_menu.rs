//! The row context menu's Auto-Loop submenu (`RundownTreeWidget`'s
//! `autoLoopEnableTriggered`, `autoLoopDelayPresetTriggered` and
//! `autoLoopDelayCustomTriggered`, and the part of
//! `customContextMenuRequested` that ticks the submenu).
//!
//! Every entry acts on the selected rows whose command has an auto-loop
//! (movie, still, template and group: `forEachSelectedAutoLoopCommand`), in
//! the order they were selected ([`Rundown::selected_in_pick_order`]). The commands' own setters are used, as the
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
    /// operator picked them: `forEachSelectedAutoLoopCommand` walks
    /// `selectedItems()`, so the submenu's ticks and the Custom Delay seed
    /// come from the first row picked, not the topmost one.
    pub fn auto_loop_targets(&self) -> Vec<ItemId> {
        self.selection_order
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

    /// One row's switch, as the Inspector's Auto-Loop box sets it
    /// (`setAutoLoop` and the widget's `autoLoopChanged`). Nothing happens
    /// for a row without an auto-loop. Returns whether the row has one.
    ///
    /// Reported on every call, as the C++ command emits `autoLoopChanged`
    /// on every call: switching on a row whose box is already ticked but
    /// whose loop was stopped (Stop, Clear, a file opened with the box on)
    /// starts its loop, and one whose loop is counting down starts the
    /// countdown over (`restartCountdown`, in caspar-onair `Player`).
    pub fn set_item_auto_loop(&mut self, item: ItemId, enabled: bool) -> bool {
        if self.auto_loop_of(item).is_none() {
            return false;
        }
        self.tree.command_mut(item).set_auto_loop(enabled);
        self.effects.push(Effect::AutoLoopChanged {
            item,
            auto_loop: enabled,
        });
        true
    }

    /// One row's delay, as the Inspector's Auto-Loop delay sets it
    /// (`setAutoLoopDelay` and `autoLoopDelayChanged`).
    pub fn set_item_auto_loop_delay(&mut self, item: ItemId, seconds: i32) -> bool {
        if self.auto_loop_of(item).is_none() {
            return false;
        }
        self.tree.command_mut(item).set_auto_loop_delay(seconds);
        self.effects
            .push(Effect::AutoLoopDelayChanged { item, seconds });
        true
    }

    fn auto_loop_of(&self, item: ItemId) -> Option<(bool, i32)> {
        if !self.tree.contains(item) {
            return None;
        }
        self.tree.command(item).auto_loop()
    }

    /// Enable Auto-Loop: every target's switch is set to `enabled` (the
    /// entry's new checked state). Returns the rows changed.
    pub fn set_selected_auto_loop(&mut self, enabled: bool) -> Vec<ItemId> {
        let targets = self.auto_loop_targets();
        for &item in &targets {
            self.set_item_auto_loop(item, enabled);
        }
        targets
    }

    /// Every 5/10/30/60 seconds, and the Custom Delay dialog's OK: every
    /// target's delay is set to `seconds`. Returns the rows changed.
    pub fn set_selected_auto_loop_delay(&mut self, seconds: i32) -> Vec<ItemId> {
        let targets = self.auto_loop_targets();
        for &item in &targets {
            self.set_item_auto_loop_delay(item, seconds);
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
        // In pick order, as `forEachSelectedAutoLoopCommand` walks
        // `selectedItems()`.
        assert_eq!(r.auto_loop_targets(), vec![ids[3], ids[0], ids[2]]);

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
        assert_eq!(r.set_selected_auto_loop(true), vec![ids[2], ids[0]]);
        assert_eq!(r.set_selected_auto_loop_delay(30), vec![ids[2], ids[0]]);
        assert_eq!(
            r.take_effects(),
            vec![
                Effect::AutoLoopChanged {
                    item: ids[2],
                    auto_loop: true
                },
                Effect::AutoLoopChanged {
                    item: ids[0],
                    auto_loop: true
                },
                Effect::AutoLoopDelayChanged {
                    item: ids[2],
                    seconds: 30
                },
                Effect::AutoLoopDelayChanged {
                    item: ids[0],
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
    fn ticks_and_custom_seed_come_from_the_first_row_picked() {
        // RundownTreeWidget.cpp: the submenu ticks and the Custom Delay seed
        // take the first of `selectedItems()`, the row picked first, even
        // when a row above it was picked later.
        let (mut r, ids) = rundown(&["MOVIE", "STILL"]);
        assert!(r.set_item_auto_loop_delay(ids[0], 60));
        assert!(r.set_item_auto_loop_delay(ids[1], 30));
        r.take_effects();
        r.select(Some(ids[0]), &[ids[1], ids[0]]);
        assert_eq!(r.selected_auto_loop(), Some((false, 30)));
        assert_eq!(r.custom_auto_loop_delay_seed(), 30);
        r.select(Some(ids[1]), &[ids[0], ids[1]]);
        assert_eq!(r.custom_auto_loop_delay_seed(), 60);
    }

    #[test]
    fn one_row_is_set_and_reported_and_others_are_left_alone() {
        let (mut r, ids) = rundown(&["TEMPLATE", "AUDIO"]);
        assert!(r.set_item_auto_loop(ids[0], true));
        assert!(r.set_item_auto_loop_delay(ids[0], 12));
        assert!(!r.set_item_auto_loop(ids[1], true));
        assert_eq!(r.tree().command(ids[0]).auto_loop(), Some((true, 12)));
        assert_eq!(
            r.take_effects(),
            vec![
                Effect::AutoLoopChanged {
                    item: ids[0],
                    auto_loop: true
                },
                Effect::AutoLoopDelayChanged {
                    item: ids[0],
                    seconds: 12
                },
            ]
        );
    }

    #[test]
    fn the_first_target_picked_decides_the_ticks() {
        let (mut r, ids) = rundown(&["MOVIE", "TEMPLATE"]);
        r.select(Some(ids[1]), &[ids[1]]);
        r.set_selected_auto_loop_delay(60);
        r.select(Some(ids[1]), &[ids[1], ids[0]]);
        assert_eq!(r.selected_auto_loop(), Some((false, 60)));
        r.select(Some(ids[1]), &[ids[0], ids[1]]);
        assert_eq!(r.selected_auto_loop(), Some((false, 5)));
        r.select(Some(ids[1]), &[ids[1]]);
        assert_eq!(r.selected_auto_loop(), Some((false, 60)));
    }
}
