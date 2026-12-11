//! Quitting with everything running (work item 145): a server connected with
//! an item on air, the Live stream open, the sheet cache's web server
//! listening, a Shell Command item and a decoder still running, startup
//! markers written and an auto-save copy on disk. The client parts go down
//! in `Main.cpp`'s order, quickly, telling the server nothing but the stream
//! removal, and leave no program and no listening port behind; the
//! auto-save copy is left for the quit check to deal with.
//!
//! One test in its own binary: it sets HOME and counts the process's tracked
//! children, which other tests would disturb.

#![allow(
    clippy::disallowed_methods,
    reason = "tests and examples may wait for threads, servers and clocks"
)]

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use caspar_common::child_process::{self, TrackedChild};
use caspar_core::client::DatabaseSource;
use caspar_db::{ConfigurationModel, Database, DeviceModel};
use caspar_playout::control::shell_command::{self, ShellRun};
use caspar_ui::config::Config;
use caspar_ui::host::preview::MediaPanels;
use caspar_ui::host::sheets::HostedSheets;
use caspar_ui::services::Services;
use caspar_ui::shutdown::{self, ClientParts, Stage, ORDER};
use caspar_ui::startup::StartupGuard;

/// What the fake server heard, and whether the client hung up.
#[derive(Default)]
struct Heard {
    lines: Vec<String>,
    closed: bool,
}

/// A CasparCG server that answers every command with an OK and the INFO
/// of one channel.
fn fake_server() -> (u16, Arc<Mutex<Heard>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let heard = Arc::new(Mutex::new(Heard::default()));
    let record = heard.clone();
    std::thread::spawn(move || {
        let Ok((socket, _)) = listener.accept() else {
            return;
        };
        let mut writer = socket.try_clone().unwrap();
        let mut reader = BufReader::new(socket);
        loop {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            let line = line.trim_end().to_string();
            let answer = match line.as_str() {
                "VERSION SERVER" => "201 VERSION OK\r\n2.4.0 Stable\r\n".to_string(),
                "INFO" => "200 INFO OK\r\n1 1080i5000 PLAYING\r\n\r\n".to_string(),
                _ => format!("202 {} OK\r\n", line.split(' ').next().unwrap_or("")),
            };
            record.lock().unwrap().lines.push(line);
            let _ = writer.write_all(answer.as_bytes());
        }
        record.lock().unwrap().closed = true;
    });
    (port, heard)
}

