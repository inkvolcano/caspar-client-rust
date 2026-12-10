//! Finding, starting and stopping a CasparCG server and its scanner on this
//! machine. Ported from src/Widgets/ServerProcessControl.{h,cpp}.
//!
//! A process is matched by the full path of its executable, so a server
//! running from another folder is never touched. Everything is started
//! detached, so a server started from the client keeps running when the
//! client closes. Finding and stopping work on Windows only, as in the
//! original; elsewhere nothing is found and only starting is offered.

use std::time::{Duration, Instant};

use crate::platform;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
/// A running process.
pub struct Running {
    /// Its process id.
    pub pid: u32,
    /// Empty when this client may not read it (another user, a service).
    pub path: String,
}

fn normalised(path: &str) -> String {
    let mut clean = platform::clean_path(&platform::from_native_separators(path.trim()));
    while clean.ends_with('.') {
        clean.pop();
    }
    clean
}

/// The same file, however it was written: separators, case, a trailing dot.
pub fn same_path(left: &str, right: &str) -> bool {
    if left.trim().is_empty() || right.trim().is_empty() {
        return false;
    }
    qtcompat::compare_case_insensitive(&normalised(left), &normalised(right))
        == std::cmp::Ordering::Equal
}

/// The server's executable from what Settings holds: the executable itself,
/// or the folder it is in.
pub fn server_executable_for(configured: &str) -> String {
    let path = configured.trim();
    if path.is_empty() {
        return String::new();
    }
    if platform::is_dir(path) {
        return platform::file_path(&platform::absolute_file_path(path), "casparcg.exe");
    }
    path.to_string()
}

/// scanner.exe beside the server's executable.
pub fn scanner_path_for(server_executable: &str) -> String {
    if server_executable.trim().is_empty() {
        return String::new();
    }
    platform::file_path(&platform::absolute_dir(server_executable), "scanner.exe")
}

/// Whether processes can be found and stopped here (Windows only).
pub fn supported() -> bool {
    cfg!(windows)
}

/// Every running process whose executable has this file name.
pub fn running_named(file_name: &str) -> Vec<Running> {
    #[cfg(windows)]
    {
        win::running_named(file_name)
    }
    #[cfg(not(windows))]
    {
        let _ = file_name;
        Vec::new()
    }
}

/// The running processes started from exactly this executable.
pub fn running_from(executable: &str) -> Vec<u32> {
    if executable.trim().is_empty() {
        return Vec::new();
    }
    running_named(&platform::file_name(executable))
        .into_iter()
        .filter(|r| same_path(&r.path, executable))
        .map(|r| r.pid)
        .collect()
}

/// Whether process `pid` is still running.
pub fn is_running(pid: u32) -> bool {
    #[cfg(windows)]
    {
        win::is_running(pid)
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        false
    }
}

/// Ends a process. True when the request was accepted.
pub fn terminate(pid: u32) -> bool {
    #[cfg(windows)]
    {
        win::terminate(pid)
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        false
    }
}

/// Starts an executable detached, in its own folder.
pub fn start_detached(executable: &str, arguments: &[String]) -> bool {
    if !platform::exists(executable) {
        return false;
    }
    let absolute = platform::absolute_file_path(executable);
    platform::start_detached(
        &absolute,
        arguments,
        Some(&platform::absolute_dir(executable)),
    )
}

/// What the menu may offer for one executable, and what to say about it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Availability {
    /// Whether Start may be offered.
    pub can_start: bool,
    /// Whether Stop may be offered.
    pub can_stop: bool,
    /// What to say about it.
    pub note: String,
}

/// What the server menu may offer for `what` (server or scanner), given what is known about its executable and processes.
pub fn availability_for(
    what: &str,
    executable_exists: bool,
    can_find: bool,
    running: usize,
    unreadable: usize,
) -> Availability {
    let mut state = Availability::default();

    if !executable_exists {
        state.note = format!("{what} was not found where this server says it is");
        return state;
    }
    if !can_find {
        state.can_start = true;
        state.note = "Stopping and restarting work on Windows only, for now".to_string();
        return state;
    }
    if running > 0 {
        state.can_stop = true;
        state.note = if running > 1 {
            format!("{what} is running ({running} of them)")
        } else {
            format!("{what} is running")
        };
        return state;
    }
    if unreadable > 0 {
        state.note = format!(
            "{what} is running as another user or as a service, and cannot be controlled from here"
        );
        return state;
    }
    state.can_start = true;
    state.note = format!("{what} is not running");
    state
}

