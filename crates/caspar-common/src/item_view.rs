//! The keyboard and mouse selection rules of Qt's item views, for every
//! list and tree of the client (work item 395).
//!
//! The C++ client's lists are plain `QTreeWidget`s and `QListWidget`s: the
//! Library trees, the Settings server and OSC output tables, the Settings
//! section list, its search results and the relay packs, the Open Rundown
//! dialog, Find and Replace's results and the Readiness and Versions lists.
//! None of them overrides the keys this module covers (the Library's Preset
//! tree only takes Delete, the Open Rundown dialog only Return), so every
//! key goes through Qt 6.4's `QTreeView::keyPressEvent` /
//! `QAbstractItemView::keyPressEvent`:
//!
//! - **Up/Down, Home/End** (`moveCursor`): the next, previous, first or last
//!   enabled row shown. Page Up/Down are [`crate::page_keys`]; their target
//!   comes in as [`Key::Page`].
//! - **Left/Right** in a tree: Left collapses an expanded row, otherwise it
//!   goes to the parent; Right expands a collapsed row with children,
//!   otherwise it goes to the first child (the Fusion and Windows styles'
//!   `SH_ItemView_ArrowKeysNavigateIntoChildren`; macOS only collapses and
//!   expands). In a list (top-to-bottom `QListView`) they do nothing.
//! - **`+` `-` `*`** in a tree expand, collapse or expand everything under the
//!   current row, and then, like any other printable key, type ahead.
//! - **Selection** (`selectionCommand`): in an extended-selection view
//!   (the Library's media trees) Shift extends from the anchor and Ctrl moves
//!   the current row without touching the selection; in a single-selection
//!   view the current row is the selection, and Ctrl on a selected row
//!   clears it. **Space** selects the current row (Ctrl+Space toggles it), or
//!   ticks a checkable row, and then types a space ahead. **Ctrl+A** selects
//!   every row shown in an extended-selection view.
//! - **Enter/Return** emit `activated` and are then ignored, so the dialog's
//!   default button gets them too.
//! - **Type-ahead** (`keyboardSearch`): letters typed within
//!   [`KEYBOARD_INPUT_INTERVAL`] of each other are one search; the next row
//!   (from the current one, wrapping) whose text starts with them, case
//!   folded, becomes current. A repeated letter (`aaa`) steps through the
//!   rows starting with it. In a tree each group of siblings is searched from
//!   its first row and the nearest hit below the current row wins.
//!
//! The selection is kept the way `QItemSelectionModel` keeps it: committed
//! rows plus the "current selection" a Shift range replaces, merged by the
//! last command. `oracle/item_view_keys/` replays random key and click
//! sequences on real Qt views and `tests/item_view.rs` replays them here.

use std::collections::HashSet;
use std::hash::Hash;

/// `QApplication::keyboardInputInterval()`: 400 ms on every platform the
/// client ships for (`QPlatformTheme::KeyboardInputInterval`).
pub const KEYBOARD_INPUT_INTERVAL: f64 = 0.4;

/// Which Qt view the list stands in for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A `QTreeView` / `QTreeWidget` (also flat ones, `rootIsDecorated`
    /// false).
    Tree,
    /// A `QListView` / `QListWidget` in list mode.
    List,
}

/// `QAbstractItemView::SelectionMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// `SingleSelection`, the default.
    Single,
    /// `ExtendedSelection`.
    Extended,
    /// `NoSelection`.
    None,
}

/// How a view is set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    /// Tree or list.
    pub kind: Kind,
    /// Selection mode.
    pub mode: Mode,
    /// `itemsExpandable` (default true).
    pub items_expandable: bool,
    /// `SH_ItemView_ArrowKeysNavigateIntoChildren`: true in the Fusion and
    /// Windows styles, false in the macOS style.
    pub arrows_into_children: bool,
    /// `SH_ItemView_MovementWithoutUpdatingSelection`: true except on macOS.
    pub movement_without_selection: bool,
    /// Return activates the current row: true except on macOS, where Return
    /// only opens an editor and Cmd+O activates.
    pub enter_activates: bool,
    /// `dragEnabled`: a Ctrl-press on a selected row waits for the release.
    pub drag_enabled: bool,
}

impl Config {
    /// A view as Qt sets it up on this platform.
    pub const fn new(kind: Kind, mode: Mode) -> Config {
        let mac = cfg!(target_os = "macos");
        Config {
            kind,
            mode,
            items_expandable: true,
            arrows_into_children: !mac,
            movement_without_selection: !mac,
            enter_activates: !mac,
            drag_enabled: false,
        }
    }

    /// A `QTreeWidget` with `mode`.
    pub const fn tree(mode: Mode) -> Config {
        Config::new(Kind::Tree, mode)
    }

    /// A `QListWidget` with `mode`.
    pub const fn list(mode: Mode) -> Config {
        Config::new(Kind::List, mode)
    }

    /// The same, with `dragEnabled` set.
    pub const fn with_drag(mut self) -> Config {
        self.drag_enabled = true;
        self
    }
}

/// The rows of a view, all of them (children of collapsed rows too), in tree
/// order. A list is a tree whose rows all have depth 0.
pub trait Model {
    /// What identifies a row across frames.
    type Key: Clone + Eq + Hash;
    /// How many rows.
    fn len(&self) -> usize;
    /// Whether there are none.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Row `i`'s key.
    fn key(&self, i: usize) -> Self::Key;
    /// Where the row with `key` is, if it still exists.
    fn find(&self, key: &Self::Key) -> Option<usize>;
    /// Row `i`'s depth: 0 for top-level rows, its parent's plus one.
    fn depth(&self, _i: usize) -> usize {
        0
    }
    /// Row `i`'s display text in the column type-ahead searches (the
    /// current row's column; the first for every list here).
    fn text(&self, i: usize) -> &str;
    /// `Qt::ItemIsEnabled`.
    fn enabled(&self, _i: usize) -> bool {
        true
    }
    /// `Qt::CheckStateRole` for a checkable row (`ItemIsUserCheckable`):
    /// whether it is ticked. `None` for rows Space does not tick.
    fn checked(&self, _i: usize) -> Option<bool> {
        None
    }
    /// Whether row `i` is expanded.
    fn expanded(&self, _i: usize) -> bool {
        false
    }
    /// Expands or collapses row `i`.
    fn set_expanded(&mut self, _i: usize, _expanded: bool) {}
}

