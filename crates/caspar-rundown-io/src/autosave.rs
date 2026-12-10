//! Recovery copies: where they live, when they are written and how they are
//! found again. The `autoSave*` half of `Widgets/Rundown/RundownWidget.cpp`.

use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::time::{Duration, Instant};

use caspar_common::auto_save_naming;

use crate::env::{Env, Store, Tab};
use crate::file::RundownFile;
use crate::session;

/// `RundownWidget::autoSaveDirectory()`: `<home>/.CasparCG/Client/AutoSave`,
/// on every operating system.
pub fn directory(home: &str) -> String {
    format!("{home}/.CasparCG/Client/AutoSave")
}

/// `RundownWidget::autoSaveEnabled()`: on unless it has been turned off. A
/// recovery copy costs nothing and never touches the rundown's own file, so
/// the safe default is the helpful one.
pub fn enabled(store: &dyn Store) -> bool {
    store.config("AutoSaveEnabled") != "false"
}

/// `RundownWidget::autoSaveMinutes()`: 3 unless set, at most 60.
pub fn minutes(store: &dyn Store) -> u32 {
    let minutes = qtcompat::to_int_or_zero(&store.config("AutoSaveMinutes"));
    if minutes < 1 {
        3
    } else if minutes > 60 {
        60
    } else {
        minutes as u32
    }
}

/// `RundownWidget::pendingAutoSaves()`: the recovery copies waiting in the
/// folder, by name. Finding any at startup means the last session ended
/// badly.
///
/// Copies another running client wrote are left out (work item 292): they
/// are that client's live work, not a crash's leftovers
/// ([`Session`](crate::Session)).
pub fn pending(home: &str) -> Vec<String> {
    let directory = directory(home);
    let held = session::held_by_others(home);
    let mut names = qtcompat::dir::entry_list(&directory, &[".xml"]);
    names.retain(|name| !session::is_held(&held, name));
    names.sort_by(|a, b| qtcompat::compare_utf16(a, b));
    names
        .into_iter()
        .map(|name| format!("{directory}/{name}"))
        .collect()
}

/// `RundownWidget::autoSaveOriginalPath(autoSavePath)`: the path a recovery
/// copy was made for, from the "autosave of:" comment on its first line.
/// `None` when the file is not a recovery copy with a marker (or cannot be
/// read), `Some("")` when the marker names no file.
pub fn original_path(auto_save_path: &str) -> Option<String> {
    let file = fs::File::open(auto_save_path).ok()?;

    // The marker is the first line, so there is no reason to read a whole
    // rundown to answer this. `readLine(4096)` reads at most 4095 bytes.
    let mut first_line = Vec::new();
    BufReader::new(file.take(4095))
        .read_until(b'\n', &mut first_line)
        .ok()?;

    auto_save_naming::original_path_from_line(&first_line)
}

/// `RundownWidget::clearAutoSaves()`: discards every recovery copy. Called on
/// a clean quit, because after one there is nothing to recover - anything
/// unsaved was offered and declined. `.part` files are half-written copies
/// from a crash mid-write; they go too.
///
/// Copies another running client wrote stay (work item 292), and so do
/// those of another client that crashed, for the next start to offer; the
/// original removed them too.
pub fn clear(home: &str) {
    clear_except(home, &[]);
}

/// [`clear`], but the copies in `keep` stay: recovery copies a crashed run
/// left that this run has not dealt with yet (the offer was answered Not
/// Now, was never answered, or had no tab for them). The original removes
/// those too on a clean quit, although the offer said Not Now would keep
/// them (DIFFERENCES.md).
pub fn clear_except(home: &str, keep: &[String]) {
    clear_keeping(home, keep, session::others(home).all());
}

/// Delete in the recovery offer: [`clear`], but the copies a crashed client
/// listed go too (they were what was offered); a running client's stay.
pub(crate) fn clear_offered(home: &str) {
    clear_keeping(home, &[], session::held_by_others(home));
    // Tidies away the sessions whose copies were just removed.
    let _ = session::others(home);
}

fn clear_keeping(home: &str, keep: &[String], held: HashSet<String>) {
    let directory = directory(home);
    for name in qtcompat::dir::entry_list(&directory, &[".xml", ".xml.part"]) {
        let path = format!("{directory}/{name}");
        if !session::is_held(&held, &name) && !keep.iter().any(|kept| same_path(kept, &path)) {
            let _ = fs::remove_file(&path);
        }
    }
    session::disown_all(home);
}

