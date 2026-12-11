//! The process-wide logger: `qInstallMessageHandler(messageHandler)`.

use std::cell::Cell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

use chrono::{Local, NaiveDateTime};

use crate::file::{log_folder, DailyLog};
use crate::line::{current_thread_id, format_line, Level};

/// Writes lines to stderr and the daily file. One lock for the file, as in
/// the original, so two threads' lines never interleave.
#[derive(Debug)]
pub struct Logger {
    log: Mutex<DailyLog>,
    stderr: bool,
}

thread_local! {
    /// Set while this thread is inside the logger: a panic there (or a log
    /// call from inside a log call) writes to stderr only instead of waiting
    /// on the lock this thread already holds.
    static WRITING: Cell<bool> = const { Cell::new(false) };
}

impl Logger {
    /// Creates a `Logger` from the given parts.
    pub fn new(folder: PathBuf, stderr: bool) -> Self {
        Logger {
            log: Mutex::new(DailyLog::new(folder)),
            stderr,
        }
    }

    fn lock(&self) -> MutexGuard<'_, DailyLog> {
        self.log
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Writes one message as it would be written at `now` on `thread`.
    pub fn write_at(&self, now: NaiveDateTime, thread: u64, level: Level, message: &str) {
        let line = format_line(&now, thread, level, message);
        if self.stderr {
            let mut err = std::io::stderr().lock();
            let _ = err.write_all(line.as_bytes());
            let _ = err.write_all(b"\n");
        }
        if WRITING.with(|w| w.replace(true)) {
            return;
        }
        self.lock().write(now.date(), &line);
        WRITING.with(|w| w.set(false));
    }

    /// Writes one message now, from this thread.
    pub fn write(&self, level: Level, message: &str) {
        self.write_at(
            Local::now().naive_local(),
            current_thread_id(),
            level,
            message,
        );
    }

    /// See [`DailyLog::set_keep_days`].
    pub fn set_keep_days(&self, setting: i32) -> Vec<String> {
        let today = Local::now().date_naive();
        self.lock().set_keep_days(setting, today)
    }

    /// The file being written, if one is open.
    pub fn path(&self) -> Option<PathBuf> {
        self.lock().path()
    }

    /// Whether a record is written. The client's own crates (and `qtcompat`)
    /// are written from `debug!` up, as every `qDebug` was; the libraries
    /// under them (HTTP, TLS, the GPU and windowing stacks) from `warn!` up,
    /// as Qt's own warnings were the only lines Qt put in the log.
    pub fn wants(target: &str, level: log::Level) -> bool {
        if Level::from_log(level).is_none() {
            return false;
        }
        let ours = target.starts_with("caspar") || target.starts_with("qtcompat");
        ours || level <= log::Level::Warn
    }
}

impl Logger {
    /// The level a message is written at. eframe logs why a window could not
    /// open as an error, but caspar-renderer then opens it with wgpu (and
    /// logs an error of its own if that fails too, as `main` does for any
    /// other end of the window): written as a warning so a fallback that
    /// worked leaves no error in the log. The same for a see-through window
    /// (the splash, the drawn frame) on an X server without a compositor:
    /// eframe opens it opaque, as Qt draws `WA_TranslucentBackground` there.
    pub fn level_of(target: &str, level: log::Level, message: &str) -> log::Level {
        if level == log::Level::Error
            && target.starts_with("eframe")
            && (message.starts_with("Exiting because of error")
                || message.starts_with("Cannot create transparent window"))
        {
            log::Level::Warn
        } else {
            level
        }
    }
}

impl log::Log for Logger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        Logger::wants(metadata.target(), metadata.level())
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let message = record.args().to_string();
        if let Some(level) =
            Level::from_log(Logger::level_of(record.target(), record.level(), &message))
        {
            self.write(level, &message);
        }
    }

    fn flush(&self) {}
}

static LOGGER: OnceLock<Logger> = OnceLock::new();

/// Installs the client's logger, writing under `home`'s
/// `.CasparCG/Client/Logs`, and returns it. Called first thing in `main`, as
/// `qInstallMessageHandler` is. A second call returns the logger already
/// installed.
pub fn init(home: &Path) -> &'static Logger {
    let mut fresh = false;
    let logger = LOGGER.get_or_init(|| {
        fresh = true;
        Logger::new(log_folder(home), true)
    });
    if fresh && log::set_logger(logger).is_ok() {
        log::set_max_level(log::LevelFilter::Debug);
    }
    logger
}

/// The installed logger, if [`init`] has run.
pub fn installed() -> Option<&'static Logger> {
    LOGGER.get()
}

/// Writes a line through the installed logger, or to stderr alone before
/// [`init`].
pub fn write(level: Level, message: &str) {
    match LOGGER.get() {
        Some(logger) => logger.write(level, message),
        None => eprintln!(
            "{}",
            format_line(
                &Local::now().naive_local(),
                current_thread_id(),
                level,
                message
            )
        ),
    }
}

/// Settings > Client logs kept, read once the database is open (`LogDays`;
/// 0 or less is the default 30). Prunes today's old logs at once.
pub fn set_keep_days(setting: i32) -> Vec<String> {
    LOGGER
        .get()
        .map(|logger| logger.set_keep_days(setting))
        .unwrap_or_default()
}

/// `qFatal`: writes an `[F]` line and stops the process (`abort()`), so
/// Windows records the crash and writes a dump if it is set to.
pub fn fatal(message: &str) -> ! {
    write(Level::Fatal, message);
    std::process::abort()
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: log/levels-come-from-log-facade
    // difference: log/library-chatter-held-back
    #[test]
    fn which_records_are_written() {
        assert!(Logger::wants("caspar_amcp::connection", log::Level::Debug));
        assert!(Logger::wants("qtcompat", log::Level::Debug));
        assert!(!Logger::wants("caspar_amcp", log::Level::Trace));
        assert!(!Logger::wants("wgpu_core::device", log::Level::Info));
        let gl_failed = "Exiting because of error: OpenGL error: egui_glow requires opengl 2.0+. ";
        assert_eq!(
            Logger::level_of("eframe::native::run", log::Level::Error, gl_failed),
            log::Level::Warn
        );
        let opaque = "Cannot create transparent window: the GL config does not support it";
        assert_eq!(
            Logger::level_of(
                "eframe::native::glow_integration",
                log::Level::Error,
                opaque
            ),
            log::Level::Warn
        );
        assert_eq!(
            Logger::level_of("eframe::native::run", log::Level::Error, "Other"),
            log::Level::Error
        );
        assert_eq!(
            Logger::level_of("caspar_ui", log::Level::Error, gl_failed),
            log::Level::Error
        );
        assert!(Logger::wants("wgpu_core::device", log::Level::Warn));
        assert!(Logger::wants("reqwest", log::Level::Error));
        assert!(!Logger::wants("tracing::span", log::Level::Trace));
    }

    // difference: log/levels-come-from-log-facade
    #[test]
    fn log_and_tracing_reach_the_file() {
        let home = tempfile::tempdir().unwrap();
        let logger = init(home.path());
        log::error!(target: "caspar_test", "from log");
        tracing::warn!(target: "caspar_test", "from tracing {}", 7);
        log::debug!(target: "hyper", "not written");
        let text = std::fs::read_to_string(logger.path().unwrap()).unwrap();
        let entries = caspar_common::log_lines::parse(&text);
        let got: Vec<(char, &str)> = entries.iter().map(|e| (e.level, e.text.as_str())).collect();
        assert_eq!(got, vec![('C', "from log"), ('W', "from tracing 7")]);
    }
}
