//! What the client leaves behind when it crashes.
//!
//! The original relied on Windows for this: a crash went to Windows Error
//! Reporting, which recorded it in the Application event log and the WER
//! report archive and, where set up, wrote a dump to
//! `%LOCALAPPDATA%\CrashDumps\casparcg-client.exe.<pid>.dmp`. Help > Collect a
//! Bug Report gathers all three, and `read-crash-dump` (the port of
//! `tools/read-crash-dump.ps1`) reads a dump with the release's symbols.
//!
//! The port keeps that and adds what a Rust client needs:
//!
//! - A panic is written to the log as an `[F]` line with the thread, the
//!   place, the message and a backtrace. A panic is not a crash to Windows
//!   (the panicking thread unwinds, and a panic on the main thread ends the
//!   process with exit code 101), so on Windows the hook also writes a dump,
//!   with the same name and in the same folder WER would, for the bug report
//!   to find.
//! - On Windows an unhandled exception (an access violation in the NDI
//!   runtime, say) writes a dump the same way before Windows handles it, so a
//!   dump exists even where WER's LocalDumps is not set up; WER still records
//!   the crash as before.
//!
//! - A panic caught by [`catch`] (a panel's drawing code, say) is written the
//!   same way but as a `[C]` line naming what was running, and the client
//!   carries on. Its report is written on a thread of its own
//!   (`crash-report`), because naming the frames of a backtrace reads the
//!   debug info and takes tens to hundreds of milliseconds, and the thread
//!   that panicked may be the on-air engine's, holding the lock its timers
//!   need. [`flush`] waits for it. A place that panics again is written as one line on its 2nd,
//!   4th, 8th... time ([`Repeats`]), so a panel that fails on every frame
//!   does not fill the log.
//!
//! At most [`MAX_DUMPS`] dumps are written per run, only for a panic nothing
//! caught, and only on the first panic at a place.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, PanicHookInfo};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::line::Level;
use crate::logger;

/// Dumps written by one run of the client, at most.
pub const MAX_DUMPS: usize = 3;

/// The release executable's name, as WER puts it in a dump's name and as
/// `BugReportRules::isClientDump` looks for it.
pub const DEFAULT_EXE: &str = "casparcg-client.exe";

static DUMPS: AtomicUsize = AtomicUsize::new(0);
static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();

/// `casparcg-client.exe.14952.dmp`, then `casparcg-client.exe.14952.2.dmp`
/// for a second dump in the same run. Both pass
/// `BugReportRules::isClientDump`.
pub fn dump_name(exe: &str, pid: u32, nth: usize) -> String {
    if nth <= 1 {
        format!("{exe}.{pid}.dmp")
    } else {
        format!("{exe}.{pid}.{nth}.dmp")
    }
}

/// `%LOCALAPPDATA%\CrashDumps` on Windows, where WER writes and the bug
/// report looks; `None` elsewhere (the original has no dumps there either).
pub fn dump_folder() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("CrashDumps"))
    } else {
        None
    }
}

/// The `[F]` line for a panic: as Rust's own hook prints it, with a
/// backtrace. The lines after the first do not start with `[`, so Help >
/// Show Log keeps them with their entry.
pub fn panic_text(
    thread: Option<&str>,
    location: Option<String>,
    payload: &str,
    backtrace: &str,
) -> String {
    let mut text = format!(
        "thread '{}' panicked at {}:\n{}",
        thread.unwrap_or("<unnamed>"),
        location.unwrap_or_else(|| "<unknown>".into()),
        payload
    );
    let backtrace = backtrace.trim_end();
    if !backtrace.is_empty() {
        text.push_str("\nstack backtrace:\n");
        text.push_str(backtrace);
    }
    text
}

fn payload_text(info: &PanicHookInfo) -> String {
    if let Some(s) = info.payload().downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = info.payload().downcast_ref::<String>() {
        s.clone()
    } else {
        "Box<dyn Any>".to_string()
    }
}

/// Installs the panic hook and, on Windows, the unhandled-exception filter.
/// Dumps go to [`dump_folder`]. Call once, after [`crate::init`].
pub fn install() {
    install_with(dump_folder());
}

