//! Item 301: renaming, deleting and re-adding a server that open rundowns
//! use, end to end on two fake servers.
//!
//! Server S1 listens on 127.0.0.1 and S2 on 127.0.0.2. Settings holds "A"
//! (S1) and "B" (S2); the rundown has items on A, on B and on C, a name no
//! server has yet. Settings changes are made as the Settings dialog makes
//! them: the database row written, then `RefreshLibraryEvent`, which runs
//! `DeviceManager::refresh` on the library's task (`removeDevice`,
//! `deviceItemDoubleClicked` and `DeviceDialog` in SettingsDialog.cpp do the
//! same). Each step then plays items as F2 does and records what each
//! server connection read, what the client reported, and which rows show
//! the "disconnected" icon, worked out as the window does each frame
//! (`app.rs`: a row's server is connected when a server of its name is).
//!
//! The transcript, `fixtures/server_rename.transcript`, was checked line by
//! line against the C++ client at the ORIGINAL_COMMIT pin by reading the
//! code each step names in `fixtures/server_rename.scenario`. The rules it
//! rests on, all in `DeviceManager::refresh`:
//!
//! - a connected server is dropped only when no server in Settings has its
//!   *address*; its name is not looked at;
//! - a server is connected when no connected server has its *name*.
//!
//! So a renamed server keeps its old connection under the old name until the
//! client restarts, and gets a second connection under the new name; items
//! still naming the old server go on playing on it. A deleted server is
//! disconnected and items naming it send nothing and say nothing
//! (`getDeviceByName` is null in every item widget's `executePlay`). A
//! server added under a deleted one's name is a new connection, and the
//! items naming it play there. `BLESS=1` rewrites the transcript.
#![cfg(not(target_os = "macos"))] // 127.0.0.2 is not a loopback address on macOS.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use caspar_core::events::RefreshLibraryEvent;
use caspar_core::ClientCore;
use caspar_db::{ConfigurationModel, DeviceModel};
use caspar_onair::Event;
use caspar_rundown::{ActionSource, CommandRundown, Effect, ItemId, PlayoutType, TriggerBanks};
use caspar_ui::onair_host::{OnAirHost, Outside};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

const SCENARIO: &str = include_str!("fixtures/server_rename.scenario");
const TRANSCRIPT: &str = include_str!("fixtures/server_rename.transcript");

/// Commands the client sends on its own (connection, library refresh).
const POLLING: [&str; 6] = ["VERSION", "INFO", "CLS", "TLS", "DATA LIST", "THUMBNAIL"];

const SETTLE: Duration = Duration::from_millis(400);

fn reply(line: &str) -> String {
    let mut words = line.split_whitespace();
    let verb = words.next().unwrap_or("").to_uppercase();
    let rest = words.collect::<Vec<_>>().join(" ").to_uppercase();
    match verb.as_str() {
        "VERSION" => "201 VERSION OK\r\n2.3.3 LTS\r\n".into(),
        "INFO" if rest.is_empty() => "200 INFO OK\r\n1 1080i5000 PLAYING\r\n\r\n".into(),
        "INFO" => "201 INFO OK\r\n<channel/>\r\n".into(),
        "CLS" | "TLS" | "DATA" => format!("200 {verb} OK\r\n\r\n"),
        "THUMBNAIL" if rest.starts_with("LIST") => "200 THUMBNAIL LIST OK\r\n\r\n".into(),
        "THUMBNAIL" => "404 THUMBNAIL RETRIEVE ERROR\r\n".into(),
        "" => "202 EMPTY OK\r\n".into(),
        verb => format!("202 {verb} OK\r\n"),
    }
}

