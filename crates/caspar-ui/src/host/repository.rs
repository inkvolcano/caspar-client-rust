//! Rundowns from the repository, in the shell: `MainWindow`'s *Open Rundown
//! from repository...* (Ctrl+Shift+O) and *Insert Repository Changes* (Ins),
//! `RundownWidget::openRundownFromUrl` and the repository half of
//! `RundownTreeWidget` (`openRundownFromUrl`, `doOpenRundownFromUrl`,
//! `repositoryChanged`, `insertRepositoryChanges`).
//!
//! The pieces are ported elsewhere: the dialog and the download in
//! `caspar_panel_rundown::open_from_url`, the device and its subscription in
//! [`caspar_core::repository`], the change queue in
//! `caspar_rundown::repository`. This module joins them:
//!
//! - [`RepositorySource`] is what one rundown tab keeps when it was opened
//!   from the repository: the download of the rundown and the link to the
//!   repository. [`RepositorySource::pump`] fills the tab's
//!   [`Rundown`] when the download lands and applies each change the
//!   repository pushes, as the original's slots do.
//! - [`RepositoryHost`] runs the menu commands, shows the dialog, keeps the
//!   repository rundowns that are open, and says which menu entries a
//!   repository rundown turns on and off.
//!
//! The rundown panel (PR #67) owns the rundown tabs once it is hosted; it then
//! keeps a [`RepositorySource`] beside the tab's rundown. Until then the host
//! keeps the rundowns itself, so the commands work end to end.

use std::sync::Arc;

use caspar_core::repository::RepositoryLink;
use caspar_panel_rundown::open_from_url::{
    self, DialogResult, OpenRundownFromUrlDialog, RemoteRundown,
};
use caspar_rundown::{
    BasicCommand, Effect, Item, ItemData, PasteOptions, Place, RepositoryChange,
    RepositoryChangeKind, Rundown, RundownCommand, TriggerBanks,
};
use caspar_web::client::Client;
use eframe::egui;
use tokio::sync::oneshot;

use crate::config::Config;
use crate::menu::Command;
use crate::shell::StatusMessage;

/// The rundown tab's name until it is saved: `Rundown::DEFAULT_NAME`.
pub const DEFAULT_TAB_NAME: &str = caspar_common::global::rundown::DEFAULT_NAME;

/// A command type the repository's XML can be read into.
///
/// The rundown and the stories the repository pushes are rundown XML
/// (`<items><item>...`). `caspar_commands::rundown_xml::read_items` reads it;
/// this turns the rows into the rundown's own item type.
pub trait StoryItems: RundownCommand + Sized {
    /// The rows of `xml`, or `None` when it is not rundown data (the
    /// original's `parseRundownXml` failing).
    fn read_story(xml: &str) -> Option<StoryRead<Self>>;
}

/// What [`StoryItems::read_story`] gives.
pub struct StoryRead<C> {
    pub items: Vec<ItemData<C>>,
    /// `<allowremotetriggering>` of the `<items>` element.
    pub allow_remote_triggering: Option<bool>,
}

fn basic_row(row: &caspar_commands::rundown_xml::ItemData) -> ItemData<BasicCommand> {
    let base = row.command.base();
    let command = BasicCommand {
        channel: base.base_channel(),
        videolayer: base.videolayer(),
        duration: base.duration(),
        allow_gpi: base.allow_gpi(),
        disabled: base.disabled(),
        clone_group_id: base.clone_group_id().to_string(),
        trigger_bank: base.trigger_bank(),
        story_id: base.story_id().to_string(),
        note: base.note().to_string(),
        ..BasicCommand::default()
    };
    let item = Item::new(
        &row.item_type,
        &row.label,
        &row.name,
        &row.device_name,
        command,
    );
    if row.is_group() {
        ItemData::group(
            item,
            row.expanded,
            row.children.iter().map(basic_row).collect(),
        )
    } else {
        ItemData::leaf(item)
    }
}

