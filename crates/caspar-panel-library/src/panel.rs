//! `LibraryWidget`'s state and behaviour, without drawing.
//!
//! Every slot of the original is a method here, so tests drive the panel the
//! way an operator does (click, double click, a context menu action, Enter in
//! the filter) and check what reaches the event bus. The private `view` module draws it.

// Item 321: a new variant of an event or effect enum must be handled or
// named as ignored here, never fall into a `_` arm.
#![deny(clippy::wildcard_enum_match_arm)]

use std::io;
use std::path::Path;

use caspar_common::item_view::{self, Config, ItemView, Key, Outcome};
use caspar_common::media_listing::SortBy;

use crate::device_filter::DeviceFilter;
use crate::drag::{self, LibraryDrag};
use crate::events::LibraryEvent;
use crate::ograf;
use crate::presets;
use crate::rows::{self, col, Page, Row};
use crate::tools;
use crate::view_model::{DeviceModel, LibraryModel, LibraryViewModel};

/// `Output::DEFAULT_CHANNEL` and `Output::DEFAULT_VIDEOLAYER`.
pub const DEFAULT_CHANNEL: i32 = 1;
/// The layer an item dropped from the Library goes to by default.
pub const DEFAULT_VIDEOLAYER: i32 = 10;

/// The panel's name for `PanelHelper`.
pub const PANEL_NAME: &str = "Library";

/// Modifier keys held during a click.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// Ctrl on Windows and Linux, Cmd on macOS.
    pub command: bool,
    /// Shift.
    pub shift: bool,
}

impl Modifiers {
    /// No modifier held.
    pub const NONE: Modifiers = Modifiers {
        command: false,
        shift: false,
    };
}

/// One context menu entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    /// "Add item" on Tools, Audio, Templates, Videos and Presets.
    AddItem,
    /// "Add image" on Images.
    AddImage,
    /// "Add as image scroller" on Images.
    AddAsImageScroller,
    /// "Add stored data" on Stored Data.
    AddStoredData,
    /// "Delete" on Presets.
    Delete,
}

impl MenuAction {
    /// The menu text.
    pub fn text(self) -> &'static str {
        match self {
            MenuAction::AddItem => "Add item",
            MenuAction::AddImage => "Add image",
            MenuAction::AddAsImageScroller => "Add as image scroller",
            MenuAction::AddStoredData => "Add stored data",
            MenuAction::Delete => "Delete",
        }
    }
}

/// A menu entry or the separator the Presets menu has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuEntry {
    /// A menu action.
    Action(MenuAction),
    /// A separator line.
    Separator,
}

/// A mouse press on a tree row, as the panel noted it.
#[derive(Debug, Clone)]
pub(crate) struct Press {
    page: Page,
    /// The tree's generation at the press.
    generation: u64,
    /// The row pressed, as it was.
    entry: Row,
    /// The press made it the current row (it was not before).
    made_current: bool,
    /// Already announced after a refresh.
    announced: bool,
}

/// How [`LibraryPanel::scroll_to`] brings a row into view, as Qt's
/// `QAbstractItemView::ScrollHint`, as `caspar_common::scroll_to` places
/// rows by it.
pub use caspar_common::scroll_to::ScrollHint;

/// One tree: its rows, which are selected (in the order they were selected,
/// as `selectedItems()` returns them), the current row and the anchor for
/// Shift: a [`caspar_common::item_view::ItemView`], which handles keys and
/// clicks as `QTreeWidget` does (work item 395).
#[derive(Debug, Clone, Default)]
pub struct Tree {
    /// The rows, in tree order.
    pub rows: Vec<Row>,
    /// For the Tools tree: each row's category row. Empty for flat lists.
    parents: Vec<Option<usize>>,
    /// For the Tools tree: whether each category row is expanded.
    expanded: Vec<bool>,
    view: ItemView<usize>,
    /// How many times the rows were replaced: a press taken before a
    /// refresh no longer points at a row (Qt's `pressedIndex` is a
    /// persistent index that `clear()` invalidates).
    generation: u64,
}

/// A tree's rows as [`item_view::Model`] sees them: keyed by row index (a
/// reload clears the view, as `clear()` does).
struct TreeRows<'a> {
    rows: &'a [Row],
    parents: &'a [Option<usize>],
    expanded: &'a mut Vec<bool>,
}

impl item_view::Model for TreeRows<'_> {
    type Key = usize;
    fn len(&self) -> usize {
        self.rows.len()
    }
    fn key(&self, i: usize) -> usize {
        i
    }
    fn find(&self, key: &usize) -> Option<usize> {
        (*key < self.rows.len()).then_some(*key)
    }
    fn depth(&self, i: usize) -> usize {
        usize::from(self.parents.get(i).copied().flatten().is_some())
    }
    /// Column 0, the name the tree shows.
    fn text(&self, i: usize) -> &str {
        self.rows[i].text(col::NAME)
    }
    fn expanded(&self, i: usize) -> bool {
        self.expanded.get(i).copied().unwrap_or(false)
    }
    fn set_expanded(&mut self, i: usize, expanded: bool) {
        if self.expanded.len() < self.rows.len() {
            self.expanded.resize(self.rows.len(), false);
        }
        self.expanded[i] = expanded;
    }
}