/// A key pressed on a focused view.
#[derive(Debug, Clone, PartialEq, Eq)]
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
    /// Page Up or Page Down, with the visible row index
    /// [`crate::page_keys::target`] chose.
    Page(usize),
    /// Space.
    Space,
    /// Return or Enter.
    Enter,
    /// `QKeySequence::SelectAll` (Ctrl+A, Cmd+A on macOS).
    SelectAll,
    /// A key that types `text` (letters, digits, `+`, `-`, `*`, ...).
    Text(String),
}

/// The modifiers held with a key or click.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {
    /// Shift.
    pub shift: bool,
    /// Ctrl (Cmd on macOS).
    pub ctrl: bool,
    /// Alt or Meta: printable keys with these do not type ahead.
    pub alt: bool,
}

impl Mods {
    /// No modifiers.
    pub const NONE: Mods = Mods {
        shift: false,
        ctrl: false,
        alt: false,
    };
    /// Shift.
    pub const SHIFT: Mods = Mods {
        shift: true,
        ctrl: false,
        alt: false,
    };
    /// Ctrl.
    pub const CTRL: Mods = Mods {
        shift: false,
        ctrl: true,
        alt: false,
    };
}

/// What a key or click did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome<K> {
    /// Whether the view took the key (`event->accept()`). An ignored key
    /// goes on to the parent: the dialog's default button, the window's
    /// shortcuts.
    pub accepted: bool,
    /// `currentItemChanged`: the current row changed.
    pub current_changed: bool,
    /// `itemSelectionChanged`: the selected rows changed.
    pub selection_changed: bool,
    /// `activated` (`itemActivated`): Enter on this row.
    pub activated: Option<K>,
    /// Rows Space ticked or unticked (`itemChanged`), with their new state.
    pub checked: Option<(K, bool)>,
    /// Rows expanded (`true`) or collapsed.
    pub expanded: Vec<(K, bool)>,
}

impl<K> Default for Outcome<K> {
    fn default() -> Self {
        Outcome {
            accepted: false,
            current_changed: false,
            selection_changed: false,
            activated: None,
            checked: None,
            expanded: Vec::new(),
        }
    }
}

/// `QItemSelectionModel::SelectionFlag`s as the views use them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cmd {
    clear: bool,
    op: Op,
    current: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    None,
    Select,
    Deselect,
    Toggle,
}

impl Cmd {
    const NO_UPDATE: Cmd = Cmd {
        clear: false,
        op: Op::None,
        current: false,
    };
    const CLEAR_AND_SELECT: Cmd = Cmd {
        clear: true,
        op: Op::Select,
        current: false,
    };
    const SELECT: Cmd = Cmd {
        clear: false,
        op: Op::Select,
        current: false,
    };
    const DESELECT: Cmd = Cmd {
        clear: false,
        op: Op::Deselect,
        current: false,
    };
    const TOGGLE: Cmd = Cmd {
        clear: false,
        op: Op::Toggle,
        current: false,
    };
    const SELECT_CURRENT: Cmd = Cmd {
        clear: false,
        op: Op::Select,
        current: true,
    };

    fn is_no_update(self) -> bool {
        !self.clear && self.op == Op::None
    }
}

/// What kind of event a selection command is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    /// A navigation key (arrows, Home/End, Page Up/Down).
    Move,
    /// Space.
    Space,
    /// A mouse press, of the right button or not.
    Press { already_selected: bool, right: bool },
    /// A mouse release.
    Release {
        same_row_selected: bool,
        right: bool,
    },
    /// No event (`setCurrentIndex` from code or type-ahead), with the
    /// keyboard modifiers held then.
    None,
}

/// One view's state: the current row, the selection and the type-ahead
/// buffer. Rows are named by key, so the state survives a reload that keeps
/// them.
#[derive(Debug, Clone)]
pub struct ItemView<K: Clone + Eq + Hash> {
    current: Option<K>,
    /// `currentSelectionStartIndex`: where a Shift range starts.
    anchor: Option<K>,
    /// `QItemSelectionModelPrivate::ranges`, in the order they were added.
    committed: Vec<K>,
    /// `currentSelection` and `currentCommand`.
    pending: Vec<K>,
    pending_op: Op,
    /// The merged selection, for lookups.
    selected: HashSet<K>,
    /// The merged selection in order.
    order: Vec<K>,
    /// `keyboardInput` and when the last search key came.
    search: String,
    search_time: Option<f64>,
    /// The mouse press a release finishes.
    press: Option<Press<K>>,
    /// `currentIndexSet`: code (or type-ahead) has set a current row since
    /// the rows were last reset.
    index_set: bool,
}

#[derive(Debug, Clone)]
struct Press<K> {
    key: Option<K>,
    no_selection: bool,
}

impl<K: Clone + Eq + Hash> Default for ItemView<K> {
    fn default() -> Self {
        ItemView {
            current: None,
            anchor: None,
            committed: Vec::new(),
            pending: Vec::new(),
            pending_op: Op::None,
            selected: HashSet::new(),
            order: Vec::new(),
            search: String::new(),
            search_time: None,
            press: None,
            index_set: false,
        }
    }
}

/// The rows shown, as indexes into the model, and each shown row's parent
/// (an index into the model).
struct Layout {
    shown: Vec<usize>,
    parent: Vec<Option<usize>>,
}

fn layout<M: Model + ?Sized>(model: &M) -> Layout {
    let n = model.len();
    let mut parent = Vec::with_capacity(n);
    let mut stack: Vec<usize> = Vec::new();
    let mut shown = Vec::with_capacity(n);
    // The depth below which rows are hidden (a collapsed ancestor's).
    let mut hidden_below: Option<usize> = None;
    for i in 0..n {
        let depth = model.depth(i);
        while stack.len() > depth {
            stack.pop();
        }
        parent.push(stack.last().copied());
        if hidden_below.is_some_and(|d| depth <= d) {
            hidden_below = None;
        }
        if hidden_below.is_none() {
            shown.push(i);
            if !model.expanded(i) {
                hidden_below = Some(depth);
            }
        }
        stack.push(i);
    }
    Layout { shown, parent }
}

impl Layout {
    fn view_index(&self, i: usize) -> Option<usize> {
        self.shown.iter().position(|&s| s == i)
    }
}

