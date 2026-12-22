//! The main window's panels laid out as the C++ `MainWindow::rebuildLayout`
//! lays them out, drawn by us (work item EL-10, docs/egui-limits.md).
//!
//! The original is a horizontal `QSplitter` of columns. A side column is a
//! `QVBoxLayout` of panels with fixed heights, size hints, stretch factors,
//! `addStretch` spacers (empty space, not handed to a panel) and a 6 px
//! `PanelResizeHandle` under every resizable panel. Neighbouring columns a
//! panel spans become one `QGridLayout` of span rows and segment rows, each
//! segment row a `QSplitter` of sub-columns whose handles move together.
//! Every panel is a `QTabWidget`: a tab bar with the panel's title and its
//! ≡ in the corner, over the page.
//!
//! [`PanelDock`] keeps a [`Layout`] (what `layout::build` read from the
//! configuration) and what the operator changed since it was built: column
//! widths, dragged panel heights. [`PanelDock::geometry`] places everything
//! for a window rect ([`box_layout`] is `qGeomCalc`, on the C++ panels' size
//! hints from [`qt_hints`]), and [`PanelDock::show`] draws and drives it.
//! Nothing is placed by fractions, so a fixed panel is exactly as tall as
//! its height, whatever the window does.

use crate::color::ToColor32;
use eframe::egui;
use egui::{Color32, Rect};
use std::collections::BTreeMap;

use crate::layout::{ColumnContent, ColumnItem, CompoundRow, Layout, PanelSlot};
use caspar_common::panel_registry;

/// Draws `add` (a panel's ≡ menu button) at the right end of the dock tab
/// bar above the tab body `ui` is drawing in, where the original's
/// `QTabWidget::setCornerWidget` puts it. Panels whose title is the dock tab
/// use this instead of a header row of their own, so the window shows one
/// header per panel, as Qt does (item 183).
///
/// The tab bar is found from the body: it sits right above the body's clip
/// rect, as tall as the frames drawn this frame make it ([`FrameStyle`],
/// else [`crate::theme::tab_bar_height`]). As the C++ corner widget, the
/// button's right edge is the tab widget's and its top 1 px under the bar's
/// (measured by tools/visual/geometry: x 1434 for a 1456 right edge, y 28
/// for a bar at 27 in Flat, 29 for Curve's 24 px bar).
pub fn tab_bar_corner(ui: &egui::Ui, id: egui::Id, add: impl FnOnce(&mut egui::Ui)) {
    const BUTTON: f32 = 22.0;
    let bar = ui
        .ctx()
        .data(|d| d.get_temp::<f32>(bar_height_key()))
        .unwrap_or_else(|| crate::theme::tab_bar_height(&ui.ctx().global_style()));
    // The body's clip rect is the whole tab body, pane frame included.
    let body = ui.clip_rect();
    let bar_top = body.top() - bar;
    let right = body.right();
    let pos = egui::pos2(right, bar_top + 1.0 + ((bar - BUTTON) / 2.0).max(0.0));
    crate::focus_return::not_a_window(ui.ctx(), id);
    egui::Area::new(id)
        .order(egui::Order::Middle)
        .pivot(egui::Align2::RIGHT_TOP)
        .fixed_pos(pos)
        .constrain(false)
        .show(ui.ctx(), |ui| {
            // `setFixedSize(22, 22)`: the "≡" centred in a 22 px square.
            let glyph = ui
                .painter()
                .layout_no_wrap(
                    "\u{2261}".into(),
                    egui::TextStyle::Button.resolve(ui.style()),
                    egui::Color32::WHITE,
                )
                .size()
                .x;
            ui.spacing_mut().button_padding = egui::vec2(((BUTTON - glyph) / 2.0).max(1.0), 1.0);
            ui.spacing_mut().interact_size.y = BUTTON;
            add(ui);
        });
}

/// Where [`PanelFrame::remember`] leaves the bar height for
/// [`tab_bar_corner`].
fn bar_height_key() -> egui::Id {
    egui::Id::unique("caspar-dock-bar-height")
}

/// What a placed panel shows.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    /// A panel by its registry id.
    Panel(String),
    /// The main column: the rundown.
    Rundown,
    /// The main column in Simple Mode: the button grid.
    SimpleMode,
}

impl Tab {
    /// The key panels and checks know it by: the registry id, `Rundown` or
    /// `SimpleMode`.
    pub fn key(&self) -> &str {
        match self {
            Tab::Panel(id) => id,
            Tab::Rundown => "Rundown",
            Tab::SimpleMode => "SimpleMode",
        }
    }
}

/// What a panel's C++ widget tells its column's QVBoxLayout, in pixels:
/// `sizeHint`, `minimumSizeHint` and the minimum height its `.ui` sets
/// (0 for none). Measured from the C++ client under Xvfb (Qt 6.4, Fusion,
/// the default 12 px font, `tools/layout-probe/`), the panel's own header
/// row included. The dock tab above each Rust panel is extra and not in
/// these ([`Chrome`] adds it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QtHints {
    /// `sizeHint().height()`.
    pub hint: f32,
    /// `minimumSizeHint().height()`.
    pub min_hint: f32,
    /// `minimumHeight()` from the widget's `.ui`, before the layout sets any.
    pub own_min: f32,
}

/// [`QtHints`] of panel `id`; an unknown panel gets 150 px.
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
/// A C++ panel's height includes its own header row (`CPP_HEADER`, the
/// `QTabWidget` bar or title row). A Rust leaf has the dock's tab bar and
/// the tab body's margins; panels whose title is the dock tab
/// ([`header_in_tab_bar`]) draw no header of their own, the others still
/// draw one inside the body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chrome {
    /// The dock's tab bar height.
    pub tab_bar: f32,
    /// Each panel's, as [`crate::theme::PANEL_TAB_WIDGETS`] lists them.
    pub panel_bars: [f32; crate::theme::PANEL_TAB_WIDGETS.len()],
    /// The pane frame round the page, each side.
    pub pane: f32,
    /// The page's inner margin, top and bottom together, for a panel whose
    /// C++ page layout is not ported ([`qt_page`] has none).
    pub body_margin: f32,
}

impl Chrome {
    /// Flat's at the default font: a 22 px tab bar, a 1 px pane frame, and
    /// 4 px margins where the page is not ported.
    pub const DEFAULT: Chrome = Chrome {
        tab_bar: 22.0,
        panel_bars: [22.0; crate::theme::PANEL_TAB_WIDGETS.len()],
        pane: 1.0,
        body_margin: 8.0,
    };

    /// Panel `id`'s tab bar height.
    pub fn bar(&self, id: &str) -> f32 {
        crate::theme::panel_tab_index(id).map_or(self.tab_bar, |i| self.panel_bars[i])
    }

    /// What panel `id`'s leaf has on top of the C++ panel's height.
    pub fn over(&self, id: &str) -> f32 {
        // A panel without a title tab (`NO_TITLE_TAB`) is a bare widget in
        // the column: no bar, no page margins. One that draws its own tab
        // widget (`OWN_TAB_WIDGET`) has its header inside the C++ height.
        if bare(id) {
            return 0.0;
        }
        if header_in_tab_bar(id) {
            // The leaf is the C++ QTabWidget; the C++ heights are Flat's.
            self.bar(id) + 2.0 * self.pane - CPP_FRAME
        } else {
            // The panel draws its own header row: everything the dock adds
            // is extra.
            self.bar(id) + 2.0 * self.pane + self.body_margin
        }
    }
}

/// The header of a C++ panel's `QTabWidget` in Flat, part of its height:
/// the 22 px tab bar and the pane's 1 px frame over and under the page.
pub const CPP_FRAME: f32 = 24.0;

/// What a C++ panel puts round its `QTabWidget` page's contents, measured
/// with tools/visual/geometry (item 407): the gap above the tab widget
/// inside the panel (the Clock's tab widget is 1 px under the panel's top)
/// and the page layout's contents margins (left, top, right, bottom).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QtPage {
    /// Space above the tab bar, inside the panel's height.
    pub top_gap: f32,
    /// The page layout's margins: left, top, right, bottom.
    pub margins: [f32; 4],
}

/// The ported page of panel `id`, for the panels whose title is the dock
/// tab ([`header_in_tab_bar`]); `None` for the rest, which get
/// [`FrameStyle::page_margin`] round their own header row.
pub fn qt_page(id: &str) -> Option<QtPage> {
    let page = |top_gap: f32, margins: [f32; 4]| Some(QtPage { top_gap, margins });
    match id {
        // ClockWidget.ui: the tab widget under a 1 px layout margin, the
        // two cards 1 px from the page's sides.
        "Clock" => page(1.0, [1.0, 0.0, 1.0, 0.0]),
        // ServerStatus/Activity: straight in the column, 4/2 page margins.
        "ServerStatus" | "Activity" | "TriggerBanks" => page(0.0, [4.0, 2.0, 4.0, 2.0]),
        // HttpResponsePanelWidget: 1 px over the tab widget, the table on
        // the whole page.
        "HttpLog" => page(1.0, [0.0; 4]),
        // PerformancePanelWidget: 8/4 page margins.
        "Performance" => page(1.0, [8.0, 4.0, 8.0, 4.0]),
        _ => None,
    }
}

/// The panels whose title is the dock tab, with their ≡ in its corner
/// (`caspar_panel_status::style::panel_header` under `in_tab`, and
/// [`tab_bar_corner`]), so no header row of their own. Add a panel here
/// when it moves its header into the tab bar.
pub fn header_in_tab_bar(id: &str) -> bool {
    matches!(
        id,
        "Clock" | "ServerStatus" | "Activity" | "TriggerBanks" | "HttpLog" | "Performance"
    )
}

/// What a panel that neither has a height nor expands keeps in Qt: its
/// `smartSizeHint`, the size hint raised to the widget's own minimum.
fn natural_height(id: &str) -> f32 {
    let q = qt_hints(id);
    q.hint.max(q.own_min)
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
/// below its hint, down to its minimum; below the minimums the biggest are
/// cut first.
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
    if count == 0 {
        return size;
    }
    if space < c_min + sum_spacing {
        // Below every minimum the biggest minimums are cut first, down to
        // the same size each, the odd pixels spread from the first. (QBoxLayout
        // and QSplitter pass no spacer, so the spacing stays.)
        let space_left = (space - sum_spacing) as i64;
        let mut minimums: Vec<i64> = items.iter().map(|i| i.min.round() as i64).collect();
        minimums.sort_unstable();
        let mut sum = 0i64;
        let mut idx = 0usize;
        let mut space_used = 0i64;
        let mut current = 0i64;
        while idx < count && space_used < space_left {
            current = minimums[idx];
            space_used = sum + current * (count - idx) as i64;
            sum += current;
            idx += 1;
        }
        let idx = idx.saturating_sub(1);
        let deficit = space_used - space_left;
        let left = (count - idx) as i64;
        let per_item = deficit / left;
        let remainder = deficit % left;
        let max_value = current - per_item;
        let mut rest = 0i64;
        for (i, item) in items.iter().enumerate() {
            let mut max_v = max_value;
            rest += remainder;
            if rest >= left {
                max_v -= 1;
                rest -= left;
            }
            // Qt would go negative with no room at all; nothing to draw then.
            size[i] = (item.min.round() as i64).min(max_v).max(0) as f32;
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
    // Room to spare (Qt 6.4's branch): items that cannot grow get their
    // hint first; the rest is shared by stretch, else among the expanding
    // items, else evenly, and whoever falls short of its hint or past its
    // maximum is settled there and the rest shared again.
    let mut n = count;
    let mut space_left = space - sum_spacing;
    let _ = want_grow;
    let mut expanding_count = items.iter().filter(|i| i.expansive).count();
    for (i, item) in items.iter().enumerate() {
        if item.max <= item.hint
            || (!all_empty_nonstretch && item.empty && !item.expansive && item.stretch == 0)
        {
            size[i] = item.hint;
            done[i] = true;
            space_left -= item.hint;
            sum_stretch -= item.stretch;
            if item.expansive {
                expanding_count -= 1;
            }
            n -= 1;
        }
    }
    loop {
        let mut surplus = 0.0f32;
        let mut deficit = 0.0f32;
        let mut fp = 0.0f64;
        for (i, item) in items.iter().enumerate() {
            if done[i] {
                continue;
            }
            fp += if sum_stretch > 0 {
                f64::from(space_left) * f64::from(item.stretch) / f64::from(sum_stretch)
            } else if expanding_count > 0 {
                if item.expansive {
                    f64::from(space_left) / expanding_count as f64
                } else {
                    0.0
                }
            } else {
                f64::from(space_left) / n.max(1) as f64
            };
            let w = fp.round();
            size[i] = w as f32;
            fp -= w;
            if size[i] < item.hint {
                deficit += item.hint - size[i];
            } else if size[i] > item.max {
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
                    if item.expansive {
                        expanding_count -= 1;
                    }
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
                    if item.expansive {
                        expanding_count -= 1;
                    }
                    n -= 1;
                }
            }
        }
        if n == 0 || surplus == deficit {
            break;
        }
    }
    size
}

/// The vertical `QSizePolicy` of a panel's C++ widget (MainWindow.ui, the
/// panel's own .ui or constructor), measured with `tools/layout-probe`.
/// `rebuildLayout` changes it only for expanding panels; a fixed or
/// resizable panel that gets no height from the layout keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VPolicy {
    /// `Fixed`: exactly its size hint.
    Fixed,
    /// `Preferred`: its hint, shrinks to its minimum, grows when nothing
    /// expands.
    Preferred,
    /// `Maximum`: never taller than its hint (the status tab widgets).
    Maximum,
    /// `Expanding`: takes a share of the spare room (the Library).
    Expanding,
    /// `MinimumExpanding`: never under its hint, takes spare room (the
    /// Inspector, with vertical stretch 1).
    MinimumExpanding,
}

/// [`VPolicy`] and vertical stretch of panel `id`.
pub fn v_policy(id: &str) -> (VPolicy, u32) {
    match id {
        "AudioLevels" | "Preview" | "Duration" | "Live" | "StatusBar" => (VPolicy::Fixed, 0),
        "ServerStatus" | "Activity" | "TriggerBanks" => (VPolicy::Maximum, 0),
        "Library" => (VPolicy::Expanding, 0),
        "Inspector" => (VPolicy::MinimumExpanding, 1),
        _ => (VPolicy::Preferred, 0),
    }
}

