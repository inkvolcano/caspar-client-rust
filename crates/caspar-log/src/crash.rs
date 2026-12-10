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
//! At most [`MAX_DUMPS`] dumps are written per run.

use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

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
        let backtrace = std::backtrace::Backtrace::force_capture().to_string();
        let text = panic_text(
            thread.name(),
            info.location().map(|l| l.to_string()),
            &payload_text(info),
            &backtrace,
        );
        logger::write(Level::Fatal, &text);
        if let Some(Some(folder)) = FOLDER.get() {
            if let Some(path) = write_dump(folder, None) {
                logger::write(
                    Level::Fatal,
                    &format!("Crash dump written to {}", path.display()),
                );
            }
        }
    }));
    #[cfg(windows)]
    windows::install_filter();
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
            // SAFETY: no preconditions.
            ThreadId: unsafe { GetCurrentThreadId() },
            ExceptionPointers: pointers as *mut EXCEPTION_POINTERS,
            ClientPointers: FALSE,
        });
        let kind = MiniDumpWithDataSegs
            | MiniDumpWithHandleData
            | MiniDumpWithIndirectlyReferencedMemory
            | MiniDumpWithThreadInfo
            | MiniDumpWithUnloadedModules;
        // SAFETY: the handles are this process's and an open, writable file;
        // `info` outlives the call.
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
        // SAFETY: Windows passes valid pointers for the exception being handled.
        let code = unsafe { pointers.as_ref().and_then(|p| p.ExceptionRecord.as_ref()) }
            .map(|r| (r.ExceptionCode as u32, r.ExceptionAddress as usize));
        if let Some(Some(folder)) = super::FOLDER.get() {
            let written = super::write_dump(folder, Some(pointers as *const c_void));
            let place = match code {
                Some((code, address)) => format!("exception 0x{code:08X} at 0x{address:x}"),
                None => "exception".to_string(),
            };
            let line = match written {
                Some(path) => format!(
                    "Unhandled {place}; crash dump written to {}",
                    path.display()
                ),
                None => format!("Unhandled {place}"),
            };
            logger::write(Level::Fatal, &line);
        }
        // EXCEPTION_CONTINUE_SEARCH: Windows Error Reporting goes on to
        // record the crash, as it did for the original.
        0
    }

    pub fn install_filter() {
        // SAFETY: `filter` has the signature Windows expects and lives for
        // the whole process.
        unsafe {
            SetUnhandledExceptionFilter(Some(filter));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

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
