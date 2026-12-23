//! The server drops the connection a thousand times and the client
//! reconnects on its own each time (`caspar_core::AmcpDevice`, the server
//! connection the client makes for every server, on a 20 ms retry rather
//! than the original's five seconds so the run is short). After each
//! reconnect a command goes through, and the connection's events are read
//! as the device manager reads them.

use std::sync::Arc;
use std::time::{Duration, Instant};

use caspar_amcp::connection::ConnectOptions;
use caspar_amcp::resolve::SharedResolver;
use caspar_core::bus::Subscription;
use caspar_core::interfaces::CasparDevice;
use caspar_core::AmcpDevice;
use caspar_leaks::{cycle, cycles, Limits, Scenario};
use caspar_resilience::{Behaviour, FakeServer};

struct Drops {
    runtime: tokio::runtime::Runtime,
    server: FakeServer,
    device: Arc<AmcpDevice>,
    events: Subscription<caspar_amcp::DeviceEvent>,
}

impl Drops {
    /// Until the client is on the server's `connections`th connection. The
    /// moment without one is not looked for: it lasts 20 ms, and a busy
    /// machine can sleep through it.
    fn wait(&mut self, n: usize, connections: usize) {
        let started = Instant::now();
        while self.server.accepted() < connections || !self.device.is_connected() {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "cycle {n}: not connected, {} of {connections} connections",
                self.server.accepted()
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

impl Scenario for Drops {
    fn cycle(&mut self, n: usize) {
        let accepted = self.server.accepted();
        // One the server has not in hand yet would not be dropped.
        self.runtime
            .block_on(self.server.served(accepted, Duration::from_secs(10)));
        self.server.drop_connections();
        self.wait(n, accepted + 1);
        let command = format!("PLAY 1-10 \"CLIP{}\"", n % 7);
        self.device.write(&command);
        let line = self
            .runtime
            .block_on(self.server.wait_for(&command, Duration::from_secs(10)));
        assert!(line.is_some(), "cycle {n}: {command} did not arrive");
        self.server.drain();
        self.events.drain();
    }
}

#[test]
fn a_server_that_keeps_dropping_costs_nothing() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let server = runtime.block_on(FakeServer::start(Behaviour::Answer));
    let device = {
        let _guard = runtime.enter();
        AmcpDevice::spawn_with(
            "127.0.0.1",
            i32::from(server.port()),
            ConnectOptions::with_interval(Duration::from_millis(20)),
            SharedResolver::default(),
        )
    };
    let events = device.subscribe();
    device.connect_device();
    let mut scenario = Drops {
        runtime,
        server,
        device,
        events,
    };
    scenario.wait(0, 1);
    let report = cycle(
        "server-drops-reconnect",
        cycles(),
        Limits::default(),
        &mut scenario,
    );
    // Every cycle really was a new connection.
    let accepted = scenario.server.accepted();
    assert!(
        accepted > report.cycles + caspar_leaks::warm_up(report.cycles),
        "{accepted} connections for {} cycles",
        report.cycles
    );
}