/// One server: every line read, with the number of the connection (from
/// 1, in the order the client opened them) it came on.
async fn serve(listener: TcpListener, heard: mpsc::UnboundedSender<(usize, String)>) {
    let mut connections = 0;
    while let Ok((socket, _)) = listener.accept().await {
        connections += 1;
        let connection = connections;
        let heard = heard.clone();
        tokio::spawn(async move {
            let (reader, mut writer) = socket.into_split();
            let mut lines = BufReader::new(reader).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let answer = reply(&line);
                if heard.send((connection, line)).is_err()
                    || writer.write_all(answer.as_bytes()).await.is_err()
                {
                    return;
                }
            }
            let _ = heard.send((connection, "(closed)".to_string()));
        });
    }
}

fn is_polling(line: &str) -> bool {
    let upper = line.to_uppercase();
    POLLING
        .iter()
        .any(|p| upper == *p || upper.starts_with(&format!("{p} ")))
}

fn still(server: &str, label: &str, duration: i32) -> String {
    format!(
        "<item><type>STILL</type><devicename>{server}</devicename><label>{label}</label>\
         <name>{label}</name><channel>1</channel><videolayer>10</videolayer>\
         <delay>0</delay><duration>{duration}</duration><allowgpi>false</allowgpi>\
         <allowremotetriggering>false</allowremotetriggering>\
         <remotetriggerid></remotetriggerid><storyid></storyid>\
         <triggerbank>0</triggerbank><transition>CUT</transition>\
         <transitionDuration>1</transitionDuration><tween>Linear</tween>\
         <direction>RIGHT</direction><useauto>false</useauto>\
         <triggeronnext>false</triggeronnext><autoplay>false</autoplay>\
         <autoloop>false</autoloop><autoloopdelay>5</autoloopdelay>\
         <color>Transparent</color></item>"
    )
}

fn rundown_xml() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<items>{}{}{}{}</items>",
        still("A", "on A", 0),
        still("B", "on B", 0),
        still("C", "on C", 0),
        still("A", "held on A", 3000),
    )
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
        1,
        "1080i5000",
        0,
        0,
    )
}

struct Client {
    core: ClientCore,
    rundown: CommandRundown,
    on_air: OnAirHost,
    reported: Vec<String>,
}

impl Client {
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
                Event::Fault { message, .. } => self.reported.push(format!("fault| {message}")),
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

    fn play(&mut self, label: &str, playout: PlayoutType) {
        let id = self.item(label);
        self.rundown.set_current(Some(id));
        self.rundown.take_effects();
        let outside = Outside::core(&self.core, None);
        let events = self.on_air.execute(
            &mut self.rundown,
            &outside,
            playout,
            ActionSource::KeyPress,
            None,
            false,
        );
        self.report(events);
    }

    fn frame(&mut self) {
        let effects = self.rundown.take_effects();
        let outside = Outside::core(&self.core, None);
        let events = self.on_air.frame(&mut self.rundown, &outside, effects);
        self.report(events);
    }

    /// Settings > Servers changed: what the dialog does after OK.
    fn refresh(&self) {
        self.core.events.fire(RefreshLibraryEvent::new(0));
    }

    fn device_id(&self, name: &str) -> i32 {
        self.core
            .database
            .get_devices()
            .into_iter()
            .find(|d| d.name == name)
            .unwrap_or_else(|| panic!("no server {name} in Settings"))
            .id
    }