impl Tree {
    /// The Tools tree as `setupTools` leaves it: every category expanded.
    pub(crate) fn tools() -> Tree {
        let mut tree = Tree::default();
        for category in 0..tools::CATEGORIES.len() {
            let parent = tree.rows.len();
            tree.rows.push(tools::category_row(category));
            tree.parents.push(None);
            tree.expanded.push(true);
            for tool in tools::tools_in(category) {
                tree.rows.push(tool.row());
                tree.parents.push(Some(parent));
                tree.expanded.push(false);
            }
        }
        tree
    }

    /// `clear()`: rows, selection and current item go.
    fn replace(&mut self, rows: Vec<Row>) {
        self.rows = rows;
        self.parents.clear();
        self.expanded.clear();
        self.view.clear();
        self.generation += 1;
    }

    fn model(&mut self) -> (TreeRows<'_>, &mut ItemView<usize>) {
        (
            TreeRows {
                rows: &self.rows,
                parents: &self.parents,
                expanded: &mut self.expanded,
            },
            &mut self.view,
        )
    }

    /// Whether `row` is a category (or any row of a flat list).
    pub fn is_top_level(&self, row: usize) -> bool {
        self.parents.get(row).copied().flatten().is_none()
    }

    /// Whether `row` is a category with rows under it.
    pub fn has_children(&self, row: usize) -> bool {
        self.parents.contains(&Some(row))
    }

    /// Whether category `row` is expanded.
    pub fn is_expanded(&self, row: usize) -> bool {
        self.expanded.get(row).copied().unwrap_or(false)
    }

    /// The rows shown, in order: children of collapsed categories are hidden.
    pub fn visible(&self) -> Vec<usize> {
        (0..self.rows.len())
            .filter(|&i| match self.parents.get(i).copied().flatten() {
                Some(parent) => self.is_expanded(parent),
                None => true,
            })
            .collect()
    }

    /// The selected rows, in the order they were selected.
    pub fn selection(&self) -> &[usize] {
        self.view.selected()
    }

    /// Whether `row` is selected.
    pub fn is_selected(&self, row: usize) -> bool {
        self.view.is_selected(&row)
    }

    /// The current (focused) row.
    pub fn current(&self) -> Option<usize> {
        self.view.current().copied()
    }

    /// The selected rows' data, in selection order.
    pub fn selected_rows(&self) -> Vec<&Row> {
        self.view
            .selected()
            .iter()
            .map(|&i| &self.rows[i])
            .collect()
    }

    /// A left click (press and release). Returns whether the current row
    /// changed.
    fn click(&mut self, row: usize, modifiers: Modifiers, cfg: &Config) -> bool {
        let (model, view) = self.model();
        view.click(&model, cfg, Some(&row), modifiers.into())
            .current_changed
    }

    /// A right press: an unselected row becomes the selection (with no
    /// modifiers), and the row becomes current. Returns whether the current
    /// row changed.
    fn right_press(&mut self, row: usize, modifiers: Modifiers, cfg: &Config) -> bool {
        let (model, view) = self.model();
        view.right_press(&model, cfg, Some(&row), modifiers.into())
            .current_changed
    }

    /// The press that starts a drag (its release never comes).
    fn press(&mut self, row: usize, cfg: &Config) -> bool {
        let (model, view) = self.model();
        view.press(&model, cfg, Some(&row), item_view::Mods::NONE)
            .current_changed
    }

    /// A key on the focused tree.
    fn key(&mut self, cfg: &Config, key: &Key, mods: item_view::Mods, now: f64) -> Outcome<usize> {
        let (mut model, view) = self.model();
        view.key(&mut model, cfg, key, mods, now)
    }

    /// The keyboard focus came to the tree (not by a click).
    fn focus_in(&mut self, cfg: &Config) -> bool {
        let (model, view) = self.model();
        view.focus_in(&model, cfg, false).current_changed
    }

    /// `clearSelection()`.
    fn clear_selection(&mut self) {
        self.view.clear_selection();
    }
}

impl From<Modifiers> for item_view::Mods {
    fn from(m: Modifiers) -> Self {
        item_view::Mods {
            shift: m.shift,
            ctrl: m.command,
            alt: false,
        }
    }
}

/// A key that moves a tree's current row ([`LibraryPanel::move_current`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Home: the first row.
    Home,
    /// End: the last row.
    End,
}

