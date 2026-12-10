//! A [`Layout`] as an `egui_dock` tree.
//!
//! Qt lays a side column out with a QVBoxLayout: fixed heights, size hints,
//! stretch factors and spacers; `egui_dock` only has binary splits with a
//! fraction each and no empty space. So each column is laid out as Qt would
//! ([`box_layout`], a port of `qGeomCalc`, on the C++ panels' size hints
//! from [`qt_hints`]), the spare height a Qt spacer would have kept going to
//! the panel above it, and the n-way splits are folded into binary ones
//! ([`to_dock_state`]). [`ColumnFit`] lays each column out again whenever
//! its height changes, as Qt does on a resize, so fixed panels keep their
//! height and only the expanding ones grow.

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

/// What a panel's C++ widget tells its column's QVBoxLayout, in pixels:
/// `sizeHint`, `minimumSizeHint` and the minimum height its `.ui` sets
/// (0 for none). Measured from the C++ client under Xvfb (Qt 6.4, Fusion,
/// the default 12 px font, `tools/layout-probe/`), the panel's own header
/// row included. The dock tab above each Rust panel is extra and not in
/// these ([`ColumnFit`] adds it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QtHints {
    /// `sizeHint().height()`.
    pub hint: f32,
    /// `minimumSizeHint().height()`.
    pub min_hint: f32,
    /// `minimumHeight()` from the widget's `.ui`, before the layout sets any.
    pub own_min: f32,
}

/// [`QtHints`] of panel `id`; an unknown panel gets 150 px for both hints.
pub fn qt_hints(id: &str) -> QtHints {
    let (hint, min_hint, own_min) = match id {
        "AudioLevels" => (27.0, 27.0, 0.0),
        "Preview" => (27.0, 27.0, 0.0),
        "Library" => (443.0, 351.0, 0.0),
        "Duration" => (144.0, 140.0, 190.0),
        "StatusBar" => (20.0, 20.0, 0.0),
        "Clock" => (96.0, 96.0, 0.0),
        "ServerStatus" => (80.0, 80.0, 0.0),
        "Activity" => (63.0, 63.0, 0.0),
        "TriggerBanks" => (54.0, 54.0, 0.0),
        "Live" => (44.0, 44.0, 0.0),
        "NDI" => (95.0, 95.0, 0.0),
        "Performance" => (105.0, 105.0, 0.0),
        "HttpLog" => (219.0, 129.0, 0.0),
        "Sheets" => (248.0, 156.0, 0.0),
        "Shotbox" => (88.0, 73.0, 0.0),
        "Inspector" => (218.0, 126.0, 0.0),
        "SimpleInspector" => (303.0, 213.0, 0.0),
        _ => (NATURAL_HEIGHT, NATURAL_HEIGHT, 0.0),
    };
    QtHints {
        hint,
        min_hint,
        own_min,
    }
}

/// The size of a panel no measurement covers.
const NATURAL_HEIGHT: f32 = 150.0;

/// How much taller a Rust dock leaf is than the C++ panel it shows.
///
/// A C++ panel's height includes its own header row ([`CPP_HEADER`], the
/// `QTabWidget` bar or title row). A Rust leaf has the dock's tab bar and
/// the tab body's margins; panels whose title is the dock tab
/// ([`header_in_tab_bar`]) draw no header of their own, the others still
/// draw one inside the body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chrome {
    /// The dock's tab bar height.
    pub tab_bar: f32,
    /// The tab body's inner margin, top and bottom together.
    pub body_margin: f32,
}

impl Chrome {
    /// The theme's at the default font: a 21 px tab bar, 4 px margins.
    pub const DEFAULT: Chrome = Chrome {
        tab_bar: 21.0,
        body_margin: 8.0,
    };

    /// What panel `id`'s leaf has on top of the C++ panel's height.
    pub fn over(&self, id: &str) -> f32 {
        // A leaf of a panel without a title tab (`NO_TITLE_TAB`) has no
        // tab bar (`hide_title_tabs`).
        let tab_bar = if NO_TITLE_TAB.contains(&id) {
            0.0
        } else {
            self.tab_bar
        };
        let own = tab_bar + self.body_margin;
        if header_in_tab_bar(id) {
            own - CPP_HEADER
        } else {
            own
        }
    }
}

/// The header row of a C++ panel (`PanelHelper` title row, `QTabWidget`
/// bar), part of its height: the Clock's 93 is this and its digits.
pub const CPP_HEADER: f32 = 25.0;

/// The panels whose title is the dock tab, with their ≡ in its corner
/// (`caspar_panel_status::style::panel_header` under `in_tab`, and
/// [`tab_bar_corner`]), so no header row of their own. Add a panel here
/// when it moves its header into the tab bar.
pub fn header_in_tab_bar(id: &str) -> bool {
    matches!(
        id,
        "Clock" | "ServerStatus" | "Activity" | "HttpLog" | "Performance" | "Library"
    )
}

/// What a panel that neither has a height nor expands keeps in Qt: its
/// `smartSizeHint`, the size hint raised to the widget's own minimum.
fn natural_height(id: &str) -> f32 {
    let q = qt_hints(id);
    q.hint.max(q.own_min)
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

/// One item of a Qt box layout, as `qGeomCalc` sees it (vertical sizes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxItem {
    /// `minimumSize`: never smaller.
    pub min: f32,
    /// `smartSizeHint`: what the item asks for.
    pub hint: f32,
    /// `maximumSize`: never taller.
    pub max: f32,
    /// The stretch factor it was added with.
    pub stretch: u32,
    /// Its size policy has the expand flag (a spacer from `addStretch`).
    pub expansive: bool,
    /// An empty item (a spacer): no spacing next to it.
    pub empty: bool,
}