/// What a panel the layout gives no height asks its QVBoxLayout for: its
/// size hint and `qSmartMinSize` / `qSmartMaxSize` under its own
/// [`VPolicy`], with its vertical stretch.
fn policy_item(id: &str) -> BoxItem {
    let q = qt_hints(id);
    let hint = natural_height(id);
    let shrink_min = q.min_hint.max(q.own_min).min(hint);
    let (policy, stretch) = v_policy(id);
    let preferred = BoxItem::preferred(hint, shrink_min);
    match policy {
        VPolicy::Fixed => BoxItem::fixed(hint),
        VPolicy::Preferred => preferred,
        VPolicy::Maximum => BoxItem {
            max: hint,
            ..preferred
        },
        VPolicy::Expanding => BoxItem {
            expansive: true,
            stretch,
            ..preferred
        },
        VPolicy::MinimumExpanding => BoxItem {
            min: hint,
            expansive: true,
            stretch,
            ..preferred
        },
    }
}

/// Whether the layout gives `slot` a fixed height: its own, the stored one
/// or its default.
fn sized(slot: &PanelSlot) -> bool {
    !slot.expands && (slot.height.is_some() || panel_registry::default_height(&slot.id) > 0)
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
            // A panel with a default height has it as its own fixed height
            // too (its .ui or constructor), so a resizable one with nothing
            // stored keeps it; the others are left to their size policy.
            let d = panel_registry::default_height(&slot.id);
            if d > 0 {
                floor(BoxItem::fixed(d as f32))
            } else {
                floor(policy_item(&slot.id))
            }
        }
    }
}

/// Each item of a column with what it is.
#[derive(Clone, Debug, PartialEq)]
enum Entry {
    /// A panel: the leaf box is its C++ height plus `chrome`.
    Panel {
        /// Its id.
        id: String,
        /// What its leaf has on top of the C++ height ([`Chrome::over`]).
        chrome: f32,
    },
    /// The `PanelResizeHandle` under resizable panel `id`.
    Handle(String),
    /// `addStretch()`: empty space.
    Spacer,
}

/// One side column (or one sub-column of a spanned group) as its QVBoxLayout
/// sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct ColumnBoxes {
    /// The layout items, top to bottom, spacers and resize handles included,
    /// in C++ pixels.
    pub items: Vec<BoxItem>,
    entries: Vec<Entry>,
    /// The panels, top to bottom.
    pub tabs: Vec<Tab>,
}

/// Height of a `PanelResizeHandle` (`setFixedHeight(6)`).
pub const RESIZE_HANDLE: f32 = 6.0;
/// The least a `PanelResizeHandle` drags its panel to.
pub const RESIZE_MIN: f32 = 80.0;
/// A spanned columns' segment splitter handle: `setHandleWidth(6)`.
pub const SPLITTER_HANDLE: f32 = 6.0;
/// The main splitter's handle between columns: under the stylesheets
/// `PM_SplitterWidth` is the `QSplitter::handle` image's width, and
/// SplitterHorizontal.png is 5 px wide in all three stylesheets (measured: columns at 4..204 and
/// 209.., tools/visual/geometry, item 407).
pub const COLUMN_HANDLE: f32 = 5.0;
/// `QGridLayout` spacing of a spanned group, both ways.
pub const GRID_SPACING: f32 = 4.0;

/// What the operator changed since the layout was built, and what the
/// panels report about themselves, that the column layouts read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overrides {
    /// Heights dragged with a `PanelResizeHandle`, C++ pixels: the panel
    /// (or a span's cell) is fixed at it, as `setFixedHeight` leaves it.
    pub dragged: BTreeMap<String, f32>,
    /// Size hints of panels that grow with what they show
    /// ([`sizes_to_content`]), C++ pixels.
    pub content: BTreeMap<String, f32>,
    /// Panels with a fixed vertical size policy whose hint changes (the
    /// Status Bar opens its history): exactly this tall, C++ pixels.
    pub fixed: BTreeMap<String, f32>,
}

impl Overrides {
    /// `sized`: the layout set the panel's height (`setFixedHeight`).
    fn apply(&self, id: &str, item: BoxItem, resizable: bool, sized: bool) -> BoxItem {
        if resizable {
            if let Some(h) = self.dragged.get(id) {
                return BoxItem::fixed(*h);
            }
        }
        if let Some(h) = self.fixed.get(id) {
            return BoxItem::fixed(h.round());
        }
        if let Some(h) = self.content.get(id) {
            // The rows are labels and badges that do not shrink, so the
            // C++ minimumSizeHint grows with them. A panel at a fixed height
            // ignores it; a Maximum one is capped at the new hint.
            if sized || v_policy(id).0 == VPolicy::Fixed {
                return item;
            }
            let h = h.round();
            return BoxItem {
                hint: h,
                min: h,
                max: if item.max.is_finite() { h } else { item.max },
                ..item
            };
        }
        item
    }
}

impl ColumnBoxes {
    /// The column `items` as Qt sees it, with `overrides` and `chrome`.
    pub fn new(items: &[ColumnItem], overrides: &Overrides, chrome: Chrome) -> Self {
        let mut column = Self {
            items: Vec::new(),
            entries: Vec::new(),
            tabs: Vec::new(),
        };
        for item in items {
            match item {
                ColumnItem::Panel(slot) => {
                    let resizable = slot.resize_handle;
                    column.items.push(overrides.apply(
                        &slot.id,
                        slot_item(slot),
                        resizable,
                        sized(slot),
                    ));
                    column.entries.push(Entry::Panel {
                        id: slot.id.clone(),
                        chrome: chrome.over(&slot.id),
                    });
                    column.tabs.push(Tab::Panel(slot.id.clone()));
                    if resizable {
                        column.items.push(BoxItem::fixed(RESIZE_HANDLE));
                        column.entries.push(Entry::Handle(slot.id.clone()));
                    }
                }
                ColumnItem::Stretch => {
                    column.items.push(BoxItem::spacer());
                    column.entries.push(Entry::Spacer);
                }
            }
        }
        column
    }

    fn chrome_total(&self) -> f32 {
        self.entries
            .iter()
            .map(|e| match e {
                Entry::Panel { chrome, .. } => *chrome,
                _ => 0.0,
            })
            .sum()
    }

    /// Each item's height in a column `height` pixels tall with `spacing`
    /// between items, leaf chrome included. The Qt layout runs on what is
    /// left after each panel's [`Chrome`], which each panel then gets on
    /// top. A spacer's height stays empty, as in Qt.
    pub fn item_heights(&self, height: f32, spacing: f32) -> Vec<f32> {
        let space = height - self.chrome_total();
        let sizes = box_layout(&self.items, space.max(0.0), spacing);
        sizes
            .iter()
            .zip(&self.entries)
            .map(|(size, entry)| match entry {
                Entry::Panel { chrome, .. } => size + chrome,
                _ => *size,
            })
            .collect()
    }

    /// Each panel's leaf height (tab bar and body), top to bottom.
    pub fn heights(&self, height: f32, spacing: f32) -> Vec<f32> {
        self.item_heights(height, spacing)
            .into_iter()
            .zip(&self.entries)
            .filter(|(_, e)| matches!(e, Entry::Panel { .. }))
            .map(|(h, _)| h)
            .collect()
    }

    /// What the column asks for (`sizeHint`) and needs (`minimumSize`),
    /// chrome included.
    fn hint_and_min(&self, spacing: f32) -> (f32, f32) {
        let spacings = self
            .items
            .iter()
            .filter(|i| !i.empty)
            .count()
            .saturating_sub(1) as f32
            * spacing;
        let hint: f32 = self.items.iter().map(|i| i.hint).sum();
        let min: f32 = self.items.iter().map(|i| i.min).sum();
        let chrome = self.chrome_total();
        (hint + spacings + chrome, min + spacings + chrome)
    }

    fn has_expanding(&self) -> bool {
        self.items.iter().any(|i| i.stretch > 0)
    }
}

/// Every column of panels in `layout`, defaults only, for checks.
pub fn columns(layout: &Layout) -> Vec<ColumnBoxes> {
    let none = Overrides::default();
    let mut out = Vec::new();
    for column in &layout.columns {
        match &column.content {
            ColumnContent::Side { items } => {
                out.push(ColumnBoxes::new(items, &none, Chrome::DEFAULT))
            }
            ColumnContent::Compound { rows } => {
                for row in rows {
                    if let CompoundRow::Segment { columns, .. } = row {
                        out.extend(
                            columns
                                .iter()
                                .map(|c| ColumnBoxes::new(c, &none, Chrome::DEFAULT)),
                        );
                    }
                }
            }
            ColumnContent::Main { .. } | ColumnContent::Empty => {}
        }
    }
    out.retain(|c| !c.tabs.is_empty());
    out
}

/// Whether panel `id`'s C++ widget changes its size hint with what it
/// shows, so its column lays out again: the Server Status grows a row per
/// server and a grid of channel locks, the Activity panel a row per item on
/// air (and a header per channel) until the row is swept. Its Rust panel
/// reports what it drew ([`PanelDock::set_content_height`]); both draw top
/// down without filling the body, so what they drew does not depend on the
/// height they were given.
pub fn sizes_to_content(id: &str) -> bool {
    matches!(id, "ServerStatus" | "Activity")
}

