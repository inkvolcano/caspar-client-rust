//! `RundownWidget`: the panes, their tabs, the focus, the dropdown menu's
//! state and every slot the original connects to the `EventManager`.
//!
//! The original is driven by Qt signals that call each other directly. Here
//! [`Workspace::handle_event`] is the slots, and every event the original
//! fired is applied to the workspace itself at once (as a direct connection
//! would) and then handed out as [`Out::Fire`] for everybody else. Events the
//! workspace gives out must therefore not be fed back into `handle_event`.

use std::collections::BTreeMap;

use caspar_common::global::rundown::{DEFAULT_NAME, MAX_NUMBER_OF_RUNDONWS};
use caspar_core::events::{
    ActiveRundownChangedEvent, AllowRemoteTriggeringEvent, CloseRundownEvent, CompactViewEvent,
    CopyItemPropertiesEvent, EmptyRundownEvent, InsertRepositoryChangesEvent, LockRundownEvent,
    MarkAllItemsAsUnusedEvent, MarkAllItemsAsUsedEvent, MarkItemAsUnusedEvent, MarkItemAsUsedEvent,
    NewRundownEvent, NewRundownMenuEvent, OpenRundownEvent, OpenRundownFromUrlEvent,
    OpenRundownFromUrlMenuEvent, OpenRundownMenuEvent, PasteItemPropertiesEvent,
    ReloadRundownEvent, ReloadRundownMenuEvent, RepositoryRundownEvent, SaveAsMenuEvent,
    SaveAsPresetMenuEvent, SaveMenuEvent, SaveRundownEvent, StatusbarEvent,
};
use caspar_core::Event;
use caspar_rundown::{Effect, ItemId, PlayoutType, Rundown, RundownCommand, TriggerBanks};

use crate::clipboard::{CopyState, SystemClipboard};
use crate::codec::XmlCodec;
use crate::gateways::FocusJump;
use crate::search::SearchState;
use crate::tab::{Tab, TabId};
use crate::tabbar::{Changed, TabBar};

/// What a locked rundown's tab text starts with: a padlock and a space.
pub const LOCK_PREFIX: &str = "\u{1F512} ";

/// One side of the split view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PaneId {
    /// `tabWidgetRundown`: always there.
    Primary,
    /// `tabWidgetRundownSecondary`: there while the view is split.
    Secondary,
}

impl PaneId {
    /// `otherPane`.
    pub fn other(self) -> PaneId {
        match self {
            PaneId::Primary => PaneId::Secondary,
            PaneId::Secondary => PaneId::Primary,
        }
    }

    /// The name a tab drag carries in `application/rundown-tab`.
    pub fn mime_name(self) -> &'static str {
        match self {
            PaneId::Primary => "primary",
            PaneId::Secondary => "secondary",
        }
    }
}

/// `Qt::Orientation` of the splitter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    /// Side by side.
    Horizontal,
    /// One above the other.
    Vertical,
}

/// The keys the pane switch looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrowKey {
    /// `Qt::Key_Left`.
    Left,
    /// `Qt::Key_Right`.
    Right,
}

/// The dropdown menu's actions: which are enabled, checked and shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuState {
    /// New Rundown is enabled.
    pub new_rundown_enabled: bool,
    /// Open Rundown is enabled.
    pub open_rundown_enabled: bool,
    /// Open Rundown from URL is enabled.
    pub open_rundown_from_url_enabled: bool,
    /// Save is enabled.
    pub save_enabled: bool,
    /// Save As is enabled.
    pub save_as_enabled: bool,
    /// Compact View is checked.
    pub compact_view_checked: bool,
    /// Allow Remote Triggering is enabled.
    pub allow_remote_triggering_enabled: bool,
    /// Allow Remote Triggering is checked.
    pub allow_remote_triggering_checked: bool,
    /// Lock Rundown is checked.
    pub lock_rundown_checked: bool,
    /// Insert Repository Changes is enabled.
    pub insert_repository_changes_enabled: bool,
    /// Reload Rundown is enabled.
    pub reload_rundown_enabled: bool,
    /// Split Horizontal and Split Vertical are shown while there is no split.
    pub split_visible: bool,
    /// Close Split is shown while there is one.
    pub close_split_visible: bool,
}

impl Default for MenuState {
    fn default() -> Self {
        MenuState {
            new_rundown_enabled: true,
            open_rundown_enabled: true,
            open_rundown_from_url_enabled: true,
            save_enabled: true,
            save_as_enabled: true,
            compact_view_checked: false,
            allow_remote_triggering_enabled: true,
            allow_remote_triggering_checked: false,
            lock_rundown_checked: false,
            insert_repository_changes_enabled: false,
            reload_rundown_enabled: true,
            split_visible: true,
            close_split_visible: false,
        }
    }
}

