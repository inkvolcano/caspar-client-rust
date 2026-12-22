//! Two clients on one database file (work item 291): an operator trying the
//! Rust client while the C++ one is still open, both on
//! `~/.CasparCG/Client/Database.s3db`.
//!
//! `two_clients/scenario.txt` is played here with two [`Database`]s on one
//! file (two connections, as two processes would have) and another program
//! holding the file played by a third connection. The transcript must be
//! `two_clients/rust-rust.txt`, which `oracle/two_clients_db/build.sh` wrote
//! by running two Rust client processes; the same run wrote the C++ pair
//! (`cpp-cpp.txt`) and both mixed pairs from the C++ client's own
//! `DatabaseManager`. The Rust pair differs from the C++ pair only where
//! DIFFERENCES.md says (checked below), and no pair damages the file.

use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Barrier, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use caspar_db::models::ConfigurationModel;
use caspar_db::{Database, BUSY_TIMEOUT};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/two_clients");

fn read(name: &str) -> String {
    std::fs::read_to_string(Path::new(DIR).join(name)).unwrap()
}

/// A golden transcript without its header line.
fn golden(name: &str) -> Vec<String> {
    read(name).lines().skip(1).map(str::to_string).collect()
}

/// What the crate logs, as the oracle prints it.
struct Capture;

static LOGGED: Mutex<Vec<String>> = Mutex::new(Vec::new());

impl log::Log for Capture {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Warn
    }
    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            let level = if record.level() == log::Level::Error {
                'C'
            } else {
                'W'
            };
            LOGGED
                .lock()
                .unwrap()
                .push(format!("[{level}] {}", record.args()));
        }
    }
    fn flush(&self) {}
}

/// Another program holding the file for a while. A hold longer than the busy
/// timeout is there to make the first write give up, so what is left of it
/// starts when that write has (`first_write`): how long SQLite takes to count
/// to five seconds depends on the system (over 7 s on the macOS runners).
fn hold(path: &Path, kind: &str, held_for: Duration, first_write: Receiver<()>) -> JoinHandle<()> {
    let path = path.to_path_buf();
    let kind = kind.to_string();
    let ready = Arc::new(Barrier::new(2));
    let held = ready.clone();
    let handle = std::thread::spawn(move || {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.busy_timeout(Duration::from_secs(30)).unwrap();
        if kind == "write" {
            conn.execute_batch("BEGIN IMMEDIATE").unwrap();
        } else {
            conn.execute_batch("BEGIN").unwrap();
            let _: i64 = conn
                .query_row("SELECT count(*) FROM Configuration", [], |row| row.get(0))
                .unwrap();
        }
        held.wait();
        match held_for.checked_sub(BUSY_TIMEOUT) {
            Some(rest) => {
                let _ = first_write.recv();
                std::thread::sleep(rest);
            }
            None => std::thread::sleep(held_for),
        }
        conn.execute_batch("ROLLBACK").unwrap();
    });
    ready.wait();
    handle
}

fn play(path: &Path) -> Vec<String> {
    let _ = log::set_logger(&Capture);
    log::set_max_level(log::LevelFilter::Warn);
    let mut clients: HashMap<String, Database> = HashMap::new();
    let mut holder = None;
    let mut wrote: Option<Sender<()>> = None;
    let mut out = Vec::new();
    for line in read("scenario.txt").lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            out.push(line.to_string());
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        match words[0] {
            "A" | "B" => {
                let began = Instant::now();
                let database = clients
                    .entry(words[0].to_string())
                    .or_insert_with(|| Database::open(path).unwrap());
                let mut answers = Vec::new();
                match words[1] {
                    "open" => database.initialize().unwrap(),
                    "get" => answers.push(format!(
                        "= {}",
                        database.get_configuration_by_name(words[2]).value
                    )),
                    "disk" => answers.push(format!(
                        "= {}",
                        database
                            .get_all_configurations()
                            .into_iter()
                            .find(|(name, _)| name == words[2])
                            .map(|(_, value)| value)
                            .unwrap_or_default()
                    )),
                    "set" => database.update_configuration(&ConfigurationModel::new(
                        0,
                        words[2],
                        words[3..].join(" "),
                    )),
                    "quit" => {}
                    other => panic!("unknown command {other}"),
                }
                if words[1] == "set" {
                    if let Some(wrote) = wrote.take() {
                        let _ = wrote.send(());
                    }
                }
                let mut logged = std::mem::take(&mut *LOGGED.lock().unwrap());
                logged.append(&mut answers);
                for failure in database.take_write_failures() {
                    logged.push(format!("(the window says: {})", failure.message()));
                }
                if words[1] == "quit" {
                    clients.remove(words[0]);
                }
                let waited = began.elapsed().as_secs_f64().round() as u64;
                out.push(line.to_string());
                out.extend(logged.into_iter().map(|l| format!("  {l}")));
                if waited >= 1 {
                    out.push(format!("  (waited {waited} s)"));
                }
            }
            "hold" => {
                let (send, first_write) = mpsc::channel();
                wrote = Some(send);
                holder = Some(hold(
                    path,
                    words[1],
                    Duration::from_secs(words[2].parse().unwrap()),
                    first_write,
                ));
                out.push(line.to_string());
            }
            "wait" => {
                holder.take().unwrap().join().unwrap();
                out.push(line.to_string());
            }
            "integrity" => {
                let conn = rusqlite::Connection::open(path).unwrap();
                let result: String = conn
                    .query_row("PRAGMA integrity_check", [], |row| row.get(0))
                    .unwrap();
                out.push(line.to_string());
                out.push(format!("  {result}"));
            }
            other => panic!("unknown scenario line {other}"),
        }
    }
    out
}