impl BoxItem {
    /// A panel with a fixed height (`setFixedHeight`).
    pub fn fixed(height: f32) -> Self {
        Self {
            min: height,
            hint: height,
            max: height,
            stretch: 0,
            expansive: false,
            empty: false,
        }
    }

    /// A panel added with stretch 0 and a preferred policy: its size hint.
    pub fn preferred(hint: f32, min: f32) -> Self {
        Self {
            min: min.min(hint),
            hint,
            max: f32::INFINITY,
            stretch: 0,
            expansive: false,
            empty: false,
        }
    }

    /// An expanding panel: `setMinimumHeight(0)`, preferred policy, stretch 1.
    pub fn stretching(hint: f32, min: f32) -> Self {
        Self {
            stretch: 1,
            ..Self::preferred(hint, min)
        }
    }

    /// `addStretch()`: an empty, expanding spacer with stretch 0.
    pub fn spacer() -> Self {
        Self {
            min: 0.0,
            hint: 0.0,
            max: f32::INFINITY,
            stretch: 0,
            expansive: true,
            empty: true,
        }
    }
}

/// The QVBoxLayout spacing of a side column (`buildSideColumn`): 5 on macOS,
/// 4 elsewhere.
pub const COLUMN_SPACING: f32 = if cfg!(target_os = "macos") { 5.0 } else { 4.0 };

/// The heights a Qt box layout gives `items` in `space` pixels, `spacing`
/// between neighbouring non-empty items: `qGeomCalc` from
/// `qlayoutengine.cpp`, in pixels rounded the way it rounds them. Fixed
/// panels keep their height, stretch-0 panels their size hint, and the
/// stretching panels share the rest by stretch, each never below its own
/// size hint while the space allows: an Inspector that asks for more than
/// half keeps what it asks for and the Activity panel next to it gets the
/// remainder. With too little room every item gives up the same amount
/// below its hint, down to its minimum.
pub fn box_layout(items: &[BoxItem], space: f32, spacing: f32) -> Vec<f32> {
    let count = items.len();
    let mut size = vec![0.0f32; count];
    let mut done = vec![false; count];
    let mut c_hint = 0.0f32;
    let mut c_min = 0.0f32;
    let mut sum_stretch: u32 = 0;
    let mut sum_spacing = 0.0f32;
    let mut want_grow = false;
    let mut all_empty_nonstretch = true;
    let mut seen_non_empty = false;
    for item in items {
        c_hint += item.hint;
        c_min += item.min;
        sum_stretch += item.stretch;
        if !item.empty {
            if seen_non_empty {
                sum_spacing += spacing;
            }
            seen_non_empty = true;
        }
        want_grow = want_grow || item.expansive || item.stretch > 0;
        all_empty_nonstretch = all_empty_nonstretch && !want_grow && item.empty;
    }
    let space = space.round();
    if space < c_min + sum_spacing {
        // Below every minimum: each item gets its share of the minimums.
        let available = (space - sum_spacing).max(0.0);
        let mut fp = 0.0f64;
        for (i, item) in items.iter().enumerate() {
            fp += if c_min > 0.0 {
                f64::from(available) * f64::from(item.min) / f64::from(c_min)
            } else {
                0.0
            };
            let w = fp.round();
            size[i] = w as f32;
            fp -= w;
        }
        return size;
    }
    if space < c_hint + sum_spacing {
        // Between the minimums and the hints: take the same from each.
        let mut n = count;
        let mut overdraft = c_hint - (space - sum_spacing);
        for (i, item) in items.iter().enumerate() {
            if item.min >= item.hint {
                size[i] = item.hint;
                done[i] = true;
                n -= 1;
            }
        }
        let mut finished = n == 0;
        while !finished {
            finished = true;
            let mut fp = 0.0f64;
            for (i, item) in items.iter().enumerate() {
                if done[i] {
                    continue;
                }
                fp += f64::from(overdraft) / n as f64;
                let w = fp.round();
                size[i] = item.hint - w as f32;
                fp -= w;
                if size[i] < item.min {
                    done[i] = true;
                    size[i] = item.min;
                    finished = false;
                    overdraft -= item.hint - item.min;
                    n -= 1;
                    break;
                }
            }
        }
        return size;
    }
    // Room to spare.
    let mut n = count;
    let mut space_left = space - sum_spacing;
    for (i, item) in items.iter().enumerate() {
        if item.max <= item.hint
            || (want_grow && !item.expansive && item.stretch == 0)
            || (!all_empty_nonstretch && item.empty && !item.expansive && item.stretch == 0)
        {
            size[i] = item.hint;
            done[i] = true;
            space_left -= item.hint;
            sum_stretch -= item.stretch;
            n -= 1;
        }
    }
    loop {
        if n == 0 {
            break;
        }
        let mut surplus = 0.0f32;
        let mut deficit = 0.0f32;
        let mut fp = 0.0f64;
        for (i, item) in items.iter().enumerate() {
            if done[i] {
                continue;
            }
            fp += if sum_stretch > 0 {
                f64::from(space_left) * f64::from(item.stretch) / f64::from(sum_stretch)
            } else {
                f64::from(space_left) / n as f64
            };
            let w = fp.round();
            size[i] = w as f32;
            fp -= w;
            if size[i] < item.hint {
                deficit += item.hint - size[i];
            }
            if size[i] > item.max {
                surplus += size[i] - item.max;
            }
        }
        if deficit > 0.0 && surplus <= deficit {
            for (i, item) in items.iter().enumerate() {
                if !done[i] && size[i] < item.hint {
                    size[i] = item.hint;
                    done[i] = true;
                    space_left -= item.hint;
                    sum_stretch -= item.stretch;
                    n -= 1;
                }
            }
        }
        if surplus > 0.0 && surplus >= deficit {
            for (i, item) in items.iter().enumerate() {
                if !done[i] && size[i] > item.max {
                    size[i] = item.max;
                    done[i] = true;
                    space_left -= item.max;
                    sum_stretch -= item.stretch;
                    n -= 1;
                }
            }
        }
        if surplus == deficit {
            break;
        }
    }
    size
}

