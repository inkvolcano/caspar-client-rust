//! Native file dialogs that do not stop the window.
//!
//! `QFileDialog::getOpenFileName` and its siblings block the caller, but
//! they run a nested event loop while they are up: the original's timers,
//! GPI box, OSC and server sockets were all served behind a file dialog, so
//! a rundown kept playing while the operator looked for a file. A blocking
//! `rfd::FileDialog` here would stop the window's thread, and with it every
//! item timer, GPI pulse and OSC message the window plays.
//!
//! So a dialog is asked for with [`ask`]: the first call opens it (on the
//! operating system's side, without blocking) and answers
//! [`Poll::Pending`]; the asker calls again with the same [`Request`] on
//! later frames, and once the dialog has been answered that call gets
//! [`Poll::Ready`] with the chosen path, or `None` when it was cancelled.
//! One dialog is up at a time, as with the original's application-modal
//! dialogs; while it is up the window draws a modal shade over itself
//! ([`busy`]) and leaves its shortcuts alone, but the playout logic runs on.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
#[cfg(not(test))]
use std::sync::{LazyLock, Mutex};
use std::task::Poll;

/// What kind of dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `QFileDialog::getOpenFileName`.
    OpenFile,
    /// `QFileDialog::getSaveFileName`.
    SaveFile,
    /// `QFileDialog::getExistingDirectory`.
    Folder,
}

/// One dialog, as asked for. Two asks for the same dialog are equal, which
/// is how a later [`ask`] finds its answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// The dialog kind.
    pub kind: Kind,
    /// The window title.
    pub title: String,
    /// The folder it starts in, if any.
    pub directory: Option<PathBuf>,
    /// The file name it starts on, if any (save dialogs).
    pub file_name: Option<String>,
    /// (name, extensions) filters; `*` is every file.
    pub filters: Vec<(String, Vec<String>)>,
}

impl Request {
    fn new(kind: Kind, title: &str) -> Self {
        Request {
            kind,
            title: title.to_string(),
            directory: None,
            file_name: None,
            filters: Vec::new(),
        }
    }

    /// An open-file dialog.
    pub fn open_file(title: &str) -> Self {
        Self::new(Kind::OpenFile, title)
    }

    /// A save-file dialog.
    pub fn save_file(title: &str) -> Self {
        Self::new(Kind::SaveFile, title)
    }

    /// A folder dialog.
    pub fn folder(title: &str) -> Self {
        Self::new(Kind::Folder, title)
    }

    /// Starts in `directory` (nothing for an empty one).
    pub fn directory(mut self, directory: impl Into<PathBuf>) -> Self {
        let directory = directory.into();
        if !directory.as_os_str().is_empty() {
            self.directory = Some(directory);
        }
        self
    }

    /// Starts on the file name `name`.
    pub fn file_name(mut self, name: impl Into<String>) -> Self {
        self.file_name = Some(name.into());
        self
    }

    /// Adds a filter.
    pub fn filter(mut self, name: &str, extensions: &[&str]) -> Self {
        self.filters.push((
            name.to_string(),
            extensions.iter().map(|e| e.to_string()).collect(),
        ));
        self
    }

    /// Adds the filters of a Qt filter string
    /// (`"Executables (*.exe);;All Files (*)"`).
    pub fn qt_filter(mut self, filter: &str) -> Self {
        self.filters
            .extend(crate::settings_host::qt_filters(filter));
        self
    }

    /// The request for `crate::file_dialog` (GTK 3 / Qt widget dialogs).
    fn qt_like(&self) -> crate::file_dialog::FileDialog {
        let mut dialog = crate::file_dialog::FileDialog::new().set_title(self.title.clone());
        if let Some(directory) = &self.directory {
            dialog = dialog.set_directory(directory);
        }
        if let Some(name) = &self.file_name {
            dialog = dialog.set_file_name(name.clone());
        }
        for (name, extensions) in &self.filters {
            dialog = dialog.add_filter(name.clone(), extensions);
        }
        dialog
    }

    /// The `rfd` dialog for this request.
    fn native(&self) -> rfd::AsyncFileDialog {
        let mut dialog = rfd::AsyncFileDialog::new().set_title(&self.title);
        if let Some(directory) = &self.directory {
            dialog = dialog.set_directory(directory);
        }
        if let Some(name) = &self.file_name {
            dialog = dialog.set_file_name(name);
        }
        for (name, extensions) in &self.filters {
            dialog = dialog.add_filter(name, extensions);
        }
        dialog
    }
}

/// Opens a dialog for a request and answers, some time later, on the
/// receiver.
pub type Launch = Box<dyn FnMut(&Request) -> Receiver<Option<PathBuf>> + Send>;

/// How many asking passes an answer waits for its asker before it is
/// dropped (the asker went away, e.g. the dialog it belonged to closed).
const UNCLAIMED_PASSES: u32 = 3;

