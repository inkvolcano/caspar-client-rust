//! `MainWindow::rebuildLayout()` without the widgets.
//!
//! The C++ reads the layout rows from the configuration and builds Qt layouts
//! straight away. Here the same reading produces a [`Layout`], a plain
//! description of the columns, what is in them and how big each piece wants to
//! be; [`crate::dock`] turns it into an `egui_dock` tree. Keeping the decisions
//! here lets them be tested without a window.
//!
//! What the configuration says:
//! - `LayoutColumnOrder` (or `SimpleLayoutColumnOrder` in Simple Mode) lists the
//!   columns: `mainwindow` (the rundown, or the Simple Mode grid) and up to four
//!   side columns `panel1`..`panel4`.
//! - `LayoutPanelN` lists the panels in side column N, top to bottom.
//! - Per panel: `PanelSizeMode_<id>` (fixed, resizable, expanding),
//!   `<id>PanelHeight`, `PanelCollapsed_<id>`, `PanelAnchor_<id>` (up, down),
//!   `PanelSpan_<id>` / `PanelSpanDir_<id>` (a panel spanning neighbouring side
//!   columns) and `MinHeight_<id>`.

use std::collections::{BTreeMap, BTreeSet};

use crate::config::Config;
use caspar_common::panel_fit::{fit_panel_height, panel_column_scale};
use caspar_common::panel_registry;

/// Width the C++ gives the main column and each side column (`QSplitter::setSizes`).
pub const MAIN_COLUMN_WIDTH: i32 = 1038;
/// Starting width of a side column.
pub const SIDE_COLUMN_WIDTH: i32 = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// How a panel's height behaves (`PanelSizeMode_<id>`).
pub enum SizeMode {
    /// Fixed height.
    Fixed,
    /// The operator can drag it.
    Resizable,
    /// Takes spare height.
    Expanding,
}

impl SizeMode {
    /// `PanelSizeMode_<id>`; anything but the two other names is fixed.
    pub fn from_config(value: &str) -> SizeMode {
        match value {
            "expanding" => SizeMode::Expanding,
            "resizable" => SizeMode::Resizable,
            _ => SizeMode::Fixed,
        }
    }
}

/// One panel as placed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelSlot {
    /// The panel's id.
    pub id: String,
    /// How its height behaves.
    pub mode: SizeMode,
    /// Whether it is collapsed.
    pub collapsed: bool,
    /// The fixed height it is given, after fitting the column to the screen.
    /// `None` means it takes what the layout gives it.
    pub height: Option<i32>,
    /// Takes the column's spare height (Qt stretch factor 1).
    pub expands: bool,
    /// Has a drag handle under it that stores `<id>PanelHeight`.
    pub resize_handle: bool,
    /// `MinHeight_<id>`, when set.
    pub min_height: Option<i32>,
}

/// What a side column holds, top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColumnItem {
    /// A panel.
    Panel(PanelSlot),
    /// Empty space that pushes what follows down (Qt `addStretch`).
    Stretch,
}

/// One row of a compound (spanned) column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompoundRow {
    /// A panel stretched across `span` of the group's columns from `start`.
    /// `panel` is `None` when the id names no panel this client has: the row is
    /// still consumed, as in the C++.
    Span {
        /// The panel, if this client has it.
        panel: Option<PanelSlot>,
        /// The first column it covers.
        start: usize,
        /// How many columns it covers.
        span: usize,
        /// Whether it takes spare height.
        stretch: bool,
    },
    /// Ordinary panels, one sub-column per column of the group; an empty
    /// sub-column is a spacer.
    Segment {
        /// Each column's items.
        columns: Vec<Vec<ColumnItem>>,
        /// Whether the row takes spare height.
        stretch: bool,
    },
    /// Spare height at the bottom when no row takes it.
    Stretch,
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// What a column holds.
pub enum ColumnContent {
    /// The rundown, or in Simple Mode the button grid.
    Main {
        /// Simple Mode is on.
        simple_mode: bool,
    },
    /// A side column's panels.
    Side {
        /// Its items, top to bottom.
        items: Vec<ColumnItem>,
    },
    /// A side column with nothing in it, shown because `ShowEmptyPanels` is on.
    Empty,
    /// Neighbouring side columns merged because a panel spans them.
    Compound {
        /// The rows.
        rows: Vec<CompoundRow>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// One column of the main window.
pub struct Column {
    /// The column names this occupies (`mainwindow`, `panel1`, ...); more than
    /// one for a compound column.
    pub names: Vec<String>,
    /// Starting width in pixels.
    pub width: i32,
    /// Only the main column grows with the window.
    pub stretch: bool,
    /// What it holds.
    pub content: ColumnContent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// The main window's columns, as `MainWindow::setupUiLayout` builds them.
pub struct Layout {
    /// Simple Mode is on.
    pub simple_mode: bool,
    /// The columns, left to right.
    pub columns: Vec<Column>,
}

/// What the layout needs to know about the panels that exist.
pub trait PanelSource {
    /// `MainWindow::widgetById(id) != nullptr`.
    fn exists(&self, id: &str) -> bool;
    /// The widget's `panelFixedHeight` property (the Clock sets it), or 0.
    fn fixed_height(&self, _id: &str) -> i32 {
        0
    }
}

/// `PanelHelper::columnDbKey`: the side columns there are.
fn column_db_key(col: &str) -> Option<&'static str> {
    match col {
        "panel1" => Some("LayoutPanel1"),
        "panel2" => Some("LayoutPanel2"),
        "panel3" => Some("LayoutPanel3"),
        "panel4" => Some("LayoutPanel4"),
        _ => None,
    }
}

/// `QString::split(",", Qt::SkipEmptyParts)`.
fn split_skip_empty(value: &str) -> Vec<String> {
    qtcompat::string::split_skip_empty(value, ",")
        .into_iter()
        .map(str::to_string)
        .collect()
}

fn to_int(value: &str) -> i32 {
    qtcompat::to_int_or_zero(value)
}

struct Reader<'a, P: PanelSource> {
    config: &'a Config,
    panels: &'a P,
    available_height: i32,
    columns: Vec<String>,
}

#[derive(Clone, Debug)]
struct SpanEntry {
    widget_id: String,
    index_in_col: usize,
    col_idx: usize,
    covered_group_cols: Vec<usize>,
}

#[derive(Clone, Debug)]
struct SpanInfo {
    span_widgets: Vec<SpanEntry>,
    column_indices: Vec<usize>,
}

impl<P: PanelSource> Reader<'_, P> {
    fn cfg(&self, key: &str) -> &str {
        self.config.get(key)
    }

