//! `src/Widgets/AsRunLogWriter`: one CSV file a day, a line for every command
//! that put something on air or took it off, on every server, at the moment it
//! was sent. Which commands count and how a line reads is in `rules::as_run`.
//!
//! The original hears every server's `messageWritten` signal. Here the
//! connection layer (caspar-amcp / caspar-core) calls
//! [`AsRunWriter::command_sent`] with the server's name and the line it wrote.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{NaiveDate, NaiveDateTime};

use crate::host::{ConfigStore, Devices};
use caspar_common::as_run_log as as_run;
use qtcompat::string::trimmed;
use qtcompat::to_int_or_zero as to_int;

/// Settings > As-run folder (build 314): a NAS or a traffic system's drop
/// folder, when it is an absolute path; otherwise `~/.CasparCG/Client/AsRun`.
pub fn folder(config: &dyn ConfigStore) -> PathBuf {
    let configured = config.get("AsRunFolder");
    let configured = trimmed(&configured);
    if !configured.is_empty() && Path::new(configured).is_absolute() {
        return PathBuf::from(configured);
    }
    home().join(".CasparCG/Client/AsRun")
}

/// `QDir::homePath()`: `/` when `$HOME` is empty or unset, as the C++ client
/// and the rest of this one use (`caspar_settings::paths::home_path`).
pub(crate) fn home() -> PathBuf {
    PathBuf::from(caspar_settings::paths::home_path())
}

/// Settings > As-run days kept (build 314), 30 unless set.
pub fn keep_days(config: &dyn ConfigStore) -> i64 {
    let days = to_int(&config.get("AsRunDays"));
    if days > 0 {
        days as i64
    } else {
        as_run::KEEP_DAYS
    }
}

/// The server's name as the log writes it: its name in Settings, or
/// `address:port` for a connection that is not one of them.
pub fn server_name_of(devices: &dyn Devices, address: &str, port: u16) -> String {
    devices
        .models()
        .into_iter()
        .find(|d| d.address == address && d.port == i32::from(port))
        .map(|d| d.name)
        .unwrap_or_else(|| format!("{address}:{port}"))
}

#[derive(Debug, Default)]
/// Writes the as-run log: one line per playout action, in a file per day (`AsRunWriter`).
pub struct AsRunWriter {
    file: Option<File>,
    file_name: PathBuf,
    file_date: Option<NaiveDate>,
    /// [`AsRunThread`] only: after a file that would not open, the next
    /// tries wait this long (lines meanwhile are not written, as they would
    /// not have been), so a NAS gone offline costs one network timeout, not
    /// one per queued line. `None` (the original) tries on every line.
    retry_after: Option<std::time::Duration>,
    failed_at: Option<std::time::Instant>,
}

impl AsRunWriter {
    /// A writer with no file open yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// A line was written to `server`. Most of what is sent - listings,
    /// thumbnails, mixer moves - is not as-run and costs nothing more.
    pub fn command_sent(
        &mut self,
        config: &dyn ConfigStore,
        server: &str,
        message: &str,
        now: NaiveDateTime,
    ) {
        let Some(entry) = as_run::from_command(message) else {
            return;
        };
        let line = as_run::csv_line(now, server, &entry, message);
        self.write(&folder(config), keep_days(config), &line, now.date());
    }

    /// The file being written, once one is open.
    pub fn file_name(&self) -> &Path {
        &self.file_name
    }

