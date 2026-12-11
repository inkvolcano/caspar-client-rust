//! "Find in all rundowns": the search bar above the panes.
//!
//! A row matches when its label or its name contains the text, ignoring
//! case as Qt does. Matches are collected from every tab of the primary pane
//! and then of the secondary, each rundown top to bottom through its groups.

use caspar_rundown::{Effect, ItemId, RundownCommand};

use crate::tab::TabId;
use crate::workspace::{Out, PaneId, Workspace};

/// One match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchResult {
    /// The pane holding the tab.
    pub pane: PaneId,
    /// The tab holding the row.
    pub tab: TabId,
    /// The row that matched.
    pub item: ItemId,
}

/// How landing on a match changes the selection: the command
/// `QAbstractItemView::setCurrentIndex` takes from the modifiers held at
/// that moment (`QGuiApplication::keyboardModifiers`), because
/// `navigateToSearchResult`'s `setCurrentItem` has no event of its own. So
/// Enter, or a click on an arrow, with Shift or Ctrl held, selects as a
/// Shift- or Ctrl-click would (checked by oracle/rundown_search).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectionCommand {
    /// No modifier: the match is the only row selected (`ClearAndSelect`).
    #[default]
    ClearAndSelect,
    /// Ctrl held (Command on macOS): the match's selection flips, the other
    /// rows keep theirs (`Toggle`).
    Toggle,
    /// Shift held: the rows the last landing selected or flipped go back as
    /// they were and the match is selected (`SelectCurrent`: Qt's selection
    /// model keeps that last change apart until the next command without
    /// `Current`).
    SelectCurrent,
}

/// Qt's selection model as `setCurrentIndex` leaves it: the committed
/// ranges and the one change made since (`currentSelection` with its
/// `currentCommand`).
#[derive(Clone, Debug, PartialEq, Eq)]
struct LandedSelection {
    tab: TabId,
    committed: Vec<ItemId>,
    pending: ItemId,
    toggle: bool,
    /// What that made the selection: anything else changed it since.
    shown: Vec<ItemId>,
}

impl LandedSelection {
    fn apply(committed: &[ItemId], pending: ItemId, toggle: bool) -> Vec<ItemId> {
        let mut out: Vec<ItemId> = committed.to_vec();
        match out.iter().position(|&id| id == pending) {
            Some(at) if toggle => {
                out.remove(at);
            }
            Some(_) => {}
            None => out.push(pending),
        }
        out
    }
}

fn same_rows(a: &[ItemId], b: &[ItemId]) -> bool {
    a.len() == b.len() && a.iter().all(|id| b.contains(id))
}

/// The search bar's state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SearchState {
    text: String,
    results: Vec<SearchResult>,
    current: Option<usize>,
    count_label: String,
    landed: Option<LandedSelection>,
}

impl<C: RundownCommand> Workspace<C> {
    /// The text in the search field.
    pub fn search_text(&self) -> &str {
        &self.search.text
    }

    /// The matches of the last search.
    pub fn search_results(&self) -> &[SearchResult] {
        &self.search.results
    }

    /// The match the search stands on.
    pub fn search_current(&self) -> Option<usize> {
        self.search.current
    }

    /// The label beside the arrows: "2 of 5", "0 of 0", or nothing.
    pub fn search_count_label(&self) -> &str {
        &self.search.count_label
    }

    /// `searchTextChanged`: collect the matches and go to the first.
    pub fn search_text_changed(&mut self, text: &str) {
        self.search.text = text.to_string();
        self.search.results.clear();
        self.search.current = None;

        if text.is_empty() {
            self.search.count_label.clear();
            return;
        }

        let mut results = Vec::new();
        for pane in [PaneId::Primary, PaneId::Secondary] {
            for &id in self.pane_tabs(pane) {
                let Some(tab) = self.tabs.get(&id) else {
                    continue;
                };
                let tree = tab.rundown.tree();
                for item in tree.all() {
                    let row = tree.item(item);
                    if qtcompat::string::contains_case_insensitive(&row.label, text)
                        || qtcompat::string::contains_case_insensitive(&row.name, text)
                    {
                        results.push(SearchResult {
                            pane,
                            tab: id,
                            item,
                        });
                    }
                }
            }
        }
        self.search.results = results;

        if self.search.results.is_empty() {
            self.search.count_label = "0 of 0".to_string();
            return;
        }

        // Select first match.
        self.search.current = Some(0);
        self.navigate_to_search_result(0);
    }

    /// `searchNext`: Enter in the field and the down arrow; wraps.
    pub fn search_next(&mut self) {
        let count = self.search.results.len();
        if count == 0 {
            return;
        }
        let next = self
            .search
            .current
            .map_or(0, |current| (current + 1) % count);
        self.search.current = Some(next);
        self.navigate_to_search_result(next);
    }

    /// `searchPrev`: the up arrow; wraps.
    pub fn search_prev(&mut self) {
        let count = self.search.results.len();
        if count == 0 {
            return;
        }
        // An index of -1 (no current match) steps back to the one before
        // the last, as the original's arithmetic does.
        let previous = match self.search.current {
            Some(current) => (current + count - 1) % count,
            None => (count * 2 - 2) % count,
        };
        self.search.current = Some(previous);
        self.navigate_to_search_result(previous);
    }

