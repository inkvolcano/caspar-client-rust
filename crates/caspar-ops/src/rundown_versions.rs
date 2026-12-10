//! `src/Widgets/RundownVersionsDialog`: File > Rundown Versions... - the last
//! saves of the open rundown, kept beside it (`rules::rundown_versions`). Open
//! one in a tab of its own, or put one back; the rundown as it is now is kept
//! as a version first, so putting back can itself be undone the same way.
//!
//! [`keep_version`] is also what every save calls before it replaces the file.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::NaiveDateTime;

use crate::host::{status, ConfigStore, OpsEvent, Rundown, DEFAULT_RUNDOWN_NAME};
use caspar_common::rundown_versions as rules;
use qtcompat::to_int_or_zero as to_int;

/// Settings > Rundown versions kept (build 314), 10 unless set.
pub fn versions_kept(config: &dyn ConfigStore) -> usize {
    let keep = to_int(&config.get("RundownVersionsKept"));
    if keep > 0 {
        keep as usize
    } else {
        rules::KEEP
    }
}

/// `when.toString("ddd d MMM yyyy, HH:mm:ss")` (Qt 6 names days and months in
/// English whatever the system language).
pub fn saved_text(when: NaiveDateTime) -> String {
    when.format("%a %-d %b %Y, %H:%M:%S").to_string()
}

