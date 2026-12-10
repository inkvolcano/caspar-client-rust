//! `RundownTimingBar`'s walk over the rundown: the total length and how much
//! is left from the selected row.
//!
//! The arithmetic for one item (`Common/RundownTiming`: clip length less
//! seek, a duration in frames or milliseconds) and the hard-out clock are in
//! `caspar-common`; what an item's own length is comes in as a function.

use crate::item::RundownCommand;
use crate::rundown::Rundown;
use crate::tree::ItemId;

/// One row that counts towards the rundown's length, in play order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimedItem {
    /// The row.
    pub item: ItemId,
    /// How long it plays, in seconds.
    pub seconds: f64,
}

/// What the timing bar shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Timing {
    /// The rows that count, in play order: the timed items of the live run
    /// sheet.
    pub items: Vec<TimedItem>,
    /// The length of each group as the sum of what is in it, for the group's
    /// own row. Groups that are disabled, or inside one, are not listed.
    pub group_lengths: Vec<(ItemId, f64)>,
    /// Total seconds.
    pub total_seconds: f64,
    /// From the selected row to the end.
    pub remaining_seconds: f64,
}

impl<C: RundownCommand> Rundown<C> {
    /// Walks the rundown. `item_seconds` gives the length of a row that is
    /// not a group (`RundownTimingBar::itemSeconds`).
    ///
    /// A disabled row, and everything in a disabled group, counts nothing. A
    /// group with a Duration typed counts as that duration, in milliseconds
    /// whatever the item setting, and what is in it is then not counted
    /// again; otherwise a group is the sum of what is in it.
    pub fn timing(&self, item_seconds: &dyn Fn(ItemId) -> f64) -> Timing {
        let mut timing = Timing::default();
        for &id in self.tree.top_level() {
            self.walk_timing(id, true, item_seconds, &mut timing);
        }
        timing.total_seconds = timing.items.iter().map(|timed| timed.seconds).sum();

        // From the selected row: the first timed row that is it, is inside it
        // (a group is selected), or holds it (it is inside a group counted by
        // its own Duration).
        timing.remaining_seconds = timing.total_seconds;
        if let Some(current) = self.current {
            let mut before = 0.0;
            for timed in &timing.items {
                if self.tree.is_self_or_ancestor(current, timed.item)
                    || self.tree.is_self_or_ancestor(timed.item, current)
                {
                    break;
                }
                before += timed.seconds;
            }
            timing.remaining_seconds = (timing.total_seconds - before).max(0.0);
        }
        timing
    }

    fn walk_timing(
        &self,
        id: ItemId,
        count_as_items: bool,
        item_seconds: &dyn Fn(ItemId) -> f64,
        timing: &mut Timing,
    ) -> f64 {
        let command = self.tree.command(id);
        if command.disabled() {
            return 0.0;
        }
        if !self.tree.is_group(id) {
            let seconds = item_seconds(id);
            if count_as_items {
                timing.items.push(TimedItem { item: id, seconds });
            }
            return seconds;
        }

        let planned = command.duration() as f64 / 1000.0;
        if planned > 0.0 && count_as_items {
            timing.items.push(TimedItem {
                item: id,
                seconds: planned,
            });
        }
        let mut sum = 0.0;
        for &child in self.tree.children(Some(id)) {
            sum += self.walk_timing(
                child,
                count_as_items && planned <= 0.0,
                item_seconds,
                timing,
            );
        }
        timing.group_lengths.push((id, sum));
        if planned > 0.0 {
            planned
        } else {
            sum
        }
    }
}