/// The process-table operations `stop_then_start` uses, so it can be tested
/// with pretend processes.
pub trait Processes: Send + Sync {
    /// The ids of the processes running `executable`.
    fn running_from(&self, executable: &str) -> Vec<u32>;
    /// Whether process `pid` is running.
    fn is_running(&self, pid: u32) -> bool;
    /// Asks process `pid` to end; false when it could not be asked.
    fn terminate(&self, pid: u32) -> bool;
    /// Whether `path` is a file.
    fn is_file(&self, path: &str) -> bool;
    /// Starts `executable` on its own; false when it did not start.
    fn start_detached(&self, executable: &str) -> bool;
    /// Whether this machine supports any of it.
    fn supported(&self) -> bool;
}

/// This machine.
pub struct System;

impl Processes for System {
    fn running_from(&self, executable: &str) -> Vec<u32> {
        running_from(executable)
    }
    fn is_running(&self, pid: u32) -> bool {
        is_running(pid)
    }
    fn terminate(&self, pid: u32) -> bool {
        terminate(pid)
    }
    fn is_file(&self, path: &str) -> bool {
        platform::is_file(path)
    }
    fn start_detached(&self, executable: &str) -> bool {
        start_detached(executable, &[])
    }
    fn supported(&self) -> bool {
        supported()
    }
}

/// Stops every process running from the `stop` executables, waits up to ten
/// seconds for them to be gone, then starts the `start` executables in order.
/// An empty string when all went well, else what did not. Nothing is started
/// when a process would not stop.
pub async fn stop_then_start(
    processes: &dyn Processes,
    stop: &[String],
    start: &[String],
) -> String {
    let mut stopping: Vec<u32> = Vec::new();
    let mut refused: Vec<String> = Vec::new();
    for executable in stop {
        for pid in processes.running_from(executable) {
            if processes.terminate(pid) {
                stopping.push(pid);
            } else {
                let name = platform::file_name(executable);
                if !refused.contains(&name) {
                    refused.push(name);
                }
            }
        }
    }

    if !refused.is_empty() {
        return format!(
            "{} did not stop. It may run as administrator or as a Windows service, which a client running as a normal user cannot stop. Nothing was started.",
            refused.join(" and ")
        );
    }

    let start_all = || {
        let mut problems: Vec<String> = Vec::new();
        for executable in start {
            if !processes.is_file(executable) {
                continue;
            }
            if processes.supported() && !processes.running_from(executable).is_empty() {
                continue;
            }
            if !processes.start_detached(executable) {
                problems.push(format!(
                    "{} did not start: {}",
                    platform::file_name(executable),
                    platform::to_native_separators(executable)
                ));
            }
        }
        problems.join("\n")
    };

    if stopping.is_empty() {
        return start_all();
    }

    // Polled every 200 ms, as the original's timer does.
    let started = Instant::now();
    loop {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let alive = stopping.iter().any(|&pid| processes.is_running(pid));
        if alive && started.elapsed() < Duration::from_millis(10_000) {
            continue;
        }
        if alive {
            return "It did not stop within ten seconds. Nothing was started.".to_string();
        }
        return start_all();
    }
}

#[cfg(windows)]
#[allow(unsafe_code)] // process snapshot, open, wait, terminate: see docs/unsafe.md
mod win {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

    use super::Running;
    use windows_sys::Win32::Foundation::{INVALID_HANDLE_VALUE, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
        PROCESS_ACCESS_RIGHTS, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        PROCESS_TERMINATE,
    };

