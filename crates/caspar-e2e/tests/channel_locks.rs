//! Item 217: channel locks on two servers, end to end.
//!
//! Two fake CasparCG servers, A and B, three channels each, reached over
//! real AMCP connections by the client core. Channels are locked per server,
//! on every server ("All") and for a time, through the core's
//! `DeviceManager`, as the Server Status panel's lock buttons do. Then items
//! aimed at locked and unlocked channels are fired from every place that can
//! fire one: the F-keys, a GPI pulse, OSC (an item's own address and a
//! trigger bank's), the Shotbox, an autoplay group and the panic double Esc.
//!
//! Each path goes through the parts the window uses: `OnAirHost` and
//! `Outside::core` for playout, `CoreRundownHost` for GPI and OSC delivery,
//! `remote::deliver` with the `RemoteTriggers` listening on the core's OSC
//! control port, `caspar_ops::Shotbox::fire` over `CoreDevices` and
//! `OnAirHost::execute_shot`, and `panic::panic_clear_all`.
//!
//! The steps are in `fixtures/channel_locks.scenario`; what the servers read
//! and what the client reported for each step (status bar lines and the log
//! panel's playout lines) is compared with `fixtures/channel_locks.transcript`.
//! That transcript was checked line by line against the C++ client at the
//! ORIGINAL_COMMIT pin: the scenario names the C++ code each step follows.
//! Regenerate it with `BLESS=1` after a deliberate change, then check the diff
//! against the C++ again.

use std::sync::Arc;
use std::time::Duration;

use caspar_core::{ClientCore, GpiUpdate};
use caspar_db::{ConfigurationModel, DeviceModel};
use caspar_onair::Event;
use caspar_ops::host::OpsEvent;
use caspar_ops::shotbox::{CommandFactory, ShotItem, ShotPlayout, Shotbox};
use caspar_rundown::{ActionSource, CommandRundown, Effect, ItemId, PlayoutType, TriggerBanks};
use caspar_ui::config::Config;
use caspar_ui::host::ops::CoreDevices;
use caspar_ui::menu::{self, Command as MenuCommand};
use caspar_ui::onair_host::{OnAirHost, Outside};
use caspar_ui::remote::{self, RemoteTriggers};
use caspar_ui::rundown_host::CoreRundownHost;
use caspar_ui::shell::Shell;
use caspar_ui::shortcuts::keys::KeySequence;
use caspar_ui::shortcuts::{Action, Effect as KeyEffect, KeyEvent, Keyboard, Situation};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

const SCENARIO: &str = include_str!("fixtures/channel_locks.scenario");
const TRANSCRIPT: &str = include_str!("fixtures/channel_locks.transcript");

/// Commands the client sends on its own (connection, library refresh).
const POLLING: [&str; 6] = ["VERSION", "INFO", "CLS", "TLS", "DATA LIST", "THUMBNAIL"];

/// How long a step is given to reach the servers.
const SETTLE: Duration = Duration::from_millis(300);

// ---------------------------------------------------------------------------
// The servers
// ---------------------------------------------------------------------------

fn reply(line: &str) -> String {
    let mut words = line.split_whitespace();
    let verb = words.next().unwrap_or("").to_uppercase();
    let rest = words.collect::<Vec<_>>().join(" ").to_uppercase();
    match verb.as_str() {
        "VERSION" => "201 VERSION OK\r\n2.3.3 LTS\r\n".into(),
        "INFO" if rest.is_empty() => "200 INFO OK\r\n\
                                      1 1080i5000 PLAYING\r\n\
                                      2 1080i5000 PLAYING\r\n\
                                      3 1080i5000 PLAYING\r\n\r\n"
            .into(),
        "INFO" => "201 INFO OK\r\n<channel/>\r\n".into(),
        "CLS" | "TLS" | "DATA" => format!("200 {verb} OK\r\n\r\n"),
        "THUMBNAIL" if rest.starts_with("LIST") => "200 THUMBNAIL LIST OK\r\n\r\n".into(),
        "THUMBNAIL" => "404 THUMBNAIL RETRIEVE ERROR\r\n".into(),
        "" => "202 EMPTY OK\r\n".into(),
        verb => format!("202 {verb} OK\r\n"),
    }
}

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