/// A panel listed in two columns shows once, in the last: `MainWindow`
/// adds each column's widgets in column order, and adding a widget a second
/// time moves it, so the earlier column loses it. The column it leaves
/// keeps its other panels and its place, as the container does.
fn keep_last(layout: &mut Layout) {
    fn ids(items: &[ColumnItem], out: &mut Vec<String>) {
        for item in items {
            if let ColumnItem::Panel(slot) = item {
                out.push(slot.id.clone());
            }
        }
    }
    let mut order: Vec<String> = Vec::new();
    for column in &layout.columns {
        match &column.content {
            ColumnContent::Side { items } => ids(items, &mut order),
            ColumnContent::Compound { rows } => {
                for row in rows {
                    match row {
                        CompoundRow::Span {
                            panel: Some(slot), ..
                        } => order.push(slot.id.clone()),
                        CompoundRow::Segment { columns, .. } => {
                            columns.iter().for_each(|c| ids(c, &mut order))
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    let mut remaining: BTreeMap<String, usize> = BTreeMap::new();
    for id in &order {
        *remaining.entry(id.clone()).or_default() += 1;
    }
    let keep = |remaining: &mut BTreeMap<String, usize>, id: &str| -> bool {
        let left = remaining.get_mut(id).map_or(0, |n| {
            *n -= 1;
            *n
        });
        left == 0
    };
    let filter = |remaining: &mut BTreeMap<String, usize>, items: &mut Vec<ColumnItem>| {
        items.retain(|item| match item {
            ColumnItem::Panel(slot) => keep(remaining, &slot.id),
            ColumnItem::Stretch => true,
        })
    };
    for column in &mut layout.columns {
        match &mut column.content {
            ColumnContent::Side { items } => filter(&mut remaining, items),
            ColumnContent::Compound { rows } => {
                for row in rows.iter_mut() {
                    match row {
                        CompoundRow::Span { panel, .. } => {
                            if panel
                                .as_ref()
                                .is_some_and(|slot| !keep(&mut remaining, &slot.id))
                            {
                                *panel = None;
                            }
                        }
                        CompoundRow::Segment { columns, .. } => {
                            for c in columns.iter_mut() {
                                filter(&mut remaining, c);
                            }
                        }
                        CompoundRow::Stretch => {}
                    }
                }
            }
            _ => {}
        }
    }
}

/// A handle the operator drags.
#[derive(Clone, Debug, PartialEq)]
pub enum Handle {
    /// The main splitter's handle right of column `left`.
    Column {
        /// The column on its left.
        left: usize,
    },
    /// The handle right of sub-column `left` in the segment row `row` of
    /// the spanned column `column`. Each segment row has its own (the C++
    /// has one QSplitter per segment), and they move together, as the C++
    /// syncs its segment splitters on `splitterMoved`.
    Segment {
        /// The spanned column.
        column: usize,
        /// The column's row the splitter is in.
        row: usize,
        /// The sub-column on its left.
        left: usize,
    },
    /// The `PanelResizeHandle` under panel `id` (or under a spanned panel's
    /// cell).
    Panel {
        /// The panel.
        id: String,
        /// The panel's (or the cell's) height now, C++ pixels.
        height: f32,
        /// `maxColumnHeight`: the most it may be dragged to.
        max: f32,
    },
}

/// One thing placed in the window.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    /// A panel's box: its tab bar and page.
    Panel {
        /// What it shows.
        tab: Tab,
        /// Where.
        rect: Rect,
    },
    /// A handle.
    Handle {
        /// Which.
        handle: Handle,
        /// Where.
        rect: Rect,
    },
}

/// Everything placed for one window size.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Geometry {
    /// Panels and handles, in drawing order.
    pub pieces: Vec<Piece>,
    /// Each column's rect, left to right.
    pub columns: Vec<Rect>,
}

impl Geometry {
    /// Where `tab` is, if it is placed.
    pub fn rect(&self, tab: &Tab) -> Option<Rect> {
        self.pieces.iter().find_map(|p| match p {
            Piece::Panel { tab: t, rect } if t == tab => Some(*rect),
            _ => None,
        })
    }

    /// The placed panels, in order.
    pub fn tabs(&self) -> Vec<Tab> {
        self.pieces
            .iter()
            .filter_map(|p| match p {
                Piece::Panel { tab, .. } => Some(tab.clone()),
                Piece::Handle { .. } => None,
            })
            .collect()
    }

    /// One `PROBE column <i> at x,y WxH` line per column, then one
    /// `PROBE leaf <id> at x,y WxH` line per panel, logical pixels from
    /// `origin` (the window's top left), for comparing with the C++
    /// client's `tools/layout-probe` (item 376's tests/visual/layouts).
    pub fn probe_lines(&self, origin: egui::Pos2) -> String {
        let mut out = String::new();
        for (i, column) in self.columns.iter().enumerate() {
            let r = column.translate(-origin.to_vec2());
            out.push_str(&format!(
                "PROBE column {i} at {},{} {}x{}\n",
                r.left().round(),
                r.top().round(),
                r.width().round(),
                r.height().round()
            ));
        }
        for piece in &self.pieces {
            if let Piece::Panel { tab, rect } = piece {
                let r = rect.translate(-origin.to_vec2());
                out.push_str(&format!(
                    "PROBE leaf {} at {},{} {}x{}\n",
                    tab.key(),
                    r.left().round(),
                    r.top().round(),
                    r.width().round(),
                    r.height().round()
                ));
            }
        }
        out
    }
}

/// The narrowest a panel may be: `qSmartMinSize`'s width of the C++ widget,
/// which is the widget's own `minimumWidth` where it has one and its
/// `minimumSizeHint` otherwise. Measured from the C++ window (item 409,
/// tests/visual/window-sizes: each panel alone in a column, the column's
/// `minimumSizeHint`). MainWindow.ui's 200 px minimum reaches only the
/// widgets it promotes (Audio Levels, Preview, Library, Duration, Live,
/// Inspector); it also wins over LibraryWidget.ui's 290, which the Library's
/// constructor sets first. The others are as narrow as their contents. The
/// Clock is [`CLOCK_ONE_MIN_WIDTH`] here, wider with two cards side by side
/// ([`CLOCK_SIDE_BY_SIDE_MIN_WIDTH`]).
pub fn min_width(tab: &Tab) -> f32 {
    match tab {
        Tab::Panel(id) => match id.as_str() {
            "AudioLevels" | "Preview" | "Library" | "Duration" | "Live" | "Inspector" => 200.0,
            "Sheets" => 500.0,
            "SimpleInspector" => 184.0,
            "TriggerBanks" => 161.0,
            "ServerStatus" => 155.0,
            "Clock" => CLOCK_ONE_MIN_WIDTH,
            "Activity" | "Performance" | "HttpLog" | "Shotbox" => 143.0,
            "StatusBar" => 24.0,
            "NDI" => 0.0,
            _ => 200.0,
        },
        Tab::Rundown => MAIN_MIN_WIDTH,
        Tab::SimpleMode => SIMPLE_MODE_MIN_WIDTH,
    }
}

/// The main column's minimum: its container's 200 px from MainWindow.ui.
pub const MAIN_MIN_WIDTH: f32 = 200.0;

/// The main column's minimum in Simple Mode: the button grid's.
pub const SIMPLE_MODE_MIN_WIDTH: f32 = 868.0;

/// The Clock's minimum with its two cards side by side (measured: the two
/// card frames, the divider and the page margins, which a QHBoxLayout never
/// squeezes).
pub const CLOCK_SIDE_BY_SIDE_MIN_WIDTH: f32 = 267.0;

/// The Clock's minimum with one clock, or two stacked (measured).
pub const CLOCK_ONE_MIN_WIDTH: f32 = 143.0;

/// Panels the dock draws no title tab or frame for: `StatusBarWidget` is a
/// bare row added to the column, not wrapped in a tab widget, so nothing is
/// drawn above or around it (window-chrome item 7). Audio Levels, Preview,
/// Live and NDI draw their whole `QTabWidget` themselves
/// (`caspar_common::panel_tabs`: the CH 1 / video tabs and the ≡ corner), so
/// a dock tab over it would be a second header (the C++ window shows only
/// the panel's own; tools/visual/geometry, item 407). `DurationWidget`
/// (iNews) is a bare widget too: its form is the counter's frame and bar
/// row, with no tab widget, menu or margins (item 429).
pub const NO_TITLE_TAB: &[&str] = &[
    "StatusBar",
    "AudioLevels",
    "Preview",
    "Live",
    "NDI",
    "Duration",
];

/// Panels that draw their own `QTabWidget`, tabs, ≡ corner button and pane
/// included, as the C++ widget is one (`LibraryWidget` builds
/// `tabWidgetLibrary` round its page; Audio Levels' tabs are its channels,
/// `tabWidgetAudioLevels`; item 418). The dock gives them their bare box:
/// no title tab of its own over them and no page margins, so the page sits
/// where Qt's does and the panels under them are not pushed down.
pub const OWN_TAB_WIDGET: &[&str] = &["Library", "AudioLevels"];

/// Whether panel `id` sits in its box with no title tab and no page of the
/// dock's: [`NO_TITLE_TAB`], [`OWN_TAB_WIDGET`], and the rundown and Simple
/// Mode. `RundownWidget` starts with its search bar and its own tab row (the
/// rundowns) straight in the main column, and `SimpleModeWidget` takes the
/// column alone (MainWindow.cpp puts both in containers with no margins);
/// a title tab over them put the first rundown row 34 px lower than the
/// C++ client's (item 406).
pub fn bare(id: &str) -> bool {
    NO_TITLE_TAB.contains(&id)
        || OWN_TAB_WIDGET.contains(&id)
        || id == Tab::Rundown.key()
        || id == Tab::SimpleMode.key()
}

/// `SimpleModeWidget`'s own `mainLayout->setContentsMargins(4, 4, 4, 4)`
/// round its grid, which the bare box keeps (SimpleModeWidget.cpp: the
/// cells are sized from the scroll area inside them).
pub const SIMPLE_MODE_MARGIN: f32 = 4.0;

/// Whether `tab` is drawn under a title tab.
pub fn has_title_tab(tab: &Tab) -> bool {
    !bare(tab.key())
}

/// The frame `tab` is drawn in: under a title tab ([`has_title_tab`]), or
/// bare ([`bare`]; Simple Mode with its own margins).
pub fn panel_frame(tab: &Tab, rect: Rect, style: &FrameStyle) -> PanelFrame {
    PanelFrame::for_panel(rect, tab.key(), style)
}

/// What a drag in progress started from.
#[derive(Clone, Debug, PartialEq)]
struct Drag {
    handle: Handle,
    /// The pointer when it started.
    from: egui::Pos2,
    /// The width or height it started from.
    start: f32,
    /// A segment drag: every sub-column's width when it started.
    widths: Vec<f32>,
}

/// What [`PanelDock::show`] reports back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    /// Configuration rows to write: `<id>PanelHeight` when a resize handle
    /// is let go, as `PanelResizeHandle::mouseReleaseEvent`.
    pub writes: Vec<(String, String)>,
    /// Something moved: draw again.
    pub moved: bool,
    /// What was placed.
    pub geometry: Geometry,
}

/// Each column's kind, stretch and panels in order: what decides how the
/// columns and their handles are put together.
fn shape(layout: &Layout) -> Vec<(u8, bool, Vec<Vec<String>>)> {
    let ids = |items: &[ColumnItem]| -> Vec<String> {
        items
            .iter()
            .map(|i| match i {
                ColumnItem::Panel(slot) => slot.id.clone(),
                ColumnItem::Stretch => String::new(),
            })
            .collect()
    };
    layout
        .columns
        .iter()
        .map(|column| match &column.content {
            ColumnContent::Main { simple_mode } => (*simple_mode as u8, column.stretch, Vec::new()),
            ColumnContent::Empty => (4, column.stretch, Vec::new()),
            ColumnContent::Side { items } => (2, column.stretch, vec![ids(items)]),
            ColumnContent::Compound { rows } => (
                3,
                column.stretch,
                rows.iter()
                    .flat_map(|row| match row {
                        CompoundRow::Span { panel, .. } => {
                            vec![vec![panel.as_ref().map_or(String::new(), |p| p.id.clone())]]
                        }
                        CompoundRow::Segment { columns, .. } => {
                            columns.iter().map(|c| ids(c)).collect()
                        }
                        CompoundRow::Stretch => vec![Vec::new()],
                    })
                    .collect(),
            ),
        })
        .collect()
}

/// The window's panels: the [`Layout`] and what was changed since it was
/// built. Rebuilt (`rebuildLayout`) whenever the layout configuration
/// changes, which, as in the C++, forgets dragged column widths.
#[derive(Clone, Debug)]
pub struct PanelDock {
    layout: Layout,
    /// Side column widths dragged by hand, by column index.
    widths: BTreeMap<usize, f32>,
    /// A spanned column's sub-column widths dragged by hand.
    segments: BTreeMap<usize, Vec<f32>>,
    /// What changes column layouts.
    pub overrides: Overrides,
    /// The Clock shows two cards side by side (wider minimum).
    pub clock_side_by_side: bool,
    /// The Server Status lock grid's minimum width
    /// (`ServerStatusPanel::min_width`; 0 without a grid).
    pub server_status_min_width: f32,
    drag: Option<Drag>,
}

/// The rect a side column's layout gives each of its items.
struct Stacked {
    pieces: Vec<Piece>,
}

impl PanelDock {
    /// The window for `layout`.
    pub fn new(mut layout: Layout) -> Self {
        keep_last(&mut layout);
        Self {
            layout,
            widths: BTreeMap::new(),
            segments: BTreeMap::new(),
            overrides: Overrides::default(),
            clock_side_by_side: false,
            server_status_min_width: 0.0,
            drag: None,
        }
    }

    /// Takes the layout built again from the configuration after the panels
    /// `ids` were collapsed or expanded: their items become the new
    /// layout's, laid out on the next frame, as Qt lays a box out again
    /// after a panel's own `setFixedHeight`. Column widths and the other
    /// panels' dragged heights stay. `false` when the columns are made up
    /// differently now: then the dock must be built again.
    pub fn refresh(&mut self, mut layout: Layout, ids: &[&str]) -> bool {
        keep_last(&mut layout);
        if shape(&layout) != shape(&self.layout) {
            return false;
        }
        self.layout = layout;
        for id in ids {
            self.overrides.dragged.remove(*id);
        }
        true
    }

    /// Every placed panel, left to right and top to bottom.
    pub fn tabs(&self) -> Vec<Tab> {
        let all = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(4000.0, 4000.0));
        self.geometry(all, Chrome::DEFAULT).tabs()
    }

    /// The layout it shows.
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// The size hint of panel `id` is now `height` (what its page drew, C++
    /// pixels: see [`Chrome`]), as `updateGeometry` tells a Qt layout.
    pub fn set_content_height(&mut self, id: &str, height: f32) {
        self.overrides.content.insert(id.to_string(), height);
    }

    /// Panel `id` has a fixed size policy and is now `height` tall (C++
    /// pixels), or follows the layout again (`None`).
    pub fn set_fixed_height(&mut self, id: &str, height: Option<f32>) {
        match height {
            Some(h) => self.overrides.fixed.insert(id.to_string(), h),
            None => self.overrides.fixed.remove(id),
        };
    }

    /// Whether a handle is being dragged.
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// A panel's minimum width ([`min_width`], the Clock wider when its two
    /// cards sit side by side).
    fn panel_min_width(&self, tab: &Tab) -> f32 {
        match tab {
            Tab::Panel(id) if self.clock_side_by_side && id == "Clock" => {
                CLOCK_SIDE_BY_SIDE_MIN_WIDTH.max(min_width(tab))
            }
            Tab::Panel(id) if id == "ServerStatus" => {
                self.server_status_min_width.max(min_width(tab))
            }
            _ => min_width(tab),
        }
    }

    /// A stack's minimum width: its widest panel's.
    fn stack_min_width(&self, items: &[ColumnItem]) -> f32 {
        items
            .iter()
            .filter_map(|i| match i {
                ColumnItem::Panel(slot) => Some(self.panel_min_width(&Tab::Panel(slot.id.clone()))),
                ColumnItem::Stretch => None,
            })
            .fold(0.0, f32::max)
    }

    /// The minimum width of each of the `count` sub-columns of a spanned
    /// group. Each segment row is a `QSplitter` (`MainWindow::rebuildLayout`),
    /// which never gives a child less than its minimum, so a sub-column is
    /// at least its widest stack's minimum in any segment row. A span cell
    /// is a `QGridLayout` cell across several grid columns: its minimum is
    /// spread over them, the spacing between them counted.
    fn segment_min_widths(&self, rows: &[CompoundRow], count: usize) -> Vec<f32> {
        let mut mins = vec![0.0f32; count];
        for row in rows {
            match row {
                CompoundRow::Segment { columns, .. } => {
                    for (c, items) in columns.iter().enumerate().take(count) {
                        mins[c] = mins[c].max(self.stack_min_width(items));
                    }
                }
                CompoundRow::Span {
                    panel: Some(slot),
                    start,
                    span,
                    ..
                } => {
                    let span = (*span).max(1);
                    let total = self.panel_min_width(&Tab::Panel(slot.id.clone()));
                    let each = ((total - GRID_SPACING * (span - 1) as f32) / span as f32).max(0.0);
                    for m in mins.iter_mut().skip(*start).take(span) {
                        *m = m.max(each);
                    }
                }
                _ => {}
            }
        }
        mins
    }

    /// How many sub-columns spanned column `index` has.
    fn segment_count(rows: &[CompoundRow]) -> usize {
        rows.iter()
            .find_map(|r| match r {
                CompoundRow::Segment { columns, .. } => Some(columns.len()),
                _ => None,
            })
            .unwrap_or(1)
            .max(
                rows.iter()
                    .filter_map(|r| match r {
                        CompoundRow::Span { start, span, .. } => Some(start + span),
                        _ => None,
                    })
                    .max()
                    .unwrap_or(1),
            )
    }

    /// The sub-column minimums of column `index` (empty when it is not a
    /// spanned group).
    fn column_segment_mins(&self, index: usize) -> Vec<f32> {
        match &self.layout.columns[index].content {
            ColumnContent::Compound { rows } => {
                self.segment_min_widths(rows, Self::segment_count(rows))
            }
            _ => Vec::new(),
        }
    }

    fn column_min_width(&self, index: usize) -> f32 {
        match &self.layout.columns[index].content {
            ColumnContent::Main { simple_mode } => self.panel_min_width(if *simple_mode {
                &Tab::SimpleMode
            } else {
                &Tab::Rundown
            }),
            ColumnContent::Empty => 0.0,
            ColumnContent::Side { items } => self.stack_min_width(items),
            ColumnContent::Compound { rows } => {
                let mins = self.segment_min_widths(rows, Self::segment_count(rows));
                mins.iter().sum::<f32>()
                    + SPLITTER_HANDLE.max(GRID_SPACING) * mins.len().saturating_sub(1) as f32
            }
        }
    }

    /// The columns' widths in `width` pixels, as `QSplitter::doResize` hands
    /// them to `qGeomCalc` ([`box_layout`]): the handles at their width, the
    /// side columns asking for the width they were given (200, or what was
    /// dragged), never below their widest panel's minimum, and the main
    /// column, the splitter's only stretch factor, at its minimum and
    /// expanding into the rest. Short of room the main column goes to its
    /// minimum first, then the side columns give up the same each, down to
    /// their minimums; below every minimum the widest are cut first.
    pub fn column_widths(&self, width: f32) -> Vec<f32> {
        let columns = &self.layout.columns;
        let n = columns.len();
        if n == 0 {
            return Vec::new();
        }
        let mut items = Vec::with_capacity(2 * n);
        for (i, column) in columns.iter().enumerate() {
            // Every widget has a handle before it; the first one is hidden
            // (an empty item with no size), which still counts when qGeomCalc
            // spreads the odd pixels below the minimums.
            items.push(if i == 0 {
                BoxItem {
                    max: 0.0,
                    empty: true,
                    ..BoxItem::fixed(0.0)
                }
            } else {
                BoxItem::fixed(COLUMN_HANDLE)
            });
            let min = self.column_min_width(i);
            items.push(if column.stretch {
                BoxItem {
                    min,
                    hint: min,
                    max: f32::INFINITY,
                    stretch: self
                        .widths
                        .get(&i)
                        .copied()
                        .unwrap_or(column.width as f32)
                        .max(1.0) as u32,
                    expansive: true,
                    empty: false,
                }
            } else {
                let asked = self
                    .widths
                    .get(&i)
                    .copied()
                    .unwrap_or(column.width as f32)
                    .max(min)
                    .round();
                BoxItem::preferred(asked, min)
            });
        }
        let sizes = box_layout(&items, width, 0.0);
        sizes.into_iter().skip(1).step_by(2).collect()
    }

    /// Places every panel and handle in `rect`, the dock's whole area.
    pub fn geometry(&self, rect: Rect, chrome: Chrome) -> Geometry {
        let mut geometry = Geometry::default();
        let widths = self.column_widths(rect.width());
        let mut x = rect.left();
        let n = widths.len();
        for (i, w) in widths.iter().enumerate() {
            let column =
                Rect::from_min_max(egui::pos2(x, rect.top()), egui::pos2(x + w, rect.bottom()));
            geometry.columns.push(column);
            match &self.layout.columns[i].content {
                ColumnContent::Main { simple_mode } => geometry.pieces.push(Piece::Panel {
                    tab: if *simple_mode {
                        Tab::SimpleMode
                    } else {
                        Tab::Rundown
                    },
                    rect: column,
                }),
                ColumnContent::Empty => {}
                ColumnContent::Side { items } => {
                    let stacked = self.stack(items, column, chrome, rect.bottom());
                    geometry.pieces.extend(stacked.pieces);
                }
                ColumnContent::Compound { rows } => {
                    self.compound(i, rows, column, chrome, rect.bottom(), &mut geometry)
                }
            }
            x += w;
            if i + 1 < n {
                geometry.pieces.push(Piece::Handle {
                    handle: Handle::Column { left: i },
                    rect: Rect::from_min_max(
                        egui::pos2(x, rect.top()),
                        egui::pos2(x + COLUMN_HANDLE, rect.bottom()),
                    ),
                });
                x += COLUMN_HANDLE;
            }
        }
        geometry
    }

    /// A QVBoxLayout column of `items` in `rect`; `window_bottom` caps how
    /// far a resize handle drags (`maxColumnHeight`).
    fn stack(
        &self,
        items: &[ColumnItem],
        rect: Rect,
        chrome: Chrome,
        window_bottom: f32,
    ) -> Stacked {
        let column = ColumnBoxes::new(items, &self.overrides, chrome);
        let heights = column.item_heights(rect.height(), COLUMN_SPACING);
        let mut pieces = Vec::new();
        let mut y = rect.top();
        let mut previous_non_empty = false;
        let mut last_panel: Option<(String, f32, f32)> = None;
        let chrome_total = column.chrome_total();
        for (index, ((h, entry), item)) in heights
            .iter()
            .zip(&column.entries)
            .zip(&column.items)
            .enumerate()
        {
            if !item.empty {
                if previous_non_empty {
                    y += COLUMN_SPACING;
                }
                previous_non_empty = true;
            }
            let piece_rect =
                Rect::from_min_max(egui::pos2(rect.left(), y), egui::pos2(rect.right(), y + h));
            match entry {
                Entry::Panel { id, chrome } => {
                    pieces.push(Piece::Panel {
                        tab: Tab::Panel(id.clone()),
                        rect: piece_rect,
                    });
                    last_panel = Some((id.clone(), h - chrome, y + chrome));
                }
                Entry::Handle(id) => {
                    // maxColumnHeight: the column less every other item's
                    // minimum and the spacing, and no further than 10 px
                    // short of the window's bottom.
                    let siblings: f32 = column
                        .items
                        .iter()
                        .enumerate()
                        .filter(|(k, _)| *k + 1 != index)
                        .map(|(_, i)| i.min)
                        .sum();
                    let count = column.items.len();
                    let spacing = COLUMN_SPACING * count.saturating_sub(1) as f32;
                    let column_max = rect.height() - chrome_total - siblings - spacing;
                    let (height, top) = match &last_panel {
                        Some((pid, height, top)) if pid == id => (*height, *top),
                        _ => (0.0, y),
                    };
                    let window_max = window_bottom + 4.0 - top - 10.0;
                    pieces.push(Piece::Handle {
                        handle: Handle::Panel {
                            id: id.clone(),
                            height,
                            max: column_max.min(window_max),
                        },
                        rect: piece_rect,
                    });
                }
                Entry::Spacer => {}
            }
            y += h;
        }
        Stacked { pieces }
    }

    /// The sub-column widths of spanned column `index`, `count` of them in
    /// `width` pixels: the stored shares (or even ones), then no sub-column
    /// below its minimum ([`Self::segment_min_widths`]), as `QSplitter` keeps it.
    fn segment_widths(&self, index: usize, count: usize, width: f32) -> Vec<f32> {
        let handles = SPLITTER_HANDLE * count.saturating_sub(1) as f32;
        let room = (width - handles).max(0.0);
        let mut out = None;
        if let Some(stored) = self.segments.get(&index) {
            if stored.len() == count {
                let total: f32 = stored.iter().sum();
                if total > 0.0 {
                    let mut widths: Vec<f32> =
                        stored.iter().map(|w| (w / total * room).floor()).collect();
                    let used: f32 = widths.iter().sum();
                    if let Some(last) = widths.last_mut() {
                        *last += room - used;
                    }
                    out = Some(widths);
                }
            }
        }
        let mut out = out.unwrap_or_else(|| {
            // Even shares; the last takes the rounding.
            let share = (room / count.max(1) as f32).floor();
            let mut widths = vec![share; count];
            if let Some(last) = widths.last_mut() {
                *last = room - share * (count.max(1) - 1) as f32;
            }
            widths
        });
        let mins = self.column_segment_mins(index);
        if mins.len() == out.len() {
            keep_minimums(&mut out, &mins);
        }
        out
    }

    /// A spanned group's QGridLayout: span rows across their columns,
    /// segment rows of sub-columns.
    fn compound(
        &self,
        index: usize,
        rows: &[CompoundRow],
        rect: Rect,
        chrome: Chrome,
        window_bottom: f32,
        geometry: &mut Geometry,
    ) {
        let count = rows
            .iter()
            .find_map(|r| match r {
                CompoundRow::Segment { columns, .. } => Some(columns.len()),
                _ => None,
            })
            .unwrap_or(1)
            .max(
                rows.iter()
                    .filter_map(|r| match r {
                        CompoundRow::Span { start, span, .. } => Some(start + span),
                        _ => None,
                    })
                    .max()
                    .unwrap_or(1),
            );
        let widths = self.segment_widths(index, count, rect.width());
        let mut lefts = Vec::with_capacity(count);
        let mut x = rect.left();
        for w in &widths {
            lefts.push(x);
            x += w + SPLITTER_HANDLE;
        }
        // The grid's own columns are even (stretch 1 each, 4 px apart), but a
        // QGridLayout column is never narrower than its widest cell's minimum.
        let grid_share = (rect.width() - GRID_SPACING * (count - 1) as f32) / count as f32;
        let mut grid = vec![grid_share; count];
        let mins = self.segment_min_widths(rows, count);
        keep_minimums(&mut grid, &mins);
        let mut grid_lefts = Vec::with_capacity(count + 1);
        let mut gx = rect.left();
        for w in &grid {
            grid_lefts.push(gx);
            gx += w + GRID_SPACING;
        }
        // Each row as one item of the grid's rows, chrome included.
        let mut items: Vec<BoxItem> = Vec::new();
        let mut boxes: Vec<Option<Vec<ColumnBoxes>>> = Vec::new();
        for row in rows {
            match row {
                CompoundRow::Span {
                    panel: Some(slot),
                    stretch,
                    ..
                } => {
                    let extra = chrome.over(&slot.id);
                    let q = qt_hints(&slot.id);
                    let item = if slot.collapsed {
                        let h = slot.height.map_or(q.hint, |h| h as f32);
                        BoxItem::preferred(h, h)
                    } else if let Some(h) = self
                        .overrides
                        .dragged
                        .get(&slot.id)
                        .copied()
                        .or(slot.height.map(|h| h as f32))
                    {
                        BoxItem::fixed(h)
                    } else if *stretch {
                        BoxItem::stretching(q.hint + RESIZE_HANDLE, q.min_hint + RESIZE_HANDLE)
                    } else {
                        BoxItem::preferred(q.hint + RESIZE_HANDLE, q.min_hint + RESIZE_HANDLE)
                    };
                    items.push(BoxItem {
                        min: item.min + extra,
                        hint: item.hint + extra,
                        max: item.max + extra,
                        ..item
                    });
                    boxes.push(None);
                }
                CompoundRow::Span {
                    panel: None,
                    stretch,
                    ..
                } => {
                    items.push(BoxItem {
                        stretch: u32::from(*stretch),
                        ..BoxItem::spacer()
                    });
                    boxes.push(None);
                }
                CompoundRow::Segment { columns, stretch } => {
                    let subs: Vec<ColumnBoxes> = columns
                        .iter()
                        .map(|c| ColumnBoxes::new(c, &self.overrides, chrome))
                        .collect();
                    let (hint, min) = subs
                        .iter()
                        .map(|c| c.hint_and_min(COLUMN_SPACING))
                        .fold((0.0f32, 0.0f32), |(h, m), (ch, cm)| (h.max(ch), m.max(cm)));
                    let stretching = *stretch || subs.iter().any(ColumnBoxes::has_expanding);
                    items.push(if stretching {
                        BoxItem::stretching(hint, min)
                    } else {
                        BoxItem::preferred(hint, min)
                    });
                    boxes.push(Some(subs));
                }
                CompoundRow::Stretch => {
                    items.push(BoxItem {
                        stretch: 1,
                        ..BoxItem::spacer()
                    });
                    boxes.push(None);
                }
            }
        }
        let heights = box_layout(&items, rect.height(), GRID_SPACING);
        let mut y = rect.top();
        let mut previous = false;
        for (row_index, ((row, h), (item, _subs))) in rows
            .iter()
            .zip(&heights)
            .zip(items.iter().zip(&boxes))
            .enumerate()
        {
            if !item.empty {
                if previous {
                    y += GRID_SPACING;
                }
                previous = true;
            }
            match row {
                CompoundRow::Span {
                    panel: Some(slot),
                    start,
                    span,
                    ..
                } => {
                    let first = (*start).min(count - 1);
                    let last = (start + span).saturating_sub(1).clamp(first, count - 1);
                    let left = grid_lefts[first];
                    let right = grid_lefts[last] + grid[last];
                    let handle = !slot.collapsed;
                    let panel_h = if handle { h - RESIZE_HANDLE } else { *h };
                    geometry.pieces.push(Piece::Panel {
                        tab: Tab::Panel(slot.id.clone()),
                        rect: Rect::from_min_max(
                            egui::pos2(left, y),
                            egui::pos2(right, y + panel_h),
                        ),
                    });
                    if handle {
                        let extra = chrome.over(&slot.id);
                        let window_max = window_bottom + 4.0 - (y + extra) - 10.0;
                        geometry.pieces.push(Piece::Handle {
                            handle: Handle::Panel {
                                id: slot.id.clone(),
                                // The cell: the panel and the handle.
                                height: h - extra,
                                // A grid: the whole group's height.
                                max: (rect.height() - extra).min(window_max),
                            },
                            rect: Rect::from_min_max(
                                egui::pos2(left, y + panel_h),
                                egui::pos2(right, y + h),
                            ),
                        });
                    }
                }
                CompoundRow::Segment { columns, .. } => {
                    for (c, items) in columns.iter().enumerate() {
                        if c >= widths.len() {
                            break;
                        }
                        let sub = Rect::from_min_max(
                            egui::pos2(lefts[c], y),
                            egui::pos2(lefts[c] + widths[c], y + h),
                        );
                        let stacked = self.stack(items, sub, chrome, window_bottom);
                        geometry.pieces.extend(stacked.pieces);
                        if c + 1 < widths.len() {
                            geometry.pieces.push(Piece::Handle {
                                handle: Handle::Segment {
                                    column: index,
                                    row: row_index,
                                    left: c,
                                },
                                rect: Rect::from_min_max(
                                    egui::pos2(sub.right(), y),
                                    egui::pos2(sub.right() + SPLITTER_HANDLE, y + h),
                                ),
                            });
                        }
                    }
                }
                _ => {}
            }
            y += h;
        }
    }

    /// Starts, moves or ends a drag of `handle`, the pointer at `pos`.
    /// Returns a row to store when a resize handle is let go.
    fn drag_to(&mut self, geometry: &Geometry, pos: egui::Pos2) {
        let Some(drag) = self.drag.clone() else {
            return;
        };
        match &drag.handle {
            Handle::Column { left } => {
                let delta = pos.x - drag.from.x;
                let columns = &self.layout.columns;
                let right = left + 1;
                let widths: Vec<f32> = geometry.columns.iter().map(|r| r.width()).collect();
                if right >= widths.len() {
                    return;
                }
                let (lmin, rmin) = (self.column_min_width(*left), self.column_min_width(right));
                let pair = drag.widths.iter().sum::<f32>();
                let new_left = (drag.start + delta)
                    .clamp(lmin, (pair - rmin).max(lmin))
                    .round();
                if !columns[*left].stretch {
                    self.widths.insert(*left, new_left);
                }
                if !columns[right].stretch {
                    self.widths.insert(right, (pair - new_left).max(rmin));
                }
            }
            Handle::Segment { column, left, .. } => {
                let delta = pos.x - drag.from.x;
                let mut widths = drag.widths.clone();
                let right = left + 1;
                if right >= widths.len() {
                    return;
                }
                let pair = widths[*left] + widths[right];
                // QSplitter stops a handle where either child reaches its minimum.
                let mins = self.column_segment_mins(*column);
                let min_left = mins.get(*left).copied().unwrap_or(0.0);
                let min_right = mins.get(right).copied().unwrap_or(0.0);
                let high = (pair - min_right).max(min_left.min(pair));
                let new_left = (drag.start + delta).clamp(min_left.min(high), high).round();
                widths[*left] = new_left;
                widths[right] = pair - new_left;
                self.segments.insert(*column, widths);
            }
            Handle::Panel { id, max, .. } => {
                let delta = pos.y - drag.from.y;
                let max = max.max(RESIZE_MIN);
                let height = (drag.start + delta).round().clamp(RESIZE_MIN, max);
                self.overrides.dragged.insert(id.clone(), height);
            }
        }
    }

    /// Draws the panels with `draw` (each in its frame), the handles, and
    /// moves what the handles drag.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        style: &FrameStyle,
        draw: &mut dyn FnMut(&mut egui::Ui, &Tab, &PanelFrame),
    ) -> Shown {
        let rect = ui.max_rect();
        let chrome = style.chrome();
        let geometry = self.geometry(rect, chrome);
        let mut shown = Shown::default();
        for piece in &geometry.pieces {
            match piece {
                Piece::Panel { tab, rect } => {
                    let frame = panel_frame(tab, *rect, style);
                    frame.remember(ui.ctx());
                    draw(ui, tab, &frame);
                }
                Piece::Handle { handle, rect } => {
                    self.handle(ui, handle, *rect, &geometry, style, &mut shown);
                }
            }
        }
        shown.geometry = geometry;
        shown
    }

    fn handle(
        &mut self,
        ui: &mut egui::Ui,
        handle: &Handle,
        rect: Rect,
        geometry: &Geometry,
        style: &FrameStyle,
        shown: &mut Shown,
    ) {
        let id = egui::Id::unique(("caspar-dock-handle", handle_key(handle)));
        // Mouse only: QSplitterHandle and the C++ PanelResizeHandle (a
        // QFrame) take no keyboard focus, so no Tab stop.
        let response = ui.interact(rect, id, egui::Sense::DRAG);
        let vertical = matches!(handle, Handle::Panel { .. });
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_role(egui::accesskit::Role::Splitter);
            // ARIA: a separator's orientation is the direction of its line.
            // The resize handle is a horizontal bar between stacked panels;
            // the splitters are vertical bars between side-by-side ones.
            node.set_orientation(if vertical {
                egui::accesskit::Orientation::Horizontal
            } else {
                egui::accesskit::Orientation::Vertical
            });
        });
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(if vertical {
                egui::CursorIcon::ResizeVertical
            } else {
                egui::CursorIcon::ResizeHorizontal
            });
        }
        let painter = ui.painter_at(rect);
        if vertical {
            painter.rect_filled(rect, 0.0, RESIZE_HANDLE_FILL);
        }
        paint_grip(&painter, rect, !vertical);
        let _ = style;
        // `PanelResizeHandle::mousePressEvent` (and QSplitterHandle) start a
        // drag on the left button only; right and middle drags do nothing.
        if response.drag_started_by(egui::PointerButton::Primary) {
            if let Some(from) = response.interact_pointer_pos() {
                let (start, widths) = match handle {
                    Handle::Column { left } => {
                        let w: Vec<f32> = geometry.columns.iter().map(|r| r.width()).collect();
                        let pair = w.get(*left).copied().unwrap_or(0.0)
                            + w.get(left + 1).copied().unwrap_or(0.0);
                        (w.get(*left).copied().unwrap_or(0.0), vec![pair])
                    }
                    Handle::Segment { column, .. } => {
                        let widths = self.current_segment_widths(*column, geometry);
                        let left = match handle {
                            Handle::Segment { left, .. } => *left,
                            _ => 0,
                        };
                        (widths.get(left).copied().unwrap_or(0.0), widths)
                    }
                    Handle::Panel { height, .. } => (*height, Vec::new()),
                };
                self.drag = Some(Drag {
                    handle: handle.clone(),
                    from,
                    start,
                    widths,
                });
            }
        }
        let ours = self
            .drag
            .as_ref()
            .is_some_and(|d| handle_key(&d.handle) == handle_key(handle));
        if ours && response.dragged() {
            if let Some(pos) = response.interact_pointer_pos() {
                if let Some(drag) = &mut self.drag {
                    // The max is re-read each move, as the C++ does.
                    drag.handle = handle.clone();
                }
                self.drag_to(geometry, pos);
                shown.moved = true;
            }
        }
        if ours && response.drag_stopped() {
            if let Some(Drag {
                handle: Handle::Panel { id, .. },
                ..
            }) = self.drag.take()
            {
                if let Some(h) = self.overrides.dragged.get(&id) {
                    shown
                        .writes
                        .push((format!("{id}PanelHeight"), format!("{}", *h as i32)));
                }
            }
            self.drag = None;
            shown.moved = true;
        }
    }

    fn current_segment_widths(&self, column: usize, geometry: &Geometry) -> Vec<f32> {
        let Some(rect) = geometry.columns.get(column) else {
            return Vec::new();
        };
        let count = match &self.layout.columns[column].content {
            ColumnContent::Compound { rows } => rows
                .iter()
                .find_map(|r| match r {
                    CompoundRow::Segment { columns, .. } => Some(columns.len()),
                    _ => None,
                })
                .unwrap_or(1),
            _ => 1,
        };
        self.segment_widths(column, count, rect.width())
    }
}