fn slot_item(slot: &PanelSlot) -> BoxItem {
    let min = slot.min_height.unwrap_or(0) as f32;
    let floor = |item: BoxItem| BoxItem {
        min: item.min.max(min),
        hint: item.hint.max(min),
        max: item.max.max(min),
        ..item
    };
    if slot.expands {
        // setMinimumHeight(0): the .ui minimum is gone, the size hints stay.
        let q = qt_hints(&slot.id);
        return floor(BoxItem::stretching(q.hint, q.min_hint));
    }
    match slot.height {
        Some(h) => floor(BoxItem::fixed(h as f32)),
        None => {
            let d = panel_registry::default_height(&slot.id);
            if d > 0 {
                floor(BoxItem::fixed(d as f32))
            } else {
                let q = qt_hints(&slot.id);
                floor(BoxItem::preferred(
                    natural_height(&slot.id),
                    q.min_hint.max(q.own_min),
                ))
            }
        }
    }
}

/// One side column (or one sub-column of a spanned group) as its QVBoxLayout
/// sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct ColumnBoxes {
    /// The layout items, top to bottom, spacers included.
    pub items: Vec<BoxItem>,
    /// Each item's panel (index into `tabs`), `None` for a spacer.
    owners: Vec<Option<usize>>,
    /// The panels, top to bottom.
    pub tabs: Vec<Tab>,
}

impl ColumnBoxes {
    fn new(items: &[ColumnItem]) -> Self {
        let mut column = Self {
            items: Vec::new(),
            owners: Vec::new(),
            tabs: Vec::new(),
        };
        for item in items {
            match item {
                ColumnItem::Panel(slot) => {
                    column.items.push(slot_item(slot));
                    column.owners.push(Some(column.tabs.len()));
                    column.tabs.push(Tab::Panel(slot.id.clone()));
                }
                ColumnItem::Stretch => {
                    column.items.push(BoxItem::spacer());
                    column.owners.push(None);
                }
            }
        }
        column
    }

    /// Each panel's height in a column `height` pixels tall with `spacing`
    /// between panels. The Qt layout runs on what is left after each
    /// leaf's [`Chrome`], which each panel then gets on top. egui_dock
    /// leaves no empty space, so what a spacer holds goes to the panel
    /// above it, or the first one below when it is on top.
    pub fn heights(&self, height: f32, spacing: f32, chrome: Chrome) -> Vec<f32> {
        let mut heights: Vec<f32> = self
            .tabs
            .iter()
            .map(|t| match t {
                Tab::Panel(id) => chrome.over(id),
                Tab::Rundown | Tab::SimpleMode => chrome.body_margin,
                _ => chrome.tab_bar + chrome.body_margin,
            })
            .collect();
        let space = height - heights.iter().sum::<f32>();
        let sizes = box_layout(&self.items, space.max(0.0), spacing);
        let mut last_panel: Option<usize> = None;
        let mut pending = 0.0f32;
        for (size, owner) in sizes.iter().zip(&self.owners) {
            match owner {
                Some(i) => {
                    heights[*i] += size + pending;
                    pending = 0.0;
                    last_panel = Some(*i);
                }
                None => match last_panel {
                    Some(i) => heights[i] += size,
                    None => pending += size,
                },
            }
        }
        heights
    }
}

/// Weights of one column of panels, `reference` pixels tall: the heights
/// the column's QVBoxLayout gives its panels ([`box_layout`]).
fn stack(items: &[ColumnItem], reference: f32, spacer: &mut usize) -> Plan {
    let column = ColumnBoxes::new(items);
    if column.tabs.is_empty() {
        *spacer += 1;
        return Plan::Leaf(Tab::Spacer(*spacer));
    }
    if column.tabs.len() == 1 {
        return Plan::Leaf(column.tabs[0].clone());
    }
    let heights = column.heights(reference, COLUMN_SPACING, Chrome::DEFAULT);
    Plan::Split {
        horizontal: false,
        parts: heights
            .into_iter()
            .zip(column.tabs)
            .map(|(w, t)| (w.max(1.0), Plan::Leaf(t)))
            .collect(),
    }
}

/// Every column of panels in `layout` with more than one panel.
pub fn columns(layout: &Layout) -> Vec<ColumnBoxes> {
    let mut out = Vec::new();
    for column in &layout.columns {
        match &column.content {
            ColumnContent::Side { items } => out.push(ColumnBoxes::new(items)),
            ColumnContent::Compound { rows } => {
                for row in rows {
                    if let CompoundRow::Segment { columns, .. } = row {
                        out.extend(columns.iter().map(|c| ColumnBoxes::new(c)));
                    }
                }
            }
            ColumnContent::Main { .. } | ColumnContent::Empty => {}
        }
    }
    out.retain(|c| c.tabs.len() > 1);
    out
}

/// Keeps every column of panels laid out as its QVBoxLayout would: fixed
/// panels at their height, the others at their size hint, expanding panels
/// sharing the rest ([`box_layout`]). Qt does this on every resize; here a
/// column is fitted again whenever its height changes (window resized,
/// layout rebuilt), so a separator dragged by hand stays where it was put
/// until then. A column whose panels were moved apart by dragging tabs is
/// left alone.
#[derive(Default, Debug)]
pub struct ColumnFit {
    columns: Vec<(ColumnBoxes, Option<f32>)>,
}

