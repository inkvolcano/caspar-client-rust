//! What Qt's `QTreeWidget` does with the mouse and the keyboard, for the
//! client's flat tables: the Inspector's template data, and Settings' Servers
//! and OSC outputs (work item 398).
//!
//! None of these tables edits in place: every item is made without
//! `Qt::ItemIsEditable`, so F2 and double clicks open no editor. What a table
//! does with a double click, Enter or Delete is the widget's own code on top
//! (the edit dialogs, `InspectorTemplateWidget::eventFilter`); this module is
//! the `QTreeView` / `QHeaderView` underneath, as Qt 6.4 behaves with the
//! settings the client gives them:
//!
//! * single selection of whole rows, a current cell (row and column), and
//!   focus taking the first row without selecting it;
//! * Up, Down, Home, End, Page Up and Page Down (one page is what fits in the
//!   viewport), Left and Right scrolling sideways by a quarter of the
//!   viewport, Space, Ctrl+A, Ctrl+C copying the current cell's text;
//! * typing to jump to the next row whose text in the current column starts
//!   with what was typed, within `QApplication::keyboardInputInterval`;
//! * a header whose sections are resized by dragging their right edge (never
//!   below the minimum section size), moved by dragging (except the first),
//!   not clickable, with the last section stretched to the viewport;
//! * scrolling one row at a time vertically and by pixels sideways, the
//!   current cell kept in view.
//!
//! Keys the view does not use are passed on ([`Reply::taken`] false), as Qt
//! ignores them so they reach the widget above: Esc closes Settings that way.
//!
//! Recorded from the real widgets by `oracle/tables`; the golden file
//! `tests/golden/tables.golden` is replayed by `tests/qt_table.rs` here and by
//! the table tests of caspar-panel-inspector and caspar-panel-settings.
//! The egui drawing is in this module (feature `egui`).

/// `QApplication::keyboardInputInterval()` (Qt's default, 400 ms).
pub const KEYBOARD_INPUT_INTERVAL_MS: u64 = 400;
/// `QApplication::startDragDistance()` (10 px).
pub const START_DRAG_DISTANCE: i32 = 10;
/// `QHeaderView::minimumSectionSize()` with the client's font (36 px, as
/// `oracle/tables` recorded it).
pub const MINIMUM_SECTION_SIZE: i32 = 36;
/// How far either side of a section's right edge a press resizes it
/// (`QStyle::PM_HeaderGripMargin` in Fusion).
pub const GRIP_MARGIN: i32 = 4;

/// A `QHeaderView` over logical columns.
#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    /// Section sizes by logical index (a hidden section keeps its size).
    pub sizes: Vec<i32>,
    /// Hidden sections by logical index (`setColumnHidden`).
    pub hidden: Vec<bool>,
    /// Logical index at each visual position.
    pub visual: Vec<usize>,
    /// `minimumSectionSize()`.
    pub min_section: i32,
    /// `stretchLastSection()` (QTreeView's default: on).
    pub stretch_last: bool,
    /// Sections the user cannot resize (`QHeaderView::Fixed`).
    pub fixed: Vec<bool>,
    /// `sectionsMovable()` (QTreeView's default: on).
    pub movable: bool,
    /// `sectionsClickable()`: off unless sorting is on, so a click does nothing.
    pub clickable: bool,
    /// The width the sections are laid out in (the view's viewport).
    pub viewport: i32,
    /// The last section's own size, below which stretching never takes it
    /// (`QHeaderViewPrivate::lastSectionSize`).
    pub last_own: i32,
}

impl Header {
    /// A header with these sizes, all shown, in logical order.
    /// Sizes below the minimum are raised to it, as `resizeSection` does.
    pub fn new(sizes: &[i32], min_section: i32) -> Self {
        let sizes: Vec<i32> = sizes.iter().map(|&s| s.max(min_section)).collect();
        let last_own = sizes.last().copied().unwrap_or(0);
        let n = sizes.len();
        Self {
            sizes,
            hidden: vec![false; n],
            visual: (0..n).collect(),
            min_section,
            stretch_last: true,
            fixed: vec![false; n],
            movable: true,
            clickable: false,
            viewport: 0,
            last_own,
        }
    }

