//! One log line, as `messageHandler` builds it.

use chrono::NaiveDateTime;

/// `QtMsgType`, in the letters the log uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// `qDebug`, `[D]`.
    Debug,
    /// `qInfo`, `[I]`.
    Info,
    /// `qWarning`, `[W]`.
    Warning,
    /// `qCritical`, `[C]`.
    Critical,
    /// `qFatal`, `[F]`: the client stops after writing it.
    Fatal,
}

impl Level {
    /// The letter.
    pub fn letter(self) -> char {
        match self {
            Level::Debug => 'D',
            Level::Info => 'I',
            Level::Warning => 'W',
            Level::Critical => 'C',
            Level::Fatal => 'F',
        }
    }

    /// The level a `log` record is written at: `error!` is `qCritical`.
    /// `trace!` has no Qt counterpart and is not written.
    pub fn from_log(level: log::Level) -> Option<Level> {
        match level {
            log::Level::Error => Some(Level::Critical),
            log::Level::Warn => Some(Level::Warning),
            log::Level::Info => Some(Level::Info),
            log::Level::Debug => Some(Level::Debug),
            log::Level::Trace => None,
        }
    }
}

/// `QDateTime::toString("yyyy-MM-dd hh:mm:ss.zzz")`.
pub fn timestamp(time: &NaiveDateTime) -> String {
    time.format("%Y-%m-%d %H:%M:%S%.3f").to_string()
}

/// `[<timestamp>] [<thread id in hex>] [<level>] <message>`. The message is
/// written as it is: a message with line breaks spans lines, and the reader
/// keeps the extra lines with their entry.
pub fn format_line(time: &NaiveDateTime, thread: u64, level: Level, message: &str) -> String {
    format!(
        "[{}] [{:x}] [{}] {}",
        timestamp(time),
        thread,
        level.letter(),
        message
    )
}

/// `QThread::currentThreadId()`: `pthread_self()` on Unix, the thread id
/// Windows shows in its tools (and in a crash dump) on Windows.
#[allow(unsafe_code)] // pthread_self / GetCurrentThreadId: see docs/unsafe.md
pub fn current_thread_id() -> u64 {
    #[cfg(unix)]
    {
        // SAFETY: pthread_self takes nothing, cannot fail and only returns
        // the calling thread's handle (libc marks every C function unsafe).
        (unsafe { libc::pthread_self() }) as u64
    }
    #[cfg(windows)]
    {
        // SAFETY: GetCurrentThreadId takes nothing and cannot fail.
        (unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }) as u64
    }
    #[cfg(not(any(unix, windows)))]
    {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    // difference: log/thread-id-pthread-self-unix-windows
    #[test]
    fn thread_ids_are_per_thread_and_stable() {
        let here = current_thread_id();
        assert_eq!(here, current_thread_id());
        let there = std::thread::spawn(current_thread_id).join().unwrap();
        #[cfg(any(unix, windows))]
        assert_ne!(here, there);
        let _ = there;
    }

    // difference: log/line-format-yyyy-mm-dd-hh
    #[test]
    fn line_shape() {
        let t = NaiveDate::from_ymd_opt(2026, 11, 15)
            .unwrap()
            .and_hms_milli_opt(9, 38, 20, 246)
            .unwrap();
        assert_eq!(
            format_line(&t, 0x8990, Level::Warning, "QObject::connect"),
            "[2026-11-15 09:38:20.246] [8990] [W] QObject::connect"
        );
        let t = NaiveDate::from_ymd_opt(2026, 1, 2)
            .unwrap()
            .and_hms_milli_opt(3, 4, 5, 6)
            .unwrap();
        assert_eq!(
            format_line(&t, 0xab, Level::Fatal, ""),
            "[2026-01-02 03:04:05.006] [ab] [F] "
        );
    }

    #[test]
    fn read_back_by_log_lines() {
        let t = NaiveDate::from_ymd_opt(2026, 12, 10)
            .unwrap()
            .and_hms_milli_opt(23, 59, 59, 999)
            .unwrap();
        let text = format!(
            "{}\n{}\n",
            format_line(&t, current_thread_id(), Level::Critical, "two\nlines"),
            format_line(&t, 1, Level::Info, "next")
        );
        let entries = caspar_common::log_lines::parse(&text);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].level, 'C');
        assert_eq!(entries[0].text, "two\nlines");
        assert_eq!(entries[0].time, "2026-12-10 23:59:59.999");
        assert_eq!(entries[1].level, 'I');
    }
}