/// What the workspace asks of, or tells, the rest of the client, in the
/// order the original made the calls.
#[derive(Clone, Debug, PartialEq)]
pub enum Out {
    /// An `EventManager` event. The workspace has already acted on it; fire
    /// it on the bus for everybody else and do not hand it back.
    Fire(Event),
    /// `RundownItemSelectedEvent` for a tab's current row, which the
    /// original fires when a tab is activated and when it is deactivated.
    /// The host builds the event from the row's command.
    ItemSelected {
        /// The tab.
        tab: TabId,
        /// The tab's current row.
        item: ItemId,
        /// Whether the tab was being activated (`setSelected(active)`).
        active: bool,
    },
    /// `QFileDialog::getOpenFileName(this, "Open Rundown", ...,
    /// "Rundown (*.xml)")`: ask for a file and call
    /// [`Workspace::open_rundown`] with it.
    ChooseRundownFile,
    /// `RundownTreeWidget::openRundown(path)` on a tab: read the file into
    /// it. `reload` is set when Reload Rundown asked.
    OpenFile {
        /// The tab.
        tab: TabId,
        /// The file to read.
        path: String,
        /// Whether Reload Rundown asked.
        reload: bool,
    },
    /// `OpenRundownFromUrlDialog`: show it and call
    /// [`Workspace::open_from_url_accepted`] with its path when accepted.
    ShowOpenFromUrlDialog,
    /// `RundownTreeWidget::openRundownFromUrl`: connect the repository
    /// device for the URL's host, download the URL and call
    /// [`Workspace::finish_open_from_url`].
    OpenUrl {
        /// The tab.
        tab: TabId,
        /// The rundown's URL.
        url: String,
    },
    /// `doOpenRundownFromUrl` is done: the text that was downloaded, for the
    /// change hash and the hard-out time.
    OpenedFromUrl {
        /// The tab.
        tab: TabId,
        /// The text that was downloaded.
        data: String,
    },
    /// `RundownTreeWidget::saveRundown(saveAs)` on a tab.
    Save {
        /// The tab.
        tab: TabId,
        /// Save As rather than Save.
        save_as: bool,
    },
    /// A tab is about to close. Ask to save it if it has unsaved changes,
    /// then call [`Workspace::finish_close`], or do nothing on Cancel.
    CloseRequested {
        /// The tab.
        tab: TabId,
    },
    /// The tab is gone; forget what was kept for it.
    Closed {
        /// The tab.
        tab: TabId,
    },
    /// `PresetDialog`: ask for a name and call
    /// [`Workspace::finish_save_as_preset`].
    ShowPresetDialog {
        /// The tab.
        tab: TabId,
    },
    /// `treeWidgetRundown->setFocus()`: keyboard focus goes to this tab's
    /// rows.
    FocusTree {
        /// The tab.
        tab: TabId,
    },
    /// An effect of a tab's rundown that the workspace does not answer
    /// itself.
    Rundown {
        /// The tab whose rundown reported it.
        tab: TabId,
        /// What the rundown reported.
        effect: Effect,
    },
}

/// All open rundowns.
pub struct Workspace<C: RundownCommand> {
    pub(crate) tabs: BTreeMap<TabId, Tab<C>>,
    pub(crate) primary: TabBar,
    pub(crate) secondary: Option<TabBar>,
    orientation: Orientation,
    pub(crate) focused: PaneId,
    menu: MenuState,
    user_override_lock: bool,
    undo_active: Option<TabId>,
    last_arrow_key: Option<ArrowKey>,
    last_arrow_time: Option<u64>,
    pub(crate) out: Vec<Out>,
    pub(crate) cross_tab: Vec<(TabId, Effect)>,
    pub(crate) deferred: Vec<FocusJump>,
    next_tab: u64,
    banks: TriggerBanks,
    pub(crate) codec: Box<dyn XmlCodec<C>>,
    pub(crate) clipboard: Box<dyn SystemClipboard>,
    pub(crate) copy_state: CopyState<C>,
    pub(crate) search: SearchState,
}

impl<C: RundownCommand> Workspace<C> {
    /// The `RundownWidget` constructor: one pane with one empty rundown,
    /// active. `banks` is the window's trigger bank table.
    pub fn new(
        codec: Box<dyn XmlCodec<C>>,
        clipboard: Box<dyn SystemClipboard>,
        banks: TriggerBanks,
    ) -> Self {
        let mut workspace = Workspace {
            tabs: BTreeMap::new(),
            primary: TabBar::new(),
            secondary: None,
            orientation: Orientation::Horizontal,
            focused: PaneId::Primary,
            menu: MenuState::default(),
            user_override_lock: false,
            undo_active: None,
            last_arrow_key: None,
            last_arrow_time: None,
            out: Vec::new(),
            cross_tab: Vec::new(),
            deferred: Vec::new(),
            next_tab: 1,
            banks,
            codec,
            clipboard,
            copy_state: CopyState::default(),
            search: SearchState::default(),
        };
        let tab = workspace.create_tab();
        let index = workspace.add_tab(PaneId::Primary, tab);
        workspace.tab_mut_or_panic(tab).tooltip = DEFAULT_NAME.to_string();
        workspace.set_current_index(PaneId::Primary, index as i64);
        workspace
    }

    // ----- reading -----

    /// Whether [`Workspace::take_out`] has anything to give.
    pub fn has_out(&self) -> bool {
        !self.out.is_empty()
    }

    /// The id of the last gateway into another tab still waiting for
    /// [`Workspace::pump`], if any: a rundown reached it outside the on-air
    /// layer (a GPI pulse, an edit) and its effects were collected.
    pub fn pending_gateway(&self) -> Option<&str> {
        self.cross_tab
            .iter()
            .rev()
            .find_map(|(_, effect)| match effect {
                Effect::CrossTabGateway { gateway_id, .. }
                | Effect::CrossTabGatewayRelay { gateway_id, .. }
                | Effect::CrossTabFocusGateway { gateway_id, .. } => Some(gateway_id.as_str()),
                _ => None,
            })
    }

    /// Everything asked of the outside since the last call, oldest first.
    pub fn take_out(&mut self) -> Vec<Out> {
        std::mem::take(&mut self.out)
    }

    /// The clipboard the rundowns copy to and paste from
    /// (`QApplication::clipboard()`), for the window's other panels.
    pub fn clipboard(&mut self) -> &mut dyn SystemClipboard {
        self.clipboard.as_mut()
    }

    /// The text on [`Workspace::clipboard`].
    pub fn clipboard_text(&self) -> String {
        self.clipboard.text()
    }

    /// The tabs of a pane, in tab order. Empty for a pane that is not there.
    pub fn pane_tabs(&self, pane: PaneId) -> &[TabId] {
        self.bar(pane).map(TabBar::tabs).unwrap_or(&[])
    }

    /// `currentIndex()` of a pane.
    pub fn current_index(&self, pane: PaneId) -> Option<usize> {
        self.bar(pane).and_then(TabBar::current_index)
    }

    /// `currentWidget()` of a pane.
    pub fn current_tab(&self, pane: PaneId) -> Option<TabId> {
        self.bar(pane).and_then(TabBar::current)
    }

