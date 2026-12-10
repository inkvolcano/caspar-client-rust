//! A [`Layout`] as an `egui_dock` tree.
//!
//! Qt lays a column out with fixed heights, stretch factors and spacers;
//! `egui_dock` only has binary splits with a fraction each and no empty space.
//! So the column is first turned into weights ([`plan`]): fixed panels weigh
//! their height, expanding panels share what is left of a reference height, and
//! when nothing expands, the spare height a Qt spacer would have kept goes to
//! the panel above the spacer instead. Then the n-way splits are folded into
//! binary ones ([`to_dock_state`]).

use eframe::egui;
use std::collections::BTreeMap;

use egui_dock::{DockState, Node, NodeIndex, Split, SurfaceIndex};

use crate::layout::{ColumnContent, ColumnItem, CompoundRow, Layout, PanelSlot};
use caspar_common::panel_registry;

/// Draws `add` (a panel's ≡ menu button) at the right end of the dock tab
/// bar above the tab body `ui` is drawing in, where the original's
/// `QTabWidget::setCornerWidget` puts it. Panels whose title is the dock tab
/// use this instead of a header row of their own, so the window shows one
/// header per panel, as Qt does (item 183).
///
/// The tab bar is found from the body: it sits right above the body's clip
/// rect, [`crate::theme::tab_bar_height`] tall.
pub fn tab_bar_corner(ui: &egui::Ui, id: egui::Id, add: impl FnOnce(&mut egui::Ui)) {
    const BUTTON: f32 = 22.0;
    let style = ui.ctx().global_style();
    let bar = crate::theme::tab_bar_height(&style);
    // The body's clip rect is the whole tab body, margins included.
    let body = ui.clip_rect();
    let bar_top = body.top() - bar;
    let right = body.right() - 2.0;
    let pos = egui::pos2(right, bar_top + ((bar - BUTTON) / 2.0).max(0.0));
    egui::Area::new(id)
        .order(egui::Order::Middle)
        .pivot(egui::Align2::RIGHT_TOP)
        .fixed_pos(pos)
        .constrain(false)
        .show(ui.ctx(), |ui| {
            ui.spacing_mut().button_padding = egui::vec2(6.0, 1.0);
            ui.spacing_mut().interact_size.y = BUTTON;
            add(ui);
        });
}

/// What a dock tab shows.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    /// A panel by its registry id.
    Panel(String),
    /// The main column: the rundown.
    Rundown,
    /// The main column in Simple Mode: the button grid.
    SimpleMode,
    /// A side column left empty (`ShowEmptyPanels`), by column name.
    EmptyColumn(String),
    /// An empty cell of a spanned column.
    Spacer(usize),
}

/// A layout as nested weighted splits.
#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    /// One panel.
    Leaf(Tab),
    /// `horizontal`: side by side; otherwise stacked top to bottom.
    Split {
        /// Side by side (true) or stacked.
        horizontal: bool,
        /// The parts and their weights.
        parts: Vec<(f32, Plan)>,
    },
}

/// A panel that neither has a height nor expands keeps its own size hint in
/// Qt. These are those sizes, tab header included, for the panels whose
/// registry entry has no default height.
const NATURAL_HEIGHT: f32 = 150.0;

fn natural_height(id: &str) -> f32 {
    match id {
        "StatusBar" => 50.0,
        "Duration" => 70.0,
        "TriggerBanks" => 110.0,
        "ServerStatus" => 120.0,
        _ => NATURAL_HEIGHT,
    }
}

fn slot_height(slot: &PanelSlot) -> Option<f32> {
    if slot.expands {
        return None;
    }
    let h = slot.height.map(|h| h as f32).unwrap_or_else(|| {
        let d = panel_registry::default_height(&slot.id);
        if d > 0 {
            d as f32
        } else {
            natural_height(&slot.id)
        }
    });
    Some(h.max(slot.min_height.unwrap_or(0) as f32))
}