/// The Library panel.
pub struct LibraryPanel<V: LibraryViewModel> {
    pub(crate) vm: V,
    pub(crate) filter: String,
    /// The filter box's orange border (`checkEmptyFilter`), set when Enter applies it.
    pub(crate) filter_highlighted: bool,
    pub(crate) device_filter: DeviceFilter,
    pub(crate) sort_by: SortBy,
    use_drop_frame_notation: bool,
    pub(crate) lock: bool,
    pub(crate) collapsed: bool,
    pub(crate) drop_channel: i32,
    pub(crate) drop_videolayer: i32,
    pub(crate) page: Page,
    titles: [String; 7],
    trees: [Tree; 7],
    /// The tree that has keyboard focus.
    pub(crate) focus: Option<Page>,
    /// Where the open tree was last drawn, for its keyboard stop.
    pub(crate) tree_rect: egui::Rect,
    /// The sort combo's widget id, to keep it out of the Tab order.
    pub(crate) sort_combo_id: Option<egui::Id>,
    /// The sort combo's width hint and the font size it was measured at
    /// (measured once, not every frame).
    pub(crate) sort_hint: Option<(f32, f32)>,
    /// Colours from the host's theme.
    pub(crate) style: crate::style::LibraryStyle,
    /// Whether the panel draws its own `tabWidgetLibrary` tab bar, with
    /// the ≡ menu in its corner like the original's `QTabWidget`. The shell
    /// leaves it on; a host that draws the bar itself turns it off.
    pub(crate) own_header: bool,
    loaded: bool,
    /// The media read running on another thread, if any.
    media_read: Option<MediaRead>,
    /// Media reads started so far; only the latest one's rows are shown.
    media_reads: u64,
    /// Each tree's visible height and scroll offset when last drawn: what
    /// Page Up/Down move by, and where a row is out of view.
    pub(crate) tree_views: [(f32, f32); 7],
    /// The visible rows each tree last drew, for the no-blank-rows check
    /// after a refresh.
    pub(crate) drawn_rows: [std::ops::Range<usize>; 7],
    /// A row (page, row index) the tree must scroll to on its next frame,
    /// and how (`scrollTo` after a keyboard move, or [`LibraryPanel::scroll_to`]).
    pub(crate) reveal: Option<(Page, usize, ScrollHint)>,
    /// The last mouse press on a row (page, row, `egui` time): Qt scrolls
    /// the row into view only `delayed_auto_scroll_ms` later, if it is still
    /// current and no key was pressed (`delayedAutoScroll`, item 424).
    pub(crate) pressed: Option<(Page, usize, f64)>,
    /// The tree focus the next frame gives was asked for by a click.
    pub(crate) focus_by_click: bool,
    /// The last two mouse presses on a tree row (earlier, later), with the
    /// tree's generation then: a click, double click or drag whose press
    /// came before a refresh acts on nothing, as in the original.
    pub(crate) presses: [Option<Press>; 2],
}

/// A media read on another thread: its number, and where its rows come.
struct MediaRead {
    number: u64,
    rows: std::sync::mpsc::Receiver<rows::MediaRows>,
}

impl<V: LibraryViewModel> LibraryPanel<V> {
    /// A panel over `vm`, on the Tools page, filled from the view model.
    pub fn new(vm: V) -> Self {
        let use_drop_frame_notation = vm.configuration("UseDropFrameNotation") == "true";
        let sort_by = SortBy::from_key(&vm.configuration("LibrarySortBy"));
        let collapsed = vm.is_panel_collapsed(PANEL_NAME);

        LibraryPanel {
            vm,
            filter: String::new(),
            filter_highlighted: false,
            device_filter: DeviceFilter::new(),
            sort_by,
            use_drop_frame_notation,
            lock: false,
            collapsed,
            drop_channel: DEFAULT_CHANNEL,
            drop_videolayer: DEFAULT_VIDEOLAYER,
            page: Page::Tools,
            titles: Page::ALL.map(|p| p.initial_title().to_string()),
            trees: [
                Tree::tools(),
                Tree::default(),
                Tree::default(),
                Tree::default(),
                Tree::default(),
                Tree::default(),
                Tree::default(),
            ],
            focus: None,
            tree_rect: egui::Rect::NOTHING,
            sort_combo_id: None,
            sort_hint: None,
            style: crate::style::LibraryStyle::default(),
            own_header: true,
            loaded: false,
            media_read: None,
            media_reads: 0,
            tree_views: [(0.0, 0.0); 7],
            drawn_rows: std::array::from_fn(|_| 0..0),
            reveal: None,
            pressed: None,
            focus_by_click: false,
            presses: [None, None],
        }
    }

    /// The colours to paint with (the host's theme); Flat by default.
    pub fn set_style(&mut self, style: crate::style::LibraryStyle) {
        self.style = style;
    }

    /// The colours in use.
    pub fn style(&self) -> &crate::style::LibraryStyle {
        &self.style
    }

    /// Whether the panel draws its own header row (the "Library" title and
    /// the ≡ menu). A host whose dock tab already shows the title turns it
    /// off and draws [`LibraryPanel::menu_button`] in its tab bar instead,
    /// so there is one header, as in the original.
    pub fn set_own_header(&mut self, own: bool) {
        self.own_header = own;
    }

    /// The view model.
    pub fn view_model(&self) -> &V {
        &self.vm
    }

    /// The view model, to change.
    pub fn view_model_mut(&mut self) -> &mut V {
        &mut self.vm
    }

    // ------------------------------------------------------------ inputs --

    /// Delivers a bus event. The four `*Changed` events refresh their lists;
    /// everything else is ignored.
    pub fn handle(&mut self, event: &LibraryEvent) {
        match event {
            LibraryEvent::MediaChanged => self.media_changed(),
            LibraryEvent::TemplateChanged => self.template_changed(),
            LibraryEvent::DataChanged => self.data_changed(),
            LibraryEvent::PresetChanged => self.preset_changed(),
            // Ignored: the panel's own outputs, not inputs.
            LibraryEvent::AddRundownItem(_)
            | LibraryEvent::AddTemplateData { .. }
            | LibraryEvent::AddPresetItem(_)
            | LibraryEvent::LibraryItemSelected(_)
            | LibraryEvent::ExportPresetMenu(_)
            | LibraryEvent::LibraryFilterChanged(_) => {}
        }
    }