    /// Hides or shows a section (`setSectionHidden`); the last shown section
    /// may change.
    pub fn set_hidden(&mut self, logical: usize, hidden: bool) {
        let before = self.last_shown();
        self.hidden[logical] = hidden;
        self.last_changed(before);
    }

    fn last_changed(&mut self, before: Option<usize>) {
        let after = self.last_shown();
        if before != after {
            // restoreSizeOnPrevLastSection + setNewLastSection.
            if let Some(old) = before {
                self.sizes[old] = self.last_own.max(self.min_section);
            }
            if let Some(new) = after {
                self.last_own = self.sizes[new];
            }
        }
        self.relayout();
    }

    /// `resizeSection` from code: the last section's own size too.
    pub fn resize_section(&mut self, logical: usize, size: i32) {
        let size = size.max(self.min_section);
        if Some(logical) == self.last_shown() {
            self.last_own = size;
        }
        self.sizes[logical] = size;
        self.relayout();
    }

    /// Number of sections.
    pub fn count(&self) -> usize {
        self.sizes.len()
    }

    /// The logical index shown at `visual`.
    pub fn logical(&self, visual: usize) -> usize {
        self.visual[visual]
    }

    /// The visual position of `logical`.
    pub fn visual_index(&self, logical: usize) -> usize {
        self.visual
            .iter()
            .position(|&l| l == logical)
            .unwrap_or(logical)
    }

    /// The size a section takes on screen (0 when hidden).
    pub fn shown_size(&self, logical: usize) -> i32 {
        if self.hidden[logical] {
            0
        } else {
            self.sizes[logical]
        }
    }

    /// The left edge of a section, from the start of the first.
    pub fn position(&self, logical: usize) -> i32 {
        let v = self.visual_index(logical);
        self.visual[..v].iter().map(|&l| self.shown_size(l)).sum()
    }

    /// All sections together.
    pub fn length(&self) -> i32 {
        (0..self.count()).map(|l| self.shown_size(l)).sum()
    }

    /// The last shown section, which stretches.
    pub fn last_shown(&self) -> Option<usize> {
        self.visual.iter().rev().copied().find(|&l| !self.hidden[l])
    }

    /// The first shown section in visual order (where focus puts the current
    /// cell).
    pub fn first_shown(&self) -> Option<usize> {
        self.visual.iter().copied().find(|&l| !self.hidden[l])
    }

    /// The visual position under `x` (from the start of the first section).
    pub fn visual_at(&self, x: i32) -> Option<usize> {
        if x < 0 {
            return None;
        }
        let mut left = 0;
        for (v, &l) in self.visual.iter().enumerate() {
            let size = self.shown_size(l);
            if size > 0 && x < left + size {
                return Some(v);
            }
            left += size;
        }
        None
    }

    /// Lays the last section out again for a viewport `width` wide: it takes
    /// what the others leave, but never less than the minimum section size or
    /// its own size; when they leave nothing it keeps the size it had
    /// (`QHeaderViewPrivate::resizeSections`).
    pub fn set_viewport(&mut self, width: i32) {
        self.viewport = width;
        self.relayout();
    }

    fn relayout(&mut self) {
        if !self.stretch_last {
            return;
        }
        let Some(last) = self.last_shown() else {
            return;
        };
        let others: i32 = (0..self.count())
            .filter(|&l| l != last)
            .map(|l| self.shown_size(l))
            .sum();
        let remaining = self.viewport - others;
        if remaining > 0 {
            self.sizes[last] = remaining.max(self.min_section).max(self.last_own);
        }
    }

    /// The section whose resize handle is under `x`, if any: within
    /// [`GRIP_MARGIN`] of a section's right edge, the stretched last section
    /// and fixed ones excepted (`QHeaderViewPrivate::sectionHandleAt`).
    pub fn handle_at(&self, x: i32) -> Option<usize> {
        let mut right = 0;
        for &l in &self.visual {
            let size = self.shown_size(l);
            if size == 0 {
                continue;
            }
            right += size;
            if (x - right).abs() <= GRIP_MARGIN {
                let stretched = self.stretch_last && Some(l) == self.last_shown();
                return (!stretched && !self.fixed[l]).then_some(l);
            }
        }
        None
    }