fn same_path(a: &str, b: &str) -> bool {
    a.replace('\\', "/").to_lowercase() == b.replace('\\', "/").to_lowercase()
}

/// `RundownWidget::autoSaveTick()`: write a recovery copy of every tab that
/// has unsaved changes, the tabs of the primary pane first, then the
/// secondary's. Returns how many were written and says so on the status bar
/// when any were.
///
/// Unlike the original, two open rundowns whose names give the same file
/// stem (two unsaved ones, or `Show.xml` from two folders) each get a copy:
/// the second is `<stem> 2.xml`, and so on (DIFFERENCES.md).
pub fn tick<'a, I>(env: &mut Env, tabs: I) -> usize
where
    I: IntoIterator<Item = (&'a mut RundownFile, &'a dyn Tab)>,
{
    tick_keeping(env, tabs, &[])
}

/// [`tick`], never writing over the copies in `keep` (see
/// [`clear_except`]): a tab whose stem is taken by one gets the next
/// number instead, so a crashed run's copy of `Show.xml` survives this run
/// auto-saving its own `Show.xml`.
pub fn tick_keeping<'a, I>(env: &mut Env, tabs: I, keep: &[String]) -> usize
where
    I: IntoIterator<Item = (&'a mut RundownFile, &'a dyn Tab)>,
{
    if !enabled(env.store) {
        return 0;
    }

    let directory = directory(env.home);
    let tabs: Vec<(&mut RundownFile, &dyn Tab)> = tabs.into_iter().collect();

    // Each tab with unsaved changes gets a stem of its own, in tab order.
    let mut taken: HashSet<String> = HashSet::new();
    // With another client on the same home (work item 292), a copy this
    // client did not write is never written over: it is the other
    // client's, or a crash's that was not recovered yet. Without a session
    // of its own (a home without locks), the copies other sessions list are
    // still left alone.
    let others = session::others(env.home).all();
    let active = session::active(env.home);
    let mine = session::mine(env.home);
    if active {
        for name in qtcompat::dir::entry_list(&directory, &[".xml"]) {
            if !mine.contains(&name.to_lowercase()) {
                if let Some(stem) = name.get(..name.len() - 4) {
                    taken.insert(stem.to_lowercase());
                }
            }
        }
    }
    for name in &others {
        if let Some(stem) = name.strip_suffix(".xml") {
            taken.insert(stem.to_string());
        }
    }
    for kept in keep {
        let name = kept.replace('\\', "/").to_lowercase();
        let name = name.rsplit('/').next().unwrap_or_default();
        if let Some(stem) = name.strip_suffix(".xml") {
            taken.insert(stem.to_string());
        }
    }
    let mut unsaved = Vec::new();
    for (file, tab) in tabs {
        let Some((rundown, content_hash)) = file.unsaved_rundown(tab) else {
            continue;
        };
        let stem = file.auto_save_stem();
        let mut candidate = stem.clone();
        let mut number = 1;
        // Compared without case: the folder may be on a filesystem that
        // does not tell "Show" from "show".
        while !taken.insert(candidate.to_lowercase()) {
            number += 1;
            candidate = format!("{stem} {number}");
        }
        unsaved.push((file, candidate, rundown, content_hash));
    }
    let claimed: HashSet<String> = unsaved
        .iter()
        .map(|(_, stem, _, _)| format!("{directory}/{stem}.xml").to_lowercase())
        .collect();

    let mut written = 0;
    for (file, stem, rundown, content_hash) in unsaved {
        let previous = file.auto_save_path().to_string();
        let name = format!("{stem}.xml");
        session::own(env.home, &name);
        if file.write_unsaved_rundown(&directory, &stem, &rundown, content_hash) {
            written += 1;
            session::wrote(env.home, &name);

            // A tab whose stem changed (the tab that had it was saved or
            // closed, or this one was saved under a new name) leaves its old
            // copy behind; remove it unless it is now another tab's, or is
            // not this client's any more (cleared, and since written by
            // another client).
            let previous_name = previous.rsplit('/').next().unwrap_or_default();
            if !previous.is_empty()
                && previous != file.auto_save_path()
                && previous.starts_with(&format!("{directory}/"))
                && !claimed.contains(&previous.to_lowercase())
                && (!active || mine.contains(&previous_name.to_lowercase()))
                && !session::is_held(&others, previous_name)
            {
                let _ = fs::remove_file(&previous);
                session::disown(env.home, previous_name);
            }
        } else if !Path::new(&format!("{directory}/{name}")).exists() {
            // Nothing of this client's is under that name after all.
            session::disown(env.home, &name);
        }
    }

    // Only say something when something happened. A tick that found every
    // rundown already saved should not be putting messages in front of an
    // operator.
    if written > 0 {
        env.events.status(&format!(
            "Auto-saved {written} rundown{}",
            if written == 1 { "" } else { "s" }
        ));
    }
    written
}