    /// `loadLibrary`: asks the bus for all four lists. Runs once by itself on
    /// the first frame, as the original's zero-delay timer did.
    pub fn load_library(&mut self) {
        self.loaded = true;
        self.fire_all_changed();
    }

    pub(crate) fn load_once(&mut self) {
        if !self.loaded {
            self.load_library();
        }
    }

    /// `repositoryRundown`: while a repository rundown is open the Library is
    /// read-only (no selection, menus, double clicks or drags).
    pub fn on_repository_rundown(&mut self, locked: bool) {
        self.lock = locked;
    }

    /// The servers as `DeviceManager::initialize` announced them at start-up,
    /// given the Device table in `getDevice()` order (by name).
    ///
    /// The original emits `deviceAdded` for every row while it is still
    /// filling its name-keyed map, and `deviceAdded` names the first server
    /// (in the map's UTF-16 name order) with that row's address. So the server
    /// filter has one entry per row, in the table's order, even when two rows
    /// share a name (the later row replaces the earlier in the map) or an
    /// address. Calling [`LibraryPanel::on_device_added`] once per server of
    /// the finished map, as the window used to, dropped such rows and
    /// reordered names on both sides of the surrogate range (found by the
    /// Library differential test, work item 366).
    pub fn on_devices_at_start(&mut self, devices: &[DeviceModel]) {
        let mut so_far: std::collections::BTreeMap<qtcompat::Utf16Key, &DeviceModel> =
            std::collections::BTreeMap::new();
        for device in devices {
            so_far.insert(qtcompat::Utf16Key(device.name.clone()), device);
            let named = so_far
                .values()
                .find(|d| d.address == device.address)
                .copied();
            self.device_filter.device_added(named);
        }
    }

    /// `DeviceFilterWidget::deviceAdded`.
    pub fn on_device_added(&mut self, address: &str) {
        let device = self.vm.device_by_address(address);
        self.device_filter.device_added(device.as_ref());
    }

    /// `DeviceFilterWidget::deviceRemoved`.
    pub fn on_device_removed(&mut self) {
        let devices = self.vm.device_models();
        self.device_filter.device_removed(&devices);
    }

    /// `importPreset`, once the shell's file dialog has a path.
    pub fn import_preset(&mut self, path: &Path) -> io::Result<()> {
        if let Some((name, data)) = presets::read_preset_file(path)? {
            self.vm.insert_preset(crate::view_model::PresetModel {
                id: 0,
                name,
                value: data,
            });
            self.vm.fire(LibraryEvent::PresetChanged);
        }
        Ok(())
    }

    /// The name the export dialog suggests: the current preset's name, or
    /// `None` when nothing is selected and there is nothing to export.
    pub fn export_preset_name(&self) -> Option<String> {
        let tree = self.tree(Page::Preset);
        if tree.selection().is_empty() {
            return None;
        }
        tree.current()
            .map(|row| tree.rows[row].text(col::NAME).to_string())
    }

    /// `exportPreset`, once the shell's file dialog has a path. Writes the
    /// current preset's XML; does nothing when no preset is selected.
    pub fn export_preset(&mut self, path: &Path) -> io::Result<()> {
        let tree = self.tree(Page::Preset);
        if tree.selection().is_empty() {
            return Ok(());
        }
        let Some(row) = tree.current() else {
            return Ok(());
        };
        presets::write_preset_file(path, tree.rows[row].text(col::PRESET_VALUE))
    }

    /// The channel and layer a drop onto the rundown defaults to
    /// (`LibraryWidget::dropChannel`, `dropVideolayer`).
    pub fn drop_channel(&self) -> i32 {
        self.drop_channel
    }

    /// The video layer items dropped from here go to.
    pub fn drop_videolayer(&self) -> i32 {
        self.drop_videolayer
    }

    /// Sets the drop channel, clamped to 1..=99.
    pub fn set_drop_channel(&mut self, channel: i32) {
        self.drop_channel = channel.clamp(1, 99);
    }

    /// Sets the drop video layer, clamped to 1..=999.
    pub fn set_drop_videolayer(&mut self, layer: i32) {
        self.drop_videolayer = layer.clamp(1, 999);
    }

    // ----------------------------------------------------------- reading --

    /// The page shown.
    pub fn page(&self) -> Page {
        self.page
    }

    /// Shows `page`.
    pub fn set_page(&mut self, page: Page) {
        self.page = page;
    }

    /// `page`'s tool box label, with its row count once refreshed.
    pub fn title(&self, page: Page) -> &str {
        &self.titles[page.index()]
    }

    /// `page`'s tree.
    pub fn tree(&self, page: Page) -> &Tree {
        &self.trees[page.index()]
    }

    /// The filter field's text.
    pub fn filter_text(&self) -> &str {
        &self.filter
    }

    /// Sets the filter field's text (the list is refreshed by the caller).
    pub fn set_filter_text(&mut self, text: &str) {
        self.filter = text.to_string();
    }

