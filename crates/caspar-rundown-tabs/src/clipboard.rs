//! Copy, cut, paste, duplicate, Paste Item Properties and Paste as Linked
//! Clones, through the system clipboard.
//!
//! The original puts rundown XML on the clipboard as text and reads it back
//! for every paste, so rows can be copied between two clients, into a text
//! editor and back, or from a saved rundown file. `caspar-rundown` works on
//! detached rows; this module is the text in between.
//!
//! Beside the text the original keeps two things for the whole window, not
//! per rundown: which rows the last copy was made from
//! (`s_copiedCommands`, for Paste as Linked Clones) and whether it was a cut
//! (`s_isCutOperation`, so the next plain paste keeps the clone links).
//! [`CopyState`] is those two.
//!
//! None of these check the rundown's lock: in the original that is the
//! tree's key handler and its context menu, which are the view's.

use caspar_rundown::{Clipboard, ItemData, PasteOptions, Place, RundownCommand};

use crate::tab::TabId;
use crate::workspace::Workspace;

/// The system clipboard's text (`qApp->clipboard()`).
pub trait SystemClipboard {
    /// `clipboard()->text()`; empty when it holds no text.
    fn text(&self) -> String;
    /// `clipboard()->setText()`.
    fn set_text(&mut self, text: &str);
}

/// A clipboard that is only memory: for tests, and for running without a
/// window system.
#[derive(Clone, Debug, Default)]
pub struct MemoryClipboard(std::sync::Arc<std::sync::Mutex<String>>);

impl MemoryClipboard {
    /// An empty clipboard.
    pub fn new() -> Self {
        Self::default()
    }
}

impl SystemClipboard for MemoryClipboard {
    fn text(&self) -> String {
        self.0.lock().map(|text| text.clone()).unwrap_or_default()
    }

    fn set_text(&mut self, text: &str) {
        if let Ok(mut held) = self.0.lock() {
            *held = text.to_string();
        }
    }
}

/// What the window remembers about the last copy.
pub struct CopyState<C> {
    /// The rows the last copy was made from (`s_copiedCommands`).
    pub(crate) copied: Option<Clipboard<C>>,
    /// `s_isCutOperation`.
    pub(crate) is_cut: bool,
}

impl<C> Default for CopyState<C> {
    fn default() -> Self {
        CopyState {
            copied: None,
            is_cut: false,
        }
    }
}

impl<C: RundownCommand> Workspace<C> {
    /// `copySelectedItems`: Ctrl+C. The selected rows go to the clipboard as
    /// rundown XML; with nothing selected that is an empty `<items>`.
    pub fn copy_selected_items(&mut self, tab: TabId) -> bool {
        let Some(entry) = self.tabs.get(&tab) else {
            return false;
        };
        let copy = entry.rundown.copy_selected_items();
        self.clipboard
            .set_text(&self.codec.write_items(&copy.items));
        self.copy_state.copied = Some(copy);
        self.copy_state.is_cut = false;
        true
    }

    /// Ctrl+X: copy, remember it was a cut, remove the rows.
    pub fn cut_selected_items(&mut self, tab: TabId) {
        let Some(entry) = self.tabs.get_mut(&tab) else {
            return;
        };
        let copy = entry.rundown.cut_selected_items();
        self.clipboard
            .set_text(&self.codec.write_items(&copy.items));
        self.copy_state.copied = Some(copy);
        self.copy_state.is_cut = true;
        self.drain_effects(tab);
    }

    /// Ctrl+V: the clipboard's rows after the current row. Rows that were
    /// cut keep their clone links, once. False when the clipboard does not
    /// hold rundown data.
    pub fn paste_selected_items(&mut self, tab: TabId) -> bool {
        let preserve = self.copy_state.is_cut;
        let text = self.clipboard.text();
        let pasted = self.paste_xml(tab, &text, false, preserve).is_ok();
        self.copy_state.is_cut = false;
        pasted
    }

    /// `RundownTreeWidget::pasteSelectedItems`: the paste other widgets ask
    /// for, which passes on whether the rundown is a repository rundown and
    /// leaves the cut mark alone.
    pub fn paste_selected_items_from_widget(&mut self, tab: TabId) -> bool {
        let Some(repository) = self.tabs.get(&tab).map(|tab| tab.repository_rundown) else {
            return false;
        };
        let text = self.clipboard.text();
        self.paste_xml(tab, &text, repository, false).is_ok()
    }

    /// `pasteXml` after the current row: how a rundown is opened, pasted,
    /// restored and filled from a preset. `Err` is the reason the original
    /// keeps as `lastParseError()`; rows read before a damaged one stay.
    pub fn paste_xml(
        &mut self,
        tab: TabId,
        xml: &str,
        repository_rundown: bool,
        preserve_clone_links: bool,
    ) -> Result<(), String> {
        self.paste_xml_at(
            tab,
            xml,
            Place::AfterCurrent,
            repository_rundown,
            preserve_clone_links,
        )
    }

    /// `pasteXml` for a drop, which lands where it was aimed.
    pub fn paste_xml_at(
        &mut self,
        tab: TabId,
        xml: &str,
        place: Place,
        repository_rundown: bool,
        preserve_clone_links: bool,
    ) -> Result<(), String> {
        let document = match self.codec.read(xml) {
            Ok(document) => document,
            Err(reason) => {
                if let Some(entry) = self.tabs.get_mut(&tab) {
                    entry.parse_error = reason.clone();
                }
                return Err(reason);
            }
        };
        let Some(entry) = self.tabs.get_mut(&tab) else {
            return Err(String::new());
        };
        let options = PasteOptions {
            repository_rundown,
            preserve_clone_links,
            allow_remote_triggering: document.allow_remote_triggering,
        };
        entry.rundown.paste(&document.items, place, options);
        let result = match document.error {
            Some(reason) => {
                entry.parse_error = reason.clone();
                Err(reason)
            }
            None => Ok(()),
        };
        self.drain_effects(tab);
        result
    }