/// Raises every width below its minimum to it and takes the difference from
/// the others, in proportion to what each has above its own minimum, as a
/// `QSplitter` or `QGridLayout` short of room does. When the minimums do not
/// fit, every width is its minimum and the row overflows, as in Qt.
fn keep_minimums(widths: &mut [f32], mins: &[f32]) {
    let deficit: f32 = widths.iter().zip(mins).map(|(w, m)| (m - w).max(0.0)).sum();
    if deficit <= 0.0 {
        return;
    }
    let slack: f32 = widths.iter().zip(mins).map(|(w, m)| (w - m).max(0.0)).sum();
    if slack <= deficit {
        widths.copy_from_slice(mins);
        return;
    }
    let total: f32 = widths.iter().sum();
    for (w, m) in widths.iter_mut().zip(mins) {
        if *w < *m {
            *w = *m;
        } else {
            *w -= ((*w - m) / slack * deficit).floor();
        }
    }
    // Rounding: the widest above its minimum keeps the total.
    let now: f32 = widths.iter().sum();
    if let Some((i, _)) = widths
        .iter()
        .zip(mins)
        .enumerate()
        .map(|(i, (w, m))| (i, w - m))
        .max_by(|a, b| a.1.total_cmp(&b.1))
    {
        widths[i] += total - now;
    }
}