    /// Whether the filter field has the orange border (`checkEmptyFilter`):
    /// set by Enter with text in the field.
    pub fn filter_highlighted(&self) -> bool {
        self.filter_highlighted
    }

    /// The server filter box.
    pub fn device_filter(&self) -> &DeviceFilter {
        &self.device_filter
    }

    /// Whether the panel is locked against changes.
    pub fn is_locked(&self) -> bool {
        self.lock
    }

    /// Whether the panel is collapsed.
    pub fn is_collapsed(&self) -> bool {
        self.collapsed
    }

    /// The sort order chosen.
    pub fn sort_by(&self) -> SortBy {
        self.sort_by
    }

    // ---------------------------------------------------------- refreshes --

    fn device_addresses(&self) -> Vec<String> {
        self.device_filter
            .device_filter(|name| self.vm.device_by_name(name))
    }

    fn fire_all_changed(&mut self) {
        self.vm.fire(LibraryEvent::MediaChanged);
        self.vm.fire(LibraryEvent::TemplateChanged);
        self.vm.fire(LibraryEvent::DataChanged);
        self.vm.fire(LibraryEvent::PresetChanged);
    }

    fn set_title(&mut self, page: Page) {
        let count = self.tree(page).rows.len();
        self.titles[page.index()] = page.title_with_count(count);
    }

    /// `mediaChanged`: Audio, Images and Videos rebuilt.
    ///
    /// With a big library (a [`crate::view_model::MediaReader`] that holds
    /// `MediaReader::BACKGROUND_FROM`
    /// rows or more) the read, the sort and the rows are made on another
    /// thread and the lists change when they are ready
    /// ([`LibraryPanel::poll_media`]); until then the old rows stay. A read
    /// started later wins over one still running.
    pub fn media_changed(&mut self) {
        let devices = self.device_addresses();
        if let Some(reader) = self
            .vm
            .media_reader()
            .filter(|r| r.size() >= <dyn crate::view_model::MediaReader>::BACKGROUND_FROM)
        {
            self.media_reads += 1;
            let number = self.media_reads;
            let filter = self.filter.clone();
            let sort_by = SortBy::from_key(&self.vm.configuration("LibrarySortBy"));
            let drop_frame = self.use_drop_frame_notation;
            let (send, rows) = std::sync::mpsc::channel();
            let spawned = std::thread::Builder::new()
                .name("library-read".into())
                .spawn(move || {
                    let mut models = reader.media(&filter, &devices);
                    rows::apply_sort(&mut models, sort_by);
                    let _ = send.send(rows::media_rows(&models, drop_frame));
                    reader.wake();
                });
            if spawned.is_ok() {
                self.media_read = Some(MediaRead { number, rows });
                return;
            }
        }
        // Anything read here supersedes a read still running elsewhere.
        self.media_reads += 1;
        self.media_read = None;
        let devices = self.device_addresses();
        let mut models = if self.filter.is_empty() && devices.is_empty() {
            let all = self.vm.library_media();
            if let Some(reader) = self.vm.media_reader() {
                reader.note_size(all.len());
            }
            all
        } else {
            let some = self.vm.library_media_by_filter(&self.filter, &devices);
            // A filtered read says nothing about the library's size: count
            // it on the view model's own connection (never the reader's), so
            // a library that grows under a filter or a server pick still
            // moves its reads off this thread.
            if let (Some(reader), Some(size)) = (self.vm.media_reader(), self.vm.media_count()) {
                reader.note_size(size);
            }
            some
        };

        rows::apply_sort(
            &mut models,
            SortBy::from_key(&self.vm.configuration("LibrarySortBy")),
        );

        let media = rows::media_rows(&models, self.use_drop_frame_notation);
        self.show_media(media);
    }

    fn show_media(&mut self, media: rows::MediaRows) {
        self.trees[Page::Audio.index()].replace(media.audio);
        self.trees[Page::Still.index()].replace(media.still);
        self.trees[Page::Movie.index()].replace(media.movie);

        self.set_title(Page::Audio);
        self.set_title(Page::Still);
        self.set_title(Page::Movie);
    }

    /// Shows the rows of a media read that finished on another thread
    /// ([`LibraryPanel::media_changed`]). The shell calls it every frame;
    /// drawing the panel does too. Returns whether the lists changed.
    pub fn poll_media(&mut self) -> bool {
        let Some(read) = &self.media_read else {
            return false;
        };
        match read.rows.try_recv() {
            Ok(media) => {
                let latest = read.number == self.media_reads;
                self.media_read = None;
                if latest {
                    self.show_media(media);
                }
                latest
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => false,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.media_read = None;
                false
            }
        }
    }

    /// Whether a media read is still running on another thread.
    pub fn media_pending(&self) -> bool {
        self.media_read.is_some()
    }

    /// `templateChanged`: Templates rebuilt, OGraf graphics appended.
    pub fn template_changed(&mut self) {
        let devices = self.device_addresses();
        let models = if self.filter.is_empty() && devices.is_empty() {
            self.vm.library_template()
        } else {
            self.vm.library_template_by_filter(&self.filter, &devices)
        };

        let mut list: Vec<Row> = models
            .iter()
            .map(|m| rows::library_row(m, rows::TEMPLATE_ICON, &m.timecode))
            .collect();

        if ograf::rules::is_enabled_in(&self.vm.configuration("OgrafEnabled")) {
            let devices = self.vm.device_models();
            let vm = &self.vm;
            list.extend(ograf::ograf_rows(&devices, &self.filter, |path| {
                vm.load_ograf_manifest(path)
            }));
        }

        self.trees[Page::Template.index()].replace(list);
        self.set_title(Page::Template);
    }