// ------------------------------------------------------- in the background --

/// One tab's part of an auto-save tick that runs on another thread: its file
/// state as it was when the tick started and its rows, copied
/// ([`Tab::serialiser`]).
pub struct Detached {
    file: RundownFile,
    top_level_count: usize,
    serialise: crate::env::Serialiser,
}

impl Detached {
    /// The tab's part, or `None` when the tab cannot serialise later.
    pub fn of(file: &RundownFile, tab: &dyn Tab) -> Option<Detached> {
        Some(Detached {
            file: file.clone(),
            top_level_count: tab.top_level_count(),
            serialise: tab.serialiser()?,
        })
    }
}

/// What a tick on another thread did: each tab's file state before and
/// after, in the order given, and what it said.
#[derive(Debug, Default)]
pub struct DetachedOutcome {
    /// Each tab's file state when the tick started.
    pub before: Vec<RundownFile>,
    /// The same after it: a new recovery copy's path and hash.
    pub after: Vec<RundownFile>,
    /// How many copies were written.
    pub written: usize,
    /// The status bar messages, in order.
    pub status: Vec<String>,
}

/// [`tick`] over tabs copied by [`Detached::of`]: the same decisions and
/// files, made away from the window's thread (work item 288: ten unsaved
/// 2,000-item tabs took 200 ms of a frame). Whether auto-save is on was
/// asked before the copies were taken. Like [`tick_keeping`], never writes
/// over the copies in `keep`.
pub fn tick_detached(
    home: &str,
    now: chrono::NaiveDateTime,
    tabs: Vec<Detached>,
    keep: &[String],
) -> DetachedOutcome {
    /// The bytes, made before the tick reads them.
    struct Made {
        top_level_count: usize,
        bytes: Vec<u8>,
    }
    impl Tab for Made {
        fn top_level_count(&self) -> usize {
            self.top_level_count
        }
        fn serialise(&self) -> Vec<u8> {
            self.bytes.clone()
        }
        fn paste(&mut self, _: &str) -> Result<(), String> {
            Err("a copy of a tab for auto-save takes no rows".into())
        }
    }
    /// Auto-save is on: asked before the tick left the window's thread.
    struct On;
    impl Store for On {
        fn config(&self, _: &str) -> String {
            String::new()
        }
        fn open_recent(&self) -> Vec<String> {
            Vec::new()
        }
        fn insert_open_recent(&self, _: &str) {}
        fn delete_open_recent(&self) {}
    }
    #[derive(Default)]
    struct Said(Vec<String>);
    impl crate::env::Events for Said {
        fn status(&mut self, message: &str) {
            self.0.push(message.to_string());
        }
        fn active_rundown_changed(&mut self, _: &str) {}
        fn warning(&mut self, _: &str, _: &str) {}
    }

    let before: Vec<RundownFile> = tabs.iter().map(|t| t.file.clone()).collect();
    let mut after = before.clone();
    let made: Vec<Made> = tabs
        .into_iter()
        .map(|t| Made {
            top_level_count: t.top_level_count,
            // An empty rundown is never written: no need to make its bytes.
            bytes: if t.top_level_count == 0 {
                Vec::new()
            } else {
                (t.serialise)()
            },
        })
        .collect();
    let mut said = Said::default();
    let written = {
        let mut env = Env {
            store: &On,
            events: &mut said,
            home,
            now,
        };
        tick_keeping(
            &mut env,
            after.iter_mut().zip(made.iter().map(|m| m as &dyn Tab)),
            keep,
        )
    };
    DetachedOutcome {
        before,
        after,
        written,
        status: said.0,
    }
}