    /// `duplicateSelectedItems`: Ctrl+Shift+D. The clipboard's text is left
    /// as it was. What the window remembers of the last copy is not: after
    /// a duplicate it is the duplicated rows, as in the original, which
    /// copies and pastes them and then puts only the text back.
    pub fn duplicate_selected_items(&mut self, tab: TabId) -> bool {
        let Some(entry) = self.tabs.get_mut(&tab) else {
            return false;
        };
        self.copy_state.copied = Some(entry.rundown.copy_selected_items());
        self.copy_state.is_cut = false;
        entry.rundown.duplicate_selected_items();
        self.drain_effects(tab);
        true
    }

    /// `copyItemProperties(const CopyItemPropertiesEvent&)`: a copy, when
    /// the rundown has a current row.
    pub fn copy_item_properties(&mut self, tab: TabId) {
        let has_current = self
            .tabs
            .get(&tab)
            .is_some_and(|tab| tab.rundown.current().is_some());
        if has_current {
            self.copy_selected_items(tab);
        }
    }

    /// `pasteItemProperties` and `pasteItemPropertiesNoData`: every selected
    /// row takes the settings of each copied row of its own type. With
    /// `no_data` a template keeps its own data. False when the clipboard
    /// does not hold rundown data.
    pub fn paste_item_properties(&mut self, tab: TabId, no_data: bool) -> bool {
        let text = self.clipboard.text();
        let document = match self.codec.read(&text) {
            Ok(document) => document,
            Err(reason) => {
                if let Some(entry) = self.tabs.get_mut(&tab) {
                    entry.parse_error = reason;
                }
                return false;
            }
        };
        let Some(entry) = self.tabs.get_mut(&tab) else {
            return false;
        };
        let copied = Clipboard {
            items: document.items,
            source: entry.rundown.id(),
            source_rows: Vec::new(),
            is_cut: false,
        };
        entry.rundown.paste_item_properties(&copied, no_data);
        true
    }

    /// `pasteAsLinkedClones`: Ctrl+Shift+V. Every row the last copy was made
    /// from, in whichever tab it is and if it still exists, gets a clone
    /// group id if it has none; the clipboard's rows take those ids in copy
    /// order, the clipboard is rewritten with them, and the rows are pasted
    /// with the links kept. False when the clipboard is empty or does not
    /// hold rundown data.
    pub fn paste_as_linked_clones(&mut self, tab: TabId) -> bool {
        // Ensure every source row has a clone group id.
        let source_tab = self.copy_state.copied.as_ref().and_then(|copied| {
            self.tabs
                .values()
                .find(|tab| tab.rundown.id() == copied.source)
                .map(|tab| tab.id)
        });
        if let (Some(source), Some(copied)) = (source_tab, self.copy_state.copied.as_mut()) {
            if let Some(entry) = self.tabs.get_mut(&source) {
                entry.rundown.link_clipboard_to_sources(copied);
            }
        }

        let text = self.clipboard.text();
        if text.is_empty() {
            return false;
        }
        let Ok(document) = self.codec.read(&text) else {
            return false;
        };

        // The clipboard's rows take the ids by position, whatever the text
        // now holds.
        let before = linked_ids(&document.items);
        let mut linked = Clipboard {
            items: document.items,
            source: self
                .copy_state
                .copied
                .as_ref()
                .map(|copied| copied.source)
                .unwrap_or_else(|| self.tabs[&tab].rundown.id()),
            source_rows: self
                .copy_state
                .copied
                .as_ref()
                .map(|copied| copied.source_rows.clone())
                .unwrap_or_default(),
            is_cut: false,
        };
        if let Some(entry) = source_tab.and_then(|source| self.tabs.get_mut(&source)) {
            entry.rundown.link_clipboard_to_sources(&mut linked);
        }
        let ids: Vec<Option<String>> = linked_ids(&linked.items)
            .into_iter()
            .zip(before)
            .map(|(after, before)| (after != before).then_some(after))
            .collect();
        self.clipboard
            .set_text(&self.codec.relink_clipboard(&text, &linked.items, &ids));

        let Some(entry) = self.tabs.get_mut(&tab) else {
            return false;
        };
        let options = PasteOptions {
            repository_rundown: false,
            preserve_clone_links: true,
            allow_remote_triggering: document.allow_remote_triggering,
        };
        entry
            .rundown
            .paste(&linked.items, Place::AfterCurrent, options);
        if let Some(reason) = document.error {
            entry.parse_error = reason;
        }
        self.drain_effects(tab);
        if let Some(source) = source_tab {
            self.drain_effects(source);
        }
        true
    }
}

/// The clone group ids of copied rows in the order the original numbers them
/// when it links a paste: each top-level row, then the rows directly inside
/// it.
fn linked_ids<C: RundownCommand>(items: &[ItemData<C>]) -> Vec<String> {
    let mut ids = Vec::new();
    for item in items {
        ids.push(item.item.command.clone_group_id().to_string());
        for child in &item.children {
            ids.push(child.item.command.clone_group_id().to_string());
        }
    }
    ids
}