    /// `dataChanged`: Stored Data rebuilt.
    pub fn data_changed(&mut self) {
        let devices = self.device_addresses();
        let models = if self.filter.is_empty() && devices.is_empty() {
            self.vm.library_data()
        } else {
            self.vm.library_data_by_filter(&self.filter, &devices)
        };

        let list = models
            .iter()
            .map(|m| rows::library_row(m, rows::DATA_ICON, &m.timecode))
            .collect();
        self.trees[Page::Data.index()].replace(list);
        self.set_title(Page::Data);
    }

    /// `presetChanged`: Presets rebuilt. The device filter does not apply.
    pub fn preset_changed(&mut self) {
        self.vm.fire(LibraryEvent::ExportPresetMenu(false));

        let models = if self.filter.is_empty() {
            self.vm.presets()
        } else {
            self.vm.presets_by_filter(&self.filter)
        };

        let list = models.iter().map(rows::preset_row).collect();
        self.trees[Page::Preset.index()].replace(list);
        self.set_title(Page::Preset);
    }

    // ------------------------------------------------------------ actions --

    /// Enter in the filter box (`filterLibrary`).
    pub fn filter_library(&mut self) {
        self.filter_highlighted = !self.filter.is_empty();
        self.vm
            .fire(LibraryEvent::LibraryFilterChanged(self.filter.clone()));
        self.fire_all_changed();
    }

    /// A pick in the device filter (`DeviceFilterWidget::itemPressed`).
    pub fn press_device(&mut self, index: usize) {
        self.device_filter.press(index);
        self.fire_all_changed();
    }

    /// The sort control: stored, then the media lists rebuilt directly.
    pub fn set_sort(&mut self, sort_by: SortBy) {
        self.sort_by = sort_by;
        self.vm
            .update_configuration("LibrarySortBy", sort_by.to_key());
        self.media_changed();
    }

    /// `toggleExpandCollapse` from the panel menu.
    pub fn toggle_collapsed(&mut self) {
        self.collapsed = !self.collapsed;
        self.vm.set_panel_collapsed(PANEL_NAME, self.collapsed);
    }

    /// A left click on a row of the current page.
    pub fn click(&mut self, page: Page, row: usize, modifiers: Modifiers) {
        if self.lock || row >= self.tree(page).rows.len() {
            return;
        }
        self.focus = Some(page);
        let cfg = page.view_config();
        let changed = self.trees[page.index()].click(row, modifiers, &cfg);
        if changed {
            self.current_item_changed(page);
        }
        if page == Page::Tools {
            self.toggle_expand_item(row);
        }
    }

    /// Up or down in the focused tree (no modifiers).
    pub fn step(&mut self, page: Page, down: bool) {
        self.move_current(page, if down { Move::Down } else { Move::Up });
    }

    /// The current row moved by a key of `QAbstractItemView::moveCursor`:
    /// Up, Down, Home or End, with no modifiers (see [`Self::key`]).
    pub fn move_current(&mut self, page: Page, to: Move) {
        let key = match to {
            Move::Up => Key::Up,
            Move::Down => Key::Down,
            Move::Home => Key::Home,
            Move::End => Key::End,
        };
        self.key(page, &key, item_view::Mods::NONE, 0.0);
    }

    /// A key on `page`'s focused tree, at `now` seconds, as
    /// `QTreeView::keyPressEvent` takes it: arrows, Home/End, Left/Right and
    /// `+ - *` on the Tools categories, Shift/Ctrl selection, Space, Ctrl+A
    /// and type-ahead (work item 395). Enter emits `activated`, which the
    /// Library does not use. Returns what the key did.
    pub fn key(
        &mut self,
        page: Page,
        key: &Key,
        mods: item_view::Mods,
        now: f64,
    ) -> Outcome<usize> {
        if self.lock {
            return Outcome::default();
        }
        let cfg = page.view_config();
        let out = self.trees[page.index()].key(&cfg, key, mods, now);
        if out.current_changed {
            self.current_item_changed(page);
            let tree = self.tree(page);
            if let Some(current) = tree.current() {
                self.reveal = Some((page, current, ScrollHint::EnsureVisible));
            }
        }
        out
    }

    /// The keyboard focus came to `page`'s tree by Tab: with no current row
    /// yet, the first becomes current, unselected (`focusInEvent`).
    pub fn focus_in(&mut self, page: Page) {
        if self.lock {
            return;
        }
        let cfg = page.view_config();
        if self.trees[page.index()].focus_in(&cfg) {
            self.current_item_changed(page);
        }
    }

