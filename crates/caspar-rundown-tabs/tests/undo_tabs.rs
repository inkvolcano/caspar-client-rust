//! Undo across tabs (item 354): each rundown keeps its own `QUndoStack`, and
//! Edit > Undo/Redo act on the `QUndoGroup`'s active stack
//! ([`Workspace::undo_tab`]), whatever tab switches, splits, pane focus
//! changes and tab moves happen in between.
//!
//! Random sequences of tab operations, edits in the tab in front, and
//! Undo/Redo on the undo tab run against a per-tab model. After every
//! operation every tab's rundown must save the text its model says, and its
//! stack must have the model's count, index and labels: an Undo never
//! touches another tab.

use std::collections::BTreeMap;

use caspar_commands::item_types;
use caspar_rundown::{file, Place, TriggerBanks};
use caspar_rundown_tabs::clipboard::MemoryClipboard;
use caspar_rundown_tabs::{CommandCodec, PaneId, TabId, Workspace};
use proptest::prelude::*;

type W = Workspace<caspar_commands::Command>;

#[derive(Debug, Default, Clone)]
struct Model {
    steps: Vec<(String, String, String)>,
    index: usize,
}

impl Model {
    fn record(&mut self, label: &str, before: &str, after: &str) {
        if before == after {
            return;
        }
        self.steps.truncate(self.index);
        self.steps
            .push((label.to_string(), before.to_string(), after.to_string()));
        self.index = self.steps.len();
        // DEFAULT_UNDO_LIMIT
        if self.steps.len() > 50 {
            self.steps.remove(0);
            self.index -= 1;
        }
    }
}

#[derive(Clone, Debug)]
enum Op {
    NewTab,
    SelectTab(usize),
    NextTab,
    PreviousTab,
    Split,
    CloseSplit,
    Focus(bool),
    MoveToOtherPane(usize),
    MoveTab(usize, usize),
    /// Add Item in the tab in front of the focused pane.
    Insert(usize),
    /// Select the last row of the tab in front and remove it.
    RemoveLast,
    Undo,
    Redo,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        2 => Just(Op::NewTab),
        2 => (0usize..6).prop_map(Op::SelectTab),
        1 => Just(Op::NextTab),
        1 => Just(Op::PreviousTab),
        1 => Just(Op::Split),
        1 => Just(Op::CloseSplit),
        2 => any::<bool>().prop_map(Op::Focus),
        1 => (0usize..6).prop_map(Op::MoveToOtherPane),
        1 => (0usize..6, 0usize..6).prop_map(|(a, b)| Op::MoveTab(a, b)),
        4 => (0usize..item_types::ALL.len()).prop_map(Op::Insert),
        2 => Just(Op::RemoveLast),
        4 => Just(Op::Undo),
        2 => Just(Op::Redo),
    ]
}

struct Run {
    w: W,
    models: BTreeMap<TabId, Model>,
    /// What each tab's rundown must save now.
    texts: BTreeMap<TabId, String>,
}

impl Run {
    fn new() -> Self {
        let w = W::new(
            Box::new(CommandCodec),
            Box::new(MemoryClipboard::new()),
            TriggerBanks::default(),
        );
        let mut run = Run {
            w,
            models: BTreeMap::new(),
            texts: BTreeMap::new(),
        };
        run.adopt_new_tabs();
        run
    }

    fn text(&self, tab: TabId) -> String {
        self.w.tab(tab).unwrap().rundown.snapshot_xml()
    }

    fn adopt_new_tabs(&mut self) {
        let ids: Vec<TabId> = self.w.tabs().map(|t| t.id()).collect();
        for id in ids {
            if !self.texts.contains_key(&id) {
                let text = self.text(id);
                self.texts.insert(id, text);
                self.models.insert(id, Model::default());
            }
        }
    }

    fn pane(&self, second: bool) -> PaneId {
        if second && self.w.is_split() {
            PaneId::Secondary
        } else {
            PaneId::Primary
        }
    }