fn has_children<M: Model + ?Sized>(model: &M, i: usize) -> bool {
    i + 1 < model.len() && model.depth(i + 1) > model.depth(i)
}

impl<K: Clone + Eq + Hash> ItemView<K> {
    /// A view with no current row and nothing selected.
    pub fn new() -> Self {
        Self::default()
    }

    /// The current row.
    pub fn current(&self) -> Option<&K> {
        self.current.as_ref()
    }

    /// Whether `key` is selected.
    pub fn is_selected(&self, key: &K) -> bool {
        self.selected.contains(key)
    }

    /// The selected rows, oldest first.
    pub fn selected(&self) -> &[K] {
        &self.order
    }

    /// `clearSelection()`: nothing selected; the current row stays.
    pub fn clear_selection(&mut self) {
        self.committed.clear();
        self.pending.clear();
        self.pending_op = Op::None;
        self.merge();
    }

    /// Forgets everything (`clear()` on the widget).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Drops rows that are gone from `model` (after a reload).
    pub fn retain<M: Model<Key = K> + ?Sized>(&mut self, model: &M) {
        let keep = |k: &K| model.find(k).is_some();
        if self.current.as_ref().is_some_and(|k| !keep(k)) {
            self.current = None;
        }
        if self.anchor.as_ref().is_some_and(|k| !keep(k)) {
            self.anchor = None;
        }
        self.committed.retain(keep);
        self.pending.retain(keep);
        self.merge();
    }

    fn merge(&mut self) {
        let mut order: Vec<K> = Vec::new();
        let mut set: HashSet<K> = HashSet::new();
        for k in &self.committed {
            if set.insert(k.clone()) {
                order.push(k.clone());
            }
        }
        match self.pending_op {
            Op::None => {}
            Op::Select => {
                for k in &self.pending {
                    if set.insert(k.clone()) {
                        order.push(k.clone());
                    }
                }
            }
            Op::Deselect => {
                for k in &self.pending {
                    set.remove(k);
                }
                order.retain(|k| set.contains(k));
            }
            Op::Toggle => {
                for k in &self.pending {
                    if !set.remove(k) {
                        set.insert(k.clone());
                        order.push(k.clone());
                    }
                }
                order.retain(|k| set.contains(k));
            }
        }
        self.selected = set;
        self.order = order;
    }

    /// `QItemSelectionModel::select(rows, command)`. Returns whether the
    /// selection changed.
    fn select(&mut self, rows: Vec<K>, cmd: Cmd) -> bool {
        if cmd.is_no_update() {
            return false;
        }
        let before = self.selected.clone();
        if cmd.clear {
            self.committed.clear();
            self.pending.clear();
            self.pending_op = Op::None;
        }
        if !cmd.current {
            // finalize(): the current selection is merged into the ranges.
            self.merge();
            self.committed = self.order.clone();
            self.pending.clear();
            self.pending_op = Op::None;
        }
        if cmd.op != Op::None {
            self.pending = rows;
            self.pending_op = cmd.op;
        }
        self.merge();
        self.selected != before
    }

    /// `selectionCommand(index, event)` for this view's selection mode.
    fn command(&self, cfg: &Config, key: Option<&K>, event: Event, mods: Mods) -> Cmd {
        let is_selected = key.is_some_and(|k| self.is_selected(k));
        match cfg.mode {
            Mode::None => Cmd::NO_UPDATE,
            Mode::Single => {
                match event {
                    Event::Press {
                        already_selected: true,
                        ..
                    } => {
                        return Cmd::NO_UPDATE;
                    }
                    Event::Move | Event::Space | Event::Release { .. }
                        if mods.ctrl && is_selected =>
                    {
                        return Cmd::DESELECT;
                    }
                    _ => {}
                }
                Cmd::CLEAR_AND_SELECT
            }
            Mode::Extended => {
                match event {
                    Event::Press {
                        already_selected,
                        right,
                    } => {
                        if (mods.shift || mods.ctrl) && right {
                            return Cmd::NO_UPDATE;
                        }
                        if !mods.shift && !mods.ctrl && already_selected {
                            return Cmd::NO_UPDATE;
                        }
                        if key.is_none() {
                            return if mods.shift || mods.ctrl || right {
                                Cmd::NO_UPDATE
                            } else {
                                Cmd {
                                    clear: true,
                                    op: Op::None,
                                    current: false,
                                }
                            };
                        }
                        if mods.ctrl && already_selected && cfg.drag_enabled {
                            return Cmd::NO_UPDATE;
                        }
                    }
                    Event::Release {
                        same_row_selected,
                        right,
                    } => {
                        if (same_row_selected || key.is_none())
                            && !mods.shift
                            && !mods.ctrl
                            && (!right || key.is_none())
                        {
                            return Cmd::CLEAR_AND_SELECT;
                        }
                        if !(key.is_some() && mods.ctrl && !right && cfg.drag_enabled) {
                            return Cmd::NO_UPDATE;
                        }
                    }
                    Event::Move => {
                        if mods.ctrl {
                            return Cmd::NO_UPDATE;
                        }
                    }
                    Event::Space => {
                        return if mods.ctrl { Cmd::TOGGLE } else { Cmd::SELECT };
                    }
                    Event::None => {}
                }
                if mods.shift {
                    Cmd::SELECT_CURRENT
                } else if mods.ctrl {
                    Cmd::TOGGLE
                } else {
                    Cmd::CLEAR_AND_SELECT
                }
            }
        }
    }

    /// The keys of the rows shown between `from` and `to`, both included
    /// (`QTreeView::setSelection` over the rectangle between them). `None`
    /// when the top or bottom row is disabled: Qt then selects nothing.
    fn range<M: Model<Key = K> + ?Sized>(
        model: &M,
        lay: &Layout,
        from: usize,
        to: usize,
    ) -> Option<Vec<K>> {
        let (a, b) = if from <= to { (from, to) } else { (to, from) };
        if !model.enabled(lay.shown[a]) || !model.enabled(lay.shown[b]) {
            return None;
        }
        // Disabled rows are never selected (`isSelectableAndEnabled`).
        Some(
            lay.shown[a..=b]
                .iter()
                .filter(|&&i| model.enabled(i))
                .map(|&i| model.key(i))
                .collect(),
        )
    }

