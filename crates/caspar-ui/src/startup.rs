//! The startup crash check of `src/Shell/Main.cpp` (`Common/StartupGuard.h`):
//! did the last start finish, and did the last session close?
//!
//! Two markers in the data folder say. `main` reads them before anything
//! else is opened ([`StartupGuard::judge`]), asks for a safe start when the
//! last start never got as far as its window ([`ask_safe_start`]), and writes
//! `starting.marker` ([`StartupGuard::begin`]). The window swaps it for
//! `running.marker` once it has been on screen five seconds
//! ([`StartupGuard::started`]), and a normal close removes both
//! ([`StartupGuard::closed`]). The rules themselves are
//! `caspar_common::startup_guard`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use caspar_common::startup_guard::{self, Last, Marker};

/// How long the window is on screen before the start counts as finished
/// (`QTimer::singleShot(5000, ...)`).
pub const STARTED_AFTER: Duration = Duration::from_millis(5000);

/// When the safe start and did-not-close notices go to the status bar
/// (`QTimer::singleShot(1500, ...)`).
pub const NOTICE_AFTER: Duration = Duration::from_millis(1500);

/// The two marker files, and what goes in them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupGuard {
    starting: PathBuf,
    running: PathBuf,
    pid: u32,
    build: String,
}

impl StartupGuard {
    /// The markers in `data_folder` (`~/.CasparCG/Client`), which is made
    /// when it is not there (`QDir().mkpath(dataFolder)`).
    pub fn new(data_folder: &Path) -> Self {
        let _ = std::fs::create_dir_all(data_folder);
        Self {
            starting: data_folder.join(startup_guard::starting_name()),
            running: data_folder.join(startup_guard::running_name()),
            pid: std::process::id(),
            build: crate::shell::version::DEV_BUILD_ID.to_string(),
        }
    }

    /// Another process id and build, for tests.
    pub fn with_identity(mut self, pid: u32, build: &str) -> Self {
        self.pid = pid;
        self.build = build.to_string();
        self
    }

    /// The marker written while starting.
    pub fn starting_path(&self) -> &Path {
        &self.starting
    }

    /// The marker written once running.
    pub fn running_path(&self) -> &Path {
        &self.running
    }

    /// `StartupGuard::judge` over the markers on disk. `alive` says whether
    /// another process with that id is running the client now; this
    /// process's own id never counts as alive.
    pub fn judge(&self, alive: impl Fn(u32) -> bool) -> Last {
        let own = self.pid;
        startup_guard::judge(
            &read_marker(&self.starting),
            &read_marker(&self.running),
            |pid| pid != own && alive(pid),
        )
    }

    /// Before the database and the window: the running marker goes and the
    /// starting marker is written.
    pub fn begin(&self) {
        let _ = std::fs::remove_file(&self.running);
        self.write_marker(&self.starting);
    }

    /// The window has been on screen [`STARTED_AFTER`]: from now on a marker
    /// left behind means the session did not close normally.
    pub fn started(&self) {
        let _ = std::fs::remove_file(&self.starting);
        self.write_marker(&self.running);
    }

    /// Closed normally.
    pub fn closed(&self) {
        let _ = std::fs::remove_file(&self.starting);
        let _ = std::fs::remove_file(&self.running);
    }

    /// `writeMarker`: nothing is said when the file cannot be written.
    fn write_marker(&self, path: &Path) {
        let now = chrono::Local::now().naive_local();
        let text = startup_guard::marker_text(self.pid, Some(now), &self.build);
        let _ = std::fs::write(path, text);
    }
}

/// `readMarker`: a marker that cannot be opened is not there. The client
/// writes them in ASCII; a damaged one decodes lossily (Qt gives one U+FFFD
/// per bad byte, which only changes the `build` text of a marker that is
/// already junk).
fn read_marker(path: &Path) -> Marker {
    match std::fs::read(path) {
        Ok(bytes) => startup_guard::parse_marker(&String::from_utf8_lossy(&bytes)),
        Err(_) => Marker::default(),
    }
}