/// Takes a detached tick's result for one tab into its file state. When the
/// tab is as the tick found it, the new recovery copy is recorded; when it
/// was saved or renamed meanwhile, the copy is kept only if it still names
/// the same rundown. Returns the recovery copy the tick wrote that no tab
/// records, if any, for the caller to remove once every tab is done.
pub fn adopt_detached(
    file: &mut RundownFile,
    before: &RundownFile,
    after: &RundownFile,
) -> Option<String> {
    let wrote = after.auto_save_path() != before.auto_save_path()
        || after.auto_save_hash() != before.auto_save_hash();
    if !wrote {
        return None;
    }
    if file.active_rundown() == before.active_rundown() {
        file.set_auto_save(after.auto_save_path(), after.auto_save_hash());
        return None;
    }
    Some(after.auto_save_path().to_string())
}

/// The recovery copy written for a tab that closed while the tick ran.
pub fn orphaned(before: &RundownFile, after: &RundownFile) -> Option<String> {
    (after.auto_save_path() != before.auto_save_path()
        || after.auto_save_hash() != before.auto_save_hash())
    .then(|| after.auto_save_path().to_string())
    .filter(|p| !p.is_empty())
}

/// The auto-save `QTimer` of `RundownWidget` and `applyAutoSaveSettings()`.
/// The shell asks [`due`](Self::due) each frame and runs [`tick`] when it is.
#[derive(Debug, Clone, Default)]
pub struct AutoSaveTimer {
    interval: Option<Duration>,
    next: Option<Instant>,
}

impl AutoSaveTimer {
    /// A stopped timer; call [`apply`](Self::apply) once at startup.
    pub fn new() -> Self {
        Self::default()
    }

    /// `applyAutoSaveSettings()`: at startup and whenever Settings closes.
    /// Turned off, the timer stops and the copies go: turning it off leaves
    /// nothing behind to be offered at the next launch. Turned on, the timer
    /// starts again from now with the interval set.
    pub fn apply(&mut self, store: &dyn Store, home: &str, now: Instant) {
        self.apply_keeping(store, home, now, &[]);
    }

    /// [`apply`](Self::apply), leaving the copies in `keep` when it is off
    /// (see [`clear_except`]): a crashed run's copies are not this run's
    /// to drop.
    pub fn apply_keeping(&mut self, store: &dyn Store, home: &str, now: Instant, keep: &[String]) {
        if !enabled(store) {
            self.interval = None;
            self.next = None;
            clear_except(home, keep);
            return;
        }

        let interval = Duration::from_millis(u64::from(minutes(store)) * 60 * 1000);
        self.interval = Some(interval);
        self.next = Some(now + interval);
    }

    /// The interval the timer runs at, or `None` when it is stopped.
    pub fn interval(&self) -> Option<Duration> {
        self.interval
    }

    /// When the next tick is due, for the shell to schedule a repaint.
    pub fn next(&self) -> Option<Instant> {
        self.next
    }

    /// Makes a running timer fire at `now` instead of at its next interval,
    /// as if the interval had just passed (the stress run's auto-save
    /// phase). A stopped timer stays stopped.
    pub fn fire_at(&mut self, now: Instant) {
        if self.interval.is_some() {
            self.next = Some(now);
        }
    }

