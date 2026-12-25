//! What every real-server test shares: the client as `Main.cpp` starts it
//! (database, events, library, devices, OSC), a second AMCP connection the
//! test asks the server about its state on, and the template's reports.
//!
//! The server is the one `tests/real_server/server/start.sh` runs: CasparCG
//! Server 2.3, 2.4 or 2.5 (`CASPAR_SERVER_VERSION`, 2.4 when unset) on
//! 127.0.0.1:5250 with two 720p50 channels, the media scanner on 8000, `AMB`
//! (a 4 s 50 fps clip), `CARD` (a still) and the `REPORT` HTML template.

#![allow(dead_code)] // Not every test file uses every helper.

pub mod stage;

use std::sync::Arc;
use std::time::Duration;

use caspar_core::interfaces::{OscSubscription, OscSubscriptionRegistry, OscValue, Store};
use caspar_core::library_manager::Services;
use caspar_core::{
    AmcpDevice, DeviceManager, EventManager, LibraryManager, OscDeviceManager, OscListeners,
};
use caspar_db::{ConfigurationModel, DeviceModel};
use caspar_onair::{osc::filters, MovieOscMessage};
use caspar_rundown::{CommandRundown, ItemId, TriggerBanks};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

/// The server's name in the client's database and in the rundown.
pub const SERVER: &str = "Studio";
pub const HOST: &str = "127.0.0.1";
pub const AMCP_PORT: u16 = 5250;
/// Where the REPORT template sends what it is given.
pub const REPORT_PORT: u16 = 5299;

pub const SHOW: &str = include_str!("../../fixtures/show.xml");

// ---------------------------------------------------------------------------
// Which server
// ---------------------------------------------------------------------------

/// The server's major and minor version, from `CASPAR_SERVER_VERSION` (what
/// `start.sh` started); 2.4 when unset.
pub fn server_version() -> (u32, u32) {
    // Unset or empty is 2.4, as in start.sh and install.sh.
    let text = std::env::var("CASPAR_SERVER_VERSION")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "2.4".into());
    let mut parts = text.split('.').map(|p| p.parse().unwrap_or(0));
    (parts.next().unwrap_or(2), parts.next().unwrap_or(4))
}

/// The command start.sh runs for this version.
pub fn server_command() -> String {
    match server_version() {
        (2, 3) => "casparcg".to_string(),
        (major, minor) => format!("casparcg-server-{major}.{minor}"),
    }
}

/// Whether the server plays HTML templates. The 2.3.3 LTS the tests use is
/// Ubuntu's own package, which is built without CEF.
pub fn has_html() -> bool {
    server_version() >= (2, 4)
}

/// Whether the server can play the `AMB` clip. Ubuntu's 2.3.3 package (the
/// only 2.3 LTS build for Linux the job can install) is built against
/// FFmpeg 6 but still sets the decoder option `refcounted_frames`, which
/// FFmpeg 5 removed: every clip fails to open ("av_opt_set_int ...
/// refcounted_frames" in the server log), and the layer stays on a
/// transition at frame 0 with `file/time` 0 of 4 for ever. Tests that need a
/// clip to run say so and stop there on such a server.
pub fn plays_clips() -> bool {
    server_version() >= (2, 4)
}

/// Says why a test stops early on a server that cannot play clips.
pub fn skip_without_clips(test: &str) -> bool {
    if plays_clips() {
        return false;
    }
    eprintln!("{test}: this server cannot play clips (see common::plays_clips); skipped");
    true
}

/// The producer a clip played with a cut reports, in `INFO` and OSC
/// (`.../foreground/producer`). 2.3 keeps the transition producer wrapped
/// around it for as long as it plays (`transition/type` is `cut`, `frame`
/// stays 0/0); 2.4 and 2.5 report `ffmpeg`.
pub fn movie_producer() -> &'static str {
    if server_version() < (2, 4) {
        "transition"
    } else {
        "ffmpeg"
    }
}

/// What the server reports as a clip's `file/name`: 2.3 with the
/// extension (`AMB.mp4`), 2.4 and 2.5 without (`AMB`). The client takes
/// either (`caspar_onair::osc::names_file`).
pub fn reported_name(stem: &str, extension: &str) -> String {
    if server_version() < (2, 4) {
        format!("{stem}.{extension}")
    } else {
        stem.to_string()
    }
}

pub async fn within<T>(
    what: &str,
    seconds: u64,
    future: impl std::future::Future<Output = T>,
) -> T {
    tokio::time::timeout(Duration::from_secs(seconds), future)
        .await
        .unwrap_or_else(|_| panic!("timed out after {seconds} s waiting for {what}"))
}