    fn write(&mut self, dir: &Path, keep: i64, line: &str, today: NaiveDate) {
        if self.file.is_none() || self.file_date != Some(today) {
            if let (Some(wait), Some(at)) = (self.retry_after, self.failed_at) {
                if at.elapsed() < wait {
                    return;
                }
            }
            self.file = None;
            let _ = fs::create_dir_all(dir);
            self.file_name = dir.join(as_run::file_name(today));
            let file = match OpenOptions::new()
                .append(true)
                .create(true)
                .open(&self.file_name)
            {
                Ok(f) => f,
                Err(_) => {
                    log::warn!("As-run log: could not open {}", self.file_name.display());
                    self.failed_at = Some(std::time::Instant::now());
                    return;
                }
            };
            self.file_date = Some(today);
            self.failed_at = None;
            let mut file = file;
            // A new file starts with a byte-order mark, so a spreadsheet opens
            // names with accents correctly, and a header row.
            if file.metadata().map(|m| m.len() == 0).unwrap_or(false) {
                let _ = file.write_all(b"\xEF\xBB\xBF");
                let _ = file.write_all(format!("{}\r\n", as_run::header()).as_bytes());
            }
            self.file = Some(file);

            let names: Vec<String> = fs::read_dir(dir)
                .map(|rd| {
                    rd.filter_map(Result::ok)
                        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
                        .filter_map(|e| e.file_name().into_string().ok())
                        .filter(|n| matches_glob(n))
                        .collect()
                })
                .unwrap_or_default();
            for name in as_run::expired(&names, today, keep) {
                let _ = fs::remove_file(dir.join(name));
            }
        }
        if let Some(file) = self.file.as_mut() {
            let _ = file.write_all(format!("{line}\r\n").as_bytes());
            let _ = file.flush();
        }
    }
}

/// One line for the [`AsRunThread`]: where it goes and what it says.
struct Job {
    dir: PathBuf,
    keep: i64,
    line: String,
    today: NaiveDate,
}

/// [`AsRunWriter`] on a thread of its own (`as-run-log`), for the window.
///
/// The original wrote each line on the GUI thread, flushing it, and opened
/// the day's file and pruned old ones there at midnight. The folder may be
/// a NAS or a traffic system's drop folder, which can take seconds to answer
/// or stop answering, and every PLAY would then hold the window. Here the
/// caller only decides whether a command counts and builds its line (the
/// time is the moment it was sent, as before); the file work happens on the
/// thread, in order. Dropping it waits for the lines still queued.
#[derive(Default)]
pub struct AsRunThread {
    queue: Option<std::sync::mpsc::Sender<Job>>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// Lines sent and not written yet.
    pending: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

/// After a file that would not open, how long the thread waits before it
/// tries again.
pub const RETRY_AFTER_FAILED_OPEN: std::time::Duration = std::time::Duration::from_secs(30);

/// How long letting the writer go (quitting) waits for queued lines.
pub const DROP_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

impl std::fmt::Debug for AsRunThread {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AsRunThread")
            .field("started", &self.thread.is_some())
            .finish()
    }
}

impl AsRunThread {
    /// A writer whose thread starts with the first line.
    pub fn new() -> Self {
        Self::default()
    }

    /// [`AsRunWriter::command_sent`], written on the thread.
    pub fn command_sent(
        &mut self,
        config: &dyn ConfigStore,
        server: &str,
        message: &str,
        now: NaiveDateTime,
    ) {
        let Some(entry) = as_run::from_command(message) else {
            return;
        };
        let job = Job {
            dir: folder(config),
            keep: keep_days(config),
            line: as_run::csv_line(now, server, &entry, message),
            today: now.date(),
        };
        let pending = std::sync::Arc::clone(&self.pending);
        let job = match self.sender() {
            Some(queue) => {
                pending.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                match queue.send(job) {
                    Ok(()) => return,
                    Err(std::sync::mpsc::SendError(job)) => {
                        pending.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                        job
                    }
                }
            }
            None => job,
        };
        // No thread to be had: write it here, as the original did.
        AsRunWriter::new().write(&job.dir, job.keep, &job.line, job.today);
    }