    /// The servers the window would show each row's server icon connected
    /// for, as `app.rs` works it out.
    fn icons(&self) -> String {
        let tree = self.rundown.tree();
        let names: BTreeSet<String> = tree
            .all()
            .into_iter()
            .map(|id| tree.item(id).device_name.clone())
            .collect();
        names
            .into_iter()
            .map(|name| {
                let up = self
                    .core
                    .devices
                    .device_by_name(&name)
                    .is_some_and(|d| d.is_connected());
                format!("{name} {}", if up { "connected" } else { "disconnected" })
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The connections the client holds, by name, with their address.
    fn connections(&self) -> String {
        self.core
            .devices
            .device_models()
            .into_iter()
            .map(|m| {
                let up = self
                    .core
                    .devices
                    .device_by_name(&m.name)
                    .is_some_and(|d| d.is_connected());
                format!(
                    "{} {} {}",
                    m.name,
                    m.address,
                    if up { "up" } else { "down" }
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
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
fn renamed_deleted_and_readded_servers_play_as_in_the_cpp_client() {
    let server_runtime = tokio::runtime::Runtime::new().unwrap();
    let mut heard = Vec::new();
    let mut ports = Vec::new();
    for address in ["127.0.0.1", "127.0.0.2"] {
        let (tx, rx) = mpsc::unbounded_channel();
        let listener = server_runtime
            .block_on(TcpListener::bind((address, 0)))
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
    database
        .insert_device(&server_row("A", "127.0.0.1", ports[0]))
        .unwrap();
    database
        .insert_device(&server_row("B", "127.0.0.2", ports[1]))
        .unwrap();
    for (name, value) in [
        ("DurationUnit", "Milliseconds"),
        ("DelayType", "Milliseconds"),
        ("StoreThumbnailsInDatabase", "false"),
    ] {
        database.update_configuration(&ConfigurationModel::new(0, name, value));
    }

    let mut core = ClientCore::open(database).unwrap();
    core.start();
    let handle = core.handle().unwrap();
    let _runtime = handle.enter();

    let mut rundown = CommandRundown::new(TriggerBanks::default());
    rundown.open_xml(&rundown_xml()).expect("the rundown opens");
    rundown.take_effects();

    let mut client = Client {
        core,
        rundown,
        on_air: OnAirHost::with_registry(Arc::clone(ClientCore::osc_registry())),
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
        let rest = |n: usize| words[n..].join(" ");
        let mut wait_ms = 0;
        let mut settle_until: Option<&str> = None;
        match words[0] {
            "play" => client.play(&rest(1), PlayoutType::Play),
            "stop" => client.play(&rest(1), PlayoutType::Stop),
            "rename" => {
                let id = client.device_id(words[1]);
                let mut model = client.core.database.get_device_by_id(id);
                model.name = words[2].to_string();
                client.core.database.update_device(&model);
                client.refresh();
                settle_until = Some(words[2]);
            }
            "delete" => {
                let id = client.device_id(words[1]);
                client.core.database.delete_device(id);
                client.refresh();
            }
            "add" => {
                let port = ports[if words[2] == "127.0.0.1" { 0 } else { 1 }];
                client
                    .core
                    .database
                    .insert_device(&server_row(words[1], words[2], port))
                    .unwrap();
                client.refresh();
                settle_until = Some(words[1]);
            }
            "wait" => wait_ms = words[1].parse().unwrap(),
            other => panic!("unknown step {other}"),
        }
        if let Some(name) = settle_until {
            wait_for(name, || {
                client
                    .core
                    .devices
                    .device_by_name(name)
                    .is_some_and(|d| d.is_connected())
            });
        }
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
        for (name, rx) in ["S1", "S2"].iter().zip(heard.iter_mut()) {
            // Connections closed in one step close in no set order: listed
            // after the lines read, by connection.
            let mut closed = Vec::new();
            while let Ok((connection, line)) = rx.try_recv() {
                if line == "(closed)" {
                    closed.push(connection);
                } else if !is_polling(&line) {
                    transcript.push(format!("{name}#{connection}| {line}"));
                }
            }
            closed.sort_unstable();
            for connection in closed {
                transcript.push(format!("{name}#{connection}| (closed)"));
            }
        }
        transcript.append(&mut client.reported);
        transcript.push(format!("connections| {}", client.connections()));
        transcript.push(format!("icons| {}", client.icons()));
    }

    let got = transcript.join("\n") + "\n";
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/server_rename.transcript"
    );
    if std::env::var_os("BLESS").is_some() {
        std::fs::write(path, &got).unwrap();
    } else if got != TRANSCRIPT {
        let out = std::env::temp_dir().join("server_rename.rust.transcript");
        std::fs::write(&out, &got).unwrap();
        panic!(
            "the servers played otherwise than the transcript; diff {path} {}",
            out.display()
        );
    }

    client.core.shutdown();
}
