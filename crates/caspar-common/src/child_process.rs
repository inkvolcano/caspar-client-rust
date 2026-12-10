//! Programs the client starts, and what happens to them when it quits.
//!
//! In the C++ client the only children are `QProcess` objects owned by a
//! widget (Shell Command items, the server download's unpacker) or detached
//! on purpose (`startDetached`: servers, the scanner, the update scripts).
//! When the window goes, each owned `QProcess` is destroyed with it, and
//! `~QProcess` logs `QProcess: Destroyed while process ("<program>") is still
//! running.`, kills the program and waits for it (`waitForFinished()`, at
//! most 30 s). Nothing the client owns is left running after it exits.
//!
//! The Rust client has more children (the preview's `ffmpeg`/`ffprobe`
//! decoders run as programs, where the C++ linked libVLC in), and some are
//! held by reader threads that are never joined. `std::process::Child`
//! does nothing when dropped, and a thread still running when `main`
//! returns is not unwound, so either way the program would outlive the
//! client. [`TrackedChild`] is a `Child` that is killed and waited for when
//! it is dropped, as `~QProcess` does, and that [`kill_all`] can reach from
//! the shutdown sequence wherever it is held.
//!
//! Detached programs (`startDetached`) are not tracked: they are meant to
//! outlive the client, as in the original.

use std::io;
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{Duration, Instant};

/// `QProcess::waitForFinished()`'s default: how long a killed program is
/// waited for before it is given up on.
pub const WAIT_AFTER_KILL: Duration = Duration::from_secs(30);

/// How often a wait looks again. Short: a killed program usually ends at
/// once, and the wait is on the quit path.
const POLL: Duration = Duration::from_millis(2);

struct Inner {
    child: Mutex<Child>,
    /// The program as started (`QProcess::program()`), for the warning.
    program: String,
    /// Whether to log Qt's "Destroyed while process ... is still running."
    /// when it is let go (or reached by [`kill_all`]) while running: only for
    /// what the original ran through `QProcess`; the preview's decoders are
    /// this port's own.
    warn: bool,
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, Child> {
        // A panic while the lock was held leaves the Child as it was.
        self.child.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn try_wait(&self) -> io::Result<Option<ExitStatus>> {
        self.lock().try_wait()
    }

    /// `kill()` then `waitForFinished(timeout)`. `true` if the program has
    /// ended (or had already).
    fn kill_and_wait(&self, timeout: Duration) -> bool {
        match self.try_wait() {
            Ok(Some(_)) => return true,
            Err(_) => return true,
            Ok(None) => {}
        }
        if self.warn {
            log::warn!(
                "QProcess: Destroyed while process (\"{}\") is still running.",
                self.program
            );
        }
        let _ = self.lock().kill();
        self.wait_for(timeout).is_some()
    }

    fn wait_for(&self, timeout: Duration) -> Option<ExitStatus> {
        let end = Instant::now().checked_add(timeout);
        loop {
            match self.try_wait() {
                Ok(Some(status)) => return Some(status),
                Ok(None) => {}
                Err(_) => return None,
            }
            if end.is_some_and(|end| Instant::now() >= end) {
                return None;
            }
            // The lock is not held while sleeping: kill_all may need it.
            std::thread::sleep(POLL);
        }
    }
}

fn registry() -> &'static Mutex<Vec<Weak<Inner>>> {
    static REGISTRY: OnceLock<Mutex<Vec<Weak<Inner>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(Vec::new()))
}

fn registered() -> MutexGuard<'static, Vec<Weak<Inner>>> {
    registry().lock().unwrap_or_else(|e| e.into_inner())
}

/// A started program that is killed and waited for when dropped, and that
/// [`kill_all`] reaches wherever it is held.
pub struct TrackedChild {
    inner: Arc<Inner>,
}

impl TrackedChild {
    /// Start `command`. `warn_if_running` asks for Qt's "Destroyed while
    /// process" warning when it is let go while still running (a program
    /// the original ran through `QProcess`).
    pub fn spawn(command: &mut Command, warn_if_running: bool) -> io::Result<Self> {
        let program = command.get_program().to_string_lossy().into_owned();
        let child = command.spawn()?;
        let inner = Arc::new(Inner {
            child: Mutex::new(child),
            program,
            warn: warn_if_running,
        });
        let mut list = registered();
        // Forget the ones already let go, so the list does not grow.
        list.retain(|weak| weak.strong_count() > 0);
        list.push(Arc::downgrade(&inner));
        Ok(Self { inner })
    }

    /// The program's process id.
    pub fn id(&self) -> u32 {
        self.inner.lock().id()
    }

    /// The program as started.
    pub fn program(&self) -> &str {
        &self.inner.program
    }

