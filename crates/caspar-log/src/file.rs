//! The daily log file `messageHandler` keeps open, and its retention.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use caspar_common::log_retention;
use chrono::NaiveDate;

/// `%USERPROFILE%/.CasparCG/Client/Logs` (`$HOME` elsewhere).
pub fn log_folder(home: &Path) -> PathBuf {
    home.join(".CasparCG").join("Client").join("Logs")
}

/// `Client_2026-12-10.log`.
pub fn file_name(day: NaiveDate) -> String {
    format!("Client_{}.log", day.format("%Y-%m-%d"))
}

/// Deletes the client's own logs in `folder` dated more than `keep_days`
/// before `today` (`LogRetention::expired`). Nothing else in the folder is
/// touched. Returns the names removed.
pub fn prune(folder: &Path, today: NaiveDate, keep_days: i32) -> Vec<String> {
    // QDir::entryList(..., QDir::Files): files, and links to files.
    let names: Vec<String> = match fs::read_dir(folder) {
        Ok(dir) => dir
            .filter_map(Result::ok)
            .filter(|e| fs::metadata(e.path()).map(|m| m.is_file()).unwrap_or(false))
            .filter_map(|e| e.file_name().into_string().ok())
            .collect(),
        Err(_) => return Vec::new(),
    };
    let mut removed = Vec::new();
    for name in log_retention::expired(&names, Some(today), keep_days) {
        if fs::remove_file(folder.join(&name)).is_ok() {
            removed.push(name);
        }
    }
    removed
}

/// One file, kept open. It is reopened when the date changes, so each day
/// gets its own log, and flushed after each line, so a crash loses nothing
/// that was written.
///
/// Opening a day's file (at the first line, and at the first line after
/// midnight) also deletes the logs older than the retention setting - once
/// that setting is known: until [`DailyLog::set_keep_days`] is called nothing
/// is pruned, as a start that pruned with the default before reading a
/// longer setting would delete logs meant to stay. Nothing is logged about
/// it either.
#[derive(Debug)]
pub struct DailyLog {
    folder: PathBuf,
    file: Option<File>,
    date: Option<NaiveDate>,
    keep_days: i32,
}

impl DailyLog {
    /// Creates a `DailyLog` from the given parts.
    pub fn new(folder: PathBuf) -> Self {
        DailyLog {
            folder,
            file: None,
            date: None,
            keep_days: 0,
        }
    }

    /// The folder.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The days kept; 0 until the setting is known.
    pub fn keep_days(&self) -> i32 {
        self.keep_days
    }

    /// The file being written, if one is open.
    pub fn path(&self) -> Option<PathBuf> {
        match (&self.file, self.date) {
            (Some(_), Some(day)) => Some(self.folder.join(file_name(day))),
            _ => None,
        }
    }

    /// Appends `line` and a line feed to `today`'s file, opening it first if
    /// it is not open or the day has changed. A file that cannot be opened is
    /// tried again at the next line; the line is then only on stderr.
    pub fn write(&mut self, today: NaiveDate, line: &str) {
        if self.file.is_none() || self.date != Some(today) {
            self.file = None;
            let _ = fs::create_dir_all(&self.folder);
            self.file = OpenOptions::new()
                .append(true)
                .create(true)
                .open(self.folder.join(file_name(today)))
                .ok();
            self.date = Some(today);
            if self.keep_days > 0 {
                prune(&self.folder, today, self.keep_days);
            }
        }
        if let Some(file) = self.file.as_mut() {
            // One write, so a line from another process (a second client)
            // cannot land inside it.
            let mut bytes = Vec::with_capacity(line.len() + 1);
            bytes.extend_from_slice(line.as_bytes());
            bytes.push(b'\n');
            let _ = file.write_all(&bytes);
            let _ = file.flush();
        }
    }

    /// Settings > Client logs kept (`LogDays`), once the database is open:
    /// 0 or less means the default of 30. Today's pruning is done now that
    /// the number is known. Returns the names removed.
    pub fn set_keep_days(&mut self, setting: i32, today: NaiveDate) -> Vec<String> {
        self.keep_days = if setting > 0 {
            setting
        } else {
            log_retention::KEEP_DAYS
        };
        prune(&self.folder, today, self.keep_days)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn a_new_file_each_day() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = DailyLog::new(dir.path().join("Logs"));
        log.write(day(2026, 12, 9), "[a] late");
        log.write(day(2026, 12, 10), "[b] after midnight");
        log.write(day(2026, 12, 10), "[c] same day");
        assert_eq!(
            fs::read_to_string(dir.path().join("Logs/Client_2026-12-09.log")).unwrap(),
            "[a] late\n"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("Logs/Client_2026-12-10.log")).unwrap(),
            "[b] after midnight\n[c] same day\n"
        );
        assert_eq!(
            log.path(),
            Some(dir.path().join("Logs/Client_2026-12-10.log"))
        );
    }

    // difference: log/retention-nothing-pruned-until-logdays-setting
    #[test]
    fn pruned_at_midnight_once_the_setting_is_known() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().to_path_buf();
        fs::write(folder.join("Client_2026-11-08.log"), "").unwrap();
        fs::write(folder.join("Client_2026-11-09.log"), "").unwrap();
        let mut log = DailyLog::new(folder.clone());
        log.write(day(2026, 12, 9), "x");
        assert!(folder.join("Client_2026-11-08.log").exists());
        assert_eq!(
            log.set_keep_days(0, day(2026, 12, 9)),
            vec!["Client_2026-11-08.log"]
        );
        assert_eq!(log.keep_days(), 30);
        log.write(day(2026, 12, 10), "y");
        assert!(!folder.join("Client_2026-11-09.log").exists());
    }

    #[test]
    fn a_folder_that_cannot_be_written_is_tried_again() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("Logs");
        fs::write(&blocker, "a file where the folder should be").unwrap();
        let mut log = DailyLog::new(blocker.clone());
        log.write(day(2026, 12, 10), "lost");
        assert_eq!(log.path(), None);
        fs::remove_file(&blocker).unwrap();
        log.write(day(2026, 12, 10), "kept");
        assert_eq!(
            fs::read_to_string(blocker.join("Client_2026-12-10.log")).unwrap(),
            "kept\n"
        );
    }
}