    /// `hideSearch`: Escape in the field. The field is emptied and the
    /// keyboard focus goes back to the focused pane's rundown.
    pub fn hide_search(&mut self) {
        self.search = SearchState::default();
        if let Some(tab) = self.active_tab() {
            self.out.push(Out::FocusTree { tab });
        }
    }

    /// The panes changed: search again, as the original does while the
    /// field holds text.
    pub(crate) fn refresh_search(&mut self) {
        if !self.search.text.is_empty() {
            let text = self.search.text.clone();
            self.search_text_changed(&text);
        }
    }

    /// `navigateToSearchResult`: the match's pane takes the focus, its tab
    /// comes to the front, and its row becomes current and is scrolled to.
    /// A match whose tab or row has gone since the search is skipped.
    fn navigate_to_search_result(&mut self, index: usize) {
        let Some(&result) = self.search.results.get(index) else {
            return;
        };
        // It returns before the label when the tab has left its pane.
        if self.reveal_with(
            result.pane,
            result.tab,
            result.item,
            SelectionCommand::ClearAndSelect,
        ) {
            self.search.count_label = format!("{} of {}", index + 1, self.search.results.len());
        }
    }

    /// Brings a row to the operator: its pane, its tab, the row itself.
    /// Returns false when the tab is not in that pane any more.
    pub fn reveal(&mut self, pane: PaneId, tab: TabId, item: ItemId) -> bool {
        self.land(pane, tab, item, SelectionCommand::ClearAndSelect, false)
    }

    /// [`Workspace::reveal`] with the selection changed by `command`, as
    /// the original's `setCurrentItem` does with Shift or Ctrl held. A
    /// collapsed group around the row opens, as `scrollToItem` expands
    /// every parent of the row it scrolls to.
    ///
    /// This is the search bar's landing: the keyboard focus stays in the
    /// search field. `setFocusedPane` focuses the other pane's tree, but
    /// `navigateToSearchResult` ends with `searchLineEdit->setFocus()`, so
    /// no [`Out::FocusTree`] comes out of it.
    pub fn reveal_with(
        &mut self,
        pane: PaneId,
        tab: TabId,
        item: ItemId,
        command: SelectionCommand,
    ) -> bool {
        self.land(pane, tab, item, command, true)
    }

    fn land(
        &mut self,
        pane: PaneId,
        tab: TabId,
        item: ItemId,
        command: SelectionCommand,
        field_keeps_focus: bool,
    ) -> bool {
        // Verify the tab still exists in the pane.
        let Some(tab_index) = self.bar(pane).and_then(|bar| bar.index_of(tab)) else {
            return false;
        };
        // Switch pane if needed.
        if pane != self.focused {
            let mark = self.out.len();
            self.set_focused_pane(pane);
            if field_keeps_focus {
                let mut at = 0;
                self.out.retain(|out| {
                    at += 1;
                    at <= mark || !matches!(out, Out::FocusTree { .. })
                });
            }
        }
        // Switch tab if needed.
        self.set_current_index(pane, tab_index as i64);

        // Select and scroll to the item.
        if let Some(entry) = self.tabs.get_mut(&tab) {
            if entry.rundown.tree().contains(item) {
                let rundown = &mut entry.rundown;
                // In pick order, which Copy follows (`selectedItems()`).
                let now = rundown.selected_in_pick_order();
                // Where Qt's selection model stands: the last landing's
                // change kept apart, or, after anything else, a plain click
                // or arrow key's `ClearAndSelect` of the current row (the
                // usual case) or the rows as they are.
                let (committed, pending) = match self.search.landed.take() {
                    Some(landed) if landed.tab == tab && same_rows(&landed.shown, &now) => {
                        (landed.committed, Some((landed.pending, landed.toggle)))
                    }
                    _ => match rundown.current() {
                        Some(current) if now == [current] => (Vec::new(), Some((current, false))),
                        _ => (now, None),
                    },
                };
                let before = match pending {
                    Some((row, toggle)) => LandedSelection::apply(&committed, row, toggle),
                    None => committed.clone(),
                };
                let (committed, toggle) = match command {
                    SelectionCommand::ClearAndSelect => (Vec::new(), false),
                    SelectionCommand::Toggle => (before, true),
                    SelectionCommand::SelectCurrent => (committed, false),
                };
                let shown = LandedSelection::apply(&committed, item, toggle);
                rundown.select(Some(item), &shown);
                // `scrollToItem` opens the collapsed groups above the row.
                rundown.expand_parents(item);
                self.search.landed = Some(LandedSelection {
                    tab,
                    committed,
                    pending: item,
                    toggle,
                    shown,
                });
                self.out.push(Out::Rundown {
                    tab,
                    effect: Effect::ScrollTo {
                        item,
                        hint: caspar_rundown::ScrollHint::EnsureVisible,
                    },
                });
            }
        }
        true
    }
}
