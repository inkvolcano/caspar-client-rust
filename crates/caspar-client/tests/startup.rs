//! Starting and closing the real binary on X11, as `src/Shell/Main.cpp`
//! does it: the startup markers, the log lines, the exit code, and a
//! rundown named on the command line.
//!
//! Needs a display (`DISPLAY`; Linux CI runs the tests under xvfb). Without
//! one the tests say so and pass.

#![cfg(all(unix, not(target_os = "macos")))]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, MapState, Window,
};
use x11rb::rust_connection::RustConnection;

/// One client at a time. Every start listens on the same ports (OSC web
/// socket 4250 among them): two at once and the second can open a message
/// box about a port it cannot listen on, which keeps it from closing (the
/// Oracle nightly runs these tests side by side under `cargo test`; ci.yml
/// keeps them apart through .config/nextest.toml).
static ONE_CLIENT: Mutex<()> = Mutex::new(());

fn one_client() -> MutexGuard<'static, ()> {
    ONE_CLIENT.lock().unwrap_or_else(|e| e.into_inner())
}

fn display() -> bool {
    if std::env::var_os("DISPLAY").is_none() {
        eprintln!("no DISPLAY: the client's window cannot open, skipped");
        return false;
    }
    true
}

/// A home folder of its own for one start.
fn home(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("caspar-startup-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn client_dir(home: &Path) -> PathBuf {
    home.join(".CasparCG/Client")
}

fn start(home: &Path, cwd: &Path, args: &[&str]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_caspar-client"))
        .args(args)
        .current_dir(cwd)
        .env("HOME", home)
        .env_remove("QT_QPA_PLATFORM")
        // No GPU in CI: glow on Mesa's software renderer.
        .env("LIBGL_ALWAYS_SOFTWARE", "1")
        .spawn()
        .unwrap()
}

fn wait_for(what: &str, timeout: Duration, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + timeout;
    while !done() {
        assert!(Instant::now() < until, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The client's own window, on screen: `_NET_WM_PID` is `pid` and the title
/// has the version. The splash, and GTK's windows for template previews, have
/// the same pid.
fn window_of(conn: &RustConnection, root: Window, pid: u32) -> Option<Window> {
    let pid_atom = conn
        .intern_atom(false, b"_NET_WM_PID")
        .ok()?
        .reply()
        .ok()?
        .atom;
    let tree = conn.query_tree(root).ok()?.reply().ok()?;
    for window in tree.children {
        let prop = conn
            .get_property(false, window, pid_atom, AtomEnum::CARDINAL, 0, 1)
            .ok()?
            .reply()
            .ok()?;
        let shown = conn
            .get_window_attributes(window)
            .ok()?
            .reply()
            .is_ok_and(|a| a.map_state == MapState::VIEWABLE);
        let title = conn
            .get_property(false, window, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 64)
            .ok()?
            .reply()
            .ok()?;
        let client = title.value.starts_with(b"CasparCG Client v");
        if shown && client && prop.value32().and_then(|mut v| v.next()) == Some(pid) {
            return Some(window);
        }
        if let Some(found) = window_of(conn, window, pid) {
            return Some(found);
        }
    }
    None
}

/// The titles of every shown window of `pid`, for a failure message: a
/// message box that keeps the client from closing names itself here.
fn titles_of(conn: &RustConnection, root: Window, pid: u32, out: &mut Vec<String>) {
    let Some(pid_atom) = conn
        .intern_atom(false, b"_NET_WM_PID")
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|r| r.atom)
    else {
        return;
    };
    let Some(tree) = conn.query_tree(root).ok().and_then(|c| c.reply().ok()) else {
        return;
    };
    for window in tree.children {
        let pid_of = conn
            .get_property(false, window, pid_atom, AtomEnum::CARDINAL, 0, 1)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|p| p.value32().and_then(|mut v| v.next()));
        let shown = conn
            .get_window_attributes(window)
            .ok()
            .and_then(|c| c.reply().ok())
            .is_some_and(|a| a.map_state == MapState::VIEWABLE);
        if shown && pid_of == Some(pid) {
            let title = conn
                .get_property(false, window, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 256)
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|t| String::from_utf8_lossy(&t.value).into_owned())
                .unwrap_or_default();
            out.push(title);
        }
        titles_of(conn, window, pid, out);
    }
}

/// Closes the window as a window manager's close button does
/// (`WM_DELETE_WINDOW`) and waits for the process to end.
fn close(child: &mut Child) -> ExitStatus {
    let (conn, screen) = x11rb::connect(None).unwrap();
    let root = conn.setup().roots[screen].root;
    let window = {
        let mut found = None;
        wait_for("the window", Duration::from_secs(30), || {
            found = window_of(&conn, root, child.id());
            found.is_some()
        });
        found.unwrap()
    };
    let protocols = conn
        .intern_atom(false, b"WM_PROTOCOLS")
        .unwrap()
        .reply()
        .unwrap()
        .atom;
    let delete = conn
        .intern_atom(false, b"WM_DELETE_WINDOW")
        .unwrap()
        .reply()
        .unwrap()
        .atom;
    let event = ClientMessageEvent::new(32, window, protocols, [delete, 0, 0, 0, 0]);
    conn.send_event(false, window, EventMask::NO_EVENT, event)
        .unwrap();
    conn.flush().unwrap();
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() > until {
            let mut titles = Vec::new();
            titles_of(&conn, root, child.id(), &mut titles);
            let _ = child.kill();
            panic!("the client did not close; its shown windows: {titles:?}");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Today's log (`Logs/Client_<date>.log`), all of it.
fn log(home: &Path) -> String {
    let logs = client_dir(home).join("Logs");
    let mut text = String::new();
    for entry in std::fs::read_dir(logs).into_iter().flatten().flatten() {
        text.push_str(&std::fs::read_to_string(entry.path()).unwrap_or_default());
    }
    text
}

/// A normal start and close: `starting.marker` while starting, swapped for
/// `running.marker` after five seconds, both gone after a normal close, and
/// exit code 0 (`application.exec()`).
#[test]
fn markers_and_exit_code_of_a_normal_session() {
    if !display() {
        return;
    }
    let _one = one_client();
    let home = home("normal");
    let dir = client_dir(&home);
    let mut child = start(&home, &home, &["--dbmemory"]);
    wait_for("starting.marker", Duration::from_secs(30), || {
        dir.join("starting.marker").exists()
    });
    let starting = std::fs::read_to_string(dir.join("starting.marker")).unwrap();
    assert!(
        starting.contains(&child.id().to_string()),
        "the marker names this process: {starting}"
    );
    wait_for("running.marker", Duration::from_secs(40), || {
        dir.join("running.marker").exists()
    });
    assert!(!dir.join("starting.marker").exists());

    let status = close(&mut child);
    assert_eq!(status.code(), Some(0));
    assert!(!dir.join("starting.marker").exists());
    assert!(!dir.join("running.marker").exists());

    let log = log(&home);
    let version = format!(
        "Starting CasparCG Client 2.3.1.{}",
        caspar_ui::shell::version::BUILD_VERSION
    );
    assert!(log.contains(&version), "{log}");
    assert!(log.contains("Using SQLite in memory database"), "{log}");
    // One database, as Main.cpp's loadDatabase opens: no throwaway one for
    // services that get the client's own later (item 415).
    assert_eq!(log.matches("Using SQLite").count(), 1, "{log}");
    assert!(log.contains("Starting the client took "), "{log}");
    assert!(!log.contains("did not close normally"), "{log}");
    let _ = std::fs::remove_dir_all(&home);
}

/// A running marker left by a process that is gone: the last session did
/// not close normally. That is logged, no safe start is offered, and the
/// marker is replaced by this start's own.
#[test]
fn a_session_that_did_not_close() {
    if !display() {
        return;
    }
    let _one = one_client();
    let home = home("did-not-close");
    let dir = client_dir(&home);
    std::fs::create_dir_all(&dir).unwrap();
    // A process id no process has.
    std::fs::write(
        dir.join("running.marker"),
        "pid=4194303\nwhen=2026-12-10T06:00:00\nbuild=321\n",
    )
    .unwrap();
    let mut child = start(&home, &home, &["-m"]);
    wait_for("starting.marker", Duration::from_secs(30), || {
        dir.join("starting.marker").exists()
    });
    assert!(
        !dir.join("running.marker").exists(),
        "begin() removes the old marker"
    );
    assert_eq!(close(&mut child).code(), Some(0));
    let log = log(&home);
    assert!(
        log.contains("[W] The last session did not close normally"),
        "{log}"
    );
    assert!(!log.contains("Safe start"), "{log}");
    let _ = std::fs::remove_dir_all(&home);
}

/// `--sqlitepath`: the database is made where it says, relative to the
/// working folder, and the default one is not touched.
#[test]
fn sqlitepath_relative_to_the_working_folder() {
    if !display() {
        return;
    }
    let _one = one_client();
    let home = home("sqlitepath");
    let work = home.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let mut child = start(&home, &work, &["--sqlitepath", "venue.s3db"]);
    wait_for("the database", Duration::from_secs(30), || {
        work.join("venue.s3db").exists()
    });
    assert_eq!(close(&mut child).code(), Some(0));
    assert!(!client_dir(&home).join("Database.s3db").exists());
    let _ = std::fs::remove_dir_all(&home);
}

/// `--rundown` with a path relative to the working folder: opened at start
/// (`loadConfiguration` fires `OpenRundownEvent(args->rundown)`), and kept as
/// given, so Open Recent lists it relative as the original did.
#[test]
fn rundown_relative_to_the_working_folder() {
    if !display() {
        return;
    }
    let _one = one_client();
    let home = home("rundown");
    let work = home.join("work");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(
        work.join("show.xml"),
        include_str!("../../caspar-commands/tests/compat/rundowns/defaults.xml"),
    )
    .unwrap();
    let mut child = start(&home, &work, &["-t", "db.s3db", "-r", "show.xml"]);
    wait_for("the rundown", Duration::from_secs(30), || {
        log(&home).contains("Open rundown show.xml")
    });
    assert_eq!(close(&mut child).code(), Some(0));
    let db = caspar_db::Database::open(work.join("db.s3db")).unwrap();
    assert_eq!(db.get_open_recent(), vec!["show.xml".to_string()]);
    let _ = std::fs::remove_dir_all(&home);
}

/// `--rundown` naming a file that is not there: `QFile::open` fails, so the
/// tab stays empty and nothing is said or remembered; the client runs and
/// closes as usual.
#[test]
fn rundown_that_is_not_there() {
    if !display() {
        return;
    }
    let _one = one_client();
    let home = home("rundown-missing");
    let mut child = start(&home, &home, &["-t", "db.s3db", "--rundown=missing.xml"]);
    wait_for("the rundown", Duration::from_secs(30), || {
        log(&home).contains("Open rundown missing.xml")
    });
    assert_eq!(close(&mut child).code(), Some(0));
    let log = log(&home);
    assert!(!log.contains("[C]"), "{log}");
    let db = caspar_db::Database::open(home.join("db.s3db")).unwrap();
    assert!(db.get_open_recent().is_empty());
    let _ = std::fs::remove_dir_all(&home);
}
