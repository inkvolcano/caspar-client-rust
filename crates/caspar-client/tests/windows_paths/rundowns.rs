//! File > Save, Save As, Open, Open Recent, the versions kept on save, the
//! auto-save copies and the recovery offer, in each kind of folder.

use std::fs;

use caspar_rundown_io::{
    autosave, Env, Events, Opened, RecoveryChoice, RecoveryOffer, RundownFile, SaveOutcome,
    SaveRequest, Store, Tab,
};

use crate::places::{self, Folder, Place};

#[derive(Default)]
pub struct Rows(pub Vec<u8>);

impl Tab for Rows {
    fn top_level_count(&self) -> usize {
        usize::from(!self.0.is_empty())
    }
    fn serialise(&self) -> Vec<u8> {
        self.0.clone()
    }
    fn paste(&mut self, xml: &str) -> Result<(), String> {
        self.0 = xml.as_bytes().to_vec();
        Ok(())
    }
}

#[derive(Default)]
pub struct Seen {
    pub status: Vec<String>,
    pub active: Vec<String>,
    pub warnings: Vec<String>,
}

impl Events for Seen {
    fn status(&mut self, message: &str) {
        self.status.push(message.to_string());
    }
    fn active_rundown_changed(&mut self, path: &str) {
        self.active.push(path.to_string());
    }
    fn warning(&mut self, title: &str, text: &str) {
        self.warnings.push(format!("{title}: {text}"));
    }
}

/// A profile whose home is the folder: the database, the auto-save folder
/// and the rundowns all live under it, as on a machine whose user name is
/// the folder's.
pub struct World {
    pub home: String,
    pub database: caspar_db::Database,
    pub seen: Seen,
}

impl World {
    pub fn new(folder: &Folder) -> World {
        let home = folder.qt.clone();
        let data = caspar_settings::paths::DataFolder::under_home(&home);
        fs::create_dir_all(data.root()).unwrap();
        let database = caspar_db::Database::open(data.root().join("Database.s3db"))
            .unwrap_or_else(|e| panic!("database under {home}: {e}"));
        database.initialize().unwrap();
        World {
            home,
            database,
            seen: Seen::default(),
        }
    }

    pub fn env(&mut self) -> Env<'_> {
        Env {
            store: &self.database,
            events: &mut self.seen,
            home: &self.home,
            now: chrono::NaiveDate::from_ymd_opt(2026, 12, 10)
                .unwrap()
                .and_hms_opt(7, 30, 0)
                .unwrap(),
        }
    }
}

/// The name a rundown gets in each place: ordinary, or itself awkward.
fn show_name(place: Place) -> &'static str {
    match place {
        Place::NonAscii => "Nachrichten 20 Uhr – Ü 🎬",
        Place::Specials => "Show %1 & 'Co' (100%)",
        _ => "Show",
    }
}

#[test]
fn save_open_recent_and_versions() {
    places::each(|place, folder| {
        let mut world = World::new(folder);
        let path = format!("{}/{}", folder.qt, show_name(place));
        let one = Rows("<items><item>één</item></items>".as_bytes().to_vec());

        // A new rundown is saved where the dialog said, extension added.
        let mut file = RundownFile::new();
        let saved = file.save_to(&path, &one, &mut world.env());
        assert_eq!(
            saved,
            SaveOutcome::Saved(format!("{path}.xml")),
            "{:?}",
            world.seen.warnings
        );
        assert_eq!(fs::read(format!("{path}.xml")).unwrap(), one.0);
        assert_eq!(world.database.open_recent(), [format!("{path}.xml")]);

        // Save As starts in the rundown's own folder.
        let SaveRequest::Ask(dialog) = file.save_request(true, &one, &world.env()) else {
            panic!("save as did not ask");
        };
        assert_eq!(dialog.directory, folder.qt);

        // File > Open starts there too, and reads it back.
        let caspar_rundown_io::open::OpenRequest::Ask(dialog) =
            caspar_rundown_io::open::open_request("", &world.database, &world.home)
        else {
            panic!("open did not ask");
        };
        assert_eq!(dialog.directory, folder.qt);
        let mut other = RundownFile::new();
        let mut rows = Rows::default();
        let opened = other.open(&format!("{path}.xml"), &mut rows, &mut world.env());
        assert_eq!(opened, Opened::Read { loaded: true });
        assert_eq!(rows.0, one.0);

        // Saving a change keeps the old one as a version beside it.
        let two = Rows(b"<items><item>two</item></items>".to_vec());
        assert_eq!(
            file.save_to(&format!("{path}.xml"), &two, &mut world.env()),
            SaveOutcome::Saved(format!("{path}.xml"))
        );
        let versions = format!("{path}.xml versions");
        let kept = format!("{versions}/{} 2026-12-10 073000.xml", show_name(place));
        assert_eq!(fs::read(&kept).unwrap(), one.0, "{kept}");
        assert_eq!(fs::read(format!("{path}.xml")).unwrap(), two.0);
        assert!(world.seen.warnings.is_empty(), "{:?}", world.seen.warnings);
    });
}

