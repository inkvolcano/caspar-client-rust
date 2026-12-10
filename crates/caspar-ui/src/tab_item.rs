//! A rundown row named for the whole window (item 322).
//!
//! A [`caspar_rundown::ItemId`] names a row of *one* rundown: every tab
//! counts its rows from 1, so the same number names a row in each open tab.
//! Reviews kept finding a bare id kept past one tab's call (a queued
//! playout, a frozen badge, a tally, a hover image) and then looked up in
//! whatever tab was in front by then.
//!
//! The rule in caspar-ui: anything that outlives one call into one tab (a
//! field, a map key, a queued message, a value returned to the window)
//! names a row with a [`TabItem`]. A bare `ItemId` stays inside one
//! rundown's call, or inside a map that is itself keyed by tab
//! (`HashMap<TabId, HashMap<ItemId, _>>`). Mixing tabs is then a type error:
//! a `TabItem` cannot be handed to a function that wants an `ItemId` of the
//! active tab without saying which tab it belongs to.

use caspar_rundown::ItemId;
use caspar_rundown_tabs::TabId;

/// One row of one open rundown tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TabItem {
    /// The tab the row is in.
    pub tab: TabId,
    /// The row, within that tab's rundown.
    pub item: ItemId,
}

impl TabItem {
    /// The row `item` of tab `tab`.
    pub fn new(tab: TabId, item: ItemId) -> Self {
        TabItem { tab, item }
    }

    /// The row, when it is in `tab`; `None` for a row of another tab. This
    /// is the only way from a `TabItem` back to a bare id for a given tab.
    pub fn in_tab(self, tab: TabId) -> Option<ItemId> {
        (self.tab == tab).then_some(self.item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_of_one_tab_is_not_a_row_of_another() {
        let rows: Vec<ItemId> = {
            let mut r: caspar_rundown::Rundown<caspar_rundown::BasicCommand> =
                caspar_rundown::Rundown::default();
            (0..1)
                .map(|_| {
                    r.insert_item(
                        caspar_rundown::Item::new("STILL", "a", "a", "", Default::default()),
                        caspar_rundown::Place::AfterCurrent,
                    )
                })
                .collect()
        };
        let at = TabItem::new(TabId(1), rows[0]);
        assert_eq!(at.in_tab(TabId(1)), Some(rows[0]));
        assert_eq!(at.in_tab(TabId(2)), None);
        assert_ne!(at, TabItem::new(TabId(2), rows[0]));
    }
}