/// Polls `check` every 20 ms until it gives a value.
pub async fn until<T>(what: &str, seconds: u64, mut check: impl FnMut() -> Option<T>) -> T {
    within(what, seconds, async {
        loop {
            if let Some(value) = check() {
                break value;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
}

// ---------------------------------------------------------------------------
// The test's own AMCP connection
// ---------------------------------------------------------------------------

/// A plain AMCP connection for asking the server what it is doing. Nothing of
/// the client's is used here, so what it reports is the server's word.
pub struct Probe {
    reader: BufReader<tokio::net::tcp::OwnedReadHalf>,
    writer: tokio::net::tcp::OwnedWriteHalf,
}

/// One AMCP reply: the code, and the data after the status line.
#[derive(Debug)]
pub struct Reply {
    pub code: u16,
    pub status: String,
    pub data: String,
}

impl Probe {
    pub async fn connect() -> Probe {
        let socket = TcpStream::connect((HOST, AMCP_PORT))
            .await
            .unwrap_or_else(|e| {
                panic!(
                    "no CasparCG server on {HOST}:{AMCP_PORT} ({e}); start one with \
                 tests/real_server/server/start.sh"
                )
            });
        let (reader, writer) = socket.into_split();
        Probe {
            reader: BufReader::new(reader),
            writer,
        }
    }

    async fn read_until(&mut self, end: &[u8]) -> String {
        let mut bytes = Vec::new();
        while !bytes.ends_with(end) {
            let byte = within("an AMCP reply", 10, self.reader.read_u8())
                .await
                .expect("the server closed the probe connection");
            bytes.push(byte);
        }
        bytes.truncate(bytes.len() - end.len());
        String::from_utf8(bytes).expect("UTF-8 from the server")
    }

    /// Sends one command and reads its reply: `200` has lines up to an
    /// empty one, `201` one more line (2.4 writes INFO's XML on it with bare
    /// `\n`s), the rest nothing.
    pub async fn ask(&mut self, command: &str) -> Reply {
        self.writer
            .write_all(format!("{command}\r\n").as_bytes())
            .await
            .unwrap();
        let status = self.read_until(b"\r\n").await;
        let code: u16 = status
            .get(..3)
            .and_then(|code| code.parse().ok())
            .unwrap_or_else(|| panic!("not an AMCP status line: {status:?}"));
        let data = match code {
            200 => {
                let mut lines = Vec::new();
                loop {
                    let line = self.read_until(b"\r\n").await;
                    if line.is_empty() {
                        break;
                    }
                    lines.push(line);
                }
                lines.join("\n")
            }
            201 => self.read_until(b"\r\n").await,
            _ => String::new(),
        };
        Reply { code, status, data }
    }

    /// `ask`, which must succeed.
    pub async fn ok(&mut self, command: &str) -> Reply {
        let reply = self.ask(command).await;
        assert!(
            (200..300).contains(&reply.code),
            "{command}: {}",
            reply.status
        );
        reply
    }

    /// What `INFO channel` says is on the foreground of `layer`.
    pub async fn layer(&mut self, channel: i32, layer: i32) -> Layer {
        let reply = self.ok(&format!("INFO {channel}")).await;
        Layer::from_info(&reply.data, layer)
    }

    /// Both channels empty and the mixer reset, between tests.
    pub async fn reset(&mut self) {
        for channel in [1, 2] {
            self.ok(&format!("CLEAR {channel}")).await;
            self.ok(&format!("MIXER {channel} CLEAR")).await;
        }
    }
}

/// A layer's foreground as `INFO` reports it.
#[derive(Debug, Default, PartialEq)]
pub struct Layer {
    /// `ffmpeg`, `image`, `html`, `route`, ... ; empty when the layer is
    /// not there.
    pub producer: String,
    /// `file/name` (the ffmpeg producer).
    pub name: String,
    /// `file/path` (ffmpeg, image, html).
    pub path: String,
    /// `route/channel`.
    pub route_channel: String,
    /// `file/time`: seconds played and length.
    pub time: Vec<f64>,
}

impl Layer {
    fn from_info(xml: &str, layer: i32) -> Layer {
        let document = roxmltree::Document::parse(xml)
            .unwrap_or_else(|e| panic!("INFO is not XML ({e}): {xml}"));
        let tag = format!("layer_{layer}");
        let Some(foreground) = document
            .descendants()
            .find(|node| node.has_tag_name(tag.as_str()))
            .and_then(|node| node.children().find(|c| c.has_tag_name("foreground")))
        else {
            return Layer::default();
        };
        let text = |path: &[&str]| -> Vec<String> {
            let mut nodes = vec![foreground];
            for step in path {
                nodes = nodes
                    .iter()
                    .flat_map(|node| node.children().filter(|c| c.has_tag_name(*step)))
                    .collect();
            }
            nodes
                .iter()
                .map(|node| node.text().unwrap_or_default().to_string())
                .collect()
        };
        let first = |path: &[&str]| text(path).into_iter().next().unwrap_or_default();
        Layer {
            producer: first(&["producer"]),
            name: first(&["file", "name"]),
            path: first(&["file", "path"]),
            route_channel: first(&["route", "channel"]),
            time: text(&["file", "time"])
                .iter()
                .filter_map(|t| t.parse().ok())
                .collect(),
        }
    }
}

// ---------------------------------------------------------------------------
// The client
// ---------------------------------------------------------------------------

/// The client's managers on a fresh database that knows one server.
pub struct Client {
    pub folder: tempfile::TempDir,
    pub database: Arc<caspar_db::Database>,
    pub events: Arc<EventManager>,
    pub devices: DeviceManager,
    pub osc: OscDeviceManager<OscListeners>,
    pub registry: Arc<OscSubscriptionRegistry>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

pub fn set(database: &caspar_db::Database, name: &str, value: &str) {
    database.update_configuration(&ConfigurationModel::new(0, name, value));
}

impl Client {
    /// Starts the client as `Main.cpp` does - events, library, devices, OSC
    /// - and waits for the server to connect. `settings` go in first.
    pub async fn start(settings: &[(&str, &str)]) -> Client {
        let folder = tempfile::tempdir().unwrap();
        let database =
            Arc::new(caspar_db::Database::open(folder.path().join("Database.s3db")).unwrap());
        database.initialize().unwrap();
        for existing in database.get_devices() {
            database.delete_device(existing.id);
        }
        database
            .insert_device(&DeviceModel::new(
                0,
                SERVER,
                HOST,
                i32::from(AMCP_PORT),
                "",
                "",
                "",
                "",
                "No",
                0,
                "",
                0,
                0,
            ))
            .unwrap();
        // The client's defaults, said out loud: the server sends OSC to every
        // AMCP client on 6250, and the monitor listens there.
        set(&database, "EnableOscInputMonitor", "true");
        set(&database, "OscMonitorPort", "6250");
        set(&database, "EnableOscInputControl", "false");
        set(&database, "EnableOscInputWebSocket", "false");
        for (name, value) in settings {
            set(&database, name, value);
        }
        let store = || Arc::clone(&database) as Arc<dyn Store>;

        let events = Arc::new(EventManager::new());
        events.initialize();
        let devices = DeviceManager::new(store(), AmcpDevice::factory());
        let library = LibraryManager::new(Services {
            events: Arc::clone(&events),
            devices: devices.clone(),
            database: store(),
        });
        library.initialize();
        devices.initialize();
        let registry = Arc::new(OscSubscriptionRegistry::new());
        let (listeners, dispatcher) = OscListeners::new(Arc::clone(&registry));
        let osc = OscDeviceManager::new(store(), listeners);
        osc.initialize();
        let tasks = vec![tokio::spawn(library.run()), tokio::spawn(dispatcher.run())];

        let client = Client {
            folder,
            database,
            events,
            devices,
            osc,
            registry,
            tasks,
        };
        until("the client to connect to the server", 20, || {
            client
                .devices
                .device_by_name(SERVER)
                .is_some_and(|device| device.is_connected())
                .then_some(())
        })
        .await;
        client
    }

    /// The address the server's OSC arrives from, as an item subscribes it.
    pub fn osc_address(&self) -> String {
        self.devices
            .device_by_name(SERVER)
            .expect("the server")
            .resolve_ip_address()
    }

    /// Everything the server reports on `path` (with the server's address in
    /// front, as items subscribe).
    pub fn subscribe(
        &self,
        path: &str,
    ) -> (OscSubscription, mpsc::UnboundedReceiver<Vec<OscValue>>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let subscription = OscSubscription::new(&self.registry, path, move |_, arguments| {
            let _ = tx.send(arguments.to_vec());
        });
        (subscription, rx)
    }

    pub fn stop(self) {
        for task in self.tasks {
            task.abort();
        }
        self.osc.uninitialize();
        self.devices.uninitialize();
        self.events.uninitialize();
    }
}

/// The OSC string a subscription last heard, waiting for one that `accept`s.
pub async fn osc_text(
    heard: &mut mpsc::UnboundedReceiver<Vec<OscValue>>,
    what: &str,
    accept: impl Fn(&str) -> bool,
) -> String {
    within(what, 10, async {
        loop {
            let arguments = heard.recv().await.expect("the subscription is open");
            if let Some(OscValue::String(text)) = arguments.first() {
                if accept(text) {
                    break text.clone();
                }
            }
        }
    })
    .await
}

// ---------------------------------------------------------------------------
// The rundown
// ---------------------------------------------------------------------------

pub fn open_show() -> CommandRundown {
    let mut rundown = CommandRundown::new(TriggerBanks::default());
    rundown.open_xml(SHOW).expect("the show opens");
    rundown.take_effects();
    rundown
}

/// The row labelled `label`, anywhere in the tree.
pub fn row(rundown: &CommandRundown, label: &str) -> ItemId {
    let tree = rundown.tree();
    let mut stack: Vec<ItemId> = tree.top_level().to_vec();
    while let Some(id) = stack.pop() {
        if tree.item(id).label == label {
            return id;
        }
        stack.extend_from_slice(tree.children(Some(id)));
    }
    panic!("no row {label}")
}

// ---------------------------------------------------------------------------
// The REPORT template
// ---------------------------------------------------------------------------

/// What the REPORT template reported: `(number, call, data)`, e.g.
/// `(1, "update", "{\"f0\":\"...\"}")`. Each report is an HTTP request of
/// its own, so they can arrive out of order; the number is the order the
/// template made them in.
pub type Reports = mpsc::UnboundedReceiver<(u32, String, String)>;

/// The next `count` reports, in the template's order.
pub async fn next_reports(reports: &mut Reports, count: usize) -> Vec<(u32, String, String)> {
    let mut got = Vec::new();
    while got.len() < count {
        got.push(
            within("the template's reports", 20, reports.recv())
                .await
                .expect("the report listener is running"),
        );
    }
    got.sort();
    got
}

/// Listens where the template reports to.
pub async fn template_reports() -> Reports {
    let listener = TcpListener::bind((HOST, REPORT_PORT))
        .await
        .unwrap_or_else(|e| panic!("port {REPORT_PORT} for the template's reports: {e}"));
    let (tx, rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let tx = tx.clone();
            tokio::spawn(async move {
                let (reader, mut writer) = socket.into_split();
                let mut request = String::new();
                if BufReader::new(reader)
                    .read_line(&mut request)
                    .await
                    .is_err()
                {
                    return;
                }
                // GET /<number>/<call>?<data> HTTP/1.1
                let target = request.split(' ').nth(1).unwrap_or_default();
                let (path, data) = target.split_once('?').unwrap_or((target, ""));
                let (number, call) = path
                    .trim_start_matches('/')
                    .split_once('/')
                    .unwrap_or(("0", path));
                let _ = tx.send((
                    number.parse().unwrap_or(0),
                    call.to_string(),
                    percent_decode(data),
                ));
                let _ = writer
                    .write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                    .await;
            });
        }
    });
    rx
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(&text[i + 1..i + 3], 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------------------------------------------------------------------------
// A movie item's OSC
// ---------------------------------------------------------------------------

/// `QVariant::toDouble`, as the movie widget reads its OSC arguments.
pub fn to_double(value: Option<&OscValue>) -> f64 {
    match value {
        Some(OscValue::Bool(b)) => f64::from(u8::from(*b)),
        Some(OscValue::Int(i)) => f64::from(*i),
        Some(OscValue::LongLong(l)) => *l as f64,
        Some(OscValue::Float(f)) => f64::from(*f),
        Some(OscValue::Double(d)) => *d,
        Some(OscValue::String(s)) => s.trim().parse().unwrap_or(0.0),
        None => 0.0,
    }
}

/// The movie item's four subscriptions (`configureOscSubscriptions`), each
/// turned into the message its slot reads: time and clip take two doubles,
/// the frame rate the first, the name a string.
pub fn subscribe_movie(
    client: &Client,
    item: ItemId,
    channel: i32,
    layer: i32,
) -> (
    Vec<OscSubscription>,
    mpsc::UnboundedReceiver<(ItemId, MovieOscMessage)>,
) {
    let (tx, rx) = mpsc::unbounded_channel();
    let [time, clip, fps, name] = filters(&client.osc_address(), channel, layer);
    let mut subscriptions = Vec::new();
    let mut add = |path: String, read: fn(&[OscValue]) -> MovieOscMessage| {
        let tx = tx.clone();
        subscriptions.push(OscSubscription::new(
            &client.registry,
            &path,
            move |_, arguments| {
                let _ = tx.send((item, read(arguments)));
            },
        ));
    };
    add(time, |a| MovieOscMessage::Time {
        time: to_double(a.first()),
        total: to_double(a.get(1)),
    });
    add(clip, |a| MovieOscMessage::Clip {
        clip_in: to_double(a.first()),
        length: to_double(a.get(1)),
    });
    add(fps, |a| {
        MovieOscMessage::FramesPerSecond(to_double(a.first()))
    });
    add(name, |a| {
        MovieOscMessage::Name(match a.first() {
            Some(OscValue::String(s)) => s.clone(),
            _ => String::new(),
        })
    });
    (subscriptions, rx)
}