    fn mode(&self, id: &str) -> SizeMode {
        SizeMode::from_config(self.cfg(&format!("PanelSizeMode_{id}")))
    }

    fn anchor_down(&self, id: &str) -> bool {
        self.cfg(&format!("PanelAnchor_{id}")) == "down"
    }

    fn collapsed(&self, id: &str) -> bool {
        self.cfg(&format!("PanelCollapsed_{id}")) == "true"
    }

    /// Stored span count, 0 for none; "right" is an old way of writing 1.
    fn span_count(&self, id: &str) -> i32 {
        let value = self.cfg(&format!("PanelSpan_{id}"));
        if value.is_empty() {
            return 0;
        }
        if value == "right" {
            return 1;
        }
        match qtcompat::to_int(value) {
            Some(count) if count > 0 => count,
            _ => 0,
        }
    }

    fn span_direction_left(&self, id: &str) -> bool {
        self.cfg(&format!("PanelSpanDir_{id}")) == "left"
    }

    fn min_height(&self, id: &str) -> Option<i32> {
        let h = to_int(self.cfg(&format!("MinHeight_{id}")));
        (h > 0).then_some(h)
    }

    fn index_of(&self, col: &str) -> Option<usize> {
        self.columns.iter().position(|c| c == col)
    }

    fn is_barrier(&self, i: usize) -> bool {
        self.columns[i] == "mainwindow" || column_db_key(&self.columns[i]).is_none()
    }

    /// `localResolveSpanColumns`: the side columns a span of `span_count` from
    /// `col` covers, first in its own direction, then the other way for what is
    /// left, never past the main column.
    fn resolve_span_columns(&self, col: &str, span_count: i32, left: bool) -> Vec<String> {
        let Some(idx) = self.index_of(col) else {
            return vec![col.to_string()];
        };
        if span_count <= 0 {
            return vec![col.to_string()];
        }
        let wanted = span_count as usize;
        let mut group: Vec<usize> = vec![idx];
        let mut added = 0;
        let go_left = |group: &mut Vec<usize>, added: &mut usize| {
            let mut i = idx;
            while i > 0 && *added < wanted {
                i -= 1;
                if self.is_barrier(i) {
                    break;
                }
                group.insert(0, i);
                *added += 1;
            }
        };
        let go_right = |group: &mut Vec<usize>, added: &mut usize| {
            let mut i = idx + 1;
            while i < self.columns.len() && *added < wanted {
                if self.is_barrier(i) {
                    break;
                }
                group.push(i);
                *added += 1;
                i += 1;
            }
        };
        if left {
            go_left(&mut group, &mut added);
            go_right(&mut group, &mut added);
        } else {
            go_right(&mut group, &mut added);
            // The C++ walks this second, leftward pass with `i++` instead of
            // `i--` (see PORTING.md, Deliberate differences).
            go_left(&mut group, &mut added);
        }
        group.into_iter().map(|i| self.columns[i].clone()).collect()
    }

