//! Rundown files in the window: File > New Rundown, Open Rundown..., Open
//! Recent Rundown, Save, Save As..., Rundown > Reload Rundown and Close
//! Rundown, the auto-save timer, the "Recover Rundowns" offer at startup, and
//! the "unsaved changes" prompts on closing a rundown and on quitting.
//!
//! The file logic is `caspar_rundown_io`'s; this module is the part of
//! `MainWindow` and `RundownWidget` that runs it: it picks the tab
//! (`RundownWidget::saveRundown` acts on the focused pane's current tab),
//! shows the file dialogs and the prompts, and turns the window's close box
//! into `MainWindow::closeEvent` -> `checkForSaveBeforeQuit`.
//!
//! The tabs are behind [`RundownTabs`], so the same flow runs over one tab
//! (each tab of the window's workspace).
//!
//! A `QMessageBox::exec()` blocks; an egui frame cannot. So a prompt is a
//! [`Dialog`] this module draws each frame, and the step after it waits in
//! `RundownFiles` until it is answered. File dialogs are native, through
//! [`FileDialogs`], but do not block: `QFileDialog` ran a nested event loop
//! that kept every timer and socket served, so the step that asked waits
//! in `RundownFiles` and runs again once the dialog is answered
//! ([`RundownFiles::resume`]), while the window's playout carries on
//! ([`crate::picker`]).

use std::collections::VecDeque;
use std::task::Poll;
use std::time::{Duration, Instant};

use caspar_panel_rundown::unsaved::{self, PromptKind, UnsavedPrompt};
use caspar_rundown_io::autosave::{self, AutoSaveTimer};
use caspar_rundown_io::open::{open_request, OpenRequest};
use caspar_rundown_io::{
    Answer, Env, Events, FileDialog, Opened, QuitCheck, QuitStep, Recovered, RecoveryChoice,
    RecoveryOffer, RundownFile, SaveOutcome, SaveRequest, Store, Tab,
};
use eframe::egui;

use crate::shell::StatusMessage;

/// When the recovery offer comes: `QTimer::singleShot(500, ...)` after the
/// window is up.
pub const RECOVERY_AFTER: Duration = Duration::from_millis(500);

/// What a new tab request gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewTab<K> {
    /// `NewRundownEvent`: a new, empty tab, now current in the focused pane.
    Ready(K),
    /// This tab has to be closed first to make room (the one-tab shell):
    /// close it the way Close Rundown does, then ask again.
    CloseFirst(K),
    /// `Rundown::MAX_NUMBER_OF_RUNDONWS` tabs are open (the menu entries are
    /// off then; a stray shortcut does nothing).
    Full,
}

/// The rundown tabs, as far as their files are concerned.
pub trait RundownTabs {
    /// Names a tab for as long as it is open.
    type Key: Clone + PartialEq + std::fmt::Debug;

    /// Every open tab: the primary pane's in tab order, then the secondary
    /// pane's (`checkForSaveBeforeQuit` and `autoSaveTick` go in this order).
    fn keys(&self) -> Vec<Self::Key>;
    /// The focused pane's current tab.
    fn active(&self) -> Option<Self::Key>;
    /// The tab's text as the tab bar shows it, lock mark included.
    fn tab_text(&self, key: &Self::Key) -> Option<String>;
    /// A tab's file state and rows.
    fn file(&mut self, key: &Self::Key) -> Option<(&mut RundownFile, &mut dyn Tab)>;
    /// Every tab's file state and rows, in [`keys`](Self::keys) order.
    fn files(&mut self) -> Vec<(&mut RundownFile, &dyn Tab)>;
    /// A tab's file state, its rows only read: unlike [`file`](Self::file)
    /// this does not mark the rows to be built again, which costs a
    /// 2,000-row tab 15 ms (the auto-save reads every tab).
    fn read(&mut self, key: &Self::Key) -> Option<(&mut RundownFile, &dyn Tab)> {
        let at = self.keys().iter().position(|k| k == key)?;
        self.files().into_iter().nth(at)
    }
    /// `NewRundownEvent`.
    fn new_tab(&mut self) -> NewTab<Self::Key>;
    /// Takes the tab away without asking anything (`delete pane->widget`).
    fn remove_tab(&mut self, key: &Self::Key);
    /// `ActiveRundownChangedEvent`: the focused tab now belongs to `path`.
    fn active_rundown_changed(&mut self, path: &str);
    /// Brings the tab to the front of its pane and focuses that pane, so
    /// [`active_rundown_changed`](Self::active_rundown_changed) names it (a
    /// new tab is already there: `NewRundownEvent` makes it current).
    fn make_active(&mut self, key: &Self::Key);
    /// `RundownTreeWidget::reloadRundown` before the file is read: rows and
    /// play state cleared.
    fn clear_for_reload(&mut self, key: &Self::Key);
    /// `RundownTreeWidget::reloadRundown` after the file is read: the first
    /// row is made current once more (`openRundown` already did it once), as
    /// `setCurrentItem` selects it for the keys held.
    fn current_first_after_reload(&mut self, _key: &Self::Key) {}
    /// The recent rundowns, newest first, for the menus that list them.
    fn set_recent(&mut self, _recent: &[String]) {}
}

/// The native file dialogs (`QFileDialog::getOpenFileName` /
/// `getSaveFileName`). Each answers the chosen path, or an empty string, or
/// [`Poll::Pending`] while the dialog is up: the caller asks again with the
/// same dialog later ([`crate::picker`]).
pub trait FileDialogs {
    /// `QFileDialog::getOpenFileName`.
    fn open(&mut self, dialog: &FileDialog) -> Poll<String>;
    /// `QFileDialog::getSaveFileName`.
    fn save(&mut self, dialog: &FileDialog) -> Poll<String>;
}

/// Where a dialog given `start` opens, as `QFileDialog` takes it: a folder
/// opens there; a path whose parent is a folder opens in that folder with
/// the file name filled in (Export Run Sheet's `<folder>/<name> run
/// sheet.pdf`); anything else is the name only (Export Preset's name).
fn start_of(start: &str) -> (Option<&str>, Option<&str>) {
    let path = std::path::Path::new(start);
    if start.is_empty() || path.is_dir() {
        return (Some(start), None);
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if !parent.as_os_str().is_empty() && parent.is_dir() => {
            let cut = start.len() - name.len();
            let folder = start[..cut].trim_end_matches(['/', '\\']);
            (
                Some(if folder.is_empty() {
                    &start[..cut]
                } else {
                    folder
                }),
                Some(&start[cut..]),
            )
        }
        _ => (None, Some(start)),
    }
}

/// [`FileDialogs`] on the operating system's own dialogs.
pub struct NativeDialogs;

impl NativeDialogs {
    fn dialog(
        dialog: &FileDialog,
        request: fn(&str) -> crate::picker::Request,
    ) -> crate::picker::Request {
        // "Rundown (*.xml)"
        let (name, patterns) = dialog
            .filter
            .split_once(" (")
            .unwrap_or((dialog.filter, "*.xml)"));
        let extensions: Vec<&str> = patterns
            .trim_end_matches(')')
            .split_whitespace()
            .map(|p| p.trim_start_matches("*."))
            .collect();
        let native = request(dialog.title).filter(name, &extensions);
        // Qt takes a file name in place of the folder as the name the save
        // dialog starts on (Export Preset passes the preset's name).
        let (directory, file_name) = start_of(&dialog.directory);
        let native = match directory {
            Some(directory) => native.directory(directory),
            None => native,
        };
        match file_name {
            Some(name) => native.file_name(name),
            None => native,
        }
    }
}

impl FileDialogs for NativeDialogs {
    fn open(&mut self, dialog: &FileDialog) -> Poll<String> {
        let request = Self::dialog(dialog, crate::picker::Request::open_file);
        crate::picker::ask(&request).map(crate::picker::qt_answer)
    }

    fn save(&mut self, dialog: &FileDialog) -> Poll<String> {
        let request = Self::dialog(dialog, crate::picker::Request::save_file);
        crate::picker::ask(&request).map(crate::picker::qt_answer)
    }
}

/// The store when the window runs without a database (the mock shell):
/// nothing set, nothing recent.
pub struct NoStore;

impl Store for NoStore {
    fn config(&self, _name: &str) -> String {
        String::new()
    }
    fn open_recent(&self) -> Vec<String> {
        Vec::new()
    }
    fn insert_open_recent(&self, _path: &str) {}
    fn delete_open_recent(&self) {}
}

/// What one call into `caspar_rundown_io` said, applied once it returns.
#[derive(Default)]
struct Collected {
    status: Vec<String>,
    active: Vec<String>,
    warnings: Vec<(String, String)>,
}

impl Events for Collected {
    fn status(&mut self, message: &str) {
        self.status.push(message.to_string());
    }
    fn active_rundown_changed(&mut self, path: &str) {
        self.active.push(path.to_string());
    }
    fn warning(&mut self, title: &str, text: &str) {
        self.warnings.push((title.to_string(), text.to_string()));
    }
}

/// A box on screen, waiting for its answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog<K> {
    /// "Close Rundown" (`deleteTabFromPane`).
    Close(K, UnsavedPrompt),
    /// "Quit Application" (`checkForSaveBeforeQuit`).
    Quit(K, UnsavedPrompt),
    /// "Recover Rundowns" (`offerAutoSaveRecovery`).
    Recovery(RecoveryOffer),
    /// `QMessageBox::warning`.
    Warning {
        /// The window title.
        title: String,
        /// The message.
        text: String,
    },
}

/// An answer to a [`Dialog`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    /// An answer to an unsaved-changes prompt.
    Prompt(Answer),
    /// An answer to the recovery offer.
    Recovery(RecoveryChoice),
    /// The warning was acknowledged.
    Ok,
}

/// What waits for a tab to be closed first.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Then {
    New,
    Open(String),
}

/// A step waiting for its file dialog's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Waiting<K> {
    /// File > Open Rundown... (the `path` it was asked with).
    Open(String),
    /// Saving `key`, then what comes after.
    Save {
        key: K,
        save_as: bool,
        then: AfterSave,
    },
}

/// What a save that waited for its dialog goes on to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AfterSave {
    /// Nothing (File > Save).
    Nothing,
    /// The tab closes ("Close Rundown" answered Yes).
    Close,
    /// The quit check goes on.
    Quit,
}

/// How a save went.
enum Saved {
    Done(Option<SaveOutcome>),
    /// The save dialog is up.
    Waiting,
}

/// What the window does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Outcome {
    /// Every unsaved rundown has been dealt with: close the window now.
    pub close_window: bool,
}

