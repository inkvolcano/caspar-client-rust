//! `QTabWidget`'s bookkeeping: the tabs of one pane, which is current, and
//! when `currentChanged` is emitted.
//!
//! `RundownWidget` decides which rundown is active inside its
//! `currentChanged` handler, so the port has to announce a change exactly
//! where Qt does: when the first tab is added, when the index is set to a
//! different one, and when a tab at or before the current one is removed.
//! Moving a tab keeps it current without an announcement.

use crate::tab::TabId;

/// What `currentChanged(int)` carried, when it was emitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Changed {
    /// Not emitted.
    No,
    /// `currentChanged(index)`.
    To(usize),
    /// `currentChanged(-1)`: the last tab went.
    ToNone,
}

/// The tabs of one pane, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabBar {
    tabs: Vec<TabId>,
    current: Option<usize>,
}

impl TabBar {
    /// A pane with no tabs.
    pub fn new() -> Self {
        Self::default()
    }

    /// `count()`.
    pub fn count(&self) -> usize {
        self.tabs.len()
    }

    /// The tabs in the order they are shown.
    pub fn tabs(&self) -> &[TabId] {
        &self.tabs
    }

    /// `currentIndex()`; `None` is Qt's -1.
    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    /// `currentWidget()`.
    pub fn current(&self) -> Option<TabId> {
        self.current.and_then(|index| self.tabs.get(index).copied())
    }

    /// `widget(index)`.
    pub fn tab(&self, index: usize) -> Option<TabId> {
        self.tabs.get(index).copied()
    }

    /// `indexOf(widget)`.
    pub fn index_of(&self, tab: TabId) -> Option<usize> {
        self.tabs.iter().position(|&t| t == tab)
    }

    /// `addTab`: at the end. The first tab of an empty bar becomes current.
    pub fn add(&mut self, tab: TabId) -> (usize, Changed) {
        self.tabs.push(tab);
        let index = self.tabs.len() - 1;
        if self.tabs.len() == 1 {
            self.current = Some(0);
            (index, Changed::To(0))
        } else {
            (index, Changed::No)
        }
    }

    /// `setCurrentIndex`: an index that is already current, or that names no
    /// tab (Qt is handed -1 by "select tab 0"), changes nothing.
    pub fn set_current(&mut self, index: i64) -> Changed {
        let Ok(index) = usize::try_from(index) else {
            return Changed::No;
        };
        if index >= self.tabs.len() || self.current == Some(index) {
            return Changed::No;
        }
        self.current = Some(index);
        Changed::To(index)
    }

    /// `removeTab` (and deleting the tab's widget). Removing the current tab
    /// makes the one to its right current, or the new last one
    /// (`QTabBar::SelectRightTab`, the default). Removing a tab before the
    /// current one shifts the current index, which Qt announces too.
    pub fn remove(&mut self, index: usize) -> Changed {
        if index >= self.tabs.len() {
            return Changed::No;
        }
        self.tabs.remove(index);
        match self.current {
            Some(current) if current == index => {
                if self.tabs.is_empty() {
                    self.current = None;
                    Changed::ToNone
                } else {
                    let new = index.min(self.tabs.len() - 1);
                    self.current = Some(new);
                    Changed::To(new)
                }
            }
            Some(current) if index < current => {
                self.current = Some(current - 1);
                Changed::To(current - 1)
            }
            _ => Changed::No,
        }
    }

    /// `QTabBar::moveTab`: the tab that was current stays current, silently.
    pub fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.tabs.len() || to >= self.tabs.len() || from == to {
            return;
        }
        let current = self.current();
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.current = current.and_then(|tab| self.index_of(tab));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(n: u64) -> TabBar {
        let mut bar = TabBar::new();
        for i in 0..n {
            bar.add(TabId(i));
        }
        bar
    }

    #[test]
    fn the_first_tab_becomes_current_and_later_ones_do_not() {
        let mut bar = TabBar::new();
        assert_eq!(bar.add(TabId(7)), (0, Changed::To(0)));
        assert_eq!(bar.add(TabId(8)), (1, Changed::No));
        assert_eq!(bar.current(), Some(TabId(7)));
    }

    #[test]
    fn setting_the_current_index() {
        let mut bar = bar(3);
        assert_eq!(bar.set_current(0), Changed::No);
        assert_eq!(bar.set_current(2), Changed::To(2));
        assert_eq!(bar.set_current(3), Changed::No);
        assert_eq!(bar.set_current(-1), Changed::No);
        assert_eq!(bar.current_index(), Some(2));
    }

    #[test]
    fn removing_the_current_tab_selects_the_one_to_its_right() {
        let mut bar = bar(3);
        bar.set_current(1);
        assert_eq!(bar.remove(1), Changed::To(1));
        assert_eq!(bar.current(), Some(TabId(2)));
        // The last one: the new last.
        assert_eq!(bar.remove(1), Changed::To(0));
        assert_eq!(bar.current(), Some(TabId(0)));
        assert_eq!(bar.remove(0), Changed::ToNone);
        assert_eq!(bar.current_index(), None);
    }

    #[test]
    fn removing_a_tab_before_the_current_one_announces_the_new_index() {
        let mut bar = bar(3);
        bar.set_current(2);
        assert_eq!(bar.remove(0), Changed::To(1));
        assert_eq!(bar.current(), Some(TabId(2)));
        // After the current one: nothing.
        let mut bar = self::bar(3);
        assert_eq!(bar.remove(2), Changed::No);
        assert_eq!(bar.current(), Some(TabId(0)));
    }

    #[test]
    fn moving_keeps_the_current_tab() {
        let mut bar = bar(4);
        bar.set_current(1);
        bar.move_tab(1, 3);
        assert_eq!(bar.tabs(), &[TabId(0), TabId(2), TabId(3), TabId(1)]);
        assert_eq!(bar.current(), Some(TabId(1)));
        bar.move_tab(0, 3);
        assert_eq!(bar.current(), Some(TabId(1)));
        assert_eq!(bar.current_index(), Some(2));
    }
}