    fn sender(&mut self) -> Option<&std::sync::mpsc::Sender<Job>> {
        if self.queue.is_none() {
            let (queue, jobs) = std::sync::mpsc::channel::<Job>();
            let pending = std::sync::Arc::clone(&self.pending);
            let thread = std::thread::Builder::new()
                .name("as-run-log".into())
                .spawn(move || {
                    let mut writer = AsRunWriter {
                        retry_after: Some(RETRY_AFTER_FAILED_OPEN),
                        ..AsRunWriter::new()
                    };
                    for job in jobs {
                        writer.write(&job.dir, job.keep, &job.line, job.today);
                        pending.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                    }
                })
                .ok()?;
            self.queue = Some(queue);
            self.thread = Some(thread);
        }
        self.queue.as_ref()
    }

    /// Waits until every line sent so far is written (tests, quitting).
    pub fn flush(&mut self) {
        self.queue = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for AsRunThread {
    /// Quitting: the queued lines get [`DROP_WAIT`] to reach the disk; a
    /// folder that stopped answering does not keep the client from ending.
    fn drop(&mut self) {
        self.queue = None;
        let Some(thread) = self.thread.take() else {
            return;
        };
        let until = std::time::Instant::now() + DROP_WAIT;
        while !thread.is_finished() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        if thread.is_finished() {
            let _ = thread.join();
        } else {
            log::warn!(
                "As-run log: {} lines not written, the folder did not answer",
                self.pending.load(std::sync::atomic::Ordering::SeqCst)
            );
        }
    }
}

/// `AsRun_*.csv`, case-insensitive where the file system is.
fn matches_glob(name: &str) -> bool {
    if cfg!(windows) {
        let lower = name.to_lowercase();
        lower.starts_with("asrun_") && lower.ends_with(".csv")
    } else {
        name.starts_with("AsRun_") && name.ends_with(".csv")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::MemoryConfig;
    use chrono::NaiveDate;

    fn at(d: u32, h: u32, m: u32, s: u32, ms: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, d)
            .unwrap()
            .and_hms_milli_opt(h, m, s, ms)
            .unwrap()
    }

    #[test]
    fn writes_a_day_file_with_bom_header_and_crlf() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = MemoryConfig::default();
        config.set("AsRunFolder", dir.path().to_str().unwrap());
        // An old file and a stranger, to see which goes.
        fs::write(dir.path().join("AsRun_2026-10-01.csv"), "old").unwrap();
        fs::write(dir.path().join("AsRun_notes.csv"), "keep").unwrap();

        let mut w = AsRunWriter::new();
        w.command_sent(&config, "Main", "INFO 1", at(10, 9, 0, 0, 0));
        assert!(
            !dir.path().join("AsRun_2026-12-10.csv").exists(),
            "a query is not as-run"
        );
        w.command_sent(
            &config,
            "Main",
            "PLAY 1-10 \"AMB\" LOOP",
            at(10, 9, 0, 1, 5),
        );
        w.command_sent(&config, "Main", "STOP 1-10", at(10, 9, 0, 2, 120));

        let text = fs::read(dir.path().join("AsRun_2026-12-10.csv")).unwrap();
        assert_eq!(
            String::from_utf8(text).unwrap(),
            "\u{feff}Date,Time,Server,Channel,Layer,Action,What,Command\r\n\
             2026-12-10,09:00:01.005,Main,1,10,Play,AMB,\"PLAY 1-10 \"\"AMB\"\" LOOP\"\r\n\
             2026-12-10,09:00:02.120,Main,1,10,Stop,,STOP 1-10\r\n"
        );
        assert!(!dir.path().join("AsRun_2026-10-01.csv").exists());
        assert!(dir.path().join("AsRun_notes.csv").exists());
    }

    #[test]
    fn a_new_day_opens_a_new_file_and_an_existing_one_gets_no_second_header() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = MemoryConfig::default();
        config.set("AsRunFolder", dir.path().to_str().unwrap());
        let mut w = AsRunWriter::new();
        w.command_sent(&config, "A", "CLEAR 2", at(10, 23, 59, 59, 999));
        w.command_sent(&config, "A", "CLEAR 2", at(11, 0, 0, 0, 0));
        let mut w2 = AsRunWriter::new();
        w2.command_sent(&config, "A", "CLEAR 2-1", at(11, 0, 0, 1, 0));
        let day2 = fs::read_to_string(dir.path().join("AsRun_2026-12-11.csv")).unwrap();
        assert_eq!(day2.matches("Date,Time").count(), 1);
        assert!(day2.ends_with("2026-12-11,00:00:01.000,A,2,1,Clear,,CLEAR 2-1\r\n"));
        assert!(dir.path().join("AsRun_2026-12-10.csv").exists());
    }

