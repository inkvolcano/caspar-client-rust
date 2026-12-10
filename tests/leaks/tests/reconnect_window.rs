//! A server taken off line and back from Server Status, a thousand times,
//! in the real window: each time the client disconnects, connects again,
//! asks for everything (`VERSION`, `INFO`, `CLS`, `TLS`, `DATA LIST`,
//! `THUMBNAIL LIST`), reloads the library and redraws its panels. The fake
//! server (`tests/resilience`) answers as a real one does.

use std::time::{Duration, Instant};

use caspar_leaks::window::Window;
use caspar_leaks::{cycle, cycles, Limits, Scenario};
use caspar_resilience::{Behaviour, FakeServer, GREETING};

struct Reconnect {
    network: tokio::runtime::Runtime,
    server: FakeServer,
    window: Window,
}

impl Reconnect {
    fn connected(&mut self) -> bool {
        let services = self.window.app().services().expect("the client runs");
        services.servers()[0].connected
    }

    fn wait(&mut self, n: usize, connected: bool) {
        let started = Instant::now();
        loop {
            self.window.frames(1);
            if self.connected() == connected {
                return;
            }
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "cycle {n}: still {}connected",
                if connected { "not " } else { "" }
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

impl Scenario for Reconnect {
    fn cycle(&mut self, n: usize) {
        let services = self.window.app().services().expect("the client runs");
        services.disconnect("main");
        self.wait(n, false);
        let services = self.window.app().services().expect("the client runs");
        services.connect("main");
        self.wait(n, true);
        // Everything asked for on connect has been answered.
        let last = GREETING[GREETING.len() - 1];
        let line = self
            .network
            .block_on(self.server.wait_for(last, Duration::from_secs(10)));
        assert!(
            line.is_some(),
            "cycle {n}: the client did not ask for {last}"
        );
        self.window.frames(2);
        // The fake server's own record of what it read is the test's, not
        // the client's.
        self.server.drain();
    }

    fn settle(&mut self) -> Option<usize> {
        self.window.frames(2);
        self.server.drain();
        Some(self.window.textures())
    }
}

#[test]
fn reconnecting_a_server_gives_everything_back() {
    let network = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let server = network.block_on(FakeServer::start(Behaviour::Answer));
    let window = Window::open_with_servers(&[("main", server.port())]);
    let mut scenario = Reconnect {
        network,
        server,
        window,
    };
    scenario.wait(0, true);
    let report = cycle(
        "window-server-reconnect",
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