    /// `setCurrentIndex(index)` from code, with `mods` held on the keyboard
    /// (`QGuiApplication::keyboardModifiers()`; type-ahead with Shift held
    /// extends the selection in an extended-selection view).
    fn set_current_from_code<M: Model<Key = K> + ?Sized>(
        &mut self,
        model: &M,
        cfg: &Config,
        i: usize,
        mods: Mods,
        out: &mut Outcome<K>,
    ) {
        if !model.enabled(i) {
            return;
        }
        let key = model.key(i);
        self.index_set = true;
        let cmd = self.command(cfg, Some(&key), Event::None, mods);
        if self.current.as_ref() != Some(&key) {
            self.current = Some(key.clone());
            out.current_changed = true;
        }
        if self.select(vec![key.clone()], cmd) {
            out.selection_changed = true;
        }
        if !cmd.current {
            self.anchor = Some(key);
        }
    }

    /// The view takes the keyboard focus (`focusInEvent`): with no current
    /// row, and none ever set from code, the first enabled row shown becomes
    /// current, unselected, unless a click gave the focus.
    pub fn focus_in<M: Model<Key = K> + ?Sized>(
        &mut self,
        model: &M,
        cfg: &Config,
        by_mouse: bool,
    ) -> Outcome<K> {
        let mut out = Outcome::default();
        if self.index_set
            || self
                .current
                .as_ref()
                .is_some_and(|c| model.find(c).is_some())
        {
            return out;
        }
        let lay = layout(model);
        let first = match cfg.kind {
            Kind::Tree => lay.shown.iter().copied().find(|&i| model.enabled(i)),
            Kind::List => (0..model.len()).find(|&i| lay.parent[i].is_none() && model.enabled(i)),
        };
        if let (Some(i), false) = (first, by_mouse) {
            self.current = Some(model.key(i));
            out.current_changed = true;
        }
        out
    }

    /// Makes the row `key` current from code (`setCurrentItem`): it becomes
    /// the selection.
    pub fn set_current<M: Model<Key = K> + ?Sized>(
        &mut self,
        model: &M,
        cfg: &Config,
        key: &K,
    ) -> Outcome<K> {
        let mut out = Outcome::default();
        if let Some(i) = model.find(key) {
            self.set_current_from_code(model, cfg, i, Mods::NONE, &mut out);
        }
        out
    }

    /// A left click on the row `key` (`None`: below the last row), press and
    /// release together, as `mousePressEvent` and `mouseReleaseEvent` select.
    pub fn click<M: Model<Key = K> + ?Sized>(
        &mut self,
        model: &M,
        cfg: &Config,
        key: Option<&K>,
        mods: Mods,
    ) -> Outcome<K> {
        let mut out = self.press(model, cfg, key, mods);
        let r = self.release(model, cfg, key, mods);
        out.current_changed |= r.current_changed;
        out.selection_changed |= r.selection_changed;
        out.accepted = true;
        out
    }

    /// A right click on the row `key`: the press selects an unselected row
    /// (with no modifiers) and makes the row current; the context menu
    /// follows.
    pub fn right_press<M: Model<Key = K> + ?Sized>(
        &mut self,
        model: &M,
        cfg: &Config,
        key: Option<&K>,
        mods: Mods,
    ) -> Outcome<K> {
        let mut out = self.press_button(model, cfg, key, mods, true);
        let r = self.release_button(model, cfg, key, mods, true);
        out.selection_changed |= r.selection_changed;
        out
    }

    /// A left mouse press on the row `key` (`None`: no row).
    pub fn press<M: Model<Key = K> + ?Sized>(
        &mut self,
        model: &M,
        cfg: &Config,
        key: Option<&K>,
        mods: Mods,
    ) -> Outcome<K> {
        self.press_button(model, cfg, key, mods, false)
    }

    fn press_button<M: Model<Key = K> + ?Sized>(
        &mut self,
        model: &M,
        cfg: &Config,
        key: Option<&K>,
        mods: Mods,
        right: bool,
    ) -> Outcome<K> {
        let mut out = Outcome {
            accepted: true,
            ..Outcome::default()
        };
        let index = key.and_then(|k| model.find(k));
        let key = index.map(|i| model.key(i));
        let already_selected = key.as_ref().is_some_and(|k| self.is_selected(k));
        let mut cmd = self.command(
            cfg,
            key.as_ref(),
            Event::Press {
                already_selected,
                right,
            },
            mods,
        );
        self.press = Some(Press {
            key: key.clone(),
            no_selection: cmd.is_no_update() || key.is_none(),
        });
        if !cmd.current {
            self.anchor = key.clone();
        } else if self.anchor.is_none() {
            self.anchor = self.current.clone();
        }
        let Some(i) = index.filter(|&i| model.enabled(i)) else {
            // Not on an enabled row: Qt "forces a finalize()" (an empty
            // Select), so a later Shift range keeps what is selected now.
            // Below the rows, the release then clears the selection.
            if self.select(Vec::new(), Cmd::SELECT) {
                out.selection_changed = true;
            }
            return out;
        };
        let key = model.key(i);
        if self.current.as_ref() != Some(&key) {
            self.current = Some(key.clone());
            out.current_changed = true;
        }
        if cmd.op == Op::Toggle {
            cmd.op = if self.is_selected(&key) {
                Op::Deselect
            } else {
                Op::Select
            };
        }
        let rows = if cmd.current {
            let lay = layout(model);
            let to = lay.view_index(i);
            let from = self
                .anchor
                .as_ref()
                .and_then(|a| model.find(a))
                .and_then(|a| lay.view_index(a));
            match (from, to) {
                (Some(f), Some(t)) => Self::range(model, &lay, f, t),
                (None, Some(t)) => Self::range(model, &lay, 0, t),
                _ => Some(vec![key]),
            }
        } else {
            Some(vec![key])
        };
        if let Some(rows) = rows {
            if self.select(rows, cmd) {
                out.selection_changed = true;
            }
        }
        out
    }

    /// The release of a left press on `key`.
    pub fn release<M: Model<Key = K> + ?Sized>(
        &mut self,
        model: &M,
        cfg: &Config,
        key: Option<&K>,
        mods: Mods,
    ) -> Outcome<K> {
        self.release_button(model, cfg, key, mods, false)
    }

