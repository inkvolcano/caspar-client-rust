//! The whole client core (`caspar_core::ClientCore`, with its own runtime,
//! the database, the device and library managers) against a server that
//! drops and comes back, on the original's real five-second retry. The test
//! thread stands in for the UI thread: every call it makes into the core
//! must come straight back, whatever the server is doing.

use std::sync::Arc;
use std::time::{Duration, Instant};

use caspar_amcp::connection::ConnectOptions;
use caspar_amcp::resolve::{SharedResolver, LOOKUP_BUDGET};
use caspar_core::interfaces::CasparDevice;
use caspar_core::{AmcpDevice, ClientCore};
use caspar_db::DeviceModel;
use caspar_resilience::{Behaviour, FakeServer, GREETING};

/// The longest a call from the UI thread may take. A sleeping thread on Windows
/// wakes up to 16 ms late and these calls are made hundreds of times, so there
/// it is the frame watchdog's limit.
const UI_CALL: Duration = Duration::from_millis(if cfg!(windows) { 50 } else { 20 });

fn quick<T>(what: &str, call: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let out = call();
    let took = started.elapsed();
    assert!(took < UI_CALL, "{what} took {took:?} on the UI thread");
    out
}

/// A call the window makes every frame, so made hundreds of times here. It
/// reads the database's file, and now and then the system lets one read wait:
/// one call in a hundred may pass the limit, but none may take as long as
/// waiting for the server would.
#[derive(Default)]
struct EveryFrame {
    calls: usize,
    slow: Vec<Duration>,
}

impl EveryFrame {
    fn call<T>(&mut self, what: &str, call: impl FnOnce() -> T) -> T {
        let started = Instant::now();
        let out = call();
        let took = started.elapsed();
        assert!(
            took < Duration::from_millis(250),
            "{what} took {took:?} on the UI thread"
        );
        self.calls += 1;
        if took >= UI_CALL {
            self.slow.push(took);
        }
        out
    }

    fn check(&self, what: &str) {
        assert!(
            self.slow.len() <= self.calls.div_ceil(100),
            "{} of {} calls of {what} passed {UI_CALL:?} on the UI thread: {:?}",
            self.slow.len(),
            self.calls,
            self.slow
        );
    }
}