    /// Page Up (`down` false) or Page Down on `page`'s tree
    /// (`QTreeView::moveCursor`): the row one visible height away, rows
    /// `row_height` high, becomes current; with Shift on a tree with
    /// extended selection the selection reaches it from the anchor, otherwise
    /// it is the only row selected.
    pub fn page_step(&mut self, page: Page, down: bool, shift: bool, row_height: f32) {
        if self.lock {
            return;
        }
        let tree = &self.trees[page.index()];
        let visible = tree.visible();
        let at = tree
            .current()
            .and_then(|c| visible.iter().position(|&r| r == c));
        let heights = vec![row_height; visible.len()];
        let viewport = self.tree_views[page.index()].0;
        let Some(to) = caspar_common::page_keys::target(
            caspar_common::page_keys::View::Tree,
            &heights,
            at,
            viewport,
            down,
        ) else {
            return;
        };
        let mods = item_view::Mods {
            shift,
            ..item_view::Mods::NONE
        };
        self.key(page, &Key::Page(to), mods, 0.0);
        self.reveal = Some((page, visible[to], ScrollHint::EnsureVisible));
    }

    /// A mouse press on `row` of `page`'s tree, before its click, double
    /// click or drag: remembers which rows the tree held then, and the
    /// entry pressed (what Qt's press made current at once).
    pub fn note_press(&mut self, page: Page, row: usize) {
        let tree = &self.trees[page.index()];
        let Some(entry) = tree.rows.get(row) else {
            return;
        };
        let press = Press {
            page,
            generation: tree.generation,
            entry: entry.clone(),
            made_current: tree.current() != Some(row),
            announced: false,
        };
        self.presses = [self.presses[1].take(), Some(press)];
    }

    /// Whether press `which` (0 the earlier, 1 the later) still points at
    /// the rows `page` shows: no refresh rebuilt the list since. A press
    /// never noted (a caller that drives the panel without the mouse)
    /// counts as current.
    pub(crate) fn press_current(&self, page: Page, which: usize) -> bool {
        match &self.presses[which] {
            Some(p) => p.page != page || p.generation == self.trees[page.index()].generation,
            None => true,
        }
    }

    /// Whether both presses of a double click were on `page`'s rows as they
    /// were before the same refresh: Qt ran the double click at the second
    /// press, before the list was rebuilt.
    pub(crate) fn presses_same_rows(&self, page: Page) -> bool {
        match (&self.presses[0], &self.presses[1]) {
            (Some(a), Some(b)) => a.page == page && b.page == page && a.generation == b.generation,
            _ => false,
        }
    }

    /// A press whose release, double click or drag came after a refresh:
    /// what Qt's press did before the list was rebuilt. The pressed entry
    /// became current (`currentItemChanged`), and with `double` the second
    /// press of a double click also added it (`itemDoubleClicked`). Nothing
    /// is selected afterwards: `clear()` dropped it.
    pub(crate) fn press_before_refresh(&mut self, double: bool) {
        if self.lock {
            return;
        }
        let Some(press) = self.presses[1].as_mut() else {
            return;
        };
        // Once per press, whatever egui reports after it (a drag, then no
        // click at the release).
        let announce = press.made_current && !std::mem::replace(&mut press.announced, true);
        let press = press.clone();
        if announce {
            self.announce_current(press.page, &press.entry);
        }
        if double {
            self.double_click_entry(press.page, &press.entry);
        }
    }

    /// `QAbstractItemView::scrollTo`: on its next frame, `page`'s tree
    /// scrolls so `row` (an index into its rows) is in view as `hint` asks.
    /// A row inside a collapsed category is not revealed.
    pub fn scroll_to(&mut self, page: Page, row: usize, hint: ScrollHint) {
        self.reveal = Some((page, row, hint));
    }

    /// `toggleExpandItem`: a click on a category opens or closes it and
    /// clears the Tools selection.
    fn toggle_expand_item(&mut self, row: usize) {
        let tree = &mut self.trees[Page::Tools.index()];
        if !tree.is_top_level(row) {
            return;
        }
        if let Some(expanded) = tree.expanded.get_mut(row) {
            *expanded = !*expanded;
        }
        tree.clear_selection();
    }

    /// `currentItemChanged`.
    fn current_item_changed(&mut self, page: Page) {
        let tree = self.tree(page);
        let Some(current) = tree.current() else {
            return;
        };
        let entry = tree.rows[current].clone();
        self.announce_current(page, &entry);
    }

    /// What `currentItemChanged` fires for `entry` becoming current.
    fn announce_current(&mut self, page: Page, entry: &Row) {
        if page == Page::Preset {
            self.vm.fire(LibraryEvent::ExportPresetMenu(true));
            return;
        }

        let model = entry.to_model();
        if page == Page::Data {
            return;
        }
        self.vm.fire(LibraryEvent::LibraryItemSelected(model));
    }

    /// `itemDoubleClicked`.
    pub fn double_click(&mut self, page: Page, row: usize) {
        if self.lock {
            return;
        }
        let Some(item) = self.tree(page).rows.get(row).cloned() else {
            return;
        };
        self.double_click_entry(page, &item);
    }

    /// `itemDoubleClicked` on `item`, a row of `page` (perhaps one a refresh
    /// has since removed).
    fn double_click_entry(&mut self, page: Page, item: &Row) {
        let event = match page {
            Page::Data => LibraryEvent::AddTemplateData {
                value: item.text(col::NAME).to_string(),
                stored_data: true,
            },
            Page::Preset => LibraryEvent::AddPresetItem(item.text(col::PRESET_VALUE).to_string()),
            Page::Tools | Page::Audio | Page::Still | Page::Template | Page::Movie => {
                LibraryEvent::AddRundownItem(item.to_model())
            }
        };
        self.vm.fire(event);
    }