    /// Every tab: the primary pane's in tab order, then the secondary's.
    /// This is the order the original walks them in for auto-save, the
    /// unsaved-changes check at quit, gateways and search.
    pub fn tab_order(&self) -> Vec<TabId> {
        let mut order = self.primary.tabs().to_vec();
        if let Some(secondary) = &self.secondary {
            order.extend_from_slice(secondary.tabs());
        }
        order
    }

    /// Every tab with its rundown, in [`Workspace::tab_order`].
    pub fn tabs(&self) -> impl Iterator<Item = &Tab<C>> {
        self.tab_order()
            .into_iter()
            .filter_map(move |id| self.tabs.get(&id))
    }

    /// The tab with this id, if it is open.
    pub fn tab(&self, tab: TabId) -> Option<&Tab<C>> {
        self.tabs.get(&tab)
    }

    /// Every tab, for changing all rundowns at once (clone groups, remote
    /// triggers). In no particular order: see [`Workspace::tab_order`].
    pub fn tabs_mut(&mut self) -> impl Iterator<Item = &mut Tab<C>> {
        self.tabs.values_mut()
    }

    /// The tab with this id, to change it.
    pub fn tab_mut(&mut self, tab: TabId) -> Option<&mut Tab<C>> {
        self.tabs.get_mut(&tab)
    }

    /// Where a tab is: its pane and index.
    pub fn locate(&self, tab: TabId) -> Option<(PaneId, usize)> {
        if let Some(index) = self.primary.index_of(tab) {
            return Some((PaneId::Primary, index));
        }
        let index = self.secondary.as_ref()?.index_of(tab)?;
        Some((PaneId::Secondary, index))
    }

    /// `totalTabCount`.
    pub fn total_tab_count(&self) -> usize {
        self.primary.count() + self.secondary.as_ref().map_or(0, TabBar::count)
    }

    /// `splitViewActive`.
    pub fn is_split(&self) -> bool {
        self.secondary.is_some()
    }

    /// The splitter's direction while split.
    pub fn split(&self) -> Option<Orientation> {
        self.secondary.as_ref().map(|_| self.orientation)
    }

    /// `focusedTabWidget`.
    pub fn focused_pane(&self) -> PaneId {
        self.focused
    }

    /// `activeTreeWidget`: the current tab of the focused pane.
    pub fn active_tab(&self) -> Option<TabId> {
        self.current_tab(self.focused)
    }

    /// The tabs whose rundown is active. One, except where the original
    /// leaves none.
    pub fn active_tabs(&self) -> Vec<TabId> {
        self.tab_order()
            .into_iter()
            .filter(|id| self.tabs.get(id).is_some_and(|tab| tab.active))
            .collect()
    }

    /// The tab whose undo stack Edit > Undo and Redo act on
    /// (`QUndoGroup::activeStack`).
    pub fn undo_tab(&self) -> Option<TabId> {
        self.undo_active
    }

    /// The dropdown menu's state.
    pub fn menu(&self) -> MenuState {
        MenuState {
            split_visible: !self.is_split(),
            close_split_visible: self.is_split(),
            ..self.menu
        }
    }

    // ----- plumbing -----

    pub(crate) fn bar(&self, pane: PaneId) -> Option<&TabBar> {
        match pane {
            PaneId::Primary => Some(&self.primary),
            PaneId::Secondary => self.secondary.as_ref(),
        }
    }

    pub(crate) fn bar_mut(&mut self, pane: PaneId) -> Option<&mut TabBar> {
        match pane {
            PaneId::Primary => Some(&mut self.primary),
            PaneId::Secondary => self.secondary.as_mut(),
        }
    }

    fn tab_mut_or_panic(&mut self, tab: TabId) -> &mut Tab<C> {
        self.tabs.get_mut(&tab).expect("a tab that was just made")
    }

    /// Fires an event: the workspace's own slots first, then everybody else.
    pub(crate) fn fire(&mut self, event: impl Into<Event>) {
        let event = event.into();
        self.out.push(Out::Fire(event.clone()));
        self.handle_event(&event);
    }

    /// `new RundownTreeWidget` + `connectRundownTreeSignals`: the new
    /// rundown's undo stack becomes the active one.
    fn create_tab(&mut self) -> TabId {
        let id = TabId(self.next_tab);
        self.next_tab += 1;
        self.tabs
            .insert(id, Tab::new(id, Rundown::new(self.banks.clone())));
        self.undo_active = Some(id);
        id
    }

    fn add_tab(&mut self, pane: PaneId, tab: TabId) -> usize {
        let Some(bar) = self.bar_mut(pane) else {
            return 0;
        };
        let (index, changed) = bar.add(tab);
        self.changed(pane, changed);
        index
    }

    fn remove_tab(&mut self, pane: PaneId, index: usize) {
        let Some(bar) = self.bar_mut(pane) else {
            return;
        };
        let changed = bar.remove(index);
        self.changed(pane, changed);
    }

    pub(crate) fn set_current_index(&mut self, pane: PaneId, index: i64) {
        let Some(bar) = self.bar_mut(pane) else {
            return;
        };
        let changed = bar.set_current(index);
        self.changed(pane, changed);
    }

    fn changed(&mut self, pane: PaneId, changed: Changed) {
        if let Changed::To(index) = changed {
            self.on_current_changed(pane, index);
        }
    }

    /// The `currentChanged` handler of `setupTabWidget`.
    fn on_current_changed(&mut self, pane: PaneId, index: usize) {
        // Deactivate all tabs in this pane.
        for tab in self.pane_tabs(pane).to_vec() {
            self.set_active(tab, false);
        }
        // Only activate if this is the focused pane.
        if pane != self.focused {
            return;
        }
        let Some(tab) = self.bar(pane).and_then(|bar| bar.tab(index)) else {
            return;
        };
        self.set_active(tab, true);
        self.undo_active = Some(tab);
        self.sync_checks(tab);
    }

    /// The menu's check marks follow the tab, without firing anything
    /// (`blockSignals`).
    fn sync_checks(&mut self, tab: TabId) {
        if let Some(tab) = self.tabs.get(&tab) {
            self.menu.allow_remote_triggering_checked = tab.rundown.allow_remote_triggering();
            self.menu.lock_rundown_checked = tab.rundown.is_locked();
        }
    }