fn set(database: &Database, name: &str, value: &str) {
    database.update_configuration(&ConfigurationModel::new(0, name, value));
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn wait_until(what: &str, timeout: Duration, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + timeout;
    while !done() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A program that runs until it is killed.
fn sleeper() -> (String, Vec<String>) {
    if cfg!(windows) {
        (
            "ping".into(),
            vec!["-n".into(), "120".into(), "127.0.0.1".into()],
        )
    } else {
        ("sleep".into(), vec!["120".into()])
    }
}

// difference: ui/preview-s-decoders-programs-they-killed
#[test]
fn quitting_with_everything_running_leaves_nothing_behind() {
    let home = tempfile::tempdir().unwrap();
    // SAFETY of the test: this binary has one test, so nothing else reads
    // the environment while it is set.
    unsafe {
        std::env::set_var(
            if cfg!(windows) { "USERPROFILE" } else { "HOME" },
            home.path(),
        );
        // Windows takes the home folder from the profile, not %USERPROFILE%.
        std::env::set_var("CASPAR_TEST_HOME", home.path());
    }
    let client_dir = home.path().join(".CasparCG").join("Client");

    // ---- the running client -------------------------------------------------
    let (server_port, heard) = fake_server();
    let mut services = Services::start(&DatabaseSource::Memory).expect("database");
    let database = services.core.database.clone();
    database
        .insert_device(&DeviceModel::new(
            0,
            "Studio",
            "127.0.0.1",
            i32::from(server_port),
            "",
            "",
            "",
            "",
            "No",
            1,
            "1080i5000",
            0,
            0,
        ))
        .unwrap();
    services.core.refresh_devices();
    wait_until("the server to connect", Duration::from_secs(15), || {
        services
            .servers()
            .iter()
            .any(|s| s.name == "Studio" && s.connected)
    });

    // An item on air.
    let studio = services.core.devices.device_by_name("Studio").unwrap();
    studio.write("PLAY 1-10 \"AMB\"");
    wait_until("the play", Duration::from_secs(10), || {
        heard
            .lock()
            .unwrap()
            .lines
            .iter()
            .any(|l| l.starts_with("PLAY"))
    });

    // The sheet cache's web server, on localhost.
    let cache_port = free_port();
    set(&database, "SheetsHostCache", "true");
    set(&database, "SheetsHostCachePort", &cache_port.to_string());
    set(&database, "WebServerAddress", "127.0.0.1");
    let sheets = HostedSheets::new(Some(&services), false);
    wait_until("the cache server", Duration::from_secs(10), || {
        TcpStream::connect(("127.0.0.1", cache_port)).is_ok()
    });

    // The Live panel streaming channel 1.
    let mut media = MediaPanels::new(&Config::schema_defaults(), Some(&services), false);
    let entry = media
        .live
        .stream_entries()
        .into_iter()
        .find(|e| e.device_name == "Studio" && !e.key)
        .expect("a stream entry for the server");
    media.live.connect(&entry);
    wait_until(
        "the stream to be asked for",
        Duration::from_secs(10),
        || {
            heard
                .lock()
                .unwrap()
                .lines
                .iter()
                .any(|l| l.starts_with("ADD 1 STREAM"))
        },
    );

    // A Shell Command item still running, and a decoder of the port's own.
    let (program, arguments) = sleeper();
    let (effects, shell) = shell_command::run(&ShellRun {
        command_line: format!("{program} {}", arguments.join(" ")),
        program: program.clone(),
        arguments: arguments.clone(),
        working_directory: None,
        wait_seconds: None,
    });
    assert!(effects.is_empty(), "{effects:?}");
    let shell = shell.expect("left running");
    let decoder =
        TrackedChild::spawn(std::process::Command::new(&program).args(&arguments), false).unwrap();
    // A reader thread holding its program, never joined (as the preview's
    // decoders are).
    std::thread::spawn(move || {
        let mut decoder = decoder;
        let _ = decoder.wait();
    });
    assert!(child_process::running() >= 2);

    // Startup markers, and an auto-save copy the quit check has not cleared.
    let markers = StartupGuard::new(&client_dir);
    markers.begin();
    markers.started();
    assert!(markers.running_path().exists());
    let autosave_dir: PathBuf = client_dir.join("AutoSave");
    std::fs::create_dir_all(&autosave_dir).unwrap();
    let autosave = autosave_dir.join("Rundown-1.xml");
    std::fs::write(&autosave, "<items/>").unwrap();

    let before = heard.lock().unwrap().lines.len();

    // ---- quit ---------------------------------------------------------------
    let mut parts = ClientParts {
        media: Some(&mut media),
        sheets: Some(&sheets),
        services: Some(&mut services),
        markers: Some(markers.clone()),
    };
    let report = shutdown::run(&mut parts);

    let stages: Vec<Stage> = report.stages.iter().map(|(s, _)| *s).collect();
    assert_eq!(stages, ORDER);
    // The C++ client is gone within a moment of the close; a killed program
    // ends at once, and the managers' runtime gets half a second at most.
    assert!(
        report.total < Duration::from_secs(3),
        "quitting took {:?}: {:?}",
        report.total,
        report.stages
    );

    // The server heard the stream removed and nothing else: what is on air
    // stays on air. Then the connection closed.
    wait_until(
        "the server connection to close",
        Duration::from_secs(5),
        || heard.lock().unwrap().closed,
    );
    let after: Vec<String> = heard.lock().unwrap().lines[before..].to_vec();
    assert!(
        after.iter().all(|l| l.starts_with("REMOVE 1 STREAM")),
        "sent on quit: {after:?}"
    );
    assert_eq!(after.len(), 1, "sent on quit: {after:?}");

    // The web server's port is let go.
    wait_until("the cache server to stop", Duration::from_secs(5), || {
        TcpStream::connect(("127.0.0.1", cache_port)).is_err()
    });

    // Every task the managers' runtime ran ended on its own (item 355): the
    // connections, their event forwarders, the sheet resolver's timers,
    // OSC, GPI and the library. None was left for the runtime to cancel.
    assert_eq!(services.core.tasks_left_at_shutdown(), Some(0));

    // No program left running, the Shell Command's included.
    assert_eq!(child_process::running(), 0);
    drop(shell);

    // Closed normally; the auto-save copy is the quit check's, not ours.
    assert!(!markers.running_path().exists());
    assert!(!markers.starting_path().exists());
    assert!(autosave.exists());
}