fn handle_key(handle: &Handle) -> String {
    match handle {
        Handle::Column { left } => format!("column-{left}"),
        Handle::Segment { column, row, left } => format!("segment-{column}-{row}-{left}"),
        Handle::Panel { id, .. } => format!("panel-{id}"),
    }
}

/// `PanelResizeHandle`'s `background-color: rgba(45, 45, 45, 255)`.
pub const RESIZE_HANDLE_FILL: Color32 = Color32::from_rgb(45, 45, 45);

/// The 64 px grip of `SplitterVertical.png` / `SplitterHorizontal.png`,
/// one colour per pixel along it (the other way it is all the same):
/// `a` = black 37/255, `b` = rgb(100,100,100) 197/255, `c` = black 92/255.
const GRIP: &str = "abcbcbcbcbcbcbcbcbcbcbcbcbcbcbcbcbcbcbcbcbcbcbcbcbcbcbcbcbcbcbcb";

fn grip_color(c: u8) -> Color32 {
    match c {
        b'a' => Color32::from_rgba_unmultiplied(0, 0, 0, 37),
        b'b' => Color32::from_rgba_unmultiplied(100, 100, 100, 197),
        _ => Color32::from_rgba_unmultiplied(0, 0, 0, 92),
    }
}

/// Paints the splitter image centred in `rect`, as the stylesheets'
/// `QSplitter::handle { image: ... }` and `PanelResizeHandle`'s
/// `background-position: center` do. `across`: a handle between columns
/// (5x64 picture, read top down in reverse of the vertical one's order).
pub fn paint_grip(painter: &egui::Painter, rect: Rect, across: bool) {
    let (long, short) = (64.0, 5.0);
    if across {
        let left = (rect.center().x - short / 2.0).floor();
        let top = (rect.center().y - long / 2.0).floor();
        for (i, c) in GRIP.bytes().rev().enumerate() {
            let y = top + i as f32;
            painter.rect_filled(
                Rect::from_min_max(egui::pos2(left, y), egui::pos2(left + short, y + 1.0)),
                0.0,
                grip_color(c),
            );
        }
    } else {
        let left = (rect.center().x - long / 2.0).floor();
        let top = (rect.center().y - short / 2.0).floor();
        for (i, c) in GRIP.bytes().enumerate() {
            let x = left + i as f32;
            painter.rect_filled(
                Rect::from_min_max(egui::pos2(x, top), egui::pos2(x + 1.0, top + short)),
                0.0,
                grip_color(c),
            );
        }
    }
}

/// How one tab looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabLook {
    /// Fill.
    pub fill: Color32,
    /// Title colour.
    pub text: Color32,
    /// Outline; transparent for none.
    pub outline: Color32,
    /// The page's own background (`#tabServer { background-color }`);
    /// `None` for the frame style's.
    pub page: Option<Color32>,
    /// The line the tab stands on, where Settings > Appearance gives one
    /// (`QTabWidget::pane { border-top-color }` in `WidgetHeaderCSS`);
    /// `None` for the theme's.
    pub line: Option<Color32>,
}

/// How the panels' `QTabWidget` frames look: the tab bar, its one tab and
/// the page.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameStyle {
    /// Tab bar height.
    pub bar_height: f32,
    /// Each panel's, as [`crate::theme::PANEL_TAB_WIDGETS`] lists them: a
    /// theme can give one panel's tab more padding (Curve's HTTP log).
    pub panel_bar_heights: [f32; crate::theme::PANEL_TAB_WIDGETS.len()],
    /// What a tab adds to its title's width (padding and border).
    pub tab_extra_width: f32,
    /// The pane's frame round the page, each side.
    pub pane: f32,
    /// The tab bar's background.
    pub bar_fill: Color32,
    /// The line under the tab bar right of the tab.
    pub bar_line: Color32,
    /// The page's background.
    pub page_fill: Color32,
    /// The page's inner margin, each side, for panels whose C++ page is not
    /// ported ([`qt_page`]).
    pub page_margin: f32,
    /// The title tab.
    pub tab: TabLook,
    /// The title font.
    pub font: egui::FontId,
    /// Flat: the bar's line runs under the tab too, and no tab is boxed
    /// (`QTabWidget::pane { top: -1px }` with only its top edge coloured).
    pub line_under_tab: bool,
    /// Curve's and Light's box round each panel and the shape of its tab;
    /// `None` for none (Flat, the OS high-contrast colours).
    pub pane_frame: Option<crate::theme::PaneFrame>,
}

impl FrameStyle {
    /// The default look (tests, harnesses): the theme's at 12 px.
    pub fn plain(style: &egui::Style) -> Self {
        let v = &style.visuals;
        let tabs = crate::theme::TabGeometry::FLAT;
        let bar_height = crate::theme::tab_bar_height(style);
        Self {
            bar_height,
            panel_bar_heights: [bar_height; crate::theme::PANEL_TAB_WIDGETS.len()],
            tab_extra_width: tabs.tab_extra_width(),
            pane: f32::from(tabs.pane),
            bar_fill: v.panel_fill,
            bar_line: v.widgets.noninteractive.bg_stroke.color,
            page_fill: v.panel_fill,
            page_margin: 4.0,
            tab: TabLook {
                fill: v.widgets.active.bg_fill,
                text: v.text_color(),
                outline: v.widgets.noninteractive.bg_stroke.color,
                page: None,
                line: None,
            },
            font: egui::TextStyle::Button.resolve(style),
            line_under_tab: false,
            pane_frame: None,
        }
    }

    /// With Curve's or Light's `pane` (or none): the tab is boxed in the
    /// pane's tab colour (`QTabBar::tab { border-color }`).
    pub fn with_pane(mut self, pane: Option<crate::theme::PaneFrame>) -> Self {
        if let Some(pane) = pane {
            self.tab.outline = pane.tab_border.to_color32();
        }
        self.pane_frame = pane;
        self
    }

    /// What a leaf adds to a C++ panel's height.
    pub fn chrome(&self) -> Chrome {
        Chrome {
            tab_bar: self.bar_height,
            panel_bars: self.panel_bar_heights,
            pane: self.pane,
            body_margin: self.page_margin * 2.0,
        }
    }

    /// Everything panel `id`'s frame puts above and below its contents:
    /// the gap over the tab widget, the bar, the pane frame and the page
    /// margins. A panel `height` px tall inside is this much more as a leaf.
    pub fn around(&self, id: &str) -> f32 {
        if bare(id) {
            return 0.0;
        }
        let page = match qt_page(id) {
            Some(p) => p.top_gap + p.margins[1] + p.margins[3],
            None => 2.0 * self.page_margin,
        };
        self.bar_height_for(id) + 2.0 * self.pane + page
    }

    /// Panel `id`'s tab bar height.
    pub fn bar_height_for(&self, id: &str) -> f32 {
        crate::theme::panel_tab_index(id).map_or(self.bar_height, |i| self.panel_bar_heights[i])
    }
}

/// Where one panel's frame puts things.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelFrame {
    /// The whole box.
    pub rect: Rect,
    /// The tab bar; empty when the panel has no title tab.
    pub bar: Rect,
    /// The page under the bar, margins included.
    pub page: Rect,
    /// Where the panel draws: the page less its margins.
    pub content: Rect,
}

impl PanelFrame {
    /// The frame of a panel in `rect`.
    pub fn new(rect: Rect, titled: bool, style: &FrameStyle) -> Self {
        if !titled {
            // A bare widget in the column: no bar, no page margins.
            return Self {
                rect,
                bar: Rect::from_min_size(rect.min, egui::Vec2::ZERO),
                page: rect,
                content: rect,
            };
        }
        let m = style.page_margin;
        Self::framed(rect, 0.0, [m, m, m, m], style)
    }

    /// The frame of panel `id` in `rect`: its C++ `QTabWidget` ([`qt_page`])
    /// where ported, else as [`PanelFrame::new`].
    pub fn for_panel(rect: Rect, id: &str, style: &FrameStyle) -> Self {
        if id == Tab::SimpleMode.key() {
            let mut frame = Self::new(rect, false, style);
            frame.content = rect.shrink(SIMPLE_MODE_MARGIN);
            return frame;
        }
        if bare(id) {
            return Self::new(rect, false, style);
        }
        match qt_page(id) {
            Some(page) => Self::framed_bar(
                rect,
                page.top_gap,
                style.bar_height_for(id),
                page.margins,
                style,
            ),
            None => {
                let m = style.page_margin;
                Self::framed_bar(rect, 0.0, style.bar_height_for(id), [m, m, m, m], style)
            }
        }
    }

    /// Leaves this frame's tab bar height where [`tab_bar_corner`] finds it
    /// while the panel draws; a frame without a bar leaves it as it was.
    pub fn remember(&self, ctx: &egui::Context) {
        let height = self.bar.height();
        if height > 0.0 {
            ctx.data_mut(|d| d.insert_temp(bar_height_key(), height));
        }
    }

    /// `top_gap` over the tab bar, the bar, the pane frame round the page,
    /// and `margins` (left, top, right, bottom) inside it.
    fn framed(rect: Rect, top_gap: f32, margins: [f32; 4], style: &FrameStyle) -> Self {
        Self::framed_bar(rect, top_gap, style.bar_height, margins, style)
    }

