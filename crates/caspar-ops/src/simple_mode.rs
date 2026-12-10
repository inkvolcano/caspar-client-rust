//! `src/Widgets/SimpleModeWidget`: the Simple Mode centre view, a
//! Companion-style grid of square button slots.
//!
//! Flagged rundown items ("Show as button") occupy slots, persisted per item
//! as `simpleModeSlot` in the rundown XML; the other slots are empty
//! placeholders. A key is a rectangle: double width on request, and as tall as
//! its content needs (or as asked). Separators are headings or gaps; a group
//! set to "treat as shotbox" is a rack of up to four rows; a group set to
//! "treat as dropdown" is a chooser over its children. The bottom bar moves
//! the selected key to a free slot or takes it off the grid.
//!
//! This module is the grid without the window: which key sits where, how big,
//! what the cursor and Move do, and which keys are lit. `ui::simple_mode`
//! draws it.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::host::{with_undo, CommandKind, ConfigStore, ItemId, OpsEvent, PlayoutType, Rundown};
use qtcompat::to_int_or_zero as to_int;

/// A shotbox key holds this many rows.
pub const SHOTBOX_MAX_ROWS: usize = 4;
/// A shotbox key's row height.
pub const SHOTBOX_ROW_HEIGHT: i32 = 30;
/// A shotbox key's title height.
pub const SHOTBOX_TITLE_HEIGHT: i32 = 18;
/// Space between keys.
pub const GRID_SPACING: i32 = 6;
/// Empty rows shown below the last occupied one.
pub const SPARE_ROWS: i32 = 1;
/// The smallest key.
pub const MIN_CELL_SIZE: i32 = 90;
/// The largest key.
pub const MAX_CELL_SIZE: i32 = 420;
/// Space inside a key's edge.
pub const CELL_MARGIN: i32 = 5;
/// Space between a key's parts.
pub const CELL_SPACING: i32 = 3;
/// An invoke row's height.
pub const INVOKE_ROW_HEIGHT: i32 = 24;
/// A dropdown's height.
pub const DROPDOWN_HEIGHT: i32 = 30;
/// A sub-label's height.
pub const SUBLABEL_HEIGHT: i32 = 15;
/// A badge's height.
pub const BADGE_HEIGHT: i32 = 15;
/// The tally strip's height.
pub const TALLY_HEIGHT: i32 = 5;
/// Pixel size of the icon glyph above a key's label.
pub const ICON_SIZE: i32 = 26;
/// A key's label size when none is set.
pub const DEFAULT_LABEL_SIZE: i32 = 13;

/// The hint while nothing is moving.
pub const HINT_IDLE: &str =
    "Arrow keys move the cursor. Select a button to move or remove it; save the rundown to keep the arrangement.";
/// The hint while a key is moving.
pub const HINT_MOVING: &str =
    "Click a free slot to place the button \u{2014} press Move again to cancel.";
/// Shown when no item is a button.
pub const NO_ITEMS_HINT: &str =
    "No items flagged for Simple Mode yet \u{2014} switch to the normal interface,\n\
select an item and enable \"Show as button\" in the inspector's Output section.";

/// The Label Size menu.
pub const LABEL_SIZES: [(&str, i32); 5] = [
    ("Small", 11),
    ("Normal (default)", 0),
    ("Large", 16),
    ("Extra Large", 20),
    ("Huge", 26),
];
/// The Width menu.
pub const WIDTHS: [(&str, i32); 2] = [("Single", 1), ("Double", 2)];
/// The Height menu.
pub const HEIGHTS: [(&str, i32); 3] = [("Auto (fit content)", 0), ("Single", 1), ("Double", 2)];

/// How tall text is, for sizing keys: the font metrics of the window that
/// draws them.
pub trait TextMeasure {
    /// One line of text at `pixel_size`.
    fn line_height(&self, pixel_size: i32) -> i32;
    /// `text` word-wrapped to `width`, bold, at `pixel_size`.
    fn wrapped_height(&self, text: &str, pixel_size: i32, width: i32) -> i32;
}

/// An invoke sub-button on a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvokeButton {
    /// The item the invoke fires on.
    pub item: ItemId,
    /// The function invoked.
    pub function: String,
    /// The button's label.
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// An item placed in a slot.
pub struct SlotEntry {
    /// The item.
    pub item: ItemId,
    /// Rows it spans.
    pub span_rows: i32,
    /// Columns it spans.
    pub span_cols: i32,
}

/// What a cell of the grid is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CellKind {
    /// An item's key.
    Key,
    /// A separator.
    Separator,
    /// A group treated as a shotbox.
    Shotbox {
        /// The items in its rows.
        rows: Vec<ItemId>,
    },
    /// An empty slot.
    Empty,
}