/// Weights of one column of panels, `reference` pixels tall.
fn stack(items: &[ColumnItem], reference: f32, spacer: &mut usize) -> Plan {
    let mut parts: Vec<(Option<f32>, Tab)> = Vec::new();
    // Index of the panel each spacer's height goes to.
    let mut stretch_owner: Option<usize> = None;
    for item in items {
        match item {
            ColumnItem::Panel(slot) => parts.push((slot_height(slot), Tab::Panel(slot.id.clone()))),
            ColumnItem::Stretch => {
                if stretch_owner.is_none() {
                    // The panel above, or the first one below when it is on top.
                    stretch_owner = Some(parts.len().saturating_sub(1));
                }
            }
        }
    }
    if parts.is_empty() {
        *spacer += 1;
        return Plan::Leaf(Tab::Spacer(*spacer));
    }
    let fixed: f32 = parts.iter().filter_map(|(h, _)| *h).sum();
    let spare = (reference - fixed).max(0.0);
    let expanding = parts.iter().filter(|(h, _)| h.is_none()).count();
    let mut weights: Vec<f32> = parts.iter().map(|(h, _)| h.unwrap_or(0.0)).collect();
    if expanding > 0 {
        let share = (spare / expanding as f32).max(NATURAL_HEIGHT);
        for (w, (h, _)) in weights.iter_mut().zip(&parts) {
            if h.is_none() {
                *w = share;
            }
        }
    } else if let Some(owner) = stretch_owner {
        weights[owner] += spare;
    }
    let tabs: Vec<Tab> = parts.into_iter().map(|(_, t)| t).collect();
    if tabs.len() == 1 {
        return Plan::Leaf(tabs.into_iter().next().unwrap_or(Tab::Spacer(0)));
    }
    Plan::Split {
        horizontal: false,
        parts: weights
            .into_iter()
            .zip(tabs)
            .map(|(w, t)| (w.max(1.0), Plan::Leaf(t)))
            .collect(),
    }
}

fn compound(rows: &[CompoundRow], reference: f32, spacer: &mut usize) -> Plan {
    let mut parts: Vec<(Option<f32>, Plan)> = Vec::new();
    for row in rows {
        match row {
            CompoundRow::Span {
                panel: Some(slot),
                stretch,
                ..
            } => {
                let h = if *stretch {
                    None
                } else {
                    slot.height.map(|h| h as f32).or(Some(NATURAL_HEIGHT))
                };
                parts.push((h, Plan::Leaf(Tab::Panel(slot.id.clone()))));
            }
            CompoundRow::Span { panel: None, .. } | CompoundRow::Stretch => {}
            CompoundRow::Segment { columns, stretch } => {
                let tallest = columns
                    .iter()
                    .map(|c| {
                        c.iter()
                            .filter_map(|i| match i {
                                ColumnItem::Panel(s) => slot_height(s),
                                ColumnItem::Stretch => None,
                            })
                            .sum::<f32>()
                    })
                    .fold(0.0, f32::max);
                let height = if *stretch {
                    None
                } else {
                    Some(tallest.max(NATURAL_HEIGHT))
                };
                let sub_reference = height.unwrap_or(reference);
                let subs: Vec<(f32, Plan)> = columns
                    .iter()
                    .map(|c| (1.0, stack(c, sub_reference, spacer)))
                    .collect();
                parts.push((
                    height,
                    Plan::Split {
                        horizontal: true,
                        parts: subs,
                    },
                ));
            }
        }
    }
    if parts.is_empty() {
        *spacer += 1;
        return Plan::Leaf(Tab::Spacer(*spacer));
    }
    let fixed: f32 = parts.iter().filter_map(|(h, _)| *h).sum();
    let stretchy = parts.iter().filter(|(h, _)| h.is_none()).count().max(1) as f32;
    let share = ((reference - fixed).max(0.0) / stretchy).max(NATURAL_HEIGHT);
    let parts: Vec<(f32, Plan)> = parts
        .into_iter()
        .map(|(h, p)| (h.unwrap_or(share), p))
        .collect();
    if parts.len() == 1 {
        return parts
            .into_iter()
            .next()
            .map(|(_, p)| p)
            .unwrap_or(Plan::Leaf(Tab::Spacer(0)));
    }
    Plan::Split {
        horizontal: false,
        parts,
    }
}