    /// A right click on a row: an unselected row becomes the selection first,
    /// as a right press does in Qt.
    pub fn secondary_click(&mut self, page: Page, row: usize) {
        if self.lock || row >= self.tree(page).rows.len() {
            return;
        }
        self.focus = Some(page);
        let cfg = page.view_config();
        if self.trees[page.index()].right_press(row, Modifiers::NONE, &cfg) {
            self.current_item_changed(page);
        }
    }

    /// The context menu for the current page, or `None` when the original
    /// would show none: nothing selected, or a category selected on Tools.
    pub fn context_menu(&self, page: Page) -> Option<Vec<MenuEntry>> {
        if self.lock {
            return None;
        }
        let tree = self.tree(page);
        if tree.selection().is_empty() {
            return None;
        }
        use MenuAction::*;
        let entries = match page {
            Page::Tools => {
                if tree.selection().iter().any(|&r| tree.is_top_level(r)) {
                    return None;
                }
                vec![MenuEntry::Action(AddItem)]
            }
            Page::Audio | Page::Template | Page::Movie => vec![MenuEntry::Action(AddItem)],
            Page::Still => vec![
                MenuEntry::Action(AddImage),
                MenuEntry::Action(AddAsImageScroller),
            ],
            Page::Data => vec![MenuEntry::Action(AddStoredData)],
            Page::Preset => vec![
                MenuEntry::Action(AddItem),
                MenuEntry::Separator,
                MenuEntry::Action(Delete),
            ],
        };
        Some(entries)
    }

    /// A context menu entry chosen (`contextMenu*Triggered`).
    pub fn menu_action(&mut self, page: Page, action: MenuAction) {
        let tree = self.tree(page);
        let selected: Vec<Row> = tree.selected_rows().into_iter().cloned().collect();
        let mut events = Vec::new();

        match (page, action) {
            (Page::Tools | Page::Audio | Page::Template | Page::Movie, MenuAction::AddItem) => {
                events.extend(
                    selected
                        .iter()
                        .map(|r| LibraryEvent::AddRundownItem(r.to_model())),
                );
            }
            (Page::Still, MenuAction::AddImage) => {
                events.extend(
                    selected
                        .iter()
                        .map(|r| LibraryEvent::AddRundownItem(r.to_model())),
                );
            }
            (Page::Still, MenuAction::AddAsImageScroller) => {
                events.extend(selected.iter().map(|r| {
                    LibraryEvent::AddRundownItem(LibraryModel {
                        r#type: "IMAGESCROLLER".to_string(),
                        ..r.to_model()
                    })
                }));
            }
            (Page::Data, MenuAction::AddStoredData) => {
                events.extend(selected.iter().map(|r| LibraryEvent::AddTemplateData {
                    value: r.text(col::NAME).to_string(),
                    stored_data: true,
                }));
            }
            (Page::Preset, MenuAction::AddItem) => {
                events.extend(
                    selected.iter().map(|r| {
                        LibraryEvent::AddPresetItem(r.text(col::PRESET_VALUE).to_string())
                    }),
                );
            }
            (Page::Preset, MenuAction::Delete) => {
                self.remove_selected_presets();
            }
            _ => {}
        }

        for event in events {
            self.vm.fire(event);
        }
    }

    /// `PresetTreeBaseWidget::removeSelectedPresets`, from the menu or the
    /// Delete key.
    pub fn remove_selected_presets(&mut self) {
        let ids: Vec<i32> = self
            .tree(Page::Preset)
            .selected_rows()
            .iter()
            .map(|r| rows::to_int(r.text(col::ID)))
            .collect();
        for id in ids {
            self.vm.delete_preset(id);
        }
        self.vm.fire(LibraryEvent::PresetChanged);
    }

    /// The Delete key in a tree. Only Presets act on it.
    pub fn delete_key(&mut self, page: Page) {
        if self.lock || page != Page::Preset {
            return;
        }
        self.remove_selected_presets();
    }

    /// What a drag starting on `row` carries. An unselected row becomes the
    /// selection first, as the press that starts a drag selects it in Qt.
    /// `None` while locked or when there is nothing to drag.
    pub fn start_drag(&mut self, page: Page, row: usize) -> Option<LibraryDrag> {
        if self.lock || row >= self.tree(page).rows.len() {
            return None;
        }
        if !self.tree(page).is_selected(row) {
            // The press, without the click that follows only a release.
            self.focus = Some(page);
            let cfg = page.view_config();
            if self.trees[page.index()].press(row, &cfg) {
                self.current_item_changed(page);
            }
        }
        let tree = self.tree(page);
        let selected = tree.selected_rows();
        match page {
            Page::Preset => selected.first().map(|r| drag::preset_item(r)),
            Page::Data => selected.first().map(|r| drag::data_item(r)),
            Page::Tools | Page::Audio | Page::Still | Page::Template | Page::Movie => {
                if selected.is_empty() {
                    None
                } else {
                    Some(drag::library_items(page.tree_name(), &selected))
                }
            }
        }
    }
}
