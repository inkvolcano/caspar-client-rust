//! Two clients running at once on one home (work item 292). Neither client
//! has a single-instance guard, and both keep their recovery copies in
//! `<home>/.CasparCG/Client/AutoSave`. `tests/oracle.rs` plays the same
//! story through the original's own functions ("two clients on one home" in
//! `scenario.txt`): there a clean quit of one client removes the other's
//! copies, a rundown of the same name overwrites the other's copy, and a
//! client starting later recovers the other's live work and deletes it.
//!
//! One process plays both clients here, so the second spells the home
//! `<home>/.` ([`Session`] is one per home per process).

use std::fs;

use caspar_rundown_io::autosave;
use caspar_rundown_io::{
    Env, Events, QuitCheck, QuitStep, Recovered, RecoveryChoice, RecoveryOffer, RundownFile,
    Session, Store, Tab,
};

struct Rows(Vec<u8>);

impl Tab for Rows {
    fn top_level_count(&self) -> usize {
        1
    }
    fn serialise(&self) -> Vec<u8> {
        self.0.clone()
    }
    fn paste(&mut self, xml: &str) -> Result<(), String> {
        self.0 = xml.as_bytes().to_vec();
        Ok(())
    }
}

struct NoStore;

impl Store for NoStore {
    fn config(&self, _name: &str) -> String {
        String::new()
    }
    fn open_recent(&self) -> Vec<String> {
        Vec::new()
    }
    fn insert_open_recent(&self, _path: &str) {}
}

#[derive(Default)]
struct Quiet;

impl Events for Quiet {
    fn status(&mut self, _message: &str) {}
    fn active_rundown_changed(&mut self, _path: &str) {}
    fn warning(&mut self, _title: &str, _text: &str) {}
}

/// One client: its home spelling, its session and one unsaved rundown.
struct Client {
    home: String,
    session: Option<Session>,
    file: RundownFile,
    rows: Rows,
}

impl Client {
    fn start(home: &str, content: &str) -> Client {
        Client {
            home: home.to_string(),
            session: Some(Session::claim(home).expect("claimed")),
            file: RundownFile::new(),
            rows: Rows(content.as_bytes().to_vec()),
        }
    }

    fn tick(&mut self) -> usize {
        let mut events = Quiet;
        let mut env = Env {
            store: &NoStore,
            events: &mut events,
            home: &self.home,
            now: chrono::NaiveDate::from_ymd_opt(2026, 12, 10)
                .unwrap()
                .and_hms_opt(10, 0, 0)
                .unwrap(),
        };
        autosave::tick(&mut env, [(&mut self.file, &self.rows as &dyn Tab)])
    }

    /// `checkForSaveBeforeQuit` with nothing left to ask about, then the
    /// window closes.
    fn quit(mut self) {
        let mut check = QuitCheck::new(Vec::<u8>::new());
        assert!(matches!(check.next(&self.home, |_| None), QuitStep::Quit));
        drop(self.session.take());
    }

    fn crash(mut self) {
        self.session.take().unwrap().end_as_a_crash();
    }
}

fn copies(home: &str) -> Vec<(String, String)> {
    let directory = autosave::directory(home);
    let mut names: Vec<_> = fs::read_dir(&directory)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".xml"))
        .map(|name| {
            let text = fs::read_to_string(format!("{directory}/{name}")).unwrap();
            let body = text.lines().nth(1).unwrap_or_default().to_string();
            (name, body)
        })
        .collect();
    names.sort();
    names
}

fn home() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().to_string_lossy().replace('\\', "/");
    (dir, home)
}