/// The question's informative text.
pub fn safe_start_question() -> String {
    format!(
        "Start safely? A safe start leaves off:\n\n- {}\n\nNo setting is changed, and the next start is a \
         normal one. Holding Shift while the client starts asks for a safe start too.",
        startup_guard::safe_start_skips().join("\n- ")
    )
}

/// The status bar line of a safe start, shown for 30 seconds.
pub fn safe_start_notice() -> String {
    format!(
        "SAFE START: {} are off. Start the client normally to have them back.",
        startup_guard::safe_start_skips().join(", ")
    )
}

/// The status bar line after a session that did not close, shown for 20
/// seconds.
pub const DID_NOT_CLOSE_NOTICE: &str = "The client did not close normally last time. Help > Collect a Bug Report includes what Windows recorded about it.";

/// The warning `main` logs for a safe start.
pub fn safe_start_log_line() -> String {
    format!(
        "Safe start: {} are off",
        startup_guard::safe_start_skips().join(", ")
    )
}

/// The `QMessageBox` of `main`: "Safe Start" (the default) or "Start
/// Normally". True for a safe start. Where the native dialog cannot show
/// its own button names it shows OK and Cancel, and OK is the safe start.
#[allow(
    clippy::disallowed_methods,
    reason = "the startup guard asks before the window exists, as Main.cpp does"
)]
pub fn ask_safe_start() -> bool {
    let answer = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title(crate::shell::APPLICATION_NAME)
        .set_description(format!(
            "The client did not finish starting last time.\n\n{}",
            safe_start_question()
        ))
        .set_buttons(rfd::MessageButtons::OkCancelCustom(
            "Safe Start".into(),
            "Start Normally".into(),
        ))
        .show();
    match answer {
        rfd::MessageDialogResult::Custom(label) => label == "Safe Start",
        rfd::MessageDialogResult::Ok | rfd::MessageDialogResult::Yes => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "caspar-startup-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_start_that_never_finished_offers_a_safe_start() {
        let dir = folder();
        let first = StartupGuard::new(&dir).with_identity(100, "321");
        assert_eq!(first.judge(|_| false), Last::Clean);
        first.begin();
        let text = std::fs::read_to_string(first.starting_path()).unwrap();
        assert!(text.starts_with("pid=100\nwhen="), "{text}");
        assert!(text.ends_with("\nbuild=321\n"), "{text}");

        // The process died before its window: the next start sees it.
        let second = StartupGuard::new(&dir).with_identity(200, "321");
        assert_eq!(second.judge(|_| false), Last::StartFailed);
        // Unless that process is still running (a second client).
        assert_eq!(second.judge(|pid| pid == 100), Last::Clean);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_session_that_did_not_close_is_reported_and_a_closed_one_is_clean() {
        let dir = folder();
        let guard = StartupGuard::new(&dir).with_identity(100, "321");
        guard.begin();
        guard.started();
        assert!(!guard.starting_path().exists());
        assert!(guard.running_path().exists());

        let next = StartupGuard::new(&dir).with_identity(200, "321");
        assert_eq!(next.judge(|_| false), Last::DidNotClose);
        // This process's own id is never another client.
        let same = StartupGuard::new(&dir).with_identity(100, "321");
        assert_eq!(same.judge(|_| true), Last::DidNotClose);

        guard.closed();
        assert!(!guard.running_path().exists());
        assert_eq!(next.judge(|_| false), Last::Clean);

        // begin() clears a running marker left behind.
        guard.started();
        next.begin();
        assert!(!next.running_path().exists());
        assert!(next.starting_path().exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn texts_are_the_originals() {
        assert!(safe_start_question().starts_with(
            "Start safely? A safe start leaves off:\n\n- the offer to recover auto-saved rundowns"
        ));
        assert!(safe_start_notice().starts_with("SAFE START: the offer to recover"));
        assert!(safe_start_notice().ends_with(
            ", the HTML template preview are off. Start the client normally to have them back."
        ));
        assert!(safe_start_log_line().starts_with("Safe start: the offer"));
    }
}