    /// `addWidgetsToColumn` (+ the trailing stretch of `buildSideColumn`).
    fn side_column(&self, widget_ids: &[String]) -> Vec<ColumnItem> {
        let mut wanted_total = 0;
        for raw in widget_ids {
            let id = raw.trim();
            if !self.panels.exists(id) {
                continue;
            }
            match self.mode(id) {
                SizeMode::Expanding => {}
                SizeMode::Resizable => {
                    wanted_total += to_int(self.cfg(&format!("{id}PanelHeight")))
                }
                SizeMode::Fixed => {
                    let h = self.panels.fixed_height(id);
                    wanted_total += if h > 0 {
                        h
                    } else {
                        panel_registry::default_height(id)
                    };
                }
            }
        }
        let scale = panel_column_scale(wanted_total, self.available_height);

        let mut items = Vec::new();
        let mut has_anchor_down = false;
        for raw in widget_ids {
            let id = raw.trim();
            if !self.panels.exists(id) {
                continue;
            }
            if self.anchor_down(id) && !has_anchor_down {
                items.push(ColumnItem::Stretch);
                has_anchor_down = true;
            }
            let mode = self.mode(id);
            let mut slot = PanelSlot {
                id: id.to_string(),
                mode,
                collapsed: false,
                height: None,
                expands: false,
                resize_handle: false,
                min_height: None,
            };
            if self.collapsed(id) {
                slot.collapsed = true;
                let compact = panel_registry::compact_height(id);
                slot.height = (compact > 0).then_some(compact);
            } else {
                match mode {
                    SizeMode::Expanding => slot.expands = true,
                    SizeMode::Resizable => {
                        let stored = self.cfg(&format!("{id}PanelHeight"));
                        if !stored.is_empty() {
                            slot.height = Some(fit_panel_height(to_int(stored), scale));
                        }
                        slot.resize_handle = true;
                    }
                    SizeMode::Fixed => {
                        let mut h = self.panels.fixed_height(id);
                        if h <= 0 {
                            h = panel_registry::default_height(id);
                        }
                        if h > 0 {
                            slot.height = Some(fit_panel_height(h, scale));
                        }
                    }
                }
                slot.min_height = self.min_height(id);
            }
            items.push(ColumnItem::Panel(slot));
        }
        if !has_anchor_down {
            items.push(ColumnItem::Stretch);
        }
        items
    }

    /// `createWidgetCell(..., isSpanWidget = true)`.
    fn span_cell(&self, id: &str) -> Option<PanelSlot> {
        if !self.panels.exists(id) {
            return None;
        }
        let mut slot = PanelSlot {
            id: id.to_string(),
            mode: self.mode(id),
            collapsed: false,
            height: None,
            expands: false,
            resize_handle: false,
            min_height: None,
        };
        if self.collapsed(id) {
            // The panel shrinks itself to its compact height and the cell hugs it.
            slot.collapsed = true;
            let compact = panel_registry::compact_height(id);
            slot.height = (compact > 0).then_some(compact);
        } else {
            slot.expands = true;
            slot.resize_handle = true;
            let stored = self.cfg(&format!("{id}PanelHeight"));
            if !stored.is_empty() {
                let wanted = to_int(stored);
                slot.height = Some(fit_panel_height(
                    wanted,
                    panel_column_scale(wanted, self.available_height),
                ));
            }
        }
        slot.min_height = self.min_height(id);
        Some(slot)
    }
}