    fn release_button<M: Model<Key = K> + ?Sized>(
        &mut self,
        model: &M,
        cfg: &Config,
        key: Option<&K>,
        mods: Mods,
        right: bool,
    ) -> Outcome<K> {
        let mut out = Outcome {
            accepted: true,
            ..Outcome::default()
        };
        let Some(press) = self.press.take() else {
            return out;
        };
        let key = key.and_then(|k| model.find(k)).map(|i| model.key(i));
        if press.no_selection {
            let same = key.is_some() && key == press.key;
            let same_row_selected = same && key.as_ref().is_some_and(|k| self.is_selected(k));
            let cmd = self.command(
                cfg,
                key.as_ref(),
                Event::Release {
                    same_row_selected,
                    right,
                },
                mods,
            );
            let rows = key
                .and_then(|k| model.find(&k))
                .filter(|&i| model.enabled(i))
                .map(|i| model.key(i))
                .into_iter()
                .collect();
            if self.select(rows, cmd) {
                out.selection_changed = true;
            }
        }
        out
    }

    /// A key pressed while the view has the keyboard focus, at `now`
    /// seconds (any clock; only differences count).
    pub fn key<M: Model<Key = K> + ?Sized>(
        &mut self,
        model: &mut M,
        cfg: &Config,
        key: &Key,
        mods: Mods,
        now: f64,
    ) -> Outcome<K> {
        let mut out = Outcome::default();
        if let Some(c) = &self.current {
            if model.find(c).is_none() {
                self.current = None;
            }
        }
        let current = self.current.as_ref().and_then(|c| model.find(c));

        // QTreeView::keyPressEvent: + - * on the current row first.
        if cfg.kind == Kind::Tree && cfg.items_expandable {
            if let (Some(c), Key::Text(text)) = (current, key) {
                match text.as_str() {
                    "*" => expand_recursively(model, c, &mut out),
                    "+" => set_expanded(model, c, true, &mut out),
                    "-" => set_expanded(model, c, false, &mut out),
                    _ => {}
                }
            }
        }

        // moveCursor.
        let lay = layout(model);
        let mut updated_view = false;
        let new_current: Option<usize> = match key {
            Key::Up | Key::Down | Key::Left | Key::Right | Key::Home | Key::End | Key::Page(_) => {
                self.move_cursor(model, cfg, &lay, current, key, &mut updated_view, &mut out)
            }
            _ => None,
        };
        if let Some(n) = new_current {
            if Some(n) != current && model.enabled(n) {
                let new_key = model.key(n);
                let cmd = self.command(cfg, Some(&new_key), Event::Move, mods);
                if !cmd.is_no_update() || cfg.movement_without_selection {
                    if cmd.current {
                        let old = self.current.clone();
                        self.current = Some(new_key.clone());
                        out.current_changed = true;
                        if self.anchor.is_none() {
                            self.anchor = old;
                        }
                        let lay = layout(model);
                        let to = lay.view_index(n);
                        let from = self
                            .anchor
                            .as_ref()
                            .and_then(|a| model.find(a))
                            .and_then(|a| lay.view_index(a));
                        let rows = match (from, to) {
                            (Some(f), Some(t)) => Self::range(model, &lay, f, t),
                            (None, Some(t)) => Self::range(model, &lay, 0, t),
                            _ => Some(vec![new_key]),
                        };
                        if let Some(rows) = rows {
                            if self.select(rows, cmd) {
                                out.selection_changed = true;
                            }
                        }
                    } else {
                        self.current = Some(new_key.clone());
                        out.current_changed = true;
                        self.anchor = Some(new_key.clone());
                        if self.select(vec![new_key], cmd) {
                            out.selection_changed = true;
                        }
                    }
                    out.accepted = true;
                    return out;
                }
            }
        }

        match key {
            Key::Up | Key::Down | Key::Left | Key::Right | Key::Home | Key::End | Key::Page(_) => {}
            Key::Space => {
                let toggled = current.and_then(|c| {
                    let ticked = model.checked(c)?;
                    model.enabled(c).then(|| (model.key(c), !ticked))
                });
                if let Some(t) = toggled {
                    out.checked = Some(t);
                } else {
                    if let Some(c) = current {
                        let k = model.key(c);
                        let cmd = self.command(cfg, Some(&k), Event::Space, mods);
                        if self.select(vec![k], cmd) {
                            out.selection_changed = true;
                        }
                    }
                    self.keyboard_search(model, cfg, " ", mods, now, &mut out);
                }
                out.accepted = true;
            }
            Key::Enter => {
                if cfg.enter_activates {
                    out.activated = current.map(|c| model.key(c));
                }
            }
            Key::SelectAll => {
                if cfg.mode == Mode::Extended {
                    let lay = layout(model);
                    let rows: Vec<K> = match cfg.kind {
                        Kind::Tree => lay
                            .shown
                            .iter()
                            .filter(|&&i| model.enabled(i))
                            .map(|&i| model.key(i))
                            .collect(),
                        Kind::List => (0..model.len())
                            .filter(|&i| lay.parent[i].is_none() && model.enabled(i))
                            .map(|i| model.key(i))
                            .collect(),
                    };
                    if self.select(rows, Cmd::CLEAR_AND_SELECT) {
                        out.selection_changed = true;
                    }
                }
                out.accepted = cfg.mode != Mode::None;
            }
            Key::Text(text) => {
                if !text.is_empty() && !mods.ctrl && !mods.alt {
                    self.keyboard_search(model, cfg, text, mods, now, &mut out);
                    out.accepted = true;
                }
            }
        }
        if updated_view {
            out.accepted = true;
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn move_cursor<M: Model<Key = K> + ?Sized>(
        &mut self,
        model: &mut M,
        cfg: &Config,
        lay: &Layout,
        current: Option<usize>,
        key: &Key,
        updated_view: &mut bool,
        out: &mut Outcome<K>,
    ) -> Option<usize> {
        let hidden_or_disabled = |v: isize| -> bool {
            v >= 0 && (v as usize) < lay.shown.len() && !model.enabled(lay.shown[v as usize])
        };
        let n = lay.shown.len() as isize;
        let below = |from: isize| -> isize {
            let mut v = from + 1;
            while hidden_or_disabled(v) {
                v += 1;
            }
            if v >= n {
                from
            } else {
                v
            }
        };
        let above = |from: isize| -> isize {
            let mut v = from - 1;
            while hidden_or_disabled(v) {
                v -= 1;
            }
            if v < 0 {
                from
            } else {
                v
            }
        };
        let at = |v: isize| -> Option<usize> { (v >= 0 && v < n).then(|| lay.shown[v as usize]) };
        if cfg.kind == Kind::List {
            // QListView::moveCursor, top-to-bottom flow; rows are depth 0.
            let available = |r: usize| model.enabled(r);
            let rows = model.len();
            let Some(c) = current else {
                return (0..rows).find(|&r| available(r));
            };
            return match key {
                Key::Up => (0..c).rev().find(|&r| available(r)).or(Some(c)),
                Key::Down => (c + 1..rows).find(|&r| available(r)).or(Some(c)),
                // The first and last rows, enabled or not (a disabled one
                // then does not become current).
                Key::Home => Some(0),
                Key::End => Some(rows - 1),
                Key::Page(v) => lay.shown.get(*v).copied(),
                _ => Some(c),
            };
        }
        let Some(c) = current else {
            // The first row shown (`below(-1)`).
            return at(below(-1));
        };
        let vi = lay.view_index(c).unwrap_or(0) as isize;
        match key {
            Key::Down => at(below(vi)),
            Key::Up => at(above(vi)),
            Key::Home => {
                let mut v = 0;
                while hidden_or_disabled(v) {
                    v += 1;
                }
                at(if v >= n { 0 } else { v })
            }
            Key::End => {
                let mut v = n - 1;
                while hidden_or_disabled(v) {
                    v -= 1;
                }
                at(if v == -1 { n - 1 } else { v })
            }
            Key::Page(v) => lay.shown.get(*v).copied(),
            Key::Left => {
                if model.expanded(c) && cfg.items_expandable && has_children(model, c) {
                    set_expanded(model, c, false, out);
                    *updated_view = true;
                    Some(c)
                } else if model.expanded(c) && cfg.items_expandable {
                    // An expanded leaf (Qt still collapses it, nothing shows).
                    model.set_expanded(c, false);
                    *updated_view = true;
                    Some(c)
                } else if cfg.arrows_into_children {
                    lay.parent[c].or(Some(c))
                } else {
                    Some(c)
                }
            }
            Key::Right => {
                if !model.expanded(c) && cfg.items_expandable && has_children(model, c) {
                    set_expanded(model, c, true, out);
                    *updated_view = true;
                    Some(c)
                } else if cfg.arrows_into_children {
                    let next = at(below(vi));
                    match next {
                        Some(r) if lay.parent[r] == Some(c) => Some(r),
                        _ => Some(c),
                    }
                } else {
                    Some(c)
                }
            }
            _ => Some(c),
        }
    }

    /// `keyboardSearch(search)`.
    fn keyboard_search<M: Model<Key = K> + ?Sized>(
        &mut self,
        model: &M,
        cfg: &Config,
        search: &str,
        mods: Mods,
        now: f64,
        out: &mut Outcome<K>,
    ) {
        let lay = layout(model);
        if lay.shown.is_empty() {
            return;
        }
        let current = self.current.as_ref().and_then(|c| model.find(c));
        let mut start = match cfg.kind {
            Kind::Tree => current.unwrap_or(lay.shown[0]),
            Kind::List => current.unwrap_or(0),
        };
        let mut skip = false;
        let fresh = match self.search_time {
            None => true,
            Some(t) => now - t > KEYBOARD_INPUT_INTERVAL,
        };
        self.search_time = Some(now);
        if search.is_empty() || fresh {
            self.search = search.to_string();
            skip = current.is_some();
        } else {
            self.search.push_str(search);
        }
        // `aaaa`: step through the rows starting with `a`.
        let chars: Vec<u16> = self.search.encode_utf16().collect();
        let mut same_key = false;
        if chars.len() > 1 {
            let last = chars[chars.len() - 1];
            same_key = chars.iter().all(|&c| c == last);
            if same_key {
                skip = true;
            }
        }
        let needle: String = if same_key {
            String::from_utf16_lossy(&chars[..1])
        } else {
            self.search.clone()
        };
        let siblings = |of: usize| -> Vec<usize> {
            let p = lay.parent[of];
            (0..model.len()).filter(|&r| lay.parent[r] == p).collect()
        };
        let starts =
            |r: usize| qtcompat::string::starts_with_case_insensitive(model.text(r), &needle);
        // `match(from, DisplayRole, text)`: the first sibling from `from`
        // on, wrapping, whose text starts with the search.
        let first_match = |from: usize| -> Option<usize> {
            let group = siblings(from);
            let at = group.iter().position(|&r| r == from)?;
            group[at..]
                .iter()
                .chain(&group[..at])
                .copied()
                .find(|&r| starts(r))
        };
        match cfg.kind {
            Kind::Tree => {
                if skip {
                    let vi = lay.view_index(start).unwrap_or(0);
                    start = if vi + 1 < lay.shown.len() {
                        lay.shown[vi + 1]
                    } else {
                        lay.shown[0]
                    };
                }
                let Some(start_index) = lay.view_index(start) else {
                    return;
                };
                let mut previous_level: isize = -1;
                let mut best_above: Option<usize> = None;
                let mut best_below: Option<usize> = None;
                for &i in &lay.shown {
                    let level = model.depth(i) as isize;
                    if level > previous_level {
                        let from = if lay.parent[i] == lay.parent[start] {
                            start
                        } else {
                            i
                        };
                        if let Some(hit) = first_match(from).and_then(|h| lay.view_index(h)) {
                            if hit < start_index {
                                best_above = Some(best_above.map_or(hit, |b| b.min(hit)));
                            } else {
                                best_below = Some(best_below.map_or(hit, |b| b.min(hit)));
                            }
                        }
                    }
                    previous_level = level;
                }
                if let Some(v) = best_below.or(best_above) {
                    let i = lay.shown[v];
                    self.set_current_from_code(model, cfg, i, mods, out);
                }
            }
            Kind::List => {
                let top: Vec<usize> = (0..model.len())
                    .filter(|&r| lay.parent[r].is_none())
                    .collect();
                if skip {
                    let at = top.iter().position(|&r| r == start).unwrap_or(0);
                    start = if at + 1 < top.len() {
                        top[at + 1]
                    } else {
                        top[0]
                    };
                }
                // Search from `start`, wrapping, past disabled hits. A list
                // searches the whole input, `aa` too (only the tree steps
                // through rows by a repeated letter).
                let whole = self.search.clone();
                let first_match = |from: usize| -> Option<usize> {
                    let at = top.iter().position(|&r| r == from)?;
                    top[at..].iter().chain(&top[..at]).copied().find(|&r| {
                        qtcompat::string::starts_with_case_insensitive(model.text(r), &whole)
                    })
                };
                let mut from = start;
                let mut first_disabled: Option<usize> = None;
                let mut previous: Option<usize> = None;
                loop {
                    let hit = first_match(from);
                    if hit == previous {
                        break;
                    }
                    previous = hit;
                    let Some(h) = hit else { break };
                    if model.enabled(h) {
                        self.set_current_from_code(model, cfg, h, mods, out);
                        break;
                    }
                    let at = top.iter().position(|&r| r == h).unwrap_or(0);
                    from = if at + 1 < top.len() {
                        top[at + 1]
                    } else {
                        top[0]
                    };
                    match first_disabled {
                        None => first_disabled = Some(h),
                        Some(f) if f == h => break,
                        _ => {}
                    }
                    if from == start {
                        break;
                    }
                }
            }
        }
    }
}

fn set_expanded<M: Model + ?Sized>(
    model: &mut M,
    i: usize,
    expanded: bool,
    out: &mut Outcome<M::Key>,
) {
    if model.expanded(i) != expanded {
        model.set_expanded(i, expanded);
        if has_children(model, i) {
            out.expanded.push((model.key(i), expanded));
        }
    }
}

/// `expandRecursively(index)`: the row and every row under it, leaves too
/// (Qt keeps a leaf's expanded flag; Left then collapses it instead of going
/// to the parent).
fn expand_recursively<M: Model + ?Sized>(model: &mut M, i: usize, out: &mut Outcome<M::Key>) {
    let depth = model.depth(i);
    let mut r = i;
    loop {
        set_expanded(model, r, true, out);
        r += 1;
        if r >= model.len() || model.depth(r) <= depth {
            break;
        }
    }
}

/// A ready-made [`Model`]: rows with a key, a depth and a text, and the
/// expanded flags kept here.
#[derive(Debug, Clone, Default)]
pub struct Rows<K> {
    /// The rows in tree order.
    pub rows: Vec<Row<K>>,
}

/// One row of [`Rows`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row<K> {
    /// Its key.
    pub key: K,
    /// Its depth (0 at the top).
    pub depth: usize,
    /// Its text in the searched column.
    pub text: String,
    /// `ItemIsEnabled`.
    pub enabled: bool,
    /// A checkable row's state.
    pub checked: Option<bool>,
    /// Whether it is expanded.
    pub expanded: bool,
}

impl<K> Row<K> {
    /// An enabled top-level row.
    pub fn new(key: K, text: impl Into<String>) -> Row<K> {
        Row {
            key,
            depth: 0,
            text: text.into(),
            enabled: true,
            checked: None,
            expanded: false,
        }
    }
}

impl<K: Clone + Eq + Hash> Rows<K> {
    /// Rows from a list of (key, text), all top-level.
    pub fn list(items: impl IntoIterator<Item = (K, String)>) -> Rows<K> {
        Rows {
            rows: items.into_iter().map(|(k, t)| Row::new(k, t)).collect(),
        }
    }
}

impl<K: Clone + Eq + Hash> Model for Rows<K> {
    type Key = K;
    fn len(&self) -> usize {
        self.rows.len()
    }
    fn key(&self, i: usize) -> K {
        self.rows[i].key.clone()
    }
    fn find(&self, key: &K) -> Option<usize> {
        self.rows.iter().position(|r| &r.key == key)
    }
    fn depth(&self, i: usize) -> usize {
        self.rows[i].depth
    }
    fn text(&self, i: usize) -> &str {
        &self.rows[i].text
    }
    fn enabled(&self, i: usize) -> bool {
        self.rows[i].enabled
    }
    fn checked(&self, i: usize) -> Option<bool> {
        self.rows[i].checked
    }
    fn expanded(&self, i: usize) -> bool {
        self.rows[i].expanded
    }
    fn set_expanded(&mut self, i: usize, expanded: bool) {
        self.rows[i].expanded = expanded;
    }
}

/// The keys pressed this frame that a focused item view takes, consumed
/// from the input, oldest first, with their modifiers. Page Up/Down are
/// left for [`crate::page_keys::take`]. Window shortcuts (Ctrl/Alt with
/// anything but A, Space and the arrows) are left alone.
#[cfg(feature = "egui")]
pub fn take_keys(ui: &egui::Ui) -> Vec<(Key, Mods)> {
    use egui::Key as K;
    ui.input_mut(|i| {
        let mut keys = Vec::new();
        let held = i.modifiers;
        i.events.retain(|event| match event {
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                let mods = Mods {
                    shift: modifiers.shift,
                    ctrl: modifiers.command || modifiers.ctrl,
                    alt: modifiers.alt,
                };
                let k = match key {
                    K::ArrowUp => Key::Up,
                    K::ArrowDown => Key::Down,
                    K::ArrowLeft => Key::Left,
                    K::ArrowRight => Key::Right,
                    K::Home => Key::Home,
                    K::End => Key::End,
                    K::Space => Key::Space,
                    K::Enter => Key::Enter,
                    K::A if modifiers.command && !modifiers.alt && !modifiers.shift => {
                        Key::SelectAll
                    }
                    _ => return true,
                };
                if mods.alt {
                    return true;
                }
                let enter = k == Key::Enter;
                keys.push((k, mods));
                // Enter is ignored after `activated`: the dialog's default
                // button still gets it.
                enter
            }
            egui::Event::Text(text) => {
                // Space comes as a key; the text it also types is not a
                // second search.
                if text == " " || held.command || held.ctrl || held.alt {
                    return true;
                }
                keys.push((
                    Key::Text(text.clone()),
                    Mods {
                        shift: held.shift,
                        ctrl: false,
                        alt: false,
                    },
                ));
                false
            }
            _ => true,
        });
        keys
    })
}

