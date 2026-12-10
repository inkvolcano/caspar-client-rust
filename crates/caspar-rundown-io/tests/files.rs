//! The file flows end to end on any operating system, against a real
//! `caspar_db::Database` for the recent list and the settings. (The
//! comparison with the original, `tests/oracle.rs`, runs on Linux only.)

use std::fs;

use caspar_rundown_io::autosave;
use caspar_rundown_io::open::{open_request, OpenRequest};
use caspar_rundown_io::{
    Env, Events, Opened, Recovered, RecoveryChoice, RecoveryOffer, RundownFile, SaveOutcome,
    SaveRequest, Tab,
};

#[derive(Default)]
struct Rows(Vec<u8>);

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
struct Seen {
    status: Vec<String>,
    active: Vec<String>,
    warnings: Vec<String>,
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

struct World {
    _dir: tempfile::TempDir,
    home: String,
    database: caspar_db::Database,
    seen: Seen,
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().replace('\\', "/");
        fs::create_dir_all(format!("{home}/shows")).unwrap();
        let database = caspar_db::Database::open(dir.path().join("Database.s3db")).unwrap();
        database.initialize().unwrap();
        World {
            _dir: dir,
            home,
            database,
            seen: Seen::default(),
        }
    }

    fn env(&mut self) -> Env<'_> {
        Env {
            store: &self.database,
            events: &mut self.seen,
            home: &self.home,
            now: chrono::NaiveDate::from_ymd_opt(2026, 11, 16)
                .unwrap()
                .and_hms_opt(14, 32, 5)
                .unwrap(),
        }
    }
}

// difference: rundown-io/opening-file-cannot-read-does-nothing
#[test]
fn save_then_open_then_save_again_keeps_a_version_and_the_recent_list() {
    let mut world = World::new();
    let path = format!("{}/shows/Show", world.home);

    // A new rundown asks where, starting at home, and gets its extension.
    let mut file = RundownFile::new();
    let mut rows = Rows(b"<items><item>one</item></items>".to_vec());
    assert!(file.check_for_save(&rows));
    let request = file.save_request(false, &rows, &world.env());
    let SaveRequest::Ask(dialog) = request else {
        panic!("{request:?}");
    };
    assert_eq!(dialog.title, "Save Rundown");
    assert_eq!(dialog.directory, world.home);
    assert_eq!(dialog.filter, "Rundown (*.xml)");
    assert_eq!(
        file.save_to("", &rows, &mut world.env()),
        SaveOutcome::Cancelled
    );
    let saved = file.save_to(&path, &rows, &mut world.env());
    assert_eq!(saved, SaveOutcome::Saved(format!("{path}.xml")));
    assert!(!file.check_for_save(&rows));
    assert_eq!(fs::read(format!("{path}.xml")).unwrap(), rows.0);
    assert_eq!(world.seen.active, [format!("{path}.xml")]);
    assert_eq!(world.seen.status, ["Saving rundown...", ""]);

    // It is the most recent rundown, and File > Open starts in its folder.
    assert_eq!(
        caspar_rundown_io::Store::open_recent(&world.database),
        [format!("{path}.xml")]
    );
    let request = open_request("", &world.database, &world.home);
    let OpenRequest::Ask(dialog) = request else {
        panic!("{request:?}");
    };
    assert_eq!(dialog.title, "Open Rundown");
    assert_eq!(dialog.directory, format!("{}/shows", world.home));

    // Changed and saved again: straight to its file, the old one kept.
    rows.0 = b"<items><item>two</item></items>".to_vec();
    assert!(file.check_for_save(&rows));
    let request = file.save_request(false, &rows, &world.env());
    assert_eq!(request, SaveRequest::Path(format!("{path}.xml")));
    file.save_to(&format!("{path}.xml"), &rows, &mut world.env());
    assert_eq!(
        fs::read(format!("{path}.xml versions/Show 2026-11-16 143205.xml")).unwrap(),
        b"<items><item>one</item></items>"
    );

    // Opened in another tab, Windows line endings and a byte-order mark gone.
    fs::write(
        format!("{path}.xml"),
        b"\xef\xbb\xbf<items>\r\n<item>two</item>\r\n</items>",
    )
    .unwrap();
    let mut other = RundownFile::new();
    let mut other_rows = Rows::default();
    let opened = other.open(&format!("{path}.xml"), &mut other_rows, &mut world.env());
    assert_eq!(opened, Opened::Read { loaded: true });
    assert_eq!(other_rows.0, b"<items>\n<item>two</item>\n</items>");
    assert!(!other.check_for_save(&other_rows));
    assert_eq!(other.active_rundown(), format!("{path}.xml"));

    // A file that is not there changes nothing and says nothing.
    let missing = other.open(
        &format!("{path}-missing.xml"),
        &mut other_rows,
        &mut world.env(),
    );
    assert_eq!(missing, Opened::NotRead);
    assert_eq!(other.active_rundown(), format!("{path}.xml"));
    assert!(world.seen.warnings.is_empty());
}

