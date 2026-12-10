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
use std::io::Read;
use std::process::{Command, ExitStatus, Stdio};
use std::thread::JoinHandle;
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

/// A started program: `QProcess` with `MergedChannels`.
pub struct ShellProcess {
    command_line: String,
    /// Killed and waited for when let go, or by the client's shutdown, as
    /// `~QProcess` does (with its "Destroyed while process" warning).
    child: TrackedChild,
    reader: Option<JoinHandle<Vec<u8>>>,
}

/// `QProcess::exitCode()` and whether the exit was a crash: on Unix a
/// program ended by a signal reports the signal number.
fn exit_of(status: ExitStatus) -> (i32, bool) {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return (signal, true);
        }
    }
    (status.code().unwrap_or(-1), false)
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
        let (mut read, write) = std::io::pipe().map_err(|e| fail(qt_error("pipe", &e)))?;
        let write_err = write.try_clone().map_err(|e| fail(qt_error("pipe", &e)))?;
        let mut command = Command::new(&run.program);
        command
            .args(&run.arguments)
            .stdin(Stdio::null())
            .stdout(write)
            .stderr(write_err);
        if let Some(dir) = &run.working_directory {
            command.current_dir(dir);
        }
        let child = TrackedChild::spawn(&mut command, true).map_err(|e| fail(start_error(&e)))?;
        // Drop our copies of the write end (moved into `command`), so the
        // reader sees end of file when the program exits.
        drop(command);
        let reader = std::thread::spawn(move || {
            let mut out = Vec::new();
            let _ = read.read_to_end(&mut out);
            out
        });
        Ok(ShellProcess {
            command_line: run.command_line.clone(),
            child,
            reader: Some(reader),
        })
    }

    fn finish(&mut self, status: ExitStatus) -> Vec<Effect> {
        let output = self
            .reader
            .take()
            .and_then(|r| r.join().ok())
            .unwrap_or_default();
        let (code, crashed) = exit_of(status);
        let output = from_local_8bit(&output);
        finished_effects(&self.command_line, code, &output, crashed)
    }

    /// The `finished` handler's effects if the program has ended.
    pub fn try_finish(&mut self) -> Option<Vec<Effect>> {
        match self.child.try_wait() {
            Ok(Some(status)) => Some(self.finish(status)),
            _ => None,
        }
    }

    /// `kill()`, as Stop does.
    pub fn kill(&mut self) {
        let _ = self.child.kill();
    }

    /// Wait up to `timeout` for the program to end. `None` if it did not.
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
}

/// Carry out a [`ShellRun`] the way the original does when it waits: start,
/// and if the item waits, block until the end or the timeout. Returns the
/// process when it is left running in the background.
pub fn run(run: &ShellRun) -> (Vec<Effect>, Option<ShellProcess>) {
    match ShellProcess::start(run) {
        Err(effects) => (effects, None),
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
}