/// The one dialog up and the answer waiting to be claimed.
pub struct Picker {
    launch: Launch,
    open: Option<(Request, Receiver<Option<PathBuf>>)>,
    answered: Option<(Request, Option<PathBuf>, u32)>,
}

impl Picker {
    /// A picker that opens dialogs with `launch`.
    pub fn new(launch: Launch) -> Self {
        Picker {
            launch,
            open: None,
            answered: None,
        }
    }

    /// A picker on the operating system's dialogs.
    pub fn native() -> Self {
        Self::new(Box::new(launch_native))
    }

    /// The dialog for `request`: opens it if no dialog is up, and answers
    /// once it has been answered.
    pub fn ask(&mut self, request: &Request) -> Poll<Option<PathBuf>> {
        self.receive();
        if let Some((asked, _, _)) = &self.answered {
            if asked == request {
                let (_, answer, _) = self.answered.take().expect("just matched");
                return Poll::Ready(answer);
            }
            return Poll::Pending;
        }
        if self.open.is_none() {
            let receiver = (self.launch)(request);
            self.open = Some((request.clone(), receiver));
            // An answer that is there at once (a test's launcher) is taken
            // now, as a blocking dialog's would be.
            self.receive();
            if let Some((asked, _, _)) = &self.answered {
                if asked == request {
                    let (_, answer, _) = self.answered.take().expect("just matched");
                    return Poll::Ready(answer);
                }
            }
        }
        Poll::Pending
    }

    /// Takes in an answer that arrived. True when one did.
    pub fn receive(&mut self) -> bool {
        let Some((_, receiver)) = &self.open else {
            return false;
        };
        let answer = match receiver.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return false,
            // The dialog went away without an answer: a cancel.
            Err(TryRecvError::Disconnected) => None,
        };
        let (request, _) = self.open.take().expect("checked above");
        self.answered = Some((request, answer, 0));
        true
    }

    /// A dialog is up, or its answer has not been claimed yet.
    pub fn busy(&self) -> bool {
        self.open.is_some() || self.answered.is_some()
    }

    /// A dialog is up.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Once a pass, after everything that asks has asked: an answer nobody
    /// claimed for a few passes is dropped.
    pub fn end_pass(&mut self) {
        self.receive();
        if let Some((_, _, passes)) = &mut self.answered {
            *passes += 1;
            if *passes >= UNCLAIMED_PASSES {
                self.answered = None;
            }
        }
    }
}

/// Opens `request` without blocking: the dialog's future is made here, on
/// the window's thread (macOS wants its panels started on the main thread),
/// and waited for on a thread of its own, which wakes the window when the
/// answer is in.
#[allow(
    clippy::disallowed_methods,
    reason = "block_on runs on the dialog's own thread, never the window's"
)]
fn launch_native(request: &Request) -> Receiver<Option<PathBuf>> {
    // Where Qt shows GTK 3's chooser or its own widget dialog (Linux, item
    // 390), that dialog, run by a child process and waited for on a thread.
    if let Some(receive) = request.qt_like().launch(match request.kind {
        Kind::OpenFile => crate::file_dialog::Mode::Open,
        Kind::SaveFile => crate::file_dialog::Mode::Save,
        Kind::Folder => crate::file_dialog::Mode::Folder,
    }) {
        return receive;
    }
    let (send, receive) = mpsc::channel();
    let dialog = request.native();
    let future: std::pin::Pin<Box<dyn std::future::Future<Output = Option<PathBuf>> + Send>> =
        match request.kind {
            Kind::OpenFile => {
                Box::pin(async move { dialog.pick_file().await.map(|f| f.path().to_path_buf()) })
            }
            Kind::SaveFile => {
                Box::pin(async move { dialog.save_file().await.map(|f| f.path().to_path_buf()) })
            }
            Kind::Folder => {
                Box::pin(async move { dialog.pick_folder().await.map(|f| f.path().to_path_buf()) })
            }
        };
    let spawned = std::thread::Builder::new()
        .name("file-dialog".into())
        .spawn(move || {
            let answer = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime.block_on(future),
                Err(error) => {
                    log::warn!("File dialog not shown: {error}");
                    None
                }
            };
            let _ = send.send(answer);
            caspar_core::wake::wake();
        });
    if let Err(error) = spawned {
        log::warn!("File dialog not shown: {error}");
    }
    receive
}

#[cfg(not(test))]
static NATIVE: LazyLock<Mutex<Picker>> = LazyLock::new(|| Mutex::new(Picker::native()));

#[cfg(not(test))]
fn with_native<R>(f: impl FnOnce(&mut Picker) -> R) -> R {
    f(&mut NATIVE.lock().unwrap_or_else(|e| e.into_inner()))
}

// Tests run side by side in one process, each on its own thread: one test's
// file dialog must not make another test's window modal.
#[cfg(test)]
thread_local! {
    static NATIVE: std::cell::RefCell<Picker> = std::cell::RefCell::new(Picker::native());
}

