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
    /// `NewRundownEvent`.
    fn new_tab(&mut self) -> NewTab<Self::Key>;
    /// Takes the tab away without asking anything (`delete pane->widget`).
    fn remove_tab(&mut self, key: &Self::Key);
    /// `ActiveRundownChangedEvent`: the focused tab now belongs to `path`.
    fn active_rundown_changed(&mut self, path: &str);
    /// `RundownTreeWidget::reloadRundown` before the file is read: rows and
    /// play state cleared.
    fn clear_for_reload(&mut self, key: &Self::Key);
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
        if dialog.directory.is_empty() || std::path::Path::new(&dialog.directory).is_dir() {
            native.directory(&dialog.directory)
        } else {
            native.file_name(&dialog.directory)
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
}

impl<K: Clone + PartialEq + std::fmt::Debug> RundownFiles<K> {
    /// `real` with a database; `safe_start` leaves the recovery copies for the
    /// next normal start. `now` is when the window came up.
    pub fn new(home: impl Into<String>, real: bool, safe_start: bool, now: Instant) -> Self {
        RundownFiles {
            home: home.into(),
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
        }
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
                    Saved::Done(_) => self.after_save(tabs, store, dialogs, &key, then),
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
    ) -> Outcome {
        match then {
            AfterSave::Nothing => Outcome::default(),
            AfterSave::Close => {
                // Closed whatever came of the save, as the original.
                self.closed(tabs, store, key);
                self.next_warning();
                Outcome::default()
            }
            AfterSave::Quit => self.step_quit(tabs, store, dialogs),
        }
    }

    /// The auto-save timer, for its interval.
    pub fn timer(&self) -> &AutoSaveTimer {
        &self.timer
    }

    /// `applyAutoSaveSettings()`: at startup and after Settings is closed.
    pub fn apply_settings(&mut self, store: &dyn Store, now: Instant) {
        if self.real {
            self.timer.apply(store, &self.home, now);
        }
    }

    /// `refreshOpenRecent` / `openRecentMenuHovered`: read the list again.
    pub fn refresh_recent<T: RundownTabs<Key = K>>(&mut self, tabs: &mut T, store: &dyn Store) {
        self.recent = store.open_recent();
        tabs.set_recent(&self.recent);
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
            self.read.push(key);
        }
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
            if matches!(self.dialog, Some(Dialog::Close(..))) {
                self.dialog = None;
                self.after_close = None;
            }
            self.quit = Some(QuitCheck::new(tabs.keys()));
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
                    let text = tabs.tab_text(&key).unwrap_or_default();
                    self.dialog = Some(Dialog::Quit(
                        key,
                        UnsavedPrompt::new(PromptKind::QuitApplication, text),
                    ));
                    return Outcome::default();
                }
                QuitStep::Save(key) => {
                    if let Saved::Waiting =
                        self.save_tab(tabs, store, dialogs, &key, false, AfterSave::Quit)
                    {
                        return Outcome::default();
                    }
                }
                QuitStep::Abort => {
                    self.quit = None;
                    return Outcome::default();
                }
                QuitStep::Quit => {
                    self.quit = None;
                    self.quitting = true;
                    // Nothing more to recover once quitting was agreed to.
                    self.timer = AutoSaveTimer::new();
                    return Outcome { close_window: true };
                }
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
                        // Closed whatever came of the save, as the original.
                        if let Saved::Done(_) =
                            self.save_tab(tabs, store, dialogs, &key, false, AfterSave::Close)
                        {
                            self.closed(tabs, store, &key);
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
                            Saved::Done(_) => self.step_quit(tabs, store, dialogs),
                            Saved::Waiting => Outcome::default(),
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
        offer.resolve(choice, &home, |entry| {
            // `fireNewRundownEvent`, then openAutoSaveCopy on the new tab.
            let key = match tabs.new_tab() {
                NewTab::Ready(key) => key,
                NewTab::CloseFirst(_) | NewTab::Full => {
                    kept += 1;
                    return Recovered::NotRead;
                }
            };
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
            if now >= at && self.dialog.is_none() {
                self.recovery_at = None;
                if let Some(offer) = RecoveryOffer::pending(&self.home) {
                    self.dialog = Some(Dialog::Recovery(offer));
                }
            }
        }
        // QTimer's timeout is not delivered while a modal box runs its own
        // loop; neither is the tick here.
        if self.dialog.is_none() && self.waiting.is_none() && !self.quitting && self.timer.due(now)
        {
            let mut events = Collected::default();
            {
                let mut env = Env {
                    store,
                    events: &mut events,
                    home: &self.home,
                    now: chrono::Local::now().naive_local(),
                };
                autosave::tick(&mut env, tabs.files());
            }
            self.apply(events, tabs);
        }
        [self.recovery_at, self.timer.next()]
            .into_iter()
            .flatten()
            .min()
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

/// "Recover Rundowns": the attention icon, the text, the smaller informative
/// text, and Open (default, Enter), Delete, Not Now (Escape); no button
/// takes keyboard focus.
fn recovery_ui(ctx: &egui::Context, offer: &RecoveryOffer) -> Option<RecoveryChoice> {
    let mut choice = ctx.input(|i| {
        if i.key_pressed(egui::Key::Escape) {
            Some(RecoveryChoice::NotNow)
        } else if i.key_pressed(egui::Key::Enter) {
            Some(RecoveryChoice::Open)
        } else {
            None
        }
    });
    egui::Window::new(offer.title)
        .id(egui::Id::NULL.with("caspar-recover-rundowns"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("\u{26a0}").size(28.0));
                ui.vertical(|ui| {
                    ui.add(egui::Label::new(offer.text.as_str()).wrap());
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(egui::RichText::new(offer.informative).small()).wrap());
                });
            });
            ui.add_space(8.0);
            egui::Sides::new().show(
                ui,
                |_| {},
                |ui| {
                    // Right to left, so they read Open, Delete, Not Now.
                    for (label, value) in caspar_rundown_io::recovery::BUTTONS.iter().rev() {
                        let button = egui::Button::new(*label).min_size(egui::vec2(75.0, 0.0));
                        let response = ui.add(button);
                        if response.clicked() {
                            choice = Some(*value);
                        }
                        response.surrender_focus();
                    }
                },
            );
        });
    choice
}

/// `QMessageBox::warning`: the text and OK. True once dismissed.
fn warning_ui(ctx: &egui::Context, title: &str, text: &str) -> bool {
    let mut done =
        ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter));
    egui::Window::new(title)
        .id(egui::Id::NULL.with(("caspar-rundown-warning", title)))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("\u{26a0}").size(28.0));
                ui.add(egui::Label::new(text).wrap());
            });
            ui.add_space(8.0);
            egui::Sides::new().show(
                ui,
                |_| {},
                |ui| {
                    if ui
                        .add(egui::Button::new("OK").min_size(egui::vec2(75.0, 0.0)))
                        .clicked()
                    {
                        done = true;
                    }
                },
            );
        });
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A tab whose rows are the XML it was given.
    #[derive(Default)]
    struct Rows(String);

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
        s.resume();
        // Cancelled dialog: closed anyway, as the original.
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

        // Yes with the save dialog cancelled: closed all the same, as the
        // original.
        s.files.new_rundown(&mut s.tabs, &s.store);
        let fourth = s.tabs.active().unwrap();
        s.tabs.edit(fourth, ROWS);
        s.files.close_rundown(&mut s.tabs, &s.store);
        s.answer(Reply::Prompt(Answer::Yes));
        assert_eq!(s.tabs.keys(), [1]);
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