    /// The user dragging section `logical`'s right edge by `dx`.
    pub fn resize_by(&mut self, logical: usize, start_size: i32, dx: i32) -> bool {
        let new = (start_size + dx).max(self.min_section);
        if new == self.sizes[logical] {
            return false;
        }
        self.resize_section(logical, new);
        true
    }

    /// Whether a press on `logical` can start moving it: the first section
    /// stays first (QTreeView keeps its tree column there).
    pub fn can_move(&self, logical: usize) -> bool {
        self.movable && !(self.visual_index(logical) == 0 && self.logical(0) == 0)
    }

    /// Where a section being moved would go with the mouse at `x`
    /// (`QHeaderView::mouseMoveEvent`, MoveSection), or `None` to leave the
    /// target as it was.
    pub fn move_target(&self, section: usize, x: i32) -> Option<usize> {
        let visual = self.visual_at(x)?;
        if visual == 0 && self.logical(0) == 0 {
            return None;
        }
        let half = self.shown_size(self.logical(visual)) / 2;
        let threshold = self.position(self.logical(visual)) + half;
        let moving = self.visual_index(section);
        Some(if visual < moving {
            if x < threshold {
                self.logical(visual)
            } else {
                self.logical(visual + 1)
            }
        } else if visual > moving {
            if x > threshold {
                self.logical(visual)
            } else {
                self.logical(visual - 1)
            }
        } else {
            section
        })
    }

    /// Moves `section` to where `target` is shown (`moveSection`).
    pub fn move_section(&mut self, section: usize, target: usize) -> bool {
        if section == target {
            return false;
        }
        let before = self.last_shown();
        let from = self.visual_index(section);
        let to = self.visual_index(target);
        let l = self.visual.remove(from);
        self.visual.insert(to, l);
        self.last_changed(before);
        true
    }
}

/// A key, as the view tells them apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Home.
    Home,
    /// End.
    End,
    /// Page Up.
    PageUp,
    /// Page Down.
    PageDown,
    /// Space.
    Space,
    /// Return or Enter.
    Enter,
    /// Tab.
    Tab,
    /// Shift+Tab.
    Backtab,
    /// Ctrl+A.
    SelectAll,
    /// Ctrl+C (`QKeySequence::Copy`).
    Copy,
    /// A printable character typed without Ctrl or Alt.
    Text(char),
    /// Any other key (F2, Esc, Delete, Backspace, Insert, Ctrl+V, Ctrl+X ...).
    Other,
}

/// Modifiers held with a key or a click.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    /// Ctrl (Cmd on macOS).
    pub ctrl: bool,
    /// Shift.
    pub shift: bool,
}

/// A mouse button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// Left button.
    Left,
    /// Right button.
    Right,
}

/// What one input did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
    /// The view used the key; false: Qt ignores it and it goes on to the
    /// widget above (a dialog's Esc, a window shortcut).
    pub taken: bool,
    /// `activated(index)`: Enter on the current cell, or a double click.
    pub activated: Option<(usize, usize)>,
    /// `doubleClicked(index)`.
    pub double_clicked: Option<(usize, usize)>,
    /// The current cell moved (`currentItemChanged`).
    pub current_changed: bool,
    /// Text for the clipboard (Ctrl+C on a cell).
    pub copy: Option<String>,
    /// The keyboard focus should move on: `Some(true)` to the next widget,
    /// `Some(false)` to the previous one.
    pub focus_next: Option<bool>,
}

/// The view's state: rows, the current cell, the selection, scrolling and the
/// header. Rows are drawn by the caller; the view needs only their texts for
/// typing and copying, through the `text(row, column)` callbacks.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemView {
    /// Number of rows.
    pub rows: usize,
    /// The current cell (`currentIndex()`), row and logical column.
    pub current: Option<(usize, usize)>,
    /// The selected row (single selection).
    pub selected: Option<usize>,
    /// The first row shown (`ScrollPerItem`).
    pub top: usize,
    /// Pixels scrolled sideways (`ScrollPerPixel`).
    pub left: i32,
    /// Height of a row.
    pub row_height: i32,
    /// Height of the viewport (below the header).
    pub viewport_height: i32,
    /// The header.
    pub header: Header,
    /// Columns whose empty cells were never set (an icon-only column, a
    /// number left out when 0): an invalid QVariant, which Ctrl+C does not
    /// copy. Other empty cells hold an empty QString and copy as "".
    pub unset_when_empty: Vec<usize>,
    search: String,
    last_search_ms: Option<u64>,
    /// The column the current cell was last in, kept while no row is current
    /// so a row made current again (a delete) keeps it.
    last_column: Option<usize>,
}