/// One drawn cell, at its slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    /// The slot number.
    pub slot: i32,
    /// The row.
    pub row: i32,
    /// The column.
    pub column: i32,
    /// Rows it spans.
    pub span_rows: i32,
    /// Columns it spans.
    pub span_cols: i32,
    /// What it holds.
    pub kind: CellKind,
    /// The item, for everything but an empty slot.
    pub item: Option<ItemId>,
}

#[derive(Debug, Clone)]
/// Simple Mode: the rundown as a grid of keys, without the window.
pub struct SimpleMode {
    /// Grid columns.
    pub columns: i32,
    /// Grid rows, as configured.
    pub rows: i32,
    /// Rows drawn (more when keys are placed past the end).
    pub rendered_rows: i32,
    /// A cell's size in pixels.
    pub cell_size: i32,
    /// Arrow-key cursor, over buttons and empty slots; -1 for none.
    pub cursor_slot: i32,
    /// A key is being moved.
    pub move_mode: bool,
    /// The key selected.
    pub selected: Option<ItemId>,
    /// Play and Stop are shown on keys.
    pub show_play_stop: bool,
    /// Preview controls are shown on keys.
    pub show_preview_controls: bool,
    /// Placed items, by slot.
    pub slot_entries: BTreeMap<i32, SlotEntry>,
    /// The cells drawn.
    pub cells: Vec<Cell>,
    /// No rundown open.
    pub no_rundown: bool,
    last_fired_by_channel: HashMap<i32, ItemId>,
}

impl Default for SimpleMode {
    fn default() -> Self {
        Self {
            columns: 4,
            rows: 3,
            rendered_rows: 3,
            cell_size: 116,
            cursor_slot: -1,
            move_mode: false,
            selected: None,
            show_play_stop: true,
            show_preview_controls: true,
            slot_entries: BTreeMap::new(),
            cells: Vec::new(),
            no_rundown: false,
            last_fired_by_channel: HashMap::new(),
        }
    }
}

/// The grid's columns and rows from Settings, 1..=12, else 4 x 3.
pub fn grid_size(config: &dyn ConfigStore) -> (i32, i32) {
    let read = |name: &str, default: i32| {
        let v = config.get(name);
        if v.is_empty() {
            default
        } else {
            to_int(&v).clamp(1, 12)
        }
    };
    (read("SimpleModeColumns", 4), read("SimpleModeRows", 3))
}

/// Saves the grid's size.
pub fn set_grid_size(config: &mut dyn ConfigStore, columns: i32, rows: i32) {
    config.set("SimpleModeColumns", &columns.to_string());
    config.set("SimpleModeRows", &rows.to_string());
}

/// Square cells sized so the configured grid fills the viewport; the smaller
/// dimension wins.
pub fn compute_cell_size(columns: i32, rows: i32, viewport_w: i32, viewport_h: i32) -> i32 {
    let cols = columns.max(1);
    let rows = rows.max(1);
    let w = viewport_w - GRID_SPACING * (cols - 1) - 2;
    let h = viewport_h - GRID_SPACING * (rows - 1) - 2;
    (w / cols).min(h / rows).clamp(MIN_CELL_SIZE, MAX_CELL_SIZE)
}

fn is_shotbox(r: &dyn Rundown, item: ItemId) -> bool {
    r.item(item)
        .and_then(|d| d.group.as_ref())
        .is_some_and(|g| g.treat_as_shotbox)
}

/// The flagged items, depth first; a child of a shotbox is already a row of
/// its parent's key and gets none of its own.
pub fn collect_flagged(r: &dyn Rundown) -> Vec<ItemId> {
    r.depth_first()
        .into_iter()
        .filter(|i| r.item(*i).is_some_and(|d| d.simple.show))
        .filter(|i| !r.parent(*i).is_some_and(|p| is_shotbox(r, p)))
        .collect()
}

/// A shotbox key's rows: the first four children in rundown order, separators
/// skipped.
pub fn collect_shotbox_rows(r: &dyn Rundown, item: ItemId) -> Vec<ItemId> {
    r.children(Some(item))
        .into_iter()
        .filter(|c| r.item(*c).is_some_and(|d| d.kind != CommandKind::Separator))
        .take(SHOTBOX_MAX_ROWS)
        .collect()
}