    /// `RundownTreeWidget::setActive`.
    pub(crate) fn set_active(&mut self, id: TabId, active: bool) {
        let Some(tab) = self.tabs.get_mut(&id) else {
            return;
        };
        tab.active = active;
        if active {
            let allow = tab.rundown.allow_remote_triggering();
            let repository = tab.repository_rundown;
            let path = tab.active_rundown.clone();
            self.fire(AllowRemoteTriggeringEvent::new(allow));
            self.fire(RepositoryRundownEvent::new(repository));
            self.fire(ActiveRundownChangedEvent::new(path));
        }

        let Some(tab) = self.tabs.get_mut(&id) else {
            return;
        };
        let current = tab.rundown.current();
        // Only the focused pane shows a selection: it is cleared when the
        // rundown stops being active and the current row is selected again
        // when it becomes active.
        if active {
            if let Some(current) = current {
                let mut selected = tab.rundown.selected().to_vec();
                if !selected.contains(&current) {
                    selected.push(current);
                }
                tab.rundown.select(Some(current), &selected);
            }
        } else {
            tab.rundown.select(current, &[]);
        }

        match current {
            Some(item) => {
                self.out.push(Out::ItemSelected {
                    tab: id,
                    item,
                    active,
                });
                self.fire(SaveAsPresetMenuEvent::new(true));
            }
            // Empty rundown.
            None => {
                self.fire(EmptyRundownEvent::new());
                self.fire(SaveAsPresetMenuEvent::new(false));
            }
        }
    }

    fn at_limit(&self) -> bool {
        self.total_tab_count() as i64 == i64::from(MAX_NUMBER_OF_RUNDONWS)
    }

    fn fire_open_menus(&mut self, enabled: bool) {
        self.fire(NewRundownMenuEvent::new(enabled));
        self.fire(OpenRundownMenuEvent::new(enabled));
        self.fire(OpenRundownFromUrlMenuEvent::new(enabled));
    }

    // ----- the slots -----

    /// An `EventManager` event fired by somebody else: the slots
    /// `RundownWidget` and each `RundownTreeWidget` connect.
    pub fn handle_event(&mut self, event: &Event) {
        if !Self::handles(event) {
            return;
        }
        match event {
            Event::NewRundown(_) => self.new_rundown(),
            Event::OpenRundown(e) => self.open_rundown(&e.path),
            Event::OpenRundownFromUrl(e) => self.open_rundown_from_url(&e.path),
            Event::CloseRundown(_) => self.close_rundown(),
            Event::DeleteRundown(e) => {
                if let Ok(index) = usize::try_from(e.index) {
                    self.delete_tab_from_pane(self.focused, index);
                }
            }
            Event::SaveRundown(e) => {
                if let Some(tab) = self.active_tab() {
                    self.out.push(Out::Save {
                        tab,
                        save_as: e.save_as,
                    });
                }
            }
            Event::ReloadRundown(_) => self.reload_rundown(),
            Event::ActiveRundownChanged(e) => self.active_rundown_changed(&e.path),
            Event::CompactView(e) => self.compact_view(e.enabled),
            Event::AllowRemoteTriggering(e) => self.allow_remote_triggering(e.enabled),
            Event::LockRundown(e) => {
                self.menu.lock_rundown_checked = e.locked;
                self.lock_rundown(e.locked);
            }
            Event::RepositoryRundown(e) => self.repository_rundown(e.repository_rundown),
            Event::NewRundownMenu(e) => self.menu.new_rundown_enabled = e.enabled,
            Event::OpenRundownMenu(e) => self.menu.open_rundown_enabled = e.enabled,
            Event::OpenRundownFromUrlMenu(e) => self.menu.open_rundown_from_url_enabled = e.enabled,
            Event::ReloadRundownMenu(e) => self.menu.reload_rundown_enabled = e.enabled,
            Event::MarkItemAsUsed(_) => self.with_focused_rundown(|r| r.set_used(true)),
            Event::MarkItemAsUnused(_) => self.with_focused_rundown(|r| r.set_used(false)),
            Event::MarkAllItemsAsUsed(_) => self.with_focused_rundown(|r| r.set_all_used(true)),
            Event::MarkAllItemsAsUnused(_) => self.with_focused_rundown(|r| r.set_all_used(false)),
            Event::CopyItemProperties(_) => {
                for tab in self.active_tabs() {
                    self.copy_item_properties(tab);
                }
            }
            Event::PasteItemProperties(e) => {
                for tab in self.active_tabs() {
                    self.paste_item_properties(tab, e.no_data);
                }
            }
            Event::InsertRepositoryChanges(_) => {
                for tab in self.active_tabs() {
                    if let Some(tab) = self.tabs.get_mut(&tab) {
                        tab.rundown.apply_repository_changes();
                    }
                    self.drain_effects(tab);
                }
            }
            Event::SaveAsPreset(_) => {
                for tab in self.active_tabs() {
                    self.save_as_preset(tab);
                }
            }
            Event::AddPresetItem(e) => {
                for tab in self.active_tabs() {
                    self.insert_preset_item(tab, &e.preset);
                }
            }
            _ => {}
        }
    }

    /// Whether [`Workspace::handle_event`] acts on `event`. The rest of the
    /// bus (the Library's filter and media events, and so on) passes the
    /// rundowns by, so a host need not look at their rows again for it.
    pub fn handles(event: &Event) -> bool {
        matches!(
            event,
            Event::NewRundown(_)
                | Event::OpenRundown(_)
                | Event::OpenRundownFromUrl(_)
                | Event::CloseRundown(_)
                | Event::DeleteRundown(_)
                | Event::SaveRundown(_)
                | Event::ReloadRundown(_)
                | Event::ActiveRundownChanged(_)
                | Event::CompactView(_)
                | Event::AllowRemoteTriggering(_)
                | Event::LockRundown(_)
                | Event::RepositoryRundown(_)
                | Event::NewRundownMenu(_)
                | Event::OpenRundownMenu(_)
                | Event::OpenRundownFromUrlMenu(_)
                | Event::ReloadRundownMenu(_)
                | Event::MarkItemAsUsed(_)
                | Event::MarkItemAsUnused(_)
                | Event::MarkAllItemsAsUsed(_)
                | Event::MarkAllItemsAsUnused(_)
                | Event::CopyItemProperties(_)
                | Event::PasteItemProperties(_)
                | Event::InsertRepositoryChanges(_)
                | Event::SaveAsPreset(_)
                | Event::AddPresetItem(_)
        )
    }