/// Whether panel `id`'s C++ widget changes its size hint with what it
/// shows, so its column lays out again: the Server Status grows a row per
/// server and a grid of channel locks, the Activity panel a row per item on
/// air (and a header per channel) until the row is swept. Its Rust panel
/// reports what it drew ([`ColumnFit::set_content_height`]); both draw top
/// down without filling the body, so what they drew does not depend on the
/// height they were given.
pub fn sizes_to_content(id: &str) -> bool {
    matches!(id, "ServerStatus" | "Activity")
}

impl ColumnFit {
    /// The size hint of panel `id` is now `height` (what its body drew, in
    /// C++ terms: see [`Chrome`]), as `updateGeometry` tells a Qt layout.
    /// Its minimum follows: the rows are labels and badges that do not
    /// shrink, so the C++ `minimumSizeHint` grows with them. A fixed panel
    /// ignores it; an expanding one (the Activity panel by default) still
    /// shares the spare height, but never gets less than its rows. The
    /// column is fitted again when the hint changed.
    pub fn set_content_height(&mut self, id: &str, height: f32) {
        let tab = Tab::Panel(id.to_string());
        for (column, fitted) in &mut self.columns {
            let Some(index) = column.tabs.iter().position(|t| *t == tab) else {
                continue;
            };
            let Some(item) = column
                .owners
                .iter()
                .position(|o| *o == Some(index))
                .map(|i| &mut column.items[i])
            else {
                continue;
            };
            if item.max.is_finite() {
                continue;
            }
            let height = height.round();
            if (item.hint - height).abs() >= 1.0 {
                item.hint = height;
                item.min = height;
                *fitted = None;
            }
        }
    }

    /// Takes the panels `ids` from a layout built again from the
    /// configuration (a height dragged, a panel collapsed or expanded): each
    /// one's item becomes the new layout's and its column is fitted again
    /// on the next [`apply`](Self::apply), as Qt lays out a box again after
    /// `setFixedHeight`. `false` when a panel is in no fitted column, or its
    /// column is made up differently now: then the dock must be built again.
    pub fn refresh(&mut self, layout: &Layout, ids: &[&str]) -> bool {
        let fresh = columns(layout);
        for id in ids {
            let tab = Tab::Panel((*id).to_string());
            let Some((column, fitted)) =
                self.columns.iter_mut().find(|(c, _)| c.tabs.contains(&tab))
            else {
                return false;
            };
            let Some(new) = fresh.iter().find(|c| c.tabs == column.tabs) else {
                return false;
            };
            if new.owners != column.owners {
                return false;
            }
            // Only this panel's item: the others keep what they drew
            // ([`set_content_height`](Self::set_content_height)).
            let index = column.tabs.iter().position(|t| *t == tab);
            let Some(item) = column.owners.iter().position(|o| *o == index) else {
                return false;
            };
            if new.items[item] != column.items[item] {
                column.items[item] = new.items[item];
                *fitted = None;
            }
        }
        true
    }

    /// For the columns of `layout`, none fitted yet.
    pub fn new(layout: &Layout) -> Self {
        Self {
            columns: columns(layout).into_iter().map(|c| (c, None)).collect(),
        }
    }

    /// Call after the dock is drawn (the split rects are then known).
    /// `separator` is the dock's separator width.
    pub fn apply(&mut self, state: &mut DockState<Tab>, separator: f32, chrome: Chrome) {
        let tree = state.main_surface_mut();
        for (column, fitted) in &mut self.columns {
            let Some(chain) = chain(tree, &column.tabs) else {
                continue;
            };
            let Node::Vertical(top) = &tree[chain[0]] else {
                continue;
            };
            let rect = top.rect();
            let height = rect.height();
            if !(height.is_finite() && height > 0.0) {
                continue;
            }
            if fitted.is_some_and(|f| (f - height).abs() < 0.5) {
                continue;
            }
            *fitted = Some(height);
            let heights = column.heights(height, separator, chrome);
            let mut y = rect.min.y;
            for (node, h) in chain.iter().zip(&heights) {
                let Node::Vertical(split) = &mut tree[*node] else {
                    break;
                };
                let node_height = rect.max.y - y;
                if node_height <= 0.0 {
                    break;
                }
                let fraction = (h + separator * 0.5) / node_height;
                split.fraction = fraction.clamp(0.0, 1.0);
                y += h + separator;
            }
        }
    }
}

/// The panel directly above the dock separator at `pos` (within `grab`
/// pixels of its middle), with the height of the column it is in: the
/// separator that stands in for that panel's `PanelResizeHandle`. `None`
/// off a separator, or when the cell above holds more than one panel.
pub fn panel_above_separator(
    state: &DockState<Tab>,
    pos: egui::Pos2,
    grab: f32,
) -> Option<(String, f32)> {
    let tree = state.main_surface();
    (0..tree.len()).map(NodeIndex).find_map(|node| {
        let Node::Vertical(split) = &tree[node] else {
            return None;
        };
        let rect = split.rect();
        let middle = rect.min.y + rect.height() * split.fraction;
        if (pos.y - middle).abs() > grab || !rect.x_range().contains(pos.x) {
            return None;
        }
        let left = node.left();
        if left.0 >= tree.len() {
            return None;
        }
        let Node::Leaf(leaf) = &tree[left] else {
            return None;
        };
        let [Tab::Panel(id)] = leaf.tabs() else {
            return None;
        };
        let mut top = node;
        while let Some(parent) = top.parent() {
            if !matches!(tree[parent], Node::Vertical(_)) {
                break;
            }
            top = parent;
        }
        let column = match &tree[top] {
            Node::Vertical(split) => split.rect().height(),
            _ => rect.height(),
        };
        Some((id.clone(), column))
    })
}