    /// [`PanelFrame::framed`] with a tab bar `bar_height` tall (0: none).
    fn framed_bar(
        rect: Rect,
        top_gap: f32,
        bar_height: f32,
        margins: [f32; 4],
        style: &FrameStyle,
    ) -> Self {
        let bar_top = (rect.top() + top_gap).min(rect.bottom());
        let bar_bottom = (bar_top + bar_height).min(rect.bottom());
        let bar = Rect::from_min_max(
            egui::pos2(rect.left(), bar_top),
            egui::pos2(rect.right(), bar_bottom),
        );
        let page = Rect::from_min_max(egui::pos2(rect.left(), bar_bottom), rect.max);
        let p = style.pane;
        let inner = Rect::from_min_max(
            egui::pos2(page.left() + p, page.top() + p),
            egui::pos2(page.right() - p, page.bottom() - p),
        );
        let content = Rect::from_min_max(
            egui::pos2(inner.left() + margins[0], inner.top() + margins[1]),
            egui::pos2(inner.right() - margins[2], inner.bottom() - margins[3]),
        );
        // A leaf squeezed below its chrome keeps an empty content box.
        let content = if content.is_positive() {
            content
        } else {
            Rect::from_min_size(inner.min, egui::Vec2::ZERO)
        };
        Self {
            rect,
            bar,
            page,
            content,
        }
    }