    fn with_focused_rundown(&mut self, f: impl FnOnce(&mut Rundown<C>)) {
        if let Some(tab) = self.active_tab().and_then(|id| self.tabs.get_mut(&id)) {
            f(&mut tab.rundown);
        }
    }

    /// `newRundown`: a new, empty rundown in the focused pane.
    fn new_rundown(&mut self) {
        let tab = self.create_tab();
        let pane = self.focused;
        let index = self.add_tab(pane, tab);
        self.set_current_index(pane, index as i64);

        if self.at_limit() {
            self.fire_open_menus(false);
        }
    }

    /// `openRundown`: with no path, ask for a file ([`Out::ChooseRundownFile`]);
    /// with one, a new tab in the focused pane that the file is read into
    /// ([`Out::OpenFile`]).
    pub fn open_rundown(&mut self, path: &str) {
        if path.is_empty() {
            self.out.push(Out::ChooseRundownFile);
            return;
        }
        let tab = self.open_tab(path);
        self.out.push(Out::OpenFile {
            tab,
            path: path.to_string(),
            reload: false,
        });
        if self.at_limit() {
            self.fire_open_menus(false);
        }
    }

    /// The part `openRundown` and `openRundownFromUrl` share: the tab is
    /// made under the default name with the path as its tooltip, becomes
    /// current, and is then renamed after the path.
    fn open_tab(&mut self, path: &str) -> TabId {
        let tab = self.create_tab();
        let pane = self.focused;
        let index = self.add_tab(pane, tab);
        self.tab_mut_or_panic(tab).tooltip = path.to_string();
        self.set_current_index(pane, index as i64);
        self.fire(ActiveRundownChangedEvent::new(path));
        tab
    }

    /// `openRundownFromUrl(const OpenRundownFromUrlEvent&)`. The dialog is
    /// shown for an event without a path. An event that carries a path opens
    /// nothing: the original never reads it (nothing fires one).
    fn open_rundown_from_url(&mut self, path: &str) {
        if path.is_empty() {
            self.out.push(Out::ShowOpenFromUrlDialog);
        }
    }

    /// The Open Rundown from repository dialog was accepted with this path
    /// (`dialog->getPath()`, empty when no row was selected).
    pub fn open_from_url_accepted(&mut self, path: &str) {
        if path.is_empty() {
            return;
        }
        let tab = self.open_tab(path);
        self.begin_open_from_url(tab, path);
        if self.at_limit() {
            self.fire_open_menus(false);
        }
    }

    /// `RundownTreeWidget::openRundownFromUrl`.
    fn begin_open_from_url(&mut self, tab: TabId, url: &str) {
        self.fire(StatusbarEvent::new("Opening rundown..."));
        self.fire(ReloadRundownMenuEvent::new(false));
        tracing::debug!("Open rundown from url {url}");
        if let Some(tab) = self.tabs.get_mut(&tab) {
            tab.active_rundown = url.to_string();
        }
        self.out.push(Out::OpenUrl {
            tab,
            url: url.to_string(),
        });
    }

    /// `doOpenRundownFromUrl`: the download for a tab has arrived. A tab
    /// that was closed meanwhile is skipped.
    pub fn finish_open_from_url(&mut self, tab: TabId, data: &str) {
        let Some(entry) = self.tabs.get_mut(&tab) else {
            return;
        };
        entry.repository_rundown = true;

        // The paste itself is not marked as a repository paste, as in the
        // original: the rundown is locked when it next becomes active.
        let _ = self.paste_xml(tab, data, false, true);

        if let Some(entry) = self.tabs.get_mut(&tab) {
            entry.select_first();
        }
        self.out.push(Out::FocusTree { tab });
        self.out.push(Out::OpenedFromUrl {
            tab,
            data: data.to_string(),
        });

        self.fire(SaveMenuEvent::new(false));
        self.fire(SaveAsMenuEvent::new(false));
        self.fire(ReloadRundownMenuEvent::new(true));
        self.fire(StatusbarEvent::new(""));
    }

    /// `reloadRundown(const ReloadRundownEvent&)` and
    /// `RundownTreeWidget::reloadRundown`.
    fn reload_rundown(&mut self) {
        self.fire(StatusbarEvent::new("Reloading rundown..."));

        if let Some(id) = self.active_tab() {
            let reload = self
                .tabs
                .get(&id)
                .filter(|tab| tab.active_rundown != DEFAULT_NAME)
                .map(|tab| (tab.repository_rundown, tab.active_rundown.clone()));
            if let Some((repository, path)) = reload {
                if let Some(tab) = self.tabs.get_mut(&id) {
                    tab.rundown.remove_all_items();
                }
                self.drain_effects(id);
                if repository {
                    self.begin_open_from_url(id, &path);
                } else {
                    self.out.push(Out::OpenFile {
                        tab: id,
                        path,
                        reload: true,
                    });
                }
            }
        }

        self.fire(StatusbarEvent::new(""));
    }

    /// `activeRundownChanged`: the focused pane's current tab is named after
    /// the path: a URL's last segment, or a file's base name.
    fn active_rundown_changed(&mut self, path: &str) {
        let mut text = if path.starts_with("http") {
            path.rsplit('/').next().unwrap_or_default().to_string()
        } else {
            qtcompat::file_info::base_name(path).to_string()
        };
        let Some(tab) = self.active_tab().and_then(|id| self.tabs.get_mut(&id)) else {
            return;
        };
        // Preserve lock prefix if the tab is locked.
        if tab.rundown.is_locked() {
            text.insert_str(0, LOCK_PREFIX);
        }
        tab.text = text;
    }