/// [`install`] with the dump folder given (`None`: no dumps).
pub fn install_with(folder: Option<PathBuf>) {
    let _ = FOLDER.set(folder);
    std::panic::set_hook(Box::new(|info| {
        let thread = std::thread::current();
        let location = info.location().map(|l| l.to_string());
        let message = payload_text(info);
        let context = CONTEXT.with(|c| c.borrow().last().cloned());
        LAST.with(|last| {
            *last.borrow_mut() = Some(Caught {
                message: message.clone(),
                location: location.clone(),
            })
        });
        // Caught by [`catch`]: the client goes on, so it is not an `[F]`.
        let level = if context.is_some() {
            Level::Critical
        } else {
            Level::Fatal
        };
        let key = location.clone().unwrap_or_default();
        let seen = REPEATS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .record(&key);
        match seen {
            // A caught panic: the thread goes on, and may be the on-air
            // engine's with its lock held, so the slow part (naming the
            // frames, writing the dump) is done on the reporter thread.
            Seen::First if context.is_some() => {
                let job = Report {
                    level,
                    thread: thread.name().map(str::to_string),
                    location,
                    message,
                    addresses: crate::frames::capture(),
                    context,
                };
                if let Err(unsent) = reporter().send(Job::Report(Box::new(job))) {
                    if let Job::Report(job) = unsent.0 {
                        job.write();
                    }
                }
            }
            // Not caught: the thread is going down, and with it perhaps the
            // process; write it now.
            Seen::First => Report {
                level,
                thread: thread.name().map(str::to_string),
                location,
                message,
                addresses: crate::frames::capture(),
                context,
            }
            .write(),
            Seen::Again(times) => logger::write(
                level,
                &repeat_text(thread.name(), location, &message, times, context.as_deref()),
            ),
            Seen::Quiet => {}
        }
    }));
    #[cfg(windows)]
    windows::install_filter();
}

/// A panic's full report, written by [`Report::write`].
struct Report {
    level: Level,
    thread: Option<String>,
    location: Option<String>,
    message: String,
    /// The return addresses, taken on the panicking thread by
    /// `frames::capture` (a lock-free walk into a buffer); named here, on
    /// the reporter. Not `std::backtrace::Backtrace::force_capture`: std
    /// walks the stack under a process-wide lock that naming the frames also
    /// holds, for the whole 100-400 ms of it, so a second panic on the
    /// on-air engine's thread would wait for the first one's report with the
    /// engine's lock held.
    addresses: Vec<usize>,
    context: Option<String>,
}

impl Report {
    /// Names the frames (slow: it reads the debug info) and writes the
    /// entry; for a panic nothing caught, also the dump.
    fn write(self) {
        let backtrace = backtrace_text(&self.addresses);
        let mut text = panic_text(
            self.thread.as_deref(),
            self.location,
            &self.message,
            &backtrace,
        );
        // Where each frame was, as module+offset: a release build's
        // backtrace names no file or line (its symbols are a release asset),
        // and `cargo xtask symbolicate` reads these instead.
        text.push('\n');
        text.push_str(&crate::frames::block(&self.addresses));
        if let Some(context) = &self.context {
            text.push_str(&caught_note(context));
        }
        logger::write(self.level, &text);
        // A caught panic gets no dump: written here, on the reporter thread
        // after the panicking thread has moved on, it would show the wrong
        // moment, and writing it on the panicking thread would stall it
        // (the on-air engine's, perhaps). The log entry has the backtrace.
        if self.context.is_none() {
            if let Some(Some(folder)) = FOLDER.get() {
                if let Some(path) = write_dump(folder, None) {
                    logger::write(
                        self.level,
                        &format!("Crash dump written to {}", path.display()),
                    );
                }
            }
        }
    }
}

