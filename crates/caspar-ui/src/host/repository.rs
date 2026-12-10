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
//!   source of every repository tab, and says which menu entries a
//!   repository rundown turns on and off. The rundowns themselves are the
//!   rundown panel's (`CoreRundownVm`).

use std::collections::HashMap;
use std::sync::Arc;

use caspar_commands::Command;
use caspar_core::repository::RepositoryLink;
use caspar_panel_rundown::open_from_url::{
    self, DialogResult, OpenRundownFromUrlDialog, RemoteRundown,
};
use caspar_rundown::{
    ItemData, PasteOptions, Place, RepositoryChange, RepositoryChangeKind, Rundown, RundownCommand,
};
use caspar_rundown_tabs::TabId;
use caspar_web::client::Client;
use eframe::egui;
use tokio::sync::oneshot;

use crate::config::Config;
use crate::menu::Command as MenuCommand;
use crate::rundown_vm::CoreRundownVm;
use crate::shell::StatusMessage;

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
    /// The items read.
    pub items: Vec<ItemData<C>>,
    /// `<allowremotetriggering>` of the `<items>` element.
    pub allow_remote_triggering: Option<bool>,
}

impl StoryItems for Command {
    fn read_story(xml: &str) -> Option<StoryRead<Self>> {
        let read = caspar_rundown::file::read(xml);
        if read.items.is_empty() && read.error.is_some() {
            return None;
        }
        Some(StoryRead {
            items: read.items,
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
    Connection {
        /// Whether it is connected now.
        connected: bool,
    },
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

    /// The rundown as downloaded, once, when it has arrived. The tabs paste
    /// it (`Workspace::finish_open_from_url`); [`RepositorySource::pump`]
    /// does both for a rundown that stands alone.
    pub fn take_download(&mut self) -> Option<RemoteRundown> {
        let rx = self.download.as_mut()?;
        match rx.try_recv() {
            Ok(remote) => {
                self.download = None;
                log::debug!("Hash is {}", remote.hex_hash);
                self.hex_hash = Some(remote.hex_hash.clone());
                Some(remote)
            }
            Err(oneshot::error::TryRecvError::Empty) => None,
            Err(oneshot::error::TryRecvError::Closed) => {
                self.download = None;
                None
            }
        }
    }

    /// One frame's worth: the download when it lands (`doOpenRundownFromUrl`)
    /// and every change the repository pushed (`repositoryChanged`).
    pub fn pump<C: StoryItems>(&mut self, rundown: &mut Rundown<C>) -> Vec<Notice> {
        let mut notices = Vec::new();
        if let Some(remote) = self.take_download() {
            notices.extend(self.loaded(rundown, remote));
        }
        notices.extend(self.pump_changes(rundown));
        notices
    }

    /// Every change the repository pushed since the last call
    /// (`repositoryChanged`), and whether the connection came or went.
    pub fn pump_changes<C: StoryItems>(&mut self, rundown: &mut Rundown<C>) -> Vec<Notice> {
        let update = self.link.pump();
        self.apply_update(rundown, &update)
    }

    /// [`pump_changes`](Self::pump_changes) in two steps, so the caller
    /// touches the rundown only when there is something for it.
    fn take_update(&mut self) -> caspar_core::repository::LinkUpdate {
        self.link.pump()
    }

    fn apply_update<C: StoryItems>(
        &self,
        rundown: &mut Rundown<C>,
        update: &caspar_core::repository::LinkUpdate,
    ) -> Vec<Notice> {
        let mut notices = Vec::new();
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

/// The menu entries a repository rundown changes, and their state while the
/// active rundown is (`true`) or is not (`false`) one:
/// `MainWindow::repositoryRundown`.
pub fn menu_state(repository: bool) -> [(MenuCommand, bool); 4] {
    [
        (MenuCommand::Save, !repository),
        (MenuCommand::SaveAs, !repository),
        (MenuCommand::AllowRemoteTriggering, !repository),
        (MenuCommand::InsertRepositoryChanges, repository),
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

/// The shell's repository host: the dialog, and one [`RepositorySource`]
/// for every rundown tab that came from the repository. Each tab keeps its
/// own connection, as each `RundownTreeWidget` keeps its own
/// `RepositoryDevice`: changes reach a rundown whether its tab is in front
/// or not.
pub struct RepositoryHost {
    runtime: Option<tokio::runtime::Runtime>,
    handle: Option<tokio::runtime::Handle>,
    client: Arc<Client>,
    dialog: Option<OpenRundownFromUrlDialog>,
    sources: HashMap<TabId, RepositorySource>,
    /// Whether the active rundown was a repository rundown when the menus
    /// were last told.
    shown: Option<bool>,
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
            sources: HashMap::new(),
            shown: None,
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

    /// Connect to repositories on another port than 8250 (tests run a fake
    /// repository on a free one).
    pub fn set_rrup_port(&mut self, port: u16) {
        self.rrup_port = port;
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

    /// A tab's repository source, when the tab came from the repository.
    pub fn source(&self, tab: TabId) -> Option<&RepositorySource> {
        self.sources.get(&tab)
    }

    /// How many tabs hold a repository connection.
    pub fn source_count(&self) -> usize {
        self.sources.len()
    }

    /// Whether the dialog is up.
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }

    /// The menu states to apply, once after each change of whether the
    /// active rundown is a repository rundown ([`menu_state`]).
    pub fn take_menu_state(&mut self, vm: &CoreRundownVm) -> Option<[(MenuCommand, bool); 4]> {
        let repository = vm
            .active_tab()
            .and_then(|tab| vm.workspace().tab(tab))
            .is_some_and(|tab| tab.is_repository_rundown());
        if self.shown == Some(repository) {
            return None;
        }
        self.shown = Some(repository);
        Some(menu_state(repository))
    }

    /// The menu commands that are the host's: *Open Rundown from
    /// repository...* and *Insert Repository Changes*.
    pub fn run(
        &mut self,
        command: MenuCommand,
        config: &Config,
        vm: &mut CoreRundownVm,
    ) -> Handled {
        use caspar_panel_rundown::menus::RundownCommand as Menu;
        use caspar_panel_rundown::{RundownAction, RundownViewModel};
        match command {
            MenuCommand::OpenRundownFromRepository => {
                // The workspace asks for the dialog (it does not when the
                // tab limit is reached).
                vm.apply(RundownAction::Rundown(Menu::OpenFromRepository));
                let _ = self.pump(vm, config);
                Handled::Yes
            }
            MenuCommand::InsertRepositoryChanges => {
                // `insertRepositoryChanges` reaches only the active rundown,
                // and only a repository rundown has changes waiting (the
                // menu entry is off otherwise).
                let repository = vm
                    .active_tab()
                    .is_some_and(|tab| self.sources.contains_key(&tab));
                if repository {
                    vm.apply(RundownAction::Rundown(Menu::InsertRepositoryChanges));
                }
                Handled::Yes
            }
            _ => Handled::No,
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

    /// `RundownTreeWidget::openRundownFromUrl` on a tab: the device connects
    /// and the rundown downloads. A tab that already had a source (Reload
    /// Rundown) gets a new one.
    fn connect(&mut self, tab: TabId, url: &str) {
        let handle = self.handle();
        let link = RepositoryLink::open_at(url, self.rrup_port, &handle);
        self.sources.insert(
            tab,
            RepositorySource::with_link(url, link, &handle, self.client.clone()),
        );
    }

    /// Once a frame: the dialog's listing, the tabs that ask for a
    /// repository rundown, the downloads and every repository's changes.
    /// What the rundowns do with them comes out as their effects.
    pub fn pump(&mut self, vm: &mut CoreRundownVm, config: &Config) -> Vec<StatusMessage> {
        let mut messages = Vec::new();
        if vm.take_url_dialog() {
            self.open_dialog(config.get("RundownRepository"));
        }
        if let Some(dialog) = self.dialog.as_mut() {
            dialog.poll();
        }
        for (tab, url) in vm.take_url_requests() {
            self.connect(tab, &url);
        }
        // A closed tab's connection goes with it.
        let open = vm.tab_ids();
        self.sources.retain(|tab, _| open.contains(tab));

        let mut loaded = Vec::new();
        for (&tab, source) in self.sources.iter_mut() {
            if let Some(remote) = source.take_download() {
                loaded.push((tab, remote.data));
            }
        }
        for (tab, data) in loaded {
            vm.finish_open_from_url(tab, &data);
            // The original leaves an empty tab without a word when what
            // came is not a rundown; say so (DIFFERENCES.md).
            let unreadable = vm
                .workspace()
                .tab(tab)
                .is_some_and(|t| t.is_empty() && !t.last_parse_error().is_empty());
            if let (true, Some(source)) = (unreadable, self.sources.get(&tab)) {
                messages.push(
                    StatusMessage::timed(format!("{} is not rundown data", source.url()), 5000)
                        .important(),
                );
            }
        }
        // Only a rundown that has changes is touched, and the view built
        // again: doing it every frame walked every row of a 2,000-item
        // rundown each time (work item 190).
        let mut changed = false;
        for (&tab, source) in self.sources.iter_mut() {
            let update = source.take_update();
            if update.changes.is_empty() {
                continue;
            }
            if let Some(rundown) = vm.rundown_of_mut(tab) {
                source.apply_update(rundown, &update);
                changed = true;
            }
        }
        if changed {
            vm.settle();
        }
        messages
    }

    /// Draws the dialog while it is up. Accepting with a row opens it.
    pub fn ui(&mut self, ctx: &egui::Context, vm: &mut CoreRundownVm, config: &Config) {
        let Some(dialog) = self.dialog.as_mut() else {
            return;
        };
        match dialog.ui(ctx) {
            None => {}
            Some(DialogResult::Rejected) => self.dialog = None,
            Some(DialogResult::Accepted) => self.accept_dialog(vm, config),
        }
    }

    /// Closes the dialog as OK does: the selected rundown opens in a tab of
    /// its own, if a row is selected.
    pub fn accept_dialog(&mut self, vm: &mut CoreRundownVm, config: &Config) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        vm.open_from_url_accepted(&dialog.path());
        let _ = self.pump(vm, config);
    }

    /// The dialog, while it is up.
    pub fn dialog_mut(&mut self) -> Option<&mut OpenRundownFromUrlDialog> {
        self.dialog.as_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repository_rundown_turns_save_off_and_insert_on() {
        assert_eq!(
            menu_state(true),
            [
                (MenuCommand::Save, false),
                (MenuCommand::SaveAs, false),
                (MenuCommand::AllowRemoteTriggering, false),
                (MenuCommand::InsertRepositoryChanges, true),
            ]
        );
        assert!(menu_state(false)
            .iter()
            .all(|&(c, on)| on == (c != MenuCommand::InsertRepositoryChanges)));
    }

    #[test]
    fn story_xml_becomes_rows_with_their_story_ids() {
        let xml = "<items><item><type>GROUP</type><label>Story</label><storyid>s1</storyid>\
                   <items><item><type>MOVIE</type><label>clip</label><storyid>s1</storyid></item></items>\
                   </item></items>";
        let read = Command::read_story(xml).unwrap();
        assert_eq!(read.items.len(), 1);
        assert_eq!(read.items[0].item.command.story_id(), "s1");
        assert!(read.items[0].item.is_group());
        assert_eq!(read.items[0].children.len(), 1);
        assert_eq!(read.items[0].children[0].item.label, "clip");
        assert!(Command::read_story("not xml").is_none());

        let add = caspar_repository::RepositoryChange::add("s1", xml);
        let rows: RepositoryChange<Command> = change_rows(&add);
        assert_eq!(rows.kind, RepositoryChangeKind::Add);
        assert_eq!(rows.items.len(), 1);
        let bad = caspar_repository::RepositoryChange::add("s2", "<broken");
        assert!(change_rows::<Command>(&bad).items.is_empty());
    }

    #[test]
    fn insert_without_a_repository_rundown_does_nothing() {
        let mut host = RepositoryHost::new();
        let mut vm = CoreRundownVm::demo_in_memory();
        let before = vm.rundown().tree().snapshot();
        vm.take_effects();
        let config = Config::new();
        assert_eq!(
            host.run(MenuCommand::InsertRepositoryChanges, &config, &mut vm),
            Handled::Yes
        );
        assert!(vm.take_effects().is_empty());
        assert_eq!(vm.rundown().tree().snapshot(), before);
        assert_eq!(host.run(MenuCommand::Play, &config, &mut vm), Handled::No);
        assert_eq!(host.take_menu_state(&vm), Some(menu_state(false)));
        assert_eq!(host.take_menu_state(&vm), None);
        assert_eq!(host.source_count(), 0);
    }
}