    fn step(&mut self, op: &Op) -> Result<(), TestCaseError> {
        match op {
            Op::NewTab => self.w.create_new_rundown(),
            Op::SelectTab(i) => {
                self.w.select_tab(*i);
            }
            Op::NextTab => self.w.next_tab(),
            Op::PreviousTab => self.w.previous_tab(),
            Op::Split => self.w.split_horizontal(),
            Op::CloseSplit => self.w.close_split_view(),
            Op::Focus(second) => {
                let pane = self.pane(*second);
                self.w.set_focused_pane(pane);
            }
            Op::MoveToOtherPane(i) => {
                let pane = self.w.focused_pane();
                self.w.move_tab_to_other_pane(pane, *i);
            }
            Op::MoveTab(a, b) => {
                let pane = self.w.focused_pane();
                let n = self.w.pane_tabs(pane).len();
                if n > 0 {
                    self.w.move_tab(pane, a % n, b % n);
                }
            }
            Op::Insert(t) => {
                if let Some(tab) = self.w.active_tab() {
                    let before = self.text(tab);
                    let item = file::new_item(item_types::ALL[*t]).unwrap();
                    self.w
                        .tab_mut(tab)
                        .unwrap()
                        .rundown
                        .insert_item(item, Place::AfterCurrent);
                    let after = self.text(tab);
                    self.models
                        .get_mut(&tab)
                        .unwrap()
                        .record("Add Item", &before, &after);
                    self.texts.insert(tab, after);
                }
            }
            Op::RemoveLast => {
                if let Some(tab) = self.w.active_tab() {
                    let before = self.text(tab);
                    let r = &mut self.w.tab_mut(tab).unwrap().rundown;
                    if let Some(&last) = r.tree().top_level().last() {
                        r.select(Some(last), &[last]);
                        r.remove_selected_items();
                    }
                    let after = self.text(tab);
                    self.models
                        .get_mut(&tab)
                        .unwrap()
                        .record("Remove Items", &before, &after);
                    self.texts.insert(tab, after);
                }
            }
            Op::Undo | Op::Redo => {
                if let Some(tab) = self.w.undo_tab() {
                    let model = self.models.get_mut(&tab).unwrap();
                    let expected = if matches!(op, Op::Undo) {
                        (model.index > 0).then(|| {
                            model.index -= 1;
                            model.steps[model.index].1.clone()
                        })
                    } else {
                        (model.index < model.steps.len()).then(|| {
                            model.index += 1;
                            model.steps[model.index - 1].2.clone()
                        })
                    };
                    let r = &mut self.w.tab_mut(tab).unwrap().rundown;
                    let did = if matches!(op, Op::Undo) {
                        r.undo()
                    } else {
                        r.redo()
                    };
                    prop_assert_eq!(did, expected.is_some());
                    if let Some(text) = expected {
                        self.texts.insert(tab, text);
                    }
                }
            }
        }
        self.w.take_out();
        self.adopt_new_tabs();
        self.check(op)
    }

    fn check(&self, op: &Op) -> Result<(), TestCaseError> {
        // The undo group always has a stack: a tab is never closed here.
        prop_assert!(self.w.undo_tab().is_some(), "no undo tab after {:?}", op);
        for tab in self.w.tabs() {
            let id = tab.id();
            prop_assert_eq!(
                &tab.rundown.snapshot_xml(),
                &self.texts[&id],
                "tab {:?} after {:?}",
                id,
                op
            );
            let stack = tab.rundown.undo_stack();
            let model = &self.models[&id];
            prop_assert_eq!(
                (stack.count(), stack.index(), stack.undo_text()),
                (
                    model.steps.len(),
                    model.index,
                    model
                        .index
                        .checked_sub(1)
                        .map(|i| model.steps[i].0.as_str())
                ),
                "tab {:?}'s stack after {:?}",
                id,
                op
            );
        }
        Ok(())
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: std::env::var("PROPTEST_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(256),
        ..ProptestConfig::default()
    })]

    #[test]
    fn undo_stays_in_its_tab(ops in prop::collection::vec(op(), 0..80)) {
        let mut run = Run::new();
        for op in &ops {
            run.step(op)?;
        }
    }
}

/// The case from caspar-undo.md: a split makes a new rundown, and its stack
/// becomes the group's active one even though the focus stays in the first
/// pane; Undo then acts on the new, empty rundown and leaves the edited one
/// alone, as in the original.
#[test]
fn after_a_split_undo_acts_on_the_new_rundown_not_the_focused_one() {
    let mut run = Run::new();
    run.step(&Op::Insert(0)).unwrap();
    let edited = run.w.active_tab().unwrap();
    run.step(&Op::Split).unwrap();
    assert_eq!(run.w.focused_pane(), PaneId::Primary);
    assert_ne!(run.w.undo_tab(), Some(edited));
    run.step(&Op::Undo).unwrap();
    assert_eq!(run.w.tab(edited).unwrap().rundown.undo_stack().index(), 1);
    // Focusing the first pane again gives Undo back to the edited rundown.
    run.step(&Op::Focus(true)).unwrap();
    run.step(&Op::Focus(false)).unwrap();
    assert_eq!(run.w.undo_tab(), Some(edited));
    run.step(&Op::Undo).unwrap();
    assert_eq!(run.w.tab(edited).unwrap().rundown.undo_stack().index(), 0);
}
