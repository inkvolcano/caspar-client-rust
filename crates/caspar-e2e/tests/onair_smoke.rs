//! On-air smoke test: a show played with hotkeys, GPI and OSC, and every
//! AMCP command compared with what the C++ client sent for the same show.
//!
//! `fixtures/smoke.transcript` is a capture from the original client: the
//! whole application built from the checkout in `fixtures/smoke.ORIGINAL_COMMIT`,
//! started under Xvfb against a scripted CasparCG server, with
//! `fixtures/smoke.xml` open, and driven step by step through
//! `fixtures/smoke.scenario`: real key presses into its window, levels from
//! a GPI box on a pty, OSC messages on its control port
//! (`oracle/smoke/capture.py`). After each step the transcript lists the
//! commands the server read during it, without the polling ones (`VERSION`,
//! `INFO`, `CLS`, `TLS`, `DATA LIST`, `THUMBNAIL`), whose timing belongs to the
//! library refresh.
//!
//! Here the same steps go through the Rust client's own parts, as far as they
//! are its own today: `ClientCore` (database, servers over real AMCP
//! connections, OSC listeners on a UDP port), the hotkeys as the shell's
//! `Keyboard` reads them, `ShellGpi` over a GPI box speaking the serial
//! protocol, `RemoteTriggers` and `remote::deliver` for OSC, and the rundown
//! played by `caspar-onair`. The server is the same script's Rust twin. What
//! this test adds on its own is what the window will do once the shell plays
//! rundowns: hand a hotkey's command to the rundown as a playout type, move
//! the selection on Down and Home, and pump GPI and OSC once per frame. When
//! that lands in caspar-ui, `oracle/smoke/capture.py` runs the Rust binary
//! through the very same steps (see oracle/smoke/README.md).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use caspar_commands::Command;
use caspar_core::{ClientCore, GpiRuntime};
use caspar_db::{ConfigurationModel, DeviceModel};
use caspar_gpi::serial::{OpenFuture, SerialIo, SerialOpener};
use caspar_onair::{CoreEnv, CoreHost, OnAir};
use caspar_rundown::{ActionSource, CommandRundown, PlayoutType, Rundown, TriggerBanks};
use caspar_ui::config::Config;
use caspar_ui::gpi::ShellGpi;
use caspar_ui::menu::{self, Command as MenuCommand};
use caspar_ui::remote::{self, RemoteTriggers};
use caspar_ui::shortcuts::keys::{key, KeySequence};
use caspar_ui::shortcuts::{Action, Effect, KeyEvent, Keyboard, Situation};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, DuplexStream};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

/// A show: the rundown, the steps and what the C++ client sent.
struct Show {
    name: &'static str,
    rundown: &'static str,
    scenario: &'static str,
    transcript: &'static str,
}

const SMOKE: Show = Show {
    name: "smoke",
    rundown: include_str!("fixtures/smoke.xml"),
    scenario: include_str!("fixtures/smoke.scenario"),
    transcript: include_str!("fixtures/smoke.transcript"),
};

/// Autoplay, command and focus gateways, and groups under every playout key
/// (work item 221; `SHOW=gateways oracle/smoke/build.sh`).
const GATEWAYS: Show = Show {
    name: "gateways",
    rundown: include_str!("fixtures/gateways.xml"),
    scenario: include_str!("fixtures/gateways.scenario"),
    transcript: include_str!("fixtures/gateways.transcript"),
};

/// What the server answers on its own, at a time the rundown does not set.
const POLLING: [&str; 6] = ["VERSION", "INFO", "CLS", "TLS", "DATA LIST", "THUMBNAIL"];

/// How long a step is given to reach the server. Every command in the show
/// is sent at once or after a zero-length timer.
const SETTLE: Duration = Duration::from_millis(300);

fn is_polling(line: &str) -> bool {
    let upper = line.to_uppercase();
    POLLING
        .iter()
        .any(|p| upper == *p || upper.starts_with(&format!("{p} ")))
}

// ---------------------------------------------------------------------------
// The server
// ---------------------------------------------------------------------------

