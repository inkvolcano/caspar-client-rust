//! The search bar over every open rundown (`RundownWidget::searchTextChanged`,
//! `searchNext`, `searchPrev`).

use qtcompat::string::CaseInsensitiveNeedle;

use crate::model::{ItemId, Pane, RundownItem, TabId};

/// A row that matches, and where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchHit {
    /// The pane.
    pub pane: usize,
    /// The tab, by id: an index would name another rundown once a tab
    /// before it closes or moves (the original keeps the tab's pointer and
    /// checks it is still in the pane).
    pub tab: TabId,
    /// The row.
    pub item: ItemId,
}

/// Every row whose label or name contains the text, ignoring case: the first
/// pane's tabs, then the second's, each rundown top to bottom with a group's
/// rows after it.
pub fn find(panes: &[Pane], text: &str) -> Vec<SearchHit> {
    let mut hits = Vec::new();
    if text.is_empty() {
        return hits;
    }
    // Folded once for the whole walk: a keystroke looks at every row of
    // every tab (20,000 in the stress show).
    let needle = CaseInsensitiveNeedle::new(text);

    fn collect(
        items: &[RundownItem],
        needle: &CaseInsensitiveNeedle,
        pane: usize,
        tab: TabId,
        out: &mut Vec<SearchHit>,
    ) {
        for item in items {
            if needle.is_in(&item.label) || needle.is_in(&item.name) {
                out.push(SearchHit {
                    pane,
                    tab,
                    item: item.id,
                });
            }
            collect(item.children(), needle, pane, tab, out);
        }
    }

    for (pane_index, pane) in panes.iter().enumerate() {
        for tab in &pane.tabs {
            collect(&tab.items, &needle, pane_index, tab.id, &mut hits);
        }
    }
    hits
}

/// The search bar's state between keystrokes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SearchState {
    /// The search text.
    pub text: String,
    /// Every match, in order.
    pub hits: Vec<SearchHit>,
    /// The match landed on.
    pub current: Option<usize>,
    /// How many panes there were at the last search: opening or closing
    /// the split searches again (`splitView`, `closeSplitView`).
    pub panes: usize,
    /// The count label as last set: `navigateToSearchResult` writes it only
    /// once it has shown the match ([`SearchState::landed`]), so a match in
    /// a tab that has gone moves the index but not the label.
    pub label: String,
}

impl SearchState {
    /// The text changed: search again and land on the first hit.
    pub fn update(&mut self, panes: &[Pane]) -> Option<SearchHit> {
        self.panes = panes.len();
        self.hits = find(panes, &self.text);
        self.current = if self.hits.is_empty() { None } else { Some(0) };
        if self.text.is_empty() {
            self.label.clear();
        } else if self.hits.is_empty() {
            self.label = "0 of 0".to_string();
        }
        self.current.map(|i| self.hits[i])
    }

    /// Whether `hit`'s tab is still in its pane: the only check
    /// `navigateToSearchResult` makes before it shows a match.
    pub fn shown_in(panes: &[Pane], hit: &SearchHit) -> bool {
        panes
            .get(hit.pane)
            .is_some_and(|pane| pane.tabs.iter().any(|tab| tab.id == hit.tab))
    }

    /// The current match was shown: the label says which it is.
    pub fn landed(&mut self) {
        if let Some(i) = self.current {
            self.label = format!("{} of {}", i + 1, self.hits.len());
        }
    }

    #[allow(clippy::should_implement_trait)]
    /// Lands on the next match, wrapping.
    pub fn next(&mut self) -> Option<SearchHit> {
        if self.hits.is_empty() {
            return None;
        }
        let i = self.current.map_or(0, |c| (c + 1) % self.hits.len());
        self.current = Some(i);
        Some(self.hits[i])
    }

    /// Lands on the previous match, wrapping.
    pub fn prev(&mut self) -> Option<SearchHit> {
        if self.hits.is_empty() {
            return None;
        }
        let n = self.hits.len();
        let i = self.current.map_or(n - 1, |c| (c + n - 1) % n);
        self.current = Some(i);
        Some(self.hits[i])
    }

    /// The split opened or closed since the last search while the field
    /// holds text: search again, as the original's `splitView` and
    /// `closeSplitView` do, and land on the first hit. `None` otherwise.
    pub fn panes_changed(&mut self, panes: &[Pane]) -> Option<Option<SearchHit>> {
        if self.text.is_empty() || self.panes == panes.len() {
            return None;
        }
        Some(self.update(panes))
    }

    /// Escape: empty the field and forget the hits.
    pub fn clear(&mut self) {
        *self = SearchState::default();
    }

    /// "2 of 5", "0 of 0", or nothing with an empty field.
    pub fn count_label(&self) -> String {
        self.label.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Group, RundownTab};

    fn panes() -> Vec<Pane> {
        let mut a = RundownTab::new(1, "");
        let mut group = RundownItem::new(10, "GROUP", "Opening");
        group.group = Some(Group {
            expanded: false,
            notes: String::new(),
            children: vec![RundownItem::new(11, "MOVIE", "intro_LOOP")],
        });
        a.items = vec![RundownItem::new(1, "STILL", "Logo"), group];
        let mut b = RundownTab::new(2, "");
        let mut named = RundownItem::new(2, "MOVIE", "Clip");
        named.name = "loop_bg".into();
        b.items = vec![named];
        vec![
            Pane {
                tabs: vec![a],
                current: 0,
            },
            Pane {
                tabs: vec![b],
                current: 0,
            },
        ]
    }

    #[test]
    fn finds_labels_and_names_in_every_pane() {
        let hits = find(&panes(), "LoOp");
        assert_eq!(
            hits.iter().map(|h| (h.pane, h.item.0)).collect::<Vec<_>>(),
            [(0, 11), (1, 2)]
        );
        assert!(find(&panes(), "").is_empty());
    }

    #[test]
    fn next_and_prev_wrap() {
        let mut s = SearchState {
            text: "o".into(),
            ..Default::default()
        };
        let first = s.update(&panes()).unwrap();
        assert_eq!(first.item, ItemId(1));
        s.landed();
        assert_eq!(s.count_label(), "1 of 4");
        assert_eq!(s.prev().unwrap().item, ItemId(2));
        s.landed();
        assert_eq!(s.count_label(), "4 of 4");
        assert_eq!(s.next().unwrap().item, ItemId(1));

        s.text = "nothing".into();
        assert_eq!(s.update(&panes()), None);
        assert_eq!(s.count_label(), "0 of 0");
        s.clear();
        assert_eq!(s.count_label(), "");
    }

    /// `navigateToSearchResult` returns before the label and the field's
    /// focus when the match's tab has left its pane.
    #[test]
    fn a_match_whose_tab_has_gone_moves_the_index_not_the_label() {
        let mut s = SearchState {
            text: "o".into(),
            ..Default::default()
        };
        let mut shown = panes();
        let first = s.update(&shown).unwrap();
        assert!(SearchState::shown_in(&shown, &first));
        s.landed();
        assert_eq!(s.count_label(), "1 of 4");
        // The second match's tab closes.
        let second = s.hits[1];
        for pane in &mut shown {
            pane.tabs.retain(|t| t.id != second.tab);
        }
        let hit = s.next().unwrap();
        assert_eq!(hit, second);
        assert!(!SearchState::shown_in(&shown, &hit));
        assert_eq!(s.current, Some(1));
        assert_eq!(s.count_label(), "1 of 4");
    }
}