    /// `compactView(const CompactViewEvent&)` of the widget and of each
    /// tree. The active rundown's view is toggled, whatever the event says,
    /// and not at all while it has no rows.
    fn compact_view(&mut self, enabled: bool) {
        self.menu.compact_view_checked = enabled;
        for tab in self.tabs.values_mut() {
            if tab.active && !tab.is_empty() {
                tab.compact_view = !tab.compact_view;
            }
        }
    }

    /// `allowRemoteTriggering(const AllowRemoteTriggeringEvent&)` of the
    /// widget (check mark, tab icon) and of each active tree (its switch).
    fn allow_remote_triggering(&mut self, enabled: bool) {
        self.menu.allow_remote_triggering_checked = enabled;
        if let Some(tab) = self.active_tab().and_then(|id| self.tabs.get_mut(&id)) {
            tab.remote_triggering_icon = enabled;
        }
        for tab in self.tabs.values_mut() {
            if tab.active {
                tab.rundown.set_allow_remote_triggering(enabled);
            }
        }
    }

    /// `repositoryRundown(const RepositoryRundownEvent&)`.
    fn repository_rundown(&mut self, repository: bool) {
        self.menu.save_enabled = !repository;
        self.menu.save_as_enabled = !repository;
        self.menu.allow_remote_triggering_enabled = !repository;
        self.menu.insert_repository_changes_enabled = repository;

        // Auto-lock repository rundowns, unless user has manually overridden.
        if repository && !self.user_override_lock {
            self.menu.lock_rundown_checked = true;
            self.lock_rundown(true);
            // Reset: auto-lock shouldn't set the override flag.
            self.user_override_lock = false;
        }
    }

    /// `lockRundown(bool)`: the focused pane's current rundown, and the
    /// padlock in its tab text.
    fn lock_rundown(&mut self, locked: bool) {
        let Some(tab) = self.active_tab().and_then(|id| self.tabs.get_mut(&id)) else {
            return;
        };
        tab.rundown.set_locked(locked);
        // User explicitly toggled: override auto-lock.
        self.user_override_lock = true;

        let mut text = tab.text.replace(LOCK_PREFIX, "");
        if locked {
            text.insert_str(0, LOCK_PREFIX);
        }
        tab.text = text;
    }

    /// `closeRundown`: Close Rundown closes the focused pane's current tab;
    /// the last tab of a pane closes the split instead, and the last tab of
    /// all stays.
    fn close_rundown(&mut self) {
        if self.total_tab_count() > 1 {
            let count = self.bar(self.focused).map_or(0, TabBar::count);
            if count <= 1 && self.is_split() {
                self.close_split_view();
                return;
            }
            if let Some(index) = self.current_index(self.focused) {
                self.delete_tab_from_pane(self.focused, index);
            }
        }
    }

    /// The first half of `deleteTabFromPane`: the host is asked to settle
    /// unsaved changes ([`Out::CloseRequested`]).
    fn delete_tab_from_pane(&mut self, pane: PaneId, index: usize) {
        let Some(tab) = self.bar(pane).and_then(|bar| bar.tab(index)) else {
            return;
        };
        self.out.push(Out::CloseRequested { tab });
    }

    /// The second half of `deleteTabFromPane`, once the rundown was saved or
    /// knowingly abandoned: the tab is deleted and the New and Open entries
    /// are enabled again.
    ///
    /// The last tab of all stays, as `tabCloseRequested` and `closeRundown`
    /// keep it: two close requests answered one after the other (two tabs,
    /// both asked about before either prompt was answered) would otherwise
    /// leave a window with no rundown, which everything that plays rows
    /// expects to have.
    pub fn finish_close(&mut self, tab: TabId) {
        let Some((pane, index)) = self.locate(tab) else {
            return;
        };
        if self.total_tab_count() <= 1 {
            return;
        }
        self.remove_tab(pane, index);
        // A pane is never left empty: the original closes the split instead
        // of a pane's last tab (`closeRundown`, `tabCloseRequested`), and a
        // close that reaches here some other way (a prompt answered for that
        // tab) ends the split the same way.
        if self.is_split() && self.bar(pane).map_or(0, TabBar::count) == 0 {
            self.close_split_view();
        }
        if let Some(mut closed) = self.tabs.remove(&tab) {
            // The rows go with the widget: their trigger banks are free again.
            closed.rundown.remove_all_items();
            for effect in closed.rundown.take_effects() {
                if matches!(effect, Effect::BankAssignmentChanged { .. }) {
                    self.out.push(Out::Rundown { tab, effect });
                }
            }
        }
        // The undo stack went with it.
        if self.undo_active == Some(tab) {
            self.undo_active = None;
        }
        self.out.push(Out::Closed { tab });

        if self.total_tab_count() as i64 <= i64::from(MAX_NUMBER_OF_RUNDONWS) {
            self.fire_open_menus(true);
        }
    }

    // ----- the dropdown menu and the tab bars -----

    /// New Rundown.
    pub fn create_new_rundown(&mut self) {
        self.fire(NewRundownEvent::new());
    }

    /// Open Rundown...
    pub fn open_rundown_from_disk(&mut self) {
        self.fire(OpenRundownEvent::default());
    }

    /// Open Rundown from repository...
    pub fn open_rundown_from_repo(&mut self) {
        self.fire(OpenRundownFromUrlEvent::default());
    }

    /// Save and Save As...
    pub fn save_rundown_to_disk(&mut self, save_as: bool) {
        self.fire(SaveRundownEvent::new(save_as));
    }

    /// Mark Item > As Used / As Unused.
    pub fn mark_item_as_used(&mut self, used: bool) {
        if used {
            self.fire(MarkItemAsUsedEvent::new());
        } else {
            self.fire(MarkItemAsUnusedEvent::new());
        }
    }