/// A template key's own labelled invokes; a group key's are those of every
/// descendant template flagged "Show invokes on group button".
pub fn collect_invoke_buttons(r: &dyn Rundown, item: ItemId) -> Vec<InvokeButton> {
    let mut result = Vec::new();
    let append = |target: ItemId, result: &mut Vec<InvokeButton>| {
        let Some(t) = r.item(target).and_then(|d| d.template.as_ref()) else {
            return;
        };
        for (i, function) in t.invokes.iter().enumerate() {
            let label = t
                .invoke_labels
                .get(i)
                .map(|l| qtcompat::string::trimmed(l).to_string())
                .unwrap_or_default();
            if label.is_empty() {
                continue;
            }
            result.push(InvokeButton {
                item: target,
                function: function.clone(),
                label,
            });
        }
    };
    let Some(d) = r.item(item) else { return result };
    if d.kind == CommandKind::Template {
        append(item, &mut result);
        return result;
    }
    if !d.is_group() {
        return result;
    }
    fn walk(r: &dyn Rundown, parent: ItemId, out: &mut Vec<ItemId>) {
        for child in r.children(Some(parent)) {
            out.push(child);
            walk(r, child, out);
        }
    }
    let mut descendants = Vec::new();
    walk(r, item, &mut descendants);
    for child in descendants {
        if r.item(child)
            .is_some_and(|c| c.simple.group_invokes && c.kind == CommandKind::Template)
        {
            append(child, &mut result);
        }
    }
    result
}

impl SimpleMode {
    /// An empty grid.
    pub fn new() -> Self {
        Self::default()
    }