/// The file side of the window, kept across frames.
pub struct RundownFiles<K> {
    home: String,
    /// Auto-save and recovery run only for the real client (with a
    /// database): the mock shell has nothing worth recovering and must not
    /// touch the operator's AutoSave folder.
    real: bool,
    timer: AutoSaveTimer,
    /// When to make the recovery offer; `None` once made, or in a safe start.
    recovery_at: Option<Instant>,
    dialog: Option<Dialog<K>>,
    warnings: VecDeque<(String, String)>,
    quit: Option<QuitCheck<K>>,
    /// The quit check said yes: the next close request goes through.
    quitting: bool,
    after_close: Option<Then>,
    status: Vec<StatusMessage>,
    recent: Vec<String>,
    /// Tabs a rundown file was read into (`openRundown` got as far as
    /// `checkMissingMedia()`), oldest first.
    read: Vec<K>,
    /// A step waiting for a file dialog.
    waiting: Option<Waiting<K>>,
    /// This client's claim on the recovery folder, so that another client
    /// running on the same home leaves its copies alone and it leaves theirs
    /// (work item 292). Let go when the window goes.
    _session: Option<caspar_rundown_io::Session>,
    /// An auto-save tick running on another thread.
    auto_save_job: Option<AutoSaveJob<K>>,
    /// Recovery copies a crashed run left that this run has not recovered
    /// or deleted: found at startup, and still there after the offer was
    /// answered (Not Now, a copy that would not open, one with no tab of its
    /// own). Neither a quit nor an auto-save tick removes or overwrites
    /// them, so the next start offers them again (DIFFERENCES.md).
    kept: Vec<String>,
}

/// An auto-save tick that runs away from the window's thread: first each
/// tab's rows are copied, a couple of tabs a frame, then a thread
/// serialises, hashes and writes them.
enum AutoSaveJob<K> {
    /// `left` still to copy, in order; `copied` done.
    Copying {
        left: std::collections::VecDeque<K>,
        copied: Vec<(K, autosave::Detached)>,
    },
    /// The tabs it covers, in order, and the thread.
    Writing {
        keys: Vec<K>,
        thread: std::thread::JoinHandle<autosave::DetachedOutcome>,
    },
    /// Written, waited for where the tabs were out of reach (Settings
    /// closing): taken into the tabs on the next frame.
    Written {
        keys: Vec<K>,
        outcome: autosave::DetachedOutcome,
    },
}

/// Tabs whose rows one frame copies for auto-save: a 2,000-item tab takes
/// about 2 ms, ten took 21 ms in one frame (item 288).
const COPIES_PER_FRAME: usize = 2;

impl<K: Clone + PartialEq + std::fmt::Debug> RundownFiles<K> {
    /// `real` with a database; `safe_start` leaves the recovery copies for the
    /// next normal start. `now` is when the window came up.
    pub fn new(home: impl Into<String>, real: bool, safe_start: bool, now: Instant) -> Self {
        let home = home.into();
        RundownFiles {
            _session: real
                .then(|| caspar_rundown_io::Session::claim(&home))
                .flatten(),
            home,
            real,
            timer: AutoSaveTimer::new(),
            recovery_at: (real && !safe_start).then(|| now + RECOVERY_AFTER),
            dialog: None,
            warnings: VecDeque::new(),
            quit: None,
            quitting: false,
            after_close: None,
            status: Vec::new(),
            recent: Vec::new(),
            read: Vec::new(),
            waiting: None,
            auto_save_job: None,
            kept: Vec::new(),
        }
        .keeping_pending()
    }

    fn keeping_pending(mut self) -> Self {
        if self.real {
            self.kept = autosave::pending(&self.home);
        }
        self
    }

    /// The recovery copies kept from a crashed run (see the field).
    pub fn kept_copies(&self) -> &[String] {
        &self.kept
    }

    /// The tabs a rundown file was read into since the last call: File >
    /// Open, Reload Rundown and a recovered auto-save, whether or not the XML
    /// loaded. `openRundown` ends with `checkMissingMedia()` for each
    /// ([`crate::host::missing_media`]).
    pub fn take_read(&mut self) -> Vec<K> {
        std::mem::take(&mut self.read)
    }

    /// `QDir::homePath()` the files are under.
    pub fn home(&self) -> &str {
        &self.home
    }

    /// Status bar lines since the last call.
    pub fn take_status(&mut self) -> Vec<StatusMessage> {
        std::mem::take(&mut self.status)
    }

    /// The recent rundowns as last read, newest first.
    pub fn recent(&self) -> &[String] {
        &self.recent
    }

    /// The box on screen, if any.
    pub fn dialog(&self) -> Option<&Dialog<K>> {
        self.dialog.as_ref()
    }