fn is_polling(line: &str) -> bool {
    let upper = line.to_uppercase();
    POLLING
        .iter()
        .any(|p| upper == *p || upper.starts_with(&format!("{p} ")))
}

// ---------------------------------------------------------------------------
// The rundown
// ---------------------------------------------------------------------------

/// A still: `label` on `server` channel `channel`, layer 10, GPI and remote
/// triggering allowed under the label in lower case.
fn still(server: &str, channel: i32, label: &str, bank: i32, duration: i32) -> String {
    format!(
        "<item><type>STILL</type><devicename>{server}</devicename><label>{label}</label>\
         <name>{label}</name><channel>{channel}</channel><videolayer>10</videolayer>\
         <delay>0</delay><duration>{duration}</duration><allowgpi>true</allowgpi>\
         <allowremotetriggering>true</allowremotetriggering>\
         <remotetriggerid>{id}</remotetriggerid><storyid></storyid>\
         <triggerbank>{bank}</triggerbank><transition>CUT</transition>\
         <transitionDuration>1</transitionDuration><tween>Linear</tween>\
         <direction>RIGHT</direction><useauto>false</useauto>\
         <triggeronnext>false</triggeronnext><autoplay>false</autoplay>\
         <autoloop>false</autoloop><autoloopdelay>5</autoloopdelay>\
         <color>Transparent</color></item>",
        id = label.to_lowercase().replace(' ', "-"),
    )
}

fn group(label: &str, auto_play: bool, items: &[String]) -> String {
    format!(
        "<item><type>GROUP</type><label>{label}</label><expanded>true</expanded>\
         <channel>1</channel><videolayer>10</videolayer><delay>0</delay>\
         <duration>0</duration><allowgpi>true</allowgpi>\
         <allowremotetriggering>false</allowremotetriggering>\
         <remotetriggerid></remotetriggerid><storyid></storyid>\
         <triggerbank>0</triggerbank><notes></notes><autoplay>{auto_play}</autoplay>\
         <loop>false</loop><autoloop>false</autoloop><autoloopdelay>5</autoloopdelay>\
         <color>Transparent</color><items>{}</items></item>",
        items.concat()
    )
}

/// Every channel of both servers at the top level, the same in a plain
/// group, and an autoplay group of stills that hand over after a second.
fn rundown_xml() -> String {
    let mut top = Vec::new();
    for server in ["A", "B"] {
        for channel in 1..=3 {
            // Bank 1 on A1, bank 2 on B1: a bank belongs to one row only
            // (TriggerBankRegistry), so a second row with bank 1 would lose it
            // when the rundown opens.
            let bank = match (server, channel) {
                ("A", 1) => 1,
                ("B", 1) => 2,
                _ => 0,
            };
            top.push(still(
                server,
                channel,
                &format!("{server}{channel}"),
                bank,
                0,
            ));
        }
    }
    let mut plain = Vec::new();
    for server in ["A", "B"] {
        for channel in 1..=3 {
            plain.push(still(
                server,
                channel,
                &format!("G {server}{channel}"),
                0,
                0,
            ));
        }
    }
    top.push(group("Every channel", false, &plain));
    top.push(group(
        "Chain",
        true,
        &[
            still("B", 1, "C B1", 0, 1000),
            still("A", 1, "C A1", 0, 1000),
            still("B", 2, "C B2", 0, 1000),
            still("B", 3, "C B3", 0, 1000),
            still("A", 3, "C A3", 0, 1000),
        ],
    ));
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<items>\
         <allowremotetriggering>true</allowremotetriggering>{}</items>",
        top.concat()
    )
}

// ---------------------------------------------------------------------------
// The client
// ---------------------------------------------------------------------------

fn playout_of(command: MenuCommand) -> Option<PlayoutType> {
    Some(match command {
        MenuCommand::Stop => PlayoutType::Stop,
        MenuCommand::Play => PlayoutType::Play,
        MenuCommand::Load => PlayoutType::Load,
        MenuCommand::Next => PlayoutType::Next,
        MenuCommand::Clear => PlayoutType::Clear,
        MenuCommand::ClearChannel => PlayoutType::ClearChannel,
        _ => return None,
    })
}