    /// The text under the Move button.
    pub fn hint(&self) -> &'static str {
        if self.move_mode {
            HINT_MOVING
        } else {
            HINT_IDLE
        }
    }

    /// Columns `item`'s key spans.
    pub fn span_cols(&self, r: &dyn Rundown, item: ItemId) -> i32 {
        let width = r.item(item).map(|d| d.simple.width).unwrap_or(1);
        width.clamp(1, self.columns.max(1))
    }

    /// The play/stop/preview/next controls are squares: each one's height is
    /// its share of the cell width.
    pub fn controls_height(&self, r: &dyn Rundown, item: ItemId) -> i32 {
        let next = r.item(item).is_some_and(|d| d.simple.next_button);
        let count = if self.show_play_stop { 2 } else { 0 }
            + next as i32
            + self.show_preview_controls as i32;
        if count == 0 {
            return 0;
        }
        let inner = self.cell_size - 2 * CELL_MARGIN - CELL_SPACING * (count - 1);
        (inner / count).max(20)
    }

    /// Whether `item` is a dropdown group with children.
    pub fn is_dropdown(r: &dyn Rundown, item: ItemId) -> bool {
        r.item(item)
            .and_then(|d| d.group.as_ref())
            .is_some_and(|g| g.treat_as_dropdown)
            && !r.children(Some(item)).is_empty()
    }

    /// How many slots tall a key is: what it holds, measured as the window
    /// lays it out, unless the operator set a height.
    pub fn span_rows(&self, r: &dyn Rundown, item: ItemId, measure: &dyn TextMeasure) -> i32 {
        let Some(d) = r.item(item) else { return 1 };
        if d.kind == CommandKind::Separator {
            return 1;
        }
        if d.group.as_ref().is_some_and(|g| g.treat_as_shotbox) {
            let rows = (collect_shotbox_rows(r, item).len() as i32).max(1);
            let wanted = SHOTBOX_TITLE_HEIGHT + rows * SHOTBOX_ROW_HEIGHT + 12;
            return ((wanted + self.cell_size - 1) / self.cell_size).max(1);
        }
        if d.simple.height > 0 {
            return d.simple.height;
        }
        let invokes = collect_invoke_buttons(r, item).len() as i32;
        let dropdown = Self::is_dropdown(r, item);
        let span_cols = self.span_cols(r, item);
        let inner_width =
            (span_cols * self.cell_size + (span_cols - 1) * GRID_SPACING - 2 * CELL_MARGIN).max(1);
        let mut content = 0;
        let mut items = 0;
        let controls = self.controls_height(r, item);
        if controls > 0 {
            content += controls;
            items += 1;
        }
        items += 1; // leading stretch
        if !d.simple.icon.is_empty() {
            content += measure.line_height(ICON_SIZE);
            items += 1;
        }
        let label_size = if d.simple.label_size > 0 {
            d.simple.label_size
        } else {
            DEFAULT_LABEL_SIZE
        };
        content += measure.wrapped_height(
            qtcompat::string::section_last(&d.label, '/'),
            label_size,
            inner_width,
        );
        items += 1;
        if dropdown {
            content += SUBLABEL_HEIGHT;
            items += 1;
        }
        items += 1; // trailing stretch
        if dropdown {
            content += DROPDOWN_HEIGHT;
            items += 1;
        }
        content += invokes * (INVOKE_ROW_HEIGHT - 2);
        items += invokes;
        content += BADGE_HEIGHT;
        items += 1;
        content += TALLY_HEIGHT;
        items += 1;
        let needed = 2 * CELL_MARGIN + content + CELL_SPACING * (items - 1).max(0);
        let mut span = 1;
        while needed > span * self.cell_size + (span - 1) * GRID_SPACING {
            span += 1;
        }
        span
    }

    fn can_place(&self, occupied: &BTreeSet<i32>, anchor: i32, rows: i32, cols: i32) -> bool {
        if anchor < 0 || anchor % self.columns + cols > self.columns {
            return false;
        }
        (0..rows).all(|r| (0..cols).all(|c| !occupied.contains(&(anchor + r * self.columns + c))))
    }

    /// Explicit slots first (first claimant wins), then the rest at the lowest
    /// anchor where the whole key fits.
    pub fn assign_slots(&mut self, r: &dyn Rundown, items: &[ItemId], measure: &dyn TextMeasure) {
        self.slot_entries.clear();
        let mut occupied = BTreeSet::new();
        let place = |me: &mut Self,
                     occupied: &mut BTreeSet<i32>,
                     anchor: i32,
                     item: ItemId,
                     rows: i32,
                     cols: i32| {
            for rr in 0..rows {
                for c in 0..cols {
                    occupied.insert(anchor + rr * me.columns + c);
                }
            }
            me.slot_entries.insert(
                anchor,
                SlotEntry {
                    item,
                    span_rows: rows,
                    span_cols: cols,
                },
            );
        };
        let mut unplaced = Vec::new();
        for &item in items {
            let rows = self.span_rows(r, item, measure);
            let cols = self.span_cols(r, item);
            let slot = r.item(item).map(|d| d.simple.slot).unwrap_or(-1);
            if slot >= 0 && self.can_place(&occupied, slot, rows, cols) {
                place(self, &mut occupied, slot, item, rows, cols);
            } else {
                unplaced.push(item);
            }
        }
        for item in unplaced {
            let rows = self.span_rows(r, item, measure);
            let cols = self.span_cols(r, item);
            let mut anchor = 0;
            while !self.can_place(&occupied, anchor, rows, cols) {
                anchor += 1;
            }
            place(self, &mut occupied, anchor, item, rows, cols);
        }
    }

    /// Give every drawn key a slot the first time, so removing one never makes
    /// the others slide up. A key that already has one keeps it even when it
    /// was drawn elsewhere this time because a neighbour grew.
    pub fn materialize_slots(&self, r: &mut dyn Rundown) {
        for (&slot, entry) in &self.slot_entries {
            if let Some(d) = r.item_mut(entry.item) {
                if d.simple.slot < 0 {
                    d.simple.slot = slot;
                }
            }
        }
    }

    /// A slot is a flat index; when the column count changes every saved slot
    /// is translated through its row and column, so keys stay put.
    pub fn remap_slots_for_column_count(&self, r: &mut dyn Rundown, config: &mut dyn ConfigStore) {
        let previous = to_int(&config.get("SimpleModeSlotColumns"));
        if previous == self.columns {
            return;
        }
        if previous > 0 {
            for item in collect_flagged(r) {
                let Some(d) = r.item_mut(item) else { continue };
                let slot = d.simple.slot;
                if slot < 0 {
                    continue;
                }
                let row = slot / previous;
                let column = (slot % previous).min(self.columns - 1);
                d.simple.slot = row * self.columns + column;
            }
        }
        config.set("SimpleModeSlotColumns", &self.columns.to_string());
    }

    /// Rebuild the grid from the active rundown's flagged items.
    pub fn refresh(
        &mut self,
        rundown: Option<&mut dyn Rundown>,
        config: &mut dyn ConfigStore,
        viewport: (i32, i32),
        measure: &dyn TextMeasure,
    ) {
        self.cells.clear();
        self.slot_entries.clear();
        self.move_mode = false;
        let (columns, rows) = grid_size(config);
        self.columns = columns.max(1);
        self.rows = rows.max(1);
        self.cell_size = compute_cell_size(self.columns, self.rows, viewport.0, viewport.1);
        let Some(r) = rundown else {
            self.no_rundown = true;
            self.update_move_bar_state();
            return;
        };
        self.no_rundown = false;
        let play_stop = config.get("SimpleModeShowPlayStop");
        self.show_play_stop = play_stop.is_empty() || play_stop == "true";
        let preview = config.get("SimpleModeShowPreview");
        self.show_preview_controls = preview.is_empty() || preview == "true";

        self.remap_slots_for_column_count(r, config);
        let items = collect_flagged(r);
        self.assign_slots(r, &items, measure);
        self.materialize_slots(r);

        let mut covered = BTreeSet::new();
        let mut highest = -1;
        for (&slot, e) in &self.slot_entries {
            for rr in 0..e.span_rows {
                for c in 0..e.span_cols {
                    let cell = slot + rr * self.columns + c;
                    covered.insert(cell);
                    highest = highest.max(cell);
                }
            }
        }
        let mut rendered = self.rows;
        if highest >= 0 {
            rendered = rendered.max(highest / self.columns + 1 + SPARE_ROWS);
        }
        self.rendered_rows = rendered;
        let total = rendered * self.columns;
        if self.cursor_slot >= total {
            self.cursor_slot = -1;
        }
        for slot in 0..total {
            let (row, column) = (slot / self.columns, slot % self.columns);
            if let Some(e) = self.slot_entries.get(&slot) {
                let d = r.item(e.item);
                let kind = match d {
                    Some(d) if d.kind == CommandKind::Separator => CellKind::Separator,
                    Some(d) if d.group.as_ref().is_some_and(|g| g.treat_as_shotbox) => {
                        CellKind::Shotbox {
                            rows: collect_shotbox_rows(r, e.item),
                        }
                    }
                    _ => CellKind::Key,
                };
                self.cells.push(Cell {
                    slot,
                    row,
                    column,
                    span_rows: e.span_rows,
                    span_cols: e.span_cols,
                    kind,
                    item: Some(e.item),
                });
            } else if !covered.contains(&slot) {
                self.cells.push(Cell {
                    slot,
                    row,
                    column,
                    span_rows: 1,
                    span_cols: 1,
                    kind: CellKind::Empty,
                    item: None,
                });
            }
        }
        self.update_move_bar_state();
    }

    /// Whether the selection is a key on the grid (Move and Remove enabled).
    pub fn has_selection(&self) -> bool {
        self.selected
            .is_some_and(|s| self.slot_entries.values().any(|e| e.item == s))
    }

    fn update_move_bar_state(&mut self) {
        if !self.has_selection() {
            self.move_mode = false;
        }
    }

    /// Starts or stops moving the selected key.
    pub fn set_move_mode(&mut self, active: bool) {
        self.move_mode = active && self.selected.is_some();
    }

    /// The rundown's selection changed (however it was changed).
    pub fn item_selected(&mut self, item: Option<ItemId>) {
        if item != self.selected {
            self.move_mode = false;
        }
        self.selected = item;
        if let Some(s) = item {
            if let Some((&slot, _)) = self.slot_entries.iter().find(|(_, e)| e.item == s) {
                self.cursor_slot = slot;
            }
        }
        self.update_move_bar_state();
    }

    /// Arrow keys: a spanning key acts as one cell. Landing on a key selects it.
    pub fn navigate_cursor(&mut self, dx: i32, dy: i32, r: &mut dyn Rundown) {
        let total = self.rendered_rows * self.columns;
        if total <= 0 {
            return;
        }
        let mut anchor_of = HashMap::new();
        for (&slot, e) in &self.slot_entries {
            for rr in 0..e.span_rows {
                for c in 0..e.span_cols {
                    anchor_of.insert(slot + rr * self.columns + c, slot);
                }
            }
        }
        let target = if self.cursor_slot < 0 {
            self.slot_entries.keys().next().copied().unwrap_or(0)
        } else {
            let mut row = self.cursor_slot / self.columns;
            let mut col = self.cursor_slot % self.columns;
            if dy > 0 {
                if let Some(e) = self.slot_entries.get(&self.cursor_slot) {
                    row += e.span_rows - 1;
                }
            }
            row += dy;
            col += dx;
            if col < 0 || col >= self.columns || row < 0 || row >= self.rendered_rows {
                return;
            }
            let t = row * self.columns + col;
            let t = anchor_of.get(&t).copied().unwrap_or(t);
            if t == self.cursor_slot {
                return;
            }
            t
        };
        self.cursor_slot = target;
        if let Some(e) = self.slot_entries.get(&target) {
            r.set_current(Some(e.item));
            self.item_selected(Some(e.item));
        }
    }

    /// A click on an empty slot: places the selection when Move is armed,
    /// otherwise puts the cursor there. True when the grid must be rebuilt.
    pub fn empty_slot_pressed(&mut self, slot: i32, r: &mut dyn Rundown) -> bool {
        if self.move_mode {
            self.place_selected_at(slot, r)
        } else {
            self.cursor_slot = slot;
            false
        }
    }

    /// Move the selected key so its top-left lands on `target`: whole, inside
    /// the grid, on free cells only (its own count as free). One undo step,
    /// which also covers writing down every other key's position.
    pub fn place_selected_at(&mut self, target: i32, r: &mut dyn Rundown) -> bool {
        let Some(selected) = self.selected.filter(|_| self.move_mode) else {
            return false;
        };
        let Some((_, moved)) = self
            .slot_entries
            .iter()
            .find(|(_, e)| e.item == selected)
            .map(|(s, e)| (*s, *e))
        else {
            return false;
        };
        if target % self.columns + moved.span_cols > self.columns {
            return false;
        }
        let cells: BTreeSet<i32> = (0..moved.span_rows)
            .flat_map(|rr| (0..moved.span_cols).map(move |c| (rr, c)))
            .map(|(rr, c)| target + rr * self.columns + c)
            .collect();
        for (&slot, e) in &self.slot_entries {
            if e.item == selected {
                continue;
            }
            for rr in 0..e.span_rows {
                for c in 0..e.span_cols {
                    if cells.contains(&(slot + rr * self.columns + c)) {
                        return false;
                    }
                }
            }
        }
        let entries = self.slot_entries.clone();
        with_undo(r, "Move Simple Mode Button", |r| {
            for (&slot, e) in &entries {
                if let Some(d) = r.item_mut(e.item) {
                    if d.simple.slot < 0 {
                        d.simple.slot = slot;
                    }
                }
            }
            if let Some(d) = r.item_mut(selected) {
                d.simple.slot = target;
            }
        });
        self.move_mode = false;
        true
    }

    /// A press on a shotbox key while Move is armed puts the selection in it.
    /// True when it went in (rebuild the grid).
    pub fn shotbox_pressed(&mut self, shotbox: ItemId, r: &mut dyn Rundown) -> bool {
        if self.move_mode && self.selected.is_some() && r.move_current_into(shotbox) {
            self.move_mode = false;
            return true;
        }
        r.set_current(Some(shotbox));
        false
    }

    /// Remove from Grid / Remove: clears "Show in Simple Mode"; the rundown
    /// item itself is kept.
    pub fn remove_from_grid(&mut self, item: ItemId, r: &mut dyn Rundown) {
        self.move_mode = false;
        with_undo(r, "Remove From Simple Mode", |r| {
            if let Some(d) = r.item_mut(item) {
                d.simple.show = false;
            }
        });
    }

    /// Sets a key's label size, as one undo step.
    pub fn set_label_size(&self, item: ItemId, size: i32, r: &mut dyn Rundown) {
        with_undo(r, "Change Label Size", |r| {
            if let Some(d) = r.item_mut(item) {
                d.simple.label_size = size;
            }
        });
    }

    /// Sets a key's width, as one undo step.
    pub fn set_width(&self, item: ItemId, width: i32, r: &mut dyn Rundown) {
        with_undo(r, "Change Button Size", |r| {
            if let Some(d) = r.item_mut(item) {
                d.simple.width = width;
            }
        });
    }

    /// Sets a key's height, as one undo step.
    pub fn set_height(&self, item: ItemId, height: i32, r: &mut dyn Rundown) {
        with_undo(r, "Change Button Size", |r| {
            if let Some(d) = r.item_mut(item) {
                d.simple.height = height;
            }
        });
    }

    /// Sets a key's icon, as one undo step.
    pub fn set_icon(&self, item: ItemId, icon: &str, r: &mut dyn Rundown) {
        with_undo(r, "Set Button Icon", |r| {
            if let Some(d) = r.item_mut(item) {
                d.simple.icon = icon.to_string();
            }
        });
    }

    /// A dropdown key's chooser: what Play / F2 fires, remembered in the XML.
    pub fn choose_dropdown(&self, group: ItemId, index: i32, r: &mut dyn Rundown) {
        if let Some(g) = r.item_mut(group).and_then(|d| d.group.as_mut()) {
            g.dropdown_index = index;
        }
        r.set_current(Some(group));
    }

    /// Play, Stop, PVW or Next on a key or a shotbox row.
    pub fn fire(&self, item: ItemId, kind: PlayoutType, events: &mut Vec<OpsEvent>) {
        events.push(OpsEvent::ExecuteItem { kind, item });
    }

    /// Fires an invoke button.
    pub fn fire_invoke(&self, invoke: &InvokeButton, events: &mut Vec<OpsEvent>) {
        events.push(OpsEvent::InvokeItem {
            item: invoke.item,
            function: invoke.function.clone(),
        });
    }

    /// The rundown marked an item active on a channel: one lit key per channel
    /// (or one overall when the indicator is global).
    pub fn item_fired(&mut self, item: ItemId, channel: i32, config: &dyn ConfigStore) {
        if config.get("ActiveIndicatorPerChannel") == "false" {
            self.last_fired_by_channel.clear();
        }
        self.last_fired_by_channel.insert(channel, item);
    }

    /// Stopped or cleared: its key goes dark if it is the lit one; clearing the
    /// whole channel darkens whatever key it had.
    pub fn item_stopped(&mut self, item: ItemId, channel: i32, whole_channel: bool) {
        if !self.last_fired_by_channel.contains_key(&channel) {
            return;
        }
        if !whole_channel && self.last_fired_by_channel.get(&channel) != Some(&item) {
            return;
        }
        self.last_fired_by_channel.remove(&channel);
    }

    /// Items were destroyed or rebuilt: nothing the grid held is valid.
    pub fn structure_changed(&mut self) {
        self.last_fired_by_channel.clear();
        self.cells.clear();
        self.slot_entries.clear();
    }

    /// A key's tally is lit when its item is the last fired on its base channel.
    pub fn is_lit(&self, item: ItemId, base_channel: i32) -> bool {
        self.last_fired_by_channel.get(&base_channel) == Some(&item)
    }

    /// The label a key shows: the last part of its label path.
    pub fn key_label(r: &dyn Rundown, item: ItemId) -> String {
        r.item(item)
            .map(|d| qtcompat::string::section_last(&d.label, '/').to_string())
            .unwrap_or_default()
    }

    /// A dropdown key's choices and the armed one.
    pub fn dropdown_choices(r: &dyn Rundown, group: ItemId) -> (Vec<String>, usize) {
        let children = r.children(Some(group));
        let labels: Vec<String> = children
            .iter()
            .enumerate()
            .map(|(i, c)| {
                r.item(*c)
                    .map(|d| qtcompat::string::section_last(&d.label, '/').to_string())
                    .unwrap_or_else(|| format!("Item {}", i + 1))
            })
            .collect();
        let index = r
            .item(group)
            .and_then(|d| d.group.as_ref())
            .map(|g| g.dropdown_index)
            .unwrap_or(0);
        let chosen = index.clamp(0, (labels.len() as i32 - 1).max(0)) as usize;
        (labels, chosen)
    }
}