/// The layout as weighted splits for a window `reference` pixels tall.
pub fn plan(layout: &Layout, reference: f32) -> Plan {
    let mut spacer = 0;
    let parts: Vec<(f32, Plan)> = layout
        .columns
        .iter()
        .map(|column| {
            let plan = match &column.content {
                ColumnContent::Main { simple_mode: false } => Plan::Leaf(Tab::Rundown),
                ColumnContent::Main { simple_mode: true } => Plan::Leaf(Tab::SimpleMode),
                ColumnContent::Empty => Plan::Leaf(Tab::EmptyColumn(column.names.join(","))),
                ColumnContent::Side { items } => stack(items, reference, &mut spacer),
                ColumnContent::Compound { rows } => compound(rows, reference, &mut spacer),
            };
            (column.width as f32, plan)
        })
        .collect();
    let plan = if parts.len() == 1 {
        parts
            .into_iter()
            .next()
            .map(|(_, p)| p)
            .unwrap_or(Plan::Leaf(Tab::Rundown))
    } else {
        Plan::Split {
            horizontal: true,
            parts,
        }
    };
    let mut last = BTreeMap::new();
    let mut n = 0;
    last_places(&plan, &mut last, &mut n);
    let mut n = 0;
    keep_last(plan, &last, &mut n, &mut spacer)
}

/// Where each panel is placed last, counting leaves left to right and top
/// to bottom.
fn last_places(plan: &Plan, last: &mut BTreeMap<String, usize>, n: &mut usize) {
    match plan {
        Plan::Leaf(tab) => {
            if let Tab::Panel(id) = tab {
                last.insert(id.clone(), *n);
            }
            *n += 1;
        }
        Plan::Split { parts, .. } => parts.iter().for_each(|(_, p)| last_places(p, last, n)),
    }
}

/// A panel listed in two columns shows once, in the last: `MainWindow`
/// adds each column's widgets in column order, and adding a widget a second
/// time moves it, so the earlier column loses it. Two tabs of one panel
/// would also give egui two widgets with the same ids.
fn keep_last(
    plan: Plan,
    last: &BTreeMap<String, usize>,
    n: &mut usize,
    spacer: &mut usize,
) -> Plan {
    match plan {
        Plan::Leaf(tab) => {
            let here = *n;
            *n += 1;
            match &tab {
                Tab::Panel(id) if last.get(id) != Some(&here) => {
                    *spacer += 1;
                    Plan::Leaf(Tab::Spacer(*spacer))
                }
                _ => Plan::Leaf(tab),
            }
        }
        Plan::Split { horizontal, parts } => {
            let mut kept: Vec<(f32, Plan)> = parts
                .into_iter()
                .map(|(w, p)| (w, keep_last(p, last, n, spacer)))
                .collect();
            // A moved panel leaves no gap in a stack; a column it emptied
            // keeps its place, as an empty container does in the original.
            if !horizontal && kept.len() > 1 {
                kept.retain(|(_, p)| !matches!(p, Plan::Leaf(Tab::Spacer(_))));
                if kept.is_empty() {
                    *spacer += 1;
                    return Plan::Leaf(Tab::Spacer(*spacer));
                }
            }
            if kept.len() == 1 {
                return kept
                    .pop()
                    .map(|(_, p)| p)
                    .unwrap_or(Plan::Leaf(Tab::Spacer(0)));
            }
            Plan::Split {
                horizontal,
                parts: kept,
            }
        }
    }
}

fn first_tab(plan: &Plan) -> Tab {
    match plan {
        Plan::Leaf(tab) => tab.clone(),
        Plan::Split { parts, .. } => parts.first().map_or(Tab::Spacer(0), |(_, p)| first_tab(p)),
    }
}

/// Lays `plan` out in `node`, which already holds `first_tab(plan)`.
fn place(state: &mut DockState<Tab>, node: NodeIndex, plan: &Plan) {
    let Plan::Split { horizontal, parts } = plan else {
        return;
    };
    let direction = if *horizontal {
        Split::Right
    } else {
        Split::Below
    };
    let mut current = node;
    for i in 0..parts.len().saturating_sub(1) {
        let rest: f32 = parts[i..].iter().map(|(w, _)| *w).sum();
        let fraction = if rest > 0.0 { parts[i].0 / rest } else { 0.5 };
        let next = first_tab(&parts[i + 1].1);
        let [kept, new] = state.main_surface_mut().split(
            current,
            direction,
            fraction.clamp(0.02, 0.98),
            Node::leaf(next),
        );
        place(state, kept, &parts[i].1);
        current = new;
    }
    if let Some((_, last)) = parts.last() {
        place(state, current, last);
    }
}