/// The keys of one frame on a focused view: Tab focus (`focusInEvent`),
/// every key [`take_keys`] takes, and Page Up/Down moved by
/// [`crate::page_keys`] over `heights` (the rows shown, in order) in a
/// viewport `viewport` pixels high. `gained_by_keyboard`: the view got the
/// focus this frame, not by a click. Returns what happened, merged, and the
/// index among the rows shown of the current row when a key moved it (to
/// scroll it into view).
#[cfg(feature = "egui")]
#[allow(clippy::too_many_arguments)]
pub fn drive<M: Model + ?Sized>(
    ui: &egui::Ui,
    view: &mut ItemView<M::Key>,
    model: &mut M,
    cfg: &Config,
    gained_by_keyboard: bool,
    heights: &[f32],
    viewport: f32,
) -> (Outcome<M::Key>, Option<usize>) {
    let mut out = Outcome::default();
    if gained_by_keyboard {
        out.current_changed |= view.focus_in(model, cfg, false).current_changed;
    }
    let now = ui.input(|i| i.time);
    let mut keys = take_keys(ui);
    if let Some((down, shift)) = crate::page_keys::take(ui) {
        let lay = layout(model);
        let at = view
            .current()
            .and_then(|c| model.find(c))
            .and_then(|c| lay.view_index(c));
        let kind = match cfg.kind {
            Kind::Tree => crate::page_keys::View::Tree,
            Kind::List => crate::page_keys::View::List,
        };
        let heights: Vec<f32> = (0..lay.shown.len())
            .map(|v| heights.get(v).copied().unwrap_or(20.0))
            .collect();
        if let Some(to) = crate::page_keys::target(kind, &heights, at, viewport, down) {
            keys.push((
                Key::Page(to),
                Mods {
                    shift,
                    ..Mods::NONE
                },
            ));
        }
    }
    for (key, mods) in keys {
        let o = view.key(model, cfg, &key, mods, now);
        out.accepted |= o.accepted;
        out.current_changed |= o.current_changed;
        out.selection_changed |= o.selection_changed;
        out.activated = o.activated.or(out.activated);
        out.checked = o.checked.or(out.checked);
        out.expanded.extend(o.expanded);
    }
    let shown = if out.current_changed {
        let lay = layout(model);
        view.current()
            .and_then(|c| model.find(c))
            .and_then(|c| lay.view_index(c))
    } else {
        None
    };
    (out, shown)
}