fn wait_until(what: &str, limit: Duration, mut check: impl FnMut() -> bool) -> Duration {
    let started = Instant::now();
    while !check() {
        assert!(started.elapsed() < limit, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
    started.elapsed()
}

fn server_row(name: &str, address: &str, port: u16) -> DeviceModel {
    DeviceModel::new(
        0,
        name,
        address,
        i32::from(port),
        "",
        "",
        "",
        "",
        "No",
        0,
        "",
        0,
        0,
    )
}

#[test]
fn the_status_follows_a_drop_and_the_client_reconnects_five_seconds_later_and_reloads() {
    let network = tokio::runtime::Runtime::new().unwrap();
    let mut server = network.block_on(FakeServer::start(Behaviour::Answer));

    let folder = tempfile::tempdir().unwrap();
    let database = caspar_db::Database::open(folder.path().join("Database.s3db")).unwrap();
    database.initialize().unwrap();
    // A new database on Windows starts with the server "Localhost".
    for seeded in database.get_devices() {
        database.delete_device(seeded.id);
    }
    database
        .insert_device(&server_row("main", "127.0.0.1", server.port()))
        .unwrap();
    let mut core = ClientCore::open(database).unwrap();
    core.start();

    // Connected, asked for everything, and the status shows it.
    let mut connected_at = None;
    for expected in GREETING {
        let line = network
            .block_on(server.next_line(Duration::from_secs(5)))
            .expect("the greeting");
        assert_eq!((line.connection, line.text.as_str()), (1, expected));
        connected_at.get_or_insert(line.at);
    }
    let connected_at = connected_at.unwrap();
    wait_until(
        "the status to show the server",
        Duration::from_secs(5),
        || {
            core.servers()
                .first()
                .is_some_and(|s| s.connected && s.version == "2.4.0 Stable")
        },
    );
    network.block_on(server.served(1, Duration::from_secs(5)));

    // The server drops in the middle of the show.
    let dropped = Instant::now();
    let mut every_frame = EveryFrame::default();
    server.drop_connections();
    wait_until("the status to show it down", Duration::from_secs(1), || {
        !every_frame.call("servers()", || core.servers())[0].connected
    });
    let device = core.devices.device_by_name("main").unwrap();
    // A command for it goes nowhere and costs nothing.
    quick("a write while down", || device.write("PLAY 1-10 \"AMB\""));
    quick("resolve_ip_address", || device.resolve_ip_address());
    // Pressing Connect again does not start a second retry chain.
    for _ in 0..10 {
        quick("connect", || core.connect("main"));
    }

    // Back after the original's five seconds, not sooner, and it reloads
    // everything as on the first connection. The five seconds are the one
    // reconnect timer started with the attempt that connected (the drop
    // comes well within them), so they count from the connection.
    wait_until("the reconnect", Duration::from_secs(8), || {
        every_frame.call("servers()", || core.servers())[0].connected
    });
    let took = connected_at.elapsed();
    every_frame.check("servers()");
    assert!(
        took >= Duration::from_millis(4900) && took <= Duration::from_millis(6500),
        "reconnected {took:?} after connecting ({:?} after the drop)",
        dropped.elapsed()
    );
    for expected in GREETING {
        let line = network
            .block_on(server.next_line(Duration::from_secs(5)))
            .expect("the greeting again");
        assert_eq!((line.connection, line.text.as_str()), (2, expected));
    }
    assert_eq!(server.accepted(), 2, "one retry chain, one reconnect");
    assert!(network
        .block_on(server.next_line(Duration::from_millis(200)))
        .is_none());

    // And it plays again.
    quick("a write", || device.write("PLAY 1-10 \"AMB\""));
    let line = network
        .block_on(server.next_line(Duration::from_secs(2)))
        .unwrap();
    assert_eq!(
        (line.connection, line.text.as_str()),
        (2, "PLAY 1-10 \"AMB\"")
    );

    // The server restarts: the port is closed for a while, then back.
    server.stop();
    wait_until("the status to show it down", Duration::from_secs(1), || {
        !core.servers()[0].connected
    });
    std::thread::sleep(Duration::from_secs(3));
    network.block_on(server.restart());
    wait_until(
        "the reconnect after the restart",
        Duration::from_secs(8),
        || core.servers()[0].connected,
    );
    let line = network
        .block_on(server.wait_for("VERSION SERVER", Duration::from_secs(5)))
        .expect("reloaded after the restart");
    assert_eq!(line.connection, 3);

    core.shutdown();
}

// difference: core/amcpdevice-resolve-ip-address-never-blocks
#[test]
fn the_ui_thread_never_waits_on_dns() {
    let network = tokio::runtime::Runtime::new().unwrap();
    let _guard = network.enter();
    // A resolver whose DNS server stopped answering: each lookup hangs for
    // ten seconds.
    let hanging = SharedResolver::new(
        Arc::new(|_: &str| {
            std::thread::sleep(Duration::from_secs(10));
            None
        }),
        LOOKUP_BUDGET,
    );
    let device = AmcpDevice::spawn_with(
        "caspar-main.venue",
        5250,
        ConnectOptions::with_interval(Duration::from_millis(200)),
        hanging,
    );
    let took: Vec<Duration> = (0..5)
        .map(|_| {
            let started = Instant::now();
            assert_eq!(device.resolve_ip_address(), "");
            started.elapsed()
        })
        .collect();
    // The budget is kept, though a busy machine can wake one call up late;
    // none comes near the ten seconds of the lookup.
    let fastest = took.iter().min().unwrap();
    assert!(
        *fastest <= LOOKUP_BUDGET + Duration::from_millis(100),
        "resolve_ip_address took {took:?}"
    );
    assert!(
        took.iter().all(|t| *t < Duration::from_secs(3)),
        "resolve_ip_address took {took:?}"
    );
    // Connect and Disconnect while the lookup in the connection hangs too.
    quick("connect", || device.connect_device());
    quick("is_connected", || device.is_connected());
    quick("disconnect", || device.disconnect_device());
}