fn playout_named(name: &str) -> PlayoutType {
    match name {
        "play" => PlayoutType::Play,
        "stop" => PlayoutType::Stop,
        "load" => PlayoutType::Load,
        "next" => PlayoutType::Next,
        other => panic!("unknown action {other}"),
    }
}

/// The Shotbox's playout, as `HostedPanels::play` carries out
/// `OpsPlayout::Shot`: what was fired is kept, then played by the on-air
/// host.
#[derive(Default)]
struct Shots(Vec<(caspar_commands::rundown_xml::ItemData, PlayoutType)>);

impl ShotPlayout for Shots {
    fn execute(&mut self, item: &mut ShotItem, kind: PlayoutType) {
        let row = item
            .row
            .as_deref()
            .expect("the client's factory keeps a row");
        self.0.push((row.clone(), kind));
    }
}

struct Client {
    core: ClientCore,
    rundown: CommandRundown,
    on_air: OnAirHost,
    shell: Shell,
    keyboard: Keyboard,
    remote: RemoteTriggers,
    shotbox: Shotbox,
    osc: std::net::UdpSocket,
    osc_port: u16,
    preview: bool,
    started: std::time::Instant,
    /// The status bar lines and log panel lines of the current step.
    reported: Vec<String>,
}

impl Client {
    fn outside(&self) -> Outside {
        let mut outside = Outside::core(&self.core, None);
        outside.preview_redirect = self.preview;
        outside
    }

    fn report(&mut self, events: Vec<Event>) {
        for event in events {
            match event {
                Event::Rundown(Effect::Statusbar { message, .. }) => {
                    self.reported.push(format!("status| {message}"))
                }
                Event::Rundown(Effect::PlayoutAction {
                    action,
                    label,
                    device,
                    channel,
                    videolayer,
                }) => self.reported.push(format!(
                    "log| {action} | {label} | {device} {channel}-{videolayer}"
                )),
                _ => {}
            }
        }
    }

    fn item(&self, label: &str) -> ItemId {
        let tree = self.rundown.tree();
        tree.all()
            .into_iter()
            .find(|&id| tree.item(id).label == label)
            .unwrap_or_else(|| panic!("no row {label}"))
    }

    fn key(&mut self, name: &str) {
        let combo = KeySequence::from_portable(name).keys[0];
        let at = Situation {
            now_ms: self.started.elapsed().as_millis() as u64,
            ..Situation::default()
        };
        for effect in self.keyboard.key(KeyEvent::press(combo), at) {
            let KeyEffect::Run {
                action: Action::Command(command),
                ..
            } = effect
            else {
                panic!("{name}: unexpected {effect:?}");
            };
            let playout = playout_of(command).unwrap_or_else(|| panic!("{name} ran {command:?}"));
            let outside = self.outside();
            let events = self.on_air.execute(
                &mut self.rundown,
                &outside,
                playout,
                ActionSource::KeyPress,
                None,
                self.preview,
            );
            self.report(events);
        }
        let _ = self
            .keyboard
            .key(KeyEvent::release(combo), Situation::default());
    }

    /// The GPI box reported a pulse bound to `playout`: what
    /// `ShellGpi::pump` hands on (the binding of port to action is
    /// tests/gpi_shell.rs's), delivered as the window does.
    fn gpi(&mut self, playout: PlayoutType) {
        let updates = [GpiUpdate::Pulse { port: 1, playout }];
        let config: Config = self
            .core
            .database
            .get_all_configurations()
            .into_iter()
            .collect();
        let host = CoreRundownHost {
            core: &self.core,
            config: &config,
        };
        caspar_ui::gpi::ShellGpi::deliver(&updates, [&mut self.rundown], &host, self.preview);
    }