/// `MainWindow::rebuildLayout()`. `available_height` is the screen's usable
/// height, 0 when unknown (nothing is then shrunk to fit).
pub fn build<P: PanelSource>(config: &Config, panels: &P, available_height: i32) -> Layout {
    let simple_mode = config.get("SimpleMode") == "true";
    let prefix = if simple_mode { "Simple" } else { "" };

    let mut order = config
        .get(&format!("{prefix}LayoutColumnOrder"))
        .to_string();
    if order.is_empty() {
        order = if simple_mode {
            "mainwindow"
        } else {
            "panel1,mainwindow,panel2"
        }
        .to_string();
    }
    let mut columns = split_skip_empty(&order);
    if !columns.iter().any(|c| c == "mainwindow") {
        columns.insert(0, "mainwindow".to_string());
    }

    let reader = Reader {
        config,
        panels,
        available_height,
        columns,
    };
    let columns = &reader.columns;

    let panel_db_key = |col: &str| column_db_key(col).map(|key| format!("{prefix}{key}"));
    let column_widgets = |col: &str| {
        panel_db_key(col).map_or_else(Vec::new, |key| split_skip_empty(config.get(&key)))
    };

    // Phase 1: which side columns are merged because a panel spans them.
    // Keyed by the group's first column, as the C++ QMap is.
    let mut group_map: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (col_idx, col) in columns.iter().enumerate() {
        if col == "mainwindow" || panel_db_key(col).is_none() {
            continue;
        }
        let _ = col_idx;
        for raw in column_widgets(col) {
            let id = raw.trim();
            let span_count = reader.span_count(id);
            if span_count <= 0 {
                continue;
            }
            let span_cols =
                reader.resolve_span_columns(col, span_count, reader.span_direction_left(id));
            if span_cols.len() < 2 {
                continue;
            }
            let new_indices: BTreeSet<usize> = span_cols
                .iter()
                .filter_map(|sc| reader.index_of(sc))
                .collect();
            let overlapping: Vec<usize> = group_map
                .iter()
                .filter(|(_, members)| members.iter().any(|ci| new_indices.contains(ci)))
                .map(|(primary, _)| *primary)
                .collect();
            let mut merged = new_indices;
            for primary in overlapping {
                if let Some(members) = group_map.remove(&primary) {
                    merged.extend(members);
                }
            }
            let merged: Vec<usize> = merged.into_iter().collect();
            group_map.insert(merged[0], merged);
        }
    }

    // Phase 2: the span panels of each group and the group columns they cover.
    let mut span_groups: BTreeMap<usize, SpanInfo> = BTreeMap::new();
    for (&primary, members) in &group_map {
        let mut info = SpanInfo {
            span_widgets: Vec::new(),
            column_indices: members.clone(),
        };
        for &ci in &info.column_indices {
            for (j, raw) in column_widgets(&columns[ci]).iter().enumerate() {
                let wid = raw.trim();
                if reader.span_count(wid) > 0 {
                    info.span_widgets.push(SpanEntry {
                        widget_id: wid.to_string(),
                        index_in_col: j,
                        col_idx: ci,
                        covered_group_cols: Vec::new(),
                    });
                }
            }
        }
        for se in &mut info.span_widgets {
            let resolved = reader.resolve_span_columns(
                &columns[se.col_idx],
                reader.span_count(&se.widget_id),
                reader.span_direction_left(&se.widget_id),
            );
            for rc in resolved {
                if let Some(abs) = reader.index_of(&rc) {
                    if let Some(group_idx) = info.column_indices.iter().position(|&c| c == abs) {
                        se.covered_group_cols.push(group_idx);
                    }
                }
            }
            se.covered_group_cols.sort_unstable();
        }
        // std::sort in the C++, so equal positions came out in no fixed order;
        // a stable sort keeps them in column order.
        info.span_widgets.sort_by_key(|se| se.index_in_col);
        span_groups.insert(primary, info);
    }

    let mut skip: BTreeSet<usize> = BTreeSet::new();
    for (&primary, info) in &span_groups {
        skip.extend(
            info.column_indices
                .iter()
                .copied()
                .filter(|&ci| ci != primary),
        );
    }

    let mut out = Vec::new();
    for (col_idx, col) in columns.iter().enumerate() {
        if skip.contains(&col_idx) {
            continue;
        }
        if col == "mainwindow" {
            out.push(Column {
                names: vec![col.clone()],
                width: MAIN_COLUMN_WIDTH,
                stretch: true,
                content: ColumnContent::Main { simple_mode },
            });
        } else if panel_db_key(col).is_some() && span_groups.contains_key(&col_idx) {
            let info = &span_groups[&col_idx];
            out.push(compound_column(&reader, info, &column_widgets));
        } else if panel_db_key(col).is_some() {
            let widget_ids = column_widgets(col);
            if widget_ids.is_empty() {
                if config.get("ShowEmptyPanels") != "true" {
                    continue;
                }
                out.push(Column {
                    names: vec![col.clone()],
                    width: SIDE_COLUMN_WIDTH,
                    stretch: false,
                    content: ColumnContent::Empty,
                });
                continue;
            }
            out.push(Column {
                names: vec![col.clone()],
                width: SIDE_COLUMN_WIDTH,
                stretch: false,
                content: ColumnContent::Side {
                    items: reader.side_column(&widget_ids),
                },
            });
        }
    }

    keep_last_home(&mut out);
    Layout {
        simple_mode,
        columns: out,
    }
}

/// A panel listed more than once is shown only where it was listed last.
/// `rebuildLayout` adds the one widget to every place that names it, and
/// each `addWidget` reparents it, so it ends up in the last column built
/// (and the last place in it); the places before keep their spacing but
/// show nothing. Found by item 383 (window chrome) through the C++ minimum
/// window size.
fn keep_last_home(columns: &mut [Column]) {
    fn visit(columns: &mut [Column], f: &mut dyn FnMut(&mut Option<PanelSlot>)) {
        let side = |items: &mut Vec<ColumnItem>, f: &mut dyn FnMut(&mut Option<PanelSlot>)| {
            items.retain_mut(|item| match item {
                ColumnItem::Panel(slot) => {
                    let mut held = Some(slot.clone());
                    f(&mut held);
                    held.is_some()
                }
                ColumnItem::Stretch => true,
            });
        };
        for column in columns.iter_mut() {
            match &mut column.content {
                ColumnContent::Side { items } => side(items, f),
                ColumnContent::Compound { rows } => {
                    for row in rows.iter_mut() {
                        match row {
                            CompoundRow::Span { panel, .. } => f(panel),
                            CompoundRow::Segment { columns, .. } => {
                                for items in columns.iter_mut() {
                                    side(items, f);
                                }
                            }
                            CompoundRow::Stretch => {}
                        }
                    }
                }
                ColumnContent::Main { .. } | ColumnContent::Empty => {}
            }
        }
    }
    let mut last: BTreeMap<String, usize> = BTreeMap::new();
    let mut at = 0usize;
    visit(columns, &mut |slot| {
        if let Some(slot) = slot {
            last.insert(slot.id.clone(), at);
        }
        at += 1;
    });
    let mut at = 0usize;
    visit(columns, &mut |slot| {
        if slot.as_ref().is_some_and(|s| last.get(&s.id) != Some(&at)) {
            *slot = None;
        }
        at += 1;
    });
    // A column whose every panel moved on is still there, empty, at its
    // 200 px (the container keeps only its stretch).
    for column in columns.iter_mut() {
        if let ColumnContent::Side { items } = &column.content {
            if !items.iter().any(|i| matches!(i, ColumnItem::Panel(_))) {
                column.content = ColumnContent::Empty;
            }
        }
    }
}