/// The frames as std prints them (`  3: name` then `at file:line:col`),
/// starting below the panic machinery.
fn backtrace_text(addresses: &[usize]) -> String {
    let mut lines: Vec<(String, Option<String>)> = Vec::new();
    for (n, &address) in addresses.iter().enumerate() {
        // A return address points after the call; one back is inside it.
        let lookup = if n == 0 {
            address
        } else {
            address.saturating_sub(1)
        };
        let mut found = false;
        backtrace::resolve(lookup as *mut std::ffi::c_void, |symbol| {
            found = true;
            let name = symbol
                .name()
                .map_or_else(|| "<unknown>".to_string(), |n| format!("{n:#}"));
            let at = symbol.filename().map(|file| {
                format!(
                    "{}:{}:{}",
                    file.display(),
                    symbol.lineno().unwrap_or(0),
                    symbol.colno().unwrap_or(0)
                )
            });
            lines.push((name, at));
        });
        if !found {
            lines.push((format!("0x{address:x}"), None));
        }
    }
    // The walk, the hook and the panic machinery come first: skip them, up
    // to the first frame that is none of those.
    let machinery = |name: &str| {
        [
            "backtrace::",
            "caspar_log::crash::",
            "caspar_log::frames::",
            "std::panicking::",
            "core::panicking::",
            "std::sys::backtrace::",
            "rust_begin_unwind",
            "__rustc::",
            "<alloc::boxed::Box<",
        ]
        .iter()
        .any(|prefix| name.starts_with(prefix))
            || name.contains("rust_begin_unwind")
    };
    let start = lines
        .iter()
        .position(|(name, _)| !machinery(name))
        .unwrap_or(0);
    let start = if start >= lines.len() { 0 } else { start };
    let mut text = String::new();
    for (n, (name, at)) in lines[start..].iter().enumerate() {
        text.push_str(&format!("{n:>4}: {name}\n"));
        if let Some(at) = at {
            text.push_str(&format!("             at {at}\n"));
        }
    }
    text
}

enum Job {
    Report(Box<Report>),
    Flush(std::sync::mpsc::Sender<()>),
}

/// The thread that writes caught panics' reports, started with the first.
fn reporter() -> std::sync::mpsc::Sender<Job> {
    static SENDER: OnceLock<Mutex<std::sync::mpsc::Sender<Job>>> = OnceLock::new();
    SENDER
        .get_or_init(|| {
            let (sender, jobs) = std::sync::mpsc::channel::<Job>();
            let spawned = std::thread::Builder::new()
                .name("crash-report".into())
                .spawn(move || {
                    for job in jobs {
                        match job {
                            Job::Report(report) => report.write(),
                            Job::Flush(done) => {
                                let _ = done.send(());
                            }
                        }
                    }
                });
            // Without the thread the receiver is gone, sends fail and the
            // hook writes the report itself.
            drop(spawned);
            Mutex::new(sender)
        })
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

/// Waits (up to five seconds) until every caught panic's report so far is in
/// the log. Call before the process ends normally, and in tests before
/// reading the log.
pub fn flush() {
    let (done, wait) = std::sync::mpsc::channel();
    if reporter().send(Job::Flush(done)).is_ok() {
        let _ = wait.recv_timeout(std::time::Duration::from_secs(5));
    }
}

/// What [`catch`] caught: the panic's message and where it happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caught {
    /// The panic's message (`index out of bounds: ...`).
    pub message: String,
    /// `src/file.rs:12:5`, when the panic hook saw it.
    pub location: Option<String>,
}

impl std::fmt::Display for Caught {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.location {
            Some(location) => write!(f, "{} ({location})", self.message),
            None => f.write_str(&self.message),
        }
    }
}

thread_local! {
    /// What the code running under [`catch`] on this thread is, innermost last.
    static CONTEXT: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// The last panic the hook saw on this thread.
    static LAST: RefCell<Option<Caught>> = const { RefCell::new(None) };
}

static REPEATS: Mutex<Repeats> = Mutex::new(Repeats::new());