impl ItemView {
    /// A view of `rows` rows under `header`.
    pub fn new(header: Header, rows: usize, row_height: i32) -> Self {
        Self {
            rows,
            current: None,
            selected: None,
            top: 0,
            left: 0,
            row_height: row_height.max(1),
            viewport_height: 0,
            header,
            unset_when_empty: Vec::new(),
            search: String::new(),
            last_search_ms: None,
            last_column: None,
        }
    }

    /// Rows that fit the viewport whole (the vertical scroll bar's page step).
    pub fn page_rows(&self) -> usize {
        (self.viewport_height / self.row_height).max(1) as usize
    }

    fn max_top(&self) -> usize {
        self.rows.saturating_sub(self.page_rows())
    }

    fn max_left(&self) -> i32 {
        (self.header.length() - self.header.viewport).max(0)
    }

    /// Sets the viewport size: the last section stretches, scrolling stays in
    /// range.
    pub fn set_viewport(&mut self, width: i32, height: i32) {
        if width != self.header.viewport {
            self.header.set_viewport(width);
        }
        self.viewport_height = height;
        self.top = self.top.min(self.max_top());
        self.left = self.left.clamp(0, self.max_left());
    }

    /// The row count changed (rows added or removed by the widget): the
    /// current cell and the selection are dropped when past the end.
    pub fn set_rows(&mut self, rows: usize) {
        self.rows = rows;
        if self.current.is_some_and(|(r, _)| r >= rows) {
            self.last_column = self.current.map(|(_, c)| c);
            self.current = None;
        }
        if self.selected.is_some_and(|r| r >= rows) {
            self.selected = None;
        }
        self.top = self.top.min(self.max_top());
    }

    /// Makes `row` current and selected, as `setCurrentItem` does, keeping
    /// the current column.
    pub fn set_current_row(&mut self, row: Option<usize>) -> bool {
        let column = self
            .current
            .map(|(_, c)| c)
            .or(self.last_column)
            .or_else(|| self.header.first_shown())
            .unwrap_or(0);
        let new = row.filter(|&r| r < self.rows).map(|r| (r, column));
        self.selected = new.map(|(r, _)| r);
        self.set_current(new)
    }

    fn set_current(&mut self, cell: Option<(usize, usize)>) -> bool {
        if cell == self.current {
            return false;
        }
        self.current = cell;
        if let Some((_, c)) = cell {
            self.last_column = Some(c);
        }
        if let Some((row, column)) = cell {
            self.scroll_to(row, column);
        }
        true
    }

    /// `QTreeView::scrollTo(index, EnsureVisible)`.
    pub fn scroll_to(&mut self, row: usize, column: usize) {
        let page = self.page_rows();
        if row < self.top {
            self.top = row;
        } else if row >= self.top + page {
            self.top = (row + 1).saturating_sub(page);
        }
        self.top = self.top.min(self.max_top());
        let x = self.header.position(column);
        let width = self.header.shown_size(column);
        let viewport = self.header.viewport;
        if x - self.left < 0 || width > viewport {
            self.left = x;
        } else if x - self.left + width > viewport {
            self.left = x - viewport + width;
        }
        self.left = self.left.clamp(0, self.max_left());
    }

    /// The row at `y` pixels below the top of the viewport.
    pub fn row_at(&self, y: i32) -> Option<usize> {
        if y < 0 {
            return None;
        }
        let row = self.top + (y / self.row_height) as usize;
        (row < self.rows).then_some(row)
    }

    /// The logical column at `x` pixels from the viewport's left edge.
    pub fn column_at(&self, x: i32) -> Option<usize> {
        self.header
            .visual_at(x + self.left)
            .map(|v| self.header.logical(v))
    }