/// `oracle/smoke/fake_server.py` in Rust: one 1080i5000 channel, two clips,
/// one template; everything else acknowledged.
fn reply(line: &str) -> String {
    let mut words = line.split_whitespace();
    let verb = words.next().unwrap_or("").to_uppercase();
    let rest = words.collect::<Vec<_>>().join(" ").to_uppercase();
    match verb.as_str() {
        "VERSION" => "201 VERSION OK\r\n2.3.3 LTS\r\n".into(),
        "INFO" if rest.is_empty() => "200 INFO OK\r\n1 1080i5000 PLAYING\r\n\r\n".into(),
        "INFO" => "201 INFO OK\r\n<channel/>\r\n".into(),
        "CLS" => "200 CLS OK\r\n\
                  \"AMB\"  MOVIE  6445960 20170413094041 268 1/25\r\n\
                  \"CG1080I50\"  STILL  6159792 20170413094041 0 0/1\r\n\r\n"
            .into(),
        "TLS" => "200 TLS OK\r\n\"CASPAR_TEXT\"  6159792 20170413094041 HTML\r\n\r\n".into(),
        "DATA" if rest.starts_with("LIST") => "200 DATA LIST OK\r\n\r\n".into(),
        "THUMBNAIL" if rest.starts_with("LIST") => "200 THUMBNAIL LIST OK\r\n\r\n".into(),
        "THUMBNAIL" => "404 THUMBNAIL RETRIEVE ERROR\r\n".into(),
        "" => "202 EMPTY OK\r\n".into(),
        verb => format!("202 {verb} OK\r\n"),
    }
}

/// Every connection the client makes; every line it writes, in order.
async fn serve(listener: TcpListener, heard: mpsc::UnboundedSender<String>) {
    while let Ok((socket, _)) = listener.accept().await {
        let heard = heard.clone();
        tokio::spawn(async move {
            let (reader, mut writer) = socket.into_split();
            let mut lines = BufReader::new(reader).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let answer = reply(&line);
                if heard.send(line).is_err() || writer.write_all(answer.as_bytes()).await.is_err() {
                    return;
                }
            }
        });
    }
}

// ---------------------------------------------------------------------------
// The GPI box
// ---------------------------------------------------------------------------

/// The serial GPI box of `oracle/gpi`: answers the handshake (8 inputs,
/// 4 outputs) and keep-alives, and reports the levels the test gives it.
#[derive(Clone, Default)]
struct GpiBox {
    levels: Arc<Mutex<Option<mpsc::UnboundedSender<[u8; 2]>>>>,
}

impl GpiBox {
    fn send(&self, two: &str) {
        let bytes = two.as_bytes();
        let sender = self.levels.lock().unwrap();
        sender
            .as_ref()
            .expect("the client has opened the GPI port")
            .send([bytes[0], bytes[1]])
            .unwrap();
    }

    fn is_open(&self) -> bool {
        self.levels.lock().unwrap().is_some()
    }

    async fn run(mut port: DuplexStream, mut levels: mpsc::UnboundedReceiver<[u8; 2]>) {
        let mut frame = [0u8; 4];
        let mut have = 0;
        loop {
            tokio::select! {
                read = port.read(&mut frame[have..]) => {
                    let Ok(n) = read else { return };
                    if n == 0 {
                        return;
                    }
                    have += n;
                    if have < 4 {
                        continue;
                    }
                    have = 0;
                    let answer: &[u8] = match &frame[..2] {
                        b"a?" => b"a!\r\n",
                        b"i?" => b"i8\r\n",
                        b"o?" => b"o4\r\n",
                        _ => continue,
                    };
                    if port.write_all(answer).await.is_err() {
                        return;
                    }
                }
                Some(two) = levels.recv() => {
                    if port.write_all(&[two[0], two[1], b'\r', b'\n']).await.is_err() {
                        return;
                    }
                }
            }
        }
    }
}

impl SerialOpener for GpiBox {
    fn open<'a>(&'a self, _port: &'a str, _baud_rate: u32) -> OpenFuture<'a> {
        Box::pin(async move {
            let (client, device) = tokio::io::duplex(256);
            let (sender, receiver) = mpsc::unbounded_channel();
            *self.levels.lock().unwrap() = Some(sender);
            tokio::spawn(GpiBox::run(device, receiver));
            Ok(Box::new(client) as Box<dyn SerialIo>)
        })
    }
}

// ---------------------------------------------------------------------------
// What the window does
// ---------------------------------------------------------------------------

/// The rundown commands behind the hotkeys and the Rundown menu
/// (`MainWindow`'s playout actions, `RundownTreeWidget::executeCommand`).
fn playout_of(command: MenuCommand) -> Option<PlayoutType> {
    Some(match command {
        MenuCommand::Stop => PlayoutType::Stop,
        MenuCommand::Play => PlayoutType::Play,
        MenuCommand::PlayNow => PlayoutType::PlayNow,
        MenuCommand::Load => PlayoutType::Load,
        MenuCommand::PauseResume => PlayoutType::PauseResume,
        MenuCommand::Next => PlayoutType::Next,
        MenuCommand::Update => PlayoutType::Update,
        MenuCommand::Invoke => PlayoutType::Invoke,
        MenuCommand::Preview => PlayoutType::Preview,
        MenuCommand::Clear => PlayoutType::Clear,
        MenuCommand::ClearVideoLayer => PlayoutType::ClearVideoLayer,
        MenuCommand::ClearChannel => PlayoutType::ClearChannel,
        _ => return None,
    })
}