/// Runs `f`, and if it panics, returns what panicked instead of unwinding
/// further. `context` names what was running (`the Library panel`): the
/// panic hook writes it with the panic, as a `[C]` line rather than `[F]`,
/// because the client carries on.
///
/// The state `f` was changing may be half changed. The caller must not trust
/// it: the panel guard in `caspar-ui` stops drawing a panel that panicked
/// until the operator asks for it again.
///
/// Needs `panic = "unwind"`, which every profile of the workspace uses; with
/// `abort` the process ends at the panic.
pub fn catch<R>(context: &str, f: impl FnOnce() -> R) -> Result<R, Caught> {
    CONTEXT.with(|c| c.borrow_mut().push(context.to_string()));
    LAST.with(|last| last.borrow_mut().take());
    let result = std::panic::catch_unwind(AssertUnwindSafe(f));
    CONTEXT.with(|c| c.borrow_mut().pop());
    result.map_err(|payload| {
        LAST.with(|last| last.borrow_mut().take())
            .unwrap_or_else(|| Caught {
                // No hook installed (a test): the payload alone.
                message: payload
                    .downcast_ref::<&str>()
                    .map(|s| (*s).to_string())
                    .or_else(|| payload.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "Box<dyn Any>".to_string()),
                location: None,
            })
    })
}

/// The line under a caught panic's report.
pub fn caught_note(context: &str) -> String {
    format!("\nCaught in {context}; the client keeps running.")
}

/// The one line written when a place panics again.
pub fn repeat_text(
    thread: Option<&str>,
    location: Option<String>,
    payload: &str,
    times: usize,
    context: Option<&str>,
) -> String {
    let mut text = format!(
        "thread '{}' panicked at {} again ({times} times): {}",
        thread.unwrap_or("<unnamed>"),
        location.unwrap_or_else(|| "<unknown>".into()),
        payload.lines().next().unwrap_or_default()
    );
    if let Some(context) = context {
        text.push_str(&format!(" (caught in {context})"));
    }
    text
}

/// How often a place has panicked, so a panel that panics on every frame
/// does not fill the log: the first panic is written in full, with its
/// backtrace and a dump; after that only the 2nd, 4th, 8th... as one line.
#[derive(Debug, Default)]
pub struct Repeats {
    counts: Vec<(String, usize)>,
}

/// What [`Repeats::record`] says to write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// Never seen: the full report.
    First,
    /// Seen this many times, a power of two: one line.
    Again(usize),
    /// Nothing.
    Quiet,
}

impl Repeats {
    /// Nothing seen yet.
    pub const fn new() -> Self {
        Repeats { counts: Vec::new() }
    }

    /// Counts one panic at `location`.
    pub fn record(&mut self, location: &str) -> Seen {
        let times = match self.counts.iter_mut().find(|(l, _)| l == location) {
            Some((_, count)) => {
                *count += 1;
                *count
            }
            None => {
                self.counts.push((location.to_string(), 1));
                1
            }
        };
        if times == 1 {
            Seen::First
        } else if times.is_power_of_two() {
            Seen::Again(times)
        } else {
            Seen::Quiet
        }
    }
}

/// Writes a dump of this process into `folder`, unless [`MAX_DUMPS`] have
/// been written already or the platform has no dumps. Returns its path.
pub fn write_dump(folder: &Path, exception: Option<*const core::ffi::c_void>) -> Option<PathBuf> {
    let nth = DUMPS.fetch_add(1, Ordering::SeqCst) + 1;
    if nth > MAX_DUMPS {
        return None;
    }
    // Always the release executable's name, whatever this one is called
    // (`cargo run` builds `caspar-client`), so the bug report picks it up.
    let path = folder.join(dump_name(DEFAULT_EXE, std::process::id(), nth));
    #[cfg(windows)]
    {
        windows::write(&path, exception).then_some(path)
    }
    #[cfg(not(windows))]
    {
        let _ = (path, exception);
        None
    }
}

#[cfg(windows)]
#[allow(unsafe_code)] // minidumps and the exception filter: see docs/unsafe.md
mod windows {
    use std::ffi::c_void;
    use std::fs::{self, File};
    use std::os::windows::io::AsRawHandle;
    use std::path::Path;

    use windows_sys::Win32::Foundation::FALSE;
    use windows_sys::Win32::System::Diagnostics::Debug::{
        MiniDumpWithDataSegs, MiniDumpWithHandleData, MiniDumpWithIndirectlyReferencedMemory,
        MiniDumpWithThreadInfo, MiniDumpWithUnloadedModules, MiniDumpWriteDump,
        SetUnhandledExceptionFilter, EXCEPTION_POINTERS, MINIDUMP_EXCEPTION_INFORMATION,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId,
    };

