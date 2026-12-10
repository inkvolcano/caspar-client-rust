//! `RundownShellCommandWidget.cpp`: run a program on the client machine.
//!
//! The item itself is sans-IO like the rest: [`ShellCommandItem::execute_play`]
//! decides whether and what to run and returns [`ControlEffect::ShellRun`].
//! [`ShellProcess`] is the `QProcess` part, for the caller that carries the
//! effect out: it starts the program with stderr merged into stdout, and
//! turns its end into the log line and status bar text the original writes.

use super::{mark_used, trigger_execute, Context, ControlEffect, Effect, ItemBase};
use crate::effect::Scheduler;
use crate::PlayoutType;
use caspar_common::child_process::TrackedChild;
use std::io::PipeReader;
use std::io::Read;
use std::process::{ChildStdin, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The fields `ShellCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct ShellCommandItem {
    /// State every command or item shares.
    pub base: ItemBase,
    /// Command line.
    pub command_line: String,
    /// Working directory.
    pub working_directory: String,
    /// Block until the program ends (up to `timeout` seconds) before the
    /// rundown moves on.
    pub wait_for_finish: bool,
    /// Seconds.
    pub timeout: i32,
    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub trigger_on_next: bool,
}

/// A program to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellRun {
    /// The trimmed command line, as logged.
    pub command_line: String,
    /// The program, the command line's first word.
    pub program: String,
    /// The rest of the command line, split into arguments.
    pub arguments: Vec<String>,
    /// `None` leaves the client's own working directory.
    pub working_directory: Option<String>,
    /// `Some(seconds)` when the item waits for the program.
    pub wait_seconds: Option<i32>,
}

/// The log kind every shell line is written under.
pub const LOG_KIND: &str = "SHELL";

/// The text logged when the `AllowShellCommands` setting is off.
pub const REFUSED_LOG: &str = "Refused: shell commands are turned off for this client. \
Settings > General > Rundown > Allow Shell Command items to run.";

/// `QProcess::splitCommand`: split on whitespace, double quotes group, and
/// three consecutive double quotes stand for one literal quote. An empty
/// quoted argument disappears.
pub fn split_command(command: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut tmp = String::new();
    let mut quote_count = 0;
    let mut in_quote = false;
    for c in command.chars() {
        if c == '"' {
            quote_count += 1;
            if quote_count == 3 {
                quote_count = 0;
                tmp.push(c);
            }
            continue;
        }
        if quote_count != 0 {
            if quote_count == 1 {
                in_quote = !in_quote;
            }
            quote_count = 0;
        }
        if !in_quote && is_qt_space(c) {
            if !tmp.is_empty() {
                args.push(std::mem::take(&mut tmp));
            }
        } else {
            tmp.push(c);
        }
    }
    if !tmp.is_empty() {
        args.push(tmp);
    }
    args
}

/// `QChar::isSpace`: `\t`..`\r`, U+0085, and the Unicode separators
/// (Zs, Zl, Zp). That is exactly Unicode's White_Space, which is what
/// `char::is_whitespace` tests.
fn is_qt_space(c: char) -> bool {
    c.is_whitespace()
}

impl ShellCommandItem {
    /// `executeCommand`. A delayed play needs a non-blank command line.
    /// `allowed` is the `AllowShellCommands` setting (`== "true"`);
    /// `running` whether the program this item last started is still going.
    pub fn execute(
        &self,
        kind: PlayoutType,
        ctx: &Context,
        allowed: bool,
        running: bool,
    ) -> Vec<Effect> {
        trigger_execute(
            &self.base,
            self.trigger_on_next,
            kind,
            || !self.command_line.trim().is_empty(),
            || self.execute_play(ctx, allowed),
            || self.execute_stop(running),
        )
    }

    /// `executeStop`: cancel the timers, and kill the program if it is still
    /// running.
    pub fn execute_stop(&self, running: bool) -> Vec<Effect> {
        let mut effects = vec![Effect::Cancel(Scheduler::Main)];
        if running {
            effects.push(ControlEffect::ShellKill.into());
            effects.push(
                ControlEffect::Statusbar(format!("Shell: killed \"{}\"", self.command_line)).into(),
            );
        }
        effects
    }

    /// `executePlay`: refuse when shell commands are off, otherwise start the
    /// program. The gate is checked when the item fires, not when it is
    /// edited, so a rundown can move between machines and only the one that
    /// allows it runs anything.
    pub fn execute_play(&self, ctx: &Context, allowed: bool) -> Vec<Effect> {
        let command_line = self.command_line.trim();
        if command_line.is_empty() {
            return Vec::new();
        }
        if !allowed {
            return vec![
                ControlEffect::Statusbar(format!(
                    "Shell commands are turned off \u{2014} refused \"{command_line}\""
                ))
                .into(),
                ControlEffect::LogResponse {
                    kind: LOG_KIND.into(),
                    request: command_line.into(),
                    code: 0,
                    text: REFUSED_LOG.into(),
                }
                .into(),
            ];
        }
        let mut parts = split_command(command_line);
        if parts.is_empty() {
            return Vec::new();
        }
        let program = parts.remove(0);
        let working_directory = Some(self.working_directory.trim())
            .filter(|w| !w.is_empty())
            .map(str::to_string);
        let mut effects = vec![ControlEffect::ShellRun(ShellRun {
            command_line: command_line.into(),
            program,
            arguments: parts,
            working_directory,
            wait_seconds: self.wait_for_finish.then_some(self.timeout),
        })
        .into()];
        mark_used(ctx, &mut effects);
        effects
    }
}

// ------------------------------------------------------------ the process --

/// The log line and status bar text for a program that ended:
/// the `finished` handler.
pub fn finished_effects(
    command_line: &str,
    exit_code: i32,
    output: &str,
    crashed: bool,
) -> Vec<Effect> {
    let output = output.trim();
    let output = if crashed {
        if output.is_empty() {
            "The program was killed or crashed.".to_string()
        } else {
            format!("{output}\n(The program was killed or crashed.)")
        }
    } else {
        output.to_string()
    };
    vec![
        ControlEffect::LogResponse {
            kind: LOG_KIND.into(),
            request: command_line.into(),
            code: exit_code,
            text: output,
        }
        .into(),
        ControlEffect::Statusbar(format!("Shell: \"{command_line}\" exited {exit_code}")).into(),
    ]
}

/// The log line and status bar text for a program that could not start:
/// the `errorOccurred(FailedToStart)` handler. `error` is Qt's
/// `errorString()`, such as `execvp: No such file or directory`.
pub fn failed_to_start_effects(command_line: &str, error: &str) -> Vec<Effect> {
    let message = format!("Could not start: {error}");
    vec![
        ControlEffect::LogResponse {
            kind: LOG_KIND.into(),
            request: command_line.into(),
            code: -1,
            text: message.clone(),
        }
        .into(),
        ControlEffect::Statusbar(format!("Shell: {message}")).into(),
    ]
}

/// The status bar text after a waited-for program ran past its timeout.
pub fn timed_out_effect(command_line: &str, timeout: i32) -> Effect {
    ControlEffect::Statusbar(format!(
        "Shell: \"{command_line}\" timed out after {timeout}s and was killed"
    ))
    .into()
}

/// An OS error as Qt words it: the failing call, then `strerror`.
fn qt_error(call: &str, error: &std::io::Error) -> String {
    format!("{call}: {}", os_text(error))
}

/// The system's own text for an error, without Rust's ` (os error N)`.
fn os_text(error: &std::io::Error) -> String {
    let text = error.to_string();
    match text.rfind(" (os error ") {
        Some(at) => text[..at].to_string(),
        None => text,
    }
}

/// `ENOTDIR`, the same number on Linux, macOS and the BSDs.
#[cfg(unix)]
const ENOTDIR: i32 = 20;

/// `errorString()` for `FailedToStart`. Unix Qt names the call that failed in
/// the child (`execvp: ...`); Windows Qt words it `Process failed to start:`
/// and the `FormatMessage` text of `CreateProcess`'s error.
fn start_error(error: &std::io::Error) -> String {
    if cfg!(windows) {
        format!("Process failed to start: {}", os_text(error))
    } else {
        qt_error("execvp", error)
    }
}

/// `QString::fromLocal8Bit`: UTF-8 everywhere but Windows, where it is the
/// ANSI code page (`CP_ACP`).
fn from_local_8bit(bytes: &[u8]) -> String {
    #[cfg(windows)]
    {
        if let Some(text) = ansi_to_string(bytes) {
            return text;
        }
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// `MultiByteToWideChar(CP_ACP, ...)`; see docs/unsafe.md.
#[cfg(windows)]
#[allow(unsafe_code)]
fn ansi_to_string(bytes: &[u8]) -> Option<String> {
    use windows_sys::Win32::Globalization::{MultiByteToWideChar, CP_ACP};
    if bytes.is_empty() {
        return Some(String::new());
    }
    let len = i32::try_from(bytes.len()).ok()?;
    // SAFETY: `bytes` is valid for `len` bytes for the call; a null output
    // buffer with length 0 only asks for the size.
    let wide_len =
        unsafe { MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), len, std::ptr::null_mut(), 0) };
    if wide_len <= 0 {
        return None;
    }
    let mut wide = vec![0u16; usize::try_from(wide_len).ok()?];
    // SAFETY: as above; `wide` holds `wide_len` u16s, the length passed.
    let written =
        unsafe { MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), len, wide.as_mut_ptr(), wide_len) };
    if written <= 0 {
        return None;
    }
    wide.truncate(usize::try_from(written).ok()?);
    Some(String::from_utf16_lossy(&wide))
}

/// What the reader thread and the [`ShellProcess`] share. The reader
/// stores under the lock and reads the pipe only while holding it, so the
/// process can take everything at once when it sees the end.
struct Output {
    /// What the program wrote and nobody has taken yet.
    bytes: Vec<u8>,
    /// The process was reported finished or let go: the reader stores
    /// nothing more and drops its end of the pipe within [`READ_POLL`], as
    /// `deleteLater` closes the `QProcess`'s.
    closed: bool,
}

/// A started program: `QProcess` with `MergedChannels`.
pub struct ShellProcess {
    command_line: String,
    /// Killed and waited for when let go, or by the client's shutdown, as
    /// `~QProcess` does (with its "Destroyed while process" warning).
    child: TrackedChild,
    /// What the program wrote so far, filled by the reader thread. The
    /// thread is never joined, so a program that left the pipe to a child
    /// of its own (`cmd /c start ...`, `sh -c "x &"`) cannot hold up the
    /// window; once [`Output::closed`] is set it ends within [`READ_POLL`]
    /// and the child gets a broken pipe at its next write, as with the C++.
    output: Arc<Mutex<Output>>,
    /// A second handle on the read end, to take what is waiting in the
    /// pipe at the end (`_q_processDied`'s read) on the caller's thread.
    pipe: Option<PipeReader>,
    /// How the program ended, once seen.
    exited: Option<ExitStatus>,
    /// The write end of the program's stdin, held and never written, as
    /// `QProcess` opened ReadWrite does: a read waits instead of ending.
    stdin: Option<ChildStdin>,
}

/// How often the reader thread looks whether its process was let go while
/// the pipe is quiet.
const READ_POLL: Duration = Duration::from_millis(50);

/// What [`pipe_ready`] found.
#[derive(Debug, PartialEq, Eq)]
enum Ready {
    /// This many bytes can be read without blocking.
    Data(usize),
    /// Every writer has closed the pipe and it is empty.
    Eof,
    /// Nothing yet.
    Quiet,
}

/// Wait up to `timeout` for the pipe to have something, and say how much.
/// `poll`, then `FIONREAD`. See docs/unsafe.md.
#[cfg(unix)]
#[allow(unsafe_code)]
fn pipe_ready(pipe: &PipeReader, timeout: Duration) -> std::io::Result<Ready> {
    use std::os::fd::AsRawFd;
    let fd = pipe.as_raw_fd();
    let mut poll = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    let ms = libc::c_int::try_from(timeout.as_millis()).unwrap_or(libc::c_int::MAX);
    // SAFETY: one valid `pollfd` for the length 1 passed; `fd` is open for
    // as long as `pipe` is borrowed.
    let polled = unsafe { libc::poll(&mut poll, 1, ms) };
    if polled < 0 {
        let error = std::io::Error::last_os_error();
        return if error.kind() == std::io::ErrorKind::Interrupted {
            Ok(Ready::Quiet)
        } else {
            Err(error)
        };
    }
    if polled == 0 {
        return Ok(Ready::Quiet);
    }
    let mut waiting: libc::c_int = 0;
    // SAFETY: FIONREAD writes one c_int through the pointer, which points
    // at `waiting`; `fd` is open as above.
    if unsafe { libc::ioctl(fd, libc::FIONREAD, &mut waiting) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(match usize::try_from(waiting).unwrap_or(0) {
        0 => Ready::Eof,
        n => Ready::Data(n),
    })
}

/// `PeekNamedPipe` for the bytes waiting; anonymous pipes cannot be waited
/// on, so a quiet pipe sleeps `timeout`. See docs/unsafe.md.
#[cfg(windows)]
#[allow(unsafe_code)]
fn pipe_ready(pipe: &PipeReader, timeout: Duration) -> std::io::Result<Ready> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::ERROR_BROKEN_PIPE;
    use windows_sys::Win32::System::Pipes::PeekNamedPipe;
    let mut waiting: u32 = 0;
    // SAFETY: the handle is open for as long as `pipe` is borrowed; no
    // buffer is passed (null with size 0), and the one out-pointer used
    // points at `waiting`.
    let ok = unsafe {
        PeekNamedPipe(
            pipe.as_raw_handle(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            &mut waiting,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        let error = std::io::Error::last_os_error();
        return if error.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) {
            Ok(Ready::Eof)
        } else {
            Err(error)
        };
    }
    if waiting > 0 {
        return Ok(Ready::Data(waiting as usize));
    }
    if !timeout.is_zero() {
        std::thread::sleep(timeout.min(Duration::from_millis(10)));
    }
    Ok(Ready::Quiet)
}

/// Read what `pipe_ready` said is waiting (up to `n` bytes) into `into`.
/// Never blocks: the bytes are there and only this caller reads now.
fn read_waiting(pipe: &mut PipeReader, n: usize, into: &mut Vec<u8>) -> std::io::Result<usize> {
    let start = into.len();
    into.resize(start + n, 0);
    let got = loop {
        match pipe.read(&mut into[start..]) {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            other => break other,
        }
    };
    into.truncate(start + *got.as_ref().unwrap_or(&0));
    got
}

/// Qt's `KillProcessExitCode` on Windows: the code `kill()` terminates with.
#[cfg(windows)]
const KILL_EXIT_CODE: u32 = 0xf291;

/// `QProcess::exitCode()` and whether the exit was a crash: on Unix a
/// program ended by a signal reports the signal number; on Windows Qt's own
/// kill code and the NTSTATUS error range (0x80000000..0xD0000000) are
/// crashes (`QProcessPrivate::findExitCode`).
fn exit_of(status: ExitStatus) -> (i32, bool) {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return (signal, true);
        }
    }
    let code = status.code().unwrap_or(-1);
    (code, cfg!(windows) && windows_crash_code(code))
}

/// Whether Windows Qt reads an exit code as `CrashExit`: its own kill code,
/// or an NTSTATUS error such as 0xC0000005.
fn windows_crash_code(code: i32) -> bool {
    let raw = code as u32;
    raw == 0xf291 || (0x8000_0000..0xD000_0000).contains(&raw)
}

/// `TerminateProcess(handle, KillProcessExitCode)`, as Qt's `kill()` does
/// on Windows, so the end reads as killed. `false` if it could not be done
/// that way. See docs/unsafe.md.
#[cfg(windows)]
#[allow(unsafe_code)]
fn terminate_with_qt_code(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    // SAFETY: no pointers; a null handle is checked below. The id cannot
    // name another process: our own unwaited Child handle keeps this
    // process object, and so its id, alive.
    let handle = unsafe { OpenProcess(PROCESS_TERMINATE, 0, pid) };
    if handle.is_null() {
        return false;
    }
    // SAFETY: `handle` was just opened with PROCESS_TERMINATE.
    let done = unsafe { TerminateProcess(handle, KILL_EXIT_CODE) } != 0;
    // SAFETY: `handle` is ours and closed once.
    unsafe { CloseHandle(handle) };
    done
}

/// The reader thread: store what the pipe gives until end of file or
/// until the process is closed, then drop the read end. It reads only what
/// is waiting, holding the lock, so it never sits in a read the process
/// cannot end.
fn read_output(mut pipe: PipeReader, output: &Mutex<Output>) {
    loop {
        let ready = pipe_ready(&pipe, READ_POLL);
        let mut out = lock(output);
        if out.closed {
            return;
        }
        match ready {
            Ok(Ready::Quiet) => {}
            Ok(Ready::Data(n)) => {
                if read_waiting(&mut pipe, n, &mut out.bytes).is_err() {
                    return;
                }
            }
            Ok(Ready::Eof) | Err(_) => return,
        }
    }
}

impl ShellProcess {
    /// `process->start(program, arguments)`. On failure, the effects the
    /// original's `errorOccurred` handler produces.
    pub fn start(run: &ShellRun) -> Result<ShellProcess, Vec<Effect>> {
        let fail = |e: String| failed_to_start_effects(&run.command_line, &e);
        // Unix Qt's child chdir()s before execvp: a folder that cannot be
        // entered fails there, with the call named. Searching (x) is enough;
        // reading the listing is not needed. On Windows CreateProcess itself
        // refuses a bad folder, so `spawn` reports it.
        #[cfg(unix)]
        if let Some(dir) = &run.working_directory {
            match std::fs::metadata(dir) {
                Err(e) => return Err(fail(qt_error("chdir", &e))),
                Ok(m) if !m.is_dir() => {
                    let e = std::io::Error::from_raw_os_error(ENOTDIR);
                    return Err(fail(qt_error("chdir", &e)));
                }
                Ok(_) => {}
            }
        }
        let (read, write) = std::io::pipe().map_err(|e| fail(qt_error("pipe", &e)))?;
        let write_err = write.try_clone().map_err(|e| fail(qt_error("pipe", &e)))?;
        let mut command = Command::new(&run.program);
        command
            .args(&run.arguments)
            // QProcess opens ReadWrite: stdin is a pipe the client holds
            // and never writes, so a program that reads it waits.
            .stdin(Stdio::piped())
            .stdout(write)
            .stderr(write_err);
        if let Some(dir) = &run.working_directory {
            command.current_dir(dir);
        }
        let mut child =
            TrackedChild::spawn(&mut command, true).map_err(|e| fail(start_error(&e)))?;
        // Drop our copies of the write end (moved into `command`), so the
        // reader sees end of file when the program exits.
        drop(command);
        let stdin = child.take_stdin();
        let pipe = read.try_clone().map_err(|e| fail(qt_error("pipe", &e)))?;
        let output = Arc::new(Mutex::new(Output {
            bytes: Vec::new(),
            closed: false,
        }));
        let filled = output.clone();
        std::thread::Builder::new()
            .name("shell-output".into())
            .spawn(move || read_output(read, &filled))
            .map_err(|e| fail(qt_error("thread", &e)))?;
        Ok(ShellProcess {
            command_line: run.command_line.clone(),
            child,
            output,
            pipe: Some(pipe),
            exited: None,
            stdin,
        })
    }

    /// `_q_processDied`: take what is waiting in the pipe now, and with it
    /// all the reader stored, as the output; then close, so what a program
    /// it started writes later is not kept.
    fn finish(&mut self, status: ExitStatus) -> Vec<Effect> {
        let output = {
            let mut out = lock(&self.output);
            // Holding the lock, the reader is not mid-read: the pipe holds
            // exactly what has not been stored.
            if let Some(mut pipe) = self.pipe.take() {
                while let Ok(Ready::Data(n)) = pipe_ready(&pipe, Duration::ZERO) {
                    if read_waiting(&mut pipe, n, &mut out.bytes).is_err() {
                        break;
                    }
                }
            }
            out.closed = true;
            std::mem::take(&mut out.bytes)
        };
        self.stdin = None;
        let (code, crashed) = exit_of(status);
        let output = from_local_8bit(&output);
        finished_effects(&self.command_line, code, &output, crashed)
    }

    /// Whether the program has ended (`state() == NotRunning`). Never
    /// blocks.
    pub fn has_ended(&mut self) -> bool {
        if self.exited.is_none() {
            if let Ok(Some(status)) = self.child.try_wait() {
                self.exited = Some(status);
            }
        }
        self.exited.is_some()
    }

    /// The `finished` handler's effects once the program has ended, with
    /// what it wrote up to then, read from the pipe at once: a program it
    /// started that keeps the pipe neither holds up the report nor adds to
    /// it. Never blocks.
    pub fn try_finish(&mut self) -> Option<Vec<Effect>> {
        if !self.has_ended() {
            return None;
        }
        let status = self.exited?;
        Some(self.finish(status))
    }

    /// `kill()`, as Stop does: on Windows with Qt's exit code, so the end
    /// is reported as killed.
    pub fn kill(&mut self) {
        #[cfg(windows)]
        if terminate_with_qt_code(self.child.id()) {
            return;
        }
        let _ = self.child.kill();
    }

    /// Wait up to `timeout` for the program to end (`waitForFinished`).
    /// `None` if it did not end in time.
    pub fn wait_for(&mut self, timeout: Duration) -> Option<Vec<Effect>> {
        let end = Instant::now().checked_add(timeout);
        loop {
            if let Some(done) = self.try_finish() {
                return Some(done);
            }
            if end.is_some_and(|end| Instant::now() >= end) {
                return None;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The "wait for finish" path of `executePlay`: wait `seconds`; past
    /// that, kill, give it two more seconds, and report the timeout after
    /// the program's own end (Qt emits `finished` inside the second wait).
    pub fn wait_or_kill(&mut self, seconds: i32) -> Vec<Effect> {
        // A negative timeout is QDeadlineTimer::Forever: wait as long as it takes.
        let timeout = match u64::try_from(seconds) {
            Ok(s) => Duration::from_secs(s),
            Err(_) => Duration::MAX,
        };
        if let Some(done) = self.wait_for(timeout) {
            return done;
        }
        self.kill();
        let mut effects = self.wait_for(Duration::from_secs(2)).unwrap_or_default();
        effects.push(timed_out_effect(&self.command_line, seconds));
        effects
    }

    /// Bytes stored and not yet taken: for tests that a let-go process
    /// stores nothing more.
    #[doc(hidden)]
    pub fn stored_output_len(&self) -> usize {
        lock(&self.output).bytes.len()
    }
}

impl Drop for ShellProcess {
    /// The `QProcess` is deleted: its pipe is closed and nothing more of
    /// the output is kept.
    fn drop(&mut self) {
        let mut out = lock(&self.output);
        out.closed = true;
        out.bytes = Vec::new();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Carry out a [`ShellRun`] the way the original does when it waits: start,
/// and if the item waits, block until the end or the timeout. Returns the
/// process when it is left running in the background.
pub fn run(run: &ShellRun) -> (Vec<Effect>, Option<ShellProcess>) {
    match ShellProcess::start(run) {
        // `waitForFinished` on a program that never started returns false at
        // once, so the original goes on to report a timeout as well.
        Err(mut effects) => {
            if let Some(seconds) = run.wait_seconds {
                effects.push(timed_out_effect(&run.command_line, seconds));
            }
            (effects, None)
        }

        Ok(mut process) => match run.wait_seconds {
            Some(seconds) => (process.wait_or_kill(seconds), None),
            None => (Vec::new(), Some(process)),
        },
    }
}

#[cfg(test)]
mod local_8bit_tests {
    use super::*;

    #[test]
    fn output_is_local_8bit() {
        assert_eq!(from_local_8bit(b""), "");
        assert_eq!(from_local_8bit(b"exit 0\r\n"), "exit 0\r\n");
        #[cfg(not(windows))]
        assert_eq!(from_local_8bit("caf\u{e9}".as_bytes()), "caf\u{e9}");
    }

    /// GitHub's Windows runners use code page 1252, as most venues do.
    #[cfg(windows)]
    #[test]
    fn windows_output_is_the_ansi_code_page() {
        assert_eq!(from_local_8bit(b"caf\xe9 \xa3"), "caf\u{e9} \u{a3}");
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_can_be_entered_but_not_listed_is_a_working_directory() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("caspar-shell-711-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o711)).unwrap();
        let run = ShellRun {
            command_line: "true".into(),
            program: "true".into(),
            arguments: Vec::new(),
            working_directory: Some(dir.to_string_lossy().into_owned()),
            wait_seconds: None,
        };
        let started = ShellProcess::start(&run);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        let _ = std::fs::remove_dir(&dir);
        assert!(started.is_ok());

        let file = std::env::temp_dir().join(format!("caspar-shell-file-{}", std::process::id()));
        std::fs::write(&file, b"").unwrap();
        let run = ShellRun {
            working_directory: Some(file.to_string_lossy().into_owned()),
            ..run
        };
        let Err(effects) = ShellProcess::start(&run) else {
            panic!("a file is not a working directory");
        };
        let _ = std::fs::remove_file(&file);
        assert!(format!("{effects:?}").contains("chdir: Not a directory"));
    }

    #[cfg(unix)]
    fn sh(script: &str, wait_seconds: Option<i32>) -> ShellRun {
        ShellRun {
            command_line: format!("sh -c {script}"),
            program: "sh".into(),
            arguments: vec!["-c".into(), script.into()],
            working_directory: None,
            wait_seconds,
        }
    }

    #[cfg(unix)]
    fn texts(effects: &[Effect]) -> String {
        format!("{effects:?}")
    }

    /// A program the item started keeps the output pipe: the end is still
    /// reported as soon as the item's own program exits, with what it wrote.
    #[cfg(unix)]
    // difference: ui/shell-command-s-output-what-wrote
    #[test]
    fn a_program_left_holding_the_pipe_does_not_hold_the_end() {
        let started = Instant::now();
        let (effects, _) = run(&sh("echo before; sleep 3 &", Some(10)));
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
        assert!(texts(&effects).contains("before"), "{effects:?}");

        let (_, process) = run(&sh("echo bg; sleep 3 &", None));
        let mut process = process.unwrap();
        let end = Instant::now() + Duration::from_secs(2);
        let effects = loop {
            let polled = Instant::now();
            let done = process.try_finish();
            assert!(polled.elapsed() < Duration::from_millis(500));
            if let Some(effects) = done {
                break effects;
            }
            assert!(Instant::now() < end, "never reported");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(texts(&effects).contains("bg"), "{effects:?}");
    }

    /// A waited item whose program cannot start also reports the timeout,
    /// last, as the original's `waitForFinished` fails at once.
    #[test]
    fn a_waited_program_that_cannot_start_also_times_out() {
        let run_ = ShellRun {
            command_line: "no-such-program-here".into(),
            program: "no-such-program-here".into(),
            arguments: Vec::new(),
            working_directory: None,
            wait_seconds: Some(5),
        };
        let (effects, process) = run(&run_);
        assert!(process.is_none());
        let text = format!("{effects:?}");
        assert!(text.contains("Could not start"), "{text}");
        assert_eq!(
            effects.last(),
            Some(&timed_out_effect("no-such-program-here", 5)),
            "{text}"
        );
        let (effects, _) = run(&ShellRun {
            wait_seconds: None,
            ..run_
        });
        assert!(!format!("{effects:?}").contains("timed out"));
    }
}

#[cfg(test)]
mod process_tests {
    use super::*;

    #[cfg(unix)]
    fn sh(script: &str, wait_seconds: Option<i32>) -> ShellRun {
        ShellRun {
            command_line: format!("sh -c {script}"),
            program: "sh".into(),
            arguments: vec!["-c".into(), script.into()],
            working_directory: None,
            wait_seconds,
        }
    }

    #[cfg(unix)]
    fn finished(process: &mut ShellProcess) -> Vec<Effect> {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(effects) = process.try_finish() {
                return effects;
            }
            assert!(Instant::now() < end, "never reported");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// A program it started that keeps writing to the pipe: once the end is
    /// reported nothing more is stored, and the reader lets the pipe go, so
    /// that writer gets a broken pipe as with the C++'s deleted QProcess.
    #[cfg(unix)]
    #[test]
    fn output_after_the_end_is_not_kept() {
        let script = "echo first; (while echo more; do sleep 0.02; done) >&1 &";
        let (_, process) = run(&sh(script, None));
        let mut process = process.unwrap();
        let effects = finished(&mut process);
        assert!(format!("{effects:?}").contains("first"), "{effects:?}");
        let shared = process.output.clone();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(process.stored_output_len(), 0);
        // The reader has gone and dropped the read end.
        let end = Instant::now() + Duration::from_secs(3);
        while Arc::strong_count(&shared) > 2 {
            assert!(Instant::now() < end, "the reader kept the pipe");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The same for a process let go before its end (Stop, undo, Delete,
    /// tab close).
    #[cfg(unix)]
    #[test]
    fn output_after_the_process_is_let_go_is_not_kept() {
        let script = "(while echo more; do sleep 0.02; done) & sleep 30";
        let (_, process) = run(&sh(script, None));
        let process = process.unwrap();
        let shared = process.output.clone();
        std::thread::sleep(Duration::from_millis(100));
        drop(process);
        std::thread::sleep(Duration::from_millis(200));
        assert!(lock(&shared).bytes.is_empty());
        let end = Instant::now() + Duration::from_secs(3);
        while Arc::strong_count(&shared) > 1 {
            assert!(Instant::now() < end, "the reader kept the pipe");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// A program it started that writes on and on: the end is reported as
    /// soon as the program itself ends, and nothing the child writes after
    /// that is kept.
    #[cfg(unix)]
    #[test]
    fn a_chatty_child_does_not_hold_the_report() {
        let started = Instant::now();
        let (_, process) = run(&sh("yes & echo own", None));
        let mut process = process.unwrap();
        let effects = finished(&mut process);
        let elapsed = started.elapsed();
        assert!(elapsed < Duration::from_secs(1), "{elapsed:?}");
        let text = format!("{effects:?}");
        assert!(text.contains("exited 0"));
        let shared = process.output.clone();
        std::thread::sleep(Duration::from_millis(200));
        assert!(lock(&shared).bytes.is_empty());
    }

    /// A program it started that keeps the pipe and never writes: the
    /// reader thread still lets the pipe go soon after the end.
    #[cfg(unix)]
    #[test]
    fn a_silent_child_does_not_keep_the_reader() {
        let (_, process) = run(&sh("(sleep 5) & echo own", None));
        let mut process = process.unwrap();
        let shared = process.output.clone();
        let effects = finished(&mut process);
        assert!(format!("{effects:?}").contains("own"), "{effects:?}");
        let end = Instant::now() + Duration::from_secs(2);
        while Arc::strong_count(&shared) > 2 {
            assert!(Instant::now() < end, "the reader kept the pipe");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(process.pipe.is_none());
    }

    /// Output written just before the end is all kept, even when the
    /// reader thread has not run since: the end reads the pipe itself.
    #[cfg(unix)]
    #[test]
    fn the_end_reads_what_waits_in_the_pipe() {
        let (_, process) = run(&sh("sleep 0.2; echo last-line", None));
        let mut process = process.unwrap();
        // Hold the reader off, as a busy machine would.
        let shared = process.output.clone();
        let held = lock(&shared);
        let end = Instant::now() + Duration::from_secs(5);
        while process.child.try_wait().ok().flatten().is_none() {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(5));
        }
        // try_finish locks the same mutex: let the reader be blocked on it
        // instead, by handing the guard over at the last moment.
        drop(held);
        let effects = finished(&mut process);
        assert!(format!("{effects:?}").contains("last-line"), "{effects:?}");
    }

    /// stdin is a pipe the client holds and never writes: a read waits, as
    /// with `QProcess` opened ReadWrite, so a waited item times out.
    #[cfg(unix)]
    #[test]
    fn a_read_from_stdin_waits() {
        let (effects, _) = run(&sh("read line; echo R${line}ETURNED", Some(1)));
        let text = format!("{effects:?}");
        assert!(text.contains("timed out after 1s and was killed"), "{text}");
        assert!(!text.contains("RETURNED"), "{text}");
    }

    /// `QProcessPrivate::findExitCode` on Windows.
    #[test]
    fn windows_crash_codes_are_qts() {
        assert!(windows_crash_code(0xf291));
        assert!(windows_crash_code(0xC000_0005_u32 as i32));
        assert!(windows_crash_code(0x8000_0000_u32 as i32));
        assert!(!windows_crash_code(0xD000_0000_u32 as i32));
        assert!(!windows_crash_code(0));
        assert!(!windows_crash_code(1));
        assert!(!windows_crash_code(-1));
    }

    /// Stop reports the program as killed: a signal on Unix, Qt's kill
    /// code 0xf291 (62097) on Windows.
    #[test]
    fn a_stopped_program_reports_killed() {
        let run_ = if cfg!(windows) {
            ShellRun {
                command_line: "ping -n 30 127.0.0.1".into(),
                program: "ping".into(),
                arguments: vec!["-n".into(), "30".into(), "127.0.0.1".into()],
                working_directory: None,
                wait_seconds: None,
            }
        } else {
            ShellRun {
                command_line: "sleep 30".into(),
                program: "sleep".into(),
                arguments: vec!["30".into()],
                working_directory: None,
                wait_seconds: None,
            }
        };
        let (_, process) = run(&run_);
        let mut process = process.unwrap();
        process.kill();
        let effects = process.wait_for(Duration::from_secs(5)).expect("ended");
        let text = format!("{effects:?}");
        assert!(text.contains("killed or crashed"), "{text}");
        if cfg!(windows) {
            assert!(text.contains("exited 62097"), "{text}");
        }
    }
}
