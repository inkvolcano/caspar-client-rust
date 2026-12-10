//! Device management end to end against a fake AMCP server: a server written
//! to the database is connected by the running core, shows as connected,
//! answers VERSION and INFO into the database, can be disconnected and
//! connected again, and Test Connection reports as the original does.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use caspar_core::client::{open_database, DatabaseSource};
use caspar_core::connection_test::success_text;
use caspar_core::deps::DeviceModel;
use caspar_core::events::{Event, RefreshLibraryEvent};
use caspar_core::{ClientCore, ConnectionTest, TestOutcome};

/// A server that answers VERSION and INFO and reports every line it reads.
struct FakeServer {
    port: i32,
    lines: mpsc::Receiver<String>,
    connections: mpsc::Receiver<()>,
}

impl FakeServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = i32::from(listener.local_addr().unwrap().port());
        let (line_tx, lines) = mpsc::channel();
        let (conn_tx, connections) = mpsc::channel();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { return };
                let _ = conn_tx.send(());
                let line_tx = line_tx.clone();
                thread::spawn(move || serve(stream, line_tx));
            }
        });
        Self {
            port,
            lines,
            connections,
        }
    }

    fn wait_connection(&self) {
        self.connections
            .recv_timeout(Duration::from_secs(10))
            .expect("the client to connect");
    }

    fn wait_line(&self, expected: &str) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = self
                .lines
                .recv_timeout(left)
                .unwrap_or_else(|_| panic!("the client to send {expected}"));
            if line == expected {
                return;
            }
        }
    }
}

fn serve(stream: TcpStream, lines: mpsc::Sender<String>) {
    let mut writer = stream.try_clone().unwrap();
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let Ok(line) = line else { return };
        let reply: &[u8] = match line.as_str() {
            "VERSION SERVER" => b"201 VERSION OK\r\n2.4.0 Stable\r\n",
            "INFO" => b"200 INFO OK\r\n1 1080i5000 PLAYING\r\n2 720p5000 PLAYING\r\n\r\n",
            "CLS" => b"200 CLS OK\r\n\r\n",
            "TLS" => b"200 TLS OK\r\n\r\n",
            "DATA LIST" => b"200 DATA LIST OK\r\n\r\n",
            "THUMBNAIL LIST" => b"200 THUMBNAIL LIST OK\r\n\r\n",
            _ => b"400 ERROR\r\n",
        };
        let _ = lines.send(line);
        if writer.write_all(reply).is_err() {
            return;
        }
    }
}

fn until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(20));
    }
}

fn model(name: &str, address: &str, port: i32) -> DeviceModel {
    DeviceModel::new(0, name, address, port, "", "", "", "", "No", 0, "", 0, 0)
}

/// A core over a new in-memory database with no servers in Settings. A new
/// database on Windows comes with a "Localhost" server (127.0.0.1:5250), as
/// the C++ client's did, so it is removed here: these tests decide which
/// servers exist. `real_crates.rs` checks that the seed is there.
fn core() -> ClientCore {
    let core = ClientCore::open(open_database(&DatabaseSource::Memory).unwrap()).unwrap();
    for device in core.database.get_devices() {
        core.database.delete_device(device.id);
    }
    assert!(core.database.get_devices().is_empty());
    core
}

#[test]
fn a_listed_server_connects_reports_and_shows_as_connected() {
    let server = FakeServer::start();
    let mut core = core();
    core.database
        .insert_device(&model("Local", "127.0.0.1", server.port))
        .unwrap();

    assert!(core.servers().is_empty(), "nothing before start");
    core.start();
    server.wait_connection();

    until("the server to show as connected", || {
        core.servers().first().is_some_and(|s| s.connected)
    });
    // What it reported lands in the database the panel reads.
    until("the version and channels", || {
        let s = &core.servers()[0];
        s.version == "2.4.0 Stable" && s.channels == 2
    });
    let state = &core.servers()[0];
    assert_eq!(state.name, "Local");
    assert_eq!(state.address, "127.0.0.1");
    assert_eq!(state.port, server.port);
    assert!(!state.shadow);

    core.disconnect("Local");
    until("the server to show as disconnected", || {
        !core.servers()[0].connected
    });

    core.connect("Local");
    server.wait_connection();
    until("the server to show as connected again", || {
        core.servers()[0].connected
    });

    core.shutdown();
}

#[test]
fn a_server_added_later_is_picked_up_by_a_library_refresh_and_a_removed_one_dropped() {
    let server = FakeServer::start();
    let mut core = core();
    // A new database on Windows starts with a "Localhost" server, as the
    // original's did; this test is about servers added later.
    for device in core.database.get_devices() {
        core.database.delete_device(device.id);
    }
    core.start();
    assert!(core.servers().is_empty());

    // What Settings does after adding: write it, then ask for a refresh.
    core.database
        .insert_device(&model("Added", "127.0.0.1", server.port))
        .unwrap();
    core.events.fire(RefreshLibraryEvent::new(0));
    server.wait_connection();
    server.wait_line("VERSION SERVER");
    until("the added server to connect", || {
        core.servers().first().is_some_and(|s| s.connected)
    });

    // And after removing.
    let mut status = core.subscribe_statusbar();
    let id = core.database.get_device_by_name("Added").id;
    core.database.delete_device(id);
    core.events.fire(RefreshLibraryEvent::new(0));
    until("the removed server to go", || {
        core.devices.device_by_name("Added").is_none()
    });
    assert!(core.servers().is_empty());
    // A refresh with no servers says nothing in the status bar.
    thread::sleep(Duration::from_millis(100));
    assert!(status
        .drain()
        .iter()
        .all(|e| !matches!(e, Event::Statusbar(s) if s.message == "Refreshing library...")));

    core.shutdown();
}

#[test]
fn test_connection_reports_success_with_the_original_text() {
    let server = FakeServer::start();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let outcome = runtime.block_on(async {
        let test = ConnectionTest::start("127.0.0.1", &server.port.to_string());
        tokio::time::timeout(Duration::from_secs(10), test.outcome())
            .await
            .expect("an outcome")
    });
    assert_eq!(
        outcome,
        TestOutcome::Connected(success_text("127.0.0.1", server.port))
    );
    assert_eq!(
        success_text("127.0.0.1", 5250),
        "Successfully connected to CasparCG server: 127.0.0.1:5250"
    );
}

#[test]
fn test_connection_to_nothing_says_nothing_and_keeps_trying() {
    // A port nothing listens on. The original's socket fails without a
    // connectionStateChanged, so no box comes up; the device keeps retrying
    // every five seconds for as long as the dialog holds it.
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let mut test = {
        let _guard = runtime.enter();
        ConnectionTest::start("127.0.0.1", &port.to_string())
    };
    let deadline = Instant::now() + Duration::from_millis(500);
    while Instant::now() < deadline {
        assert_eq!(test.poll(), None);
        thread::sleep(Duration::from_millis(20));
    }
    drop(test);
}

#[test]
fn test_connection_polls_from_a_frame_loop() {
    let server = FakeServer::start();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let mut test = {
        let _guard = runtime.enter();
        ConnectionTest::start("127.0.0.1", &server.port.to_string())
    };
    let mut outcome = None;
    until("an outcome", || {
        outcome = test.poll();
        outcome.is_some()
    });
    assert!(matches!(outcome, Some(TestOutcome::Connected(_))));
    // Given once.
    assert_eq!(test.poll(), None);
}