    /// The view took the keyboard focus by Tab or Shift+Tab (not by a
    /// click): with no current cell, the first row's first shown column
    /// becomes current, unselected (`QAbstractItemView::focusInEvent`).
    pub fn focus_in(&mut self) -> bool {
        if self.current.is_some() || self.rows == 0 {
            return false;
        }
        let Some(column) = self.header.first_shown() else {
            return false;
        };
        self.current = Some((0, column));
        true
    }

    /// A press on a cell (`Some`) or on the empty area below the rows.
    pub fn click(&mut self, cell: Option<(usize, usize)>, button: Button, mods: Mods) -> Reply {
        let mut reply = Reply {
            taken: true,
            ..Reply::default()
        };
        let Some((row, column)) = cell.filter(|&(r, _)| r < self.rows) else {
            // The empty area: the selection goes, the current cell stays.
            self.selected = None;
            return reply;
        };
        if button == Button::Left && mods.ctrl && self.selected == Some(row) {
            self.selected = None;
        } else {
            self.selected = Some(row);
        }
        reply.current_changed = self.set_current(Some((row, column)));
        reply
    }

    /// A double click on a cell (after its first click).
    pub fn double_click(&mut self, cell: (usize, usize)) -> Reply {
        Reply {
            taken: true,
            activated: Some(cell),
            double_clicked: Some(cell),
            ..Reply::default()
        }
    }

    /// A key, `text(row, column)` giving cell texts, `now_ms` a clock for
    /// typing.
    pub fn key(
        &mut self,
        key: Key,
        mods: Mods,
        now_ms: u64,
        text: &dyn Fn(usize, usize) -> String,
    ) -> Reply {
        let mut reply = Reply::default();
        let moved = match key {
            Key::Up | Key::Down | Key::Home | Key::End | Key::PageUp | Key::PageDown => {
                self.move_cursor(key)
            }
            _ => None,
        };
        if let Some(cell) = moved {
            if Some(cell) != self.current {
                self.selected = Some(cell.0);
                reply.current_changed = self.set_current(Some(cell));
                reply.taken = true;
                return reply;
            }
        }
        match key {
            Key::Left | Key::Right => {
                let step = self.header.viewport / 4;
                let was = self.left;
                let to = if key == Key::Right {
                    was + step
                } else {
                    was - step
                };
                self.left = to.clamp(0, self.max_left());
                reply.taken = self.left != was;
            }
            Key::Space => {
                if let Some((row, _)) = self.current {
                    if !(mods.ctrl && self.selected == Some(row)) {
                        self.selected = Some(row);
                    } else {
                        self.selected = None;
                    }
                }
                reply.taken = true;
            }
            Key::SelectAll => reply.taken = true,
            Key::Copy => {
                // Copied, and still ignored, so the key goes on up as well.
                // A cell with no text set (`unset_when_empty`) is an invalid
                // QVariant: the clipboard stays as is.
                if let Some((row, column)) = self.current {
                    let cell = text(row, column);
                    if !cell.is_empty() || !self.unset_when_empty.contains(&column) {
                        reply.copy = Some(cell);
                    }
                }
            }
            Key::Enter => {
                reply.activated = self.current;
            }
            Key::Tab => {
                reply.focus_next = Some(true);
                reply.taken = true;
            }
            Key::Backtab => {
                reply.focus_next = Some(false);
                reply.taken = true;
            }
            Key::Text(c) => {
                reply.current_changed = self.keyboard_search(c, now_ms, text);
                reply.taken = true;
            }
            _ => {}
        }
        reply
    }

    /// `QTreeView::moveCursor` for the vertical moves.
    fn move_cursor(&self, key: Key) -> Option<(usize, usize)> {
        if self.rows == 0 {
            return None;
        }
        let Some((row, column)) = self.current else {
            return self.header.first_shown().map(|c| (0, c));
        };
        let last = self.rows - 1;
        let new = match key {
            Key::Up => row.saturating_sub(1),
            Key::Down => (row + 1).min(last),
            Key::Home => 0,
            Key::End => last,
            Key::PageDown => {
                // item(coordinateForItem(i) + viewport height), or the last.
                let y = (row as i64 - self.top as i64) * self.row_height as i64
                    + self.viewport_height as i64
                    + self.top as i64 * self.row_height as i64;
                let item = y / self.row_height as i64;
                if item < 0 || item as usize > last {
                    last
                } else {
                    item as usize
                }
            }
            Key::PageUp => {
                let y = (row as i64 - self.top as i64) * self.row_height as i64
                    - self.viewport_height as i64
                    + self.top as i64 * self.row_height as i64;
                if y < 0 {
                    0
                } else {
                    ((y / self.row_height as i64) as usize).min(last)
                }
            }
            _ => row,
        };
        Some((new, column))
    }