/// The egui_dock state for `plan`.
pub fn to_dock_state(plan: &Plan) -> DockState<Tab> {
    let mut state = DockState::new(vec![first_tab(plan)]);
    place(&mut state, NodeIndex::root(), plan);
    state
}

/// The narrowest a panel may be. MainWindow.ui gives every panel a 200 px
/// minimum; LibraryWidget.ui's own is 290 px, which wins.
pub fn min_width(tab: &Tab) -> f32 {
    match tab {
        Tab::Panel(id) if id == "Library" => 290.0,
        Tab::Panel(_) => 200.0,
        Tab::Rundown | Tab::SimpleMode | Tab::EmptyColumn(_) | Tab::Spacer(_) => 0.0,
    }
}

/// The narrowest `node`'s subtree can be: side-by-side parts add up, stacked
/// parts and tabs take their widest.
fn subtree_min_width(
    tree: &egui_dock::Tree<Tab>,
    node: NodeIndex,
    min_width: &dyn Fn(&Tab) -> f32,
) -> f32 {
    if node.0 >= tree.len() {
        return 0.0;
    }
    match &tree[node] {
        Node::Empty => 0.0,
        Node::Leaf(leaf) => leaf.tabs().iter().map(min_width).fold(0.0, f32::max),
        Node::Horizontal(_) => {
            subtree_min_width(tree, node.left(), min_width)
                + subtree_min_width(tree, node.right(), min_width)
        }
        Node::Vertical(_) => subtree_min_width(tree, node.left(), min_width)
            .max(subtree_min_width(tree, node.right(), min_width)),
    }
}

/// The Clock's minimum with its two cards side by side: two 130 px frames,
/// the 1 px divider and the 1 px margins either side, which a QHBoxLayout
/// never squeezes, plus the dock body's 4 px margins.
pub const CLOCK_SIDE_BY_SIDE_MIN_WIDTH: f32 = 130.0 * 2.0 + 1.0 + 2.0 + 8.0;

/// QSplitter never makes a column narrower than its widest panel's minimum.
/// `egui_dock` has no minimum, so after each frame every side-by-side split's
/// fraction is pulled back into the range that keeps both sides at their
/// minimum, using the rects the dock just laid out. When both cannot fit, the
/// left side wins, as a QSplitter squeezes its last widget first.
pub fn enforce_min_widths(state: &mut DockState<Tab>) {
    enforce_min_widths_with(state, false);
}

/// [`enforce_min_widths`], with the Clock as wide as its cards need when
/// `clock_side_by_side` (two clocks, not stacked).
pub fn enforce_min_widths_with(state: &mut DockState<Tab>, clock_side_by_side: bool) {
    MinWidths::default().apply(state, clock_side_by_side);
}

/// The range a side-by-side split's fraction may take so that both sides
/// keep their minimum, from the rect the dock last laid it out in.
fn min_width_range(
    tree: &egui_dock::Tree<Tab>,
    node: NodeIndex,
    min_width: &dyn Fn(&Tab) -> f32,
) -> Option<(f32, f32)> {
    let Node::Horizontal(split) = &tree[node] else {
        return None;
    };
    let width = split.rect().width();
    if width.is_nan() || width <= 0.0 {
        return None;
    }
    let left = subtree_min_width(tree, node.left(), min_width) / width;
    let right = 1.0 - subtree_min_width(tree, node.right(), min_width) / width;
    Some((left, right))
}

/// [`enforce_min_widths_with`] that remembers what each split was before
/// it was pulled in (item 248). When the window narrows for a while (a
/// smaller resolution, a higher scale, a Remote Desktop session) the
/// columns are squeezed to their minimums as before; when it widens again
/// they go back to the widths they had, as QSplitter columns with no
/// stretch keep theirs. A split someone drags keeps where it is dropped.
#[derive(Default, Debug)]
pub struct MinWidths {
    /// The tree it remembers fractions for: a rebuilt layout or a dragged
    /// tab starts again from what the dock holds.
    shape: u64,
    /// Per node: (the fraction wanted, the fraction last set).
    splits: Vec<Option<(f32, f32)>>,
}