    /// Mark Item > All as Used / All as Unused.
    pub fn mark_all_items_as_used(&mut self, used: bool) {
        if used {
            self.fire(MarkAllItemsAsUsedEvent::new());
        } else {
            self.fire(MarkAllItemsAsUnusedEvent::new());
        }
    }

    /// Copy Item Properties.
    pub fn copy_item_properties_menu(&mut self) {
        self.fire(CopyItemPropertiesEvent::new());
    }

    /// Paste Item Properties, and (No Data).
    pub fn paste_item_properties_menu(&mut self, no_data: bool) {
        self.fire(PasteItemPropertiesEvent::new(no_data));
    }

    /// The Compact View entry was toggled.
    pub fn toggle_compact_view(&mut self, enabled: bool) {
        self.fire(CompactViewEvent::new(enabled));
    }

    /// The Allow Remote Triggering entry was toggled.
    pub fn toggle_allow_remote_triggering(&mut self, enabled: bool) {
        self.fire(AllowRemoteTriggeringEvent::new(enabled));
    }

    /// The Lock Rundown entry was toggled.
    pub fn toggle_lock_rundown(&mut self, locked: bool) {
        self.menu.lock_rundown_checked = locked;
        self.lock_rundown(locked);
    }

    /// Lock or unlock from elsewhere (Rundown > Lock in the main menu):
    /// `LockRundownEvent`.
    pub fn fire_lock_rundown(&mut self, locked: bool) {
        self.fire(LockRundownEvent::new(locked));
    }

    /// Insert Repository Changes.
    pub fn insert_repository_changes(&mut self) {
        self.fire(InsertRepositoryChangesEvent::new());
    }

    /// Reload Rundown.
    pub fn reload_current_rundown(&mut self) {
        self.fire(ReloadRundownEvent::default());
    }

    /// Close Rundown.
    pub fn close_current_rundown(&mut self) {
        self.fire(CloseRundownEvent::new());
    }

    /// The close button on a tab (`tabCloseRequested`).
    pub fn tab_close_requested(&mut self, pane: PaneId, index: usize) {
        let Some(count) = self.bar(pane).map(TabBar::count) else {
            return;
        };
        // The last tab of either pane closes the split instead.
        if count <= 1 && self.is_split() {
            self.close_split_view();
            return;
        }
        // Minimum 1 tab overall.
        if self.total_tab_count() <= 1 {
            return;
        }
        self.delete_tab_from_pane(pane, index);
    }

    /// A click on a tab: `setCurrentIndex`.
    pub fn select_tab_index(&mut self, pane: PaneId, index: usize) {
        self.set_current_index(pane, index as i64);
    }

    /// `selectTab(index)`: the numbered tab shortcuts, counting from 1, in
    /// the focused pane.
    pub fn select_tab(&mut self, index: usize) -> bool {
        let count = self.bar(self.focused).map_or(0, TabBar::count);
        if index <= count {
            self.set_current_index(self.focused, index as i64 - 1);
        }
        true
    }

    /// Ctrl+]: the next tab of the focused pane, wrapping.
    pub fn next_tab(&mut self) {
        self.cycle_tab(1);
    }

    /// Ctrl+[: the previous tab of the focused pane, wrapping.
    pub fn previous_tab(&mut self) {
        self.cycle_tab(-1);
    }

    fn cycle_tab(&mut self, step: i64) {
        let Some(bar) = self.bar(self.focused) else {
            return;
        };
        let count = bar.count() as i64;
        if count <= 1 {
            return;
        }
        // Qt's -1 for "no current tab" takes part in the arithmetic.
        let current = bar.current_index().map_or(-1, |index| index as i64);
        let next = (current + step + count) % count;
        self.set_current_index(self.focused, next);
    }

    /// The tab context menu's Move Left and Move Right, and a tab dragged
    /// along its own bar (`QTabBar::moveTab`).
    pub fn move_tab(&mut self, pane: PaneId, from: usize, to: usize) {
        if let Some(bar) = self.bar_mut(pane) {
            bar.move_tab(from, to);
        }
    }

    /// `moveTabToOtherPane`: the tab context menu's Move to Other Pane.
    pub fn move_tab_to_other_pane(&mut self, pane: PaneId, index: usize) {
        self.move_to_other_pane(pane, index, true);
    }

    fn move_to_other_pane(&mut self, source: PaneId, index: usize, close_if_empty: bool) {
        let target = source.other();
        if self.bar(target).is_none() {
            return;
        }
        let Some(tab) = self.bar(source).and_then(|bar| bar.tab(index)) else {
            return;
        };

        self.remove_tab(source, index);
        let new_index = self.add_tab(target, tab);
        self.set_current_index(target, new_index as i64);

        // If source pane is now empty, close the split.
        if close_if_empty && self.bar(source).is_some_and(|bar| bar.count() == 0) {
            self.close_split_view();
        }
    }

    /// A tab dragged out of its bar and dropped on the other pane: the tab
    /// moves, the focus follows it, and a pane left empty closes the split
    /// once the drag has ended. A drop on the tab's own pane is refused by
    /// the view and never gets here.
    pub fn drop_tab_on_other_pane(&mut self, source: PaneId, index: usize) {
        if !self.is_split() {
            return;
        }
        let target = source.other();
        tracing::debug!("Tab drag started from {}, tab {index}", source.mime_name());
        self.move_to_other_pane(source, index, false);
        // Moving the last tab out closes the split, and the panes with it;
        // only follow the tab while there are still two.
        if self.is_split() {
            self.set_focused_pane(target);
        }
        tracing::debug!("Tab drag ended: moved");
        // Only now, with the drag over, may the split close.
        if self.is_split()
            && (self.primary.count() == 0
                || self.secondary.as_ref().is_some_and(|bar| bar.count() == 0))
        {
            self.close_split_view();
        }
    }

    // ----- focus -----