    use crate::line::Level;
    use crate::logger;

    /// Writes a dump of this process to `path`. `exception` is the
    /// `EXCEPTION_POINTERS` of an unhandled exception, so the dump opens at
    /// the faulting instruction; without it, at the thread that wrote it.
    pub fn write(path: &Path, exception: Option<*const c_void>) -> bool {
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let Ok(file) = File::create(path) else {
            return false;
        };
        let info = exception.map(|pointers| MINIDUMP_EXCEPTION_INFORMATION {
            // SAFETY: GetCurrentThreadId takes nothing and cannot fail.
            ThreadId: unsafe { GetCurrentThreadId() },
            ExceptionPointers: pointers as *mut EXCEPTION_POINTERS,
            ClientPointers: FALSE,
        });
        let kind = MiniDumpWithDataSegs
            | MiniDumpWithHandleData
            | MiniDumpWithIndirectlyReferencedMemory
            | MiniDumpWithThreadInfo
            | MiniDumpWithUnloadedModules;
        // SAFETY: GetCurrentProcess is a pseudo-handle that needs no closing;
        // `file` is open for writing and outlives the call (dropped after
        // it); `info`, when there is one, outlives the call and its
        // `ExceptionPointers` came from Windows for the exception being
        // handled on this thread (`ClientPointers: FALSE` says they are in
        // this process). The two optional streams are null, which is allowed.
        let ok = unsafe {
            MiniDumpWriteDump(
                GetCurrentProcess(),
                GetCurrentProcessId(),
                file.as_raw_handle() as _,
                kind,
                info.as_ref().map_or(std::ptr::null(), |i| {
                    i as *const MINIDUMP_EXCEPTION_INFORMATION
                }),
                std::ptr::null(),
                std::ptr::null(),
            )
        };
        drop(file);
        if ok == 0 {
            let _ = fs::remove_file(path);
        }
        ok != 0
    }

    unsafe extern "system" fn filter(pointers: *const EXCEPTION_POINTERS) -> i32 {
        // SAFETY: Windows calls the filter with a pointer to the
        // EXCEPTION_POINTERS of the exception being handled, valid for the
        // whole call; `as_ref` copes with null for both levels.
        let code = unsafe { pointers.as_ref().and_then(|p| p.ExceptionRecord.as_ref()) }
            .map(|r| (r.ExceptionCode as u32, r.ExceptionAddress as usize));
        if let Some(Some(folder)) = super::FOLDER.get() {
            let written = super::write_dump(folder, Some(pointers as *const c_void));
            let place = match code {
                Some((code, address)) => match crate::frames::module_of(address) {
                    Some(m) => format!(
                        "exception 0x{code:08X} at 0x{address:x} ({}+0x{:x})",
                        m.name,
                        address - m.base
                    ),
                    None => format!("exception 0x{code:08X} at 0x{address:x}"),
                },
                None => "exception".to_string(),
            };
            let mut line = match written {
                Some(path) => format!(
                    "Unhandled {place}; crash dump written to {}",
                    path.display()
                ),
                None => format!("Unhandled {place}"),
            };
            // The faulting frame first, then this thread's stack, which
            // still holds the frames below the fault. One past the fault,
            // since symbolicate looks up the byte before each return address.
            let mut addresses = Vec::new();
            if let Some((_, address)) = code {
                addresses.push(address + 1);
            }
            addresses.extend(crate::frames::capture());
            line.push('\n');
            line.push_str(&crate::frames::block(&addresses));
            logger::write(Level::Fatal, &line);
        }
        // EXCEPTION_CONTINUE_SEARCH: Windows Error Reporting goes on to
        // record the crash, as it did for the original.
        0
    }