    /// `OpenProcess`, owned: closed when dropped, on every path out.
    fn open(access: PROCESS_ACCESS_RIGHTS, pid: u32) -> Option<OwnedHandle> {
        // SAFETY: OpenProcess takes plain values and returns null or a new
        // handle; the handle is checked before use.
        let raw = unsafe { OpenProcess(access, 0, pid) };
        if raw.is_null() {
            return None;
        }
        // SAFETY: a non-null handle OpenProcess just returned is open and
        // owned by nobody else, which is what OwnedHandle needs.
        Some(unsafe { OwnedHandle::from_raw_handle(raw) })
    }

    fn image_path_of(pid: u32) -> String {
        let Some(process) = open(PROCESS_QUERY_LIMITED_INFORMATION, pid) else {
            return String::new();
        };
        let mut buffer = vec![0u16; 260 * 4];
        let mut size = buffer.len() as u32;
        // SAFETY: `process` is open with the query right; `size` says how
        // many u16s `buffer` holds and is set to the count written (without
        // the NUL) on success.
        let ok = unsafe {
            QueryFullProcessImageNameW(process.as_raw_handle(), 0, buffer.as_mut_ptr(), &mut size)
        };
        if ok == 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buffer[..(size as usize).min(buffer.len())])
    }

    /// The NUL-terminated file name in a snapshot entry.
    fn exe_file(entry: &PROCESSENTRY32W) -> String {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        String::from_utf16_lossy(&entry.szExeFile[..len])
    }

    pub fn running_named(file_name: &str) -> Vec<Running> {
        let mut found = Vec::new();
        // SAFETY: plain values in, a new handle or INVALID_HANDLE_VALUE out.
        let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if raw == INVALID_HANDLE_VALUE {
            return found;
        }
        // SAFETY: a valid snapshot handle, owned only here.
        let snapshot = unsafe { OwnedHandle::from_raw_handle(raw) };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        // SAFETY: an open snapshot and an entry whose dwSize is its size, as
        // Process32FirstW requires; it writes only into `entry`.
        let mut more = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) } != 0;
        while more {
            let name = exe_file(&entry);
            if qtcompat::compare_case_insensitive(&name, file_name) == std::cmp::Ordering::Equal {
                found.push(Running {
                    pid: entry.th32ProcessID,
                    path: image_path_of(entry.th32ProcessID),
                });
            }
            // SAFETY: as for Process32FirstW.
            more = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) } != 0;
        }
        found
    }

    pub fn is_running(pid: u32) -> bool {
        let Some(process) = open(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, pid)
        else {
            return false;
        };
        // SAFETY: `process` is open with the synchronize right; a zero
        // timeout only polls.
        unsafe { WaitForSingleObject(process.as_raw_handle(), 0) == WAIT_TIMEOUT }
    }

    pub fn terminate(pid: u32) -> bool {
        let Some(process) = open(PROCESS_TERMINATE, pid) else {
            return false;
        };
        // SAFETY: `process` is open with the terminate right.
        unsafe { TerminateProcess(process.as_raw_handle(), 1) != 0 }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn finds_this_process_by_name_with_its_path() {
            let exe = std::env::current_exe().unwrap();
            let name = exe.file_name().unwrap().to_string_lossy().into_owned();
            let me = std::process::id();
            let found = running_named(&name.to_uppercase());
            let this = found.iter().find(|r| r.pid == me).expect("listed");
            assert!(
                this.path.eq_ignore_ascii_case(&exe.to_string_lossy()),
                "{} vs {}",
                this.path,
                exe.display()
            );
            assert!(is_running(me));
        }

        #[test]
        fn unknown_processes_are_neither_running_nor_terminated() {
            assert!(running_named("no-such-program-caspar.exe").is_empty());
            assert!(!is_running(u32::MAX - 3));
            assert!(!terminate(u32::MAX - 3));
            assert_eq!(image_path_of(u32::MAX - 3), "");
        }

        #[test]
        fn terminate_ends_a_child() {
            let mut child = std::process::Command::new("cmd")
                .args(["/c", "ping", "-n", "60", "127.0.0.1"])
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap();
            assert!(is_running(child.id()));
            assert!(terminate(child.id()));
            let status = child.wait().unwrap();
            assert_eq!(status.code(), Some(1));
            assert!(!is_running(child.id()));
        }
    }
}