fn compound_column<P: PanelSource>(
    reader: &Reader<'_, P>,
    info: &SpanInfo,
    column_widgets: &dyn Fn(&str) -> Vec<String>,
) -> Column {
    let lists: Vec<Vec<String>> = info
        .column_indices
        .iter()
        .map(|&ci| column_widgets(&reader.columns[ci]))
        .collect();
    // QMap insert: a later entry with the same id replaces an earlier one.
    let mut span_map: BTreeMap<&str, &SpanEntry> = BTreeMap::new();
    for se in &info.span_widgets {
        span_map.insert(se.widget_id.as_str(), se);
    }
    let num_cols = lists.len();
    let mut cursor = vec![0usize; num_cols];
    let mut rows = Vec::new();
    let mut any_row_has_stretch = false;

    loop {
        if (0..num_cols).all(|c| cursor[c] >= lists[c].len()) {
            break;
        }

        let found = (0..num_cols).find_map(|c| {
            let wid = lists[c].get(cursor[c])?.trim();
            span_map.get(wid).map(|se| (c, *se))
        });

        if let Some((found_col, se)) = found {
            let panel = reader.span_cell(&se.widget_id);
            let start = se.covered_group_cols.first().copied().unwrap_or(0);
            let span = se.covered_group_cols.len();
            let stored = reader.cfg(&format!("{}PanelHeight", se.widget_id));
            let stretch = stored.is_empty() && !reader.collapsed(&se.widget_id);
            any_row_has_stretch |= stretch;
            rows.push(CompoundRow::Span {
                panel,
                start,
                span,
                stretch,
            });
            // The C++ advances the span's home column. That is always the column
            // it was found in, except when the same id is listed in two columns,
            // where it advanced the other one and looped forever (PORTING.md,
            // Deliberate differences).
            cursor[found_col] += 1;
            continue;
        }

        let mut seg: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        loop {
            let span_ahead = (0..num_cols).any(|c| {
                lists[c]
                    .get(cursor[c])
                    .is_some_and(|wid| span_map.contains_key(wid.trim()))
            });
            if span_ahead {
                break;
            }
            let mut any_advanced = false;
            for c in 0..num_cols {
                if let Some(wid) = lists[c].get(cursor[c]) {
                    seg.entry(c).or_default().push(wid.trim().to_string());
                    cursor[c] += 1;
                    any_advanced = true;
                }
            }
            if !any_advanced {
                break;
            }
        }

        let mut seg_has_expanding = false;
        let mut sub_columns = Vec::with_capacity(num_cols);
        for c in 0..num_cols {
            match seg.get(&c) {
                Some(ids) => {
                    sub_columns.push(reader.side_column(ids));
                    seg_has_expanding |= ids
                        .iter()
                        .any(|wid| reader.mode(wid) == SizeMode::Expanding);
                }
                None => sub_columns.push(Vec::new()),
            }
        }
        any_row_has_stretch |= seg_has_expanding;
        rows.push(CompoundRow::Segment {
            columns: sub_columns,
            stretch: seg_has_expanding,
        });
    }

    if !any_row_has_stretch {
        rows.push(CompoundRow::Stretch);
    }

    Column {
        names: info
            .column_indices
            .iter()
            .map(|&ci| reader.columns[ci].clone())
            .collect(),
        width: SIDE_COLUMN_WIDTH * info.column_indices.len() as i32,
        stretch: false,
        content: ColumnContent::Compound { rows },
    }
}

impl Layout {
    /// Every panel placed, in reading order.
    pub fn panel_ids(&self) -> Vec<&str> {
        self.slots().into_iter().map(|p| p.id.as_str()).collect()
    }

    /// The panels with a `PanelResizeHandle` under them: dragging it stores
    /// `<id>PanelHeight` when the mouse is let go.
    pub fn resize_handles(&self) -> Vec<&str> {
        self.slots()
            .into_iter()
            .filter(|p| p.resize_handle)
            .map(|p| p.id.as_str())
            .collect()
    }