impl StoryItems for BasicCommand {
    fn read_story(xml: &str) -> Option<StoryRead<Self>> {
        let read = caspar_commands::rundown_xml::read_items(xml);
        if read.items.is_empty() && read.error.is_some() {
            return None;
        }
        Some(StoryRead {
            items: read.items.iter().map(basic_row).collect(),
            allow_remote_triggering: read.allow_remote_triggering,
        })
    }
}

/// `RepositoryChangeModel` read into rows. A story whose XML does not parse
/// has no rows: `addRepositoryItem` returns without adding anything, and
/// `containsStoryId` says no.
pub fn change_rows<C: StoryItems>(
    change: &caspar_repository::RepositoryChange,
) -> RepositoryChange<C> {
    match change.kind() {
        caspar_repository::ChangeKind::Add => RepositoryChange {
            kind: RepositoryChangeKind::Add,
            story_id: change.story_id().to_string(),
            items: C::read_story(change.data())
                .map(|read| read.items)
                .unwrap_or_default(),
        },
        caspar_repository::ChangeKind::Remove => RepositoryChange {
            kind: RepositoryChangeKind::Remove,
            story_id: change.story_id().to_string(),
            items: Vec::new(),
        },
    }
}

/// What a repository rundown asks of the window.
#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    /// `StatusbarEvent`.
    Status(StatusMessage),
    /// The rundown finished loading: `SaveMenuEvent(false)`,
    /// `SaveAsMenuEvent(false)`, `ReloadRundownMenuEvent(true)`.
    Loaded,
    /// The rundown could not be read: the text the original's paste failure
    /// leaves in `lastParseError`.
    Unreadable(String),
    /// The repository connection came or went.
    Connection { connected: bool },
}

/// What a rundown tab keeps when it was opened from the repository.
pub struct RepositorySource {
    url: String,
    link: RepositoryLink,
    download: Option<oneshot::Receiver<RemoteRundown>>,
    hex_hash: Option<String>,
}

impl RepositorySource {
    /// `RundownTreeWidget::openRundownFromUrl(url)`: the device connects and
    /// the rundown downloads, both on `runtime`.
    pub fn open(url: &str, runtime: &tokio::runtime::Handle, client: Arc<Client>) -> Self {
        Self::with_link(url, RepositoryLink::open(url, runtime), runtime, client)
    }

    /// As [`RepositorySource::open`] with a link made by the caller (tests
    /// point it at a fake repository on another port).
    pub fn with_link(
        url: &str,
        link: RepositoryLink,
        runtime: &tokio::runtime::Handle,
        client: Arc<Client>,
    ) -> Self {
        let (tx, rx) = oneshot::channel();
        let target = url.to_string();
        runtime.spawn(async move {
            let _ = tx.send(open_from_url::download_rundown(&client, &target).await);
        });
        Self {
            url: url.to_string(),
            link,
            download: Some(rx),
            hex_hash: None,
        }
    }

    /// The rundown's URL, its `activeRundown` and its tab's tooltip.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The MD5 of the rundown as downloaded, once it has arrived.
    pub fn hex_hash(&self) -> Option<&str> {
        self.hex_hash.as_deref()
    }

    /// Whether the download is still running.
    pub fn is_loading(&self) -> bool {
        self.download.is_some()
    }

    /// Whether the repository connection is up.
    pub fn is_connected(&self) -> bool {
        self.link.is_connected()
    }

    /// One frame's worth: the download when it lands (`doOpenRundownFromUrl`)
    /// and every change the repository pushed (`repositoryChanged`).
    pub fn pump<C: StoryItems>(&mut self, rundown: &mut Rundown<C>) -> Vec<Notice> {
        let mut notices = Vec::new();
        if let Some(rx) = self.download.as_mut() {
            match rx.try_recv() {
                Ok(remote) => {
                    self.download = None;
                    notices.extend(self.loaded(rundown, remote));
                }
                Err(oneshot::error::TryRecvError::Empty) => {}
                Err(oneshot::error::TryRecvError::Closed) => self.download = None,
            }
        }
        let update = self.link.pump();
        if update.connection_changed {
            notices.push(Notice::Connection {
                connected: self.link.is_connected(),
            });
        }
        for change in &update.changes {
            // addRepositoryChange, then applyRepositoryChanges at once.
            rundown.add_repository_change(change_rows(change));
            rundown.apply_repository_changes();
        }
        notices
    }