fn file_name_of(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// `QDir::toNativeSeparators`.
fn native(path: &str) -> String {
    if cfg!(windows) {
        path.replace('/', "\\")
    } else {
        path.to_string()
    }
}

fn list_files(folder: &Path) -> Vec<String> {
    fs::read_dir(folder)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .filter(|e| e.path().is_file())
                .filter_map(|e| e.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default()
}

/// Keep the file at `rundown_path` as a version before it is replaced, and
/// trim the folder to the newest `keep`. Nothing happens when there is no file
/// yet, or when `replacement` is what the file already holds.
pub fn keep_version(rundown_path: &str, replacement: &[u8], now: NaiveDateTime, keep: usize) {
    let Ok(before) = fs::read(rundown_path) else {
        return;
    };
    // Saving what is already there keeps nothing: a version is a change.
    if !replacement.is_empty() && before == replacement {
        return;
    }
    let folder = PathBuf::from(rules::folder_for(rundown_path));
    if fs::create_dir_all(&folder).is_err() {
        return;
    }
    let target = folder.join(rules::version_name(rundown_path, now));
    if fs::write(&target, &before).is_err() {
        return;
    }
    // Only this rundown's own version files are ever counted or removed.
    for name in rules::beyond_kept(rundown_path, &list_files(&folder), keep) {
        let _ = fs::remove_file(folder.join(name));
    }
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    /// The saved copy.
    pub path: PathBuf,
    /// "Mon 16 Nov 2026, 14:32:05"
    pub saved: String,
    /// "12 KB"
    pub size: String,
}

/// The window's state, without the window.
#[derive(Debug, Clone)]
pub struct RundownVersions {
    /// The rundown's path.
    pub rundown_path: String,
    /// The window title.
    pub title: String,
    /// The line above the list.
    pub info: String,
    /// The saved copies, newest first.
    pub versions: Vec<Version>,
    /// The copy chosen.
    pub chosen: Option<usize>,
}

/// Shown instead of the window for an unsaved rundown.
pub const NOT_SAVED: &str = "This rundown has not been saved yet, so it has no versions.";

impl RundownVersions {
    /// For an unsaved rundown there are no versions: the caller shows
    /// [`NOT_SAVED`] instead of the window.
    pub fn open_for(rundown: &dyn Rundown, config: &dyn ConfigStore) -> Option<Self> {
        let path = rundown.path();
        if path == DEFAULT_RUNDOWN_NAME {
            return None;
        }
        let mut model = Self {
            title: format!("Rundown Versions - {}", file_name_of(&path)),
            rundown_path: path,
            info: String::new(),
            versions: Vec::new(),
            chosen: None,
        };
        model.fill(config);
        Some(model)
    }

    /// Lists the saved copies again.
    pub fn fill(&mut self, config: &dyn ConfigStore) {
        let folder = rules::folder_for(&self.rundown_path);
        let names = rules::versions_among(&self.rundown_path, &list_files(Path::new(&folder)));
        self.versions = names
            .iter()
            .map(|name| {
                let path = Path::new(&folder).join(name);
                let when = rules::version_time(&self.rundown_path, name).unwrap_or_default();
                let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                Version {
                    saved: saved_text(when),
                    size: format!("{} KB", (size / 1024).max(1)),
                    path,
                }
            })
            .collect();
        let file = file_name_of(&self.rundown_path);
        self.info = if self.versions.is_empty() {
            format!(
                "No versions yet. Each save that changes {file} keeps the one before it here, the newest {}.",
                versions_kept(config)
            )
        } else {
            format!(
                "The {} most recent saves of {file} before the current one, newest first. They are kept in {}.",
                self.versions.len(),
                native(&folder)
            )
        };
        self.chosen = None;
    }

    /// The folder Open Folder shows: the versions folder, or the rundown's own
    /// folder while there is none.
    pub fn folder_to_open(&self) -> PathBuf {
        let folder = PathBuf::from(rules::folder_for(&self.rundown_path));
        if folder.is_dir() {
            folder
        } else {
            Path::new(&self.rundown_path)
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default()
        }
    }

    /// Open in a New Tab: the rundown is not changed.
    pub fn open_chosen(&self, events: &mut Vec<OpsEvent>) {
        if let Some(v) = self.chosen.and_then(|i| self.versions.get(i)) {
            events.push(OpsEvent::OpenRundown {
                path: v.path.to_string_lossy().to_string(),
            });
        }
    }

    /// The question Put Back asks before it acts.
    pub fn put_back_question(&self) -> Option<String> {
        let v = self.versions.get(self.chosen?)?;
        Some(format!(
            "Make the version saved {} the rundown again?\n\n\
             The rundown as it is saved now is kept as a version first. Changes not saved yet are lost.",
            v.saved
        ))
    }

    /// Put Back, once the operator said yes. `Err` is the warning to show.
    pub fn put_back(
        &mut self,
        rundown: &mut dyn Rundown,
        config: &dyn ConfigStore,
        now: NaiveDateTime,
        events: &mut Vec<OpsEvent>,
    ) -> Result<(), String> {
        let Some(chosen) = self
            .chosen
            .and_then(|i| self.versions.get(i))
            .map(|v| v.path.clone())
        else {
            return Ok(());
        };
        // `if (!this->rundown) return;`: the window's own tab was closed.
        if rundown.path() != self.rundown_path {
            return Ok(());
        }
        let data = fs::read(&chosen).map_err(|_| "That version could not be read.".to_string())?;
        keep_version(&self.rundown_path, &data, now, versions_kept(config));
        fs::write(&self.rundown_path, &data)
            .map_err(|_| format!("{} could not be written.", native(&self.rundown_path)))?;
        rundown.reload();
        events.push(status("Version put back", 4000));
        self.fill(config);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::MemoryConfig;
    use crate::mock::MockRundown;
    use chrono::{Duration, NaiveDate};

    fn t0() -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, 16)
            .unwrap()
            .and_hms_opt(14, 32, 5)
            .unwrap()
    }

    #[test]
    fn keeps_a_change_and_trims_to_the_newest() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Show.xml");
        let p = path.to_str().unwrap();
        keep_version(p, b"x", t0(), 3);
        assert!(
            !Path::new(&rules::folder_for(p)).exists(),
            "no file yet, nothing kept"
        );
        fs::write(&path, b"one").unwrap();
        keep_version(p, b"one", t0(), 3);
        assert!(
            !Path::new(&rules::folder_for(p)).exists(),
            "the same bytes are not a change"
        );
        let folder = PathBuf::from(rules::folder_for(p));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("notes.txt"), "mine").unwrap();
        for i in 0..5 {
            keep_version(
                p,
                format!("v{i}").as_bytes(),
                t0() + Duration::seconds(i),
                3,
            );
        }
        let mut left = list_files(&folder);
        left.sort();
        assert_eq!(
            left,
            [
                "Show 2026-11-16 143207.xml",
                "Show 2026-11-16 143208.xml",
                "Show 2026-11-16 143209.xml",
                "notes.txt"
            ]
        );
    }

    #[test]
    fn lists_opens_and_puts_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Show.xml");
        let p = path.to_str().unwrap().to_string();
        let config = MemoryConfig::default();
        let mut rundown = MockRundown::new(&p);
        assert!(
            RundownVersions::open_for(&MockRundown::new(DEFAULT_RUNDOWN_NAME), &config).is_none()
        );

        let mut model = RundownVersions::open_for(&rundown, &config).unwrap();
        assert_eq!(model.title, "Rundown Versions - Show.xml");
        assert_eq!(
            model.info,
            "No versions yet. Each save that changes Show.xml keeps the one before it here, the newest 10."
        );

        fs::write(&path, b"first").unwrap();
        keep_version(&p, b"second", t0(), 10);
        fs::write(&path, b"second").unwrap();
        model.fill(&config);
        assert_eq!(model.versions.len(), 1);
        assert_eq!(model.versions[0].saved, "Mon 16 Nov 2026, 14:32:05");
        assert_eq!(model.versions[0].size, "1 KB");
        assert!(model.info.starts_with(
            "The 1 most recent saves of Show.xml before the current one, newest first."
        ));

        let mut ev = Vec::new();
        assert!(model.put_back_question().is_none());
        model.chosen = Some(0);
        model.open_chosen(&mut ev);
        assert!(
            matches!(&ev[0], OpsEvent::OpenRundown { path } if path.ends_with("Show 2026-11-16 143205.xml"))
        );
        assert!(model
            .put_back_question()
            .unwrap()
            .starts_with("Make the version saved Mon 16 Nov 2026, 14:32:05 the"));
        model
            .put_back(&mut rundown, &config, t0() + Duration::seconds(60), &mut ev)
            .unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"first");
        assert_eq!(rundown.reloads, 1);
        assert_eq!(ev.last().unwrap(), &status("Version put back", 4000));
        assert_eq!(model.versions.len(), 2, "what was there is kept first");
        assert_eq!(fs::read(&model.versions[0].path).unwrap(), b"second");
    }

    /// The window's own tab is gone (the view now names another rundown):
    /// Put Back does nothing, as the C++ returns when its QPointer is null.
    #[test]
    fn put_back_does_nothing_once_its_tab_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Show.xml");
        let p = path.to_str().unwrap().to_string();
        let config = MemoryConfig::default();
        fs::write(&path, b"first").unwrap();
        keep_version(&p, b"second", t0(), 10);
        fs::write(&path, b"second").unwrap();
        let mut model = RundownVersions::open_for(&MockRundown::new(&p), &config).unwrap();
        model.chosen = Some(0);
        let mut other = MockRundown::new("/shows/Other.xml");
        let mut ev = Vec::new();
        model.put_back(&mut other, &config, t0(), &mut ev).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
        assert_eq!(other.reloads, 0);
        assert!(ev.is_empty());
    }
}