/// A rundown opened by its native path (the command line, a file
/// association, a drop from Explorer) is found, and is the same rundown
/// the recent list knows.
#[test]
fn native_separators_open_the_same_rundown() {
    places::each(|_place, folder| {
        let mut world = World::new(folder);
        let path = folder.path.join("Native.xml");
        fs::write(&path, "<items><item>native</item></items>").unwrap();
        let mut file = RundownFile::new();
        let mut rows = Rows::default();
        let opened = file.open(&path.to_string_lossy(), &mut rows, &mut world.env());
        assert_eq!(opened, Opened::Read { loaded: true });
        assert_eq!(rows.0, b"<items><item>native</item></items>");
    });
}

#[test]
fn recovery_copies_round_trip() {
    places::each(|place, folder| {
        let mut world = World::new(folder);
        let path = format!("{}/{}.xml", folder.qt, show_name(place));
        fs::write(&path, "<items><item>saved</item></items>").unwrap();

        let mut named = RundownFile::new();
        let mut named_rows = Rows::default();
        named.open(&path, &mut named_rows, &mut world.env());
        named_rows.0 = "<items><item>edited ✓</item></items>".as_bytes().to_vec();
        let mut untitled = RundownFile::new();
        let untitled_rows = Rows(b"<items><item>new</item></items>".to_vec());

        let written = autosave::tick(
            &mut world.env(),
            [
                (&mut named, &named_rows as &dyn Tab),
                (&mut untitled, &untitled_rows as &dyn Tab),
            ],
        );
        assert_eq!(written, 2, "{:?}", world.seen.status);
        assert_eq!(autosave::pending(&world.home).len(), 2);

        let offer = RecoveryOffer::pending(&world.home).unwrap();
        let mut recovered = Vec::new();
        let home = world.home.clone();
        offer.resolve(RecoveryChoice::Open, &home, |entry| {
            let mut file = RundownFile::new();
            let mut rows = Rows::default();
            let result = file.open_auto_save_copy(
                &entry.path,
                entry.original.as_deref(),
                &mut rows,
                &mut world.env(),
            );
            recovered.push((file, rows));
            result
        });
        assert!(autosave::pending(&world.home).is_empty());
        let back: Vec<_> = recovered
            .iter()
            .map(|(file, rows)| (file.active_rundown().to_string(), rows.0.clone()))
            .collect();
        assert!(
            back.contains(&(path.clone(), named_rows.0.clone())),
            "{back:?}"
        );
        // The rundown's own file is untouched until it is saved.
        assert_eq!(
            fs::read(&path).unwrap(),
            b"<items><item>saved</item></items>"
        );
    });
}

/// A file name as long as the file system allows: the rundown saves, and
/// its recovery copy and version (whose names are longer still) do not
/// stop that.
// difference: rundown-io/rundown-very-long-name-gets-recovery
#[test]
fn longest_file_name() {
    places::each(|_place, folder| {
        let mut world = World::new(folder);
        let stem = "x".repeat(251);
        let path = format!("{}/{stem}.xml", folder.qt);
        let mut file = RundownFile::new();
        let one = Rows(b"<items><item>one</item></items>".to_vec());
        assert_eq!(
            file.save_to(&path, &one, &mut world.env()),
            SaveOutcome::Saved(path.clone())
        );
        let two = Rows(b"<items><item>two</item></items>".to_vec());
        let written = autosave::tick(&mut world.env(), [(&mut file, &two as &dyn Tab)]);
        assert_eq!(written, 1, "{:?}", world.seen.status);
        let offer = RecoveryOffer::pending(&world.home).unwrap();
        assert_eq!(offer.entries.len(), 1);
        assert_eq!(offer.entries[0].original.as_deref(), Some(path.as_str()));
        assert_eq!(
            file.save_to(&path, &two, &mut world.env()),
            SaveOutcome::Saved(path.clone())
        );
        assert_eq!(fs::read(&path).unwrap(), two.0);
    });
}

/// A rundown that can't be written (read-only) is not lost: the save says
/// so, the file keeps what it had, and the tab stays unsaved.
// Only this test's own temporary file is made writable again.
#[allow(clippy::permissions_set_readonly_false)]
#[test]
fn read_only_rundown() {
    places::each(|_place, folder| {
        let mut world = World::new(folder);
        let path = format!("{}/Locked.xml", folder.qt);
        fs::write(&path, "<items><item>before</item></items>").unwrap();
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions.clone()).unwrap();

        let mut file = RundownFile::new();
        let mut rows = Rows::default();
        file.open(&path, &mut rows, &mut world.env());
        rows.0 = b"<items><item>after</item></items>".to_vec();
        let outcome = file.save_to(&path, &rows, &mut world.env());

        if cfg!(windows) {
            // Windows refuses to replace a read-only file, as it refused
            // the C++ client (which then said nothing).
            assert_eq!(outcome, SaveOutcome::Failed(path.clone()));
            assert_eq!(world.seen.warnings.len(), 1);
            assert_eq!(
                fs::read(&path).unwrap(),
                b"<items><item>before</item></items>"
            );
            assert!(file.check_for_save(&rows));
        } else {
            // A read-only file in a folder that can be written is replaced
            // on Unix, by the original as well (QFile::remove, then write).
            assert_eq!(outcome, SaveOutcome::Saved(path.clone()));
        }
        permissions.set_readonly(false);
        fs::set_permissions(&path, permissions).unwrap();
    });
}