    /// Whether a tick is due; when it is, the timer starts over from `now`.
    pub fn due(&mut self, now: Instant) -> bool {
        match (self.interval, self.next) {
            (Some(interval), Some(next)) if now >= next => {
                self.next = Some(now + interval);
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    //! `src/Tests/AutoSaveTest.cpp`, the checks that read and write files
    //! (its naming checks are `caspar_common::auto_save_naming`'s tests).

    use super::*;
    use std::collections::HashMap;

    struct Config(HashMap<&'static str, &'static str>);

    impl Store for Config {
        fn config(&self, name: &str) -> String {
            self.0.get(name).copied().unwrap_or_default().to_string()
        }
        fn open_recent(&self) -> Vec<String> {
            Vec::new()
        }
        fn insert_open_recent(&self, _path: &str) {}
        fn delete_open_recent(&self) {}
    }

    /// `writeAutoSaveFile` of the original test: a file shaped like a real
    /// recovery copy.
    fn write_auto_save_file(path: &str, original: &str) {
        let mut payload = auto_save_naming::marker_line_for(original);
        payload.extend_from_slice(b"\n<?xml version=\"1.0\"?><items></items>");
        fs::write(path, payload).unwrap();
    }

    fn home() -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().replace('\\', "/");
        fs::create_dir_all(directory(&home)).unwrap();
        (dir, home)
    }

    #[test]
    fn the_original_path_survives_the_marker() {
        let (_dir, home) = home();
        // A path with the things that would break a naive marker: spaces, a
        // non-ASCII character, and the "-->" the comment ends with.
        let original = "C:/shows/late \u{e9}dition/Tonight.xml";
        let copy = format!("{}/Tonight.xml", directory(&home));
        write_auto_save_file(&copy, original);
        assert_eq!(original_path(&copy).as_deref(), Some(original));

        let original = "C:/shows/a --> b\nc.xml";
        write_auto_save_file(&copy, original);
        assert_eq!(original_path(&copy).as_deref(), Some(original));
    }

    #[test]
    fn a_rundown_that_never_had_a_file_reports_no_original() {
        let (_dir, home) = home();
        let copy = format!("{}/Untitled.xml", directory(&home));
        write_auto_save_file(&copy, "");
        // Empty, not garbage: the restore prompt uses this to decide whether
        // to name a file or say the rundown was never saved.
        assert_eq!(original_path(&copy).as_deref(), Some(""));
    }

    #[test]
    fn a_file_without_the_marker_is_not_mistaken_for_one() {
        let (_dir, home) = home();
        let copy = format!("{}/Plain.xml", directory(&home));
        fs::write(&copy, "<?xml version=\"1.0\"?><items></items>").unwrap();
        assert_eq!(original_path(&copy), None);
    }

    #[test]
    fn a_missing_file_is_not_a_crash() {
        let (_dir, home) = home();
        assert_eq!(
            original_path(&format!("{}/no-such-autosave.xml", directory(&home))),
            None
        );
    }

    #[test]
    fn only_the_first_4095_bytes_of_the_line_are_read() {
        let (_dir, home) = home();
        let copy = format!("{}/Long.xml", directory(&home));
        // marker (34 bytes) + path + " -->" ends exactly at byte 4095...
        write_auto_save_file(&copy, &"a".repeat(4057));
        assert_eq!(original_path(&copy).map(|path| path.len()), Some(4057));
        // ...and one byte further the end of the comment is not seen.
        write_auto_save_file(&copy, &"a".repeat(4058));
        assert_eq!(original_path(&copy), None);
    }

    #[test]
    fn pending_copies_are_the_xml_files_and_clearing_takes_the_part_files_too() {
        let (_dir, home) = home();
        let folder = directory(&home);
        for name in ["b.xml", "a.xml", "c.xml.part", "notes.txt"] {
            fs::write(format!("{folder}/{name}"), "x").unwrap();
        }
        assert_eq!(
            pending(&home),
            [format!("{folder}/a.xml"), format!("{folder}/b.xml")]
        );
        clear(&home);
        assert!(pending(&home).is_empty());
        let mut left: Vec<_> = fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["notes.txt"]);
    }

    #[test]
    fn no_folder_means_nothing_pending() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().replace('\\', "/");
        assert!(pending(&home).is_empty());
        clear(&home);
    }

    #[test]
    fn the_timer_follows_the_settings() {
        let (_dir, home) = home();
        let folder = directory(&home);
        let start = Instant::now();
        let mut timer = AutoSaveTimer::new();
        assert!(!timer.due(start));

        timer.apply(
            &Config(HashMap::from([("AutoSaveMinutes", "2")])),
            &home,
            start,
        );
        assert_eq!(timer.interval(), Some(Duration::from_secs(120)));
        assert_eq!(timer.next(), Some(start + Duration::from_secs(120)));
        assert!(!timer.due(start + Duration::from_secs(119)));
        assert!(timer.due(start + Duration::from_secs(120)));
        // Started over from when it fired.
        assert!(!timer.due(start + Duration::from_secs(239)));
        assert!(timer.due(start + Duration::from_secs(240)));

        // Turned off: stopped, and nothing left to offer at the next launch.
        fs::write(format!("{folder}/Show.xml"), "x").unwrap();
        timer.apply(
            &Config(HashMap::from([("AutoSaveEnabled", "false")])),
            &home,
            start,
        );
        assert_eq!(timer.interval(), None);
        assert!(!timer.due(start + Duration::from_secs(100_000)));
        assert!(pending(&home).is_empty());
    }
}
