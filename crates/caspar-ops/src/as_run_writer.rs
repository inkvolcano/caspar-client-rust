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
use crate::rules::qt::{to_int, trimmed};
use caspar_common::as_run_log as as_run;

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

/// `QDir::homePath()` (`caspar_settings::paths::home_path`).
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
                    return;
                }
            };
            self.file_date = Some(today);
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
}