/// A folder that can't be written to. The save first removes the old file,
/// which the folder refuses, and then opens the path for writing, as
/// `saveRundown` does (`QFile::remove`, then `QFile::open(WriteOnly)`, the
/// remove's failure unchecked). So a read-only rundown there can't be saved:
/// the save fails with a warning and nothing is half-written. A rundown that
/// is itself writable is overwritten in place, by the original as well; this
/// test once expected that to fail too and went red on every Linux run that
/// was not root (docs/testing/flakes.md).
#[cfg(unix)]
#[test]
fn read_only_folder() {
    use std::os::unix::fs::PermissionsExt;
    places::each(|_place, folder| {
        let mut world = World::new(folder);
        let shows = folder.path.join("Locked");
        fs::create_dir(&shows).unwrap();
        fs::write(shows.join("Show.xml"), "<items><item>before</item></items>").unwrap();
        fs::write(shows.join("Open.xml"), "<items><item>before</item></items>").unwrap();
        fs::set_permissions(shows.join("Show.xml"), fs::Permissions::from_mode(0o444)).unwrap();
        fs::set_permissions(&shows, fs::Permissions::from_mode(0o555)).unwrap();
        if fs::write(shows.join("probe"), "").is_ok() {
            // Running as root: permissions don't apply.
            let _ = fs::remove_file(shows.join("probe"));
            fs::set_permissions(&shows, fs::Permissions::from_mode(0o755)).unwrap();
            return;
        }
        let names = || {
            let mut names: Vec<_> = fs::read_dir(&shows)
                .unwrap()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        };

        // A read-only rundown: neither removed nor written.
        let path = format!("{}/Show.xml", places::qt_path(&shows));
        let mut file = RundownFile::new();
        let mut rows = Rows::default();
        file.open(&path, &mut rows, &mut world.env());
        rows.0 = b"<items><item>after</item></items>".to_vec();
        assert_eq!(
            file.save_to(&path, &rows, &mut world.env()),
            SaveOutcome::Failed(path.clone())
        );
        assert_eq!(world.seen.warnings.len(), 1);
        assert_eq!(
            fs::read(&path).unwrap(),
            b"<items><item>before</item></items>"
        );
        assert_eq!(names(), ["Open.xml", "Show.xml"]);

        // A writable rundown in the same folder: written in place.
        let path = format!("{}/Open.xml", places::qt_path(&shows));
        let mut file = RundownFile::new();
        let mut rows = Rows::default();
        file.open(&path, &mut rows, &mut world.env());
        rows.0 = b"<items><item>after</item></items>".to_vec();
        assert_eq!(
            file.save_to(&path, &rows, &mut world.env()),
            SaveOutcome::Saved(path.clone())
        );
        assert_eq!(
            fs::read(&path).unwrap(),
            b"<items><item>after</item></items>"
        );
        assert_eq!(names(), ["Open.xml", "Show.xml"]);

        fs::set_permissions(&shows, fs::Permissions::from_mode(0o755)).unwrap();
        fs::set_permissions(shows.join("Show.xml"), fs::Permissions::from_mode(0o644)).unwrap();
    });
}

/// Another program has the rundown open without sharing it (a sync client
/// or a virus scanner, as OneDrive and Defender do for a moment): the save
/// fails and says so, and the file is still there with what it had; once
/// the other program lets go, the next save works.
#[cfg(windows)]
#[test]
fn rundown_held_open_by_another_program() {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;
    places::each(|_place, folder| {
        let mut world = World::new(folder);
        let path = format!("{}/Held.xml", folder.qt);
        fs::write(&path, "<items><item>before</item></items>").unwrap();
        let mut file = RundownFile::new();
        let mut rows = Rows::default();
        file.open(&path, &mut rows, &mut world.env());
        rows.0 = b"<items><item>after</item></items>".to_vec();

        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&path)
            .unwrap();
        let outcome = file.save_to(&path, &rows, &mut world.env());
        assert_eq!(outcome, SaveOutcome::Failed(path.clone()));
        assert_eq!(world.seen.warnings.len(), 1);
        drop(held);
        assert_eq!(
            fs::read(&path).unwrap(),
            b"<items><item>before</item></items>"
        );

        assert_eq!(
            file.save_to(&path, &rows, &mut world.env()),
            SaveOutcome::Saved(path.clone())
        );
        assert_eq!(fs::read(&path).unwrap(), rows.0);
    });
}