    /// Its standard input, if piped and not taken yet.
    pub fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.inner.lock().stdin.take()
    }

    /// Its standard output, if piped and not taken yet.
    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.inner.lock().stdout.take()
    }

    /// Its standard error, if piped and not taken yet.
    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.inner.lock().stderr.take()
    }

    /// `kill()`: SIGKILL on Unix, `TerminateProcess` on Windows, as
    /// `QProcess::kill`. Does not wait.
    pub fn kill(&mut self) -> io::Result<()> {
        self.inner.lock().kill()
    }

    /// Whether it has ended, without waiting.
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.inner.try_wait()
    }

    /// Wait up to `timeout` for it to end (`waitForFinished(ms)`).
    pub fn wait_for(&mut self, timeout: Duration) -> Option<ExitStatus> {
        self.inner.wait_for(timeout)
    }

    /// Wait for it to end, however long that takes.
    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        loop {
            if let Some(status) = self.inner.try_wait()? {
                return Ok(status);
            }
            std::thread::sleep(POLL);
        }
    }
}

impl std::fmt::Debug for TrackedChild {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrackedChild")
            .field("program", &self.inner.program)
            .finish()
    }
}

/// How long dropping a [`TrackedChild`] waits for the killed program on the
/// dropping thread before the rest of the wait moves to a thread of its own.
pub const DROP_WAIT: Duration = Duration::from_millis(20);

impl Drop for TrackedChild {
    /// `~QProcess`: kill what still runs and wait for it. The window often
    /// drops these (a Shell Command row removed, the preview seeking), and
    /// `~QProcess` blocked the GUI thread for as long as the program took to
    /// end, up to 30 s: here the dropping thread waits [`DROP_WAIT`] at most
    /// and a `child-reaper` thread waits out the rest. The program stays
    /// tracked until then, so [`kill_all`] at quit still waits for it.
    fn drop(&mut self) {
        if self.inner.kill_and_wait(DROP_WAIT) {
            return;
        }
        let inner = Arc::clone(&self.inner);
        let reaper = std::thread::Builder::new()
            .name("child-reaper".into())
            .spawn(move || {
                // Killed already, and warned about if it had to be.
                if inner.wait_for(WAIT_AFTER_KILL).is_none() {
                    log::warn!("{} did not end after it was killed", inner.program);
                }
            });
        if reaper.is_err() {
            self.inner.wait_for(WAIT_AFTER_KILL);
        }
    }
}

/// What [`kill_all`] did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct KillReport {
    /// Programs that were still running and were killed.
    pub killed: Vec<String>,
    /// Programs that did not end within the wait (none, unless the system
    /// refuses to kill them).
    pub left: Vec<String>,
}

/// Every tracked program still running: kill it and wait up to `timeout`
/// for each, as the window's `QProcess` children are destroyed after
/// `application.exec()` returns. Holders keep their handles; a later drop
/// finds the program already gone.
pub fn kill_all(timeout: Duration) -> KillReport {
    let live: Vec<Arc<Inner>> = registered().iter().filter_map(Weak::upgrade).collect();
    let mut report = KillReport::default();
    for inner in live {
        if matches!(inner.try_wait(), Ok(Some(_)) | Err(_)) {
            continue;
        }
        if inner.kill_and_wait(timeout) {
            report.killed.push(inner.program.clone());
        } else {
            report.left.push(inner.program.clone());
        }
    }
    registered().retain(|weak| weak.strong_count() > 0);
    report
}

/// How many tracked programs are still running (for the shutdown tests).
pub fn running() -> usize {
    registered()
        .iter()
        .filter_map(Weak::upgrade)
        .filter(|inner| matches!(inner.try_wait(), Ok(None)))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program that runs until it is killed.
    fn sleeper() -> Command {
        if cfg!(windows) {
            let mut c = Command::new("ping");
            c.args(["-n", "60", "127.0.0.1"]);
            c
        } else {
            let mut c = Command::new("sleep");
            c.arg("60");
            c
        }
    }

    // One test, so the global registry is not shared between threads of
    // the test harness while counting.
    // difference: common/tracked-child-drop-waits-briefly
    #[test]
    fn drop_and_kill_all_leave_nothing_running() {
        let mut quick = TrackedChild::spawn(&mut sleeper(), true).unwrap();
        quick.kill().unwrap();
        assert!(quick.wait_for(Duration::from_secs(10)).is_some());

        let dropped = TrackedChild::spawn(&mut sleeper(), false).unwrap();
        let start = Instant::now();
        drop(dropped);
        // At most DROP_WAIT on the dropping thread, however long the
        // program takes to end; the scheduler gets some slack.
        assert!(start.elapsed() < DROP_WAIT + Duration::from_millis(500));
        let end = Instant::now() + Duration::from_secs(10);
        while running() > 0 && Instant::now() < end {
            std::thread::sleep(POLL);
        }
        assert_eq!(running(), 0, "the reaper waited the dropped program out");

        let a = TrackedChild::spawn(&mut sleeper(), true).unwrap();
        let b = TrackedChild::spawn(&mut sleeper(), false).unwrap();
        let held = std::thread::spawn(move || {
            let mut b = b;
            // A holder blocked on its program, as a reader thread is.
            b.wait().map(|_| ())
        });
        assert!(running() >= 2);
        let report = kill_all(Duration::from_secs(10));
        assert_eq!(report.left, Vec::<String>::new());
        assert!(report.killed.len() >= 2, "{report:?}");
        assert!(held.join().unwrap().is_ok());
        drop(a);
        assert_eq!(running(), 0);
    }
}
