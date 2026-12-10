//! The tab bars: what closing a tab does, and the tab's own context menu
//! (`RundownWidget::setupTabWidget`).

/// What the close button on a tab does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseEffect {
    /// The last tab of either pane in split view closes the split instead.
    CloseSplit,
    /// The last rundown of all stays open.
    Nothing,
    /// The model closes the rundown, asking to save it first if needed.
    CloseTab,
}

/// What closing a tab does, given the split, the pane's tabs and all tabs.
pub fn close_effect(split: bool, tabs_in_pane: usize, total_tabs: usize) -> CloseEffect {
    if split && tabs_in_pane <= 1 {
        return CloseEffect::CloseSplit;
    }
    if total_tabs <= 1 {
        return CloseEffect::Nothing;
    }
    CloseEffect::CloseTab
}

/// The tab's context menu: Move Left, Move Right, Move to Other Pane, each
/// only where it applies. Empty shows no menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TabMenu {
    /// Move Left is offered.
    pub move_left: bool,
    /// Move Right is offered.
    pub move_right: bool,
    /// Move to Other Pane is offered.
    pub move_to_other_pane: bool,
}

/// The menu for tab `index` of `tab_count`.
pub fn tab_menu(index: usize, tab_count: usize, split: bool) -> TabMenu {
    TabMenu {
        move_left: tab_count > 1 && index > 0,
        move_right: tab_count > 1 && index + 1 < tab_count,
        move_to_other_pane: split,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: panel-rundown/tab-close-buttons
    #[test]
    fn closing() {
        assert_eq!(close_effect(true, 1, 3), CloseEffect::CloseSplit);
        assert_eq!(close_effect(false, 1, 1), CloseEffect::Nothing);
        assert_eq!(close_effect(false, 2, 2), CloseEffect::CloseTab);
        assert_eq!(close_effect(true, 2, 3), CloseEffect::CloseTab);
    }

    #[test]
    fn tab_menus() {
        assert_eq!(tab_menu(0, 1, false), TabMenu::default());
        assert_eq!(
            tab_menu(0, 3, true),
            TabMenu {
                move_left: false,
                move_right: true,
                move_to_other_pane: true
            }
        );
        assert!(tab_menu(2, 3, false).move_left);
        assert!(!tab_menu(2, 3, false).move_right);
    }
}