/// The rows shown of `model`, as indexes into it, in order (children of
/// collapsed rows left out).
pub fn shown<M: Model + ?Sized>(model: &M) -> Vec<usize> {
    layout(model).shown
}

/// [`Mods`] from egui's.
#[cfg(feature = "egui")]
pub fn mods(m: egui::Modifiers) -> Mods {
    Mods {
        shift: m.shift,
        ctrl: m.command || m.ctrl,
        alt: m.alt,
    }
}

/// A list or flat tree drawn as one focusable egui widget per row (`rows`,
/// the responses of the rows shown, in order), driven as a Qt item view:
/// a click selects (with Shift/Ctrl as Qt does) and gives the row the
/// focus, Tab into the list lands on the current row, and while a row has
/// the focus every key [`drive`] handles moves the current row, whose
/// widget then takes the focus. The view's state lives in egui's memory
/// under `id`. `model` must list the same rows as `rows`, keyed by
/// position. Returns the current row and what happened, when anything did.
#[cfg(feature = "egui")]
pub fn focused_rows<M: Model<Key = usize> + ?Sized>(
    ui: &egui::Ui,
    id: egui::Id,
    rows: &[egui::Response],
    model: &mut M,
    cfg: &Config,
) -> Option<(Option<usize>, Outcome<usize>)> {
    let mut view: ItemView<usize> = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    view.retain(model);
    let mut out = Outcome::default();
    let mut any = false;
    // A click gives an item view the keyboard (`Qt::StrongFocus`); an egui
    // button does not take it on its own.
    if let Some(row) = rows.iter().position(|r| r.clicked()) {
        rows[row].request_focus();
        let mods = mods(ui.input(|i| i.modifiers));
        let o = view.click(model, cfg, Some(&row), mods);
        out.current_changed |= o.current_changed;
        out.selection_changed |= o.selection_changed;
        any = true;
    }
    let focused = rows.iter().position(|r| r.has_focus());
    let had_focus: bool = ui.data(|d| d.get_temp(id.with("had-focus")).unwrap_or(false));
    if let Some(at) = focused {
        if !had_focus && !any {
            // Tab came in: back to the current row, or the first becomes
            // current (`focusInEvent`).
            match view.current().copied() {
                Some(c) if c != at && c < rows.len() => rows[c].request_focus(),
                Some(_) => {}
                None => {
                    let o = view.focus_in(model, cfg, false);
                    if o.current_changed {
                        out.current_changed = true;
                        any = true;
                        if let Some(&c) = view.current() {
                            rows[c].request_focus();
                        }
                    }
                }
            }
        }
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                rows[at].id,
                egui::EventFilter {
                    vertical_arrows: true,
                    horizontal_arrows: true,
                    ..Default::default()
                },
            )
        });
        let heights: Vec<f32> = rows.iter().map(|r| r.rect.height()).collect();
        let viewport = ui.clip_rect().height();
        let (o, shown) = drive(ui, &mut view, model, cfg, false, &heights, viewport);
        if o.accepted || o.current_changed || o.activated.is_some() || o.checked.is_some() {
            any = true;
        }
        out.current_changed |= o.current_changed;
        out.selection_changed |= o.selection_changed;
        out.accepted |= o.accepted;
        out.activated = o.activated;
        out.checked = o.checked;
        out.expanded = o.expanded;
        if let Some(v) = shown.filter(|&v| v < rows.len()) {
            rows[v].request_focus();
            ui.scroll_to_rect(rows[v].rect, None);
        }
    }
    let focus_now = focused.is_some();
    let current = view.current().copied();
    ui.data_mut(|d| {
        d.insert_temp(id, view);
        d.insert_temp(id.with("had-focus"), focus_now);
    });
    any.then_some((current, out))
}

/// Forgets a [`focused_rows`] list's view (current row, selection, search):
/// the list was cleared and refilled (`QListWidget::clear`), so row positions
/// no longer name the same rows.
#[cfg(feature = "egui")]
pub fn forget(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|d| {
        d.remove::<ItemView<usize>>(id);
        d.remove::<bool>(id.with("had-focus"));
    });
}

/// The view [`focused_rows`] keeps under `id`, to draw the selection from.
#[cfg(feature = "egui")]
pub fn stored(ctx: &egui::Context, id: egui::Id) -> ItemView<usize> {
    ctx.data(|d| d.get_temp(id)).unwrap_or_default()
}