    /// `doOpenRundownFromUrl`.
    fn loaded<C: StoryItems>(
        &mut self,
        rundown: &mut Rundown<C>,
        remote: RemoteRundown,
    ) -> Vec<Notice> {
        log::debug!("Hash is {}", remote.hex_hash);
        self.hex_hash = Some(remote.hex_hash);
        let mut notices = Vec::new();
        match C::read_story(&remote.data) {
            Some(read) => {
                // pasteXml(data, false, true): not marked as a repository
                // paste (no lock), clone links kept.
                rundown.paste(
                    &read.items,
                    Place::AfterCurrent,
                    PasteOptions {
                        repository_rundown: false,
                        preserve_clone_links: true,
                        allow_remote_triggering: read.allow_remote_triggering,
                    },
                );
                if let Some(&first) = rundown.tree().top_level().first() {
                    rundown.set_current(Some(first));
                }
            }
            None => notices.push(Notice::Unreadable(format!(
                "{} is not rundown data",
                self.url
            ))),
        }
        notices.push(Notice::Loaded);
        notices.push(Notice::Status(StatusMessage::new("")));
        notices
    }

    /// `insertRepositoryChanges` on the active rundown: apply what can be
    /// applied now; the rest keeps the orange border.
    pub fn insert_changes<C: RundownCommand>(rundown: &mut Rundown<C>) {
        rundown.apply_repository_changes();
    }
}

/// A repository rundown the host keeps while the rundown panel is not
/// hosted.
pub struct RepositoryTab {
    pub source: RepositorySource,
    pub rundown: Rundown<BasicCommand>,
}

impl RepositoryTab {
    /// The tab's title: `Rundown::DEFAULT_NAME`, as `RundownWidget` names it.
    pub fn title(&self) -> &str {
        DEFAULT_TAB_NAME
    }
}

/// The menu entries a repository rundown changes, and their state while the
/// active rundown is (`true`) or is not (`false`) one:
/// `MainWindow::repositoryRundown`.
pub fn menu_state(repository: bool) -> [(Command, bool); 4] {
    [
        (Command::Save, !repository),
        (Command::SaveAs, !repository),
        (Command::AllowRemoteTriggering, !repository),
        (Command::InsertRepositoryChanges, repository),
    ]
}

/// What the host did with a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handled {
    /// The command is the host's and was run.
    Yes,
    /// Not the host's: the shell carries on with it.
    No,
}

/// The shell's repository host.
pub struct RepositoryHost {
    runtime: Option<tokio::runtime::Runtime>,
    handle: Option<tokio::runtime::Handle>,
    client: Arc<Client>,
    dialog: Option<OpenRundownFromUrlDialog>,
    tabs: Vec<RepositoryTab>,
    active: Option<usize>,
    /// Menu states to apply, set when the active rundown changes.
    menu_dirty: bool,
    /// Where repositories listen for RRUP: [`caspar_repository::DEFAULT_PORT`].
    rrup_port: u16,
}

impl Default for RepositoryHost {
    fn default() -> Self {
        Self::new()
    }
}

impl RepositoryHost {
    /// A host that starts its own runtime the first time it needs one.
    pub fn new() -> Self {
        Self {
            runtime: None,
            handle: None,
            client: Arc::new(Client::new()),
            dialog: None,
            tabs: Vec::new(),
            active: None,
            menu_dirty: true,
            rrup_port: caspar_repository::DEFAULT_PORT,
        }
    }

    /// A host on a runtime that already runs (the client core's).
    pub fn on_runtime(handle: tokio::runtime::Handle) -> Self {
        Self {
            handle: Some(handle),
            ..Self::new()
        }
    }