struct Client {
    core: ClientCore,
    on_air: OnAir<Command>,
    keyboard: Keyboard,
    gpi: ShellGpi,
    gpi_box: GpiBox,
    remote: RemoteTriggers,
    osc: std::net::UdpSocket,
    osc_port: u16,
    started: std::time::Instant,
}

impl Client {
    fn key(&mut self, name: &str) {
        let combo = KeySequence::from_portable(name).keys[0];
        let at = Situation {
            now_ms: self.started.elapsed().as_millis() as u64,
            ..Situation::default()
        };
        for effect in self.keyboard.key(KeyEvent::press(combo), at) {
            match effect {
                Effect::Run {
                    action: Action::Command(command),
                    ..
                } => {
                    let playout = playout_of(command)
                        .unwrap_or_else(|| panic!("{name} ran {command:?}, not a playout"));
                    self.on_air
                        .execute(playout, ActionSource::KeyPress, None, false);
                }
                // The rundown tree has the focus: QTreeView moves the current
                // row.
                Effect::ToWidget(combo) => match combo.key {
                    key::DOWN => self.on_air.edit(|r| r.select_item_below()),
                    key::UP => self.on_air.edit(|r| r.select_item_above()),
                    key::HOME => self.on_air.edit(|r| r.select_edge_item(false)),
                    key::END => self.on_air.edit(|r| r.select_edge_item(true)),
                    other => panic!("{name}: the tree has no use for key {other:#x}"),
                },
                other => panic!("{name}: unexpected {other:?}"),
            }
        }
        let _ = self
            .keyboard
            .key(KeyEvent::release(combo), Situation::default());
    }

    /// One frame of the window: GPI pulses and OSC controls reach the rundown.
    fn frame(&mut self) {
        let updates = self.gpi.pump();
        let received = self.remote.take();
        self.on_air.act(|player, host, env, now| {
            ShellGpi::deliver(&updates, [player.rundown_mut()], host, false);
            for message in &received {
                let mut rundowns: [&mut Rundown<Command>; 1] = [player.rundown_mut()];
                remote::deliver(
                    message,
                    &mut rundowns,
                    &remote::Situation {
                        host,
                        active: Some(0),
                        preview_active: false,
                        mark_used_items: false,
                    },
                );
            }
            player.settle(host, env, now)
        });
    }

    fn osc(&self, address: &str, value: i32) {
        fn pad(bytes: &mut Vec<u8>) {
            bytes.push(0);
            while !bytes.len().is_multiple_of(4) {
                bytes.push(0);
            }
        }
        let mut packet = address.as_bytes().to_vec();
        pad(&mut packet);
        packet.extend_from_slice(b",i");
        pad(&mut packet);
        packet.extend_from_slice(&value.to_be_bytes());
        self.osc
            .send_to(&packet, ("127.0.0.1", self.osc_port))
            .unwrap();
    }
}