/// The vertical splits that stack `tabs` top to bottom as [`to_dock_state`]
/// builds them (each split's top child is a leaf holding the next tab, the
/// last split's bottom child the last tab), top first; `None` when the
/// dock no longer has them that way.
fn chain(tree: &egui_dock::Tree<Tab>, tabs: &[Tab]) -> Option<Vec<NodeIndex>> {
    let holds = |node: NodeIndex, tab: &Tab| {
        node.0 < tree.len() && matches!(&tree[node], Node::Leaf(leaf) if leaf.tabs().contains(tab))
    };
    let first = (0..tree.len())
        .map(NodeIndex)
        .find(|&n| holds(n, &tabs[0]))?;
    let mut node = first.parent()?;
    if node.left() != first {
        return None;
    }
    let mut out = Vec::new();
    for (i, tab) in tabs.iter().enumerate().take(tabs.len() - 1) {
        if !matches!(tree[node], Node::Vertical(_)) || !holds(node.left(), tab) {
            return None;
        }
        out.push(node);
        let next = node.right();
        if i + 2 == tabs.len() {
            return holds(next, &tabs[i + 1]).then_some(out);
        }
        if next.0 >= tree.len() {
            return None;
        }
        node = next;
    }
    None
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
        let min_width = |tab: &Tab| column_min_width(tab, clock_side_by_side);
        let tree = state.main_surface_mut();
        let shape = tree_shape(tree);
        if shape != self.shape || self.splits.len() != tree.len() {
            self.shape = shape;
            self.splits = vec![None; tree.len()];
        }
        for (index, slot) in self.splits.iter_mut().enumerate() {
            let node = NodeIndex(index);
            let Some((left, right)) = min_width_range(tree, node, &min_width) else {
                continue;
            };
            let Node::Horizontal(split) = &mut tree[node] else {
                continue;
            };
            let clamp = |f: f32| f.min(right).max(left).clamp(0.0, 1.0);
            let wanted = match *slot {
                // Untouched since it was set: aim for what was wanted.
                Some((wanted, set)) if (split.fraction - set).abs() <= 1e-6 => wanted,
                // New, or dragged: where it is now, within the minimums.
                _ => clamp(split.fraction),
            };
            let fraction = clamp(wanted);
            split.fraction = fraction;
            *slot = Some((wanted, fraction));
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

/// Panels that have no title tab in the original: their leaf's tab bar is
/// hidden while the panel is the leaf's only tab. `StatusBarWidget` is a
/// bare row added to the column; it is not wrapped in a tab widget, so
/// nothing is drawn above it (window-chrome item 7). Audio Levels' tabs are
/// its channels (`tabWidgetAudioLevels`), drawn by the panel itself, so a
/// title tab above them is one the original does not have (item 224). The
/// rundown column and Simple Mode ([`Tab::Rundown`], [`Tab::SimpleMode`])
/// have none either: see [`has_title_tab`].
pub const NO_TITLE_TAB: &[&str] = &["StatusBar", "AudioLevels"];

/// Whether `tab` shows a title tab above it when it is alone in its leaf:
/// not the panels of [`NO_TITLE_TAB`], the rundown column (its own tab row
/// of rundowns is its header) or Simple Mode (a bare grid over the main
/// column).
pub fn has_title_tab(tab: &Tab) -> bool {
    match tab {
        Tab::Panel(p) => !NO_TITLE_TAB.contains(&p.as_str()),
        Tab::Rundown | Tab::SimpleMode => false,
        Tab::EmptyColumn(_) | Tab::Spacer(_) => true,
    }
}

/// Hides the tab bar of every leaf that holds only a tab without a title
/// tab ([`has_title_tab`]), and shows it again on every other leaf (a panel
/// dragged in beside it brings its title back). Call before the dock is
/// drawn, with `DockArea::hidable_tab_bars(true)`.
pub fn hide_title_tabs(state: &mut DockState<Tab>) {
    let tree = state.main_surface_mut();
    for n in 0..tree.len() {
        if let Node::Leaf(leaf) = &mut tree[NodeIndex(n)] {
            let hidden = matches!(leaf.tabs(), [tab] if !has_title_tab(tab));
            leaf.tab_bar_hidden = hidden;
        }
    }
}

/// A panel with a fixed vertical size policy, as Qt lays it out: exactly as
/// tall as its size hint, growing and shrinking with its content. The Status
/// Bar is 20 px collapsed and grows while its history is open, and the panel
/// beside it (the Library, which expands) takes the rest. egui_dock has no
/// size hints, so the split above or below the panel's leaf is moved until
/// the leaf's body is the height asked for.
#[derive(Default, Debug)]
pub struct HeightFit;

impl HeightFit {
    /// Call after the dock is drawn. `wanted` is the body height the panel
    /// `id` asks for, its tab body's margins included. Only a leaf the panel
    /// has to itself is fitted. True when the split moved, so the frame
    /// should be drawn again.
    pub fn apply(&mut self, state: &mut DockState<Tab>, id: &str, wanted: f32) -> bool {
        let tree = state.main_surface_mut();
        let leaf = (0..tree.len()).map(NodeIndex).find(|&n| {
            matches!(&tree[n], Node::Leaf(leaf)
                if matches!(leaf.tabs(), [Tab::Panel(p)] if p == id))
        });
        let Some(leaf) = leaf else {
            return false;
        };
        let Some(parent) = leaf.parent() else {
            return false;
        };
        let Node::Leaf(l) = &tree[leaf] else {
            return false;
        };
        let have = l.viewport.height();
        let Node::Vertical(split) = &mut tree[parent] else {
            return false;
        };
        let total = split.rect().height();
        if !(have.is_finite() && total.is_finite() && total > 0.0 && have > 0.0)
            || (have - wanted).abs() < 0.5
        {
            return false;
        }
        let delta = (wanted - have) / total;
        let fraction = if leaf.is_left() {
            split.fraction + delta
        } else {
            split.fraction - delta
        };
        let fraction = fraction.clamp(0.0, 1.0);
        let moved = (fraction - split.fraction).abs() > f32::EPSILON;
        split.fraction = fraction;
        moved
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
/// `egui_dock` only knows fractions, so after each frame [`ColumnWidthFit::apply`]
/// turns the pixel widths into fractions: the requested ones on the first
/// frame the dock has a size, and on a window resize the side columns' widths
/// as they were (an operator may have dragged them), with the difference
/// going to the main column. Between resizes the fractions are left alone,
/// so dragging a separator works as before. Without a stretching column (a
/// layout with no main column) Qt shares out by the requested sizes, which
/// the weights already do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ColumnWidthFit {
    /// Requested width and whether it stretches, per column, left to right.
    columns: Vec<(f32, bool)>,
    /// The dock width the fractions were last set for.
    fitted: Option<f32>,
    /// Each column's width at that dock width.
    widths: Vec<f32>,
}

impl ColumnWidthFit {
    /// The columns of `layout`, not yet fitted.
    pub fn new(layout: &Layout) -> ColumnWidthFit {
        ColumnWidthFit {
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

    // difference: ui/panel-listed-two-layout-columns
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
        // Each panel has the dock's tab bar over what Qt gives it.
        let clock = 58.0 + Chrome::DEFAULT.over("Clock");
        assert_eq!(column[0].0, clock);
        assert_eq!(column[1].0, 900.0 - clock - COLUMN_SPACING);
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
        let clock = 58.0 + Chrome::DEFAULT.over("Clock");
        assert_eq!(column[0].0, clock);
        assert_eq!(column[1].0, 900.0 - clock - COLUMN_SPACING);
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
        let mut fit = ColumnWidthFit::new(&layout);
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
        let mut fit = ColumnWidthFit::new(&layout);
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
        let mut fit = ColumnWidthFit::new(&layout);
        // A single leaf where the column chain was.
        let mut other = DockState::new(vec![Tab::Rundown]);
        lay_out(&mut other, NodeIndex::root(), window(1452.0), 4.0);
        assert!(!fit.apply(&mut other, 4.0, &min_width));
        lay_out(&mut state, NodeIndex::root(), window(1452.0), 4.0);
        assert!(fit.apply(&mut state, 4.0, &min_width));
    }

    // difference: ui/no-panelresizehandle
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

    /// Library | Rundown, laid out `width` wide.
    fn library_and_rundown(state: &mut DockState<Tab>, width: f32) {
        state.main_surface_mut()[NodeIndex::root()].set_rect(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(width, 800.0),
        ));
    }

    fn split_fraction(state: &DockState<Tab>) -> f32 {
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
        // 1460 wide: the Library's 365 px are above its 200.
        library_and_rundown(&mut state, 1460.0);
        widths.apply(&mut state, false);
        assert_eq!(split_fraction(&state), 0.25);
        // A 700 px wide window (a small Remote Desktop screen at a high
        // scale): pulled up to 200 px.
        library_and_rundown(&mut state, 700.0);
        widths.apply(&mut state, false);
        assert!((split_fraction(&state) - 200.0 / 700.0).abs() < 1e-6);
        widths.apply(&mut state, false);
        // Back at the desk: 365 px again, not 200/700 of 1460 (417 px).
        library_and_rundown(&mut state, 1460.0);
        widths.apply(&mut state, false);
        assert_eq!(split_fraction(&state), 0.25);
        // The one-shot function remembers nothing: the old behaviour.
        library_and_rundown(&mut state, 700.0);
        enforce_min_widths(&mut state);
        library_and_rundown(&mut state, 1460.0);
        enforce_min_widths(&mut state);
        assert!((split_fraction(&state) - 200.0 / 700.0).abs() < 1e-6);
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
        assert_eq!(split_fraction(&state), 0.4);
        // Dragged below the minimum: held at the minimum, and that is kept.
        if let Node::Horizontal(split) = &mut state.main_surface_mut()[NodeIndex::root()] {
            split.fraction = 0.1;
        }
        widths.apply(&mut state, false);
        let at_minimum = 200.0 / 1460.0;
        assert!((split_fraction(&state) - at_minimum).abs() < 1e-6);
        library_and_rundown(&mut state, 2000.0);
        widths.apply(&mut state, false);
        assert!((split_fraction(&state) - at_minimum).abs() < 1e-6);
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

    fn library_over_status_bar(viewport: f32) -> DockState<Tab> {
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
        leaf.viewport = eframe::egui::Rect::from_min_max(
            eframe::egui::pos2(0.0, 1000.0 - viewport),
            eframe::egui::pos2(300.0, 1000.0),
        );
        state
    }

    fn root_fraction(state: &DockState<Tab>) -> f32 {
        match &state.main_surface()[NodeIndex::root()] {
            Node::Vertical(split) => split.fraction,
            _ => unreachable!(),
        }
    }

    #[test]
    fn the_status_bar_is_exactly_as_tall_as_it_asks() {
        // A 100 px body under the Library.
        let mut state = library_over_status_bar(100.0);
        let mut fit = HeightFit;
        assert!(!fit.apply(&mut state, "StatusBar", 100.0), "already fits");
        assert_eq!(root_fraction(&state), 0.9);
        // History open: 200 px more, from the Library.
        assert!(fit.apply(&mut state, "StatusBar", 300.0));
        assert!((root_fraction(&state) - 0.7).abs() < 1e-6);
        // Collapsed: the 20 px row and its margins, the rest to the Library,
        // as Qt does with a fixed size policy beside an expanding panel.
        let mut state = library_over_status_bar(100.0);
        assert!(fit.apply(&mut state, "StatusBar", 32.0));
        assert!((root_fraction(&state) - 0.968).abs() < 1e-6);
    }

    #[test]
    fn a_status_bar_sharing_its_leaf_is_left_alone() {
        let mut state = library_over_status_bar(100.0);
        let surface = state.main_surface_mut();
        let Node::Leaf(leaf) = &mut surface[NodeIndex(2)] else {
            unreachable!()
        };
        leaf.append_tab(Tab::Panel("Clock".into()));
        assert!(!HeightFit.apply(&mut state, "StatusBar", 32.0));
        assert_eq!(root_fraction(&state), 0.9);
    }

    #[test]
    fn panels_whose_tabs_are_their_content_have_no_title_tab() {
        // Window-chrome item 2 / work item 224: the C++ has no tab above the
        // channel tabs, the rundown tabs or Simple Mode's grid.
        for tab in [
            Tab::Panel("AudioLevels".into()),
            Tab::Panel("StatusBar".into()),
            Tab::Rundown,
            Tab::SimpleMode,
        ] {
            assert!(!has_title_tab(&tab), "{tab:?}");
        }
        for id in ["Library", "Clock", "Inspector", "Preview", "HttpLog"] {
            assert!(has_title_tab(&Tab::Panel(id.into())), "{id}");
        }
        let mut state = DockState::new(vec![Tab::Rundown]);
        hide_title_tabs(&mut state);
        let Node::Leaf(leaf) = &state.main_surface()[NodeIndex::root()] else {
            unreachable!()
        };
        assert!(leaf.tab_bar_hidden);
        let mut state = DockState::new(vec![Tab::Panel("AudioLevels".into())]);
        hide_title_tabs(&mut state);
        let Node::Leaf(leaf) = &state.main_surface()[NodeIndex::root()] else {
            unreachable!()
        };
        assert!(leaf.tab_bar_hidden);
        assert_eq!(
            Chrome::DEFAULT.over("AudioLevels"),
            Chrome::DEFAULT.body_margin
        );
    }

    #[test]
    fn only_a_status_bar_on_its_own_loses_its_title_tab() {
        let mut state = library_over_status_bar(100.0);
        hide_title_tabs(&mut state);
        let hidden = |state: &DockState<Tab>| -> Vec<bool> {
            let tree = state.main_surface();
            (0..tree.len())
                .filter_map(|n| match &tree[NodeIndex(n)] {
                    Node::Leaf(l) => Some(l.tab_bar_hidden),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(hidden(&state), [false, true], "Library keeps its tab");
        // A panel dragged in beside it: both titles come back.
        let Node::Leaf(leaf) = &mut state.main_surface_mut()[NodeIndex(2)] else {
            unreachable!()
        };
        leaf.append_tab(Tab::Panel("Clock".into()));
        hide_title_tabs(&mut state);
        assert_eq!(hidden(&state), [false, false]);
    }

    /// The C++ client's right column at its default size under Xvfb (a
    /// 1460x950 window, 920 px column), measured by `tools/layout-probe/`:
    /// Clock 93, Server Status 80, Activity 237, Trigger Banks 54, Http Log
    /// 200, Inspector 236.
    const CPP_RIGHT_COLUMN: [(&str, f32); 6] = [
        ("Clock", 93.0),
        ("ServerStatus", 80.0),
        ("Activity", 237.0),
        ("TriggerBanks", 54.0),
        ("HttpLog", 200.0),
        ("Inspector", 236.0),
    ];

    fn default_right_column() -> ColumnBoxes {
        struct WithClock;
        impl PanelSource for WithClock {
            fn exists(&self, id: &str) -> bool {
                panel_registry::contains(id)
            }
            fn fixed_height(&self, id: &str) -> i32 {
                if id == "Clock" {
                    93
                } else {
                    0
                }
            }
        }
        let layout = layout::build(&Config::schema_defaults(), &WithClock, 1080);
        let mut columns = columns(&layout);
        assert_eq!(columns.len(), 2, "both side columns");
        columns.remove(1)
    }

    #[test]
    fn the_right_column_gets_the_heights_the_cpp_client_gives_it() {
        let column = default_right_column();
        let tabs: Vec<Tab> = CPP_RIGHT_COLUMN
            .iter()
            .map(|(id, _)| Tab::Panel((*id).into()))
            .collect();
        assert_eq!(column.tabs, tabs);
        let cpp: Vec<f32> = CPP_RIGHT_COLUMN.iter().map(|(_, h)| *h).collect();
        assert_eq!(cpp_heights(&column, 920.0), cpp);
    }

    /// What `column` gives each panel in C++ terms (leaf minus [`Chrome`])
    /// when the C++ column would be `height` tall.
    fn cpp_heights(column: &ColumnBoxes, height: f32) -> Vec<f32> {
        let chrome = Chrome::DEFAULT;
        let over: Vec<f32> = column
            .tabs
            .iter()
            .map(|t| match t {
                Tab::Panel(id) => chrome.over(id),
                _ => unreachable!(),
            })
            .collect();
        let leaves = column.heights(height + over.iter().sum::<f32>(), COLUMN_SPACING, chrome);
        leaves.iter().zip(&over).map(|(h, o)| h - o).collect()
    }

    #[test]
    fn a_panel_with_its_own_header_row_gets_room_for_it() {
        let chrome = Chrome::DEFAULT;
        // Title in the tab: the tab bar and margins stand in for the C++
        // header row.
        assert_eq!(chrome.over("Clock"), 21.0 + 8.0 - CPP_HEADER);
        // Still a header row of its own under the tab.
        assert_eq!(chrome.over("Inspector"), 21.0 + 8.0);
    }

    #[test]
    fn an_expanding_panel_keeps_its_size_hint_before_sharing() {
        let items = [
            BoxItem::stretching(300.0, 100.0),
            BoxItem::stretching(50.0, 50.0),
            BoxItem::spacer(),
        ];
        // Room for both hints: an even share would give 200 each, but the
        // first asks for 300, keeps it, and the other gets the rest.
        assert_eq!(box_layout(&items, 400.0, 0.0), [300.0, 100.0, 0.0]);
        // Plenty of room: even shares, the spacer gets nothing.
        assert_eq!(box_layout(&items, 1000.0, 0.0), [500.0, 500.0, 0.0]);
        // Short of the hints: each gives up the same, down to its minimum.
        assert_eq!(box_layout(&items, 250.0, 0.0), [200.0, 50.0, 0.0]);
    }

    #[test]
    fn without_a_stretching_panel_the_spacer_takes_the_rest() {
        let items = [
            BoxItem::fixed(100.0),
            BoxItem::preferred(80.0, 80.0),
            BoxItem::spacer(),
        ];
        assert_eq!(box_layout(&items, 500.0, 4.0), [100.0, 80.0, 316.0]);
    }

    #[test]
    fn the_column_is_fitted_when_its_height_changes_and_left_alone_otherwise() {
        let column = default_right_column();
        let tabs = column.tabs.clone();
        let mut state = DockState::new(vec![tabs[0].clone()]);
        let mut node = NodeIndex::root();
        for tab in &tabs[1..] {
            let [_, new] =
                state
                    .main_surface_mut()
                    .split(node, Split::Below, 0.5, Node::leaf(tab.clone()));
            node = new;
        }
        let set_top = |state: &mut DockState<Tab>, height: f32| {
            state.main_surface_mut()[NodeIndex::root()].set_rect(
                eframe::egui::Rect::from_min_size(
                    eframe::egui::Pos2::ZERO,
                    eframe::egui::vec2(267.0, height),
                ),
            );
        };
        let top_fraction = |state: &DockState<Tab>| match &state.main_surface()[NodeIndex::root()] {
            Node::Vertical(split) => split.fraction,
            _ => unreachable!(),
        };
        let mut fit = ColumnFit {
            columns: vec![(column, None)],
        };
        let chrome = Chrome::DEFAULT;
        let height = 1000.0;
        set_top(&mut state, height);
        fit.apply(&mut state, 4.0, chrome);
        // The Clock: 93 px, its tab bar and margins in place of its C++
        // header, then half the separator.
        let clock_leaf = 93.0 + chrome.over("Clock");
        let clock = (clock_leaf + 2.0) / height;
        assert!((top_fraction(&state) - clock).abs() < 1e-6);
        // A separator dragged by hand stays while the height does.
        if let Node::Vertical(split) = &mut state.main_surface_mut()[NodeIndex::root()] {
            split.fraction = 0.3;
        }
        fit.apply(&mut state, 4.0, chrome);
        assert_eq!(top_fraction(&state), 0.3);
        // The window grows: fitted again, the Clock keeps its height.
        set_top(&mut state, 1200.0);
        fit.apply(&mut state, 4.0, chrome);
        assert!((top_fraction(&state) - (clock_leaf + 2.0) / 1200.0).abs() < 1e-6);
    }

    #[test]
    fn a_column_whose_panels_were_moved_apart_is_left_alone() {
        let column = default_right_column();
        let mut state = DockState::new(vec![Tab::Panel("Clock".into())]);
        state.main_surface_mut().split(
            NodeIndex::root(),
            Split::Below,
            0.5,
            Node::leaf(Tab::Panel("Inspector".into())),
        );
        state.main_surface_mut()[NodeIndex::root()].set_rect(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(267.0, 900.0),
        ));
        let mut fit = ColumnFit {
            columns: vec![(column, None)],
        };
        fit.apply(&mut state, 4.0, Chrome::DEFAULT);
        let Node::Vertical(split) = &state.main_surface()[NodeIndex::root()] else {
            unreachable!()
        };
        assert_eq!(split.fraction, 0.5);
    }

    #[test]
    fn the_server_status_grows_with_what_it_shows() {
        let column = default_right_column();
        let mut fit = ColumnFit {
            columns: vec![(column, Some(1046.0))],
        };
        // A server row and the lock grid: 170 px instead of the empty 80.
        fit.set_content_height("ServerStatus", 170.0);
        let (column, fitted) = &fit.columns[0];
        assert_eq!(*fitted, None, "laid out again");
        let heights = cpp_heights(column, 920.0);
        assert_eq!(heights[1], 170.0);
        // The Activity panel gives up the room, the Inspector keeps its share.
        assert_eq!(heights[2] + heights[5], 237.0 + 236.0 - 90.0);
        // A fixed panel does not take a drawn height.
        fit.columns[0].1 = Some(1046.0);
        fit.set_content_height("HttpLog", 400.0);
        assert_eq!(fit.columns[0].1, Some(1046.0));
    }

    #[test]
    fn the_activity_panel_grows_with_its_rows_and_gives_the_room_back() {
        let column = default_right_column();
        let mut fit = ColumnFit {
            columns: vec![(column, Some(1046.0))],
        };
        // Few rows: still an even share with the Inspector.
        fit.set_content_height("Activity", 120.0);
        let heights = cpp_heights(&fit.columns[0].0, 920.0);
        assert_eq!((heights[2], heights[5]), (237.0, 236.0));
        // Many rows: the Activity panel keeps them all, the Inspector, past
        // its own size hint, gives up the rest.
        fit.set_content_height("Activity", 300.0);
        assert_eq!(fit.columns[0].1, None, "laid out again");
        let heights = cpp_heights(&fit.columns[0].0, 920.0);
        assert_eq!(heights[2], 300.0);
        assert_eq!(heights[5], 237.0 + 236.0 - 300.0);
        // Rows swept: back to the even share.
        fit.set_content_height("Activity", 63.0);
        let heights = cpp_heights(&fit.columns[0].0, 920.0);
        assert_eq!((heights[2], heights[5]), (237.0, 236.0));
    }
}