    fn handle(&mut self) -> tokio::runtime::Handle {
        if let Some(handle) = &self.handle {
            return handle.clone();
        }
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("repository")
            .enable_all()
            .build()
            .expect("tokio runtime for the repository");
        let handle = runtime.handle().clone();
        self.runtime = Some(runtime);
        self.handle = Some(handle.clone());
        handle
    }

    /// Connect to repositories on another port than 8250 (tests run a fake
    /// repository on a free one).
    pub fn set_rrup_port(&mut self, port: u16) {
        self.rrup_port = port;
    }

    /// The repository rundowns that are open.
    pub fn tabs(&self) -> &[RepositoryTab] {
        &self.tabs
    }

    /// The active repository rundown, if the active rundown is one.
    pub fn active(&self) -> Option<&RepositoryTab> {
        self.active.and_then(|i| self.tabs.get(i))
    }

    /// Mutable access to the active repository rundown.
    pub fn active_mut(&mut self) -> Option<&mut RepositoryTab> {
        self.active.and_then(|i| self.tabs.get_mut(i))
    }

    /// The rundown panel says which tab is active: `None` for a rundown that
    /// is not from the repository. Fires the `RepositoryRundownEvent` the
    /// original fires on activation, as menu states.
    pub fn set_active(&mut self, index: Option<usize>) {
        let index = index.filter(|&i| i < self.tabs.len());
        if index != self.active {
            self.active = index;
            self.menu_dirty = true;
        }
    }

    /// Whether the dialog is up.
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }

    /// The menu states to apply, once after each change of the active
    /// rundown ([`menu_state`]).
    pub fn take_menu_state(&mut self) -> Option<[(Command, bool); 4]> {
        if !std::mem::take(&mut self.menu_dirty) {
            return None;
        }
        Some(menu_state(self.active.is_some()))
    }

    /// The menu commands that are the host's.
    pub fn run(&mut self, command: Command, config: &Config) -> (Handled, Vec<StatusMessage>) {
        match command {
            Command::OpenRundownFromRepository => {
                self.open_dialog(config.get("RundownRepository"));
                (Handled::Yes, Vec::new())
            }
            Command::InsertRepositoryChanges => match self.active_mut() {
                // `insertRepositoryChanges` reaches only the active rundown.
                Some(tab) => {
                    RepositorySource::insert_changes(&mut tab.rundown);
                    let statuses = statuses(tab.rundown.take_effects());
                    (Handled::Yes, statuses)
                }
                None => (Handled::Yes, Vec::new()),
            },
            _ => (Handled::No, Vec::new()),
        }
    }

    /// `OpenRundownFromUrlDialog`: fetches the listing from `repository_url`.
    pub fn open_dialog(&mut self, repository_url: &str) {
        let handle = self.handle();
        self.dialog = Some(OpenRundownFromUrlDialog::open_with(
            repository_url,
            &handle,
            self.client.clone(),
        ));
    }

    /// `RundownWidget::openRundownFromUrl` with a path: a new repository
    /// rundown, made active.
    pub fn open(&mut self, url: &str) -> Vec<StatusMessage> {
        let handle = self.handle();
        let link = RepositoryLink::open_at(url, self.rrup_port, &handle);
        let source = RepositorySource::with_link(url, link, &handle, self.client.clone());
        self.push(source)
    }

    /// As [`RepositoryHost::open`] with a source made by the caller.
    pub fn push(&mut self, source: RepositorySource) -> Vec<StatusMessage> {
        log::debug!("Open rundown from url {}", source.url());
        self.tabs.push(RepositoryTab {
            source,
            rundown: Rundown::new(TriggerBanks::new()),
        });
        self.set_active(Some(self.tabs.len() - 1));
        vec![StatusMessage::new("Opening rundown...")]
    }

    /// Once a frame: the dialog's listing, the downloads and the
    /// repositories' changes. Gives the status messages to show.
    pub fn pump(&mut self) -> Vec<StatusMessage> {
        if let Some(dialog) = self.dialog.as_mut() {
            dialog.poll();
        }
        let mut messages = Vec::new();
        for tab in &mut self.tabs {
            for notice in tab.source.pump(&mut tab.rundown) {
                match notice {
                    Notice::Status(message) => messages.push(message),
                    Notice::Unreadable(text) => {
                        messages.push(StatusMessage::timed(text, 5000).important())
                    }
                    Notice::Loaded | Notice::Connection { .. } => {}
                }
            }
            messages.extend(statuses(tab.rundown.take_effects()));
        }
        messages
    }

    /// Draws the dialog while it is up. Accepting with a row opens it.
    pub fn ui(&mut self, ctx: &egui::Context) -> Vec<StatusMessage> {
        let Some(dialog) = self.dialog.as_mut() else {
            return Vec::new();
        };
        match dialog.ui(ctx) {
            None => Vec::new(),
            Some(DialogResult::Rejected) => {
                self.dialog = None;
                Vec::new()
            }
            Some(DialogResult::Accepted) => {
                let path = dialog.path();
                self.dialog = None;
                if path.is_empty() {
                    Vec::new()
                } else {
                    self.open(&path)
                }
            }
        }
    }

    /// Accepts the dialog as if OK was pressed (tests and remote control).
    pub fn accept_dialog(&mut self) -> Vec<StatusMessage> {
        let Some(dialog) = self.dialog.take() else {
            return Vec::new();
        };
        let path = dialog.path();
        if path.is_empty() {
            Vec::new()
        } else {
            self.open(&path)
        }
    }

    /// The dialog, while it is up.
    pub fn dialog_mut(&mut self) -> Option<&mut OpenRundownFromUrlDialog> {
        self.dialog.as_mut()
    }
}