    #[test]
    fn folder_and_days_settings() {
        let mut config = MemoryConfig::default();
        assert!(folder(&config).ends_with(".CasparCG/Client/AsRun"));
        config.set("AsRunFolder", "relative/path");
        assert!(folder(&config).ends_with(".CasparCG/Client/AsRun"));
        assert_eq!(keep_days(&config), 30);
        config.set("AsRunDays", "7");
        assert_eq!(keep_days(&config), 7);
        config.set("AsRunDays", "-1");
        assert_eq!(keep_days(&config), 30);
    }

    // difference: ui/as-run-log-written-off-window-thread
    #[test]
    fn the_thread_writes_what_the_writer_writes() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = MemoryConfig::default();
        config.set("AsRunFolder", &dir.path().display().to_string());
        let mut thread = AsRunThread::new();
        thread.command_sent(&config, "Main", "PLAY 1-10 \"AMB\"", at(10, 9, 0, 0, 0));
        thread.command_sent(&config, "Main", "CLS", at(10, 9, 0, 1, 0));
        thread.command_sent(&config, "Main", "STOP 1-10", at(10, 9, 0, 2, 0));
        thread.flush();

        let other = tempfile::tempdir().unwrap();
        let mut config2 = MemoryConfig::default();
        config2.set("AsRunFolder", &other.path().display().to_string());
        let mut writer = AsRunWriter::new();
        writer.command_sent(&config2, "Main", "PLAY 1-10 \"AMB\"", at(10, 9, 0, 0, 0));
        writer.command_sent(&config2, "Main", "CLS", at(10, 9, 0, 1, 0));
        writer.command_sent(&config2, "Main", "STOP 1-10", at(10, 9, 0, 2, 0));

        let name = as_run::file_name(at(10, 9, 0, 0, 0).date());
        let threaded = fs::read(dir.path().join(&name)).unwrap();
        let direct = fs::read(other.path().join(&name)).unwrap();
        assert_eq!(threaded, direct);
        assert_eq!(
            String::from_utf8_lossy(&threaded).lines().count(),
            3,
            "header + 2"
        );
    }

    #[test]
    fn after_a_file_that_would_not_open_the_thread_waits_before_trying_again() {
        let dir = tempfile::tempdir().unwrap();
        // A file where the folder should be: nothing can be created in it.
        let blocked = dir.path().join("not-a-folder");
        fs::write(&blocked, "").unwrap();
        let mut w = AsRunWriter {
            retry_after: Some(std::time::Duration::from_secs(60)),
            ..AsRunWriter::new()
        };
        let today = at(10, 9, 0, 0, 0).date();
        w.write(&blocked, 30, "first", today);
        assert!(w.failed_at.is_some());
        // The folder comes back, but the retry waits.
        let good = dir.path().join("asrun");
        w.write(&good, 30, "second", today);
        assert!(!good.exists(), "not tried again yet");
        w.failed_at = Some(std::time::Instant::now() - std::time::Duration::from_secs(61));
        w.write(&good, 30, "third", today);
        let text = fs::read_to_string(good.join(as_run::file_name(today))).unwrap();
        assert!(text.ends_with("third\r\n"), "{text}");
        assert!(w.failed_at.is_none());
    }
}
