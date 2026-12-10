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

/// The narrowest a panel may be: MainWindow.ui gives every panel a 200 px
/// minimum. LibraryWidget.ui asks for 290 px, but MainWindow's `setupUi`
/// sets the promoted `widgetLibrary`'s 200 after the Library's own
/// constructor has applied it, so 200 is what the C++ window keeps (the
/// four-column preset picture: the Library column is 200 px wide).
pub fn min_width(tab: &Tab) -> f32 {
    match tab {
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

/// [`min_width`], with the Clock as wide as its cards need when
/// `clock_side_by_side` (two clocks, not stacked).
pub fn column_min_width(tab: &Tab, clock_side_by_side: bool) -> f32 {
    match tab {
        Tab::Panel(id) if clock_side_by_side && id == "Clock" => {
            CLOCK_SIDE_BY_SIDE_MIN_WIDTH.max(min_width(tab))
        }
        _ => min_width(tab),
    }
}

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
    let min_width = |tab: &Tab| column_min_width(tab, clock_side_by_side);
    let tree = state.main_surface_mut();
    for index in 0..tree.len() {
        let node = NodeIndex(index);
        let Node::Horizontal(split) = &tree[node] else {
            continue;
        };
        let width = split.rect().width();
        if width.is_nan() || width <= 0.0 {
            continue;
        }
        let left = subtree_min_width(tree, node.left(), &min_width) / width;
        let right = 1.0 - subtree_min_width(tree, node.right(), &min_width) / width;
        let fraction = split.fraction.min(right).max(left).clamp(0.0, 1.0);
        if let Node::Horizontal(split) = &mut tree[node] {
            split.fraction = fraction;
        }
    }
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

/// The widths of the window's columns, as `MainWindow::setupUiLayout`'s
/// `splitterVertical` sizes them.
///
/// The original hands the splitter 1038 for the main column and 200 for each
/// side column (`200 * n` for a column spanning n), then gives only the main
/// column a stretch factor. With a stretch factor set, `QSplitter` lays a
/// column without one at its requested width (never under its minimum, the
/// widest panel's) and the main column takes whatever is left, now and on
/// every later window resize. The requested sizes are not shares of the
/// width, which is how [`plan`]'s weights alone would read them: with four
/// columns in a 1460 px window that would shrink the side columns to 178 px
/// and leave the rundown 925 px, where the original keeps them at their 200
/// (wider where a column's panels need more, as two clocks side by side do)
/// and the rundown gets the rest.
///
/// `egui_dock` only knows fractions, so after each frame [`ColumnFit::apply`]
/// turns the pixel widths into fractions: the requested ones on the first
/// frame the dock has a size, and on a window resize the side columns' widths
/// as they were (an operator may have dragged them), with the difference
/// going to the main column. Between resizes the fractions are left alone,
/// so dragging a separator works as before. Without a stretching column (a
/// layout with no main column) Qt shares out by the requested sizes, which
/// the weights already do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ColumnFit {
    /// Requested width and whether it stretches, per column, left to right.
    columns: Vec<(f32, bool)>,
    /// The dock width the fractions were last set for.
    fitted: Option<f32>,
    /// Each column's width at that dock width.
    widths: Vec<f32>,
}

impl ColumnFit {
    /// The columns of `layout`, not yet fitted.
    pub fn new(layout: &Layout) -> ColumnFit {
        ColumnFit {
            columns: layout
                .columns
                .iter()
                .map(|c| (c.width as f32, c.stretch))
                .collect(),
            fitted: None,
            widths: Vec::new(),
        }
    }

    /// Fits the column splits of `state` (laid out at least once) with
    /// separators `separator` px wide. Returns true when a fraction changed;
    /// the new widths show on the next frame.
    pub fn apply(
        &mut self,
        state: &mut DockState<Tab>,
        separator: f32,
        min_width: &dyn Fn(&Tab) -> f32,
    ) -> bool {
        let n = self.columns.len();
        if n < 2 || !self.columns.iter().any(|(_, stretch)| *stretch) {
            return false;
        }
        let tree = state.main_surface_mut();
        // `place` lays the columns as a chain: each split's left side is a
        // column, its right side the rest. A tab dragged out of place breaks
        // the chain; then the operator's arrangement is left as it is.
        let mut splits = Vec::with_capacity(n - 1);
        let mut node = NodeIndex::root();
        for _ in 0..n - 1 {
            if node.0 >= tree.len() || !matches!(tree[node], Node::Horizontal(_)) {
                return false;
            }
            splits.push(node);
            node = node.right();
        }
        if node.0 >= tree.len() {
            return false;
        }
        let mut column_nodes: Vec<NodeIndex> = splits.iter().map(|s| s.left()).collect();
        column_nodes.push(node);
        let Some(total) = tree[NodeIndex::root()].rect().map(|r| r.width()) else {
            return false;
        };
        if !total.is_finite() || total <= 0.0 {
            return false;
        }
        let measured: Option<Vec<f32>> = column_nodes
            .iter()
            .map(|&c| tree[c].rect().map(|r| r.width()).filter(|w| w.is_finite()))
            .collect();
        let wanted: Vec<f32> = match self.fitted {
            // Not resized: remember the widths, dragged ones included.
            Some(fitted) if (fitted - total).abs() < 0.5 => {
                if let Some(measured) = measured {
                    self.widths = measured;
                }
                return false;
            }
            // A resize: the side columns keep the widths they had before it
            // (this frame's are already stretched by the old fractions).
            Some(_) if self.widths.len() == n => self.widths.clone(),
            Some(_) => match measured {
                Some(measured) => measured,
                None => return false,
            },
            // First fit: what the original asks for, at least the minimum.
            None => self
                .columns
                .iter()
                .zip(&column_nodes)
                .map(|((w, _), &c)| w.max(subtree_min_width(tree, c, min_width)))
                .collect(),
        };
        let stretching = self.columns.iter().filter(|(_, s)| *s).count() as f32;
        let fixed: f32 = wanted
            .iter()
            .zip(&self.columns)
            .filter(|(_, (_, s))| !*s)
            .map(|(w, _)| *w)
            .sum();
        let room = total - separator * (n - 1) as f32;
        let share = ((room - fixed) / stretching).max(0.0);
        let widths: Vec<f32> = wanted
            .iter()
            .zip(&self.columns)
            .map(|(w, (_, s))| if *s { share } else { *w })
            .collect();
        let mut changed = false;
        for (k, &split) in splits.iter().enumerate() {
            let rest: f32 = widths[k..].iter().sum::<f32>() + separator * (n - 1 - k) as f32;
            if rest <= 0.0 {
                continue;
            }
            let fraction = ((widths[k] + separator / 2.0) / rest).clamp(0.0, 1.0);
            if let Node::Horizontal(s) = &mut tree[split] {
                if (s.fraction - fraction).abs() > f32::EPSILON {
                    s.fraction = fraction;
                    changed = true;
                }
            }
        }
        self.fitted = Some(total);
        self.widths = widths;
        changed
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

    /// Sets every node's rect from `rect` and the split fractions, as
    /// egui_dock lays them out: the separator centred on the fraction.
    fn lay_out(state: &mut DockState<Tab>, node: NodeIndex, rect: eframe::egui::Rect, sep: f32) {
        let tree = state.main_surface_mut();
        if node.0 >= tree.len() {
            return;
        }
        tree[node].set_rect(rect);
        let (left, right) = match &tree[node] {
            Node::Horizontal(split) => {
                let mid = rect.left() + rect.width() * split.fraction;
                let mut l = rect;
                l.set_right(mid - sep / 2.0);
                let mut r = rect;
                r.set_left(mid + sep / 2.0);
                (l, r)
            }
            Node::Vertical(split) => {
                let mid = rect.top() + rect.height() * split.fraction;
                let mut l = rect;
                l.set_bottom(mid - sep / 2.0);
                let mut r = rect;
                r.set_top(mid + sep / 2.0);
                (l, r)
            }
            _ => return,
        };
        lay_out(state, node.left(), left, sep);
        lay_out(state, node.right(), right, sep);
    }

    fn column_widths(state: &DockState<Tab>, n: usize) -> Vec<f32> {
        let tree = state.main_surface();
        let mut node = NodeIndex::root();
        let mut widths = Vec::new();
        for _ in 0..n - 1 {
            widths.push(tree[node.left()].rect().unwrap().width());
            node = node.right();
        }
        widths.push(tree[node].rect().unwrap().width());
        widths
    }

    fn four_columns() -> Layout {
        let mut config = Config::schema_defaults();
        for (k, v) in [
            ("LayoutColumnOrder", "panel1,mainwindow,panel2,panel3"),
            ("LayoutPanel3", "Live,Performance,Clock"),
        ] {
            config.set(k, v);
        }
        layout::build(&config, &AllPanels, 0)
    }

    fn window(width: f32) -> eframe::egui::Rect {
        eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(width, 900.0),
        )
    }

    #[test]
    fn side_columns_keep_their_width_and_the_rundown_takes_the_rest() {
        // MainWindow::setupUiLayout: sizes 200, 1038, 200, 200 with only the
        // main column stretching; in the 1460 px window (1452 px of dock)
        // that is 200 px per side column, not 1452 * 200 / 1638 = 177.
        let layout = four_columns();
        assert_eq!(layout.columns.len(), 4);
        let mut state = to_dock_state(&plan(&layout, 900.0));
        let mut fit = ColumnFit::new(&layout);
        const SEP: f32 = 4.0;
        // Not laid out yet: nothing to fit against.
        assert!(!fit.apply(&mut state, SEP, &min_width));
        lay_out(&mut state, NodeIndex::root(), window(1452.0), SEP);
        let before = column_widths(&state, 4);
        assert!(before[0] < 190.0, "weights alone: {before:?}");
        assert!(fit.apply(&mut state, SEP, &min_width));
        lay_out(&mut state, NodeIndex::root(), window(1452.0), SEP);
        let widths = column_widths(&state, 4);
        let main = 1452.0 - 3.0 * SEP - 600.0;
        for (got, want) in widths.iter().zip([200.0, main, 200.0, 200.0]) {
            assert!((got - want).abs() < 0.01, "{widths:?}");
        }
        // Same size again: left alone.
        assert!(!fit.apply(&mut state, SEP, &min_width));

        // The operator drags the last column wider ...
        if let Node::Horizontal(split) =
            &mut state.main_surface_mut()[NodeIndex::root().right().right()]
        {
            split.fraction = 0.3;
        }
        lay_out(&mut state, NodeIndex::root(), window(1452.0), SEP);
        assert!(!fit.apply(&mut state, SEP, &min_width));
        let dragged = column_widths(&state, 4);
        // ... then the window grows by 200 px: only the rundown grows.
        lay_out(&mut state, NodeIndex::root(), window(1652.0), SEP);
        assert!(fit.apply(&mut state, SEP, &min_width));
        lay_out(&mut state, NodeIndex::root(), window(1652.0), SEP);
        let grown = column_widths(&state, 4);
        for i in [0, 2, 3] {
            assert!(
                (grown[i] - dragged[i]).abs() < 0.01,
                "{dragged:?} -> {grown:?}"
            );
        }
        assert!(
            (grown[1] - dragged[1] - 200.0).abs() < 0.01,
            "{dragged:?} -> {grown:?}"
        );
    }

    #[test]
    fn a_side_column_is_at_least_its_panels_minimum() {
        let layout = four_columns();
        let mut state = to_dock_state(&plan(&layout, 900.0));
        let mut fit = ColumnFit::new(&layout);
        lay_out(&mut state, NodeIndex::root(), window(1452.0), 4.0);
        // Two clocks side by side need 271 px.
        let min = |tab: &Tab| column_min_width(tab, true);
        assert!(fit.apply(&mut state, 4.0, &min));
        lay_out(&mut state, NodeIndex::root(), window(1452.0), 4.0);
        let widths = column_widths(&state, 4);
        assert!(
            (widths[3] - CLOCK_SIDE_BY_SIDE_MIN_WIDTH).abs() < 0.01,
            "{widths:?}"
        );
        assert!((widths[0] - 200.0).abs() < 0.01, "{widths:?}");
    }

    #[test]
    fn a_tab_dragged_out_of_the_columns_is_left_alone() {
        let layout = four_columns();
        let mut state = to_dock_state(&plan(&layout, 900.0));
        let mut fit = ColumnFit::new(&layout);
        // A single leaf where the column chain was.
        let mut other = DockState::new(vec![Tab::Rundown]);
        lay_out(&mut other, NodeIndex::root(), window(1452.0), 4.0);
        assert!(!fit.apply(&mut other, 4.0, &min_width));
        lay_out(&mut state, NodeIndex::root(), window(1452.0), 4.0);
        assert!(fit.apply(&mut state, 4.0, &min_width));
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
        // Library: at least 200 of 1000 px.
        assert_eq!(fraction(&state, NodeIndex::root()), 0.2);
        // Duration on the right: at least 200 of 900 px.
        assert!((fraction(&state, main) - (1.0 - 200.0 / 900.0)).abs() < 1e-6);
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