/// The status bar messages among a rundown's effects.
fn statuses(effects: Vec<Effect>) -> Vec<StatusMessage> {
    effects
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Statusbar {
                message,
                timeout_ms,
                error,
            } => {
                let mut status = StatusMessage::new(message);
                if timeout_ms > 0 {
                    status.timeout = Some(std::time::Duration::from_millis(timeout_ms as u64));
                }
                status.important = error;
                Some(status)
            }
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repository_rundown_turns_save_off_and_insert_on() {
        assert_eq!(
            menu_state(true),
            [
                (Command::Save, false),
                (Command::SaveAs, false),
                (Command::AllowRemoteTriggering, false),
                (Command::InsertRepositoryChanges, true),
            ]
        );
        assert!(menu_state(false)
            .iter()
            .all(|&(c, on)| on == (c != Command::InsertRepositoryChanges)));
    }

    #[test]
    fn story_xml_becomes_rows_with_their_story_ids() {
        let xml = "<items><item><type>GROUP</type><label>Story</label><storyid>s1</storyid>\
                   <items><item><type>MOVIE</type><label>clip</label><storyid>s1</storyid></item></items>\
                   </item></items>";
        let read = BasicCommand::read_story(xml).unwrap();
        assert_eq!(read.items.len(), 1);
        assert_eq!(read.items[0].item.command.story_id, "s1");
        assert!(read.items[0].item.is_group());
        assert_eq!(read.items[0].children.len(), 1);
        assert_eq!(read.items[0].children[0].item.label, "clip");
        assert!(BasicCommand::read_story("not xml").is_none());

        let add = caspar_repository::RepositoryChange::add("s1", xml);
        let rows: RepositoryChange<BasicCommand> = change_rows(&add);
        assert_eq!(rows.kind, RepositoryChangeKind::Add);
        assert_eq!(rows.items.len(), 1);
        let bad = caspar_repository::RepositoryChange::add("s2", "<broken");
        assert!(change_rows::<BasicCommand>(&bad).items.is_empty());
    }

    #[test]
    fn insert_without_a_repository_rundown_does_nothing() {
        let mut host = RepositoryHost::new();
        let (handled, statuses) = host.run(Command::InsertRepositoryChanges, &Config::new());
        assert_eq!(handled, Handled::Yes);
        assert!(statuses.is_empty());
        assert_eq!(host.run(Command::Play, &Config::new()).0, Handled::No);
        assert_eq!(host.take_menu_state(), Some(menu_state(false)));
        assert_eq!(host.take_menu_state(), None);
    }
}