    /// Paints the tab bar with one tab titled `title` in `look`, and the
    /// page's background. Returns the tab's response (a screen reader's
    /// `Tab`).
    pub fn paint(
        &self,
        ui: &mut egui::Ui,
        id: egui::Id,
        title: &str,
        style: &FrameStyle,
        look: TabLook,
    ) -> Option<egui::Response> {
        let painter = ui
            .painter()
            .with_clip_rect(self.rect.intersect(ui.clip_rect()));
        painter.rect_filled(self.page, 0.0, look.page.unwrap_or(style.page_fill));
        if self.bar.height() <= 0.0 {
            return None;
        }
        painter.rect_filled(self.bar, 0.0, style.bar_fill);
        let galley = painter.layout_no_wrap(title.to_string(), style.font.clone(), look.text);
        let width =
            (crate::theme::qt_text_width(&galley) + style.tab_extra_width).min(self.bar.width());
        let tab = Rect::from_min_size(self.bar.min, egui::vec2(width, self.bar.height()));
        let response = ui.interact(tab, id, egui::Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), true, title)
        });
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_role(egui::accesskit::Role::Tab);
            node.set_selected(true);
            node.clear_toggled();
        });
        // Curve and Light: rounded top corners.
        let corners =
            style
                .pane_frame
                .map_or(egui::CornerRadius::ZERO, |pane| egui::CornerRadius {
                    nw: pane.tab_radius,
                    ne: pane.tab_radius,
                    sw: 0,
                    se: 0,
                });
        let outline = look.outline;
        painter.rect_filled(tab, corners, look.fill);
        let stroke_rect = tab.shrink(0.5);
        if outline.a() > 0 {
            painter.rect_stroke(
                stroke_rect,
                corners,
                egui::Stroke::new(1.0, outline),
                egui::StrokeKind::Middle,
            );
            // The tab joins the page under it.
            painter.hline(
                stroke_rect.left() + 1.5..=stroke_rect.right() - 1.5,
                stroke_rect.bottom(),
                egui::Stroke::new(2.0, look.fill),
            );
        }
        // One device pixel in Flat; in Curve and Light the line is the
        // pane box's top edge, as wide as its other edges (1 point: Qt
        // scales `border-width: 1px` alike on every edge).
        let width = if style.pane_frame.is_some() {
            1.0
        } else {
            ui.ctx().pixels_per_point().recip()
        };
        // Flat's line runs under the tab as well (it is the pane's top
        // edge); elsewhere the tab stands open into its page.
        let line_from = if style.line_under_tab {
            self.bar.left()
        } else {
            tab.right()
        };
        let line = look.line.unwrap_or_else(|| {
            style
                .pane_frame
                .map_or(style.bar_line, |pane| pane.border.to_color32())
        });
        painter.hline(
            line_from..=self.bar.right(),
            self.bar.bottom() - width / 2.0,
            egui::Stroke::new(width, line),
        );
        let text_pos = tab.center() - galley.size() / 2.0;
        painter.galley(text_pos, galley, look.text);
        Some(response)
    }

    /// Curve's and Light's box round the panel (`QTabWidget::pane`), drawn
    /// over its contents' edge as Qt draws a widget's border; nothing
    /// without a [`FrameStyle::pane`] or for a bare panel (no page margins:
    /// the Status Bar is not in a tab widget).
    pub fn paint_pane(&self, ui: &egui::Ui, style: &FrameStyle) {
        let Some(pane) = style.pane_frame else {
            return;
        };
        if self.content == self.page && self.bar.height() <= 0.0 {
            return;
        }
        let painter = ui
            .painter()
            .with_clip_rect(self.rect.intersect(ui.clip_rect()));
        pane.paint(&painter, self.bar, self.rect);
    }

    /// A titled panel in `rect` with the theme's tab: the frame painted,
    /// then `add` on its page. For harnesses and tests that show panels
    /// one at a time; the window goes through [`PanelDock::show`].
    pub fn show<R>(
        ui: &mut egui::Ui,
        rect: Rect,
        style: &FrameStyle,
        title: &str,
        add: impl FnOnce(&mut egui::Ui, &PanelFrame) -> R,
    ) -> R {
        let frame = PanelFrame::for_panel(rect, title, style);
        frame.remember(ui.ctx());
        frame.paint(
            ui,
            egui::Id::unique(("caspar-panel-tab", title)),
            title,
            style,
            style.tab,
        );
        let mut page = frame.page_ui(ui, egui::Id::unique(("caspar-panel", title)));
        let shown = add(&mut page, &frame);
        frame.paint_pane(ui, style);
        shown
    }

    /// A child `Ui` for the panel's page, id'd by `id` so the panel keeps
    /// its state wherever the layout puts it. Its clip rect is the whole
    /// page, margins included ([`tab_bar_corner`] finds the bar from it).
    pub fn page_ui(&self, ui: &mut egui::Ui, id: egui::Id) -> egui::Ui {
        let mut child = egui::Ui::new(
            ui.ctx().clone(),
            id,
            egui::UiBuilder::new()
                .max_rect(self.content)
                .layer_id(ui.layer_id()),
        );
        child.set_clip_rect(self.page.intersect(ui.clip_rect()));
        child.spacing_mut().item_spacing = ui.spacing().item_spacing;
        child
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::layout::{self, PanelSource};
    use egui::{pos2, vec2};

    struct AllPanels;
    impl PanelSource for AllPanels {
        fn exists(&self, id: &str) -> bool {
            panel_registry::contains(id)
        }
    }

    /// The C++ window at its .ui size less the central widget's 4 px
    /// margins and the menu bar: what the dock gets.
    fn window() -> Rect {
        Rect::from_min_size(pos2(4.0, 30.0), vec2(1452.0, 916.0))
    }

    fn dock(pairs: &[(&str, &str)]) -> PanelDock {
        let mut config = Config::schema_defaults();
        for (k, v) in pairs {
            config.set(*k, *v);
        }
        PanelDock::new(layout::build(&config, &AllPanels, 0))
    }

    fn rect(g: &Geometry, id: &str) -> Rect {
        g.rect(&Tab::Panel(id.into()))
            .unwrap_or_else(|| panic!("{id} not placed in {:?}", g.tabs()))
    }

    fn handles(g: &Geometry) -> Vec<(Handle, Rect)> {
        g.pieces
            .iter()
            .filter_map(|p| match p {
                Piece::Handle { handle, rect } => Some((handle.clone(), *rect)),
                Piece::Panel { .. } => None,
            })
            .collect()
    }

    #[test]
    fn every_placed_panel_gets_a_box() {
        let d = dock(&[]);
        let tabs = d.tabs();
        for id in d.layout().panel_ids() {
            assert!(tabs.contains(&Tab::Panel(id.to_string())), "{id} missing");
        }
        assert!(tabs.contains(&Tab::Rundown));
        assert_eq!(tabs.len(), d.layout().panel_ids().len() + 1);
    }

    // difference: ui/panel-listed-two-layout-columns
    #[test]
    fn a_panel_in_two_columns_shows_once_in_the_last() {
        // The four-column preset of tests/visual/window-chrome: Clock is in
        // panel2 by default and in panel3 as well; the C++ window shows it
        // in panel3 only.
        let d = dock(&[
            ("LayoutColumnOrder", "panel1,mainwindow,panel2,panel3"),
            ("LayoutPanel3", "Live,Performance,Clock"),
        ]);
        let g = d.geometry(window(), Chrome::DEFAULT);
        let clocks = g
            .tabs()
            .into_iter()
            .filter(|t| *t == Tab::Panel("Clock".into()))
            .count();
        assert_eq!(clocks, 1);
        assert!(rect(&g, "Clock").left() > g.columns[3].left() - 1.0);
    }

    #[test]
    fn side_columns_keep_their_width_and_the_rundown_takes_the_rest() {
        let d = dock(&[]);
        let g = d.geometry(window(), Chrome::DEFAULT);
        let widths: Vec<f32> = g.columns.iter().map(|r| r.width()).collect();
        // Both side columns at the 200 px rebuildLayout asks for (measured in
        // the C++ window: the Library's own 290 does not survive setupUi), two
        // 5 px splitter handles between (the Flat/Curve handle image).
        assert_eq!(widths[0], 200.0);
        assert_eq!(widths[2], 200.0);
        assert_eq!(widths[1], 1452.0 - 200.0 - 200.0 - 2.0 * 5.0);
        assert_eq!(g.columns[2].right(), window().right());
        // A wider window: only the rundown grows.
        let wide = Rect::from_min_size(window().min, vec2(1852.0, 916.0));
        let g = d.geometry(wide, Chrome::DEFAULT);
        assert_eq!(g.columns[0].width(), 200.0);
        assert_eq!(g.columns[2].width(), 200.0);
    }

    /// The columns' widths in a `width` px dock.
    fn widths_at(d: &PanelDock, width: f32) -> Vec<f32> {
        let rect = Rect::from_min_size(pos2(4.0, 26.0), vec2(width, 900.0));
        d.geometry(rect, Chrome::DEFAULT)
            .columns
            .iter()
            .map(|r| r.width())
            .collect()
    }

    /// Item 409: the C++ window narrower than its minimum (no window manager
    /// to stop it, or a 250 % screen too small for it), measured by
    /// tests/visual/window-sizes: the default layout at 600 px, at 512 px
    /// (1280x720 at 250 %) and four columns at 768 px (1920x1080 at 250 %).
    // difference: ui/window-fits-screen-below-layout-minimum
    #[test]
    fn below_every_minimum_the_columns_share_like_qsplitter() {
        let mut d = dock(&[]);
        d.clock_side_by_side = true;
        assert_eq!(widths_at(&d, 592.0), [194.0, 194.0, 194.0]);
        assert_eq!(widths_at(&d, 504.0), [165.0, 165.0, 164.0]);
        // At its minimum: every column at its own.
        assert_eq!(widths_at(&d, 677.0), [200.0, 200.0, 267.0]);
        let mut d = dock(&[
            ("LayoutColumnOrder", "panel1,mainwindow,panel2,panel3"),
            ("LayoutPanel3", "Live,NDI,Performance"),
        ]);
        d.clock_side_by_side = true;
        assert_eq!(widths_at(&d, 760.0), [186.0, 186.0, 186.0, 186.0]);
    }

    /// The C++ minimum widths of the columns (`minimumSizeHint`, measured):
    /// a panel's own minimum where MainWindow.ui or its .ui sets one, else
    /// what its contents need.
    #[test]
    fn panel_minimum_widths_are_the_cpp_ones() {
        for (id, cpp) in [
            ("Activity", 143.0),
            ("AudioLevels", 200.0),
            ("Duration", 200.0),
            ("HttpLog", 143.0),
            ("Inspector", 200.0),
            ("Library", 200.0),
            ("Live", 200.0),
            ("NDI", 0.0),
            ("Performance", 143.0),
            ("Preview", 200.0),
            ("ServerStatus", 155.0),
            ("Sheets", 500.0),
            ("Shotbox", 143.0),
            ("StatusBar", 24.0),
            ("TriggerBanks", 161.0),
            ("Clock", 143.0),
        ] {
            assert_eq!(min_width(&Tab::Panel(id.into())), cpp, "{id}");
        }
        assert_eq!(min_width(&Tab::Rundown), 200.0);
        assert_eq!(
            COLUMN_HANDLE, 5.0,
            "SplitterHorizontal.png in all three themes"
        );
    }

    #[test]
    fn a_column_is_as_wide_as_its_widest_panel_needs() {
        let d = dock(&[
            ("LayoutColumnOrder", "mainwindow,panel1"),
            ("LayoutPanel1", "Clock,Sheets"),
        ]);
        let g = d.geometry(window(), Chrome::DEFAULT);
        assert_eq!(g.columns[1].width(), 500.0);
    }

    /// Library | Rundown, the Library column `width` wide by hand.
    fn library_and_rundown(width: f32) -> PanelDock {
        let mut d = dock(&[
            ("LayoutColumnOrder", "panel1,mainwindow"),
            ("LayoutPanel1", "Library"),
        ]);
        d.widths.insert(0, width);
        d
    }

    fn library_width(d: &PanelDock, window: f32) -> f32 {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(window, 800.0));
        d.geometry(rect, Chrome::DEFAULT).columns[0].width()
    }

    // difference: ui/columns-come-back-after-narrow-window
    #[test]
    fn columns_squeezed_by_a_narrow_window_come_back_when_it_widens() {
        let d = library_and_rundown(365.0);
        assert_eq!(library_width(&d, 1460.0), 365.0);
        // A side column keeps its pixels while the rundown gives way.
        assert_eq!(library_width(&d, 1024.0), 365.0);
        // Narrower: the rundown goes to its 200 px minimum, then the Library
        // gives way down to its own 200.
        assert_eq!(library_width(&d, 500.0), 295.0);
        assert_eq!(library_width(&d, 405.0), 200.0);
        // Below both minimums qGeomCalc cuts the biggest first: the two
        // columns end up the same (its rounding leaves a pixel over).
        assert_eq!(library_width(&d, 300.0), 147.0);
        assert_eq!(library_width(&d, 200.0), 97.0);
        // Wide again: the width it had, nothing was forgotten.
        assert_eq!(library_width(&d, 1460.0), 365.0);
    }

    #[test]
    fn a_dragged_column_keeps_where_it_was_dropped() {
        let mut d = dock(&[
            ("LayoutColumnOrder", "panel1,mainwindow"),
            ("LayoutPanel1", "Library"),
        ]);
        let narrow = Rect::from_min_size(pos2(0.0, 0.0), vec2(1024.0, 800.0));
        let g = d.geometry(narrow, Chrome::DEFAULT);
        let (handle, at) = handles(&g)
            .into_iter()
            .find(|(h, _)| *h == Handle::Column { left: 0 })
            .unwrap();
        let start = g.columns[0].width();
        d.drag = Some(Drag {
            handle: handle.clone(),
            from: at.center(),
            start,
            widths: vec![start + g.columns[1].width()],
        });
        // Dragged wider while the window is narrow.
        d.drag_to(&g, at.center() + vec2(120.0, 0.0));
        d.drag = None;
        assert_eq!(library_width(&d, 1024.0), start + 120.0);
        assert_eq!(library_width(&d, 1460.0), start + 120.0);
        // Dragged below the minimum: held at the minimum, and that is kept.
        let g = d.geometry(narrow, Chrome::DEFAULT);
        d.drag = Some(Drag {
            handle,
            from: at.center(),
            start: g.columns[0].width(),
            widths: vec![g.columns[0].width() + g.columns[1].width()],
        });
        d.drag_to(&g, at.center() - vec2(1000.0, 0.0));
        d.drag = None;
        assert_eq!(library_width(&d, 1024.0), 200.0);
        assert_eq!(library_width(&d, 2000.0), 200.0);
    }

    #[test]
    fn two_clocks_side_by_side_keep_their_cards_width() {
        let mut d = dock(&[]);
        let right = |d: &PanelDock| d.geometry(window(), Chrome::DEFAULT).columns[2].width();
        assert_eq!(right(&d), 200.0, "the 200 px rebuildLayout asks for");
        d.clock_side_by_side = true;
        assert_eq!(right(&d), CLOCK_SIDE_BY_SIDE_MIN_WIDTH);
    }

    #[test]
    fn a_wide_lock_grid_widens_the_server_status_column() {
        // Flat's 77 px lock buttons, four channels: the C++ QSplitter keeps
        // the column at the grid's minimum size.
        let mut d = dock(&[]);
        let right = |d: &PanelDock| d.geometry(window(), Chrome::DEFAULT).columns[2].width();
        assert!(d.tabs().contains(&Tab::Panel("ServerStatus".into())));
        assert_eq!(right(&d), 200.0);
        d.server_status_min_width = 361.0;
        assert_eq!(right(&d), 361.0);
    }

    #[test]
    fn simple_mode_shows_the_grid() {
        let d = dock(&[("SimpleMode", "true")]);
        assert_eq!(d.tabs(), [Tab::SimpleMode]);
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

    fn default_right_column(overrides: &Overrides) -> ColumnBoxes {
        let layout = layout::build(&Config::schema_defaults(), &WithClock, 1080);
        let ColumnContent::Side { items } = &layout.columns[2].content else {
            panic!()
        };
        ColumnBoxes::new(items, overrides, Chrome::DEFAULT)
    }

    /// What `column` gives each panel in C++ terms (box minus [`Chrome`])
    /// when the C++ column would be `height` tall. The C++ numbers are from
    /// the Fusion style, whose spacing is 4 (macOS's is 5).
    fn cpp_heights(column: &ColumnBoxes, height: f32) -> Vec<f32> {
        let chrome = Chrome::DEFAULT;
        let over: Vec<f32> = column.tabs.iter().map(|t| chrome.over(t.key())).collect();
        let boxes = column.heights(height + over.iter().sum::<f32>(), 4.0);
        boxes.iter().zip(&over).map(|(h, o)| h - o).collect()
    }

    #[test]
    fn the_right_column_gets_the_heights_the_cpp_client_gives_it() {
        let column = default_right_column(&Overrides::default());
        let tabs: Vec<Tab> = CPP_RIGHT_COLUMN
            .iter()
            .map(|(id, _)| Tab::Panel((*id).into()))
            .collect();
        assert_eq!(column.tabs, tabs);
        let cpp: Vec<f32> = CPP_RIGHT_COLUMN.iter().map(|(_, h)| *h).collect();
        assert_eq!(cpp_heights(&column, 920.0), cpp);
    }

    /// Item 409, `size-modes` on a 1920x1080 screen: the Inspector made
    /// resizable with no stored height keeps InspectorWidget's own
    /// MinimumExpanding policy with vertical stretch 1, so it takes all the
    /// spare room and the column's trailing stretch gets none (C++: 434).
    /// The Activity panel made fixed keeps its Maximum policy at its hint.
    #[test]
    fn a_resizable_inspector_with_nothing_stored_takes_the_spare_room() {
        let mut config = Config::schema_defaults();
        for (k, v) in [
            ("PanelSizeMode_Inspector", "resizable"),
            ("PanelSizeMode_Activity", "fixed"),
        ] {
            config.set(k, v);
        }
        let layout = layout::build(&config, &WithClock, 1080);
        let ColumnContent::Side { items } = &layout.columns[2].content else {
            panic!()
        };
        let mut overrides = Overrides::default();
        overrides.content.insert("ServerStatus".into(), 176.0);
        let column = ColumnBoxes::new(items, &overrides, Chrome::DEFAULT);
        assert_eq!(
            cpp_heights(&column, 1050.0),
            [93.0, 176.0, 63.0, 54.0, 200.0, 434.0]
        );
    }

    #[test]
    fn panels_are_stacked_with_the_column_spacing_and_no_gaps() {
        let layout = layout::build(&Config::schema_defaults(), &WithClock, 1080);
        let d = PanelDock::new(layout);
        let g = d.geometry(window(), Chrome::DEFAULT);
        let boxes: Vec<Rect> = CPP_RIGHT_COLUMN
            .iter()
            .map(|(id, _)| rect(&g, id))
            .collect();
        assert_eq!(boxes[0].top(), window().top());
        for pair in boxes.windows(2) {
            assert_eq!(pair[1].top() - pair[0].bottom(), COLUMN_SPACING);
        }
        // The Inspector expands: the column is full.
        assert_eq!(boxes[5].bottom(), window().bottom());
    }

    #[test]
    fn a_panel_with_its_own_header_row_gets_room_for_it() {
        let chrome = Chrome::DEFAULT;
        // Title in the tab: the leaf is the C++ QTabWidget, no more.
        assert_eq!(chrome.over("Clock"), 0.0);
        // Still a header row of its own under the tab: the dock's bar, pane
        // frame and margins are all extra.
        assert_eq!(chrome.over("Inspector"), 22.0 + 2.0 + 8.0);
        // Its own QTabWidget drawn by the panel: no dock frame.
        assert_eq!(chrome.over("AudioLevels"), 0.0);
        // A bare widget: nothing.
        assert_eq!(chrome.over("StatusBar"), 0.0);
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
    fn spare_height_goes_to_the_expanding_panel() {
        let d = dock(&[
            ("LayoutColumnOrder", "mainwindow,panel1"),
            ("LayoutPanel1", "Clock,Library"),
            ("PanelSizeMode_Library", "expanding"),
        ]);
        let g = d.geometry(window(), Chrome::DEFAULT);
        let clock = rect(&g, "Clock");
        assert_eq!(clock.height(), 58.0 + Chrome::DEFAULT.over("Clock"));
        let library = rect(&g, "Library");
        assert_eq!(library.top(), clock.bottom() + COLUMN_SPACING);
        assert_eq!(library.bottom(), window().bottom());
    }

    #[test]
    fn without_an_expanding_panel_the_space_below_stays_empty() {
        // Live, NDI, Performance in a column of their own: the C++ gives
        // them 188, 188 and 110 and leaves the rest of the column empty
        // (`addStretch`), top anchored.
        let d = dock(&[
            ("LayoutColumnOrder", "mainwindow,panel1"),
            ("LayoutPanel1", "Live,NDI,Performance"),
        ]);
        let g = d.geometry(window(), Chrome::DEFAULT);
        let over = |id: &str| Chrome::DEFAULT.over(id);
        assert_eq!(rect(&g, "Live").height(), 188.0 + over("Live"));
        assert_eq!(rect(&g, "NDI").height(), 188.0 + over("NDI"));
        let performance = rect(&g, "Performance");
        assert_eq!(performance.height(), 110.0 + over("Performance"));
        assert!(performance.bottom() < window().bottom() - 300.0);
    }

    #[test]
    fn anchored_down_panels_sit_at_the_bottom() {
        let d = dock(&[
            ("LayoutColumnOrder", "mainwindow,panel1"),
            ("LayoutPanel1", "Clock,Performance"),
            ("PanelAnchor_Performance", "down"),
        ]);
        let g = d.geometry(window(), Chrome::DEFAULT);
        assert_eq!(rect(&g, "Clock").top(), window().top());
        assert_eq!(rect(&g, "Performance").bottom(), window().bottom());
    }

    #[test]
    fn the_status_bar_is_exactly_as_tall_as_it_asks() {
        let mut d = dock(&[]);
        assert!(d.layout().panel_ids().contains(&"StatusBar"));
        d.set_fixed_height("StatusBar", Some(20.0));
        let g = d.geometry(window(), Chrome::DEFAULT);
        let bar = rect(&g, "StatusBar");
        assert_eq!(bar.height(), 20.0, "the C++ row, no tab bar, no margins");
        // History open: 200 px more.
        d.set_fixed_height("StatusBar", Some(220.0));
        let g = d.geometry(window(), Chrome::DEFAULT);
        assert_eq!(rect(&g, "StatusBar").height(), 220.0);
        assert!(!has_title_tab(&Tab::Panel("StatusBar".into())));
        assert!(has_title_tab(&Tab::Panel("Clock".into())));
        // Their tabs are their header (item 224, borders pass).
        assert!(!has_title_tab(&Tab::Panel("AudioLevels".into())));
        assert!(!has_title_tab(&Tab::Rundown));
        assert!(!has_title_tab(&Tab::SimpleMode));
        let style = FrameStyle::plain(&egui::Style::default());
        let rect = Rect::from_min_size(pos2(10.0, 20.0), vec2(300.0, 200.0));
        // The rundown column: no bar and no margins, RundownWidget straight
        // in the column (item 406: its first row on the C++ pixel).
        let rundown = panel_frame(&Tab::Rundown, rect, &style);
        assert_eq!(rundown.bar.height(), 0.0);
        assert_eq!(rundown.page, rect);
        assert_eq!(rundown.content, rect);
        // Audio Levels and the Status Bar: bare.
        let bare = panel_frame(&Tab::Panel("AudioLevels".into()), rect, &style);
        assert_eq!(bare.content, rect);
        let titled = panel_frame(&Tab::Panel("Clock".into()), rect, &style);
        assert_eq!(titled.bar.height(), style.bar_height);
    }

    #[test]
    fn the_library_draws_its_own_tab_widget_in_a_bare_box() {
        // LibraryWidget is its own QTabWidget (item 418): no dock tab over
        // it, no page margins, and its C++ height already has the header.
        let library = Tab::Panel("Library".into());
        assert!(!has_title_tab(&library));
        assert_eq!(Chrome::DEFAULT.over("Library"), 0.0);
        let style = FrameStyle::plain(&egui::Style::default());
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(290.0, 640.0));
        let frame = PanelFrame::new(rect, has_title_tab(&library), &style);
        assert_eq!(frame.content, rect, "the page starts at the box's edge");
        assert_eq!(frame.bar.height(), 0.0);
        // The window frames panels by id: the same bare box.
        assert_eq!(PanelFrame::for_panel(rect, "Library", &style), frame);
        assert_eq!(style.around("Library"), 0.0);
        // Audio Levels' channel tabs are its tab widget's: no "Audio Levels"
        // dock tab over them.
        assert!(!has_title_tab(&Tab::Panel("AudioLevels".into())));
        assert_eq!(Chrome::DEFAULT.over("AudioLevels"), 0.0);
    }

    #[test]
    fn the_server_status_grows_with_what_it_shows() {
        let mut overrides = Overrides::default();
        // A server row and the lock grid: 170 px instead of the empty 80.
        overrides.content.insert("ServerStatus".into(), 170.0);
        let heights = cpp_heights(&default_right_column(&overrides), 920.0);
        assert_eq!(heights[1], 170.0);
        // The Activity panel gives up the room, the Inspector keeps its share.
        assert_eq!(heights[2] + heights[5], 237.0 + 236.0 - 90.0);
        // A fixed panel does not take a drawn height.
        overrides.content.insert("HttpLog".into(), 400.0);
        let heights = cpp_heights(&default_right_column(&overrides), 920.0);
        assert_eq!(heights[4], 200.0);
    }

    #[test]
    fn the_activity_panel_grows_with_its_rows_and_gives_the_room_back() {
        let heights = |rows: f32| {
            let mut overrides = Overrides::default();
            overrides.content.insert("Activity".into(), rows);
            cpp_heights(&default_right_column(&overrides), 920.0)
        };
        // Few rows: still an even share with the Inspector.
        let h = heights(120.0);
        assert_eq!((h[2], h[5]), (237.0, 236.0));
        // Many rows: the Activity panel keeps them all, the Inspector, past
        // its own size hint, gives up the rest.
        let h = heights(300.0);
        assert_eq!(h[2], 300.0);
        assert_eq!(h[5], 237.0 + 236.0 - 300.0);
    }

    fn resizable() -> PanelDock {
        dock(&[
            ("LayoutColumnOrder", "mainwindow,panel1"),
            ("LayoutPanel1", "Clock,Performance,Library"),
            ("PanelSizeMode_Performance", "resizable"),
            ("PerformancePanelHeight", "150"),
        ])
    }

    #[test]
    fn a_resizable_panel_has_a_handle_under_it() {
        let d = resizable();
        let g = d.geometry(window(), Chrome::DEFAULT);
        let performance = rect(&g, "Performance");
        assert_eq!(
            performance.height(),
            150.0 + Chrome::DEFAULT.over("Performance")
        );
        let (handle, at) = handles(&g)
            .into_iter()
            .find(|(h, _)| matches!(h, Handle::Panel { .. }))
            .expect("a resize handle");
        let Handle::Panel { id, height, max } = handle else {
            unreachable!()
        };
        assert_eq!(id, "Performance");
        assert_eq!(height, 150.0);
        assert_eq!(at.top() - performance.bottom(), COLUMN_SPACING);
        assert_eq!(at.height(), RESIZE_HANDLE);
        assert_eq!(rect(&g, "Library").top() - at.bottom(), COLUMN_SPACING);
        // maxColumnHeight: the column less the others' minimums and the
        // spacing.
        assert!(max > 300.0 && max < 916.0, "{max}");
    }

    // A drag of the handle, as PanelResizeHandle::mouseMoveEvent does it.
    fn drag(d: &mut PanelDock, by: f32) -> f32 {
        let g = d.geometry(window(), Chrome::DEFAULT);
        let (handle, at) = handles(&g)
            .into_iter()
            .find(|(h, _)| matches!(h, Handle::Panel { .. }))
            .unwrap();
        let Handle::Panel { height, .. } = &handle else {
            unreachable!()
        };
        d.drag = Some(Drag {
            handle: handle.clone(),
            from: at.center(),
            start: *height,
            widths: Vec::new(),
        });
        d.drag_to(&g, at.center() + vec2(0.0, by));
        d.drag = None;
        d.overrides.dragged["Performance"]
    }

    #[test]
    fn dragging_a_resize_handle_fixes_the_panel_between_80_px_and_the_column() {
        let mut d = resizable();
        assert_eq!(drag(&mut d, 50.0), 200.0);
        let g = d.geometry(window(), Chrome::DEFAULT);
        assert_eq!(
            rect(&g, "Performance").height(),
            200.0 + Chrome::DEFAULT.over("Performance")
        );
        assert_eq!(drag(&mut d, -500.0), RESIZE_MIN);
        let tall = drag(&mut d, 5000.0);
        // The Library keeps its minimum and the Clock its height.
        let g = d.geometry(window(), Chrome::DEFAULT);
        assert!(rect(&g, "Library").height() >= 351.0, "{tall}");
        assert!(tall < 916.0);
    }

    #[test]
    fn dragging_the_splitter_resizes_the_side_column_and_the_rundown_follows() {
        let mut d = dock(&[]);
        let g = d.geometry(window(), Chrome::DEFAULT);
        let (handle, at) = handles(&g)
            .into_iter()
            .find(|(h, _)| *h == Handle::Column { left: 1 })
            .unwrap();
        let start = g.columns[1].width();
        d.drag = Some(Drag {
            handle,
            from: at.center(),
            start,
            widths: vec![start + g.columns[2].width()],
        });
        d.drag_to(&g, at.center() - vec2(100.0, 0.0));
        let g = d.geometry(window(), Chrome::DEFAULT);
        assert_eq!(g.columns[2].width(), 300.0);
        assert_eq!(g.columns[2].right(), window().right());
        // Never under the panels' minimum.
        d.drag_to(&g, at.center() + vec2(500.0, 0.0));
        let g = d.geometry(window(), Chrome::DEFAULT);
        assert_eq!(g.columns[2].width(), 200.0);
    }

    #[test]
    fn a_spanned_column_places_every_panel() {
        let d = dock(&[
            ("LayoutColumnOrder", "panel1,panel2,mainwindow"),
            ("LayoutPanel1", "Clock,Preview,Library"),
            ("LayoutPanel2", "Live"),
            ("PanelSpan_Preview", "1"),
        ]);
        let g = d.geometry(window(), Chrome::DEFAULT);
        for id in ["Clock", "Preview", "Library", "Live"] {
            rect(&g, id);
        }
        // Preview spans both sub-columns, the Clock and Live sit side by
        // side above it.
        let preview = rect(&g, "Preview");
        let clock = rect(&g, "Clock");
        let live = rect(&g, "Live");
        assert_eq!(preview.left(), g.columns[0].left());
        assert_eq!(preview.right(), g.columns[0].right());
        assert!(clock.right() < live.left());
        assert!(preview.top() >= clock.bottom().max(live.bottom()));
        // Its cell has a resize handle, and the segment row a splitter.
        let handles = handles(&g);
        assert!(handles
            .iter()
            .any(|(h, _)| matches!(h, Handle::Panel { id, .. } if id == "Preview")));
        assert!(handles.iter().any(|(h, _)| matches!(
            h,
            Handle::Segment {
                column: 0,
                left: 0,
                ..
            }
        )));
    }

    /// A sub-column of a spanned group never goes below its panels' minimum
    /// (each segment row is a QSplitter, which keeps children at their
    /// minimumSizeHint), and a span cell's minimum is spread over the grid
    /// columns it covers (deep review of #365). The Library's 200 px
    /// minimum beside a Live panel in a 400 px group: even shares would give
    /// each sub-column about 197 px.
    #[test]
    fn spanned_sub_columns_keep_their_panels_minimum_width() {
        let d = dock(&[
            ("LayoutColumnOrder", "panel1,panel2,mainwindow"),
            ("LayoutPanel1", "Clock,Preview,Library"),
            ("LayoutPanel2", "Live"),
            ("PanelSpan_Preview", "1"),
        ]);
        let g = d.geometry(window(), Chrome::DEFAULT);
        let library = rect(&g, "Library");
        assert!(
            library.width() >= min_width(&Tab::Panel("Library".into())),
            "Library {}",
            library.width()
        );
        // The group as a whole is at least both minimums and the handle.
        assert!(g.columns[0].width() >= 200.0 + 200.0 + SPLITTER_HANDLE);
        // A drag cannot squeeze a sub-column below its minimum.
        let mins = d.column_segment_mins(0);
        assert_eq!(mins.len(), 2);
        assert!(mins.iter().all(|m| *m >= 200.0), "{mins:?}");
    }

    #[test]
    fn keep_minimums_takes_the_difference_from_the_others() {
        let mut w = [150.0, 300.0, 250.0];
        keep_minimums(&mut w, &[200.0, 0.0, 0.0]);
        assert_eq!(w[0], 200.0);
        assert_eq!(w.iter().sum::<f32>(), 700.0);
        assert!(w[1] < 300.0 && w[2] < 250.0, "{w:?}");
        // No room: every width at its minimum (the row overflows, as in Qt).
        let mut w = [100.0, 100.0];
        keep_minimums(&mut w, &[150.0, 120.0]);
        assert_eq!(w, [150.0, 120.0]);
    }

    /// A spanned panel between two segment rows: each row's splitter is a
    /// widget of its own (one QSplitter per segment in the C++), so both
    /// can be grabbed (deep review of #373).
    #[test]
    fn each_segment_row_has_its_own_splitter() {
        let d = dock(&[
            ("LayoutColumnOrder", "panel1,panel2,mainwindow"),
            ("LayoutPanel1", "Clock,Preview,Library"),
            ("LayoutPanel2", "Live,Performance"),
            ("PanelSpan_Preview", "1"),
        ]);
        let g = d.geometry(window(), Chrome::DEFAULT);
        let segments: Vec<(Handle, Rect)> = handles(&g)
            .into_iter()
            .filter(|(h, _)| matches!(h, Handle::Segment { .. }))
            .collect();
        let keys: std::collections::HashSet<String> =
            segments.iter().map(|(h, _)| handle_key(h)).collect();
        assert!(segments.len() >= 2, "{segments:?}");
        assert_eq!(keys.len(), segments.len(), "{segments:?}");
    }

    /// Only the left button drags a handle (`PanelResizeHandle::
    /// mousePressEvent`, QSplitterHandle): a right or middle drag neither
    /// resizes nor writes `<id>PanelHeight`, and no handle is a Tab stop.
    #[test]
    fn only_the_left_button_drags_a_handle() {
        let style = FrameStyle::plain(&egui::Style::default());
        for button in [
            egui::PointerButton::Secondary,
            egui::PointerButton::Middle,
            egui::PointerButton::Primary,
        ] {
            let ctx = egui::Context::default();
            let mut d = resizable();
            let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(1460.0, 950.0));
            let mut area = screen;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| area = ui.max_rect(),
            );
            out.textures_delta.clear();
            let g = d.geometry(area, style.chrome());
            let (_, at) = handles(&g)
                .into_iter()
                .find(|(h, _)| matches!(h, Handle::Panel { .. }))
                .unwrap();
            let steps = [
                vec![egui::Event::PointerMoved(at.center())],
                vec![egui::Event::PointerButton {
                    pos: at.center(),
                    button,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                }],
                vec![egui::Event::PointerMoved(at.center() + vec2(0.0, 30.0))],
                vec![egui::Event::PointerMoved(at.center() + vec2(0.0, 60.0))],
                vec![egui::Event::PointerButton {
                    pos: at.center() + vec2(0.0, 60.0),
                    button,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            ];
            let mut writes = Vec::new();
            for (n, events) in steps.into_iter().enumerate() {
                let input = egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(n as f64 * 0.05),
                    events,
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |ui| {
                    let shown = d.show(ui, &style, &mut |_, _, _| {});
                    writes.extend(shown.writes);
                });
                out.textures_delta.clear();
            }
            let left = button == egui::PointerButton::Primary;
            assert_eq!(!writes.is_empty(), left, "{button:?}: {writes:?}");
            assert_eq!(d.overrides.dragged.contains_key("Performance"), left);
        }
        // Tab reaches no handle.
        let ctx = egui::Context::default();
        let mut d = resizable();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1460.0, 950.0))),
                events: vec![egui::Event::Key {
                    key: egui::Key::Tab,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                d.show(ui, &style, &mut |_, _, _| {});
            });
            out.textures_delta.clear();
            assert_eq!(ctx.memory(|m| m.focused()), None);
        }
    }

    #[test]
    fn probe_lines_name_each_panel_box() {
        let d = dock(&[("SimpleMode", "true")]);
        let g = d.geometry(window(), Chrome::DEFAULT);
        assert_eq!(
            g.probe_lines(egui::Pos2::ZERO),
            "PROBE column 0 at 4,30 1452x916\nPROBE leaf SimpleMode at 4,30 1452x916\n"
        );
    }

    #[test]
    fn a_frame_puts_the_page_under_its_tab_bar() {
        let style = FrameStyle::plain(&egui::Style::default());
        let r = Rect::from_min_size(pos2(10.0, 20.0), vec2(200.0, 100.0));
        let f = PanelFrame::new(r, true, &style);
        assert_eq!(f.bar.height(), style.bar_height);
        assert_eq!(f.page.top(), f.bar.bottom());
        assert_eq!(
            f.content,
            f.page.shrink(style.pane).shrink(style.page_margin)
        );
        let bare = PanelFrame::new(r, false, &style);
        assert_eq!(bare.content, r);
        assert_eq!(bare.bar.height(), 0.0);
    }

    // Item 406: the rundown and Simple Mode have no title tab (their C++
    // widgets sit in the column with no margins); Simple Mode keeps its own
    // 4 px layout margins round the grid.
    #[test]
    fn the_rundown_and_simple_mode_have_no_title_tab() {
        let style = FrameStyle::plain(&egui::Style::default());
        let rect = Rect::from_min_size(egui::pos2(209.0, 26.0), egui::vec2(975.0, 920.0));
        for tab in [Tab::Rundown, Tab::SimpleMode] {
            assert!(!has_title_tab(&tab), "{tab:?}");
            assert_eq!(Chrome::DEFAULT.over(tab.key()), 0.0, "{tab:?}");
            let frame = PanelFrame::for_panel(rect, tab.key(), &style);
            assert_eq!(frame.bar.height(), 0.0, "{tab:?}");
            assert_eq!(frame.page, rect, "{tab:?}");
        }
        assert_eq!(
            PanelFrame::for_panel(rect, Tab::Rundown.key(), &style).content,
            rect
        );
        assert_eq!(
            PanelFrame::for_panel(rect, Tab::SimpleMode.key(), &style).content,
            rect.shrink(SIMPLE_MODE_MARGIN)
        );
        assert!(has_title_tab(&Tab::Panel("Inspector".into())));
    }

    /// The horizontal lines a frame paints, with their colour and width.
    fn frame_lines(
        style: &FrameStyle,
        look: TabLook,
        pixels_per_point: f32,
    ) -> Vec<(Color32, f32)> {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(pixels_per_point);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 200.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let r = Rect::from_min_size(pos2(10.0, 20.0), vec2(200.0, 100.0));
            let f = PanelFrame::new(r, true, style);
            f.paint(ui, egui::Id::unique("frame-lines"), "Clock", style, look);
        });
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::LineSegment { points, stroke } if points[0].y == points[1].y => {
                    Some((stroke.color, stroke.width))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_header_line_colour_is_the_line_under_the_tab_not_a_box() {
        // WidgetHeaderCSS: `QTabWidget::pane { border-top-color }`.
        let style = crate::theme::Theme::Flat
            .palette()
            .frame_style(&egui::Style::default());
        let mut look = style.tab;
        look.line = Some(Color32::RED);
        let lines = frame_lines(&style, look, 1.0);
        assert!(lines.iter().any(|(c, _)| *c == Color32::RED), "{lines:?}");
        assert_eq!(look.outline, Color32::TRANSPARENT, "Flat tabs stay unboxed");
    }

    #[test]
    fn a_curve_pane_top_edge_is_as_wide_as_its_sides_at_any_scale() {
        let theme = crate::theme::Theme::Curve;
        let style = theme
            .palette()
            .frame_style(&egui::Style::default())
            .with_pane(crate::theme::PaneFrame::from_stylesheet(theme.stylesheet()));
        let lines = frame_lines(&style, style.tab, 2.5);
        let pane = style.pane_frame.unwrap().border.to_color32();
        let top: Vec<f32> = lines
            .iter()
            .filter(|(c, _)| *c == pane)
            .map(|(_, w)| *w)
            .collect();
        assert!(!top.is_empty(), "{lines:?}");
        assert!(
            top.iter().all(|w| *w == 1.0),
            "1 point, as the box: {top:?}"
        );
    }

    #[test]
    fn a_ported_panel_frame_is_the_cpp_tab_widget() {
        // Flat, measured in the C++ window (tools/visual/geometry): the
        // Clock's tab widget 1 px under the panel's top, a 22 px bar, the
        // page inside a 1 px pane frame, the cards 1 px from its sides.
        let mut egui_style = egui::Style::default();
        egui_style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(12.0));
        let style = FrameStyle::plain(&egui_style);
        let r = Rect::from_min_size(pos2(1189.0, 26.0), vec2(267.0, 93.0));
        let f = PanelFrame::for_panel(r, "Clock", &style);
        assert_eq!(
            f.bar,
            Rect::from_min_size(pos2(1189.0, 27.0), vec2(267.0, 22.0))
        );
        assert_eq!(
            f.content,
            Rect::from_min_max(pos2(1191.0, 50.0), pos2(1454.0, 118.0))
        );
        assert_eq!(style.around("Clock"), 1.0 + 22.0 + 2.0);
        // Server Status: straight in the column, 4/2 page margins.
        let f = PanelFrame::for_panel(r, "ServerStatus", &style);
        assert_eq!(f.bar.top(), 26.0);
        assert_eq!(f.content.min, pos2(1194.0, 26.0 + 22.0 + 1.0 + 2.0));
        // A panel drawing its own QTabWidget gets the whole box.
        assert_eq!(PanelFrame::for_panel(r, "AudioLevels", &style).content, r);
    }
}