fn free_udp_port() -> u16 {
    std::net::UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn free_tcp_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while !ready() {
        assert!(
            std::time::Instant::now() < deadline,
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

// ---------------------------------------------------------------------------
// The show
// ---------------------------------------------------------------------------

#[test]
fn the_show_sends_what_the_cpp_client_sends() {
    play(&SMOKE);
}

#[test]
fn gateways_and_groups_send_what_the_cpp_client_sends() {
    play(&GATEWAYS);
}

fn play(show: &Show) {
    // The server, on its own runtime as a separate machine would be.
    let server_runtime = tokio::runtime::Runtime::new().unwrap();
    let (heard_tx, mut heard) = mpsc::unbounded_channel();
    let amcp_port = {
        let listener = server_runtime
            .block_on(TcpListener::bind("127.0.0.1:0"))
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        server_runtime.spawn(serve(listener, heard_tx));
        port
    };

    // The database, as capture.py sets it up for the C++ client.
    let folder = tempfile::tempdir().unwrap();
    let database = caspar_db::Database::open(folder.path().join("Database.s3db")).unwrap();
    database.initialize().unwrap();
    for existing in database.get_devices() {
        database.delete_device(existing.id);
    }
    database
        .insert_device(&DeviceModel::new(
            0,
            "Server",
            "127.0.0.1",
            i32::from(amcp_port),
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
    let osc_port = free_udp_port();
    for (name, value) in [
        ("GpiSerialPort", "smoke-box".to_string()),
        ("GpiBaudRate", "115200".to_string()),
        ("OscControlPort", osc_port.to_string()),
        ("OscMonitorPort", free_udp_port().to_string()),
        ("OscWebSocketPort", free_tcp_port().to_string()),
        ("EnableOscInputControl", "true".to_string()),
    ] {
        database.update_configuration(&ConfigurationModel::new(0, name, &value));
    }

    // The client: what main.rs starts, then the rundown file opened.
    let mut core = ClientCore::open(database).unwrap();
    core.start();
    let handle = core.handle().unwrap();
    let _runtime = handle.enter();

    let gpi_box = GpiBox::default();
    let gpi = ShellGpi::new(GpiRuntime::start(
        &handle,
        core.database.clone(),
        Arc::new(gpi_box.clone()),
    ));

    let mut rundown = CommandRundown::new(TriggerBanks::default());
    rundown
        .open_xml(show.rundown)
        .expect("the show's rundown opens");
    // The window checks the rundown's Allow Remote Triggering action as the
    // file says (`RundownWidget::openRundown`); the rest is for the panels.
    for effect in rundown.take_effects() {
        if let caspar_rundown::Effect::AllowRemoteTriggering { enabled } = effect {
            rundown.set_allow_remote_triggering(enabled);
        }
    }
    // The tree selects its first row when a rundown opens.
    let first = rundown.tree().top_level()[0];
    rundown.set_current(Some(first));
    rundown.take_effects();

    let mut remote = RemoteTriggers::new(Arc::clone(ClientCore::osc_registry()));
    remote.sync([&rundown]);

    let env = CoreEnv::new(core.database.clone(), core.devices.clone());
    let host = CoreHost::new(env.clone(), core.events.clone());
    let (on_air, _events) = OnAir::spawn(rundown, Arc::new(env), Arc::new(host));

    let config: Config = core.database.get_all_configurations().into_iter().collect();
    let keyboard = Keyboard::new(&config, &menu::menu_bar());

    let mut client = Client {
        core,
        on_air,
        keyboard,
        gpi,
        gpi_box,
        remote,
        osc: std::net::UdpSocket::bind("127.0.0.1:0").unwrap(),
        osc_port,
        started: std::time::Instant::now(),
    };

    wait_for("the server connection", || {
        client
            .core
            .devices
            .device_by_name("Server")
            .is_some_and(|device| device.is_connected())
    });
    wait_for("the GPI box", || {
        client.frame();
        client.gpi_box.is_open() && client.gpi.is_connected()
    });
    std::thread::sleep(Duration::from_millis(500));
    while heard.try_recv().is_ok() {}

    // The steps.
    let mut transcript = Vec::new();
    for step in show
        .scenario
        .lines()
        .map(|line| line.split('#').next().unwrap().trim())
        .filter(|line| !line.is_empty())
    {
        let (verb, argument) = step.split_once(' ').unwrap_or((step, ""));
        match verb {
            "key" => client.key(argument),
            "wait" => {
                let until =
                    std::time::Instant::now() + Duration::from_millis(argument.parse().unwrap());
                while std::time::Instant::now() < until {
                    client.frame();
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            "gpi" => client.gpi_box.send(argument),
            "osc" => {
                let (address, value) = argument.split_once(' ').unwrap();
                client.osc(address, value.parse().unwrap());
            }
            other => panic!("unknown step {other}"),
        }
        // Frames while the step settles.
        let until = std::time::Instant::now() + SETTLE;
        while std::time::Instant::now() < until {
            client.frame();
            std::thread::sleep(Duration::from_millis(5));
        }
        transcript.push(format!("== {step}"));
        while let Ok(line) = heard.try_recv() {
            if !is_polling(&line) {
                transcript.push(line);
            }
        }
    }

    let got = transcript.join("\n") + "\n";
    if got != show.transcript {
        let path = std::env::temp_dir().join(format!("{}.rust.transcript", show.name));
        std::fs::write(&path, &got).unwrap();
        panic!(
            "the Rust client sent other commands than the C++ client; \
             diff crates/caspar-e2e/tests/fixtures/{}.transcript {}",
            show.name,
            path.display()
        );
    }

    drop(client.on_air);
    client.core.shutdown();
}