    fn send_osc(&self, address: &str, value: i32) {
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

    fn shot(&mut self, index: usize, playout: PlayoutType) {
        let mut shots = Shots::default();
        let mut ops = Vec::new();
        self.shotbox.fire(
            index,
            playout,
            self.preview,
            &CoreDevices(&self.core),
            &mut shots,
            &mut ops,
        );
        for event in ops {
            match event {
                OpsEvent::Status { text, .. } => self.reported.push(format!("status| {text}")),
                OpsEvent::PlayoutAction {
                    action,
                    label,
                    device,
                    channel,
                    layer,
                } => self.reported.push(format!(
                    "log| {action} | {label} | {device} {channel}-{layer}"
                )),
                _ => {}
            }
        }
        let outside = self.outside();
        for (row, kind) in shots.0 {
            let events = self.on_air.execute_shot(&row, kind, &outside);
            self.report(events);
        }
    }

    fn panic_esc(&mut self) {
        let now = self.started.elapsed().as_millis() as u64;
        caspar_ui::panic::panic_clear_all(&mut self.shell, now, &self.core);
        for message in self.shell.status.drain(..) {
            self.reported.push(format!("status| {}", message.text));
        }
    }

    /// One frame of the window: OSC controls reach the rundown, and what
    /// the rundown asked for is played.
    fn frame(&mut self) {
        let received = self.remote.take();
        if !received.is_empty() {
            let config: Config = self
                .core
                .database
                .get_all_configurations()
                .into_iter()
                .collect();
            let host = CoreRundownHost {
                core: &self.core,
                config: &config,
            };
            let situation = remote::Situation {
                host: &host,
                active: Some(0),
                preview_active: self.preview,
                mark_used_items: false,
            };
            for message in &received {
                remote::deliver(message, &mut [&mut self.rundown], &situation);
            }
        }
        let effects = self.rundown.take_effects();
        let outside = self.outside();
        let events = self.on_air.frame(&mut self.rundown, &outside, effects);
        self.report(events);
    }

    fn lock(&self, server: &str, channel: i32) {
        if server == "All" {
            self.core.devices.toggle_global_channel_lock(channel);
        } else {
            self.core.devices.toggle_channel_lock(server, channel);
        }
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

#[test]
fn locked_channels_are_skipped_on_every_path_as_in_the_cpp_client() {
    let server_runtime = tokio::runtime::Runtime::new().unwrap();
    let mut heard = Vec::new();
    let mut ports = Vec::new();
    for _ in 0..2 {
        let (tx, rx) = mpsc::unbounded_channel();
        let listener = server_runtime
            .block_on(TcpListener::bind("127.0.0.1:0"))
            .unwrap();
        ports.push(listener.local_addr().unwrap().port());
        server_runtime.spawn(serve(listener, tx));
        heard.push(rx);
    }

    let folder = tempfile::tempdir().unwrap();
    let database = caspar_db::Database::open(folder.path().join("Database.s3db")).unwrap();
    database.initialize().unwrap();
    for existing in database.get_devices() {
        database.delete_device(existing.id);
    }
    // B has preview channel 2, and channel 3 as its "Locked channel" in the
    // server settings: the C++ client shows that number in Settings and
    // never reads it when playing (`DeviceModel::getLockedChannel` has no
    // other caller), so it locks nothing.
    for (name, port, preview, locked) in [("A", ports[0], 0, 0), ("B", ports[1], 2, 3)] {
        database
            .insert_device(&DeviceModel::new(
                0,
                name,
                "127.0.0.1",
                i32::from(port),
                "",
                "",
                "",
                "",
                "No",
                3,
                "1080i5000,1080i5000,1080i5000",
                preview,
                locked,
            ))
            .unwrap();
    }
    let osc_port = free_udp_port();
    for (name, value) in [
        ("OscControlPort", osc_port.to_string()),
        ("OscMonitorPort", free_udp_port().to_string()),
        ("OscWebSocketPort", free_tcp_port().to_string()),
        ("EnableOscInputControl", "true".to_string()),
        ("DurationUnit", "Milliseconds".to_string()),
        ("DelayType", "Milliseconds".to_string()),
        ("PanicDoubleEsc", "true".to_string()),
    ] {
        database.update_configuration(&ConfigurationModel::new(0, name, &value));
    }

    let mut core = ClientCore::open(database).unwrap();
    core.start();
    let handle = core.handle().unwrap();
    let _runtime = handle.enter();

    let xml = rundown_xml();
    let mut rundown = CommandRundown::new(TriggerBanks::default());
    rundown.open_xml(&xml).expect("the rundown opens");
    for effect in rundown.take_effects() {
        if let Effect::AllowRemoteTriggering { enabled } = effect {
            rundown.set_allow_remote_triggering(enabled);
        }
    }
    rundown.take_effects();

    let mut remote = RemoteTriggers::new(Arc::clone(ClientCore::osc_registry()));
    remote.sync([&rundown]);

    // The Shotbox holds a copy of each top-level still, in rundown order.
    let mut shotbox = Shotbox::new();
    let stills: String = (0..6)
        .map(|i| {
            let server = if i < 3 { "A" } else { "B" };
            still(server, i % 3 + 1, &format!("S {server}{}", i % 3 + 1), 0, 0)
        })
        .collect();
    let counts = shotbox.add_from_rundown_xml(
        &format!("<items>{stills}</items>"),
        &CommandFactory::default(),
    );
    assert_eq!(shotbox.rows.len(), 6, "{counts:?}");

    let config: Config = core.database.get_all_configurations().into_iter().collect();
    let keyboard = Keyboard::new(&config, &menu::menu_bar());
    let shell = Shell::new(config, false);

    let mut client = Client {
        core,
        rundown,
        on_air: OnAirHost::with_registry(Arc::clone(ClientCore::osc_registry())),
        shell,
        keyboard,
        remote,
        shotbox,
        osc: std::net::UdpSocket::bind("127.0.0.1:0").unwrap(),
        osc_port,
        preview: false,
        started: std::time::Instant::now(),
        reported: Vec::new(),
    };

    wait_for("both servers", || {
        ["A", "B"].iter().all(|name| {
            client
                .core
                .devices
                .device_by_name(name)
                .is_some_and(|device| device.is_connected())
        })
    });
    std::thread::sleep(Duration::from_millis(500));
    for rx in &mut heard {
        while rx.try_recv().is_ok() {}
    }

    let mut transcript = Vec::new();
    for step in SCENARIO
        .lines()
        .map(|line| line.split('#').next().unwrap().trim())
        .filter(|line| !line.is_empty())
    {
        let words: Vec<&str> = step.split_whitespace().collect();
        let mut wait_ms = 0;
        match words[0] {
            "lock" => client.lock(words[1], words[2].parse().unwrap()),
            "timed" => client.core.devices.set_timed_channel_lock(
                words[1],
                words[2].parse().unwrap(),
                words[3].parse().unwrap(),
            ),
            "select" => {
                let label = step["select ".len()..].trim();
                let id = client.item(label);
                client.rundown.set_current(Some(id));
                client.rundown.take_effects();
            }
            "preview" => client.preview = words[1] == "on",
            "key" => client.key(words[1]),
            "gpi" => client.gpi(playout_named(words[1])),
            "osc" => client.send_osc(words[1], words[2].parse().unwrap()),
            "shot" => client.shot(words[1].parse().unwrap(), playout_named(words[2])),
            "panic" => client.panic_esc(),
            "wait" => wait_ms = words[1].parse().unwrap(),
            other => panic!("unknown step {other}"),
        }
        // Frames while the step settles; a wait moves the on-air clock on
        // in frames of 40 ms.
        let until = std::time::Instant::now() + SETTLE;
        while std::time::Instant::now() < until {
            client.frame();
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut waited = 0;
        while waited < wait_ms {
            client.on_air.advance(40);
            waited += 40;
            client.frame();
        }
        if wait_ms > 0 {
            std::thread::sleep(SETTLE);
            client.frame();
        }

        transcript.push(format!("== {step}"));
        for (name, rx) in ["A", "B"].iter().zip(heard.iter_mut()) {
            while let Ok(line) = rx.try_recv() {
                if !is_polling(&line) {
                    transcript.push(format!("{name}| {line}"));
                }
            }
        }
        transcript.append(&mut client.reported);
    }

    let got = transcript.join("\n") + "\n";
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/channel_locks.transcript"
    );
    if std::env::var_os("BLESS").is_some() {
        std::fs::write(path, &got).unwrap();
    } else if got != TRANSCRIPT {
        let out = std::env::temp_dir().join("channel_locks.rust.transcript");
        std::fs::write(&out, &got).unwrap();
        panic!(
            "the channel locks played otherwise than the transcript; diff {path} {}",
            out.display()
        );
    }

    client.core.shutdown();
}
