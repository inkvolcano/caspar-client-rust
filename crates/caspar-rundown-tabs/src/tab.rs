//! One open rundown and what its tab shows: the parts of `RundownTreeWidget`
//! that are about the rundown as a document, and the tab text, tooltip and
//! icon `RundownWidget` keeps on its `QTabWidget`.

use std::collections::BTreeMap;

use caspar_common::global::rundown::DEFAULT_NAME;
use caspar_rundown::{PlayoutType, Rundown, RundownCommand};

use crate::codec::XmlCodec;

/// Names a tab for as long as it is open. Ids are not reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TabId(pub u64);

/// One rundown tab.
pub struct Tab<C> {
    pub(crate) id: TabId,
    /// The rundown itself.
    pub rundown: Rundown<C>,
    pub(crate) text: String,
    pub(crate) tooltip: String,
    pub(crate) remote_triggering_icon: bool,
    pub(crate) active: bool,
    pub(crate) active_rundown: String,
    pub(crate) repository_rundown: bool,
    pub(crate) compact_view: bool,
    pub(crate) gpi_bindings: BTreeMap<i32, PlayoutType>,
    pub(crate) parse_error: String,
    /// The timing bar's hard out ("HH:MM:SS" or empty). It is saved with
    /// the rundown.
    pub hard_out: String,
}

impl<C: RundownCommand> Tab<C> {
    pub(crate) fn new(id: TabId, rundown: Rundown<C>) -> Self {
        Tab {
            id,
            rundown,
            text: DEFAULT_NAME.to_string(),
            tooltip: String::new(),
            remote_triggering_icon: false,
            active: false,
            active_rundown: DEFAULT_NAME.to_string(),
            repository_rundown: false,
            compact_view: false,
            gpi_bindings: BTreeMap::new(),
            parse_error: String::new(),
            hard_out: String::new(),
        }
    }

    /// The tab's id, which stays the same while the tab is open.
    pub fn id(&self) -> TabId {
        self.id
    }

    /// `tabText`: the rundown's name, with the lock prefix when locked.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// `tabToolTip`: the path or URL the tab was opened with. Empty for a
    /// tab made by New Rundown after the first, as in the original.
    pub fn tooltip(&self) -> &str {
        &self.tooltip
    }

    /// Whether the tab shows the remote triggering icon
    /// (`RemoteTriggeringSmall.png`).
    pub fn remote_triggering_icon(&self) -> bool {
        self.remote_triggering_icon
    }

    /// `RundownTreeWidget::active`: keys, menu commands and Library inserts
    /// reach this rundown.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// `getActiveRundown`: the file path or URL, or "New Rundown".
    pub fn active_rundown(&self) -> &str {
        &self.active_rundown
    }

    /// The file layer calls this where the original assigns `activeRundown`:
    /// when a file has been opened or saved under a new name.
    pub fn set_active_rundown(&mut self, path: &str) {
        self.active_rundown = path.to_string();
    }

    /// `repositoryRundown`: opened from the repository, so it cannot be
    /// saved.
    pub fn is_repository_rundown(&self) -> bool {
        self.repository_rundown
    }

    /// Marks the tab as opened from the repository, or not.
    pub fn set_repository_rundown(&mut self, repository: bool) {
        self.repository_rundown = repository;
    }

    /// `getCompactView`.
    pub fn compact_view(&self) -> bool {
        self.compact_view
    }

    /// `gpiBindings[port]`, when one was set through
    /// [`crate::Workspace::gpi_binding_changed`].
    pub fn gpi_binding(&self, port: i32) -> Option<PlayoutType> {
        self.gpi_bindings.get(&port).copied()
    }

    /// `lastParseError`: why the last paste or open was refused.
    pub fn last_parse_error(&self) -> &str {
        &self.parse_error
    }

    /// Whether the rundown has no rows (`invisibleRootItem()->childCount()
    /// == 0`): such a rundown is never offered for saving.
    pub fn is_empty(&self) -> bool {
        self.rundown.tree().top_level().is_empty()
    }

    /// `serialiseRundown`: what File > Save writes for this rundown.
    pub fn serialise(&self, codec: &dyn XmlCodec<C>, hard_out: &str) -> Vec<u8> {
        codec.write_rundown(
            &self.rundown.tree().snapshot(),
            self.rundown.allow_remote_triggering(),
            hard_out,
        )
    }

    /// `setCurrentItem(invisibleRootItem()->child(0))` after a rundown was
    /// opened: the first row, when there is one.
    pub fn select_first(&mut self) {
        if let Some(&first) = self.rundown.tree().top_level().first() {
            self.rundown.set_current(Some(first));
        }
    }
}