    /// `setFocusedPane`: a mouse press anywhere in a pane, and everything
    /// that follows a rundown to the other pane.
    pub fn set_focused_pane(&mut self, pane: PaneId) {
        if self.bar(pane).is_none() || pane == self.focused {
            return;
        }

        // Deactivate all tabs in the old focused pane.
        for tab in self.pane_tabs(self.focused).to_vec() {
            self.set_active(tab, false);
        }

        self.focused = pane;

        // Activate the current tab in the new focused pane.
        if let Some(tab) = self.current_tab(pane) {
            self.set_active(tab, true);
            self.sync_checks(tab);
            // Update undo group to track the active tab's undo stack.
            self.undo_active = Some(tab);
            // Keyboard focus goes to the tree so arrow keys work in the
            // correct pane.
            self.out.push(Out::FocusTree { tab });
        }
    }

    /// A key press anywhere in the application while split: Left or Right
    /// twice within 400 ms moves the focus to the other pane. Returns true
    /// when the key was used for that and must not reach anything else.
    /// `now_ms` is any clock that counts milliseconds.
    pub fn arrow_key_pressed(&mut self, key: ArrowKey, now_ms: u64) -> bool {
        if !self.is_split() {
            return false;
        }
        let double_tap = self.last_arrow_key == Some(key)
            && self
                .last_arrow_time
                .is_some_and(|then| now_ms.saturating_sub(then) < 400);
        if double_tap {
            self.set_focused_pane(self.focused.other());
            self.last_arrow_key = None;
            self.last_arrow_time = None;
            return true;
        }
        self.last_arrow_key = Some(key);
        self.last_arrow_time = Some(now_ms);
        false
    }

    /// Any other key press while split resets the double-tap tracking.
    pub fn other_key_pressed(&mut self) {
        if self.is_split() {
            self.last_arrow_key = None;
        }
    }

    // ----- split view -----

    /// Split Horizontal.
    pub fn split_horizontal(&mut self) {
        self.toggle_split_view(Orientation::Horizontal);
    }

    /// Split Vertical.
    pub fn split_vertical(&mut self) {
        self.toggle_split_view(Orientation::Vertical);
    }

    /// `toggleSplitView`.
    fn toggle_split_view(&mut self, orientation: Orientation) {
        if self.is_split() {
            if self.orientation == orientation {
                // Same orientation: toggle off (close the split).
                self.close_split_view();
            } else {
                // Different orientation: just switch the direction.
                self.orientation = orientation;
            }
            return;
        }

        // Enable split view.
        self.secondary = Some(TabBar::new());
        self.orientation = orientation;

        if self.primary.count() >= 2 {
            // The tab right of the current one moves into the secondary pane.
            let mut move_index = self.primary.current_index().map_or(0, |index| index + 1);
            if move_index >= self.primary.count() {
                move_index = self.primary.count() - 1;
            }
            if let Some(tab) = self.primary.tab(move_index) {
                self.remove_tab(PaneId::Primary, move_index);
                let index = self.add_tab(PaneId::Secondary, tab);
                self.set_current_index(PaneId::Secondary, index as i64);
            }
        } else {
            // Only 1 tab in primary: a new empty rundown in secondary.
            let tab = self.create_tab();
            let index = self.add_tab(PaneId::Secondary, tab);
            self.tab_mut_or_panic(tab).tooltip = DEFAULT_NAME.to_string();
            self.set_current_index(PaneId::Secondary, index as i64);
        }

        // Tabs moved between panes: the search results are stale.
        self.refresh_search();
    }

    /// `closeSplitView`: every tab of the secondary pane goes back to the
    /// end of the primary one, which takes the focus.
    pub fn close_split_view(&mut self) {
        if self.secondary.is_none() {
            return;
        }

        // Move all tabs from secondary back to primary.
        while let Some(tab) = self.secondary.as_ref().and_then(|bar| bar.tab(0)) {
            self.remove_tab(PaneId::Secondary, 0);
            self.add_tab(PaneId::Primary, tab);
        }

        self.focused = PaneId::Primary;
        self.secondary = None;

        // The original only activates the primary pane's current tab here
        // and leaves active whatever was active in the secondary pane, so
        // two rundowns answered the playout keys until the operator next
        // changed tab. Here the others are deactivated first (see
        // DIFFERENCES.md).
        let current = self.primary.current();
        for tab in self.active_tabs() {
            if Some(tab) != current {
                self.set_active(tab, false);
            }
        }
        if let Some(tab) = current {
            self.set_active(tab, true);
        }

        self.refresh_search();
    }

    // ----- everything else RundownWidget does to all tabs -----

    /// `gpiBindingChanged`: applied to all tabs in all panes.
    pub fn gpi_binding_changed(&mut self, gpi_port: i32, binding: PlayoutType) {
        for tab in self.tabs.values_mut() {
            tab.gpi_bindings.insert(gpi_port, binding);
        }
    }

    /// Moves a tab's rundown effects out: the two the original fires as
    /// events are fired, the cross-tab ones wait for
    /// [`Workspace::pump`], the rest are handed on.
    pub(crate) fn drain_effects(&mut self, id: TabId) {
        let Some(tab) = self.tabs.get_mut(&id) else {
            return;
        };
        let effects = tab.rundown.take_effects();
        self.rundown_effects(id, effects);
    }

    /// Effects of a tab's rundown that somebody else took off it first (the
    /// on-air layer takes the playout ones and hands the rest here): the
    /// workspace answers its own, keeps the cross-tab gateways for
    /// [`Workspace::pump`] and hands on the others as [`Out::Rundown`].
    pub fn rundown_effects(&mut self, id: TabId, effects: Vec<Effect>) {
        if !self.tabs.contains_key(&id) {
            return;
        }
        for effect in effects {
            match effect {
                Effect::AllowRemoteTriggering { enabled } => {
                    self.fire(AllowRemoteTriggeringEvent::new(enabled));
                }
                Effect::RepositoryRundown { repository } => {
                    self.fire(RepositoryRundownEvent::new(repository));
                }
                Effect::CrossTabGateway { .. }
                | Effect::CrossTabGatewayRelay { .. }
                | Effect::CrossTabFocusGateway { .. } => self.cross_tab.push((id, effect)),
                effect => self.out.push(Out::Rundown { tab: id, effect }),
            }
        }
    }
}