// difference: rundown-io/save-cannot-written-says-so
#[test]
fn a_save_that_fails_says_so_and_keeps_the_rundown_where_it_was() {
    let mut world = World::new();
    let mut file = RundownFile::new();
    let rows = Rows(b"<items><item>one</item></items>".to_vec());
    let path = format!("{}/no-such-folder/Show.xml", world.home);
    assert_eq!(
        file.save_to(&path, &rows, &mut world.env()),
        SaveOutcome::Failed(path)
    );
    assert!(file.is_untitled());
    assert!(file.check_for_save(&rows));
    assert_eq!(world.seen.status.last().unwrap(), "Could not save Show.xml");
    assert_eq!(world.seen.warnings.len(), 1);
    assert!(world.seen.active.is_empty());
    assert!(caspar_rundown_io::Store::open_recent(&world.database).is_empty());
}

// difference: rundown-io/two-rundowns-one-name-each-get
// difference: rundown-io/recovered-rundown-never-had-file-listed
#[test]
fn unsaved_rundowns_are_copied_offered_and_recovered() {
    let mut world = World::new();
    let show = format!("{}/shows/Show.xml", world.home);
    fs::write(&show, "<items><item>saved</item></items>").unwrap();

    let mut named = RundownFile::new();
    let mut named_rows = Rows::default();
    named.open(&show, &mut named_rows, &mut world.env());
    named_rows.0 = b"<items><item>edited</item></items>".to_vec();

    let mut first = RundownFile::new();
    let first_rows = Rows(b"<items><item>first</item></items>".to_vec());
    let mut second = RundownFile::new();
    let second_rows = Rows(b"<items><item>second</item></items>".to_vec());
    let mut clean = RundownFile::new();
    let clean_rows = Rows::default();

    // Nothing pending before the first tick.
    assert!(RecoveryOffer::pending(&world.home).is_none());

    let written = autosave::tick(
        &mut world.env(),
        [
            (&mut named, &named_rows as &dyn Tab),
            (&mut first, &first_rows as &dyn Tab),
            (&mut clean, &clean_rows as &dyn Tab),
            (&mut second, &second_rows as &dyn Tab),
        ],
    );
    assert_eq!(written, 3);
    assert_eq!(world.seen.status.last().unwrap(), "Auto-saved 3 rundowns");
    let folder = autosave::directory(&world.home);
    assert_eq!(
        autosave::pending(&world.home),
        [
            format!("{folder}/Show.xml"),
            format!("{folder}/Untitled 2.xml"),
            format!("{folder}/Untitled.xml"),
        ]
    );
    // The rundown's own file is never written to by this.
    assert_eq!(
        fs::read(&show).unwrap(),
        b"<items><item>saved</item></items>"
    );

    // A second tick with nothing changed writes nothing and says nothing.
    let said = world.seen.status.len();
    let written = autosave::tick(
        &mut world.env(),
        [
            (&mut named, &named_rows as &dyn Tab),
            (&mut first, &first_rows as &dyn Tab),
            (&mut second, &second_rows as &dyn Tab),
        ],
    );
    assert_eq!(written, 0);
    assert_eq!(world.seen.status.len(), said);

    // The first unsaved rundown is saved: the second takes over its stem and
    // its own old copy goes.
    let first_path = format!("{}/shows/First.xml", world.home);
    first.save_to(&first_path, &first_rows, &mut world.env());
    let written = autosave::tick(
        &mut world.env(),
        [
            (&mut named, &named_rows as &dyn Tab),
            (&mut first, &first_rows as &dyn Tab),
            (&mut second, &second_rows as &dyn Tab),
        ],
    );
    assert_eq!(written, 1);
    assert_eq!(
        autosave::pending(&world.home),
        [
            format!("{folder}/Show.xml"),
            format!("{folder}/Untitled.xml")
        ]
    );

    // The client "crashes"; the next start finds both and names them.
    let offer = RecoveryOffer::pending(&world.home).unwrap();
    assert_eq!(offer.title, "Recover Rundowns");
    assert_eq!(
        offer.text,
        "The client did not shut down cleanly. Unsaved changes were auto-saved for:\n\n\
         Show.xml\nNew Rundown\n\n\
         Nothing is written to the original files until you save."
    );
    assert_eq!(
        offer.informative,
        "Not Now keeps the copies and asks again at the next start. Delete removes them for good."
    );

    // Not Now keeps them.
    offer.resolve(RecoveryChoice::NotNow, &world.home, |_| unreachable!());
    assert_eq!(autosave::pending(&world.home).len(), 2);

    // Open puts each in a tab of its own, unsaved, belonging to its file.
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
    assert_eq!(recovered.len(), 2);
    assert_eq!(recovered[0].0.active_rundown(), show);
    assert_eq!(recovered[0].1 .0, b"<items><item>edited</item></items>");
    assert!(recovered[0].0.check_for_save(&recovered[0].1));
    assert!(recovered[1].0.is_untitled());
    assert_eq!(recovered[1].1 .0, b"<items><item>second</item></items>");
    assert_eq!(world.seen.active.last().unwrap(), "New Rundown");

    // Delete removes what is there for good.
    fs::write(format!("{folder}/Again.xml"), "<items/>").unwrap();
    let offer = RecoveryOffer::pending(&world.home).unwrap();
    assert_eq!(offer.entries[0].name, "Again (never saved)");
    offer.resolve(RecoveryChoice::Delete, &world.home, |_| unreachable!());
    assert!(RecoveryOffer::pending(&world.home).is_none());
}