/// The scenario's step that starts with `head`, with its answers.
fn step<'a>(transcript: &'a [String], head: &str) -> &'a [String] {
    let start = transcript
        .iter()
        .position(|l| l == head)
        .unwrap_or_else(|| panic!("no step {head}"));
    let end = transcript[start + 1..]
        .iter()
        .position(|l| !l.starts_with("  "))
        .map_or(transcript.len(), |n| start + 1 + n);
    &transcript[start..end]
}

/// A transcript without its waits, and the seconds each step waited, by the
/// step's place in it.
fn waits(transcript: Vec<String>) -> (Vec<String>, HashMap<usize, u64>) {
    let mut lines = Vec::new();
    let mut waits = HashMap::new();
    for line in transcript {
        match line
            .strip_prefix("  (waited ")
            .and_then(|l| l.strip_suffix(" s)"))
        {
            Some(seconds) => {
                waits.insert(lines.len(), seconds.parse().unwrap());
            }
            None => lines.push(line),
        }
    }
    (lines, waits)
}

#[test]
fn two_rust_clients_play_the_scenario_as_two_rust_processes() {
    let dir = tempfile::tempdir().unwrap();
    let (played, waited) = waits(play(&dir.path().join("Database.s3db")));
    let (expected, expected_waits) = waits(golden("rust-rust.txt"));
    assert_eq!(played, expected);
    // SQLite counts its waits in the sleeps it asked for, and a busy machine
    // sleeps longer: never shorter than the original, and at most twice as
    // long, except on macOS, where sleeps stretch far more (the five seconds
    // took 11 on a runner; a minute would be a fault). A step that waits for
    // nobody takes no more than a second.
    let stretch = if cfg!(target_os = "macos") { 12 } else { 2 };
    for step in 0..=played.len() {
        let got = waited.get(&step).copied().unwrap_or(0);
        let allowed = match expected_waits.get(&step) {
            Some(&seconds) => seconds..=stretch * seconds,
            None => 0..=1,
        };
        assert!(
            allowed.contains(&got),
            "waited {got} s, want {allowed:?}, after {:?}",
            &played[step.saturating_sub(4)..step]
        );
    }
}

#[test]
fn the_busy_timeout_is_qts() {
    // QSQLITE_BUSY_TIMEOUT's default in qsql_sqlite.cpp.
    assert_eq!(BUSY_TIMEOUT, Duration::from_millis(5000));
}

/// Up to the long reader, the Rust pair does what the C++ pair does, except
/// that a write the file refused is shown in the window as well as logged.
#[test]
fn the_rust_pair_matches_the_cpp_pair_up_to_the_failed_commit() {
    let unseen = |t: Vec<String>| -> Vec<String> {
        t.into_iter()
            .take_while(|l| l != "hold read 7")
            .filter(|l| !l.starts_with("  (the window says: "))
            .collect()
    };
    assert_eq!(
        unseen(golden("rust-rust.txt")),
        unseen(golden("cpp-cpp.txt"))
    );
    // And it is shown.
    assert!(
        step(&golden("rust-rust.txt"), "A set DelayType Milliseconds")
            .iter()
            .any(|l| l.starts_with("  (the window says: A change was not saved"))
    );
}

/// The C++ client ignores a COMMIT that fails: the transaction stays open,
/// the change sits in its cache as if saved, and its PENDING lock keeps the
/// other client from writing or even reading the file until its next write.
/// The port rolls back, says so, and the other client carries on.
// difference: db/failed-commit-rolled-back-shown
#[test]
fn a_failed_commit_is_rolled_back_and_shown() {
    let cpp = golden("cpp-cpp.txt");
    let rust = golden("rust-rust.txt");

    let set = "A set StoreThumbnailsInDatabase false";
    assert_eq!(step(&cpp, set), [set, "  (waited 5 s)"]);
    assert_eq!(
        step(&rust, set),
        [
            set,
            "  [C] Failed to commit a change to the database, Error: database is locked",
            "  (the window says: A change was not saved to the database (database is locked). Another program, such as a second client, may be using it.)",
            "  (waited 5 s)",
        ]
    );
    let get = "A get StoreThumbnailsInDatabase";
    assert_eq!(step(&cpp, get), [get, "  = false"]);
    assert_eq!(step(&rust, get), [get, "  = true"]);

    let other = "B set MarkUsedItems true";
    assert!(step(&cpp, other)[1].contains("database is locked"));
    assert_eq!(step(&rust, other), [other, "  (waited 2 s)"]);

    // Reads in the C++ pair fail outright until A writes again.
    assert!(step(&cpp, "B disk MarkUsedItems")[1].contains("database is locked"));
    assert_eq!(step(&rust, "B disk MarkUsedItems")[1], "  = true");

    for pair in [
        "cpp-cpp.txt",
        "cpp-rust.txt",
        "rust-cpp.txt",
        "rust-rust.txt",
    ] {
        assert_eq!(
            golden(pair).last().unwrap(),
            "  ok",
            "{pair} damaged the file"
        );
    }
}

/// Only the mixed pair with Rust as the saving client loses the C++ quirk;
/// with C++ as A, a Rust B suffers it as a C++ B does, and says so.
#[test]
fn a_rust_client_next_to_a_cpp_one_shows_what_it_could_not_save() {
    let mixed = golden("cpp-rust.txt");
    let other = step(&mixed, "B set MarkUsedItems true");
    assert!(other.iter().any(|l| l.starts_with("  (the window says: ")));
}