impl MinWidths {
    /// Call after the dock is drawn, with the rects it just laid out.
    pub fn apply(&mut self, state: &mut DockState<Tab>, clock_side_by_side: bool) {
        let min_width = |tab: &Tab| match tab {
            Tab::Panel(id) if clock_side_by_side && id == "Clock" => {
                CLOCK_SIDE_BY_SIDE_MIN_WIDTH.max(min_width(tab))
            }
            _ => min_width(tab),
        };
        let tree = state.main_surface_mut();
        let shape = tree_shape(tree);
        if shape != self.shape || self.splits.len() != tree.len() {
            self.shape = shape;
            self.splits = vec![None; tree.len()];
        }
        for index in 0..tree.len() {
            let node = NodeIndex(index);
            let Some((left, right)) = min_width_range(tree, node, &min_width) else {
                continue;
            };
            let Node::Horizontal(split) = &mut tree[node] else {
                continue;
            };
            let clamp = |f: f32| f.min(right).max(left).clamp(0.0, 1.0);
            let wanted = match self.splits[index] {
                // Untouched since it was set: aim for what was wanted.
                Some((wanted, set)) if (split.fraction - set).abs() <= 1e-6 => wanted,
                // New, or dragged: where it is now, within the minimums.
                _ => clamp(split.fraction),
            };
            let fraction = clamp(wanted);
            split.fraction = fraction;
            self.splits[index] = Some((wanted, fraction));
        }
    }
}

/// A hash of the tree's nodes and their tabs.
fn tree_shape(tree: &egui_dock::Tree<Tab>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for index in 0..tree.len() {
        match &tree[NodeIndex(index)] {
            Node::Empty => 0u8.hash(&mut hasher),
            Node::Leaf(leaf) => {
                1u8.hash(&mut hasher);
                leaf.tabs().hash(&mut hasher);
            }
            Node::Horizontal(_) => 2u8.hash(&mut hasher),
            Node::Vertical(_) => 3u8.hash(&mut hasher),
        }
    }
    hasher.finish()
}

/// A panel that grows with its content, as a Qt widget with a fixed
/// vertical size policy does when its size hint changes: the Status Bar while
/// its history is open. egui_dock has no size hints, so the split above or
/// below the panel's leaf is moved to give the panel's body the height it
/// asks for, taken from its neighbour, and put back when the panel no
/// longer asks.
#[derive(Default, Debug)]
pub struct HeightFit {
    /// (leaf, its split, the split's fraction before it moved).
    moved: Option<(NodeIndex, NodeIndex, f32)>,
}

impl HeightFit {
    /// Call after the dock is drawn. `wanted` is the body height the panel
    /// `id` asks for, `None` for its usual size.
    pub fn apply(&mut self, state: &mut DockState<Tab>, id: &str, wanted: Option<f32>) {
        let tree = state.main_surface_mut();
        let leaf = (0..tree.len()).map(NodeIndex).find(|&n| {
            matches!(&tree[n], Node::Leaf(leaf)
                if leaf.tabs().iter().any(|t| matches!(t, Tab::Panel(p) if p == id)))
        });
        // A rebuilt layout or a dragged tab: the old fraction belongs to a
        // split that is no longer this panel's.
        if let Some((was, _, _)) = self.moved {
            if leaf != Some(was) {
                self.moved = None;
            }
        }
        let Some(leaf) = leaf else {
            return;
        };
        let Some(wanted) = wanted else {
            if let Some((_, split, fraction)) = self.moved.take() {
                if let Node::Vertical(s) = &mut tree[split] {
                    s.fraction = fraction;
                }
            }
            return;
        };
        let Some(parent) = leaf.parent() else {
            return;
        };
        let Node::Leaf(l) = &tree[leaf] else {
            return;
        };
        let have = l.viewport.height();
        let Node::Vertical(split) = &mut tree[parent] else {
            return;
        };
        let total = split.rect().height();
        if !(have.is_finite() && total.is_finite() && total > 0.0) || have + 0.5 >= wanted {
            return;
        }
        if self.moved.is_none() {
            self.moved = Some((leaf, parent, split.fraction));
        }
        let delta = (wanted - have) / total;
        let fraction = if leaf.is_left() {
            split.fraction + delta
        } else {
            split.fraction - delta
        };
        split.fraction = fraction.clamp(0.02, 0.98);
    }
}