    pub fn install_filter() {
        // SAFETY: `filter` has the LPTOP_LEVEL_EXCEPTION_FILTER signature
        // and, being a fn item, lives for the whole process. The previous
        // filter it returns is not needed.
        unsafe {
            SetUnhandledExceptionFilter(Some(filter));
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_dump_without_an_exception_is_a_minidump() {
            let dir = std::env::temp_dir().join(format!("caspar-dump-{}", std::process::id()));
            let path = dir.join("test.dmp");
            assert!(write(&path, None));
            let bytes = fs::read(&path).unwrap();
            assert_eq!(&bytes[..4], b"MDMP");
            let _ = fs::remove_dir_all(&dir);
        }

        #[test]
        fn the_filter_copes_with_null_and_lets_windows_go_on() {
            // SAFETY: the filter is written to accept null (see above).
            assert_eq!(unsafe { filter(std::ptr::null()) }, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: log/client-writes-own-crash-dumps-windows
    #[test]
    fn dump_names_are_client_dumps() {
        for nth in 1..=MAX_DUMPS {
            let name = dump_name(DEFAULT_EXE, 14952, nth);
            assert!(
                caspar_common::bug_report_rules::is_client_dump(&name),
                "{name}"
            );
        }
        assert_eq!(
            dump_name(DEFAULT_EXE, 14952, 1),
            "casparcg-client.exe.14952.dmp"
        );
        assert_eq!(
            dump_name(DEFAULT_EXE, 14952, 2),
            "casparcg-client.exe.14952.2.dmp"
        );
    }

    #[test]
    fn panic_text_shape() {
        let text = panic_text(
            Some("main"),
            Some("src/x.rs:3:5".into()),
            "index out of bounds",
            "   0: f\n             at src/x.rs:3:5\n",
        );
        assert_eq!(
            text,
            "thread 'main' panicked at src/x.rs:3:5:\nindex out of bounds\nstack backtrace:\n   0: f\n             at src/x.rs:3:5"
        );
        let entries =
            caspar_common::log_lines::parse(&format!("[2026-12-10 01:02:03.004] [1] [F] {text}\n"));
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].level, 'F');
        assert!(entries[0].text.ends_with("at src/x.rs:3:5"));
        assert_eq!(
            panic_text(None, None, "x", ""),
            "thread '<unnamed>' panicked at <unknown>:\nx"
        );
    }
}

#[cfg(test)]
mod catch_tests {
    use super::*;

    // difference: log/place-panics-again-written-short
    #[test]
    fn repeats_write_the_first_and_then_powers_of_two() {
        let mut repeats = Repeats::new();
        let seen: Vec<Seen> = (0..9).map(|_| repeats.record("a.rs:1:1")).collect();
        assert_eq!(
            seen,
            [
                Seen::First,
                Seen::Again(2),
                Seen::Quiet,
                Seen::Again(4),
                Seen::Quiet,
                Seen::Quiet,
                Seen::Quiet,
                Seen::Again(8),
                Seen::Quiet,
            ]
        );
        assert_eq!(repeats.record("b.rs:1:1"), Seen::First);
    }

    #[test]
    fn repeat_text_shape() {
        assert_eq!(
            repeat_text(
                Some("main"),
                Some("src/x.rs:3:5".into()),
                "boom\nmore",
                4,
                Some("the Library panel")
            ),
            "thread 'main' panicked at src/x.rs:3:5 again (4 times): boom (caught in the Library panel)"
        );
    }

    // difference: log/panic-does-not-end-client-itself
    #[test]
    fn catch_returns_the_value_or_the_panic() {
        assert_eq!(catch("x", || 5), Ok(5));
        let caught = catch("x", || -> i32 { panic!("bad {}", 1) }).unwrap_err();
        assert_eq!(caught.message, "bad 1");
        // Nested: the inner one is caught, the outer goes on.
        let outer = catch("outer", || {
            let inner = catch("inner", || panic!("inner"));
            inner.is_err()
        });
        assert_eq!(outer, Ok(true));
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    // difference: log/client-writes-own-crash-dumps-windows
    #[test]
    fn writes_a_minidump() {
        let dir = std::env::temp_dir().join(format!("caspar-log-dump-{}", std::process::id()));
        let path = write_dump(&dir, None).expect("a dump");
        let bytes = std::fs::read(&path).unwrap();
        // MINIDUMP_HEADER.Signature
        assert_eq!(&bytes[..4], b"MDMP");
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(name.ends_with(&format!(".{}.dmp", std::process::id())));
        let _ = std::fs::remove_dir_all(dir);
    }
}