/// A fixed-width estimate of text height, for tests and headless use.
#[derive(Debug, Default, Clone, Copy)]
pub struct EstimateMeasure;

impl TextMeasure for EstimateMeasure {
    fn line_height(&self, pixel_size: i32) -> i32 {
        pixel_size + pixel_size / 4 + 1
    }
    fn wrapped_height(&self, text: &str, pixel_size: i32, width: i32) -> i32 {
        let per_line = (width / (pixel_size * 6 / 10).max(1)).max(1) as usize;
        let lines = text.chars().count().div_ceil(per_line).max(1) as i32;
        lines * self.line_height(pixel_size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::{GroupData, ItemData, MemoryConfig, SimpleModeProps, TemplateData};
    use crate::mock::MockRundown;

    fn key(label: &str, slot: i32) -> ItemData {
        ItemData {
            label: label.into(),
            simple: SimpleModeProps {
                show: true,
                slot,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn grid(r: &mut MockRundown, config: &mut MemoryConfig) -> SimpleMode {
        let mut g = SimpleMode::new();
        g.refresh(
            Some(r),
            config,
            (4 * 120 + 18 + 2, 3 * 120 + 12 + 2),
            &EstimateMeasure,
        );
        g
    }

    #[test]
    fn keys_take_their_slots_then_the_lowest_free_one_and_are_written_down() {
        let mut r = MockRundown::new("/a.xml");
        let a = r.add(None, key("A", 5));
        let b = r.add(None, key("B", -1));
        let c = r.add(None, key("C", 5)); // claim lost: first claimant wins
        r.add(
            None,
            ItemData {
                label: "not flagged".into(),
                ..Default::default()
            },
        );
        let mut config = MemoryConfig::default();
        let g = grid(&mut r, &mut config);
        assert_eq!(g.cell_size, 120);
        assert_eq!(g.slot_entries[&5].item, a);
        assert_eq!(g.slot_entries[&0].item, b);
        assert_eq!(g.slot_entries[&1].item, c);
        assert_eq!(r.item(b).unwrap().simple.slot, 0, "materialised");
        assert_eq!(
            r.item(c).unwrap().simple.slot,
            5,
            "a key with a home keeps it"
        );
        assert_eq!(g.rendered_rows, 3);
        assert_eq!(g.cells.len(), 12);
        assert_eq!(config.get("SimpleModeSlotColumns"), "4");
    }

    #[test]
    fn spans_shotbox_rows_and_invokes() {
        let mut r = MockRundown::new("/a.xml");
        let mut wide = key("Wide", 0);
        wide.simple.width = 2;
        wide.simple.height = 2;
        let w = r.add(None, wide);
        let mut sb = key("Rack", -1);
        sb.kind = CommandKind::Group;
        sb.group = Some(GroupData {
            treat_as_shotbox: true,
            ..Default::default()
        });
        let s = r.add(None, sb);
        for i in 0..5 {
            r.add(Some(s), key(&format!("Row {i}"), -1)); // flagged, but inside a shotbox
        }
        let mut t = key("Tmpl", -1);
        t.kind = CommandKind::Template;
        t.template = Some(TemplateData {
            invokes: vec!["a()".into(), "b()".into(), "c()".into()],
            invoke_labels: vec!["In".into(), " ".into(), "Out".into()],
            ..Default::default()
        });
        let tm = r.add(None, t);
        let mut config = MemoryConfig::default();
        let g = grid(&mut r, &mut config);
        assert_eq!(
            g.slot_entries[&0],
            SlotEntry {
                item: w,
                span_rows: 2,
                span_cols: 2
            }
        );
        // 18 + 4*30 + 12 = 150 > 120: two slots tall, at slot 2.
        assert_eq!(
            g.slot_entries[&2],
            SlotEntry {
                item: s,
                span_rows: 2,
                span_cols: 1
            }
        );
        assert_eq!(collect_shotbox_rows(&r, s).len(), 4);
        let inv = collect_invoke_buttons(&r, tm);
        assert_eq!(
            inv.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(),
            ["In", "Out"]
        );
        assert_eq!(
            g.slot_entries.len(),
            3,
            "rows of a shotbox get no key of their own"
        );
        assert!(g
            .cells
            .iter()
            .any(|c| matches!(&c.kind, CellKind::Shotbox { rows } if rows.len() == 4)));
    }

    // difference: ops/simple-mode-icon-picker
    #[test]
    fn the_icon_is_the_text_typed_as_one_undo_step() {
        let mut r = MockRundown::new("/a.xml");
        let a = r.add(None, key("A", -1));
        let mut config = MemoryConfig::default();
        let g = grid(&mut r, &mut config);
        // Any text, emoji or not, is the icon: no picker checks it.
        g.set_icon(a, "\u{1F3AC} go", &mut r);
        assert_eq!(r.item(a).unwrap().simple.icon, "\u{1F3AC} go");
        assert_eq!(r.undo_steps, ["Set Button Icon"]);
    }

    #[test]
    fn move_remove_and_cursor() {
        let mut r = MockRundown::new("/a.xml");
        let a = r.add(None, key("A", -1));
        let b = r.add(None, key("B", -1));
        let mut config = MemoryConfig::default();
        let mut g = grid(&mut r, &mut config);
        g.set_move_mode(true);
        assert!(!g.move_mode, "nothing selected, nothing to move");
        g.item_selected(Some(a));
        g.set_move_mode(true);
        assert!(!g.place_selected_at(1, &mut r), "occupied");
        assert!(g.empty_slot_pressed(7, &mut r));
        assert_eq!(r.item(a).unwrap().simple.slot, 7);
        assert_eq!(r.undo_steps, ["Move Simple Mode Button"]);
        g.refresh(Some(&mut r), &mut config, (500, 400), &EstimateMeasure);
        assert_eq!(g.slot_entries[&7].item, a);

        g.cursor_slot = -1;
        g.navigate_cursor(1, 0, &mut r);
        assert_eq!(g.cursor_slot, 1, "first press lands on the first key");
        assert_eq!(r.selected, Some(b));
        g.navigate_cursor(0, -1, &mut r);
        assert_eq!(g.cursor_slot, 1, "the edge holds");
        g.navigate_cursor(0, 1, &mut r);
        assert_eq!(g.cursor_slot, 5);

        g.remove_from_grid(b, &mut r);
        assert!(!r.item(b).unwrap().simple.show);
        g.refresh(Some(&mut r), &mut config, (500, 400), &EstimateMeasure);
        assert_eq!(g.slot_entries.len(), 1);
        assert_eq!(g.slot_entries[&7].item, a, "a removal moves nothing else");
    }

    #[test]
    fn a_column_change_keeps_rows_and_columns() {
        let mut r = MockRundown::new("/a.xml");
        let a = r.add(None, key("A", 7)); // row 1, column 3 of 4
        let mut config = MemoryConfig::default();
        grid(&mut r, &mut config);
        set_grid_size(&mut config, 3, 3);
        let g = grid(&mut r, &mut config);
        assert_eq!(
            r.item(a).unwrap().simple.slot,
            5,
            "row 1, pulled inside to column 2"
        );
        assert_eq!(g.slot_entries[&5].item, a);
    }

    #[test]
    fn tallies_one_per_channel() {
        let mut g = SimpleMode::new();
        let mut config = MemoryConfig::default();
        g.item_fired(1, 1, &config);
        g.item_fired(2, 2, &config);
        assert!(g.is_lit(1, 1) && g.is_lit(2, 2));
        g.item_stopped(3, 1, false);
        assert!(g.is_lit(1, 1), "stopping another item leaves the lit one");
        g.item_stopped(9, 1, true);
        assert!(!g.is_lit(1, 1));
        config.set("ActiveIndicatorPerChannel", "false");
        g.item_fired(4, 3, &config);
        assert!(!g.is_lit(2, 2) && g.is_lit(4, 3));
    }
}