    /// `QAbstractItemView::keyboardSearch` with one typed character.
    fn keyboard_search(
        &mut self,
        c: char,
        now_ms: u64,
        text: &dyn Fn(usize, usize) -> String,
    ) -> bool {
        if self.rows == 0 {
            return false;
        }
        let (start_row, column) = self.current.unwrap_or((0, 0));
        let fresh = self
            .last_search_ms
            .is_none_or(|t| now_ms.saturating_sub(t) > KEYBOARD_INPUT_INTERVAL_MS);
        self.last_search_ms = Some(now_ms);
        let mut skip_row = false;
        if fresh {
            self.search = c.to_string();
            skip_row = self.current.is_some();
        } else {
            self.search.push(c);
        }
        let chars: Vec<char> = self.search.chars().collect();
        if chars.len() > 1 {
            let last = *chars.last().unwrap_or(&c);
            if chars.iter().all(|&x| x == last) {
                skip_row = true;
            }
        }
        // Same key over and over ('aaa') looks for the next row with that
        // one letter.
        let needle: String = if chars.len() > 1 && chars.iter().all(|&x| x == chars[0]) {
            chars[0].to_string()
        } else {
            self.search.clone()
        };
        let mut row = start_row;
        if skip_row {
            row = if start_row + 1 < self.rows {
                start_row + 1
            } else {
                0
            };
        }
        for i in 0..self.rows {
            let r = (row + i) % self.rows;
            if qtcompat::string::starts_with_case_insensitive(&text(r, column), &needle) {
                self.selected = Some(r);
                return self.set_current(Some((r, column)));
            }
        }
        false
    }
}

/// Reading `tests/golden/tables.golden` (written by `oracle/tables`), for the
/// tests that replay it here and in the panel crates.
pub mod golden {
    /// One case: a table, its rows and the recorded steps.
    #[derive(Clone, Debug, Default)]
    pub struct Case {
        /// The case's name.
        pub name: String,
        /// `servers`, `osc` or `template`.
        pub table: String,
        /// The row texts the oracle printed (names, or `key=value`).
        pub rows: Vec<String>,
        /// Viewport width and height.
        pub viewport: (i32, i32),
        /// Row height (0 for an empty table).
        pub row_height: i32,
        /// Section sizes (`None`: hidden).
        pub widths: Vec<Option<i32>>,
        /// `minimumSectionSize()`.
        pub min_section: i32,
        /// The state before the first step.
        pub start: String,
        /// (step, state after it, what happened).
        pub steps: Vec<(String, String, Vec<String>)>,
    }