// difference: rundown-io/two-clients-keep-their-copies
#[test]
fn two_unsaved_rundowns_of_one_name_in_two_clients_both_get_a_copy() {
    let (_dir, home) = home();
    let mut first = Client::start(&home, "<items><item>one</item></items>");
    let mut second = Client::start(&format!("{home}/."), "<items><item>two</item></items>");
    assert_eq!(first.tick(), 1);
    assert_eq!(second.tick(), 1);
    // A tick of the first again writes over nothing of the second's.
    first.rows = Rows(b"<items><item>one, changed</item></items>".to_vec());
    assert_eq!(first.tick(), 1);
    assert_eq!(
        copies(&home),
        [
            (
                "Untitled 2.xml".into(),
                "<items><item>two</item></items>".into()
            ),
            (
                "Untitled.xml".into(),
                "<items><item>one, changed</item></items>".into()
            ),
        ]
    );
    first.quit();
    second.quit();
}

// difference: rundown-io/two-clients-keep-their-copies
#[test]
fn a_clean_quit_leaves_the_other_clients_copies() {
    let (_dir, home) = home();
    let mut first = Client::start(&home, "<items><item>one</item></items>");
    let mut second = Client::start(&format!("{home}/."), "<items><item>two</item></items>");
    first.tick();
    second.tick();
    first.quit();
    assert_eq!(
        copies(&home),
        [(
            "Untitled 2.xml".into(),
            "<items><item>two</item></items>".into()
        )]
    );
    second.quit();
    assert!(copies(&home).is_empty());
    // Nothing of either session is left behind either.
    let left: Vec<_> = fs::read_dir(autosave::directory(&home))
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

// difference: rundown-io/two-clients-keep-their-copies
#[test]
fn a_client_starting_next_to_a_running_one_offers_only_a_crashs_copies() {
    let (_dir, home) = home();
    let mut crashed = Client::start(&home, "<items><item>lost</item></items>");
    let mut running = Client::start(&format!("{home}/."), "<items><item>live</item></items>");
    crashed.tick();
    running.tick();
    // While both run, a third sees nothing to recover.
    let third_home = format!("{home}/./.");
    let third = Session::claim(&third_home).unwrap();
    assert!(RecoveryOffer::pending(&third_home).is_none());

    crashed.crash();
    let offer = RecoveryOffer::pending(&third_home).expect("an offer");
    assert_eq!(offer.entries.len(), 1);
    assert!(offer.entries[0].path.ends_with("/Untitled.xml"));

    // Open removes what it opened and nothing of the running client's;
    // Delete would do the same.
    offer.resolve(RecoveryChoice::Open, &third_home, |_| Recovered::Opened);
    assert_eq!(
        copies(&home),
        [(
            "Untitled 2.xml".into(),
            "<items><item>live</item></items>".into()
        )]
    );
    let offer = RecoveryOffer::pending(&third_home);
    assert!(offer.is_none());
    autosave::clear(&third_home);
    assert_eq!(copies(&home).len(), 1);
    drop(third);
    running.quit();
}

/// A C++ client (or this one before item 292) leaves copies that no session
/// lists: a Rust client never writes over them, and they are offered after
/// a crash as before.
#[test]
fn copies_no_session_lists_are_left_for_recovery() {
    let (_dir, home) = home();
    let directory = autosave::directory(&home);
    fs::create_dir_all(&directory).unwrap();
    fs::write(
        format!("{directory}/Untitled.xml"),
        "<!-- casparcg-client autosave of: New%20Rundown -->\n<items><item>c++</item></items>",
    )
    .unwrap();
    let mut client = Client::start(&home, "<items><item>rust</item></items>");
    client.tick();
    assert_eq!(
        copies(&home),
        [
            (
                "Untitled 2.xml".into(),
                "<items><item>rust</item></items>".into()
            ),
            (
                "Untitled.xml".into(),
                "<items><item>c++</item></items>".into()
            ),
        ]
    );
    let names: Vec<String> = autosave::pending(&home);
    assert_eq!(
        names.len(),
        2,
        "the C++ copy is not this client's: {names:?}"
    );
    client.quit();
}

#[test]
fn one_session_per_home_per_process() {
    let (_dir, home) = home();
    let first = Session::claim(&home).unwrap();
    assert!(Session::claim(&home).is_none());
    drop(first);
    assert!(Session::claim(&home).is_some());
}