// difference: rundown-io/recovery-copy-cannot-opened-kept
#[test]
fn a_copy_that_cannot_be_opened_is_kept() {
    let mut world = World::new();
    let folder = autosave::directory(&world.home);
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        format!("{folder}/OneLine.xml"),
        "<!-- casparcg-client autosave of: %2Fshows%2FOneLine.xml -->",
    )
    .unwrap();
    fs::write(format!("{folder}/Half.xml.part"), "<items>").unwrap();

    let offer = RecoveryOffer::pending(&world.home).unwrap();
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
        assert_eq!(result, Recovered::NotRead);
        assert!(!result.as_original());
        assert!(file.is_untitled());
        result
    });
    assert_eq!(
        autosave::pending(&world.home),
        [format!("{folder}/OneLine.xml")]
    );
    assert!(!std::path::Path::new(&format!("{folder}/Half.xml.part")).exists());
}

#[test]
fn settings_come_from_the_database() {
    let world = World::new();
    assert!(autosave::enabled(&world.database));
    assert_eq!(autosave::minutes(&world.database), 3);
    world
        .database
        .update_configuration(&caspar_db::ConfigurationModel {
            id: 0,
            name: "AutoSaveMinutes".into(),
            value: "7".into(),
        });
    assert_eq!(autosave::minutes(&world.database), 7);
}

#[test]
fn reload_reads_the_file_again_and_only_a_file() {
    let mut world = World::new();
    let path = format!("{}/shows/Show.xml", world.home);
    let mut rows = Rows::default();

    // Nothing to read for a new rundown or a repository rundown.
    let mut file = RundownFile::new();
    assert_eq!(file.reload(&mut rows, &mut world.env()), None);
    let mut repository = RundownFile::new();
    repository.opened_from_url("http://repo/rundowns/profile/Show", "<items/>");
    assert_eq!(repository.reload(&mut rows, &mut world.env()), None);

    fs::write(&path, b"<items><item>one</item></items>").unwrap();
    file.open(&path, &mut rows, &mut world.env());
    fs::write(&path, b"<items><item>two</item></items>").unwrap();
    rows.0.clear();
    assert_eq!(
        file.reload(&mut rows, &mut world.env()),
        Some(Opened::Read { loaded: true })
    );
    assert_eq!(rows.0, b"<items><item>two</item></items>");
}