    /// A box is up, or a file dialog this module asked for: the window's
    /// shortcuts wait.
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_some() || self.waiting.is_some()
    }

    /// A step is waiting for its file dialog.
    pub fn waiting_for_dialog(&self) -> bool {
        self.waiting.is_some()
    }

    /// Once a pass: the step waiting for a file dialog asks again, and goes
    /// on once the dialog was answered.
    pub fn resume<T: RundownTabs<Key = K>>(
        &mut self,
        tabs: &mut T,
        store: &dyn Store,
        dialogs: &mut dyn FileDialogs,
    ) -> Outcome {
        match self.waiting.take() {
            None => Outcome::default(),
            Some(Waiting::Open(path)) => {
                self.open(tabs, store, dialogs, &path);
                Outcome::default()
            }
            Some(Waiting::Save { key, save_as, then }) => {
                match self.save_tab(tabs, store, dialogs, &key, save_as, then) {
                    Saved::Waiting => Outcome::default(),
                    Saved::Done(outcome) => {
                        self.after_save(tabs, store, dialogs, &key, then, outcome)
                    }
                }
            }
        }
    }

    fn after_save<T: RundownTabs<Key = K>>(
        &mut self,
        tabs: &mut T,
        store: &dyn Store,
        dialogs: &mut dyn FileDialogs,
        key: &K,
        then: AfterSave,
        outcome: Option<SaveOutcome>,
    ) -> Outcome {
        match then {
            AfterSave::Nothing => Outcome::default(),
            AfterSave::Close => {
                self.close_after_save(tabs, store, key, outcome);
                self.next_warning();
                Outcome::default()
            }
            AfterSave::Quit => {
                if self.quit_save_went_on(outcome) {
                    self.step_quit(tabs, store, dialogs)
                } else {
                    Outcome::default()
                }
            }
        }
    }

    /// Has the auto-save timer fire on the next frame (stress runs, tests).
    pub fn auto_save_soon(&mut self, now: Instant) {
        self.timer.fire_at(now);
    }

    /// The auto-save timer, for its interval.
    pub fn timer(&self) -> &AutoSaveTimer {
        &self.timer
    }

    /// `applyAutoSaveSettings()`: at startup and after Settings is closed.
    pub fn apply_settings(&mut self, store: &dyn Store, now: Instant) {
        // Turned off, the timer clears the copies: not while one is written,
        // so only then does the write have to end first. Otherwise the job
        // finishes on its own thread, and playout is not held up while it
        // writes every tab. The original's tick ran to its end (copies
        // recorded in the tabs, closed tabs' copies removed) before Settings
        // could close, so what the thread wrote is always taken into the
        // tabs on a later frame, never dropped.
        let turning_off = self.real && !autosave::enabled(store);
        if !turning_off {
            // The job finishes on its own.
        } else if let Some(AutoSaveJob::Writing { keys, thread }) = self.auto_save_job.take() {
            #[allow(
                clippy::disallowed_methods,
                reason = "auto-save turned off in Settings: the write in flight ends before its copies are cleared"
            )]
            let joined = thread.join();
            if let Ok(outcome) = joined {
                self.auto_save_job = Some(AutoSaveJob::Written { keys, outcome });
            }
        }
        if self.real {
            self.timer.apply_keeping(store, &self.home, now, &self.kept);
        }
    }

    /// `refreshOpenRecent` / `openRecentMenuHovered`: read the list again.
    pub fn refresh_recent<T: RundownTabs<Key = K>>(&mut self, tabs: &mut T, store: &dyn Store) {
        self.recent = store.open_recent();
        tabs.set_recent(&self.recent);
    }

    /// `clearOpenRecent`: the database's list emptied, then read again so
    /// every menu that lists it is empty too.
    pub fn clear_recent<T: RundownTabs<Key = K>>(&mut self, tabs: &mut T, store: &dyn Store) {
        store.delete_open_recent();
        self.refresh_recent(tabs, store);
    }

    fn env_call<T: RundownTabs<Key = K>, R>(
        &mut self,
        tabs: &mut T,
        store: &dyn Store,
        key: &K,
        f: impl FnOnce(&mut RundownFile, &mut dyn Tab, &mut Env) -> R,
    ) -> Option<R> {
        let mut events = Collected::default();
        let result = {
            let (file, tab) = tabs.file(key)?;
            let mut env = Env {
                store,
                events: &mut events,
                home: &self.home,
                now: chrono::Local::now().naive_local(),
            };
            f(file, tab, &mut env)
        };
        self.apply(events, tabs);
        Some(result)
    }

    fn apply<T: RundownTabs<Key = K>>(&mut self, events: Collected, tabs: &mut T) {
        for path in events.active {
            tabs.active_rundown_changed(&path);
        }
        for text in events.status {
            // `StatusbarEvent(text)`: three seconds. An empty one is a
            // message too: the line shows only its time and the history
            // keeps an empty row, as in the original.
            self.status.push(StatusMessage::new(text));
        }
        self.warnings.extend(events.warnings);
        self.next_warning();
    }

    /// A warning box, as a failed open or save raises it.
    #[cfg(test)]
    pub(crate) fn warn(&mut self, title: &str, text: &str) {
        self.warnings
            .push_back((title.to_string(), text.to_string()));
        self.next_warning();
    }

    fn next_warning(&mut self) {
        if self.dialog.is_none() {
            if let Some((title, text)) = self.warnings.pop_front() {
                self.dialog = Some(Dialog::Warning { title, text });
            }
        }
    }

    /// `RundownTreeWidget::saveRundown(saveAs)` on one tab, dialog included.
    /// While the dialog is up the save waits, with `then` to go on to.
    fn save_tab<T: RundownTabs<Key = K>>(
        &mut self,
        tabs: &mut T,
        store: &dyn Store,
        dialogs: &mut dyn FileDialogs,
        key: &K,
        save_as: bool,
        then: AfterSave,
    ) -> Saved {
        let Some(request) = self.env_call(tabs, store, key, |file, tab, env| {
            file.save_request(save_as, tab, env)
        }) else {
            return Saved::Done(None);
        };
        let path = match request {
            SaveRequest::Nothing => return Saved::Done(None),
            SaveRequest::Path(path) => path,
            SaveRequest::Ask(dialog) => match dialogs.save(&dialog) {
                Poll::Ready(path) => path,
                Poll::Pending => {
                    self.waiting = Some(Waiting::Save {
                        key: key.clone(),
                        save_as,
                        then,
                    });
                    return Saved::Waiting;
                }
            },
        };
        let outcome = self.env_call(tabs, store, key, |file, tab, env| {
            file.save_to(&path, tab, env)
        });
        if let Some(SaveOutcome::Saved(_)) = outcome {
            self.refresh_recent(tabs, store);
        }
        Saved::Done(outcome)
    }

    /// File > Save / Save As... (`SaveRundownEvent`): the focused tab.
    pub fn save<T: RundownTabs<Key = K>>(
        &mut self,
        tabs: &mut T,
        store: &dyn Store,
        dialogs: &mut dyn FileDialogs,
        save_as: bool,
    ) -> Option<SaveOutcome> {
        if self.waiting.is_some() {
            return None;
        }
        let key = tabs.active()?;
        match self.save_tab(tabs, store, dialogs, &key, save_as, AfterSave::Nothing) {
            Saved::Done(outcome) => outcome,
            Saved::Waiting => None,
        }
    }

    /// File > New Rundown (`NewRundownEvent`).
    pub fn new_rundown<T: RundownTabs<Key = K>>(&mut self, tabs: &mut T, store: &dyn Store) {
        self.then(Then::New, tabs, store, true);
    }

    /// File > Open Rundown... (empty `path`) and Open Recent Rundown
    /// (`RundownWidget::openRundown(OpenRundownEvent)`).
    pub fn open<T: RundownTabs<Key = K>>(
        &mut self,
        tabs: &mut T,
        store: &dyn Store,
        dialogs: &mut dyn FileDialogs,
        path: &str,
    ) {
        if self.waiting.is_some() {
            return;
        }
        let asked = path;
        let path = match open_request(path, store, &self.home) {
            OpenRequest::Path(path) => path,
            OpenRequest::Ask(dialog) => match dialogs.open(&dialog) {
                Poll::Ready(path) => path,
                Poll::Pending => {
                    self.waiting = Some(Waiting::Open(asked.to_string()));
                    return;
                }
            },
        };
        if path.is_empty() {
            return;
        }
        self.then(Then::Open(path), tabs, store, true);
    }

    fn then<T: RundownTabs<Key = K>>(
        &mut self,
        then: Then,
        tabs: &mut T,
        store: &dyn Store,
        may_close: bool,
    ) {
        let key = match tabs.new_tab() {
            NewTab::Ready(key) => key,
            NewTab::Full => return,
            NewTab::CloseFirst(key) => {
                if may_close && self.after_close.is_none() && self.dialog.is_none() {
                    self.after_close = Some(then);
                    self.close_tab(tabs, store, key);
                }
                return;
            }
        };
        if let Then::Open(path) = then {
            // RundownWidget::openRundown names the new tab after the file
            // before reading it.
            tabs.active_rundown_changed(&path);
            let opened = self.env_call(tabs, store, &key, |file, tab, env| {
                file.open(&path, tab, env)
            });
            if matches!(opened, Some(Opened::Read { .. })) {
                self.read.push(key);
            }
            self.refresh_recent(tabs, store);
        }
    }

    /// Rundown > Close Rundown (`RundownWidget::closeRundown`): the focused
    /// tab, and never the last one.
    pub fn close_rundown<T: RundownTabs<Key = K>>(&mut self, tabs: &mut T, store: &dyn Store) {
        if tabs.keys().len() <= 1 {
            return;
        }
        if let Some(key) = tabs.active() {
            self.close_tab(tabs, store, key);
        }
    }

    /// `RundownWidget::deleteTabFromPane`: asks first when the tab has
    /// unsaved changes. For the tab port's close buttons too.
    pub fn close_tab<T: RundownTabs<Key = K>>(&mut self, tabs: &mut T, store: &dyn Store, key: K) {
        if self.dialog.is_some() || self.waiting.is_some() {
            return;
        }
        let unsaved = match tabs.file(&key) {
            Some((file, tab)) => file.check_for_save(tab),
            None => return,
        };
        if unsaved {
            let text = tabs.tab_text(&key).unwrap_or_default();
            self.dialog = Some(Dialog::Close(
                key,
                UnsavedPrompt::new(PromptKind::CloseRundown, text),
            ));
        } else {
            self.closed(tabs, store, &key);
        }
    }

    fn closed<T: RundownTabs<Key = K>>(&mut self, tabs: &mut T, store: &dyn Store, key: &K) {
        tabs.remove_tab(key);
        if let Some(then) = self.after_close.take() {
            // Asked once: a tab still in the way now is left alone.
            self.then(then, tabs, store, false);
        }
    }

    /// Rundown > Reload Rundown (`RundownWidget::reloadRundown`): the
    /// focused tab's file read again. A repository rundown reloads through
    /// its download, which is the repository host's.
    pub fn reload<T: RundownTabs<Key = K>>(&mut self, tabs: &mut T, store: &dyn Store) {
        let Some(key) = tabs.active() else {
            return;
        };
        self.reload_tab(tabs, store, &key);
    }

    /// [`reload`](Self::reload) for `key`, whichever tab is in front.
    pub fn reload_tab<T: RundownTabs<Key = K>>(
        &mut self,
        tabs: &mut T,
        store: &dyn Store,
        key: &K,
    ) {
        let key = key.clone();
        let Some((file, _)) = tabs.file(&key) else {
            return;
        };
        if file.is_untitled() || file.is_repository_rundown() {
            return;
        }
        self.status.push(StatusMessage::new("Reloading rundown..."));
        tabs.clear_for_reload(&key);
        let opened = self.env_call(tabs, store, &key, |file, tab, env| file.reload(tab, env));
        if matches!(opened, Some(Some(Opened::Read { .. }))) {
            self.read.push(key.clone());
        }
        tabs.current_first_after_reload(&key);
        self.status.push(StatusMessage::new(""));
    }

    /// Quitting was agreed to: every unsaved rundown was dealt with.
    pub fn quitting(&self) -> bool {
        self.quitting
    }

    /// The quit check is still asking about unsaved rundowns.
    pub fn quit_in_progress(&self) -> bool {
        self.quit.is_some()
    }

    /// The window's close box or File > Quit (`MainWindow::closeEvent`).
    /// True when the window may close now; otherwise the close is cancelled
    /// and the quit check runs.
    pub fn close_requested<T: RundownTabs<Key = K>>(
        &mut self,
        tabs: &mut T,
        store: &dyn Store,
        dialogs: &mut dyn FileDialogs,
    ) -> bool {
        // A clean quit clears the recovery copies: the copies being written
        // are written first.
        self.finish_auto_save(tabs, true);
        if self.quitting {
            return true;
        }
        // A save dialog of the quit check (or of anything else) is up: the
        // close waits for it, as the original's close box does behind a
        // modal dialog.
        if self.waiting.is_some() {
            return false;
        }
        if self.quit.is_none() {
            // A box that is up (a close prompt, the recovery offer) is
            // dropped: the quit check asks about every tab itself.
            match self.dialog.take() {
                Some(Dialog::Close(..)) => self.after_close = None,
                // Asked again once the window is back to itself, if the
                // quit is cancelled; the copies stay either way.
                Some(Dialog::Recovery(_)) => self.recovery_at = Some(Instant::now()),
                Some(Dialog::Warning { title, text }) => {
                    self.warnings.push_front((title, text));
                }
                Some(Dialog::Quit(..)) | None => {}
            }
            let check = QuitCheck::new(tabs.keys()).keeping(self.kept.clone());
            // A window without a database never auto-saves: the copies in
            // the folder belong to another run, not to this quit.
            self.quit = Some(if self.real {
                check
            } else {
                check.without_clearing()
            });
        }
        self.step_quit(tabs, store, dialogs).close_window
    }

    fn step_quit<T: RundownTabs<Key = K>>(
        &mut self,
        tabs: &mut T,
        store: &dyn Store,
        dialogs: &mut dyn FileDialogs,
    ) -> Outcome {
        loop {
            let Some(check) = self.quit.as_mut() else {
                return Outcome::default();
            };
            let home = self.home.clone();
            let step = check.next(&home, |key| {
                let text = tabs.tab_text(key)?;
                let (file, tab) = tabs.file(key)?;
                Some((file.check_for_save(tab), text))
            });
            match step {
                QuitStep::Ask(key, _) => {
                    // A warning a save just raised waits behind the prompt
                    // rather than being replaced by it.
                    if let Some(Dialog::Warning { title, text }) = self.dialog.take() {
                        self.warnings.push_front((title, text));
                    }
                    let text = tabs.tab_text(&key).unwrap_or_default();
                    self.dialog = Some(Dialog::Quit(
                        key,
                        UnsavedPrompt::new(PromptKind::QuitApplication, text),
                    ));
                    return Outcome::default();
                }
                QuitStep::Save(key) => {
                    match self.save_tab(tabs, store, dialogs, &key, false, AfterSave::Quit) {
                        Saved::Waiting => return Outcome::default(),
                        Saved::Done(outcome) => {
                            if !self.quit_save_went_on(outcome) {
                                return Outcome::default();
                            }
                        }
                    }
                }
                QuitStep::Abort => {
                    self.quit = None;
                    return Outcome::default();
                }
                QuitStep::Quit => {
                    self.quit = None;
                    self.quitting = true;
                    // A recovery offer dropped for the quit must not come
                    // back over the closing window (Enter there is Open).
                    self.recovery_at = None;
                    // Nothing more to recover once quitting was agreed to.
                    self.timer = AutoSaveTimer::new();
                    return Outcome { close_window: true };
                }
            }
        }
    }

    /// Yes in the quit box: saves the tab, and stops quitting when it was
    /// not saved (dialog cancelled, file not written). The original quits
    /// all the same and the rundown is gone (DIFFERENCES.md).
    /// Whether the quit check goes on after a save of the quit prompt: not
    /// when the save was cancelled or failed.
    fn quit_save_went_on(&mut self, outcome: Option<SaveOutcome>) -> bool {
        match outcome {
            Some(SaveOutcome::Saved(_)) | None => true,
            Some(SaveOutcome::Cancelled | SaveOutcome::Failed(_)) => {
                self.quit = None;
                self.status.push(
                    StatusMessage::timed("Rundown not saved: the client stays open", 10000)
                        .important(),
                );
                false
            }
        }
    }

    /// "Close Rundown" answered Yes, once the save is done: closed only once
    /// saved. The original closes whatever came of the save, so a cancelled
    /// dialog or a full disk loses the rundown (DIFFERENCES.md).
    fn close_after_save<T: RundownTabs<Key = K>>(
        &mut self,
        tabs: &mut T,
        store: &dyn Store,
        key: &K,
        outcome: Option<SaveOutcome>,
    ) {
        match outcome {
            Some(SaveOutcome::Saved(_)) | None => self.closed(tabs, store, key),
            Some(SaveOutcome::Cancelled | SaveOutcome::Failed(_)) => {
                self.after_close = None;
                self.status
                    .push(StatusMessage::new("Rundown not saved: left open"));
            }
        }
    }

    /// The answer to the box on screen.
    pub fn answer<T: RundownTabs<Key = K>>(
        &mut self,
        reply: Reply,
        tabs: &mut T,
        store: &dyn Store,
        dialogs: &mut dyn FileDialogs,
    ) -> Outcome {
        let Some(dialog) = self.dialog.take() else {
            return Outcome::default();
        };
        let outcome = match (dialog, reply) {
            (Dialog::Close(key, _), Reply::Prompt(answer)) => {
                match answer {
                    Answer::Yes => {
                        if let Saved::Done(outcome) =
                            self.save_tab(tabs, store, dialogs, &key, false, AfterSave::Close)
                        {
                            self.close_after_save(tabs, store, &key, outcome);
                        }
                    }
                    Answer::No => self.closed(tabs, store, &key),
                    Answer::Cancel => self.after_close = None,
                }
                Outcome::default()
            }
            (Dialog::Quit(..), Reply::Prompt(answer)) => {
                let step = self.quit.as_mut().and_then(|check| check.answer(answer));
                match step {
                    Some(QuitStep::Save(key)) => {
                        match self.save_tab(tabs, store, dialogs, &key, false, AfterSave::Quit) {
                            Saved::Waiting => Outcome::default(),
                            Saved::Done(outcome) => {
                                if self.quit_save_went_on(outcome) {
                                    self.step_quit(tabs, store, dialogs)
                                } else {
                                    Outcome::default()
                                }
                            }
                        }
                    }
                    Some(QuitStep::Abort) => {
                        self.quit = None;
                        Outcome::default()
                    }
                    _ => self.step_quit(tabs, store, dialogs),
                }
            }
            (Dialog::Recovery(offer), Reply::Recovery(choice)) => {
                self.recover(&offer, choice, tabs, store);
                Outcome::default()
            }
            (dialog @ (Dialog::Close(..) | Dialog::Quit(..) | Dialog::Recovery(_)), _) => {
                // Not an answer to this box: it stays up.
                self.dialog = Some(dialog);
                return Outcome::default();
            }
            (Dialog::Warning { .. }, _) => Outcome::default(),
        };
        self.next_warning();
        outcome
    }

    fn recover<T: RundownTabs<Key = K>>(
        &mut self,
        offer: &RecoveryOffer,
        choice: RecoveryChoice,
        tabs: &mut T,
        store: &dyn Store,
    ) {
        let home = self.home.clone();
        let mut kept = 0;
        // The empty, never-saved tabs open now (the one every start opens
        // with): used once the window holds all the tabs it can. The C++
        // client then read the next copy into the last recovered tab and
        // deleted every copy, so ten rundowns came back as nine (item 288).
        let mut spare: VecDeque<K> = tabs
            .keys()
            .into_iter()
            .filter(|key| {
                tabs.read(key)
                    .is_some_and(|(file, tab)| file.is_untitled() && tab.top_level_count() == 0)
            })
            .collect();
        offer.resolve(choice, &home, |entry| {
            // `fireNewRundownEvent`, then openAutoSaveCopy on the new tab.
            let key = match tabs.new_tab() {
                NewTab::Ready(key) => key,
                NewTab::CloseFirst(_) | NewTab::Full => match spare.pop_front() {
                    // In front first, as a new tab would be: reading the
                    // copy names the front tab after the rundown.
                    Some(key) => {
                        tabs.make_active(&key);
                        key
                    }
                    None => {
                        kept += 1;
                        return Recovered::NotRead;
                    }
                },
            };
            spare.retain(|k| *k != key);
            let original = entry.original.as_deref();
            let recovered = self
                .env_call(tabs, store, &key, |file, tab, env| {
                    file.open_auto_save_copy(&entry.path, original, tab, env)
                })
                .unwrap_or(Recovered::NotRead);
            if recovered != Recovered::NotRead {
                self.read.push(key);
            }
            recovered
        });
        // What the answer left on disk stays kept: Not Now, copies that
        // would not open, and those with no tab of their own.
        self.kept.retain(|path| std::path::Path::new(path).exists());
        if kept > 0 {
            self.status.push(
                StatusMessage::timed(
                    format!(
                        "{kept} more recovered rundown{} need a tab of {}: kept for the next start",
                        if kept == 1 { "" } else { "s" },
                        if kept == 1 { "its own" } else { "their own" },
                    ),
                    20000,
                )
                .important(),
            );
        }
    }

    /// Once a frame: the recovery offer when it is due, and the auto-save
    /// tick. Returns when to look again.
    pub fn frame<T: RundownTabs<Key = K>>(
        &mut self,
        tabs: &mut T,
        store: &dyn Store,
        now: Instant,
    ) -> Option<Instant> {
        if let Some(at) = self.recovery_at {
            if now >= at && self.dialog.is_none() && !self.quitting {
                self.recovery_at = None;
                if let Some(offer) = RecoveryOffer::pending(&self.home) {
                    self.dialog = Some(Dialog::Recovery(offer));
                }
            }
        }
        // QTimer's timeout is not delivered while a modal box runs its own
        // loop; neither is the tick here.
        // A tick that finished on its own thread is taken in first: one
        // started below is collected on a later frame.
        self.finish_auto_save(tabs, false);
        if self.dialog.is_none() && self.waiting.is_none() && !self.quitting && self.timer.due(now)
        {
            // A tick still writing on its own thread lets this one pass: the
            // next one comes an interval later, as a QTimer's would after a
            // tick that ran long.
            if self.auto_save_job.is_none() && !self.start_auto_save(tabs, store) {
                let mut events = Collected::default();
                {
                    let mut env = Env {
                        store,
                        events: &mut events,
                        home: &self.home,
                        now: chrono::Local::now().naive_local(),
                    };
                    autosave::tick_keeping(&mut env, tabs.files(), &self.kept);
                }
                self.apply(events, tabs);
            }
        }
        // Copying rows for a tick: the next frame copies the next tabs.
        if matches!(self.auto_save_job, Some(AutoSaveJob::Copying { .. })) {
            return Some(now);
        }
        // Only what is still to come: a deadline that passed while a box is
        // up (the tick and the offer wait for it) would ask for a repaint
        // every frame. Answering the box repaints anyway.
        [self.recovery_at, self.timer.next()]
            .into_iter()
            .flatten()
            .filter(|at| *at > now)
            .min()
    }

    /// Starts an auto-save tick away from the window's thread: each tab's
    /// rows are copied here, a few tabs a frame, then serialised, hashed and
    /// written on a thread of its own (work item 288). False when it cannot
    /// (auto-save is off, or a tab cannot copy its rows), and the caller
    /// ticks here instead.
    fn start_auto_save<T: RundownTabs<Key = K>>(
        &mut self,
        tabs: &mut T,
        store: &dyn Store,
    ) -> bool {
        if !autosave::enabled(store) {
            return false;
        }
        let keys = tabs.keys();
        // Every tab must be able to copy its rows; ask the first one.
        let able = keys.first().is_none_or(|key| {
            tabs.read(key)
                .is_some_and(|(file, tab)| autosave::Detached::of(file, tab).is_some())
        });
        if !able {
            return false;
        }
        self.auto_save_job = Some(AutoSaveJob::Copying {
            left: keys.into(),
            copied: Vec::new(),
        });
        self.copy_for_auto_save(tabs);
        true
    }

    /// Copies the next tabs' rows for a tick being started; once every tab
    /// is copied, the thread starts.
    fn copy_for_auto_save<T: RundownTabs<Key = K>>(&mut self, tabs: &mut T) {
        let Some(AutoSaveJob::Copying { left, copied }) = self.auto_save_job.as_mut() else {
            return;
        };
        for _ in 0..COPIES_PER_FRAME {
            let Some(key) = left.pop_front() else {
                break;
            };
            // A tab closed since the tick started is left out. Read-only:
            // borrowing a tab mutably marks its rows to be built again,
            // which cost each copying frame 30 ms.
            if let Some(part) = tabs
                .read(&key)
                .and_then(|(file, tab)| autosave::Detached::of(file, tab))
            {
                copied.push((key, part));
            }
        }
        if !left.is_empty() {
            return;
        }
        let Some(AutoSaveJob::Copying { copied, .. }) = self.auto_save_job.take() else {
            return;
        };
        let (keys, detached): (Vec<K>, Vec<autosave::Detached>) = copied.into_iter().unzip();
        let home = self.home.clone();
        let kept = self.kept.clone();
        let now = chrono::Local::now().naive_local();
        let thread = std::thread::Builder::new()
            .name("auto-save".into())
            .spawn(move || {
                let outcome = autosave::tick_detached(&home, now, detached, &kept);
                caspar_core::wake::wake();
                outcome
            });
        if let Ok(thread) = thread {
            self.auto_save_job = Some(AutoSaveJob::Writing { keys, thread });
        }
    }

    /// Takes a finished auto-save tick's copies into the tabs' file state and
    /// its message to the status bar; with `wait`, waits for one still
    /// writing (and drops one still copying: nothing is written yet).
    fn finish_auto_save<T: RundownTabs<Key = K>>(&mut self, tabs: &mut T, wait: bool) {
        match self.auto_save_job.take() {
            None => {}
            Some(job @ AutoSaveJob::Copying { .. }) => {
                if !wait {
                    self.auto_save_job = Some(job);
                    self.copy_for_auto_save(tabs);
                }
            }
            Some(AutoSaveJob::Writing { keys, thread }) => {
                if !wait && !thread.is_finished() {
                    self.auto_save_job = Some(AutoSaveJob::Writing { keys, thread });
                    return;
                }
                #[allow(
                    clippy::disallowed_methods,
                    reason = "the thread has finished, or the caller asked to wait (quit)"
                )]
                let Ok(outcome) = thread.join() else {
                    return;
                };
                self.adopt_auto_save(tabs, &keys, outcome);
            }
            Some(AutoSaveJob::Written { keys, outcome }) => {
                self.adopt_auto_save(tabs, &keys, outcome);
            }
        }
    }

    fn adopt_auto_save<T: RundownTabs<Key = K>>(
        &mut self,
        tabs: &mut T,
        keys: &[K],
        outcome: autosave::DetachedOutcome,
    ) {
        let mut stray = Vec::new();
        for ((key, before), after) in keys.iter().zip(&outcome.before).zip(&outcome.after) {
            match tabs.read(key) {
                Some((file, _)) => stray.extend(autosave::adopt_detached(file, before, after)),
                None => stray.extend(autosave::orphaned(before, after)),
            }
        }
        if !stray.is_empty() {
            let kept: Vec<String> = tabs
                .keys()
                .iter()
                .filter_map(|key| Some(tabs.read(key)?.0.auto_save_path().to_lowercase()))
                .collect();
            for path in stray {
                if !path.is_empty() && !kept.contains(&path.to_lowercase()) {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
        for text in outcome.status {
            self.status.push(StatusMessage::new(text));
        }
    }

    /// Whether an auto-save tick is still writing on another thread.
    pub fn auto_save_running(&self) -> bool {
        self.auto_save_job.is_some()
    }

    /// Draws the box on screen, if any, and returns its answer once given.
    pub fn ui(&self, ctx: &egui::Context) -> Option<Reply> {
        match self.dialog.as_ref()? {
            Dialog::Close(_, prompt) | Dialog::Quit(_, prompt) => prompt.show(ctx).map(|answer| {
                Reply::Prompt(match answer {
                    unsaved::Answer::Save => Answer::Yes,
                    unsaved::Answer::Discard => Answer::No,
                    unsaved::Answer::Cancel => Answer::Cancel,
                })
            }),
            Dialog::Recovery(offer) => recovery_ui(ctx, offer).map(Reply::Recovery),
            Dialog::Warning { title, text } => warning_ui(ctx, title, text).then_some(Reply::Ok),
        }
    }
}

/// "Recover Rundowns": the attention icon, the text, the informative text,
/// and Open (accept role, the default), Delete (destructive) and Not Now
/// (reject, the escape button), every button `Qt::NoFocus`, in the
/// platform's order (macOS: Delete, a gap, Not Now, Open).
fn recovery_spec(offer: &RecoveryOffer) -> caspar_common::button_box::MessageSpec {
    use caspar_common::button_box::{ButtonRole, Icon, MessageSpec};
    let mut spec = MessageSpec::new(offer.title)
        .icon(Icon::Attention)
        .text(offer.text.as_str())
        .informative(offer.informative);
    let roles = [
        ButtonRole::Accept,
        ButtonRole::Destructive,
        ButtonRole::Reject,
    ];
    for ((label, _), role) in caspar_rundown_io::recovery::BUTTONS.iter().zip(roles) {
        spec.add_button(*label, role);
    }
    spec.default = Some(0);
    spec.escape = Some(2);
    spec.no_focus()
}

fn recovery_ui(ctx: &egui::Context, offer: &RecoveryOffer) -> Option<RecoveryChoice> {
    let id = egui::Id::NULL.with("caspar-recover-rundowns");
    let answer = caspar_common::dialog::message_box(ctx, id, || recovery_spec(offer))?;
    Some(caspar_rundown_io::recovery::BUTTONS[answer.index].1)
}

/// `QMessageBox::warning`: the text and OK. True once dismissed.
fn warning_ui(ctx: &egui::Context, title: &str, text: &str) -> bool {
    let id = egui::Id::NULL.with(("caspar-rundown-warning", title));
    caspar_common::dialog::message_box(ctx, id, || {
        caspar_common::button_box::MessageSpec::warning(title, text)
    })
    .is_some()
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    reason = "tests may wait for the auto-save thread"
)]
mod tests {
    use super::*;

    /// A save dialog given `<folder>/<name>` opens in the folder with the
    /// name filled in, as `QFileDialog::getSaveFileName` does (review of
    /// #436: Export Run Sheet's suggested path).
    #[test]
    fn a_start_path_splits_into_folder_and_name() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().to_string_lossy().replace('\\', "/");
        let file = format!("{folder}/Show run sheet.pdf");
        assert_eq!(start_of(&folder), (Some(folder.as_str()), None));
        assert_eq!(
            start_of(&file),
            (Some(folder.as_str()), Some("Show run sheet.pdf"))
        );
        assert_eq!(start_of("Preset name"), (None, Some("Preset name")));
        assert_eq!(start_of(""), (Some(""), None));
    }
    use std::collections::HashMap;

    /// A tab whose rows are the XML it was given; with `.1` its rows can be
    /// copied for auto-save on another thread.
    #[derive(Default)]
    struct Rows(String, bool);

    impl Tab for Rows {
        fn top_level_count(&self) -> usize {
            self.0.matches("<item>").count()
        }
        fn serialise(&self) -> Vec<u8> {
            self.0.clone().into_bytes()
        }
        fn paste(&mut self, xml: &str) -> Result<(), String> {
            self.0.push_str(xml);
            Ok(())
        }
        fn serialiser(&self) -> Option<caspar_rundown_io::Serialiser> {
            let bytes = self.0.clone().into_bytes();
            self.1
                .then(|| Box::new(move || bytes) as caspar_rundown_io::Serialiser)
        }
    }

    /// Tabs in one pane, at most `max` of them.
    struct Tabs {
        tabs: Vec<(u32, RundownFile, Rows)>,
        active: usize,
        next: u32,
        max: usize,
        /// Like the one-tab shell: never more than one, reused when empty.
        one: bool,
    }

    impl Tabs {
        fn new(max: usize) -> Self {
            Tabs {
                tabs: vec![(1, RundownFile::new(), Rows::default())],
                active: 0,
                next: 2,
                max,
                one: false,
            }
        }
        fn edit(&mut self, key: u32, xml: &str) {
            let tab = self.tabs.iter_mut().find(|t| t.0 == key).unwrap();
            tab.2 .0.push_str(xml);
        }
        fn path(&self, key: u32) -> String {
            let tab = self.tabs.iter().find(|t| t.0 == key).unwrap();
            tab.1.active_rundown().to_string()
        }
    }

    impl RundownTabs for Tabs {
        type Key = u32;
        fn keys(&self) -> Vec<u32> {
            self.tabs.iter().map(|t| t.0).collect()
        }
        fn active(&self) -> Option<u32> {
            self.tabs.get(self.active).map(|t| t.0)
        }
        fn tab_text(&self, key: &u32) -> Option<String> {
            self.tabs
                .iter()
                .find(|t| t.0 == *key)
                .map(|t| qtcompat::file_info::complete_base_name(t.1.active_rundown()).to_string())
        }
        fn file(&mut self, key: &u32) -> Option<(&mut RundownFile, &mut dyn Tab)> {
            self.tabs
                .iter_mut()
                .find(|t| t.0 == *key)
                .map(|t| (&mut t.1, &mut t.2 as &mut dyn Tab))
        }
        fn files(&mut self) -> Vec<(&mut RundownFile, &dyn Tab)> {
            self.tabs
                .iter_mut()
                .map(|t| (&mut t.1, &t.2 as &dyn Tab))
                .collect()
        }
        fn new_tab(&mut self) -> NewTab<u32> {
            if self.one {
                let (key, file, rows) = &self.tabs[0];
                return if file.is_untitled() && rows.top_level_count() == 0 {
                    NewTab::Ready(*key)
                } else {
                    NewTab::CloseFirst(*key)
                };
            }
            if self.tabs.len() >= self.max {
                return NewTab::Full;
            }
            let key = self.next;
            self.next += 1;
            self.tabs.push((key, RundownFile::new(), Rows::default()));
            self.active = self.tabs.len() - 1;
            NewTab::Ready(key)
        }
        fn remove_tab(&mut self, key: &u32) {
            if self.one {
                self.tabs[0] = (*key, RundownFile::new(), Rows::default());
                return;
            }
            self.tabs.retain(|t| t.0 != *key);
            self.active = self.active.min(self.tabs.len().saturating_sub(1));
        }
        fn active_rundown_changed(&mut self, _path: &str) {}
        fn make_active(&mut self, key: &u32) {
            if let Some(at) = self.tabs.iter().position(|t| t.0 == *key) {
                self.active = at;
            }
        }
        fn clear_for_reload(&mut self, key: &u32) {
            if let Some(t) = self.tabs.iter_mut().find(|t| t.0 == *key) {
                t.2 .0.clear();
            }
        }
    }

    struct Config(HashMap<&'static str, &'static str>);

    impl Store for Config {
        fn config(&self, name: &str) -> String {
            self.0.get(name).copied().unwrap_or_default().to_string()
        }
        fn open_recent(&self) -> Vec<String> {
            Vec::new()
        }
        fn insert_open_recent(&self, _path: &str) {}
        fn delete_open_recent(&self) {}
    }

    fn store() -> Config {
        Config(HashMap::new())
    }

    /// Answers each dialog with the next path, and counts them. While
    /// `held`, a dialog is up and not answered yet.
    #[derive(Default)]
    struct Answers {
        paths: VecDeque<String>,
        asked: Vec<&'static str>,
        held: bool,
    }

    impl Answers {
        fn next(&mut self, dialog: &FileDialog) -> Poll<String> {
            self.asked.push(dialog.title);
            if self.held {
                return Poll::Pending;
            }
            Poll::Ready(self.paths.pop_front().unwrap_or_default())
        }
    }

    impl FileDialogs for Answers {
        fn open(&mut self, dialog: &FileDialog) -> Poll<String> {
            self.next(dialog)
        }
        fn save(&mut self, dialog: &FileDialog) -> Poll<String> {
            self.next(dialog)
        }
    }

    const ROWS: &str = "<items><item>a</item></items>";

    struct Setup {
        _dir: tempfile::TempDir,
        home: String,
        files: RundownFiles<u32>,
        tabs: Tabs,
        store: Config,
        answers: Answers,
        now: Instant,
    }

    fn setup(real: bool, safe_start: bool) -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().replace('\\', "/");
        let now = Instant::now();
        Setup {
            files: RundownFiles::new(home.clone(), real, safe_start, now),
            home,
            _dir: dir,
            tabs: Tabs::new(8),
            store: store(),
            answers: Answers::default(),
            now,
        }
    }

    impl Setup {
        fn answer(&mut self, reply: Reply) -> Outcome {
            self.files
                .answer(reply, &mut self.tabs, &self.store, &mut self.answers)
        }
        fn close_requested(&mut self) -> bool {
            self.files
                .close_requested(&mut self.tabs, &self.store, &mut self.answers)
        }
        fn resume(&mut self) -> Outcome {
            self.files
                .resume(&mut self.tabs, &self.store, &mut self.answers)
        }
        fn path(&self, name: &str) -> String {
            format!("{}/{name}", self.home)
        }
        fn prompt_tab(&self) -> Option<(&'static str, u32)> {
            match self.files.dialog()? {
                Dialog::Close(key, _) => Some(("close", *key)),
                Dialog::Quit(key, _) => Some(("quit", *key)),
                _ => None,
            }
        }
    }

    #[test]
    fn save_asks_where_for_a_new_rundown_and_then_saves_in_place() {
        let mut s = setup(false, false);
        s.tabs.edit(1, ROWS);
        s.answers.paths.push_back(s.path("Show"));
        let saved = s.files.save(&mut s.tabs, &s.store, &mut s.answers, false);
        let path = s.path("Show.xml");
        assert_eq!(saved, Some(SaveOutcome::Saved(path.clone())));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), ROWS);
        assert_eq!(s.tabs.path(1), path);
        assert_eq!(s.answers.asked, ["Save Rundown"]);

        // Save again: no dialog. Save As: a dialog.
        s.tabs.edit(1, ROWS);
        s.files.save(&mut s.tabs, &s.store, &mut s.answers, false);
        assert_eq!(s.answers.asked.len(), 1);
        s.files.save(&mut s.tabs, &s.store, &mut s.answers, true);
        assert_eq!(s.answers.asked.len(), 2);
        assert!(s
            .files
            .take_status()
            .iter()
            .any(|m| m.text == "Saving rundown..."));
    }

    #[test]
    fn a_save_waits_for_its_dialog_without_blocking() {
        let mut s = setup(false, false);
        s.tabs.edit(1, ROWS);
        s.answers.held = true;
        assert_eq!(
            s.files.save(&mut s.tabs, &s.store, &mut s.answers, false),
            None
        );
        assert!(s.files.waiting_for_dialog());
        assert!(s.files.dialog_open());
        // Passes go by with the dialog up: nothing is saved, nothing else
        // starts (a second Save waits for the first).
        assert_eq!(s.resume(), Outcome::default());
        s.files.save(&mut s.tabs, &s.store, &mut s.answers, true);
        assert_eq!(s.tabs.path(1), caspar_rundown_io::DEFAULT_NAME);
        // Answered: the save goes on.
        s.answers.held = false;
        s.answers.paths.push_back(s.path("Show"));
        s.resume();
        assert!(!s.files.waiting_for_dialog());
        assert_eq!(s.tabs.path(1), s.path("Show.xml"));
        assert_eq!(std::fs::read_to_string(s.path("Show.xml")).unwrap(), ROWS);
    }

    #[test]
    fn open_waits_for_its_dialog_then_opens() {
        let mut s = setup(false, false);
        let path = s.path("Morning.xml");
        std::fs::write(&path, ROWS).unwrap();
        s.answers.held = true;
        s.files.open(&mut s.tabs, &s.store, &mut s.answers, "");
        assert_eq!(s.tabs.tabs.len(), 1);
        s.resume();
        assert_eq!(s.tabs.tabs.len(), 1);
        s.answers.held = false;
        s.answers.paths.push_back(path.clone());
        s.resume();
        assert_eq!(s.tabs.tabs.len(), 2);
        assert!(!s.files.waiting_for_dialog());
    }

    #[test]
    fn a_quit_waits_for_the_save_dialog_of_an_untitled_rundown() {
        let mut s = setup(true, false);
        s.files.new_rundown(&mut s.tabs, &s.store);
        s.tabs.edit(1, ROWS);
        s.tabs.edit(2, ROWS);
        assert!(!s.close_requested());
        assert_eq!(s.prompt_tab(), Some(("quit", 1)));
        s.answers.held = true;
        assert_eq!(s.answer(Reply::Prompt(Answer::Yes)), Outcome::default());
        assert!(s.files.waiting_for_dialog());
        // The close box again while the save dialog is up: nothing moves on.
        assert!(!s.close_requested());
        assert_eq!(s.prompt_tab(), None);
        assert_eq!(s.resume(), Outcome::default());
        // Saved: the quit check asks about the next one.
        s.answers.held = false;
        s.answers.paths.push_back(s.path("One.xml"));
        assert_eq!(s.resume(), Outcome::default());
        assert!(std::path::Path::new(&s.path("One.xml")).exists());
        assert_eq!(s.prompt_tab(), Some(("quit", 2)));
        assert_eq!(
            s.answer(Reply::Prompt(Answer::No)),
            Outcome { close_window: true }
        );
    }

    #[test]
    fn close_yes_closes_the_tab_once_its_save_dialog_is_answered() {
        let mut s = setup(false, false);
        s.files.new_rundown(&mut s.tabs, &s.store);
        s.tabs.edit(2, ROWS);
        s.files.close_rundown(&mut s.tabs, &s.store);
        assert_eq!(s.prompt_tab(), Some(("close", 2)));
        s.answers.held = true;
        s.answer(Reply::Prompt(Answer::Yes));
        assert_eq!(s.tabs.tabs.len(), 2);
        s.answers.held = false;
        s.answers.paths.push_back(s.path("Two.xml"));
        s.resume();
        assert_eq!(s.tabs.tabs.len(), 1);
    }

    #[test]
    fn an_empty_rundown_is_not_saved_and_a_cancelled_dialog_saves_nothing() {
        let mut s = setup(false, false);
        assert_eq!(
            s.files.save(&mut s.tabs, &s.store, &mut s.answers, false),
            None
        );
        assert!(s.answers.asked.is_empty());
        s.tabs.edit(1, ROWS);
        assert_eq!(
            s.files.save(&mut s.tabs, &s.store, &mut s.answers, false),
            Some(SaveOutcome::Cancelled)
        );
        assert!(s.tabs.path(1) == caspar_rundown_io::DEFAULT_NAME);
    }

    #[test]
    fn open_asks_for_a_file_and_opens_it_in_a_new_tab() {
        let mut s = setup(false, false);
        let path = s.path("Morning.xml");
        std::fs::write(&path, ROWS).unwrap();
        s.answers.paths.push_back(path.clone());
        s.files.open(&mut s.tabs, &s.store, &mut s.answers, "");
        assert_eq!(s.answers.asked, ["Open Rundown"]);
        assert_eq!(s.tabs.keys(), [1, 2]);
        assert_eq!(s.tabs.path(2), path);

        // Cancelled: nothing.
        s.files.open(&mut s.tabs, &s.store, &mut s.answers, "");
        assert_eq!(s.tabs.keys(), [1, 2]);
    }

    #[test]
    fn opening_says_so_for_the_default_three_seconds_then_clears() {
        let mut s = setup(false, false);
        let path = s.path("Morning.xml");
        std::fs::write(&path, ROWS).unwrap();
        s.files.take_status();
        s.files.open(&mut s.tabs, &s.store, &mut s.answers, &path);
        // `StatusbarEvent("Opening rundown...")` then `StatusbarEvent("")`,
        // each with the three-second default.
        assert_eq!(
            s.files.take_status(),
            vec![
                StatusMessage::new("Opening rundown..."),
                StatusMessage::new("")
            ]
        );

        s.files.reload(&mut s.tabs, &s.store);
        let texts: Vec<_> = s.files.take_status().into_iter().map(|m| m.text).collect();
        assert_eq!(
            texts.first().map(String::as_str),
            Some("Reloading rundown...")
        );
        assert_eq!(texts.last().map(String::as_str), Some(""));
    }

    // difference: ui/prompts-do-not-block
    #[test]
    fn a_rundown_read_from_a_file_asks_for_the_missing_media_scan() {
        let mut s = setup(false, false);
        let path = s.path("Morning.xml");
        std::fs::write(&path, ROWS).unwrap();
        // A file that is not there is never read: no scan.
        let gone = s.path("Gone.xml");
        s.files.open(&mut s.tabs, &s.store, &mut s.answers, &gone);
        assert!(s.files.take_read().is_empty());

        s.files.open(&mut s.tabs, &s.store, &mut s.answers, &path);
        let tab = s.tabs.active().unwrap();
        assert_eq!(s.files.take_read(), [tab]);
        assert!(s.files.take_read().is_empty());

        // Reload Rundown goes through openRundown too.
        s.files.reload(&mut s.tabs, &s.store);
        assert_eq!(s.files.take_read(), [tab]);
    }

    #[test]
    fn closing_an_unsaved_rundown_asks_first() {
        let mut s = setup(false, false);
        s.files.new_rundown(&mut s.tabs, &s.store);
        assert_eq!(s.tabs.keys(), [1, 2]);

        // Nothing in it: closed without asking.
        s.files.close_rundown(&mut s.tabs, &s.store);
        assert_eq!(s.tabs.keys(), [1]);
        // The last tab is never closed.
        s.tabs.edit(1, ROWS);
        s.files.close_rundown(&mut s.tabs, &s.store);
        assert_eq!(s.files.dialog(), None);

        s.files.new_rundown(&mut s.tabs, &s.store);
        let second = s.tabs.active().unwrap();
        s.tabs.edit(second, ROWS);
        s.files.close_rundown(&mut s.tabs, &s.store);
        assert_eq!(s.prompt_tab(), Some(("close", second)));
        match s.files.dialog() {
            Some(Dialog::Close(_, prompt)) => assert_eq!(
                prompt.kind.text(&prompt.tab_text),
                "You have unsaved changes in your New Rundown rundown. Do you want to save before you close?"
            ),
            other => panic!("{other:?}"),
        }
        s.answer(Reply::Prompt(Answer::Cancel));
        assert_eq!(s.tabs.keys(), [1, second]);
        assert_eq!(s.files.dialog(), None);

        s.files.close_rundown(&mut s.tabs, &s.store);
        s.answer(Reply::Prompt(Answer::No));
        assert_eq!(s.tabs.keys(), [1]);

        // Yes: saved, then closed.
        s.files.new_rundown(&mut s.tabs, &s.store);
        let third = s.tabs.active().unwrap();
        s.tabs.edit(third, ROWS);
        s.files.close_rundown(&mut s.tabs, &s.store);
        s.answers.paths.push_back(s.path("Kept.xml"));
        s.answer(Reply::Prompt(Answer::Yes));
        assert_eq!(s.tabs.keys(), [1]);
        assert_eq!(std::fs::read_to_string(s.path("Kept.xml")).unwrap(), ROWS);
    }

    // difference: ui/unsaved-yes-not-saved-stays-open
    #[test]
    fn yes_to_close_keeps_the_tab_when_the_save_did_not_happen() {
        let mut s = setup(false, false);
        s.files.new_rundown(&mut s.tabs, &s.store);
        let tab = s.tabs.active().unwrap();
        s.tabs.edit(tab, ROWS);

        // The save dialog cancelled: the original closes it all the same.
        s.files.close_rundown(&mut s.tabs, &s.store);
        s.answer(Reply::Prompt(Answer::Yes));
        assert_eq!(s.tabs.keys(), [1, tab]);
        assert_eq!(s.files.dialog(), None);

        // The file cannot be written: the warning, and the tab stays.
        s.files.close_rundown(&mut s.tabs, &s.store);
        s.answers.paths.push_back(s.path("no such folder/Show.xml"));
        s.answer(Reply::Prompt(Answer::Yes));
        assert_eq!(s.tabs.keys(), [1, tab]);
        assert!(matches!(s.files.dialog(), Some(Dialog::Warning { .. })));
        s.answer(Reply::Ok);
        let (file, rows) = s.tabs.file(&tab).unwrap();
        assert!(file.check_for_save(rows), "still unsaved");

        // New Rundown waiting on the close (one tab only) is dropped too.
        let mut one = setup(false, false);
        one.tabs.one = true;
        one.tabs.edit(1, ROWS);
        one.files.new_rundown(&mut one.tabs, &one.store);
        assert_eq!(one.prompt_tab(), Some(("close", 1)));
        one.answer(Reply::Prompt(Answer::Yes));
        assert_eq!(one.tabs.tabs[0].2 .0, ROWS);
        assert_eq!(one.files.dialog(), None);
    }

    // difference: ui/unsaved-yes-not-saved-stays-open
    #[test]
    fn yes_to_quit_stays_open_when_the_save_did_not_happen() {
        let mut s = setup(true, false);
        s.tabs.edit(1, ROWS);
        let copy = format!("{}/New Rundown.xml", autosave::directory(&s.home));
        std::fs::create_dir_all(autosave::directory(&s.home)).unwrap();
        std::fs::write(&copy, "x").unwrap();

        // Save dialog cancelled.
        assert!(!s.close_requested());
        assert_eq!(s.prompt_tab(), Some(("quit", 1)));
        assert_eq!(s.answer(Reply::Prompt(Answer::Yes)), Outcome::default());
        assert!(!s.files.quit_in_progress());
        assert!(!s.files.quitting());
        assert!(
            std::path::Path::new(&copy).exists(),
            "the copy is the way back"
        );

        // Not written: the warning stays up and the window stays open.
        assert!(!s.close_requested());
        s.answers.paths.push_back(s.path("no such folder/Show.xml"));
        assert_eq!(s.answer(Reply::Prompt(Answer::Yes)), Outcome::default());
        assert!(matches!(s.files.dialog(), Some(Dialog::Warning { .. })));
        assert!(!s.files.quitting());
        assert!(std::path::Path::new(&copy).exists());

        // Saved: quits.
        s.answer(Reply::Ok);
        assert!(!s.close_requested());
        s.answers.paths.push_back(s.path("Show.xml"));
        assert_eq!(
            s.answer(Reply::Prompt(Answer::Yes)),
            Outcome { close_window: true }
        );
    }

    #[test]
    fn a_box_left_open_past_the_auto_save_time_does_not_spin_repaints() {
        let mut s = setup(true, true);
        s.store.0.insert("AutoSaveMinutes", "1");
        s.files.apply_settings(&s.store, s.now);
        s.files.new_rundown(&mut s.tabs, &s.store);
        s.tabs.edit(2, ROWS);
        s.files.close_rundown(&mut s.tabs, &s.store);
        assert_eq!(s.prompt_tab(), Some(("close", 2)));

        let later = s.now + Duration::from_secs(90);
        let next = s.files.frame(&mut s.tabs, &s.store, later);
        assert!(next.is_none_or(|at| at > later), "{next:?} is in the past");
    }

    #[test]
    fn a_warning_on_screen_survives_the_quit_prompts() {
        let mut s = setup(true, false);
        s.files.new_rundown(&mut s.tabs, &s.store);
        s.tabs.edit(1, ROWS);
        s.tabs.edit(2, ROWS);
        // A warning is up (a failed save) when the window is closed.
        s.answers.paths.push_back(s.path("no such folder/Show.xml"));
        s.files.save(&mut s.tabs, &s.store, &mut s.answers, false);
        assert!(matches!(s.files.dialog(), Some(Dialog::Warning { .. })));

        assert!(!s.close_requested());
        assert_eq!(s.prompt_tab(), Some(("quit", 1)));
        s.answers.paths.push_back(s.path("One.xml"));
        s.answer(Reply::Prompt(Answer::Yes));
        assert_eq!(s.prompt_tab(), Some(("quit", 2)));
        s.answer(Reply::Prompt(Answer::Cancel));
        assert!(
            matches!(s.files.dialog(), Some(Dialog::Warning { .. })),
            "the warning comes back once the quit is cancelled"
        );
    }

    // difference: ui/auto-save-recovery-offer-need-database
    #[test]
    fn quitting_without_a_database_leaves_the_auto_save_folder_alone() {
        let mut s = setup(false, false);
        let copy = leave_recovery_copy(&s.home, &s.path("Live.xml"));
        assert!(s.close_requested());
        assert!(std::path::Path::new(&copy).exists());
    }

    // difference: ui/crash-copies-kept-until-dealt-with
    #[test]
    fn closing_the_window_during_the_recovery_offer_keeps_every_copy() {
        let mut s = setup(true, false);
        let a = leave_recovery_copy(&s.home, &s.path("A.xml"));
        let b = leave_recovery_copy(&s.home, &s.path("B.xml"));
        s.files = RundownFiles::new(s.home.clone(), true, false, s.now);
        s.files.frame(&mut s.tabs, &s.store, s.now + RECOVERY_AFTER);
        assert!(matches!(s.files.dialog(), Some(Dialog::Recovery(_))));

        // With something unsaved, cancelled: the offer comes back.
        s.tabs.edit(1, ROWS);
        assert!(!s.close_requested());
        assert_eq!(s.prompt_tab(), Some(("quit", 1)));
        s.answer(Reply::Prompt(Answer::Cancel));
        s.files.frame(&mut s.tabs, &s.store, Instant::now());
        assert!(matches!(s.files.dialog(), Some(Dialog::Recovery(_))));

        // Quit for real: both copies are still there for the next start.
        assert!(!s.close_requested());
        assert_eq!(
            s.answer(Reply::Prompt(Answer::No)),
            Outcome { close_window: true }
        );
        // The offer dropped for the quit stays down while the window closes.
        s.files.frame(&mut s.tabs, &s.store, Instant::now());
        assert_eq!(s.files.dialog(), None);
        assert!(std::path::Path::new(&a).exists());
        assert!(std::path::Path::new(&b).exists());

        // Before the offer even came up, too.
        let mut early = setup(true, false);
        let c = leave_recovery_copy(&early.home, &early.path("C.xml"));
        early.files = RundownFiles::new(early.home.clone(), true, false, early.now);
        assert!(early.close_requested());
        assert!(std::path::Path::new(&c).exists());
    }

    // difference: ui/crash-copies-kept-until-dealt-with
    #[test]
    fn not_now_and_a_safe_start_keep_the_copies_through_a_clean_quit() {
        let mut s = setup(true, false);
        let copy = leave_recovery_copy(&s.home, &s.path("Show.xml"));
        s.files = RundownFiles::new(s.home.clone(), true, false, s.now);
        s.store.0.insert("AutoSaveMinutes", "1");
        s.files.apply_settings(&s.store, s.now);
        s.files.frame(&mut s.tabs, &s.store, s.now + RECOVERY_AFTER);
        s.answer(Reply::Recovery(RecoveryChoice::NotNow));

        // This run's own Show.xml gets a copy of its own, not the crash's.
        let mine = s.path("Show.xml");
        std::fs::write(&mine, ROWS).unwrap();
        s.files.open(&mut s.tabs, &s.store, &mut s.answers, &mine);
        let tab = s.tabs.active().unwrap();
        s.tabs.edit(tab, "<item>b</item>");
        s.files
            .frame(&mut s.tabs, &s.store, s.now + Duration::from_secs(61));
        let crash = std::fs::read_to_string(&copy).unwrap();
        assert!(crash.ends_with(ROWS), "{crash}");
        assert_eq!(autosave::pending(&s.home).len(), 2);

        // A clean quit, the rundown knowingly dropped: only this run's
        // copy goes.
        assert!(!s.close_requested());
        s.answer(Reply::Prompt(Answer::No));
        assert_eq!(autosave::pending(&s.home), std::slice::from_ref(&copy));

        // A safe start: kept through the quit, and through auto-save
        // being off.
        let mut safe = setup(true, true);
        let copy = leave_recovery_copy(&safe.home, &safe.path("A.xml"));
        safe.files = RundownFiles::new(safe.home.clone(), true, true, safe.now);
        safe.store.0.insert("AutoSaveEnabled", "false");
        safe.files.apply_settings(&safe.store, safe.now);
        assert!(safe.close_requested());
        assert!(std::path::Path::new(&copy).exists());
    }

    #[test]
    fn with_one_tab_open_and_new_close_it_first() {
        let mut s = setup(false, false);
        s.tabs.one = true;
        let path = s.path("Late.xml");
        std::fs::write(&path, ROWS).unwrap();

        // Empty: opened into it straight away.
        s.files.open(&mut s.tabs, &s.store, &mut s.answers, &path);
        assert_eq!(s.tabs.path(1), path);
        assert_eq!(s.files.dialog(), None);

        // Saved: replaced without asking.
        s.files.new_rundown(&mut s.tabs, &s.store);
        assert_eq!(s.tabs.path(1), caspar_rundown_io::DEFAULT_NAME);

        // Unsaved: asked; Cancel keeps it, No opens the file.
        s.tabs.edit(1, ROWS);
        s.files.open(&mut s.tabs, &s.store, &mut s.answers, &path);
        assert_eq!(s.prompt_tab(), Some(("close", 1)));
        s.answer(Reply::Prompt(Answer::Cancel));
        assert_eq!(s.tabs.path(1), caspar_rundown_io::DEFAULT_NAME);
        s.files.open(&mut s.tabs, &s.store, &mut s.answers, &path);
        s.answer(Reply::Prompt(Answer::No));
        assert_eq!(s.tabs.path(1), path);
    }

    // difference: ui/close-box-during-quit-prompts
    // difference: ui/prompts-do-not-block
    #[test]
    fn quitting_asks_about_each_unsaved_rundown_in_turn() {
        let mut s = setup(true, false);
        s.files.new_rundown(&mut s.tabs, &s.store);
        s.files.new_rundown(&mut s.tabs, &s.store);
        s.tabs.edit(1, ROWS);
        s.tabs.edit(3, ROWS);

        assert!(!s.close_requested());
        assert_eq!(s.prompt_tab(), Some(("quit", 1)));
        // The close box again while asking: still asking about the same one.
        assert!(!s.close_requested());
        assert_eq!(s.prompt_tab(), Some(("quit", 1)));

        assert_eq!(s.answer(Reply::Prompt(Answer::No)), Outcome::default());
        assert_eq!(s.prompt_tab(), Some(("quit", 3)));
        s.answers.paths.push_back(s.path("Three.xml"));
        assert_eq!(
            s.answer(Reply::Prompt(Answer::Yes)),
            Outcome { close_window: true }
        );
        assert!(std::path::Path::new(&s.path("Three.xml")).exists());
        // The window's own close request now goes through.
        assert!(s.close_requested());
    }

    #[test]
    fn cancel_stays_open_and_the_next_quit_asks_again() {
        let mut s = setup(true, false);
        s.tabs.edit(1, ROWS);
        let copy = format!("{}/Show.xml", autosave::directory(&s.home));
        std::fs::create_dir_all(autosave::directory(&s.home)).unwrap();
        std::fs::write(&copy, "x").unwrap();

        assert!(!s.close_requested());
        s.answer(Reply::Prompt(Answer::Cancel));
        assert_eq!(s.files.dialog(), None);
        assert!(std::path::Path::new(&copy).exists());

        assert!(!s.close_requested());
        assert_eq!(s.prompt_tab(), Some(("quit", 1)));
        assert_eq!(
            s.answer(Reply::Prompt(Answer::No)),
            Outcome { close_window: true }
        );
        // Knowingly abandoned: nothing left to recover.
        assert!(!std::path::Path::new(&copy).exists());
    }

    #[test]
    fn nothing_unsaved_quits_at_once() {
        let mut s = setup(true, false);
        assert!(s.close_requested());
        assert_eq!(s.files.dialog(), None);
    }

    // difference: ui/auto-save-on-another-thread
    #[test]
    fn the_timer_writes_recovery_copies_on_another_thread() {
        let mut s = setup(true, true);
        s.store.0.insert("AutoSaveMinutes", "2");
        s.files.apply_settings(&s.store, s.now);
        s.tabs.edit(1, ROWS);
        s.tabs.tabs[0].2 .1 = true;

        s.files
            .frame(&mut s.tabs, &s.store, s.now + Duration::from_secs(120));
        // Written by the tick's own thread; taken in by a later frame.
        let started = Instant::now();
        while s.files.auto_save_running() {
            assert!(started.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
            s.files
                .frame(&mut s.tabs, &s.store, s.now + Duration::from_secs(121));
        }
        let pending = autosave::pending(&s.home);
        assert_eq!(pending.len(), 1);
        assert_eq!(s.tabs.tabs[0].1.auto_save_path(), pending[0]);
        assert!(s
            .files
            .take_status()
            .iter()
            .any(|m| m.text == "Auto-saved 1 rundown"));
        let copy = std::fs::read_to_string(&pending[0]).unwrap();
        assert!(copy.ends_with(ROWS), "the copy holds the rows: {copy}");

        // Nothing changed: the next tick writes nothing and says nothing.
        s.files
            .frame(&mut s.tabs, &s.store, s.now + Duration::from_secs(240));
        while s.files.auto_save_running() {
            std::thread::sleep(Duration::from_millis(5));
            s.files
                .frame(&mut s.tabs, &s.store, s.now + Duration::from_secs(241));
        }
        assert!(s.files.take_status().is_empty());
    }

    #[test]
    fn a_tab_closed_while_its_copy_is_written_leaves_no_copy() {
        let mut s = setup(true, true);
        s.store.0.insert("AutoSaveMinutes", "2");
        s.files.apply_settings(&s.store, s.now);
        s.tabs.edit(1, ROWS);
        s.tabs.tabs[0].2 .1 = true;
        s.files
            .frame(&mut s.tabs, &s.store, s.now + Duration::from_secs(120));
        assert!(s.files.auto_save_running());
        s.tabs.tabs.clear();
        let started = Instant::now();
        while s.files.auto_save_running() {
            assert!(started.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
            s.files
                .frame(&mut s.tabs, &s.store, s.now + Duration::from_secs(121));
        }
        assert!(autosave::pending(&s.home).is_empty());
    }

    /// Settings closing while a tick is written (`applyAutoSaveSettings`)
    /// keeps what the tick did: the tab records its copy, and a tab closed
    /// meanwhile has its fresh copy removed, as the original's tick, which
    /// always ran to its end first, left things (deep review of #374).
    #[test]
    fn closing_settings_during_a_tick_keeps_what_it_wrote() {
        // Auto-save still on: Settings closing does not wait for the write
        // (playout goes on); a later frame takes it in.
        let mut s = setup(true, true);
        s.store.0.insert("AutoSaveMinutes", "2");
        s.files.apply_settings(&s.store, s.now);
        s.tabs.edit(1, ROWS);
        s.tabs.tabs[0].2 .1 = true;
        s.files
            .frame(&mut s.tabs, &s.store, s.now + Duration::from_secs(120));
        assert!(s.files.auto_save_running());
        s.files
            .apply_settings(&s.store, s.now + Duration::from_secs(120));
        let started = Instant::now();
        while s.files.auto_save_running() {
            assert!(started.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
            s.files
                .frame(&mut s.tabs, &s.store, s.now + Duration::from_secs(121));
        }
        let pending = autosave::pending(&s.home);
        assert_eq!(pending.len(), 1);
        assert_eq!(s.tabs.tabs[0].1.auto_save_path(), pending[0]);

        // Turned off with a tab closed during the write: the write ends
        // first, the copies are cleared, and the next frame takes the
        // result in without leaving anything behind.
        let mut s = setup(true, true);
        s.store.0.insert("AutoSaveMinutes", "2");
        s.files.apply_settings(&s.store, s.now);
        s.tabs.edit(1, ROWS);
        s.tabs.tabs[0].2 .1 = true;
        s.files
            .frame(&mut s.tabs, &s.store, s.now + Duration::from_secs(120));
        assert!(s.files.auto_save_running());
        s.tabs.tabs.clear();
        s.store.0.insert("AutoSaveEnabled", "false");
        s.files
            .apply_settings(&s.store, s.now + Duration::from_secs(120));
        assert!(autosave::pending(&s.home).is_empty());
        s.files
            .frame(&mut s.tabs, &s.store, s.now + Duration::from_secs(121));
        assert!(!s.files.auto_save_running());
        assert!(autosave::pending(&s.home).is_empty());
    }

    #[test]
    fn the_timer_writes_recovery_copies() {
        let mut s = setup(true, true);
        s.store.0.insert("AutoSaveMinutes", "2");
        s.files.apply_settings(&s.store, s.now);
        assert_eq!(s.files.timer().interval(), Some(Duration::from_secs(120)));
        s.tabs.edit(1, ROWS);

        let soon = s.now + Duration::from_secs(60);
        assert_eq!(
            s.files.frame(&mut s.tabs, &s.store, soon),
            Some(s.now + Duration::from_secs(120))
        );
        assert!(autosave::pending(&s.home).is_empty());

        s.files
            .frame(&mut s.tabs, &s.store, s.now + Duration::from_secs(120));
        assert_eq!(autosave::pending(&s.home).len(), 1);
        assert!(s
            .files
            .take_status()
            .iter()
            .any(|m| m.text == "Auto-saved 1 rundown"));

        // Turned off in Settings: stopped, and the copies go.
        s.store.0.insert("AutoSaveEnabled", "false");
        s.files.apply_settings(&s.store, s.now);
        assert_eq!(s.files.timer().interval(), None);
        assert!(autosave::pending(&s.home).is_empty());
    }

    /// Two windows on one home (work item 292): the second spells it
    /// `<home>/.`, as a process holds one session per home. A clean quit of
    /// one leaves the other's recovery copy, and a window starting after the
    /// other crashed offers only that one's.
    // difference: rundown-io/two-clients-keep-their-copies
    #[test]
    fn two_windows_on_one_home_keep_each_others_recovery_copies() {
        let mut first = setup(true, false);
        let other_home = format!("{}/.", first.home);
        let mut second = Setup {
            files: RundownFiles::new(other_home.clone(), true, false, first.now),
            home: other_home,
            _dir: tempfile::tempdir().unwrap(),
            tabs: Tabs::new(8),
            store: store(),
            answers: Answers::default(),
            now: first.now,
        };
        for s in [&mut first, &mut second] {
            s.files.apply_settings(&s.store, s.now);
            s.tabs.edit(1, ROWS);
            let later = s.now + Duration::from_secs(181);
            s.files.frame(&mut s.tabs, &s.store, later);
        }
        let copies = |home: &str| {
            let mut names: Vec<String> = std::fs::read_dir(autosave::directory(home))
                .unwrap()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".xml"))
                .collect();
            names.sort();
            names
        };
        // Both windows' rundowns are "New Rundown": two copies, not one.
        assert_eq!(copies(&first.home), ["Untitled 2.xml", "Untitled.xml"]);

        // The second quits cleanly, abandoning its rundown.
        assert!(!second.close_requested());
        assert_eq!(
            second.answer(Reply::Prompt(Answer::No)),
            Outcome { close_window: true }
        );
        drop(second);
        assert_eq!(copies(&first.home), ["Untitled.xml"]);

        // A third window starting now offers nothing: the first runs.
        let third = RundownFiles::<u32>::new(format!("{}/./.", first.home), true, false, first.now);
        assert!(RecoveryOffer::pending(third.home()).is_none());
    }

    // difference: ui/auto-save-recovery-offer-need-database
    #[test]
    fn the_mock_shell_never_auto_saves_or_offers_recovery() {
        let mut s = setup(false, false);
        s.files.apply_settings(&s.store, s.now);
        assert_eq!(s.files.timer().interval(), None);
        s.tabs.edit(1, ROWS);
        s.files
            .frame(&mut s.tabs, &s.store, s.now + Duration::from_secs(3600));
        assert!(autosave::pending(&s.home).is_empty());
    }

    fn leave_recovery_copy(home: &str, original: &str) -> String {
        let directory = autosave::directory(home);
        std::fs::create_dir_all(&directory).unwrap();
        let mut payload = caspar_common::auto_save_naming::marker_line_for(original);
        payload.push(b'\n');
        payload.extend_from_slice(ROWS.as_bytes());
        let stem = caspar_rundown_io::auto_save_stem_for(original);
        let path = format!("{directory}/{stem}.xml");
        std::fs::write(&path, payload).unwrap();
        path
    }

    #[test]
    fn recovery_is_offered_half_a_second_after_start() {
        let mut s = setup(true, false);
        let original = s.path("Evening.xml");
        let copy = leave_recovery_copy(&s.home, &original);

        s.files
            .frame(&mut s.tabs, &s.store, s.now + Duration::from_millis(499));
        assert_eq!(s.files.dialog(), None);
        s.files.frame(&mut s.tabs, &s.store, s.now + RECOVERY_AFTER);
        match s.files.dialog() {
            Some(Dialog::Recovery(offer)) => {
                assert_eq!(offer.entries.len(), 1);
                assert!(offer.text.contains("Evening.xml"));
            }
            other => panic!("{other:?}"),
        }

        s.answer(Reply::Recovery(RecoveryChoice::Open));
        assert_eq!(s.tabs.keys(), [1, 2]);
        assert_eq!(s.tabs.path(2), original);
        assert!(!std::path::Path::new(&copy).exists());
        // Marked unsaved: quitting asks about it.
        assert!(!s.close_requested());
        assert_eq!(s.prompt_tab(), Some(("quit", 2)));

        // Asked once only.
        s.answer(Reply::Prompt(Answer::Cancel));
        s.files
            .frame(&mut s.tabs, &s.store, s.now + Duration::from_secs(5));
        assert_eq!(s.files.dialog(), None);
    }

    // difference: ui/recovery-fills-the-empty-tab
    #[test]
    fn a_full_window_reads_the_last_copy_into_the_empty_start_tab() {
        let mut s = setup(true, false);
        s.tabs.max = 3;
        let copies: Vec<String> = ["A.xml", "B.xml", "C.xml"]
            .iter()
            .map(|name| leave_recovery_copy(&s.home, &s.path(name)))
            .collect();
        s.files.frame(&mut s.tabs, &s.store, s.now + RECOVERY_AFTER);
        s.answer(Reply::Recovery(RecoveryChoice::Open));
        // Two new tabs, then the empty one the window started with: all
        // three rundowns are back and no copy is left over.
        assert_eq!(s.tabs.keys(), [1, 2, 3]);
        let mut paths: Vec<String> = [1, 2, 3].iter().map(|&k| s.tabs.path(k)).collect();
        paths.sort();
        assert_eq!(paths, [s.path("A.xml"), s.path("B.xml"), s.path("C.xml")]);
        for copy in copies {
            assert!(!std::path::Path::new(&copy).exists());
        }
    }

    #[test]
    fn not_now_keeps_the_copies_and_a_safe_start_does_not_ask() {
        let mut s = setup(true, false);
        let copy = leave_recovery_copy(&s.home, &s.path("A.xml"));
        s.files.frame(&mut s.tabs, &s.store, s.now + RECOVERY_AFTER);
        s.answer(Reply::Recovery(RecoveryChoice::NotNow));
        assert!(std::path::Path::new(&copy).exists());
        assert_eq!(s.tabs.keys(), [1]);

        let mut safe = setup(true, true);
        leave_recovery_copy(&safe.home, &safe.path("A.xml"));
        safe.files
            .frame(&mut safe.tabs, &safe.store, safe.now + RECOVERY_AFTER);
        assert_eq!(safe.files.dialog(), None);
    }

    #[test]
    fn with_one_tab_the_other_recovered_rundowns_wait_for_the_next_start() {
        let mut s = setup(true, false);
        s.tabs.one = true;
        leave_recovery_copy(&s.home, &s.path("A.xml"));
        leave_recovery_copy(&s.home, &s.path("B.xml"));
        s.files = RundownFiles::new(s.home.clone(), true, false, s.now);
        s.files.frame(&mut s.tabs, &s.store, s.now + RECOVERY_AFTER);
        s.answer(Reply::Recovery(RecoveryChoice::Open));
        assert_eq!(s.tabs.path(1), s.path("A.xml"));
        let left = autosave::pending(&s.home);
        assert_eq!(left.len(), 1);
        assert!(left[0].ends_with("B.xml"));
        assert!(s
            .files
            .take_status()
            .iter()
            .any(|m| m.text.starts_with("1 more recovered rundown")));
        // Kept through a clean quit too.
        assert!(!s.close_requested());
        s.answer(Reply::Prompt(Answer::No));
        assert_eq!(autosave::pending(&s.home), left);
    }

    #[test]
    fn a_failed_save_is_a_warning_box() {
        let mut s = setup(false, false);
        s.tabs.edit(1, ROWS);
        s.answers.paths.push_back(s.path("no such folder/Show.xml"));
        let saved = s.files.save(&mut s.tabs, &s.store, &mut s.answers, false);
        assert!(matches!(saved, Some(SaveOutcome::Failed(_))));
        assert!(matches!(s.files.dialog(), Some(Dialog::Warning { .. })));
        s.answer(Reply::Ok);
        assert_eq!(s.files.dialog(), None);
    }
}