#[cfg(test)]
fn with_native<R>(f: impl FnOnce(&mut Picker) -> R) -> R {
    NATIVE.with(|picker| f(&mut picker.borrow_mut()))
}

/// Opens the window's dialogs with `launch` from now on, in place of the
/// operating system's: for tests that drive the whole window, which must
/// not put real dialogs up (the command matrix answers them at once).
pub fn set_launcher(launch: Launch) {
    with_native(|picker| *picker = Picker::new(launch));
}

/// [`Picker::ask`] on the window's dialogs.
pub fn ask(request: &Request) -> Poll<Option<PathBuf>> {
    with_native(|p| p.ask(request))
}

/// [`Picker::busy`] for the window's dialogs: the window is modal behind
/// one.
pub fn busy() -> bool {
    with_native(|p| p.busy())
}

/// [`Picker::end_pass`] for the window's dialogs.
pub fn end_pass() {
    with_native(|p| p.end_pass());
}

/// `ask` answered as a string the way `QFileDialog` does: the path with
/// forward slashes, an empty string for a cancel.
pub fn qt_answer(answer: Option<PathBuf>) -> String {
    answer
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, Mutex as StdMutex};

    /// The dialogs a scripted launcher opened, each with its answer's end.
    type Opened = Arc<StdMutex<Vec<(Request, Sender<Option<PathBuf>>)>>>;

    /// A launcher whose dialogs are answered by the test.
    fn scripted() -> (Picker, Opened) {
        let opened = Arc::new(StdMutex::new(Vec::new()));
        let seen = opened.clone();
        let picker = Picker::new(Box::new(move |request: &Request| {
            let (send, receive) = mpsc::channel();
            seen.lock().unwrap().push((request.clone(), send));
            receive
        }));
        (picker, opened)
    }

    #[test]
    fn the_first_ask_opens_and_a_later_one_gets_the_answer() {
        let (mut picker, opened) = scripted();
        let request = Request::open_file("Open").directory("/tmp");
        assert_eq!(picker.ask(&request), Poll::Pending);
        assert!(picker.is_open());
        // Asking again while it is up opens nothing more.
        assert_eq!(picker.ask(&request), Poll::Pending);
        assert_eq!(opened.lock().unwrap().len(), 1);
        let (_, send) = opened.lock().unwrap().remove(0);
        send.send(Some(PathBuf::from("/tmp/a.xml"))).unwrap();
        assert_eq!(
            picker.ask(&request),
            Poll::Ready(Some(PathBuf::from("/tmp/a.xml")))
        );
        assert!(!picker.busy());
    }

    #[test]
    fn one_dialog_at_a_time_and_the_answer_goes_to_its_asker() {
        let (mut picker, opened) = scripted();
        let first = Request::open_file("First");
        let second = Request::save_file("Second");
        assert_eq!(picker.ask(&first), Poll::Pending);
        assert_eq!(picker.ask(&second), Poll::Pending);
        assert_eq!(opened.lock().unwrap().len(), 1);
        let (_, send) = opened.lock().unwrap().remove(0);
        send.send(None).unwrap();
        // The other asker does not take it.
        assert_eq!(picker.ask(&second), Poll::Pending);
        assert_eq!(picker.ask(&first), Poll::Ready(None));
        // Now the second one opens.
        assert_eq!(picker.ask(&second), Poll::Pending);
        assert_eq!(opened.lock().unwrap()[0].0, second);
    }

    #[test]
    fn a_dialog_gone_without_an_answer_is_a_cancel() {
        let (mut picker, opened) = scripted();
        let request = Request::folder("Folder");
        assert_eq!(picker.ask(&request), Poll::Pending);
        opened.lock().unwrap().clear();
        assert_eq!(picker.ask(&request), Poll::Ready(None));
    }

    #[test]
    fn an_unclaimed_answer_is_dropped_after_a_few_passes() {
        let (mut picker, opened) = scripted();
        let request = Request::open_file("Open");
        assert_eq!(picker.ask(&request), Poll::Pending);
        let (_, send) = opened.lock().unwrap().remove(0);
        send.send(Some(PathBuf::from("x"))).unwrap();
        for _ in 0..UNCLAIMED_PASSES {
            assert!(picker.busy());
            picker.end_pass();
        }
        assert!(!picker.busy());
    }

    #[test]
    fn an_answer_there_at_once_is_ready_at_once() {
        let mut picker = Picker::new(Box::new(|_: &Request| {
            let (send, receive) = mpsc::channel();
            send.send(Some(PathBuf::from("now"))).unwrap();
            receive
        }));
        assert_eq!(
            picker.ask(&Request::open_file("Open")),
            Poll::Ready(Some(PathBuf::from("now")))
        );
    }

    #[test]
    fn qt_answers_use_forward_slashes() {
        assert_eq!(qt_answer(Some(PathBuf::from(r"C:\a\b.xml"))), "C:/a/b.xml");
        assert_eq!(qt_answer(None), "");
    }
}