#[test]
fn saves_keep_ten_versions_unless_set() {
    let mut world = World::new();
    let path = format!("{}/shows/Show.xml", world.home);
    let versions = format!("{path} versions");
    let mut file = RundownFile::new();
    let save = |world: &mut World, file: &mut RundownFile, minute: u32| {
        let rows = Rows(format!("<items><item>{minute}</item></items>").into_bytes());
        let mut env = world.env();
        env.now = chrono::NaiveDate::from_ymd_opt(2026, 11, 16)
            .unwrap()
            .and_hms_opt(14, minute, 0)
            .unwrap();
        file.save_to(&path, &rows, &mut env);
    };
    for minute in 0..4 {
        save(&mut world, &mut file, minute);
    }
    assert_eq!(fs::read_dir(&versions).unwrap().count(), 3);

    world
        .database
        .update_configuration(&caspar_db::ConfigurationModel {
            id: 0,
            name: "RundownVersionsKept".into(),
            value: "2".into(),
        });
    save(&mut world, &mut file, 4);
    assert_eq!(fs::read_dir(&versions).unwrap().count(), 2);
}

// difference: rundown-io/save-removes-file-before-writing-new
#[cfg(unix)]
#[test]
fn a_save_removes_the_old_file_and_writes_a_new_one() {
    // Written in place, a hard link to the old file would see the new rows
    // too; removed first, the link keeps the old bytes.
    let mut world = World::new();
    let path = format!("{}/shows/Show.xml", world.home);
    let link = format!("{}/shows/Link.xml", world.home);
    fs::write(&path, "<items><item>old</item></items>").unwrap();
    fs::hard_link(&path, &link).unwrap();
    let mut file = RundownFile::new();
    let rows = Rows(b"<items><item>new</item></items>".to_vec());
    assert_eq!(
        file.save_to(&path, &rows, &mut world.env()),
        SaveOutcome::Saved(path.clone())
    );
    assert_eq!(fs::read(&path).unwrap(), rows.0);
    assert_eq!(fs::read(&link).unwrap(), b"<items><item>old</item></items>");
}

// difference: rundown-io/recovery-copy-stays-folder-after-rundown
// difference: rundown-io/yes-quit-prompt-rundown-without-file
#[test]
fn a_saved_rundowns_copy_stays_until_a_clean_quit() {
    use caspar_rundown_io::{Answer, QuitCheck, QuitStep};
    let mut world = World::new();
    let mut file = RundownFile::new();
    let rows = Rows(b"<items><item>one</item></items>".to_vec());
    assert_eq!(
        autosave::tick(&mut world.env(), [(&mut file, &rows as &dyn Tab)]),
        1
    );
    let path = format!("{}/shows/Saved.xml", world.home);
    file.save_to(&path, &rows, &mut world.env());
    assert!(!file.check_for_save(&rows));
    // Saved, but its copy is still offered after a crash.
    assert_eq!(autosave::pending(&world.home).len(), 1);

    // Quit with a rundown that never had a file: Yes asks where to save it,
    // and cancelling that dialog still quits (and clears the copies).
    let mut untitled = RundownFile::new();
    let untitled_rows = Rows(b"<items><item>new</item></items>".to_vec());
    let mut check = QuitCheck::new([0]);
    let home = world.home.clone();
    let unsaved = |_: &i32| Some((untitled.check_for_save(&untitled_rows), "New".to_string()));
    assert!(matches!(check.next(&home, unsaved), QuitStep::Ask(0, _)));
    assert!(matches!(check.answer(Answer::Yes), Some(QuitStep::Save(0))));
    assert!(matches!(
        untitled.save_request(false, &untitled_rows, &world.env()),
        SaveRequest::Ask(_)
    ));
    assert_eq!(
        untitled.save_to("", &untitled_rows, &mut world.env()),
        SaveOutcome::Cancelled
    );
    let unsaved = |_: &i32| Some((untitled.check_for_save(&untitled_rows), "New".to_string()));
    assert!(matches!(check.next(&home, unsaved), QuitStep::Quit));
    assert!(autosave::pending(&world.home).is_empty());
}