    /// Every placed panel's slot, in reading order.
    pub fn slots(&self) -> Vec<&PanelSlot> {
        fn items<'a>(items: &'a [ColumnItem], out: &mut Vec<&'a PanelSlot>) {
            for item in items {
                if let ColumnItem::Panel(p) = item {
                    out.push(p);
                }
            }
        }
        let mut out = Vec::new();
        for column in &self.columns {
            match &column.content {
                ColumnContent::Side { items: list } => items(list, &mut out),
                ColumnContent::Compound { rows } => {
                    for row in rows {
                        match row {
                            CompoundRow::Span { panel: Some(p), .. } => out.push(p),
                            CompoundRow::Segment { columns, .. } => {
                                columns.iter().for_each(|c| items(c, &mut out))
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct AllPanels;
    impl PanelSource for AllPanels {
        fn exists(&self, id: &str) -> bool {
            panel_registry::contains(id)
        }
    }

    fn config(rows: &[(&str, &str)]) -> Config {
        rows.iter().map(|(k, v)| (*k, *v)).collect()
    }

    fn names(layout: &Layout) -> Vec<Vec<String>> {
        layout.columns.iter().map(|c| c.names.clone()).collect()
    }

    fn side_ids(column: &Column) -> Vec<String> {
        match &column.content {
            ColumnContent::Side { items } => items
                .iter()
                .map(|i| match i {
                    ColumnItem::Panel(p) => p.id.clone(),
                    ColumnItem::Stretch => "<stretch>".into(),
                })
                .collect(),
            other => panic!("not a side column: {other:?}"),
        }
    }

    #[test]
    fn a_new_database_has_two_side_columns_around_the_rundown() {
        let layout = build(&Config::schema_defaults(), &AllPanels, 0);
        assert_eq!(
            names(&layout),
            vec![vec!["panel1"], vec!["mainwindow"], vec!["panel2"]]
        );
        assert_eq!(
            side_ids(&layout.columns[0]),
            ["AudioLevels", "Library", "StatusBar", "<stretch>"]
        );
        assert_eq!(
            side_ids(&layout.columns[2]),
            [
                "Clock",
                "ServerStatus",
                "Activity",
                "TriggerBanks",
                "HttpLog",
                "Inspector",
                "<stretch>"
            ]
        );
        assert_eq!(layout.columns[1].width, MAIN_COLUMN_WIDTH);
        assert!(layout.columns[1].stretch);
        assert!(!layout.columns[0].stretch);
    }

    #[test]
    fn the_main_column_is_always_there() {
        let layout = build(
            &config(&[
                ("LayoutColumnOrder", "panel1,panel2"),
                ("LayoutPanel1", "Clock"),
            ]),
            &AllPanels,
            0,
        );
        assert_eq!(names(&layout), vec![vec!["mainwindow"], vec!["panel1"]]);
    }

    #[test]
    fn an_empty_order_falls_back_to_the_default() {
        let layout = build(
            &config(&[("LayoutPanel1", "Clock"), ("LayoutPanel2", "Live")]),
            &AllPanels,
            0,
        );
        assert_eq!(
            names(&layout),
            vec![vec!["panel1"], vec!["mainwindow"], vec!["panel2"]]
        );
    }

    #[test]
    fn empty_columns_show_only_when_asked() {
        let rows = [("LayoutColumnOrder", "mainwindow,panel3")];
        assert_eq!(build(&config(&rows), &AllPanels, 0).columns.len(), 1);
        let mut c = config(&rows);
        c.set("ShowEmptyPanels", "true");
        let layout = build(&c, &AllPanels, 0);
        assert_eq!(layout.columns[1].content, ColumnContent::Empty);
    }

    #[test]
    fn unknown_ids_are_skipped_and_ids_are_trimmed() {
        let c = config(&[
            ("LayoutColumnOrder", "panel1,mainwindow"),
            ("LayoutPanel1", " Clock ,Nope,,Live"),
        ]);
        let layout = build(&c, &AllPanels, 0);
        assert_eq!(side_ids(&layout.columns[0]), ["Clock", "Live", "<stretch>"]);
    }

    #[test]
    fn simple_mode_reads_its_own_keys() {
        let c = config(&[
            ("SimpleMode", "true"),
            ("LayoutColumnOrder", "panel1,mainwindow"),
            ("LayoutPanel1", "Clock"),
            ("SimpleLayoutPanel1", "Live"),
        ]);
        let layout = build(&c, &AllPanels, 0);
        assert!(layout.simple_mode);
        // No SimpleLayoutColumnOrder: just the grid.
        assert_eq!(names(&layout), vec![vec!["mainwindow"]]);
        let mut c = c;
        c.set("SimpleLayoutColumnOrder", "mainwindow,panel1");
        let layout = build(&c, &AllPanels, 0);
        assert_eq!(
            layout.columns[0].content,
            ColumnContent::Main { simple_mode: true }
        );
        assert_eq!(side_ids(&layout.columns[1]), ["Live", "<stretch>"]);
    }

    #[test]
    fn size_modes_decide_heights() {
        let c = config(&[
            ("LayoutColumnOrder", "mainwindow,panel1"),
            ("LayoutPanel1", "Clock,Preview,Library,Live"),
            ("PanelSizeMode_Clock", "fixed"),
            ("PanelSizeMode_Preview", "resizable"),
            ("PreviewPanelHeight", "250"),
            ("PanelSizeMode_Library", "expanding"),
            ("PanelSizeMode_Live", "resizable"),
        ]);
        let layout = build(&c, &AllPanels, 0);
        let ColumnContent::Side { items } = &layout.columns[1].content else {
            panic!()
        };
        let slot = |i: usize| match &items[i] {
            ColumnItem::Panel(p) => p.clone(),
            ColumnItem::Stretch => panic!(),
        };
        assert_eq!(slot(0).height, Some(58));
        assert!(!slot(0).resize_handle);
        assert_eq!(slot(1).height, Some(250));
        assert!(slot(1).resize_handle);
        assert!(slot(2).expands);
        assert_eq!(slot(2).height, None);
        // Resizable with nothing stored keeps its own size.
        assert_eq!(slot(3).height, None);
    }

    #[test]
    fn a_panel_listed_twice_shows_only_where_it_was_listed_last() {
        let mut c = Config::new();
        c.set("LayoutColumnOrder", "panel1,mainwindow,panel2");
        c.set("LayoutPanel1", "Clock,Library,Clock");
        c.set("LayoutPanel2", "Inspector,Library");
        let layout = build(&c, &AllPanels, 1080);
        let ids: Vec<Vec<&str>> = layout
            .columns
            .iter()
            .map(|col| match &col.content {
                ColumnContent::Side { items } => items
                    .iter()
                    .filter_map(|i| match i {
                        ColumnItem::Panel(p) => Some(p.id.as_str()),
                        ColumnItem::Stretch => None,
                    })
                    .collect(),
                _ => Vec::new(),
            })
            .collect();
        assert_eq!(ids, [vec!["Clock"], vec![], vec!["Inspector", "Library"]]);

        // Every panel of a column listed again later: the column stays, empty.
        c.set("LayoutPanel1", "Inspector");
        let layout = build(&c, &AllPanels, 1080);
        assert_eq!(layout.columns[0].content, ColumnContent::Empty);
        assert_eq!(layout.columns[0].width, SIDE_COLUMN_WIDTH);
    }

    #[test]
    fn collapsed_panels_shrink_to_their_header() {
        let c = config(&[
            ("LayoutColumnOrder", "mainwindow,panel1"),
            ("LayoutPanel1", "Library"),
            ("PanelSizeMode_Library", "expanding"),
            ("PanelCollapsed_Library", "true"),
        ]);
        let layout = build(&c, &AllPanels, 0);
        let ColumnContent::Side { items } = &layout.columns[1].content else {
            panic!()
        };
        let ColumnItem::Panel(p) = &items[0] else {
            panic!()
        };
        assert!(p.collapsed);
        assert!(!p.expands);
        assert_eq!(p.height, Some(25));
    }

    // difference: ui/panel-heights-fitted-work-area-window
    #[test]
    fn a_tall_column_is_fitted_to_the_screen() {
        // 600 + 400 wanted, 700 available, 120 of chrome: 580 / 1000. The
        // factor is not exact in binary, and the C++ truncates as `as` does:
        // 400 * 0.58 is 231.99999999999997, so 231.
        let c = config(&[
            ("LayoutColumnOrder", "mainwindow,panel1"),
            ("LayoutPanel1", "Preview,Live"),
            ("PanelSizeMode_Preview", "resizable"),
            ("PreviewPanelHeight", "600"),
            ("PanelSizeMode_Live", "resizable"),
            ("LivePanelHeight", "400"),
        ]);
        let layout = build(&c, &AllPanels, 700);
        let ColumnContent::Side { items } = &layout.columns[1].content else {
            panic!()
        };
        let heights: Vec<_> = items
            .iter()
            .filter_map(|i| match i {
                ColumnItem::Panel(p) => p.height,
                ColumnItem::Stretch => None,
            })
            .collect();
        assert_eq!(heights, [348, 231]);
    }

    #[test]
    fn anchoring_down_puts_the_stretch_above_the_first_anchored_panel() {
        let c = config(&[
            ("LayoutColumnOrder", "mainwindow,panel1"),
            ("LayoutPanel1", "Clock,Live,StatusBar"),
            ("PanelAnchor_Live", "down"),
            ("PanelAnchor_StatusBar", "down"),
        ]);
        let layout = build(&c, &AllPanels, 0);
        assert_eq!(
            side_ids(&layout.columns[1]),
            ["Clock", "<stretch>", "Live", "StatusBar"]
        );
    }

    #[test]
    fn min_height_is_carried() {
        let c = config(&[
            ("LayoutColumnOrder", "mainwindow,panel1"),
            ("LayoutPanel1", "Clock"),
            ("MinHeight_Clock", "90"),
        ]);
        let layout = build(&c, &AllPanels, 0);
        let ColumnContent::Side { items } = &layout.columns[1].content else {
            panic!()
        };
        let ColumnItem::Panel(p) = &items[0] else {
            panic!()
        };
        assert_eq!(p.min_height, Some(90));
    }

    fn span_config() -> Config {
        config(&[
            ("LayoutColumnOrder", "panel1,panel2,mainwindow"),
            ("LayoutPanel1", "Clock,Preview,Library"),
            ("LayoutPanel2", "Live,Inspector"),
            ("PanelSpan_Preview", "1"),
            ("PanelSizeMode_Library", "expanding"),
        ])
    }

    #[test]
    fn a_spanning_panel_merges_its_columns() {
        let layout = build(&span_config(), &AllPanels, 0);
        assert_eq!(
            names(&layout),
            vec![vec!["panel1", "panel2"], vec!["mainwindow"]]
        );
        assert_eq!(layout.columns[0].width, 400);
        let ColumnContent::Compound { rows } = &layout.columns[0].content else {
            panic!()
        };
        assert_eq!(rows.len(), 3);
        // Clock beside Live, then Preview across both, then Library beside Inspector.
        let CompoundRow::Segment {
            columns,
            stretch: false,
        } = &rows[0]
        else {
            panic!("{:?}", rows[0])
        };
        assert_eq!(columns.len(), 2);
        let CompoundRow::Span {
            panel: Some(p),
            start: 0,
            span: 2,
            stretch: true,
        } = &rows[1]
        else {
            panic!("{:?}", rows[1])
        };
        assert_eq!(p.id, "Preview");
        let CompoundRow::Segment { stretch: true, .. } = &rows[2] else {
            panic!("{:?}", rows[2])
        };
        assert_eq!(
            layout.panel_ids(),
            ["Clock", "Live", "Preview", "Library", "Inspector"]
        );
    }

    #[test]
    fn a_span_with_a_stored_height_does_not_stretch() {
        let mut c = span_config();
        c.set("PreviewPanelHeight", "300");
        c.set("PanelSizeMode_Library", "fixed");
        let layout = build(&c, &AllPanels, 0);
        let ColumnContent::Compound { rows } = &layout.columns[0].content else {
            panic!()
        };
        let CompoundRow::Span {
            panel: Some(p),
            stretch: false,
            ..
        } = &rows[1]
        else {
            panic!()
        };
        assert_eq!(p.height, Some(300));
        assert_eq!(rows.last(), Some(&CompoundRow::Stretch));
    }

    #[test]
    fn a_span_never_crosses_the_main_column() {
        let c = config(&[
            ("LayoutColumnOrder", "panel1,mainwindow,panel2"),
            ("LayoutPanel1", "Preview"),
            ("LayoutPanel2", "Live"),
            ("PanelSpan_Preview", "1"),
        ]);
        let layout = build(&c, &AllPanels, 0);
        assert_eq!(
            names(&layout),
            vec![vec!["panel1"], vec!["mainwindow"], vec!["panel2"]]
        );
    }

    #[test]
    fn a_rightward_span_with_no_room_takes_the_left() {
        // panel2 spans 1 to the right, but the main column is there: it takes
        // panel1 instead. Deliberate difference: the C++ second pass walked with
        // i++ and covered panel2 twice.
        let c = config(&[
            ("LayoutColumnOrder", "panel1,panel2,mainwindow"),
            ("LayoutPanel1", "Clock"),
            ("LayoutPanel2", "Preview"),
            ("PanelSpan_Preview", "2"),
        ]);
        let layout = build(&c, &AllPanels, 0);
        assert_eq!(
            names(&layout),
            vec![vec!["panel1", "panel2"], vec!["mainwindow"]]
        );
        let ColumnContent::Compound { rows } = &layout.columns[0].content else {
            panic!()
        };
        let span = rows.iter().find_map(|r| match r {
            CompoundRow::Span { start, span, .. } => Some((*start, *span)),
            _ => None,
        });
        assert_eq!(span, Some((0, 2)));
    }

    #[test]
    fn legacy_right_span_value_means_one() {
        let c = config(&[
            ("LayoutColumnOrder", "mainwindow,panel1,panel2"),
            ("LayoutPanel1", "Preview"),
            ("LayoutPanel2", "Live"),
            ("PanelSpan_Preview", "right"),
        ]);
        let layout = build(&c, &AllPanels, 0);
        assert_eq!(
            names(&layout),
            vec![vec!["mainwindow"], vec!["panel1", "panel2"]]
        );
    }

    #[test]
    fn overlapping_spans_merge_into_one_group() {
        let c = config(&[
            ("LayoutColumnOrder", "mainwindow,panel1,panel2,panel3"),
            ("LayoutPanel1", "Preview"),
            ("LayoutPanel2", "Clock"),
            ("LayoutPanel3", "Live"),
            ("PanelSpan_Preview", "1"),
            ("PanelSpan_Live", "1"),
            ("PanelSpanDir_Live", "left"),
        ]);
        let layout = build(&c, &AllPanels, 0);
        assert_eq!(
            names(&layout),
            vec![vec!["mainwindow"], vec!["panel1", "panel2", "panel3"]]
        );
    }

    #[test]
    fn the_same_span_panel_in_two_columns_does_not_hang() {
        let c = config(&[
            ("LayoutColumnOrder", "mainwindow,panel1,panel2"),
            ("LayoutPanel1", "Preview"),
            ("LayoutPanel2", "Preview"),
            ("PanelSpan_Preview", "1"),
        ]);
        let layout = build(&c, &AllPanels, 0);
        let ColumnContent::Compound { rows } = &layout.columns[1].content else {
            panic!()
        };
        assert_eq!(
            rows.iter()
                .filter(|r| matches!(r, CompoundRow::Span { .. }))
                .count(),
            2
        );
    }
}