    fn field<'a>(line: &'a str, name: &str) -> &'a str {
        let at = line.find(&format!(" {name}=")).map(|i| i + name.len() + 2);
        at.map(|i| line[i..].split(' ').next().unwrap_or(""))
            .unwrap_or("")
    }

    fn list(text: &str) -> Vec<String> {
        let inner = text.trim_start_matches('[').trim_end_matches(']');
        if inner.is_empty() {
            Vec::new()
        } else {
            inner.split(',').map(str::to_string).collect()
        }
    }

    /// Parses the golden file.
    pub fn parse(text: &str) -> Vec<Case> {
        let mut cases: Vec<Case> = Vec::new();
        for line in text.lines() {
            if let Some(name) = line.strip_prefix("== ") {
                cases.push(Case {
                    name: name.to_string(),
                    ..Case::default()
                });
                continue;
            }
            let Some(case) = cases.last_mut() else {
                continue;
            };
            if let Some(rest) = line.strip_prefix("table ") {
                case.table = rest.split(' ').next().unwrap_or("").to_string();
                let rows_at = line.find(" rows=").map(|i| i + 6).unwrap_or(0);
                let rows_end = line[rows_at..]
                    .find("] ")
                    .map(|i| rows_at + i + 1)
                    .unwrap_or(line.len());
                case.rows = list(&line[rows_at..rows_end]);
                let (w, h) = field(line, "viewport")
                    .split_once('x')
                    .unwrap_or(("0", "0"));
                case.viewport = (w.parse().unwrap_or(0), h.parse().unwrap_or(0));
                case.row_height = field(line, "rowh").parse().unwrap_or(0);
                case.widths = list(field(line, "widths"))
                    .iter()
                    .map(|w| w.parse().ok())
                    .collect();
                case.min_section = field(line, "minsection").parse().unwrap_or(0);
            } else if let Some(rest) = line.strip_prefix("start ") {
                case.start = rest.to_string();
            } else if let Some((step, after)) = line.split_once(" -> ") {
                let mut parts = after.split(" | ");
                let state = parts.next().unwrap_or("").to_string();
                case.steps
                    .push((step.to_string(), state, parts.map(str::to_string).collect()));
            }
        }
        cases
    }

    /// `cur=r,c sel=[..] top=t left=l` of a view, as the oracle prints it
    /// (without the focus).
    pub fn state(view: &super::ItemView) -> String {
        let (r, c) = view
            .current
            .map(|(r, c)| (r as i64, c as i64))
            .unwrap_or((-1, -1));
        let sel = view.selected.map(|s| s.to_string()).unwrap_or_default();
        format!(
            "cur={r},{c} sel=[{sel}] top={} left={}",
            view.top, view.left
        )
    }

    /// The recorded state without its `focus=` part.
    pub fn without_focus(state: &str) -> &str {
        state.split(" focus=").next().unwrap_or(state)
    }

    /// The recorded focus (`table`, `elsewhere`).
    pub fn focus(state: &str) -> &str {
        state.split(" focus=").nth(1).unwrap_or("")
    }

    /// `[a,b,-,c]` widths of a header, as the oracle prints them.
    pub fn widths(header: &super::Header) -> String {
        let w: Vec<String> = (0..header.count())
            .map(|l| {
                if header.hidden[l] {
                    "-".to_string()
                } else {
                    header.sizes[l].to_string()
                }
            })
            .collect();
        format!("[{}]", w.join(","))
    }

    /// `[0,1,..]` visual order, as the oracle prints it.
    pub fn order(header: &super::Header) -> String {
        let o: Vec<String> = header.visual.iter().map(|l| l.to_string()).collect();
        format!("[{}]", o.join(","))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(rows: usize) -> ItemView {
        let mut h = Header::new(&[100, 44, 36], 36);
        h.resize_section(2, 20);
        h.set_viewport(400);
        let mut v = ItemView::new(h, rows, 18);
        v.set_viewport(400, 90);
        v
    }

    #[test]
    fn the_last_section_takes_what_is_left() {
        let v = view(1);
        assert_eq!(v.header.sizes, vec![100, 44, 256]);
    }

    #[test]
    fn moving_past_the_end_passes_the_key_on() {
        let mut v = view(2);
        let text = |_: usize, _: usize| String::new();
        v.click(Some((1, 0)), Button::Left, Mods::default());
        assert!(!v.key(Key::Down, Mods::default(), 0, &text).taken);
        assert!(v.key(Key::Up, Mods::default(), 0, &text).taken);
    }

    #[test]
    fn an_unset_cell_leaves_the_clipboard_and_an_empty_one_copies_empty_text() {
        let mut v = view(1);
        let text = |_: usize, c: usize| {
            if c == 0 {
                "Main".to_owned()
            } else {
                String::new()
            }
        };
        v.unset_when_empty = vec![1];
        v.click(Some((0, 1)), Button::Left, Mods::default());
        assert_eq!(v.key(Key::Copy, Mods::default(), 0, &text).copy, None);
        v.click(Some((0, 2)), Button::Left, Mods::default());
        assert_eq!(
            v.key(Key::Copy, Mods::default(), 0, &text).copy.as_deref(),
            Some("")
        );
        v.click(Some((0, 0)), Button::Left, Mods::default());
        assert_eq!(
            v.key(Key::Copy, Mods::default(), 0, &text).copy.as_deref(),
            Some("Main")
        );
    }
}