/// Every tab in the dock, for checks.
pub fn tabs(state: &DockState<Tab>) -> Vec<Tab> {
    state
        .iter_all_tabs()
        .filter(|(path, _)| path.surface == SurfaceIndex::main())
        .map(|(_, t)| t.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::layout::{self, PanelSource};

    struct AllPanels;
    impl PanelSource for AllPanels {
        fn exists(&self, id: &str) -> bool {
            panel_registry::contains(id)
        }
    }

    #[test]
    fn every_placed_panel_gets_a_tab() {
        let layout = layout::build(&Config::schema_defaults(), &AllPanels, 0);
        let state = to_dock_state(&plan(&layout, 900.0));
        let tabs = tabs(&state);
        for id in layout.panel_ids() {
            assert!(tabs.contains(&Tab::Panel(id.to_string())), "{id} missing");
        }
        assert!(tabs.contains(&Tab::Rundown));
        assert_eq!(tabs.len(), layout.panel_ids().len() + 1);
    }

    #[test]
    fn a_panel_in_two_columns_shows_once_in_the_last() {
        // The four-column preset of tests/visual/window-chrome: Clock is in
        // panel2 by default and in panel3 as well; the C++ window shows it
        // in panel3 only.
        let mut config = Config::schema_defaults();
        for (k, v) in [
            ("LayoutColumnOrder", "panel1,mainwindow,panel2,panel3"),
            ("LayoutPanel3", "Live,Performance,Clock"),
        ] {
            config.set(k, v);
        }
        let layout = layout::build(&config, &AllPanels, 0);
        let p = plan(&layout, 900.0);
        let Plan::Split { parts, .. } = &p else {
            panic!()
        };
        let mut column_tabs = Vec::new();
        for (_, column) in parts {
            let mut n = 0;
            let mut last = BTreeMap::new();
            last_places(column, &mut last, &mut n);
            column_tabs.push(last.into_keys().collect::<Vec<_>>());
        }
        assert!(
            !column_tabs[2].contains(&"Clock".to_string()),
            "{column_tabs:?}"
        );
        assert!(
            column_tabs[3].contains(&"Clock".to_string()),
            "{column_tabs:?}"
        );
        let state = to_dock_state(&p);
        let clocks = tabs(&state)
            .into_iter()
            .filter(|t| *t == Tab::Panel("Clock".into()))
            .count();
        assert_eq!(clocks, 1);
    }

    #[test]
    fn columns_are_weighted_by_width() {
        let layout = layout::build(&Config::schema_defaults(), &AllPanels, 0);
        let Plan::Split {
            horizontal: true,
            parts,
        } = plan(&layout, 900.0)
        else {
            panic!()
        };
        let weights: Vec<f32> = parts.iter().map(|(w, _)| *w).collect();
        assert_eq!(weights, [200.0, 1038.0, 200.0]);
    }

    #[test]
    fn spare_height_goes_to_the_expanding_panel() {
        let config: Config = [
            ("LayoutColumnOrder", "mainwindow,panel1"),
            ("LayoutPanel1", "Clock,Library"),
            ("PanelSizeMode_Library", "expanding"),
        ]
        .into_iter()
        .collect();
        let layout = layout::build(&config, &AllPanels, 0);
        let Plan::Split { parts, .. } = plan(&layout, 900.0) else {
            panic!()
        };
        let Plan::Split {
            horizontal: false,
            parts: column,
        } = &parts[1].1
        else {
            panic!()
        };
        assert_eq!(column[0].0, 58.0);
        assert_eq!(column[1].0, 842.0);
    }

    #[test]
    fn without_an_expanding_panel_the_spacer_height_goes_above_it() {
        let config: Config = [
            ("LayoutColumnOrder", "mainwindow,panel1"),
            ("LayoutPanel1", "Clock,Performance"),
        ]
        .into_iter()
        .collect();
        let layout = layout::build(&config, &AllPanels, 0);
        let Plan::Split { parts, .. } = plan(&layout, 900.0) else {
            panic!()
        };
        let Plan::Split { parts: column, .. } = &parts[1].1 else {
            panic!()
        };
        assert_eq!(column[0].0, 58.0);
        assert_eq!(column[1].0, 900.0 - 58.0);
    }

    #[test]
    fn simple_mode_shows_the_grid() {
        let config: Config = [("SimpleMode", "true")].into_iter().collect();
        let layout = layout::build(&config, &AllPanels, 0);
        let state = to_dock_state(&plan(&layout, 900.0));
        assert_eq!(tabs(&state), [Tab::SimpleMode]);
    }

    #[test]
    fn a_spanned_column_docks_every_panel() {
        let config: Config = [
            ("LayoutColumnOrder", "panel1,panel2,mainwindow"),
            ("LayoutPanel1", "Clock,Preview,Library"),
            ("LayoutPanel2", "Live"),
            ("PanelSpan_Preview", "1"),
        ]
        .into_iter()
        .collect();
        let layout = layout::build(&config, &AllPanels, 0);
        let state = to_dock_state(&plan(&layout, 900.0));
        let tabs = tabs(&state);
        for id in ["Clock", "Preview", "Library", "Live"] {
            assert!(
                tabs.contains(&Tab::Panel(id.into())),
                "{id} missing from {tabs:?}"
            );
        }
        assert!(tabs.iter().any(|t| matches!(t, Tab::Spacer(_))));
    }

    #[test]
    fn side_columns_keep_their_panel_minimums() {
        let mut state = DockState::new(vec![Tab::Panel("Library".into())]);
        let [_, main] = state.main_surface_mut().split(
            NodeIndex::root(),
            Split::Right,
            0.1,
            Node::leaf(Tab::Rundown),
        );
        state.main_surface_mut().split(
            main,
            Split::Right,
            0.95,
            Node::leaf(Tab::Panel("Duration".into())),
        );
        let surface = state.main_surface_mut();
        let rect = eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(1000.0, 800.0),
        );
        surface[NodeIndex::root()].set_rect(rect);
        surface[main].set_rect(eframe::egui::Rect::from_min_size(
            eframe::egui::pos2(100.0, 0.0),
            eframe::egui::vec2(900.0, 800.0),
        ));
        enforce_min_widths(&mut state);
        let fraction = |state: &DockState<Tab>, node: NodeIndex| match &state.main_surface()[node] {
            Node::Horizontal(split) => split.fraction,
            _ => unreachable!(),
        };
        // Library: at least 290 of 1000 px.
        assert_eq!(fraction(&state, NodeIndex::root()), 0.29);
        // Duration on the right: at least 200 of 900 px.
        assert!((fraction(&state, main) - (1.0 - 200.0 / 900.0)).abs() < 1e-6);
    }

    /// Library | Rundown, laid out `width` wide.
    fn library_and_rundown(state: &mut DockState<Tab>, width: f32) {
        state.main_surface_mut()[NodeIndex::root()].set_rect(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(width, 800.0),
        ));
    }

    fn root_fraction(state: &DockState<Tab>) -> f32 {
        match &state.main_surface()[NodeIndex::root()] {
            Node::Horizontal(split) => split.fraction,
            _ => unreachable!(),
        }
    }

    // difference: ui/columns-come-back-after-narrow-window
    #[test]
    fn columns_squeezed_by_a_narrow_window_come_back_when_it_widens() {
        let mut state = DockState::new(vec![Tab::Panel("Library".into())]);
        state.main_surface_mut().split(
            NodeIndex::root(),
            Split::Right,
            0.25,
            Node::leaf(Tab::Rundown),
        );
        let mut widths = MinWidths::default();
        // 1460 wide: the Library's 365 px are above its 290.
        library_and_rundown(&mut state, 1460.0);
        widths.apply(&mut state, false);
        assert_eq!(root_fraction(&state), 0.25);
        // A 1024 px Remote Desktop screen: pulled up to 290 px.
        library_and_rundown(&mut state, 1024.0);
        widths.apply(&mut state, false);
        assert!((root_fraction(&state) - 290.0 / 1024.0).abs() < 1e-6);
        widths.apply(&mut state, false);
        // Back at the desk: 365 px again, not 290/1024 of 1460 (413 px).
        library_and_rundown(&mut state, 1460.0);
        widths.apply(&mut state, false);
        assert_eq!(root_fraction(&state), 0.25);
        // The one-shot function remembers nothing: the old behaviour.
        library_and_rundown(&mut state, 1024.0);
        enforce_min_widths(&mut state);
        library_and_rundown(&mut state, 1460.0);
        enforce_min_widths(&mut state);
        assert!((root_fraction(&state) - 290.0 / 1024.0).abs() < 1e-6);
    }

    #[test]
    fn a_dragged_column_keeps_where_it_was_dropped() {
        let mut state = DockState::new(vec![Tab::Panel("Library".into())]);
        state.main_surface_mut().split(
            NodeIndex::root(),
            Split::Right,
            0.25,
            Node::leaf(Tab::Rundown),
        );
        let mut widths = MinWidths::default();
        library_and_rundown(&mut state, 1024.0);
        widths.apply(&mut state, false);
        // Dragged wider while the window is narrow.
        if let Node::Horizontal(split) = &mut state.main_surface_mut()[NodeIndex::root()] {
            split.fraction = 0.4;
        }
        widths.apply(&mut state, false);
        library_and_rundown(&mut state, 1460.0);
        widths.apply(&mut state, false);
        assert_eq!(root_fraction(&state), 0.4);
        // Dragged below the minimum: held at the minimum, and that is kept.
        if let Node::Horizontal(split) = &mut state.main_surface_mut()[NodeIndex::root()] {
            split.fraction = 0.1;
        }
        widths.apply(&mut state, false);
        let at_minimum = 290.0 / 1460.0;
        assert!((root_fraction(&state) - at_minimum).abs() < 1e-6);
        library_and_rundown(&mut state, 2000.0);
        widths.apply(&mut state, false);
        assert!((root_fraction(&state) - at_minimum).abs() < 1e-6);
    }

    #[test]
    fn two_clocks_side_by_side_keep_their_cards_width() {
        let mut state = DockState::new(vec![Tab::Rundown]);
        state.main_surface_mut().split(
            NodeIndex::root(),
            Split::Right,
            0.9,
            Node::leaf(Tab::Panel("Clock".into())),
        );
        state.main_surface_mut()[NodeIndex::root()].set_rect(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(1000.0, 800.0),
        ));
        let fraction = |state: &DockState<Tab>| match &state.main_surface()[NodeIndex::root()] {
            Node::Horizontal(split) => split.fraction,
            _ => unreachable!(),
        };
        enforce_min_widths_with(&mut state, false);
        assert!(
            (fraction(&state) - 0.8).abs() < 1e-6,
            "200 px, as any panel"
        );
        enforce_min_widths_with(&mut state, true);
        let clock = 1000.0 * (1.0 - fraction(&state));
        assert!(
            (clock - CLOCK_SIDE_BY_SIDE_MIN_WIDTH).abs() < 1e-3,
            "{clock}"
        );
    }

    #[test]
    fn the_status_bar_grows_into_its_neighbour_and_gives_it_back() {
        let mut state = DockState::new(vec![Tab::Panel("Library".into())]);
        let [_, bar] = state.main_surface_mut().split(
            NodeIndex::root(),
            Split::Below,
            0.9,
            Node::leaf(Tab::Panel("StatusBar".into())),
        );
        let surface = state.main_surface_mut();
        surface[NodeIndex::root()].set_rect(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(300.0, 1000.0),
        ));
        let Node::Leaf(leaf) = &mut surface[bar] else {
            unreachable!()
        };
        // 100 px leaf: a 24 px tab bar over a 76 px body.
        leaf.viewport = eframe::egui::Rect::from_min_max(
            eframe::egui::pos2(0.0, 924.0),
            eframe::egui::pos2(300.0, 1000.0),
        );
        let fraction = |state: &DockState<Tab>| match &state.main_surface()[NodeIndex::root()] {
            Node::Vertical(split) => split.fraction,
            _ => unreachable!(),
        };
        let mut fit = HeightFit::default();
        fit.apply(&mut state, "StatusBar", Some(50.0));
        assert_eq!(fraction(&state), 0.9, "it already has the room");
        fit.apply(&mut state, "StatusBar", Some(276.0));
        assert!(
            (fraction(&state) - 0.7).abs() < 1e-6,
            "200 px more, from the Library"
        );
        fit.apply(&mut state, "StatusBar", None);
        assert_eq!(fraction(&state), 0.9, "collapsed: back to its own size");
    }
}
